package watch

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"slices"
	"strconv"
	"time"

	adlog "github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/harness/inbound"
	"github.com/appshapes/brigade/internal/harness/notice"
	"github.com/appshapes/brigade/internal/harness/policy"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/harness/transcript"
	"github.com/appshapes/brigade/internal/protocol"
)

// RecordInterval is how often the session's record is looked at while a
// message is with Claude Code and not known to be with its model (work item
// 730, ADR 0105). With none there, nothing is read beyond the heartbeat's look.
const RecordInterval = time.Second

// keepsRecord says whether this watcher delivers to a host whose record shows
// what its model was given: Claude Code, through its socket, with a transcript
// that its hook has named. Every other delivery acknowledges when the injection
// did not fail.
func keepsRecord(rc *runConfig, m *sessionmap.ByPID) bool {
	_, isSocket := deliveryOf(m.Harness).(socket)
	return isSocket && rc.sink == "" && rc.host == "" && m.TranscriptPath != ""
}

// hostProcess names the process that messages are handed to, so that a watcher
// knows whether an earlier one handed them to the same.
func hostProcess(d Deps, pid int) string {
	token := ""
	if info, err := d.Lookup(pid); err == nil {
		token = info.StartToken
	}
	return strconv.Itoa(pid) + " " + token
}

// recordLoop looks at the record while something is outstanding. The first look
// is the injector's own, before it hands anything over (injector.loop).
func (w *watcher) recordLoop(ctx context.Context) {
	tick := time.NewTicker(w.deps.RecordInterval)
	defer tick.Stop()
	for {
		select {
		case <-ctx.Done():
			w.pipeline.Keep()
			return
		case <-tick.C:
		}
		if w.pipeline.Outstanding() > 0 {
			w.lookAtRecord()
		} else {
			w.pipeline.Keep()
		}
		// A pause may have ended, or a place become free.
		w.injector.kickNow()
		w.looked(LookRecord)
	}
}

// lookAtRecord reads what the record says since the last look, tells the
// pipeline, and acknowledges what the model has.
func (w *watcher) lookAtRecord() {
	snap := w.state.snapshot()
	w.transcriptMu.Lock()
	err := w.followTranscript(snap.transcriptPath)
	marks, grew := w.marks, w.grew
	w.marks, w.grew = nil, false
	w.transcriptMu.Unlock()

	for _, m := range marks {
		switch m.Stage {
		case transcript.StageQueued:
			w.pipeline.Queued(m.ID, m.At)
		case transcript.StageLeft:
			w.pipeline.Left(m.ID, m.At)
		case transcript.StageHeld:
			w.pipeline.Held(m.ID, m.At)
		case transcript.StageRead:
			w.decided(w.pipeline.Read(m.ID))
		}
	}
	for _, d := range w.pipeline.Overdue(w.recordState(err, snap.activity), grew) {
		w.decided(d)
	}
	w.pipeline.Keep()
	w.showTaking()
}

// recordState says what can be known from the record after a look at it.
func (w *watcher) recordState(err error, activity string) inbound.RecordState {
	if err == nil {
		w.noRecordSince = time.Time{}
		return inbound.RecordThere
	}
	// Claude Code makes the file with the first thing that happens, so while
	// nothing has, a missing one says nothing. A session whose model works and
	// that has none a while later keeps none; not at once, for between /clear
	// and the first line of the next file there is none either.
	now := w.deps.Clock()
	if w.noRecordSince.IsZero() && (activity == protocol.ActivityBusy || !errors.Is(err, transcript.ErrMissing)) {
		w.noRecordSince = now
	}
	if w.noRecordSince.IsZero() {
		return inbound.RecordNotYet
	}
	if now.Sub(w.noRecordSince) < inbound.HandOverSettle {
		return inbound.RecordUnsure
	}
	return inbound.RecordNone
}

func (w *watcher) decided(d inbound.Decision) {
	if d.Ack {
		w.log.Debug("the session's record shows the message", slog.String("message_id", d.MessageID))
		w.injector.queueAck(d.MessageID)
	}
}

// followTranscript reads what was appended to the transcript at path and keeps
// its marks; w.transcriptMu is held. When the session goes on in another file
// (/clear), the one before is read to its end first.
func (w *watcher) followTranscript(path string) error {
	if w.transcript != nil && w.transcript.Path() != path {
		_ = w.readTranscript()
		w.transcript = nil
	}
	if path == "" {
		return transcript.ErrUnreadable
	}
	if w.transcript == nil {
		w.transcript = transcript.NewReader(path)
	}
	err := w.readTranscript()
	if err != nil {
		w.log.Debug("transcript not refreshed; the last facts stand", adlog.Err(err))
	}
	return err
}

func (w *watcher) readTranscript() error {
	before := w.transcript.Read()
	_, err := w.transcript.Refresh()
	w.marks = append(w.marks, w.transcript.TakeMarks()...)
	w.grew = w.grew || w.transcript.Read() != before
	return err
}

// shownInbound is the policy that teammates see: the session's own, or what
// Claude Code does with team messages when that is stricter. Its setting can
// stand where Brigade cannot read it, on the command line or in managed
// settings; the record shows what it does.
func (w *watcher) shownInbound(own string) string {
	taking := w.pipeline.Taking()
	if own != policy.Accept.String() || taking == inbound.TakingAll {
		return own
	}
	return string(taking)
}

// showTaking tells the roster and the session's user when Claude Code begins or
// ceases to keep team messages from the model.
func (w *watcher) showTaking() {
	now := w.pipeline.Taking()
	if now == w.taking {
		return
	}
	w.taking = now
	w.state.mu.Lock()
	w.state.shown = true
	w.state.mu.Unlock()
	w.log.Info("what Claude Code does with team messages changed", slog.String("taking", string(now)))
	if now == inbound.TakingAll && w.takeBackNotice(notice.TopicTaking) {
		return
	}
	w.writeNotice(notice.TopicTaking, takingLines[now])
}

// takeBackNotice removes the topic's line when no prompt has shown it yet. Then
// the user knows nothing of what is over, and there is no "again" to tell.
func (w *watcher) takeBackNotice(topic string) bool {
	path := notice.Path(w.rc.env.StateDir, w.rc.env.ClaudePID)
	waiting, err := notice.Read(path)
	if err != nil || !slices.ContainsFunc(waiting, func(n notice.Notice) bool { return n.Topic == topic }) {
		return false
	}
	if err := notice.Drop(path, topic); err != nil {
		w.log.Warn("notice not taken back", adlog.Err(err))
		return false
	}
	w.log.Info("notice taken back before a prompt showed it", slog.String("topic", topic))
	return true
}

var takingLines = map[inbound.Taking]string{
	inbound.TakingAll:  "Brigade: Claude Code lets team messages through to this session again.",
	inbound.TakingHeld: fmt.Sprintf(takingLine, "holds team messages back from this session", "hold"),
	inbound.TakingNone: fmt.Sprintf(takingLine, "has not taken the last team messages of this session", "refuse"),
}

const takingLine = "Brigade: Claude Code %s: its crossSessionInbound setting may be %s, in a place that Brigade cannot read (the command line or managed settings). Nothing is lost: the messages wait, and teammates see that they do."
