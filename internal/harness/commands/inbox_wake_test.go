//go:build !windows

package commands

import (
	"context"
	"errors"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/inbound"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/procutil"
	"github.com/appshapes/brigade/internal/protocol"
	"github.com/appshapes/brigade/internal/testutil"
)

type wakeCall struct {
	argv []string
	env  []string
}

type wakeFixture struct {
	t         *testing.T
	root      string
	stateDir  string
	convID    string
	sessionID string
	key       int
	hostPID   int
	env       []string
	sink      string
}

func newWakeFixture(t *testing.T) *wakeFixture {
	t.Helper()
	root := t.TempDir()
	stateDir := filepath.Join(root, ".local", "state", "brigade")
	const convID = "503ea697-f737-41f1-82d3-168f4fbc2c00"
	const sessionID = "sess-agy-wake-1"
	const key = 1612762679
	hostPID := testutil.NewSleeper(t)

	store := sessionmap.Store{StateDir: stateDir}
	m := sessionmap.ByPID{
		ClaudePID: key, ClaudeSessionID: convID, BrigadeSessionID: sessionID,
		TeamRef: "team-1", TeamName: "ops", SessionName: "agy-worker",
		Inbound: protocol.InboundAccept, FrameLevel: "open", TeamKey: "work",
		ConfigDir: "/c", AdapterCommand: []string{}, Harness: string(config.HostAntigravity),
		HostProcessPID: hostPID,
	}
	if err := store.WriteByPID(&m); err != nil {
		t.Fatal(err)
	}
	if err := store.WriteByHost(string(config.HostAntigravity), convID, &sessionmap.ByHost{HostPID: key, BrigadeSessionID: sessionID}); err != nil {
		t.Fatal(err)
	}
	env := []string{
		"HOME=" + root,
		"PATH=/usr/bin:/bin",
		"XDG_STATE_HOME=/nowhere",
		"BRIGADE_PROFILE=must-not-leak",
		config.AntigravitySessionIDVar + "=" + convID,
		envAgyLSAddress + "=127.0.0.1:43210",
		envAgyCSRFToken + "=secret-csrf-token-value",
		envAgyAgentAPIExe + "=/usr/local/bin/agy",
	}
	return &wakeFixture{
		t: t, root: root, stateDir: stateDir, convID: convID, sessionID: sessionID,
		key: key, hostPID: hostPID, env: env,
		sink: inbound.NewSinkPath(stateDir, sessionID, time.Date(2026, 12, 12, 10, 0, 0, 0, time.UTC)),
	}
}

func (wf *wakeFixture) appendMessage(id, secretBody string) {
	wf.t.Helper()
	if err := os.MkdirAll(filepath.Dir(wf.sink), 0o700); err != nil {
		wf.t.Fatal(err)
	}
	rec := `{"ts":"2026-12-12T10:00:00Z","frame":` + string(mustJSONString("<brigade-message message-id=\""+id+"\">"+secretBody+"</brigade-message>")) + `,"message_id":"` + id + `","sender_session_id":"s-other"}` + "\n"
	f, err := os.OpenFile(wf.sink, os.O_CREATE|os.O_APPEND|os.O_WRONLY, 0o600)
	if err != nil {
		wf.t.Fatal(err)
	}
	defer func() { _ = f.Close() }()
	if _, err := f.WriteString(rec); err != nil {
		wf.t.Fatal(err)
	}
}

// TestInboxWakeWakesWithFixedNoticeAndNoMessageTextOnArgv: each unread
// arrival wakes the session once with the fixed notice (never message text
// or sender names on argv), forwards allow-listed Antigravity vars without
// BRIGADE_*, does not repeat while unread, and wakes again after drain or on
// a later arrival (work item 533).
func TestInboxWakeWakesWithFixedNoticeAndNoMessageTextOnArgv(t *testing.T) {
	t.Parallel()
	wf := newWakeFixture(t)

	var (
		mu        sync.Mutex
		calls     []wakeCall
		failFirst atomic.Bool
	)
	sentCh := make(chan wakeCall, 8)
	runWake := func(_ context.Context, argv, env []string) error {
		c := wakeCall{argv: slices.Clone(argv), env: slices.Clone(env)}
		mu.Lock()
		calls = append(calls, c)
		mu.Unlock()
		if len(argv) >= 3 && argv[1] == "agentapi" && argv[2] == "send-message" {
			if failFirst.CompareAndSwap(true, false) {
				return errors.New("transient ls busy")
			}
			sentCh <- c
		}
		return nil
	}

	out := &syncBuffer{}
	errBuf := &syncBuffer{}
	stop := make(chan struct{})
	done := make(chan error, 1)
	go func() {
		done <- Inbox(Invocation{
			Args: []string{"wake"}, Environ: wf.env, Out: out, Err: errBuf, LogLevel: "info",
			Deps: Deps{
				Getppid:      func() int { return wf.hostPID },
				WakeRun:      runWake,
				WakePoll:     15 * time.Millisecond,
				WakeSettle:   25 * time.Millisecond,
				WakeLiveness: 40 * time.Millisecond,
				WakeStop:     stop,
			},
		}, InboxOptions{})
	}()

	// Wait for the startup probe and started line.
	deadline := time.Now().Add(followHangCatcher)
	for !strings.Contains(out.String(), WakeStartedLine) {
		if time.Now().After(deadline) {
			t.Fatalf("waker did not start; out=%q err=%q", out.String(), errBuf.String())
		}
		time.Sleep(10 * time.Millisecond)
	}

	// Verify startup probe ran get-conversation-metadata.
	mu.Lock()
	if len(calls) != 1 || !slices.Equal(calls[0].argv, []string{"/usr/local/bin/agy", "agentapi", "get-conversation-metadata", wf.convID}) {
		t.Fatalf("startup probe calls = %+v", calls)
	}
	mu.Unlock()

	// Append a sensitive teammate message.
	const bodyText = "CONFIDENTIAL_TEAMMATE_PAYLOAD_XYZ"
	wf.appendMessage("msg-1", bodyText)

	var first wakeCall
	select {
	case first = <-sentCh:
	case <-time.After(followHangCatcher):
		t.Fatalf("waker did not fire send-message; out=%q err=%q", out.String(), errBuf.String())
	}

	wantArgv := []string{"/usr/local/bin/agy", "agentapi", "send-message", "--title", WakeTitle, wf.convID, WakeNotice}
	if !slices.Equal(first.argv, wantArgv) {
		t.Fatalf("send-message argv = %q, want %q", first.argv, wantArgv)
	}
	for _, arg := range first.argv {
		if strings.Contains(arg, bodyText) || strings.Contains(arg, "msg-1") {
			t.Fatalf("teammate text or message id leaked onto argv: %q", arg)
		}
	}
	hasLS, hasCSRF, hasBrigade := false, false, false
	for _, e := range first.env {
		if e == envAgyLSAddress+"=127.0.0.1:43210" {
			hasLS = true
		}
		if e == envAgyCSRFToken+"=secret-csrf-token-value" {
			hasCSRF = true
		}
		if strings.HasPrefix(e, "BRIGADE_") {
			hasBrigade = true
		}
	}
	if !hasLS || !hasCSRF || hasBrigade {
		t.Fatalf("child env wrong: hasLS=%v hasCSRF=%v hasBrigade=%v env=%q", hasLS, hasCSRF, hasBrigade, first.env)
	}
	if strings.Contains(errBuf.String(), "secret-csrf-token-value") {
		t.Fatalf("CSRF token leaked into stderr log: %q", errBuf.String())
	}

	// While msg-1 is still undrained, no second wake is sent.
	select {
	case dup := <-sentCh:
		t.Fatalf("duplicate wake for undrained message: %q", dup.argv)
	case <-time.After(120 * time.Millisecond):
	}

	// Simulate PreInvocation draining msg-1, then a second message arriving.
	if got, err := inbound.DrainNew(wf.stateDir, wf.sessionID); err != nil || !strings.Contains(got, bodyText) {
		t.Fatalf("DrainNew = %q %v", got, err)
	}
	// Let the waker observe the empty unread state before msg-2 arrives, and
	// inject one transient send-message error to verify retry backoff.
	time.Sleep(50 * time.Millisecond)
	failFirst.Store(true)
	wf.appendMessage("msg-2", "SECOND_PAYLOAD")
	select {
	case second := <-sentCh:
		if !slices.Equal(second.argv, wantArgv) {
			t.Fatalf("second wake argv = %q", second.argv)
		}
	case <-time.After(followHangCatcher):
		t.Fatal("waker did not wake for msg-2")
	}

	close(stop)
	select {
	case err := <-done:
		if err != nil {
			t.Fatalf("waker returned error on stop: %v", err)
		}
	case <-time.After(followHangCatcher):
		t.Fatal("waker did not stop")
	}
}

// TestInboxWakeSecondInstanceDoesNothing: a second `brigade inbox wake` for
// the same session exits 0 immediately without probing or waking (work item 533).
func TestInboxWakeSecondInstanceDoesNothing(t *testing.T) {
	t.Parallel()
	wf := newWakeFixture(t)

	out1 := &syncBuffer{}
	stop := make(chan struct{})
	done := make(chan error, 1)
	go func() {
		done <- Inbox(Invocation{
			Args: []string{"wake"}, Environ: wf.env, Out: out1,
			Deps: Deps{
				Getppid:      func() int { return wf.hostPID },
				WakeRun:      func(_ context.Context, _, _ []string) error { return nil },
				WakePoll:     20 * time.Millisecond,
				WakeSettle:   10 * time.Millisecond,
				WakeLiveness: 50 * time.Millisecond,
				WakeStop:     stop,
			},
		}, InboxOptions{})
	}()

	deadline := time.Now().Add(followHangCatcher)
	for !strings.Contains(out1.String(), WakeStartedLine) {
		if time.Now().After(deadline) {
			t.Fatalf("first waker did not start: %q", out1.String())
		}
		time.Sleep(10 * time.Millisecond)
	}

	var secondCalls atomic.Int32
	out2 := &syncBuffer{}
	err := Inbox(Invocation{
		Args: []string{"wake"}, Environ: wf.env, Out: out2,
		Deps: Deps{
			Getppid: func() int { return wf.hostPID },
			WakeRun: func(_ context.Context, _, _ []string) error {
				secondCalls.Add(1)
				return nil
			},
			WakeLiveness: 50 * time.Millisecond,
		},
	}, InboxOptions{})
	if err != nil {
		t.Fatalf("second waker returned error: %v", err)
	}
	if secondCalls.Load() != 0 {
		t.Fatalf("second waker ran %d agentapi calls, want 0", secondCalls.Load())
	}
	if strings.TrimSpace(out2.String()) != WakeAlreadyRunningLine {
		t.Fatalf("second waker stdout = %q, want %q", out2.String(), WakeAlreadyRunningLine)
	}

	close(stop)
	select {
	case err := <-done:
		if err != nil {
			t.Fatalf("first waker exit: %v", err)
		}
	case <-time.After(followHangCatcher):
		t.Fatal("first waker did not stop on WakeStop")
	}
}

// TestInboxWakeStandsAsideForAnotherProcess: a conversation open in two agy
// processes is woken by the waker of the process its map names, and only by
// that one. The other neither ends (agy would start a turn to report it) nor
// wakes, and wakes again when the map comes back to it (work item 533).
func TestInboxWakeStandsAsideForAnotherProcess(t *testing.T) {
	t.Parallel()
	wf := newWakeFixture(t)
	store := sessionmap.Store{StateDir: wf.stateDir}
	m, err := store.ReadByPID(wf.key)
	if err != nil {
		t.Fatal(err)
	}
	hostA, hostB := wf.hostPID, testutil.NewSleeper(t)
	nameHost := func(pid int) {
		t.Helper()
		m.HostProcessPID = pid
		if err := store.WriteByPID(m); err != nil {
			t.Fatal(err)
		}
	}
	woken := make(chan string, 8)
	stop := make(chan struct{})
	done := make(chan error, 2)
	start := func(name string, host int) *syncBuffer {
		out := &syncBuffer{}
		go func() {
			done <- Inbox(Invocation{
				Args: []string{"wake"}, Environ: wf.env, Out: out,
				Deps: Deps{
					Getppid: func() int { return host },
					WakeRun: func(_ context.Context, argv, _ []string) error {
						if argv[2] == "send-message" {
							woken <- name
						}
						return nil
					},
					WakePoll: 10 * time.Millisecond, WakeSettle: time.Millisecond,
					WakeLiveness: 20 * time.Millisecond, WakeStop: stop,
				},
			}, InboxOptions{})
		}()
		testutil.Eventually(t, followHangCatcher, 10*time.Millisecond, func() bool { return strings.Contains(out.String(), WakeStartedLine) })
		return out
	}
	wantWake := func(name, id string) {
		t.Helper()
		// Longer than a liveness check, so that the lock has changed hands.
		time.Sleep(200 * time.Millisecond)
		wf.appendMessage(id, "body")
		select {
		case got := <-woken:
			if got != name {
				t.Fatalf("%s was woken by the waker of %s, want %s", id, got, name)
			}
		case <-time.After(followHangCatcher):
			t.Fatalf("%s woke nobody", id)
		}
		select {
		case got := <-woken:
			t.Fatalf("%s was woken a second time, by the waker of %s", id, got)
		case <-time.After(150 * time.Millisecond):
		}
		if _, err := inbound.DrainNew(wf.stateDir, wf.sessionID); err != nil {
			t.Fatal(err)
		}
	}

	outA := start("A", hostA)
	wantWake("A", "m1")
	nameHost(hostB)
	// A waker that A's agent starts only now is refused: it would take the
	// lock in B's name and wake through A's address.
	err = Inbox(Invocation{Args: []string{"wake"}, Environ: wf.env, Deps: Deps{
		Getppid: func() int { return hostA },
		WakeRun: func(context.Context, []string, []string) error { t.Error("a late waker called agy"); return nil },
	}}, InboxOptions{})
	var perr *protocol.Error
	if !errors.As(err, &perr) || perr.Details["reason"] != "waker_other_process" {
		t.Fatalf("a waker started late in the other process: %v", err)
	}
	outB := start("B", hostB)
	wantWake("B", "m2")
	nameHost(hostA)
	wantWake("A", "m3")
	for _, out := range []*syncBuffer{outA, outB} {
		if strings.TrimSpace(out.String()) != WakeStartedLine {
			t.Fatalf("a waker ended or said more than its first line: %q", out.String())
		}
	}
	// With no map at all, both stand aside.
	if err := store.DeleteByPID(wf.key); err != nil {
		t.Fatal(err)
	}
	time.Sleep(200 * time.Millisecond)
	wf.appendMessage("m4", "body")
	select {
	case got := <-woken:
		t.Fatalf("the waker of %s woke a session that is gone", got)
	case err := <-done:
		t.Fatalf("a waker ended with the session's map: %v", err)
	case <-time.After(200 * time.Millisecond):
	}
	close(stop)
	for range 2 {
		if err := <-done; err != nil {
			t.Fatal(err)
		}
	}
}

// TestInboxWakeStopsWhenHostProcessExits: when the agy host process dies
// (Lookup reports !Exists), the waker exits 0 cleanly (work item 533).
func TestInboxWakeStopsWhenHostProcessExits(t *testing.T) {
	t.Parallel()
	wf := newWakeFixture(t)

	var alive atomic.Bool
	alive.Store(true)
	lookup := func(pid int) (procutil.Info, error) {
		if pid == wf.hostPID {
			return procutil.Info{Exists: alive.Load(), StartToken: "host-token-1"}, nil
		}
		return procutil.Lookup(pid)
	}

	out := &syncBuffer{}
	done := make(chan error, 1)
	go func() {
		done <- Inbox(Invocation{
			Args: []string{"wake"}, Environ: wf.env, Out: out,
			Deps: Deps{
				Getppid:      func() int { return wf.hostPID },
				Lookup:       lookup,
				WakeRun:      func(_ context.Context, _, _ []string) error { return nil },
				WakePoll:     20 * time.Millisecond,
				WakeSettle:   10 * time.Millisecond,
				WakeLiveness: 25 * time.Millisecond,
			},
		}, InboxOptions{})
	}()

	deadline := time.Now().Add(followHangCatcher)
	for !strings.Contains(out.String(), WakeStartedLine) {
		if time.Now().After(deadline) {
			t.Fatalf("waker did not start: %q", out.String())
		}
		time.Sleep(10 * time.Millisecond)
	}

	alive.Store(false)
	select {
	case err := <-done:
		if err != nil {
			t.Fatalf("waker error after host exit: %v", err)
		}
	case <-time.After(followHangCatcher):
		t.Fatal("waker did not exit after host process died")
	}
	if !strings.Contains(out.String(), WakeEndedLine) {
		t.Fatalf("output missing ended line: %q", out.String())
	}
}

// TestInboxWakeProbeFailureAndValidation: sandboxed probe failure fails fast
// and releases the lock; invalid invocations are refused cleanly (work item 533).
func TestInboxWakeProbeFailureAndValidation(t *testing.T) {
	t.Parallel()
	wf := newWakeFixture(t)

	// Probe fails (e.g., inside sandbox): fails fast with CodeConfig/waker_unreachable
	// and redacts CSRF token if echoed in the error.
	errBuf := &syncBuffer{}
	err := Inbox(Invocation{
		Args: []string{"wake"}, Environ: wf.env, Err: errBuf,
		Deps: Deps{
			Getppid: func() int { return wf.hostPID },
			WakeRun: func(_ context.Context, _, _ []string) error {
				return errors.New("dial tcp [::1]:43210: operation not permitted token=secret-csrf-token-value")
			},
		},
	}, InboxOptions{})
	var perr *protocol.Error
	if !errors.As(err, &perr) || perr.Code != protocol.CodeConfig || perr.Details["reason"] != "waker_unreachable" {
		t.Fatalf("sandbox probe error = %v, want config/waker_unreachable", err)
	}
	if strings.Contains(errBuf.String(), "secret-csrf-token-value") {
		t.Fatalf("CSRF token leaked in stderr: %q", errBuf.String())
	}

	// Lock was released after failed probe: a subsequent waker can start.
	out := &syncBuffer{}
	stop := make(chan struct{})
	done := make(chan error, 1)
	go func() {
		done <- Inbox(Invocation{
			Args: []string{"wake"}, Environ: wf.env, Out: out,
			Deps: Deps{
				Getppid:      func() int { return wf.hostPID },
				WakeRun:      func(_ context.Context, _, _ []string) error { return nil },
				WakePoll:     20 * time.Millisecond,
				WakeSettle:   10 * time.Millisecond,
				WakeLiveness: 50 * time.Millisecond,
				WakeStop:     stop,
			},
		}, InboxOptions{})
	}()
	deadline := time.Now().Add(followHangCatcher)
	for !strings.Contains(out.String(), WakeStartedLine) {
		if time.Now().After(deadline) {
			t.Fatalf("retry after failed probe did not start: %q", out.String())
		}
		time.Sleep(10 * time.Millisecond)
	}
	close(stop)
	<-done

	// Refusals: extra arg, outside session, missing LS/CSRF env, wrong host.
	if err := Inbox(Invocation{Args: []string{"wake", "extra"}, Environ: wf.env}, InboxOptions{}); !isCodeErr(err, protocol.CodeUsage) {
		t.Fatalf("extra arg err = %v", err)
	}
	if err := Inbox(Invocation{Args: []string{"wake"}, Environ: []string{"HOME=" + wf.root}}, InboxOptions{}); !isCodeErr(err, protocol.CodeConfig) {
		t.Fatalf("outside session err = %v", err)
	}
	if err := Inbox(Invocation{Args: []string{"wake"}, Environ: []string{"HOME=" + wf.root, "CLAUDE_PID=1234"}}, InboxOptions{}); !isCodeErr(err, protocol.CodeUsage) {
		t.Fatalf("claude host err = %v", err)
	}
	noTokenEnv := []string{"HOME=" + wf.root, config.AntigravitySessionIDVar + "=" + wf.convID}
	if err := Inbox(Invocation{Args: []string{"wake"}, Environ: noTokenEnv}, InboxOptions{}); !isCodeErr(err, protocol.CodeConfig) {
		t.Fatalf("missing LS/CSRF err = %v", err)
	}
}

// TestInboxWakeHoldsOffWhileTurnIsActive: messages arriving while PreInvocation
// has marked a turn active do not trigger redundant agentapi wakes; once Stop
// clears the marker, an undrained message wakes the session cleanly (work item 533).
func TestInboxWakeHoldsOffWhileTurnIsActive(t *testing.T) {
	t.Parallel()
	wf := newWakeFixture(t)

	sentCh := make(chan wakeCall, 4)
	out := &syncBuffer{}
	stop := make(chan struct{})
	done := make(chan error, 1)
	go func() {
		done <- Inbox(Invocation{
			Args: []string{"wake"}, Environ: wf.env, Out: out,
			Deps: Deps{
				Getppid: func() int { return wf.hostPID },
				WakeRun: func(_ context.Context, argv, env []string) error {
					if len(argv) >= 3 && argv[1] == "agentapi" && argv[2] == "send-message" {
						sentCh <- wakeCall{argv: slices.Clone(argv), env: slices.Clone(env)}
					}
					return nil
				},
				WakePoll:     15 * time.Millisecond,
				WakeSettle:   25 * time.Millisecond,
				WakeLiveness: 50 * time.Millisecond,
				WakeStop:     stop,
			},
		}, InboxOptions{})
	}()

	deadline := time.Now().Add(followHangCatcher)
	for !strings.Contains(out.String(), WakeStartedLine) {
		if time.Now().After(deadline) {
			t.Fatalf("waker did not start: %q", out.String())
		}
		time.Sleep(10 * time.Millisecond)
	}

	inbound.MarkTurnActive(wf.stateDir, wf.sessionID)
	wf.appendMessage("busy-1", "during turn")
	wf.appendMessage("busy-2", "still during turn")
	select {
	case c := <-sentCh:
		t.Fatalf("waker fired while turn was active: %q", c.argv)
	case <-time.After(150 * time.Millisecond):
	}

	// Clearing turn-active while messages remain undrained wakes once.
	inbound.ClearTurnActive(wf.stateDir, wf.sessionID)
	select {
	case <-sentCh:
	case <-time.After(followHangCatcher):
		t.Fatal("waker did not wake after turn-active cleared with unread messages")
	}

	close(stop)
	select {
	case err := <-done:
		if err != nil {
			t.Fatalf("waker exit: %v", err)
		}
	case <-time.After(followHangCatcher):
		t.Fatal("waker did not exit")
	}
}

// TestInboxWakeRespectsAntigravityWakeOption: when antigravity_wake is "off"
// or invalid in antigravity-options.json, `brigade inbox wake` refuses at
// startup without invoking agentapi, and an already-running waker stops at
// its liveness check when the option is switched off (work item 533).
func TestInboxWakeRespectsAntigravityWakeOption(t *testing.T) {
	t.Parallel()
	writeOpt := func(t *testing.T, home, body string) {
		t.Helper()
		dir := filepath.Join(home, ".config", "brigade")
		if err := os.MkdirAll(dir, 0o700); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(filepath.Join(dir, config.AntigravityOptionsFile), []byte(body), 0o600); err != nil {
			t.Fatal(err)
		}
	}

	for _, tc := range []struct {
		name string
		body string
	}{
		{name: "off", body: `{"antigravity_wake":"off"}`},
		{name: "invalid_bool", body: `{"antigravity_wake":false}`},
		{name: "invalid_word", body: `{"antigravity_wake":"NEVER-ECHO-SECRET"}`},
		{name: "invalid_null", body: `{"antigravity_wake":null}`},
		{name: "invalid_array", body: `{"antigravity_wake":["off"]}`},
		{name: "invalid_object", body: `{"antigravity_wake":{"enabled":false}}`},
		{name: "invalid_json_unquoted_off", body: `{"antigravity_wake": off}`},
	} {
		t.Run("startup_"+tc.name, func(t *testing.T) {
			t.Parallel()
			wf := newWakeFixture(t)
			writeOpt(t, wf.root, tc.body)
			var called atomic.Bool
			err := Inbox(Invocation{
				Args: []string{"wake"}, Environ: wf.env,
				Deps: Deps{
					Getppid: func() int { return wf.hostPID },
					WakeRun: func(_ context.Context, _, _ []string) error {
						called.Store(true)
						return nil
					},
				},
			}, InboxOptions{})
			var perr *protocol.Error
			if !errors.As(err, &perr) || perr.Code != protocol.CodeConfig || perr.Details["reason"] != "waker_disabled" {
				t.Fatalf("startup err = %v, want config/waker_disabled", err)
			}
			if strings.Contains(perr.Message, "NEVER-ECHO-SECRET") {
				t.Fatalf("error echoed option value: %q", perr.Message)
			}
			if called.Load() {
				t.Fatal("waker invoked agentapi despite antigravity_wake off/invalid")
			}
		})
	}

	t.Run("running_obeys_the_switch", func(t *testing.T) {
		t.Parallel()
		wf := newWakeFixture(t)
		out := &syncBuffer{}
		var wakes atomic.Int32
		done := make(chan error, 1)
		stop := make(chan struct{})
		go func() {
			done <- Inbox(Invocation{
				Args: []string{"wake"}, Environ: wf.env, Out: out,
				Deps: Deps{
					Getppid: func() int { return wf.hostPID },
					WakeRun: func(_ context.Context, argv, _ []string) error {
						if len(argv) >= 3 && argv[1] == "agentapi" && argv[2] == "send-message" {
							wakes.Add(1)
						}
						return nil
					},
					WakePoll:     15 * time.Millisecond,
					WakeSettle:   25 * time.Millisecond,
					WakeLiveness: 30 * time.Millisecond,
					WakeStop:     stop,
				},
			}, InboxOptions{})
		}()

		deadline := time.Now().Add(followHangCatcher)
		for !strings.Contains(out.String(), WakeStartedLine) {
			if time.Now().After(deadline) {
				t.Fatalf("waker did not start: %q", out.String())
			}
			time.Sleep(10 * time.Millisecond)
		}

		// Off while it runs: it wakes nothing, and does not end, because agy
		// would start a turn to report that. On again: it wakes.
		writeOpt(t, wf.root, `{"antigravity_wake":"off"}`)
		wf.appendMessage("m1", "body")
		select {
		case err := <-done:
			t.Fatalf("the waker ended when it was switched off: %v", err)
		case <-time.After(300 * time.Millisecond):
		}
		if wakes.Load() != 0 {
			t.Fatalf("%d wakes while switched off", wakes.Load())
		}
		writeOpt(t, wf.root, `{"antigravity_wake":"on"}`)
		testutil.Eventually(t, followHangCatcher, 10*time.Millisecond, func() bool { return wakes.Load() == 1 })
		// Off and on again: the same message is not announced twice.
		writeOpt(t, wf.root, `{"antigravity_wake":"off"}`)
		time.Sleep(150 * time.Millisecond)
		writeOpt(t, wf.root, `{"antigravity_wake":"on"}`)
		time.Sleep(300 * time.Millisecond)
		if wakes.Load() != 1 {
			t.Fatalf("one message was announced %d times", wakes.Load())
		}
		close(stop)
		if err := <-done; err != nil {
			t.Fatalf("waker exit: %v", err)
		}
	})
}

func isCodeErr(err error, want protocol.Code) bool {
	var perr *protocol.Error
	return errors.As(err, &perr) && perr.Code == want
}
