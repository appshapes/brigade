package watch

import (
	"context"
	"log/slog"
	"path/filepath"
	"time"

	adlog "github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/inbound"
)

// followedSink is a delivery into a sink file (card 88): the watcher appends
// each frame to a file under the session's inbox directory. The hook names the
// file (`--sink`), so everything here is the plain form: an append to a file
// that grows. As it stands it is Antigravity CLI's (config.DeliverNextCall,
// work item 532), whose own hook reads the file at the next model call
// (inbound.DrainNew).
type followedSink struct{ socket }

// monitoredSink is Muse Code's (config.DeliverFollowedSink): the same file,
// which the model's monitor follows with `brigade inbox follow`. The follower
// reads the newest file alone and keeps no note of what it printed, so the
// watcher puts what an ended one left unread at the head of its own (work item
// 733, ADR 0106): Muse's journal says which messages went to the model.
type monitoredSink struct{ followedSink }

// carryAgain is how long a carry-over that failed waits for its next try: each
// reads Muse's journal through.
const carryAgain = time.Minute

// prepare answers an error only when the conversation could not be written down
// for this sink. What went into it then would be left alone by the next watcher.
func (monitoredSink) prepare(ctx context.Context, w *watcher) error {
	if filepath.Dir(w.sink()) != inbound.SinkDir(w.rc.env.StateDir, w.sessionID) {
		return nil
	}
	now := w.state.snapshot()
	accepts := now.inbound == string(config.InboundAccept)
	if w.conversation != now.nativeID {
		if w.conversation != "" {
			// The conversation was cleared. Its monitor ended with it, and the next one
			// reads the newest file from its beginning: that must not be what the
			// conversation before had read. And Muse has thrown away what waited in its
			// queue. So a file of its own begins, with what the model was not given.
			if next := inbound.NewSinkPath(w.rc.env.StateDir, w.sessionID, w.deps.Clock()); next > w.sink() {
				w.laterSink, w.carried, w.carryAt = next, false, time.Time{}
			}
		}
		// A session that holds or refuses is given nothing, also of what waited
		// before: that comes when it accepts again.
		if !w.carried && !accepts {
			if err := inbound.HideOldSinks(w.sink()); err != nil {
				w.log.Warn("sink file not created", adlog.Err(err))
				return err
			}
		}
		if err := inbound.NoteConversation(w.sink(), now.nativeID); err != nil {
			w.log.Warn("the sink's conversation was not written down", adlog.Err(err))
			return err
		}
		w.conversation = now.nativeID
	}
	if w.carried || !accepts || time.Now().Before(w.carryAt) {
		return nil
	}
	n, left, err := inbound.CarryOver(w.sink(), now.nativeID, museJournals{ctx, w})
	if err != nil {
		w.carryAt = time.Now().Add(carryAgain)
		if w.injector != nil {
			time.AfterFunc(carryAgain, w.injector.kickNow)
		}
		w.log.Warn("what an earlier watcher left unread was not carried over; it is tried again", adlog.Err(err))
		return nil
	}
	w.carried = true
	if n > 0 {
		w.log.Info("what an earlier watcher left unread was carried over", slog.Int("messages", n))
	}
	if left > 0 {
		w.log.Warn("what waited in an earlier file of this session is left where it is: Muse's journal of its conversation was not found, or the file cannot be read", slog.Int("files", left))
	}
	return nil
}

// ready writes down a conversation that began since (/clear) before its first
// message is written.
func (m monitoredSink) ready(w *watcher) error { return m.prepare(context.Background(), w) }
