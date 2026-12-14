package watch

import (
	"bytes"
	"errors"
	"log/slog"
	"strings"
	"sync"
	"testing"
	"time"
)

// The watcher's side of the board's page (work item 501, ADR 0047): a
// check at most once per heartbeat interval, one at a time, a failure
// logged once for each reason, and nothing at all for a team with no
// board.
func TestBoardPageAtTheHeartbeat(t *testing.T) {
	t.Parallel()
	if p := newBoardPage("/state", "", "team"); p != nil || p.due(time.Now(), time.Second, slog.Default(), nil) {
		t.Fatal("a team with no board has a page to check")
	}

	var (
		mu    sync.Mutex
		calls int
		fail  error
		gate  = make(chan struct{})
		held  bool
	)
	p := &boardPage{stateDir: "/state", folder: "/state/boards/x", team: "team", refresh: func(_, _, _ string, _ time.Time) (bool, error) {
		mu.Lock()
		calls++
		wait, err := held, fail
		mu.Unlock()
		if wait {
			<-gate
		}
		return err == nil, err
	}}
	var logs bytes.Buffer
	log := slog.New(slog.NewTextHandler(&logs, &slog.HandlerOptions{Level: slog.LevelDebug}))
	every := 30 * time.Second
	at := time.Date(2026, 12, 13, 12, 0, 0, 0, time.UTC)
	run := func(now time.Time) bool {
		t.Helper()
		var wg sync.WaitGroup
		wg.Add(1)
		started := p.due(now, every, log, wg.Done)
		if started {
			wg.Wait()
		}
		return started
	}

	if !run(at) {
		t.Fatal("the first heartbeat did not check")
	}
	if run(at.Add(10 * time.Second)) {
		t.Fatal("checked again within the interval")
	}
	if !run(at.Add(every)) {
		t.Fatal("did not check after the interval")
	}

	// One at a time: a check still running when the next is due is not
	// joined by a second.
	mu.Lock()
	held = true
	mu.Unlock()
	var wg sync.WaitGroup
	wg.Add(1)
	if !p.due(at.Add(2*every), every, log, wg.Done) {
		t.Fatal("did not start")
	}
	if p.due(at.Add(4*every), every, log, nil) {
		t.Fatal("a second check started beside a running one")
	}
	close(gate)
	wg.Wait()
	mu.Lock()
	held = false
	mu.Unlock()

	// A failure is said once for its reason, again when the reason
	// changes, and after a success anew.
	mu.Lock()
	fail = errors.New("permission denied")
	mu.Unlock()
	for i := range 3 {
		run(at.Add(time.Duration(5+i) * every))
	}
	mu.Lock()
	fail = errors.New("the rename was refused")
	mu.Unlock()
	run(at.Add(9 * every))
	mu.Lock()
	fail = nil
	mu.Unlock()
	run(at.Add(10 * every))
	mu.Lock()
	fail = errors.New("permission denied")
	mu.Unlock()
	run(at.Add(11 * every))
	if n := strings.Count(logs.String(), "the board's page was not written again"); n != 3 {
		t.Fatalf("%d warnings, want 3 (two reasons, then the first again after a success):\n%s", n, logs.String())
	}
	mu.Lock()
	defer mu.Unlock()
	if calls != 9 {
		t.Fatalf("%d checks, want 9", calls)
	}
}
