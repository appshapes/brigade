package watch

import (
	"context"
	"log/slog"
	"slices"
	"sync/atomic"
	"time"

	adlog "github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/harness/adapterclient"
	"github.com/appshapes/brigade/internal/harness/backoff"
	"github.com/appshapes/brigade/internal/harness/inbound"
	"github.com/appshapes/brigade/internal/harness/polling"
	"github.com/appshapes/brigade/internal/harness/watchstate"
	"github.com/appshapes/brigade/internal/limits"
	"github.com/appshapes/brigade/internal/protocol"
)

// writerStopWait bounds how long an attempt waits for its command writer
// after the child has been reaped (the writer's blocked pipe write fails
// once Wait closed the pipe; this is only a hang catcher).
const writerStopWait = 10 * limits.Times * time.Second

// heartbeatAnswerWait is how long a stdin heartbeat may stay unanswered
// before the writer sends the next one anyway, so an adapter that never
// answers (4.4.9 says it must, with heartbeat_ok or an error event) still
// heartbeats inside its lease and stays online. It is the lease the
// heartbeat asks for less one and a half intervals, which puts the
// deadline mid-way between two ticks: with the default 30 s interval and
// 90 s lease the 30 s tick defers (30 < 45) and the 60 s tick sends, 30 s
// inside the lease. Measured against the lease itself the deadline would
// sit ON a tick — time.Since(sentAt) at the 90 s tick is marginally under
// 90 s, since sentAt is stamped after the write — and the next heartbeat
// would go out at 120 s, past the lease. The deadline
// is mid-way only while the lease is a whole number of intervals, which
// leaseWanted and heartbeatInterval keep.
func (w *watcher) heartbeatAnswerWait(s *session) time.Duration {
	return w.leaseOf(s) - w.heartbeatInterval(s)*3/2
}

// heartbeatInterval is the session's heartbeat cadence: HeartbeatInterval,
// or 1/polling.LeaseBeats of the lease when the adapter's range held the
// lease under that many beats, so the interval never exceeds that share
// of the lease asked for and one missed heartbeat never takes the session
// offline. A lease too short to divide (an adapter range that ends under
// a second) leaves HeartbeatInterval: a ticker needs a positive interval.
func (w *watcher) heartbeatInterval(s *session) time.Duration {
	if iv := min(w.deps.HeartbeatInterval, w.leaseOf(s)/polling.LeaseBeats); iv > 0 {
		return iv
	}
	return w.deps.HeartbeatInterval
}

// leaseOf is the lease the session's heartbeats ask for.
func (w *watcher) leaseOf(s *session) time.Duration {
	lease := w.leaseWanted()
	if s.lease != nil {
		lease = *s.lease
	}
	return time.Duration(lease) * time.Second
}

// leaseWanted is the lease the heartbeat interval asks for before the
// adapter's range clamps it: polling.LeaseBeats intervals (card 53), or a
// test's LeaseSeconds.
func (w *watcher) leaseWanted() int {
	if w.deps.LeaseSeconds > 0 {
		return w.deps.LeaseSeconds
	}
	return polling.LeaseSeconds(w.deps.HeartbeatInterval)
}

// A session is one running watch child with the facts the loop needs.
// Commands to the child — acks, heartbeats, the close — are written by
// ONE writer goroutine (commandLoop) so the event loop never blocks on a
// child that is not reading its stdin (an adapter replaying a long
// catch-up reads commands only afterwards): a full pipe stalls the writer,
// never the events, the liveness tick or the exit path.
type session struct {
	watch         *adapterclient.Watch
	cancel        context.CancelFunc
	stdinCommands bool
	lease         *int
	// descriptionCapable is whether the attempt's describe advertised
	// session.description: no frozen text obliges an adapter without it to
	// ignore the member, so a re-open sends the doing line only when it is
	// announced (card 25, plan 5.3).
	descriptionCapable bool

	hbReq      chan struct{} // a heartbeat is due (capacity 1)
	hbAnswered chan struct{} // the child answered a stdin heartbeat (capacity 1)
	closeReq   chan struct{} // the exit path asked for the close (capacity 1)
	boardReq   chan string   // the cursor to follow the team's board from (capacity 1, the newest)
	done       chan struct{} // closed when the writer returns
	// heartbeatsStopped is set by the exit path BEFORE the close is
	// requested (U-21): a heartbeat already queued is dropped, not sent.
	heartbeatsStopped atomic.Bool
}

func newSession(wt *adapterclient.Watch, cancel context.CancelFunc, stdinCommands, descriptionCapable bool, lease *int) *session {
	return &session{
		watch: wt, cancel: cancel, stdinCommands: stdinCommands, descriptionCapable: descriptionCapable, lease: lease,
		hbReq: make(chan struct{}, 1), hbAnswered: make(chan struct{}, 1),
		closeReq: make(chan struct{}, 1), boardReq: make(chan string, 1), done: make(chan struct{}),
	}
}

// heartbeatAnswered tells the writer the child answered its outstanding
// stdin heartbeat (heartbeat_ok, or an error event) without blocking.
func (s *session) heartbeatAnswered() {
	select {
	case s.hbAnswered <- struct{}{}:
	default:
	}
}

// requestHeartbeat asks the writer for a heartbeat without blocking.
func (s *session) requestHeartbeat() {
	select {
	case s.hbReq <- struct{}{}:
	default:
	}
}

// followBoard asks the writer to have the child follow the team's board
// from cursor, "" for the beginning, without blocking: a later cursor takes
// the place of one not written yet. The board's goroutine alone calls it.
func (s *session) followBoard(cursor string) {
	select {
	case <-s.boardReq:
	default:
	}
	select {
	case s.boardReq <- cursor:
	default:
	}
}

// requestClose stops heartbeats and asks the writer for the close.
func (s *session) requestClose() {
	s.heartbeatsStopped.Store(true)
	select {
	case s.closeReq <- struct{}{}:
	default:
	}
}

// attempt runs one watch child: describe (cached), StartWatch, then the
// event loop until the stream ends, the ready timeout fires, a fatal
// error event outlives its grace, or the watcher's own exit path runs.
// Watch.Wait is ALWAYS called (it reaps the child and closes the adapter
// log).
func (w *watcher) attempt() attemptResult {
	r := attemptResult{started: w.deps.Clock()}
	dctx, dcancel := context.WithTimeout(w.ctx, adapterclient.DescribeTimeout)
	desc, err := w.client.Describe(dctx)
	dcancel()
	if err != nil {
		r.startErr = err
		r.ended = w.deps.Clock()
		w.logAttemptEnd(r)
		return r
	}
	w.endedUnreadAnew()
	// The child's context is NOT the watcher's: on a stop the exit path
	// sends `close` first and cancels only afterwards.
	wctx, wcancel := context.WithCancel(context.WithoutCancel(w.ctx))
	wt, err := w.client.StartWatch(wctx, w.sessionID)
	if err != nil {
		wcancel()
		r.startErr = err
		r.ended = w.deps.Clock()
		w.logAttemptEnd(r)
		return r
	}
	s := newSession(wt, wcancel, slices.Contains(desc.Capabilities, StdinCommandsCapability),
		slices.Contains(desc.Capabilities, DescriptionCapability), chooseLease(desc.Lease, w.leaseWanted()))
	w.log.Info("watch child started", slog.Bool("stdin_commands", s.stdinCommands))

	cctx, ccancel := context.WithCancel(context.Background())
	w.goWriter("command writer", func() { w.commandLoop(cctx, s) })
	w.injector.signalPendingAcks()

	w.eventLoop(s, &r)
	w.board.tell(boardTask{ended: s})

	wcancel()
	r.exitCode, r.waitErr = wt.Wait()
	ccancel()
	select {
	case <-s.done:
	case <-time.After(writerStopWait):
		w.log.Warn("command writer did not stop after the child was reaped")
	}
	r.ended = w.deps.Clock()
	w.logAttemptEnd(r)
	return r
}

// chooseLease is the lease_seconds a heartbeat asks for: the lease wanted
// clamped into the adapter's advertised range, never a value outside it.
// It is always sent: the adapter's own default lease may be shorter than
// three heartbeat intervals (the 4.4.1 default is 90 s), and
// heartbeatInterval paces the beats to the lease asked for.
func chooseLease(l protocol.Lease, wanted int) *int {
	v := polling.ClampLease(wanted, l)
	return &v
}

// eventLoop is the attempt's select loop.
func (w *watcher) eventLoop(s *session, r *attemptResult) {
	readyTimer := time.NewTimer(w.deps.ReadyTimeout)
	defer readyTimer.Stop()
	liveTick := time.NewTicker(w.deps.PollInterval)
	defer liveTick.Stop()
	// The interval is said as it is handed to the ticker: what a test of
	// the cadence holds is this value, where the times of the heartbeats
	// that follow are the child's answers' as much as the ticker's (work
	// item 336).
	every := w.heartbeatInterval(s)
	hbTick := time.NewTicker(every)
	defer hbTick.Stop()
	w.log.Debug("heartbeat ticker set", slog.Duration("every", every))
	var fatal <-chan time.Time
	// healthy fires HealthyAfter after the ready event of a watcher on the
	// slow schedule (card 34): the child has stayed up, and the watcher
	// says it has reconnected. nil — never ready — for every other attempt.
	var healthy <-chan time.Time

	for {
		select {
		case ev, ok := <-s.watch.Events():
			if !ok {
				return
			}
			if grace := w.handleEvent(s, r, ev); grace && fatal == nil {
				fatal = time.After(w.deps.FatalExitGrace)
			}
			if ev.Kind == adapterclient.KindReady && healthy == nil && !w.degradedSince.IsZero() {
				healthy = time.After(w.deps.HealthyAfter)
			}
		case <-healthy:
			healthy = nil
			w.recovered()
		case <-readyTimer.C:
			if r.ready.IsZero() {
				w.log.Warn("no ready event in time", slog.Duration("timeout", w.deps.ReadyTimeout))
				r.readyTimeout = true
				s.cancel()
				return
			}
		case <-fatal:
			w.log.Warn("child did not exit after a fatal error event; stopping it",
				slog.String("code", string(r.lastErrorCode)))
			r.fatalCode = r.lastErrorCode
			s.cancel()
			return
		case <-liveTick.C:
			if reason := w.checkLiveness(); reason != "" {
				w.stop(reason)
				w.shutdown(s, r)
				return
			}
			if w.state.takeHeartbeat() {
				s.requestHeartbeat()
			}
			// The hold policy's release file rides the same tick (3.6):
			// no goroutine, no knob, no new deadline, and the same
			// "within 2 s" every other reaction already promises.
			w.applyRelease()
			w.looked(LookLive)
		case <-hbTick.C:
			s.requestHeartbeat()
		case <-w.ctx.Done():
			w.reasonOfStop()
			w.shutdown(s, r)
			return
		}
	}
}

// handleEvent applies one event. It returns true when a fatal-grace timer
// should start (an `error` flagged retryable: false, C-37).
func (w *watcher) handleEvent(s *session, r *attemptResult, ev adapterclient.Event) bool {
	switch ev.Kind {
	case adapterclient.KindReady:
		r.ready = w.deps.Clock()
		w.setStatus(watchstate.Connected, r.ready)
		w.log.Info("watch ready", slog.String("mode", ev.Ready.Mode), slog.String("session_id", ev.Ready.SessionID))
		if ev.Ready.Mode == protocol.WatchModePolling {
			w.log.Info("adapter polls; drain latency is two poll intervals")
		}
		// The first heartbeat carries the current name and activity at
		// once, so a renamed or busy session is reported without waiting
		// a full interval; a release file written while no watcher ran is
		// applied at once for the same reason.
		s.requestHeartbeat()
		w.applyRelease()
		w.board.tell(boardTask{ready: s})
	case adapterclient.KindMessage:
		w.offer(*ev.Message)
	case adapterclient.KindBoard:
		w.board.tell(boardTask{event: ev.Board})
	case adapterclient.KindEndedUnread:
		w.endedUnread(ev.EndedUnread.Messages)
	case adapterclient.KindStatus:
		w.log.Info("watch status", slog.String("state", ev.Status.State), slog.String("detail", ev.Status.Detail))
	case adapterclient.KindAcked:
		w.log.Debug("acked", slog.Int("acked", len(ev.Acked.MessageIDs)), slog.Int("unknown", len(ev.Acked.Unknown)))
	case adapterclient.KindHeartbeatOK:
		w.log.Debug("heartbeat_ok", slog.String("state", ev.HeartbeatOK.State))
		s.heartbeatAnswered()
	case adapterclient.KindError:
		s.heartbeatAnswered() // a refused heartbeat comes back as an error event (4.4.9)
		r.lastErrorCode = ev.Error.Code
		retryable := backoff.Retryable(ev.Error.Code)
		w.log.Warn("watch error event",
			slog.String("code", string(ev.Error.Code)),
			slog.Bool("wire_retryable", ev.Error.Retryable),
			slog.Bool("retryable", retryable),
			slog.String("message", ev.Error.Message))
		// A closed or vanished session is re-opened by the watcher itself
		// (reopen.go), off the event loop: the child stays, the next
		// heartbeat follows the re-open.
		if sessionGone(ev.Error.Code, ev.Error.Details) {
			w.log.Info("the session was closed under the watcher; re-opening", slog.String("code", string(ev.Error.Code)))
			w.goWriter("re-open", func() { w.reopen(s) })
		}
		// The wire flag says whether the CHILD will exit (4.4.9); the
		// grace timer only bounds an adapter that then does not. The
		// classification itself is by code (4.3), on the exit status.
		return !ev.Error.Retryable
	}
	return false
}

// offer runs one message through the pipeline and wakes the injector.
func (w *watcher) offer(m protocol.MessageEnvelope) {
	d := w.pipeline.Offer(m)
	w.log.Debug("message offered",
		slog.String("message_id", d.MessageID),
		slog.String("outcome", string(d.Outcome)),
		slog.String("reason", d.Reason),
		slog.Bool("ack", d.Ack),
		slog.String("dropped", d.Dropped),
		slog.String("sender_session_id", m.Sender.SessionID))
	if arrivedNow(d) {
		w.sound.arrived()
		w.banner.arrived()
	}
	if d.Ack {
		w.injector.queueAck(d.MessageID)
	}
	w.injector.kickNow()
}

// arrivedNow says whether an Offer decision is a message reaching this
// session for the first time (cards 35 and 36): queued for injection — but not a
// released message a redelivery re-offers, which the pipeline marks
// "released" and which was announced when it was held — or newly held
// ("policy_hold"; a redelivery of a held id says "already_held"). A
// duplicate, a pending re-offer, a refusal, a rate limit and a deferral
// are not arrivals, and a release goes through pipeline.Release, never
// here.
func arrivedNow(d inbound.Decision) bool {
	if d.Outcome == inbound.OutcomeQueued {
		return d.Reason != "released"
	}
	return d.Outcome == inbound.OutcomeHeld && d.Reason == "policy_hold"
}

// commandLoop is the session's command writer: acks as they become
// pending, heartbeats when requested, then the close, in one goroutine.
//
// On the stdin path ONE heartbeat is outstanding at a time: a heartbeat
// that comes due while the child has not answered the last one is held
// and written the moment the answer arrives (or, once the unanswered one
// is older than heartbeatAnswerWait, when the next one comes due), so a
// child that persists heartbeats
// slower than they are requested never accumulates stale ones in its
// stdin pipe. Measured 2026-09-11 on macOS under a whole-tree `go test
// -race` (an F_FULLFSYNC storm; the fs adapter's heartbeat is two of them
// under the store lock, 0.15-5 s each): 25-52 heartbeats written against
// 1-23 answered, the exit path's `close` queued behind the backlog past
// its 1 s budget (closed_at never written; TestRefuseNeverPostsOrAcks
// five times), and the child's gapless re-lock behind the backlog
// starving a concurrent `message send` past the 10 s lock timeout. Acks
// and the close are never held: they go out as before.
func (w *watcher) commandLoop(ctx context.Context, s *session) {
	defer close(s.done)
	var (
		outstanding bool      // a stdin heartbeat awaits its answer
		sentAt      time.Time // when it was written
		wanted      bool      // a heartbeat came due meanwhile
		answerWait  = w.heartbeatAnswerWait(s)
	)
	send := func() {
		if s.heartbeatsStopped.Load() {
			return
		}
		w.heartbeat(s)
		if s.stdinCommands {
			outstanding, sentAt = true, time.Now()
		}
		// The board's page, beside the heartbeat and never on this writer.
		w.page.due(w.deps.Clock(), w.heartbeatInterval(s), w.log, nil)
		// And the board itself, exchanged with the team's server.
		w.board.due()
	}
	for {
		// The close wins over anything else that is ready.
		select {
		case <-s.closeReq:
			w.sendClose(s)
			return
		default:
		}
		select {
		case <-ctx.Done():
			return
		case <-s.closeReq:
			w.sendClose(s)
			return
		case <-w.injector.ackReady:
			w.sendAcks(s)
		case cursor := <-s.boardReq:
			if err := s.watch.BoardFollow(cursor); err != nil {
				w.log.Debug("board_follow not written", adlog.Err(err))
			}
		case <-s.hbAnswered:
			outstanding = false
			if wanted {
				wanted = false
				send()
			}
		case <-s.hbReq:
			if outstanding && time.Since(sentAt) < answerWait {
				w.log.Debug("heartbeat deferred; the last one is unanswered")
				wanted = true
				continue
			}
			if outstanding {
				w.log.Debug("heartbeat unanswered within the lease; the next one goes out")
			}
			send()
		}
	}
}

// sendAcks sends every pending ack in ONE command: on the child's stdin
// when the adapter takes commands there, else one `message ack` call with
// the 3 s budget. A failure keeps the ids for a later batch (the next
// queued ack or the next attempt re-signals; no hot retry).
func (w *watcher) sendAcks(s *session) {
	ids := w.injector.takeAcks()
	if len(ids) == 0 {
		return
	}
	var err error
	if s.stdinCommands {
		err = s.watch.Ack(ids)
	} else {
		ctx, cancel := context.WithTimeout(context.Background(), adapterclient.WatchRequestTimeout)
		_, err = w.client.Ack(ctx, w.sessionID, &protocol.AckRequest{MessageIDs: ids})
		cancel()
	}
	if err != nil {
		w.log.Warn("ack failed; kept for a later batch", slog.Int("ids", len(ids)), adlog.Err(err))
		w.injector.requeueAcks(ids)
		return
	}
	w.log.Info("ack sent", slog.Int("ids", len(ids)), slog.Bool("stdin", s.stdinCommands))
}

// sendClose closes the Brigade session: a `close` command on the child's
// stdin (the child exits 0 by itself), else `session close` with the
// budget the exit path chose.
func (w *watcher) sendClose(s *session) {
	if s.stdinCommands {
		if err := s.watch.Close(); err != nil {
			w.log.Warn("close command not written", adlog.Err(err))
			return
		}
		// What tells a close that was asked for and not answered within its
		// budget from one that was never asked for (work item 336).
		w.log.Debug("close command written")
		return
	}
	budget := w.deps.CloseWaitClean
	if w.reasonOfStop() == "claude_gone" {
		budget = w.deps.CloseWaitDeath
	}
	ctx, cancel := context.WithTimeout(context.Background(), budget)
	defer cancel()
	if _, err := w.client.Close(ctx, w.sessionID); err != nil {
		w.log.Warn("session close failed", adlog.Err(err))
		return
	}
	w.log.Info("session closed")
}

// shutdown is the exit path of 6.6 as corrected by E0-5: heartbeats stop
// first (U-21), then `close` on the child's stdin (or `session close`),
// 1 s after a clean stop and 3 s when the Claude process died; then the
// child is closed (a `close` makes it exit 0 by itself; otherwise stdin
// EOF, SIGTERM and SIGKILL after 5 s through Wait).
func (w *watcher) shutdown(s *session, r *attemptResult) {
	r.stopped = true
	r.closed = true
	s.heartbeatsStopped.Store(true)
	reason := w.reasonOfStop()
	budget := w.deps.CloseWaitClean
	if reason == "claude_gone" {
		budget = w.deps.CloseWaitDeath
	}
	w.log.Info("closing the session", slog.String("reason", reason), slog.Duration("budget", budget))
	w.injector.stopDraining()
	s.requestClose()

	// Let the child end its stream on its own within the budget; events
	// that still arrive are dropped unacknowledged (the server redelivers).
	deadline := time.After(budget)
	for {
		select {
		case _, ok := <-s.watch.Events():
			if !ok {
				w.log.Info("watch child ended after close")
				return
			}
		case <-deadline:
			w.log.Warn("watch child did not end after close; stopping it")
			s.cancel()
			return
		}
	}
}

// stateForLog summarises the pipeline for the exit line.
func (w *watcher) stateForLog() []slog.Attr {
	st := w.pipeline.Stats()
	return []slog.Attr{
		slog.Int("queued", st.Queued), slog.Int("pending", st.Pending), slog.Int("senders", st.Senders),
		slog.Int("deferrals", st.Deferrals), slog.Int("seen", st.Seen), slog.Int("notices", st.Notices),
		slog.Int("held", st.Held),
	}
}

// itemKindForLog names an item for the log.
func itemKindForLog(it inbound.Item) string { return it.Kind.String() }
