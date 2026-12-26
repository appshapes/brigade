// boardanswer.go is the watcher's share of an ask that is on the board (work
// item 610, ADR 0071): what somebody writes there to a question of this
// session is handed to the session, once, in the frame of a team message,
// which approves nothing, whether the ask is open or closed. Then the ask
// follows the board: it is closed as long as an answer of whom it was put to
// stands, or what it was closed with, and open again after that. The ask of a
// session that has ended is closed by the watcher of another session of its
// member; the session hears of it if it comes back. The check reads local
// files; the roster is read only for the ask of another session that is due to
// close.

package watch

import (
	"context"
	"log/slog"
	"slices"
	"strings"
	"time"

	adlog "github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/harness/commands"
	"github.com/appshapes/brigade/internal/harness/frame"
	"github.com/appshapes/brigade/internal/harness/state"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// boardAnswers is what the check keeps between two ticks. The state goroutine
// owns all of it but reached, which the injector writes to.
type boardAnswers struct {
	// seen is the board's state and the asks when nothing was left to do.
	seen string
	// met is the answers that a tick has found, by ask and version. One is
	// handed over at the next, because the command that writes an answer says
	// a moment later that its session knows of it.
	met map[string]bool
	// under is the answers on their way into the session, by the same.
	under map[string]bool
	// reached carries what became of one.
	reached chan reachedAnswer
	// later is when the roster is read again.
	later time.Time
}

type reachedAnswer struct {
	ask, version string
	err          error
}

// boardTold writes down what became of the answers that were on their way.
func (w *watcher) boardTold(store state.Store) {
	for {
		select {
		case r := <-w.answers.reached:
			delete(w.answers.under, r.ask+" "+r.version)
			w.answers.seen = ""
			if r.err == nil {
				w.tellAsk(store, r.ask, r.version)
			}
		default:
			return
		}
	}
}

// tellAsk writes down that the session knows of a version of the board's.
func (w *watcher) tellAsk(store state.Store, id, version string) {
	d, err := store.LoadDecision(id)
	if err != nil || !d.Tell(version) {
		return
	}
	d.UpdatedAt = w.deps.Clock()
	if err := store.SaveDecision(d); err != nil {
		w.log.Warn("decision: the board's answer was not recorded", adlog.Err(err))
	}
}

// followBoard closes an ask, opens it again or changes its outcome, as the
// board has it. member is who closes it for a session that has ended.
func (w *watcher) followBoard(store state.Store, id string, on commands.AskOnBoard, member string) {
	d, err := store.LoadDecision(id)
	if err != nil && member != "" {
		d, err = state.ReadDecision(w.stateFolder, id)
	}
	if err != nil {
		return
	}
	now := w.deps.Clock()
	switch {
	case on.Closes != "" && (d.Open() || d.ClosedOn != "" && d.ClosedOn != on.Closes):
		if member == "" {
			member = d.Member
		}
		d.ClosedAt, d.Outcome, d.ClosedOn = now, on.Outcome, on.Closes
		d.ClosedBy = &state.Closer{Member: member, SessionName: w.state.snapshot().name, SessionID: w.sessionID}
	case on.Reopens && !d.Open():
		d.ClosedAt, d.Outcome, d.ClosedOn, d.ClosedBy = time.Time{}, "", "", nil
	default:
		return
	}
	d.UpdatedAt = now
	if err := store.SaveDecision(d); err != nil {
		w.log.Warn("decision: the ask does not follow the board", adlog.Err(err))
		return
	}
	w.log.Info("decision: the ask follows the board", slog.Bool("open", d.Open()))
}

// takeOverClose takes over a close that another session of the member made on
// another machine: this machine's copy would be written over it.
func (w *watcher) takeOverClose(store state.Store, d *state.Decision) {
	theirs, err := state.ReadDecision(w.stateFolder, d.ID)
	if !d.Open() || err != nil || theirs.Open() {
		return
	}
	d.ClosedAt, d.Outcome, d.ClosedOn, d.ClosedBy, d.UpdatedAt = theirs.ClosedAt, theirs.Outcome, theirs.ClosedOn, theirs.ClosedBy, theirs.UpdatedAt
	if err := store.SaveDecision(d); err != nil {
		w.log.Warn("decision: a close made elsewhere was not taken over", adlog.Err(err))
	}
}

// boardAnswerCheck is one tick for the asks that name a work item.
func (w *watcher) boardAnswerCheck(ctx context.Context) {
	folder := w.sync.board
	if folder == "" {
		return
	}
	store := state.Store{StateDir: w.rc.env.StateDir, Folder: w.stateFolder}
	if w.answers.reached == nil {
		w.answers.reached, w.answers.under, w.answers.met = make(chan reachedAnswer, 64), map[string]bool{}, map[string]bool{}
	}
	w.boardTold(store)

	mine := slices.DeleteFunc(store.AskedBy(w.sessionID), func(d *state.Decision) bool { return d.Card == 0 })
	for _, d := range mine {
		w.takeOverClose(store, d)
	}
	asks := slices.Clone(mine)
	for _, d := range state.ReadDecisions(w.stateFolder) {
		if d.Open() && d.Card != 0 && d.SessionID != w.sessionID && d.Member != "" {
			asks = append(asks, d)
		}
	}
	if len(asks) == 0 {
		return
	}
	now, err := workitem.State(folder)
	if err != nil {
		w.log.Debug("decision: the board could not be looked at", adlog.Err(err))
		return
	}
	known := []string{now}
	for _, d := range asks {
		known = append(known, d.ID+"="+d.ClosedOn)
	}
	now = strings.Join(known, " ")
	if now == w.answers.seen {
		return
	}
	found, err := commands.AskAnswers(folder, asks)
	if err != nil {
		w.log.Debug("decision: the board could not be read", adlog.Err(err))
		return
	}
	done := true
	for _, d := range mine {
		on, known := found[d.ID], true
		for _, a := range on.Answers {
			known = w.handOver(store, d, a) && known
		}
		// The ask follows once the session knows why.
		if known {
			w.followBoard(store, d.ID, on, "")
		}
		done = done && known
	}
	if !w.closeForEnded(ctx, store, asks[len(mine):], found) {
		done = false
	}
	if done {
		w.answers.seen = now
	}
}

// handOver gives the session one answer to its ask, and reports whether the
// session knows of it.
func (w *watcher) handOver(store state.Store, d *state.Decision, a commands.AskAnswer) bool {
	key := d.ID + " " + a.Version
	switch {
	case d.Told(a.Version):
		// The session wrote it, or was handed it before.
		return true
	case !w.answers.met[key]:
		w.answers.met[key] = true
		return false
	case w.answers.under[key], len(w.answers.under) == cap(w.answers.reached):
		return false
	}
	reached, id := w.answers.reached, d.ID
	if w.pipeline.Tell(a.Frame, func(err error) { reached <- reachedAnswer{ask: id, version: a.Version, err: err} }) {
		w.answers.under[key] = true
		w.injector.kickNow()
		w.log.Info("decision: an answer on the board is handed to the session")
		return false
	}
	// A session that takes no messages now has a line of Brigade's own.
	w.holdNotice(d.ID+":"+a.Version, "Brigade decision "+d.ID+": the board has something to its question, on "+a.Place+" as "+a.Version+"; brigade decision show prints it."+quietStands[a.Frame.Leaves])
	w.tellAsk(store, d.ID, a.Version)
	return true
}

var quietStands = map[frame.AskStands]string{
	frame.AskCloses:      " The ask is closed with it.",
	frame.AskReopens:     " The answer that closed the ask settles it no more, and the ask is open again.",
	frame.AskTakenBack:   " What closes the ask was taken back, and the ask is open.",
	frame.AskStandsAgain: " An answer from before stands again, and the ask is closed with that one.",
	frame.AskClosesNext:  " The ask is closed with another answer, which has a line of its own.",
}

// closeForEnded closes the asks of ended sessions of this session's member
// that have their answer on the board, and reports whether none is left.
func (w *watcher) closeForEnded(ctx context.Context, store state.Store, asks []*state.Decision, found map[string]commands.AskOnBoard) bool {
	due := slices.DeleteFunc(slices.Clone(asks), func(d *state.Decision) bool { return found[d.ID].Closes == "" })
	if len(due) == 0 {
		return true
	}
	now := w.deps.Clock()
	if now.Before(w.answers.later) {
		return false
	}
	w.answers.later = now.Add(holdRetryAfter * w.deps.StateCheckInterval)
	roster, ok := w.digestRoster(ctx)
	if !ok {
		return false
	}
	at := slices.IndexFunc(roster, func(s protocol.SessionRecord) bool { return s.SessionID == w.sessionID })
	if at < 0 {
		return false
	}
	left := false
	for _, d := range due {
		switch {
		case !strings.EqualFold(roster[at].HumanLabel, d.Member):
		case slices.ContainsFunc(roster, func(s protocol.SessionRecord) bool { return s.SessionID == d.SessionID }):
			// It runs, and its own watcher hands the answer over.
			left = true
		default:
			w.followBoard(store, d.ID, found[d.ID], d.Member)
		}
	}
	return !left
}
