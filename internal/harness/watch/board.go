package watch

import (
	"context"
	"errors"
	"log/slog"
	"sync"
	"time"

	adlog "github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/harness/adapterclient"
	"github.com/appshapes/brigade/internal/harness/boardexchange"
	"github.com/appshapes/brigade/internal/protocol"
)

// The watcher's exchange of the team's board with the team's Brigade server
// (work item 584, ADR 0058). Every watcher of a team that exchanges its
// board runs this goroutine, and one of a machine's does the exchange: the
// one that holds boardexchange's lock. The others try for it at each of
// their heartbeats, so one takes over when the holder ends, however it
// ended. A watcher whose watch child has ended gives the lock up until
// the next one is ready, because nothing tells it meanwhile what is new.
//
// The holder follows the board on the message watch it has anyway: the
// child's next long poll waits for the board too, and what is new comes as
// a `board` event. It checks the folder against what the server has when it
// begins, at each heartbeat, and as soon as a command says that a push of
// its own did not get through.

// boardDeepEvery is how often a check reads every file of the board and
// asks the child to follow anew, beside the names a check compares at each
// heartbeat.
const boardDeepEvery = time.Hour

// boardWakeEvery is how often the holder looks whether a command left word:
// one stat of one file.
const boardWakeEvery = time.Second

// A boardTask is one thing the goroutine is told, in the order it was.
type boardTask struct {
	ready *session             // a watch child is ready
	ended *session             // it has ended
	event *protocol.WatchBoard // what the child said of the board
}

// boardExchange is that goroutine's state. A nil one is a team that does
// not exchange its board, and every method of it does nothing.
type boardExchange struct {
	place  boardexchange.Place
	client boardexchange.Client
	log    *slog.Logger
	clock  func() time.Time
	wake   time.Duration

	mu    sync.Mutex
	queue []boardTask
	beat  bool
	more  chan struct{} // capacity 1: there is something in the queue

	// The rest is the goroutine's own.
	x      *boardexchange.Exchange
	cur    *session
	gone   bool // cur has ended
	failed bool // the last answer was not taken in whole: the next check reads
	off    bool // the server keeps no boards after all
	deep   time.Time
	said   string // the last failure's text, said once
}

func newBoardExchange(place boardexchange.Place, client boardexchange.Client, log *slog.Logger, clock func() time.Time) *boardExchange {
	return &boardExchange{place: place, client: client, log: log, clock: clock, wake: boardWakeEvery, more: make(chan struct{}, 1)}
}

func (b *boardExchange) tell(t boardTask) {
	if b == nil {
		return
	}
	b.mu.Lock()
	b.queue = append(b.queue, t)
	b.mu.Unlock()
	b.signal()
}

// due asks for the heartbeat's check. Two that wait are one.
func (b *boardExchange) due() {
	if b == nil {
		return
	}
	b.mu.Lock()
	b.beat = true
	b.mu.Unlock()
	b.signal()
}

func (b *boardExchange) signal() {
	select {
	case b.more <- struct{}{}:
	default:
	}
}

// take is the queue as it stands, and whether a check is due.
func (b *boardExchange) take() ([]boardTask, bool) {
	b.mu.Lock()
	defer b.mu.Unlock()
	tasks, beat := b.queue, b.beat
	b.queue, b.beat = nil, false
	return tasks, beat
}

// loop runs until ctx ends, and gives the lock up then.
func (b *boardExchange) loop(ctx context.Context) {
	defer func() {
		if b.x != nil {
			b.x.Release()
		}
	}()
	wake := time.NewTicker(b.wake)
	defer wake.Stop()
	var woken time.Time
	for {
		select {
		case <-ctx.Done():
			return
		case <-wake.C:
			if b.x == nil {
				continue
			}
			if at := b.place.Woken(); at.After(woken) {
				woken = at
				b.check(ctx, false)
			}
		case <-b.more:
			tasks, beat := b.take()
			for _, t := range tasks {
				if ctx.Err() != nil {
					return
				}
				switch {
				case t.ready != nil:
					// A server that kept no boards may be another build by
					// the time another child reaches it.
					b.off = b.off && b.cur == t.ready
					b.cur, b.gone = t.ready, false
					b.begin(ctx)
				case t.ended != nil:
					// Nothing says any more what is new. The lock goes, so
					// that another watcher, or a command, reads for itself.
					if b.cur == t.ended {
						b.gone = true
						b.letGo()
					}
				default:
					b.event(ctx, t.event)
				}
			}
			if beat {
				if b.x == nil {
					b.begin(ctx)
				} else {
					b.check(ctx, false)
				}
			}
		}
	}
}

// letGo gives the lock up until begin takes it again.
func (b *boardExchange) letGo() {
	if b.x != nil {
		b.x.Release()
	}
	b.x, b.failed, b.deep = nil, false, time.Time{}
}

// begin takes the lock if it is free, and has the child of now follow the
// board from where this machine is.
func (b *boardExchange) begin(ctx context.Context) {
	if b.off || b.cur == nil || b.gone {
		return
	}
	if b.x != nil {
		b.follow()
		return
	}
	x, err := boardexchange.Take(b.place, b.client, b.log)
	if errors.Is(err, boardexchange.ErrHeld) {
		return
	}
	if err != nil {
		b.fail(ctx, "the team's board cannot be exchanged", err)
		return
	}
	b.x = x
	b.log.Info("this session exchanges the team's board for this machine")
	if x.Whole() {
		// Following first: what is new comes while the folder is checked.
		b.follow()
	}
	b.check(ctx, true)
}

// follow has the child say what the board has after this machine's cursor.
// An adapter that takes no commands on its stdin says nothing by itself,
// and each check reads instead.
func (b *boardExchange) follow() {
	if b.cur.stdinCommands {
		b.cur.followBoard(b.x.Cursor())
	}
}

// event takes in what the child said. A child ends its following with an
// event that says there is more: the rest is read here, and the child is
// told where to go on from.
func (b *boardExchange) event(ctx context.Context, e *protocol.WatchBoard) {
	if b.x == nil || b.failed || b.off {
		return
	}
	if err := b.x.Apply(e.Changes, e.Cursor, e.More, e.Reset); err != nil {
		b.failed = true
		b.fail(ctx, "what is new on the team's board could not be written", err)
		return
	}
	b.log.Debug("the team's board moved", slog.Int("changes", len(e.Changes)), slog.Bool("more", e.More), slog.Bool("reset", e.Reset))
	if e.More {
		if !b.read(ctx) {
			return
		}
	}
	if e.More || e.Reset {
		// A board read from the start says what this machine has and the
		// server does not.
		b.check(ctx, false)
	}
}

// read reads to the end and has the child follow from there.
func (b *boardExchange) read(ctx context.Context) bool {
	rctx, cancel := context.WithTimeout(ctx, boardReadTimeout)
	defer cancel()
	if err := b.x.Read(rctx); err != nil {
		b.failed = true
		b.fail(ctx, "the team's board could not be read to its end", err)
		return false
	}
	b.failed = false
	b.follow()
	return true
}

// boardReadTimeout bounds one reading or one check: a board at its caps
// takes many requests, and a server that hangs holds none of them for long.
const boardReadTimeout = 2 * time.Minute

// check is one check of the folder, a deep one when asked and every
// boardDeepEvery.
func (b *boardExchange) check(ctx context.Context, deep bool) {
	if b.x == nil || b.off {
		return
	}
	now := b.clock()
	deep = deep || now.Sub(b.deep) >= boardDeepEvery
	again := deep && !b.deep.IsZero() // the hourly one, and not the first
	if b.failed || !b.x.Whole() || !b.cur.stdinCommands {
		if !b.read(ctx) {
			return
		}
	}
	cctx, cancel := context.WithTimeout(ctx, boardReadTimeout)
	defer cancel()
	before := b.x.Cursor()
	if err := b.x.Check(cctx, now, deep); err != nil {
		b.failed = !b.x.Whole()
		b.fail(ctx, "the team's board could not be checked against the server's", err)
		return
	}
	if deep {
		b.deep = now
	}
	if again || b.x.Cursor() != before {
		b.follow()
	}
	b.said = ""
}

// fail says a failure once, and again when it is another. A server that
// keeps no boards ends the exchange for this session; anything else the
// next heartbeat tries again. ctx is the goroutine's own: a call that the
// session's end cut short is no failure.
func (b *boardExchange) fail(ctx context.Context, what string, err error) {
	if ctx.Err() != nil {
		return
	}
	var perr *protocol.Error
	if errors.As(err, &perr) && perr.Code == protocol.CodeConfig && perr.Details["reason"] == protocol.ReasonServerLacksBoard {
		b.off = true
		b.letGo()
		b.log.Warn("the team's server keeps no boards; this session exchanges none", adlog.Err(err))
		return
	}
	if text := what + ": " + err.Error(); text != b.said {
		b.said = text
		b.log.Warn(what+"; the next heartbeat tries again", adlog.Err(err))
	}
}

// boardClient is the watcher's adapter client with each command under the
// budget of a request.
type boardClient struct{ c *adapterclient.Client }

func (b boardClient) BoardPush(ctx context.Context, req *protocol.BoardPush) (*protocol.BoardPushResult, error) {
	ctx, cancel := context.WithTimeout(ctx, adapterclient.DefaultTimeout)
	defer cancel()
	return b.c.BoardPush(ctx, req)
}

func (b boardClient) BoardChanges(ctx context.Context, req *protocol.BoardChangesRequest) (*protocol.BoardChangesResult, error) {
	ctx, cancel := context.WithTimeout(ctx, adapterclient.DefaultTimeout)
	defer cancel()
	return b.c.BoardChanges(ctx, req)
}
