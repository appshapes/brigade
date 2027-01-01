package watch

import (
	"context"
	"log/slog"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"sync"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/harness/boardexchange"
	"github.com/appshapes/brigade/internal/protocol"
	"github.com/appshapes/brigade/internal/testutil"
)

// hangs ends a wait for what has to come: no claim of how fast it comes.
const hangs = 30 * time.Second

// A boardOnServer is a team's board as a server keeps it: its cursor is the
// count of what was read.
type boardOnServer struct {
	mu     sync.Mutex
	files  []protocol.BoardChange
	err    error
	reads  int
	pushed int
}

func (s *boardOnServer) BoardPush(_ context.Context, req *protocol.BoardPush) (*protocol.BoardPushResult, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.err != nil {
		return nil, s.err
	}
	s.pushed++
	res := &protocol.BoardPushResult{}
	for _, c := range req.Changes {
		if slices.Contains(s.files, c) {
			res.Known = append(res.Known, c.Path)
			continue
		}
		s.files = append(s.files, c)
		res.Accepted = append(res.Accepted, c.Path)
	}
	return res, nil
}

func (s *boardOnServer) BoardChanges(_ context.Context, req *protocol.BoardChangesRequest) (*protocol.BoardChangesResult, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.reads++
	if s.err != nil {
		return nil, s.err
	}
	from, _ := strconv.Atoi(req.After)
	return &protocol.BoardChangesResult{Changes: slices.Clone(s.files[from:]), Cursor: strconv.Itoa(len(s.files))}, nil
}

func (s *boardOnServer) add(n int) protocol.BoardChange {
	s.mu.Lock()
	defer s.mu.Unlock()
	c := protocol.BoardChange{Path: boardRel(n), Content: strconv.Itoa(n)}
	s.files = append(s.files, c)
	return c
}

func (s *boardOnServer) fail(err error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.err = err
}

func (s *boardOnServer) counts() (reads, files int) {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.reads, len(s.files)
}

func boardRel(n int) string {
	return "lists/" + strconv.Itoa(1_000_000_000 + n)[1:] + "-1767225600000-00000001.json"
}

// A boardCase is one watcher's goroutine with a session whose child is this
// test: what it is told to follow is read from the session.
type boardCase struct {
	t      *testing.T
	place  boardexchange.Place
	server *boardOnServer
	b      *boardExchange
	s      *session
	clock  *settableClock
	end    func()
}

func newBoardCase(t *testing.T, place boardexchange.Place, server *boardOnServer, stdinCommands bool) *boardCase {
	t.Helper()
	c := &boardCase{t: t, place: place, server: server, clock: &settableClock{now: time.Date(2026, 12, 23, 12, 0, 0, 0, time.UTC)}}
	c.b = newBoardExchange(place, server, slog.New(slog.NewTextHandler(t.Output(), &slog.HandlerOptions{Level: slog.LevelDebug})), c.clock.Now)
	c.b.wake = 5 * time.Millisecond
	c.s = newSession(nil, func() {}, stdinCommands, false, nil)
	ctx, cancel := context.WithCancel(t.Context())
	done := make(chan struct{})
	go func() { defer close(done); c.b.loop(ctx) }()
	c.end = sync.OnceFunc(func() { cancel(); <-done })
	t.Cleanup(c.end)
	return c
}

func boardPlace(t *testing.T) boardexchange.Place {
	t.Helper()
	dir := t.TempDir()
	return boardexchange.Place{Folder: filepath.Join(dir, "boards", "b"), StateDir: dir, TeamKey: "k"}
}

// follows waits until the child is told to follow from the cursor.
func (c *boardCase) follows(want string) {
	c.t.Helper()
	select {
	case got := <-c.s.boardReq:
		if got != want {
			c.t.Fatalf("the child follows from %q, want %q", got, want)
		}
	case <-time.After(hangs):
		c.t.Fatalf("the child is never told to follow from %q", want)
	}
}

func (c *boardCase) has(want ...int) {
	c.t.Helper()
	testutil.Eventually(c.t, hangs, 5*time.Millisecond, func() bool {
		found, _ := filepath.Glob(filepath.Join(c.place.Folder, "lists", "*.json"))
		if len(found) != len(want) {
			return false
		}
		for _, n := range want {
			if raw, err := os.ReadFile(filepath.Join(c.place.Folder, filepath.FromSlash(boardRel(n)))); err != nil || string(raw) != strconv.Itoa(n) {
				return false
			}
		}
		return true
	})
}

func (c *boardCase) write(n int) {
	c.t.Helper()
	path := filepath.Join(c.place.Folder, filepath.FromSlash(boardRel(n)))
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		c.t.Fatal(err)
	}
	if err := os.WriteFile(path, []byte(strconv.Itoa(n)), 0o600); err != nil {
		c.t.Fatal(err)
	}
}

// TestTheBoardIsReadThenFollowed: an empty machine reads the board whole
// and has the child follow from there; an event is written; one that says
// there is more has the rest read and the child told again.
func TestTheBoardIsReadThenFollowed(t *testing.T) {
	t.Parallel()
	server := &boardOnServer{}
	server.add(1)
	c := newBoardCase(t, boardPlace(t), server, true)
	c.b.tell(boardTask{ready: c.s})
	c.follows("1")
	c.has(1)

	two := server.add(2)
	c.b.tell(boardTask{event: &protocol.WatchBoard{Changes: []protocol.BoardChange{two}, Cursor: "2"}})
	c.has(1, 2)

	server.add(3)
	server.add(4)
	c.b.tell(boardTask{event: &protocol.WatchBoard{Cursor: "2", More: true}})
	c.follows("4")
	c.has(1, 2, 3, 4)

	// Another child, after a drop: it follows from here.
	c.b.tell(boardTask{ready: c.s})
	c.follows("4")
}

// TestACommandsWordIsActedOnAtOnce: a command whose push failed leaves word,
// and the holder pushes without waiting for the heartbeat.
func TestACommandsWordIsActedOnAtOnce(t *testing.T) {
	t.Parallel()
	server := &boardOnServer{}
	c := newBoardCase(t, boardPlace(t), server, true)
	c.b.tell(boardTask{ready: c.s})
	c.follows("0")
	c.write(1)
	if err := c.place.Wake(); err != nil {
		t.Fatal(err)
	}
	testutil.Eventually(t, hangs, 5*time.Millisecond, func() bool { _, n := server.counts(); return n == 1 })
}

// TestAnotherWatcherTakesOver: of two watchers of one machine one asks the
// server; the other does from the heartbeat after its end.
func TestAnotherWatcherTakesOver(t *testing.T) {
	t.Parallel()
	place := boardPlace(t)
	one, two := &boardOnServer{}, &boardOnServer{}
	first := newBoardCase(t, place, one, true)
	first.b.tell(boardTask{ready: first.s})
	first.follows("0")
	second := newBoardCase(t, place, two, true)
	second.b.tell(boardTask{ready: second.s})
	second.b.due()
	time.Sleep(50 * time.Millisecond)
	if n, _ := two.counts(); n != 0 {
		t.Fatal("two watchers of one machine exchange one board")
	}
	first.end()
	// Again and again, as a heartbeat does: a child this process is just
	// forking for another test may still hold the lock's descriptor.
	testutil.Eventually(t, hangs, 5*time.Millisecond, func() bool {
		second.b.due()
		return len(second.s.boardReq) == 1
	})
	second.follows("0")
	two.add(1)
	second.b.tell(boardTask{event: &protocol.WatchBoard{Changes: two.files[:1], Cursor: "1"}})
	second.has(1)
}

// TestABoardThatCouldNotBeReadIsReadAtTheNextHeartbeat, and one that a
// server turns out not to keep is asked for no more.
func TestABoardThatCouldNotBeReadIsReadAtTheNextHeartbeat(t *testing.T) {
	t.Parallel()
	server := &boardOnServer{err: &protocol.Error{Code: protocol.CodeUnavailable, Message: "away"}}
	server.files = []protocol.BoardChange{{Path: boardRel(1), Content: "1"}}
	c := newBoardCase(t, boardPlace(t), server, true)
	c.b.tell(boardTask{ready: c.s})
	testutil.Eventually(t, hangs, 5*time.Millisecond, func() bool { n, _ := server.counts(); return n == 1 })
	server.fail(nil)
	c.b.due()
	c.follows("1")
	c.has(1)

	server.fail(&protocol.Error{Code: protocol.CodeConfig, Message: "none", Details: map[string]string{"reason": protocol.ReasonServerLacksBoard}})
	c.b.tell(boardTask{event: &protocol.WatchBoard{Cursor: "1", More: true}})
	testutil.Eventually(t, hangs, 5*time.Millisecond, func() bool { n, _ := server.counts(); return n == 3 })
	c.b.due()
	c.b.tell(boardTask{ready: c.s})
	time.Sleep(50 * time.Millisecond)
	if n, _ := server.counts(); n != 3 {
		t.Fatalf("a server that keeps no boards was asked %d times more", n-3)
	}
	// Nobody is kept from asking by it, and with the next child it asks.
	c.takesTheLock()
	server.fail(nil)
	c.s = newSession(nil, func() {}, true, false, nil)
	c.b.tell(boardTask{ready: c.s})
	c.follows("1")
}

// TestNothingIsWrittenPastAnAnswerThatWasNot: after an event that could not
// be written, a full disk above all, the ones that come later are left
// alone, since each would move the cursor past it; the next heartbeat reads
// from where the last whole answer ended.
func TestNothingIsWrittenPastAnAnswerThatWasNot(t *testing.T) {
	t.Parallel()
	server := &boardOnServer{}
	server.add(1)
	c := newBoardCase(t, boardPlace(t), server, true)
	c.b.tell(boardTask{ready: c.s})
	c.follows("1")
	c.has(1)

	server.add(2)
	three := server.add(3)
	c.b.tell(boardTask{event: &protocol.WatchBoard{Changes: []protocol.BoardChange{{Path: "../outside", Content: "2"}}, Cursor: "2"}})
	c.b.tell(boardTask{event: &protocol.WatchBoard{Changes: []protocol.BoardChange{three}, Cursor: "3"}})
	c.b.due()
	c.follows("3")
	c.has(1, 2, 3)

	// And what comes after that is written again.
	four := server.add(4)
	c.b.tell(boardTask{event: &protocol.WatchBoard{Changes: []protocol.BoardChange{four}, Cursor: "4"}})
	c.has(1, 2, 3, 4)
}

// takesTheLock fails the test unless the lock is free in a while.
func (c *boardCase) takesTheLock() {
	c.t.Helper()
	testutil.Eventually(c.t, hangs, 5*time.Millisecond, func() bool {
		x, err := boardexchange.Take(c.place, c.server, slog.New(slog.DiscardHandler))
		if err != nil {
			return false
		}
		x.Release()
		return true
	})
}

// TestTheLockIsFreeWhileNoChildFollows: when the watch child has ended, a
// command on this machine reads the board itself, until the next child is
// ready.
func TestTheLockIsFreeWhileNoChildFollows(t *testing.T) {
	t.Parallel()
	c := newBoardCase(t, boardPlace(t), &boardOnServer{}, true)
	c.b.tell(boardTask{ready: c.s})
	c.follows("0")
	c.b.tell(boardTask{ended: c.s})
	c.b.due()
	c.takesTheLock()
	time.Sleep(20 * time.Millisecond)
	c.takesTheLock()
	c.s = newSession(nil, func() {}, true, false, nil)
	c.b.tell(boardTask{ready: c.s})
	testutil.Eventually(t, hangs, 5*time.Millisecond, func() bool {
		c.b.due()
		return len(c.s.boardReq) == 1
	})
	c.follows("0")
	c.b.tell(boardTask{event: &protocol.WatchBoard{Changes: []protocol.BoardChange{c.server.add(1)}, Cursor: "1"}})
	c.has(1)
}

// TestAnAdapterWithoutStdinCommandsIsReadAtEachHeartbeat: nothing follows
// for it, so each check reads.
func TestAnAdapterWithoutStdinCommandsIsReadAtEachHeartbeat(t *testing.T) {
	t.Parallel()
	server := &boardOnServer{}
	c := newBoardCase(t, boardPlace(t), server, false)
	c.b.tell(boardTask{ready: c.s})
	testutil.Eventually(t, hangs, 5*time.Millisecond, func() bool { n, _ := server.counts(); return n >= 1 })
	server.add(1)
	c.b.due()
	c.has(1)
	if len(c.s.boardReq) != 0 {
		t.Error("an adapter that reads no stdin was told to follow")
	}
}

// TestEveryFileIsReadOnceAnHour: a file somebody changed by hand has the
// server's content again after the hourly check, which also has the child
// follow anew.
func TestEveryFileIsReadOnceAnHour(t *testing.T) {
	t.Parallel()
	server := &boardOnServer{}
	server.add(1)
	c := newBoardCase(t, boardPlace(t), server, true)
	c.b.tell(boardTask{ready: c.s})
	c.follows("1")
	c.has(1)
	// Told again, the child is answered once the first check has ended.
	c.b.tell(boardTask{ready: c.s})
	c.follows("1")
	path := filepath.Join(c.place.Folder, filepath.FromSlash(boardRel(1)))
	if err := os.WriteFile(path, []byte("9"), 0o600); err != nil {
		t.Fatal(err)
	}
	c.b.due()
	time.Sleep(50 * time.Millisecond)
	if raw, _ := os.ReadFile(path); string(raw) != "9" {
		t.Fatal("a heartbeat's check read the files")
	}
	c.clock.mu.Lock()
	c.clock.now = c.clock.now.Add(boardDeepEvery)
	c.clock.mu.Unlock()
	c.b.due()
	c.follows("1")
	c.has(1)
}

// TestATeamWithNoExchangeHasNoGoroutine: the nil one takes every call.
func TestATeamWithNoExchangeHasNoGoroutine(t *testing.T) {
	t.Parallel()
	var none *boardExchange
	none.due()
	none.tell(boardTask{event: &protocol.WatchBoard{}})
}
