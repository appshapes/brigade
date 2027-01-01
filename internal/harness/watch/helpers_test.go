//go:build !windows

package watch_test

import (
	"bufio"
	"bytes"
	"context"
	"encoding/json/jsontext"
	"encoding/json/v2"
	"errors"
	"fmt"
	"io"
	"io/fs"
	"math"
	"math/big"
	"math/rand/v2"
	"os"
	"os/exec"
	"path/filepath"
	"reflect"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/cli"
	"github.com/appshapes/brigade/internal/harness/adapterclient"
	"github.com/appshapes/brigade/internal/harness/backoff"
	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/frame"
	"github.com/appshapes/brigade/internal/harness/inbound"
	"github.com/appshapes/brigade/internal/harness/notice"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/harness/watch"
	"github.com/appshapes/brigade/internal/limits"
	"github.com/appshapes/brigade/internal/protocol"
	"github.com/appshapes/brigade/internal/testutil"
	"github.com/appshapes/brigade/internal/testutil/fakeadapter"
	"github.com/appshapes/brigade/internal/testutil/fakesock"
)

// Hang catchers, never performance bounds (plan 7.3).
const (
	waitLong  = 60 * time.Second
	waitShort = 30 * time.Second
	pollEvery = 10 * time.Millisecond
)

// helperMarker makes this test binary act as another process: the
// watcher itself (`watcher`, for the detachment tests) or a scripted
// adapter that exits with a chosen status on `message watch` (`adapter
// exit=<n>`), which the fake adapter's watch script cannot express.
const helperMarker = "watch-test-helper"

// The two adapter binaries the tests drive as real children, built once.
var (
	fsAdapterBin   string
	fakeAdapterBin string
)

func TestMain(m *testing.M) {
	if len(os.Args) > 2 && os.Args[1] == helperMarker {
		os.Exit(runHelper(os.Args[2], os.Args[3:])) //nolint:forbidigo // the helper IS a process entrypoint
	}
	dir, err := os.MkdirTemp("", "watch-bins-")
	if err != nil {
		panic(err)
	}
	fsAdapterBin = mustBuild(dir, "brigade-adapter-fs", "github.com/appshapes/brigade/cmd/brigade-adapter-fs")
	fakeAdapterBin = mustBuild(dir, "brigade-fake-adapter", "github.com/appshapes/brigade/cmd/brigade-fake-adapter")
	warmExecutable(fsAdapterBin)
	warmExecutable(fakeAdapterBin)
	code := m.Run()
	_ = os.RemoveAll(dir)
	os.Exit(code) //nolint:forbidigo // TestMain owns the process exit
}

// mustBuild compiles a repository binary the way `make build` does
// (CGO_ENABLED=0, -trimpath, no -race), the same shape as testutil.Build
// and adapterclient's helpers: TestMain has no testing.TB for Build.
func mustBuild(dir, name, pkg string) string {
	out := filepath.Join(dir, name)
	//nolint:gosec // G204: the package path is a constant; no shell is involved
	cmd := exec.CommandContext(context.Background(), "go", "build", "-trimpath", "-tags", limits.Tag, "-o", out, pkg)
	cmd.Env = append(os.Environ(), "CGO_ENABLED=0")
	if b, err := cmd.CombinedOutput(); err != nil {
		panic(fmt.Sprintf("building %s: %v\n%s", pkg, err, b))
	}
	return out
}

// warmExecutable runs a freshly built binary once, with no deadline, and
// discards the result. On macOS the FIRST exec of a newly created
// executable is suspended while the system assesses it — measured
// 2026-09-03: 0.2–0.5 s on an idle host and 3–6 s while a whole-tree
// `go test` creates every package's fresh binaries at once — longer than
// the 3 s one-shot budgets (WatchRequestTimeout, DescribeTimeout) the
// real-child tests here exercise (TestOneShotCommandsWithoutStdinCommands
// failed that way in a five-package run). The second exec costs ~10 ms.
func warmExecutable(bin string) {
	//nolint:gosec // G204: a binary this package just built; no shell is involved
	cmd := exec.CommandContext(context.Background(), bin, "describe")
	cmd.Env = []string{"PATH=" + os.Getenv("PATH")}
	_ = cmd.Run()
}

// runHelper is the helper process body. The watcher takes the real
// dependencies, with one exception a leading `close-wait=<duration>`
// argument sets: the exit path's session-close budget (CloseWaitClean and
// CloseWaitDeath). The production 1 s is a performance bound on the fs
// child's close — one store write, measured up to 6.2 s under a
// whole-tree-shaped fsync storm on 2026-09-11 — and the detached test
// asserts closed_at, so the budget must be a hang catcher there.
func runHelper(mode string, rest []string) int {
	switch mode {
	case "watcher":
		deps := watch.RealDeps()
		if len(rest) > 0 && strings.HasPrefix(rest[0], "close-wait=") {
			d, err := time.ParseDuration(strings.TrimPrefix(rest[0], "close-wait="))
			if err != nil {
				return 64
			}
			deps.CloseWaitClean, deps.CloseWaitDeath = d, d
			rest = rest[1:]
		}
		//nolint:forbidigo // the detached watcher under test names the real process streams
		return watch.Run(rest, cli.Streams{In: os.Stdin, Out: os.Stdout, Err: os.Stderr}, os.Environ(), deps)
	case "adapter":
		return helperAdapter(rest)
	default:
		return 64
	}
}

// helperAdapter is a BAP/1 adapter whose `message watch` exits at once
// with the status in its leading `exit=<n>` argument (after an optional
// `ready` event when the argument is `ready-exit=<n>`), or — with a
// leading `record=<file>` — says ready and then records every stdin
// command line it receives in that file, answering each (recordWatch);
// `mute=<file>` is record mode whose heartbeats are never answered;
// `gate=<file>` is the backend that goes away and comes back (gateWatch);
// every other verb is `describe`, answered with a valid document. The
// harness appends `--profile <p> <group> [verb] [flags]` after the fixed
// arguments.
func helperAdapter(argv []string) int {
	if len(argv) == 0 {
		return 64
	}
	spec := argv[0]
	group, verb := "", ""
	for i := 1; i < len(argv); i++ {
		if argv[i] == "--profile" || argv[i] == "--log-level" {
			i++
			continue
		}
		if group == "" {
			group = argv[i]
			continue
		}
		if verb == "" {
			verb = argv[i]
		}
	}
	//nolint:forbidigo // a helper adapter speaks the protocol on the real stdout
	out := os.Stdout
	if group == "describe" {
		env := protocol.Envelope{OK: true, ProtocolVersion: protocol.ProtocolVersion, Result: fakeadapter.DescribeJSON(protocol.ProtocolVersion)}
		b, _ := json.Marshal(&env)
		_, _ = out.Write(append(b, '\n'))
		return 0
	}
	if group == "message" && verb == "watch" {
		kind, value, _ := strings.Cut(spec, "=")
		if kind == "record" || kind == "mute" {
			//nolint:forbidigo // a helper adapter reads the real stdin: it IS the child
			return recordWatch(value, os.Stdin, out, kind == "record")
		}
		if kind == "gate" {
			//nolint:forbidigo // a helper adapter reads the real stdin: it IS the child
			return gateWatch(value, os.Stdin, out)
		}
		code, _ := strconv.Atoi(value)
		if kind == "ready-exit" {
			b, _ := json.Marshal(&protocol.WatchReady{Event: protocol.EventReady, ProtocolVersion: protocol.ProtocolVersion, SessionID: "s1", Mode: protocol.WatchModePolling})
			_, _ = out.Write(append(b, '\n'))
		}
		return code
	}
	env := protocol.Envelope{OK: false, ProtocolVersion: protocol.ProtocolVersion, Error: &protocol.ErrorObject{Code: protocol.CodeInternal, Message: "helper adapter: unscripted verb"}}
	b, _ := json.Marshal(&env)
	_, _ = out.Write(append(b, '\n'))
	return 1
}

// recordWatch is the helper adapter's `message watch` in record mode: a
// ready event (push), then every command line the watcher writes to its
// stdin appended VERBATIM to path — the stdin-command heartbeat path is
// otherwise invisible from outside the child — and answered as the fake
// adapter answers it (acked, heartbeat_ok), until a close command or EOF.
// With answerHeartbeats false a heartbeat is recorded and never answered:
// the child the one-outstanding-heartbeat rule is about.
func recordWatch(path string, stdin io.Reader, out io.Writer, answerHeartbeats bool) int {
	emit := func(v any) {
		if b, err := json.Marshal(v); err == nil {
			_, _ = out.Write(append(b, '\n'))
		}
	}
	emit(&protocol.WatchReady{Event: protocol.EventReady, ProtocolVersion: protocol.ProtocolVersion, SessionID: "s1", Mode: protocol.WatchModePush})
	sc := bufio.NewScanner(stdin)
	sc.Buffer(make([]byte, 0, 64<<10), 4<<20)
	for sc.Scan() {
		line := bytes.TrimSpace(sc.Bytes())
		if len(line) == 0 {
			continue
		}
		if f, err := os.OpenFile(path, os.O_CREATE|os.O_WRONLY|os.O_APPEND, 0o600); err == nil { //nolint:gosec // G703: the record path is the test's own argument
			_, _ = f.Write(append(append([]byte{}, line...), '\n'))
			_ = f.Close()
		}
		var cmd protocol.WatchCommand
		if err := json.Unmarshal(line, &cmd); err != nil {
			continue
		}
		switch cmd.Type {
		case protocol.CommandAck:
			emit(&protocol.WatchAcked{Event: protocol.EventAcked, MessageIDs: append([]string{}, cmd.MessageIDs...), Unknown: []string{}})
		case protocol.CommandHeartbeat:
			if !answerHeartbeats {
				continue
			}
			now := time.Now().UTC()
			emit(&protocol.WatchHeartbeatOK{Event: protocol.EventHeartbeatOK, SessionID: "s1", State: protocol.SessionStateActive, LeaseUntil: now.Add(90 * time.Second), ServerTime: now})
		case protocol.CommandClose:
			return 0
		}
	}
	return 0
}

// gateWatch is the helper adapter's `message watch` behind a gate file: a
// backend that goes away and comes back, which neither the fake adapter's
// script nor a fixed exit status can express. While the file is missing
// the child exits 9 (`unavailable`) at once. While it exists the child
// says ready, emits the file's lines as events — a test writes there the
// message events it wants delivered — answers stdin commands as record
// mode does, and exits 9 the moment the file is removed.
func gateWatch(path string, stdin io.Reader, out io.Writer) int {
	events, err := os.ReadFile(path) //nolint:gosec // G703: the gate path is the test's own argument
	if err != nil {
		return protocol.CodeUnavailable.Exit()
	}
	emit := func(v any) {
		if b, merr := json.Marshal(v); merr == nil {
			_, _ = out.Write(append(b, '\n'))
		}
	}
	emit(&protocol.WatchReady{Event: protocol.EventReady, ProtocolVersion: protocol.ProtocolVersion, SessionID: "s1", Mode: protocol.WatchModePush})
	for line := range bytes.SplitSeq(events, []byte("\n")) {
		if line = bytes.TrimSpace(line); len(line) > 0 {
			_, _ = out.Write(append(append([]byte{}, line...), '\n'))
		}
	}
	commands := make(chan protocol.WatchCommand)
	go func() {
		defer close(commands)
		sc := bufio.NewScanner(stdin)
		sc.Buffer(make([]byte, 0, 64<<10), 4<<20)
		for sc.Scan() {
			var cmd protocol.WatchCommand
			if json.Unmarshal(bytes.TrimSpace(sc.Bytes()), &cmd) == nil {
				commands <- cmd
			}
		}
	}()
	gone := time.NewTicker(10 * time.Millisecond)
	defer gone.Stop()
	for {
		select {
		case cmd, ok := <-commands:
			if !ok {
				return 0
			}
			switch cmd.Type {
			case protocol.CommandAck:
				emit(&protocol.WatchAcked{Event: protocol.EventAcked, MessageIDs: append([]string{}, cmd.MessageIDs...), Unknown: []string{}})
			case protocol.CommandHeartbeat:
				now := time.Now().UTC()
				emit(&protocol.WatchHeartbeatOK{Event: protocol.EventHeartbeatOK, SessionID: "s1", State: protocol.SessionStateActive, LeaseUntil: now.Add(90 * time.Second), ServerTime: now})
			case protocol.CommandClose:
				return 0
			}
		case <-gone.C:
			if _, serr := os.Stat(path); serr != nil { //nolint:gosec // G703: the gate path is the test's own argument
				return protocol.CodeUnavailable.Exit()
			}
		}
	}
}

// openGate creates the gate file of a `gate=<file>` helper adapter with
// the given event lines, in one rename so a child never reads half of it;
// closeGate removes it.
func openGate(t *testing.T, path string, events ...[]byte) {
	t.Helper()
	tmp := path + ".tmp"
	if err := os.WriteFile(tmp, append(bytes.Join(events, []byte("\n")), '\n'), 0o600); err != nil {
		t.Fatalf("write gate: %v", err)
	}
	if err := os.Rename(tmp, path); err != nil {
		t.Fatalf("open gate: %v", err)
	}
}

func closeGate(t *testing.T, path string) {
	t.Helper()
	if err := os.Remove(path); err != nil {
		t.Fatalf("close gate: %v", err)
	}
}

// recordedHeartbeats parses the heartbeat commands a record-mode helper
// wrote to path, in order; a missing file is none.
func recordedHeartbeats(t *testing.T, path string) []protocol.WatchCommand {
	t.Helper()
	data, err := os.ReadFile(path)
	if err != nil {
		return nil
	}
	var out []protocol.WatchCommand
	for line := range bytes.SplitSeq(data, []byte("\n")) {
		if len(bytes.TrimSpace(line)) == 0 {
			continue
		}
		var cmd protocol.WatchCommand
		if err := json.Unmarshal(line, &cmd); err != nil {
			t.Fatalf("recorded command is not JSON: %q", line)
		}
		if cmd.Type == protocol.CommandHeartbeat {
			out = append(out, cmd)
		}
	}
	return out
}

// helperAdapterArgv is the adapter_command that runs this test binary as
// the helper adapter in the given mode.
func helperAdapterArgv(t *testing.T, mode string) []string {
	t.Helper()
	self, err := os.Executable()
	if err != nil {
		t.Fatalf("os.Executable: %v", err)
	}
	return []string{self, helperMarker, "adapter", mode}
}

// A fixture is one watched Brigade session: the directories, the by-pid
// map, the sleeper standing in for the Claude Code process, the socket
// (nil in sink mode), the messaging token and, with the fs adapter, a
// store holding two principals so a peer can send to the watched session.
type fixture struct {
	t         *testing.T
	dirs      testutil.Dirs
	claudePID int
	sock      *fakesock.Server
	token     string
	sink      string
	// host is the `--host` of a pointed-host fixture (card 107: "codex"),
	// whose map carries that harness and whose watcher has neither socket
	// nor sink; "" otherwise. For such a fixture claudePID is the
	// thread-derived key the map is filed under and hostPID the sleeper
	// standing in for the Codex process (the map's host_process_pid).
	host    string
	hostPID int

	adapterArgv []string
	extraEnv    []string // appended last to environ (a test's override)
	sessionID   string
	teamRef     string
	teamName    string
	inbound     string
	name        string

	// closeWait is the exit path's session-close budget (CloseWaitClean
	// and CloseWaitDeath) for a fixture whose child honours `close` at
	// once — the fs adapter persists it and ends its stream, the helper
	// adapter returns on it — so only a hung child ever reaches the budget
	// and it is a hang catcher. Zero keeps RealDeps' 1 s / 3 s, times
	// limits.Times, for the fake adapter's fixtures. A fake mid-replay
	// reads no stdin until its script ends, so there the budget is what
	// ends the attempt: childHearsNoClose.
	// Measured 2026-09-11 under a whole-tree-shaped fsync storm on macOS:
	// the fs child took up to 6.2 s to persist a close (one store write,
	// two F_FULLFSYNC) against the 1 s production budget, and the abandoned
	// close left closed_at unset (TestRefuseNeverPostsOrAcks five times).
	closeWait time.Duration

	// fs adapter only
	root            string
	owner           *adapterclient.Client
	peer            *adapterclient.Client
	senderSessionID string

	// bodies are the message bodies the cleanup grep must find in no file
	// under the Brigade state directory (P5-9: the pending file never
	// carries a body); the fs store under FSRoot legitimately holds them.
	bodies []string
}

// fixtureOptions tune a fixture.
type fixtureOptions struct {
	sink    bool   // sink mode: no socket, no token
	host    string // queue mode (card 107): `--host <host>`, no socket, no sink
	inbound string // the map's inbound policy; default accept
	pid     int    // the Claude pid; default a fresh sleeper
}

// newFixture lays out the directories, the sleeper and (unless sink) the
// fake socket and a token, and registers the token grep for cleanup: after
// the watcher has exited, no file under any directory the test owns may
// carry the token (U-25's watcher half).
func newFixture(t *testing.T, o fixtureOptions) *fixture {
	t.Helper()
	dirs := testutil.NewDirs(t.TempDir())
	if err := dirs.Mkdir(); err != nil {
		t.Fatalf("mkdir: %v", err)
	}
	fx := &fixture{t: t, dirs: dirs, inbound: o.inbound, name: "receiver", teamRef: "team-1", teamName: "ops"}
	if fx.inbound == "" {
		fx.inbound = protocol.InboundAccept
	}
	fx.claudePID = o.pid
	if fx.claudePID == 0 {
		fx.claudePID = testutil.NewSleeper(t)
	}
	switch {
	case o.host != "":
		fx.host = o.host
		fx.hostPID = fx.claudePID
		fx.claudePID = 1<<30 | 424242
	case o.sink:
		fx.sink = filepath.Join(dirs.Root, "sink.ndjson")
	default:
		fx.sock = fakesock.New(t)
		fx.token = "tok-" + testutil.RunID() + "-" + strconv.Itoa(fx.claudePID)
	}
	// Cleanup runs LIFO: registered here, before any watcher starts, the
	// grep runs after every watcher registered later has been stopped.
	t.Cleanup(func() { fx.assertTokenInNoFile() })
	t.Cleanup(func() { fx.assertBodiesInNoStateFile() })
	return fx
}

// forbidBody registers body for the cleanup grep over the state directory.
func (fx *fixture) forbidBody(body string) { fx.bodies = append(fx.bodies, body) }

// useFake points the fixture at the fake adapter with the given script.
func (fx *fixture) useFake(script fakeadapter.Script) {
	fx.t.Helper()
	fx.adapterArgv = []string{fakeAdapterBin, "--script", writeFakeScript(fx.t, script)}
	fx.sessionID = "s1"
}

// childHearsNoClose gives the watcher's wait for its child at the exit the length it ships with, and not the longer one of the tests' build
// (internal/limits). It is for a test whose made-up adapter is in the middle of its script at the end and reads no `close`: the wait always
// runs out there, and no outcome of the test hangs on its length, so a longer one only makes the test longer. A test that counts the
// one-shot `session close` keeps the long wait, because the same limit ends that call.
func (fx *fixture) childHearsNoClose() {
	fx.closeWait = watch.DefaultCloseWaitClean / limits.Times
}

// useHelper points the fixture at the helper adapter in the given mode.
func (fx *fixture) useHelper(mode string) {
	fx.t.Helper()
	fx.adapterArgv = helperAdapterArgv(fx.t, mode)
	fx.sessionID = "s1"
	fx.closeWait = waitShort
}

// useFS builds the fs store: the owner creates the team and registers the
// watched session; the peer joins with the secret and registers a sender
// session. Each call is made again while the store's lock cannot be had
// (adapterCall).
func (fx *fixture) useFS() {
	t := fx.t
	t.Helper()
	fx.root = fx.dirs.FSRoot
	fx.adapterArgv = []string{fsAdapterBin, "--root", fx.root}
	fx.closeWait = waitShort
	fx.owner = fx.fsClient("default")
	fx.peer = fx.fsClient("peer")

	env := adapterCall(fx, "the fixture's team create", func(ctx context.Context) (*protocol.Envelope, error) {
		return fx.owner.Call(ctx, "team", "create", nil, &protocol.TeamCreateRequest{TeamName: fx.teamName, HumanLabel: "owner@example.com"})
	})
	var created protocol.TeamCreateResult
	if err := json.Unmarshal([]byte(env.Result), &created); err != nil {
		t.Fatalf("team create result: %v", err)
	}
	fx.teamRef = created.TeamRef
	fx.sessionID = fx.register(fx.owner, &protocol.SessionRegistration{
		Harness: "claude-code", HarnessVersion: "test", SessionName: fx.name,
		Activity: protocol.ActivityIdle, Inbound: fx.inbound,
	}).SessionID

	adapterCall(fx, "the fixture's team join", func(ctx context.Context) (*protocol.Envelope, error) {
		return fx.peer.Call(ctx, "team", "join", nil, &protocol.TeamJoinRequest{JoinSecret: created.JoinSecret, HumanLabel: "peer@example.com"})
	})
	fx.senderSessionID = fx.register(fx.peer, &protocol.SessionRegistration{
		Harness: "claude-code", HarnessVersion: "test", SessionName: "sender",
		Activity: protocol.ActivityIdle, Inbound: protocol.InboundAccept,
	}).SessionID
}

// fsClient is a Client on the fs adapter for one profile.
func (fx *fixture) fsClient(profile string) *adapterclient.Client {
	return &adapterclient.Client{
		Adapter:   config.Adapter{Argv: fx.adapterArgv, Source: config.SourceMap},
		Profile:   profile,
		ConfigDir: fx.dirs.BrigadeConfig,
		StateDir:  fx.dirs.BrigadeState,
		Environ:   []string{"PATH=" + os.Getenv("PATH")},
	}
}

// send sends body from the peer's sender session to the watched session
// and returns the message id.
func (fx *fixture) send(body string) string {
	fx.t.Helper()
	return fx.sendWith(body, "")
}

// sendWith is send with an idempotency key, and "" sends with none: a send
// with no key stays one. The send is made again while the store's lock
// cannot be had (adapterCall), which needs no key: the fs adapter takes its
// store's lock once, before it reads or writes anything of a command
// (openStore), so the send that was refused the lock left no message.
func (fx *fixture) sendWith(body, key string) string {
	fx.t.Helper()
	res := adapterCall(fx, "the send to the watched session", func(ctx context.Context) (*protocol.SendResponse, error) {
		return fx.peer.Send(ctx, &protocol.SendRequest{
			SenderSessionID: fx.senderSessionID, RecipientSessionID: fx.sessionID, Body: body, IdempotencyKey: key,
		})
	})
	return res.MessageID
}

// writeMap writes the by-pid map for the sleeper.
func (fx *fixture) writeMap() {
	fx.t.Helper()
	fx.writeMapWith(func(*sessionmap.ByPID) {})
}

// writeMapWith writes the map after applying edit.
func (fx *fixture) writeMapWith(edit func(*sessionmap.ByPID)) {
	fx.t.Helper()
	socket := ""
	if fx.sock != nil {
		socket = fx.sock.Path()
	}
	now := time.Now().UTC()
	m := &sessionmap.ByPID{
		ClaudePID:        fx.claudePID,
		ClaudeSessionID:  "native-1",
		BrigadeSessionID: fx.sessionID,
		TeamRef:          fx.teamRef,
		TeamName:         fx.teamName,
		SessionName:      fx.name,
		Inbound:          fx.inbound,
		FrameLevel:       string(frame.DefaultLevel),
		SocketPath:       socket,
		TeamKey:          "default",
		ConfigDir:        fx.dirs.BrigadeConfig,
		AdapterCommand:   fx.adapterArgv,
		HarnessVersion:   "test",
		Harness:          fx.host,
		HostProcessPID:   fx.hostPID,
		RegisteredAt:     now,
		UpdatedAt:        now,
	}
	edit(m)
	if err := fx.store().WriteByPID(m); err != nil {
		fx.t.Fatalf("write map: %v", err)
	}
}

func (fx *fixture) store() sessionmap.Store {
	return sessionmap.Store{StateDir: fx.dirs.BrigadeState}
}

// environ is the hook-built watcher environment (6.6): PATH, HOME, the
// XDG triple, CLAUDE_CONFIG_DIR, the socket and token (socket mode), and
// the six watcher variables. Nothing of the test process's environment
// but PATH reaches it.
func (fx *fixture) environ(extra ...string) []string {
	fx.t.Helper()
	adapter, err := config.DecodeAdapter(mustEncode(fx.t, fx.adapterArgv))
	if err != nil {
		fx.t.Fatalf("decode adapter: %v", err)
	}
	we := config.WatcherEnv{
		ClaudePID: fx.claudePID, Profile: "default",
		ConfigDir: fx.dirs.BrigadeConfig, StateDir: fx.dirs.BrigadeState,
		Adapter: adapter, TeamInbound: config.Inbound(fx.inbound),
	}
	vars, err := we.Vars()
	if err != nil {
		fx.t.Fatalf("watcher vars: %v", err)
	}
	env := []string{
		"PATH=" + os.Getenv("PATH"),
		"HOME=" + fx.dirs.Home,
		"XDG_CONFIG_HOME=" + fx.dirs.XDGConfig,
		"XDG_STATE_HOME=" + fx.dirs.XDGState,
		"XDG_CACHE_HOME=" + fx.dirs.XDGCache,
		"CLAUDE_CONFIG_DIR=" + fx.dirs.ClaudeConfig,
		"BRIGADE_LOG_LEVEL=debug",
	}
	if fx.sock != nil {
		env = append(env, watch.SocketVar+"="+fx.sock.Path(), watch.TokenVar+"="+fx.token)
	}
	env = append(env, vars...)
	env = append(env, fx.extraEnv...)
	return append(env, extra...)
}

func mustEncode(t *testing.T, argv []string) string {
	t.Helper()
	b, err := json.Marshal(argv)
	if err != nil {
		t.Fatalf("encode argv: %v", err)
	}
	return string(b)
}

// args are the watcher's argv: `--sink <file>` in sink mode, `--host
// <host>` in queue mode.
func (fx *fixture) args() []string {
	switch {
	case fx.sink != "":
		return []string{"--sink", fx.sink}
	case fx.host != "":
		return []string{"--host", fx.host}
	}
	return nil
}

// deps are fast production-shaped dependencies: real process facts, the
// real registry and poster, tiny intervals and schedules so a test runs
// in seconds. The real defaults (the map's heartbeat, 1..30 s restarts) are
// what RealDeps returns and TestRealDeps pins.
func (fx *fixture) deps() watch.Deps {
	return watch.Deps{
		PollInterval:      50 * time.Millisecond,
		HeartbeatInterval: 300 * time.Millisecond,
		// A lease of its own: three of these heartbeats would ask the fs
		// store for one second, and a test that lengthens the heartbeat
		// keeps it up to a third of this (card 53).
		LeaseSeconds:   protocol.LeaseMaxSeconds,
		ReadyTimeout:   waitShort,
		ReplaceWait:    500 * time.Millisecond,
		CloseWaitClean: fx.closeWait,
		CloseWaitDeath: fx.closeWait,
		RestartSchedule: func() *backoff.Schedule {
			return backoff.New(5*time.Millisecond, 40*time.Millisecond, seeded(1))
		},
		InjectSchedule: func() *backoff.Schedule {
			return backoff.New(5*time.Millisecond, 40*time.Millisecond, seeded(2))
		},
	}
}

// seeded is a fixed-seed jitter source: the delays are pinned, not secret.
func seeded(seed uint64) *rand.Rand {
	return rand.New(rand.NewPCG(seed, seed)) //nolint:gosec // G404: jitter for a test schedule, not a secret
}

// A running is one in-process watcher started by start.
type running struct {
	t      *testing.T
	exit   chan int
	stop   chan struct{}
	once   sync.Once
	stdout *bytes.Buffer
	stderr *bytes.Buffer
	// writers is the watcher's live state-directory writer count and
	// liveAtExit is what it read the instant Run returned — the witness of
	// P14-6, asserted by wait at every stop site. The read is on the
	// goroutine that called Run, before the exit code is published, so it
	// is the count AT the return and not a later sample.
	writers    *watch.WriterCount
	liveAtExit int64
	mu         sync.Mutex
	code       int
	done       bool
}

// start runs watch.Run in a goroutine with deps.Stop wired to the handle;
// Cleanup stops it and waits (a hang catcher fails the test).
func (fx *fixture) start(deps watch.Deps, args ...string) *running {
	fx.t.Helper()
	r := &running{t: fx.t, exit: make(chan int, 1), stop: make(chan struct{}), stdout: &bytes.Buffer{}, stderr: &bytes.Buffer{}}
	deps.Stop = r.stop
	if deps.Writers == nil {
		deps.Writers = &watch.WriterCount{}
	}
	r.writers = deps.Writers
	environ := fx.environ()
	go func() {
		code := watch.Run(args, cli.Streams{In: strings.NewReader(""), Out: r.stdout, Err: r.stderr}, environ, deps)
		r.liveAtExit = r.writers.Live()
		r.exit <- code
	}()
	fx.t.Cleanup(func() {
		r.requestStop()
		code := r.wait()
		if out := r.stdout.String(); out != "" {
			fx.t.Errorf("the watcher wrote to stdout: %q", out)
		}
		fx.t.Logf("watcher exit %d; stderr %q", code, r.stderr.String())
	})
	return r
}

// requestStop closes the stop channel once.
func (r *running) requestStop() { r.once.Do(func() { close(r.stop) }) }

// wait blocks until Run returned and returns its exit status.
func (r *running) wait() int {
	r.mu.Lock()
	if r.done {
		defer r.mu.Unlock()
		return r.code
	}
	r.mu.Unlock()
	select {
	case code := <-r.exit:
		r.mu.Lock()
		r.code, r.done = code, true
		r.mu.Unlock()
		r.assertNoLiveWriters()
		return code
	case <-time.After(waitLong):
		r.t.Fatalf("the watcher did not exit within %s", waitLong)
		return -1
	}
}

// exited reports whether Run has returned, without blocking.
func (r *running) exited() bool {
	r.mu.Lock()
	defer r.mu.Unlock()
	if r.done {
		return true
	}
	select {
	case code := <-r.exit:
		r.code, r.done = code, true
		r.assertNoLiveWriters()
		return true
	default:
		return false
	}
}

// assertNoLiveWriters is the P14-6 witness: watch.Run must not return
// while a goroutine of its own can still write under the state directory
// — the shutdown-ordering bug that let a test's own t.TempDir cleanup
// fail with `directory not empty` after the watcher had exited 0. It runs
// at every stop site, adds no wait of its own, and reads the count Run's
// goroutine took AT the return.
func (r *running) assertNoLiveWriters() {
	if n := r.liveAtExit; n != 0 {
		r.t.Errorf("watch.Run returned with %d state-directory writer(s) still live", n)
	}
}

// writersAtExit is the same count, for a test that asserts on it itself.
func (r *running) writersAtExit() int64 { return r.liveAtExit }

// stopAndWait ends the watcher and returns its exit status.
func (r *running) stopAndWait() int {
	r.requestStop()
	return r.wait()
}

// --- files the tests read -------------------------------------------------

func (fx *fixture) logPath() string {
	return filepath.Join(fx.dirs.BrigadeState, "logs", "watcher-"+strconv.Itoa(fx.claudePID)+".log")
}

func (fx *fixture) pidfilePath() string {
	return filepath.Join(fx.dirs.BrigadeState, "watchers", strconv.Itoa(fx.claudePID)+".json")
}

func (fx *fixture) noticePath() string {
	return filepath.Join(fx.dirs.BrigadeState, "state", strconv.Itoa(fx.claudePID)+".notice")
}

// notice is the notice file as the next prompt would print it: one line
// per notice, oldest first, each ended by a newline; "" when there is no
// file. It reads and leaves the file where it is.
func (fx *fixture) notice() string {
	notices, err := notice.Read(fx.noticePath())
	if err != nil {
		return ""
	}
	var b strings.Builder
	for _, n := range notices {
		b.WriteString(n.Text)
		b.WriteByte('\n')
	}
	return b.String()
}

// awaitNotice waits until the session's notice file carries every text,
// and when it gives up says what the notice held.
func awaitNotice(t *testing.T, fx *fixture, text ...string) {
	t.Helper()
	testutil.Await(t, waitShort, pollEvery, fmt.Sprintf("the session's notice with %q", text), func() bool {
		n := fx.notice()
		for _, want := range text {
			if !strings.Contains(n, want) {
				return false
			}
		}
		return true
	}, func() string { return "the notice held " + strconv.Quote(fx.notice()) })
}

// seenPath is the seen file of the fixture's Brigade session (P5-14: keyed
// by the session id, not the pid; the literal join pins the layout
// independently of inbound.SeenPath). Every fixture session id — "s1", or
// the fs adapter's 32 hex — is a safe stem, so the plain branch applies.
func (fx *fixture) seenPath() string {
	return filepath.Join(fx.dirs.BrigadeState, "state", "seen", fx.sessionID+".json")
}

// pendingPath and releasePath are the hold policy's two files for the
// fixture's Brigade session (P5-9: keyed like the seen file; the literal
// join pins the layout independently of inbound.PendingPath).
func (fx *fixture) pendingPath() string {
	return filepath.Join(fx.dirs.BrigadeState, "state", "pending", fx.sessionID+".json")
}

func (fx *fixture) releasePath() string {
	return filepath.Join(fx.dirs.BrigadeState, "state", "release", fx.sessionID+".json")
}

// pendingEntries reads the fixture's pending file; a missing file is nil.
func (fx *fixture) pendingEntries() []inbound.PendingEntry {
	fx.t.Helper()
	f, err := inbound.FilePendingStore{Path: fx.pendingPath(), SessionID: fx.sessionID}.Load()
	if err != nil {
		fx.t.Fatalf("pending file: %v", err)
	}
	return f.Entries
}

// pendingIDs lists the ids of the pending file, oldest first, with a "+"
// suffix on a released one.
func (fx *fixture) pendingIDs() []string {
	fx.t.Helper()
	var ids []string
	for _, e := range fx.pendingEntries() {
		id := e.MessageID
		if e.Released() {
			id += "+"
		}
		ids = append(ids, id)
	}
	return ids
}

// writeRelease writes a release file for sessionID naming ids.
func (fx *fixture) writeRelease(sessionID string, ids ...string) {
	fx.t.Helper()
	if err := inbound.WriteRelease(fx.releasePath(), inbound.ReleaseFile{SessionID: sessionID, MessageIDs: ids, WrittenAt: time.Now().UTC()}); err != nil {
		fx.t.Fatalf("write release: %v", err)
	}
}

// completeLines is data's newline-terminated lines: a watcher appends
// each NDJSON record in one write, so a reader racing it can see at most
// a prefix of the last record, which has no newline yet and is left for
// the next read (the callers poll).
func completeLines(data []byte) [][]byte {
	if i := bytes.LastIndexByte(data, '\n'); i >= 0 {
		data = data[:i+1]
	} else {
		return nil
	}
	var lines [][]byte
	for line := range bytes.SplitSeq(data, []byte("\n")) {
		if len(bytes.TrimSpace(line)) != 0 {
			lines = append(lines, line)
		}
	}
	return lines
}

// logLines parses the watcher log (NDJSON) into maps; a missing log is
// empty, and a record still being written is not yet a line. A number is
// kept as the text the watcher wrote, a jsontext.Value: decoded into an
// `any` it would be a float64, which prints a pid of 1007317 as
// 1.007317e+06 and holds no whole number above 2^53 exactly (work item
// 336). sameLogValue compares one and logInt reads one.
func (fx *fixture) logLines() []map[string]any {
	fx.t.Helper()
	data, err := os.ReadFile(fx.logPath())
	if err != nil {
		return nil
	}
	var out []map[string]any
	for _, line := range completeLines(data) {
		var m map[string]any
		if err := json.Unmarshal(line, &m, logNumbersAsWritten); err != nil {
			fx.t.Fatalf("log line is not JSON: %q", line)
		}
		out = append(out, m)
	}
	return out
}

// logNumbersAsWritten decodes a JSON number that lands in an `any` as its
// own text, where the decoder's choice is a float64.
var logNumbersAsWritten = json.WithUnmarshalers(json.UnmarshalFromFunc(func(dec *jsontext.Decoder, v *any) error {
	if dec.PeekKind() == '0' {
		*v = jsontext.Value(nil)
	}
	return errors.ErrUnsupported // the decoder's own way, into what v now holds
}))

// sameLogValue reports whether a member of a log line is want. A number
// is compared as a number, never as what the two sides print: with a whole
// Go number of any kind exactly, whatever its size and however the log
// wrote it (1007317 and 1.007317e+06 are one number), and with a float as
// the float64 nearest to what the log wrote. A number and a text of its
// digits are not the same, either way round. Anything else, a text or a
// truth value, is the same when both print the same, which is how a named
// string type matches.
func sameLogValue(got, want any) bool {
	number, isNumber := got.(jsontext.Value)
	wanted := reflect.ValueOf(want)
	var whole *big.Rat
	switch {
	case wanted.CanInt():
		whole = new(big.Rat).SetInt64(wanted.Int())
	case wanted.CanUint():
		whole = new(big.Rat).SetUint64(wanted.Uint())
	case wanted.CanFloat():
		written, err := strconv.ParseFloat(string(number), 64)
		return isNumber && err == nil && written == wanted.Float()
	default:
		return !isNumber && fmt.Sprint(got) == fmt.Sprint(want)
	}
	written, ok := new(big.Rat).SetString(string(number))
	return isNumber && ok && written.Cmp(whole) == 0
}

// logInt reads a whole number of a log line, a count or a duration in
// nanoseconds, and 0 for a member the line has not.
func (fx *fixture) logInt(l map[string]any, key string) int64 {
	fx.t.Helper()
	v, has := l[key]
	if !has {
		return 0
	}
	number, _ := v.(jsontext.Value)
	n, err := strconv.ParseInt(string(number), 10, 64)
	if err != nil {
		fx.t.Fatalf("the log's %s is %v, which is no whole number", key, v)
	}
	return n
}

// logCount counts log lines whose msg is msg and whose attributes match
// (sameLogValue).
func (fx *fixture) logCount(msg string, attrs map[string]any) int {
	n := 0
	for _, l := range fx.logLines() {
		if l["msg"] != msg {
			continue
		}
		ok := true
		for k, v := range attrs {
			if !sameLogValue(l[k], v) {
				ok = false
				break
			}
		}
		if ok {
			n++
		}
	}
	return n
}

// logHas reports whether a line with msg and the attributes exists.
func (fx *fixture) logHas(msg string, attrs map[string]any) bool {
	return fx.logCount(msg, attrs) > 0
}

// waitLog polls until logHas is true.
func (fx *fixture) waitLog(msg string, attrs map[string]any) {
	fx.t.Helper()
	what := "the watcher's log line " + strconv.Quote(msg)
	if len(attrs) > 0 {
		what += fmt.Sprintf(" with %v", attrs)
	}
	testutil.Await(fx.t, waitShort, pollEvery, what, func() bool { return fx.logHas(msg, attrs) }, nil)
}

// TestLogCountComparesNumbersAsNumbers is logCount's own test (work item
// 336). A number of the log decoded into an `any` is a float64, which
// prints 1007317 as 1.007317e+06 and holds no whole number above 2^53
// exactly, and the helper compared what the two sides print: on a host
// whose pids had reached a million, TestCodexQueueNothingWhenTheProcessIsGone
// waited 30 s for a `watcher starting` line that was in the log.
func TestLogCountComparesNumbersAsNumbers(t *testing.T) {
	t.Parallel()
	fx := &fixture{t: t, dirs: testutil.NewDirs(t.TempDir()), claudePID: 4242}
	if err := os.MkdirAll(filepath.Dir(fx.logPath()), 0o700); err != nil {
		t.Fatal(err)
	}
	const line = `{"level":"INFO","msg":"watcher starting","host_pid":1007317,"sequence":9223372036854775807,` +
		`"exponent":1.007317e+06,"share":0.25,"exit":0,"name":"1007317","slow":false}` + "\n"
	if err := os.WriteFile(fx.logPath(), []byte(line), 0o600); err != nil {
		t.Fatal(err)
	}
	for _, tc := range []struct {
		name  string
		attrs map[string]any
		want  int
	}{
		{"a pid of a million or more, as an int", map[string]any{"host_pid": 1007317}, 1},
		{"the same pid as an int64", map[string]any{"host_pid": int64(1007317)}, 1},
		{"the same pid as a float64", map[string]any{"host_pid": float64(1007317)}, 1},
		{"the pid beside it", map[string]any{"host_pid": 1007318}, 0},
		{"the largest int64", map[string]any{"sequence": int64(math.MaxInt64)}, 1},
		{"the largest int64 as a uint64", map[string]any{"sequence": uint64(math.MaxInt64)}, 1},
		{"the int64 beside the largest, the same float64", map[string]any{"sequence": int64(math.MaxInt64 - 1)}, 0},
		{"a number the log wrote with an exponent", map[string]any{"exponent": 1007317}, 1},
		{"a fraction", map[string]any{"share": 0.25}, 1},
		{"another fraction", map[string]any{"share": 0.5}, 0},
		{"zero", map[string]any{"exit": 0}, 1},
		{"a text of digits, as text", map[string]any{"name": "1007317"}, 1},
		{"a number is no text", map[string]any{"host_pid": "1007317"}, 0},
		{"a text is no number", map[string]any{"name": 1007317}, 0},
		{"a truth value", map[string]any{"slow": false}, 1},
		{"a member the line has not", map[string]any{"failures": 0}, 0},
		{"every member at once", map[string]any{"host_pid": 1007317, "sequence": int64(math.MaxInt64), "name": "1007317"}, 1},
	} {
		if got := fx.logCount("watcher starting", tc.attrs); got != tc.want {
			t.Errorf("%s: %d line(s) match %v, want %d", tc.name, got, tc.attrs, tc.want)
		}
	}
}

// warnings is the watcher's log lines at warn or above, for a wait that
// gave up on something the watcher was to do.
func (fx *fixture) warnings() string {
	var b strings.Builder
	n := 0
	for _, l := range fx.logLines() {
		if l["level"] == "WARN" || l["level"] == "ERROR" {
			n++
			fmt.Fprintf(&b, "\n  %v", l)
		}
	}
	return fmt.Sprintf("the watcher warned %d times:%s", n, b.String())
}

// adapterCall makes one of a test's own calls to the adapter, and makes it
// again for as long as the adapter answers that its store's lock could not
// be had: `unavailable`, the code a caller tries again on (4.3), with the
// reason `lock_timeout`, under which the adapter did nothing. The fs store's
// lock is waited for ten seconds, and beside other suites a test's own read
// of an inbox ran into that: `receive: timed out waiting for the file lock`
// (work item 336, 2026-11-15). What a test asserts is the answer, not how
// soon the store was free.
//
// Every other error fails the test, and so does a lock that cannot be had
// for longer than a hang catcher. A call the test's own deadline gave up on
// is `unavailable` too, and is not made again: the adapter may have done
// its work by then. (It was made again at first, and a team create that had
// outlasted its thirty seconds was refused the second time, the team being
// there.)
//
// The deadline of one call is the long hang catcher, a minute. It was
// thirty seconds, and a fixture's team create outlasted them twice beside
// other suites (2026-11-15: `team create: adapter did not finish within its
// deadline`). A create takes the store's lock, which nobody else has in a
// store that is being made, and then writes and syncs a handful of files;
// which of them it waited on those runs did not say, the adapter's own
// stderr not being in the failure. It is now: a call that fails names
// itself, says when it was the test's deadline that ended it, and prints
// what the adapter wrote to its log.
func adapterCall[T any](fx *fixture, what string, call func(ctx context.Context) (T, error)) T {
	t := fx.t
	t.Helper()
	deadline := time.Now().Add(waitLong)
	for {
		ctx, cancel := context.WithTimeout(t.Context(), waitLong)
		got, err := call(ctx)
		cancel()
		if err == nil {
			return got
		}
		var perr *protocol.Error
		switch {
		case !errors.As(err, &perr) || perr.Code != protocol.CodeUnavailable:
			t.Fatalf("%s: %v\n%s", what, err, fx.adapterLogs())
		case perr.Details["reason"] == "timeout":
			t.Fatalf("%s did not end within %v, the hang catcher of a test's own call to the adapter: %v\n%s", what, waitLong, err, fx.adapterLogs())
		case perr.Details["reason"] != "lock_timeout" || !time.Now().Before(deadline):
			t.Fatalf("%s: %v (%v)\n%s", what, err, perr.Details, fx.adapterLogs())
		}
		t.Logf("%s: the store's lock could not be had, asked again: %v", what, err)
	}
}

// adapterLogs is what the adapter's children wrote to stderr, which the
// client keeps under the state directory, one file for each profile.
func (fx *fixture) adapterLogs() string {
	paths, _ := filepath.Glob(filepath.Join(fx.dirs.BrigadeState, "logs", "adapter-*.log"))
	var b strings.Builder
	for _, p := range paths {
		data, err := os.ReadFile(p) //nolint:gosec // G304: the test's own directory
		if err != nil {
			continue
		}
		fmt.Fprintf(&b, "%s:\n%s\n", filepath.Base(p), data)
	}
	if b.Len() == 0 {
		return "the adapter's log: nothing"
	}
	return "the adapter's log:\n" + b.String()
}

// TestAdapterCallAsksAgainWhenTheLockCouldNotBeHad is adapterCall's
// positive control: an answer of `unavailable` with the lock's reason is
// asked for again, and the answer that follows is the call's.
func TestAdapterCallAsksAgainWhenTheLockCouldNotBeHad(t *testing.T) {
	t.Parallel()
	asked := 0
	got := adapterCall(&fixture{t: t}, "a call whose first answer is the lock's", func(context.Context) (string, error) {
		if asked++; asked == 1 {
			return "", &protocol.Error{Code: protocol.CodeUnavailable, Message: "timed out waiting for the file lock", Details: map[string]string{"reason": "lock_timeout"}}
		}
		return "answered", nil
	})
	if got != "answered" || asked != 2 {
		t.Fatalf("got %q after %d calls, want the answer after 2", got, asked)
	}
}

// TestAFixturesSendCarriesNoIdempotencyKey is send's own test (work item
// 336). For a while every send of a fixture was given a key of its own, so
// that a send asked again would be one message, and no test of this package
// sent a message the way a session with no key sends one. A send that is
// asked again was refused the store's lock and left nothing (sendWith), so
// it needs no key. The fs store keeps a record of each key a sender used,
// under the sender's session: a send leaves none, and the control, a send
// with a key, leaves one and is the same message when it is asked again.
func TestAFixturesSendCarriesNoIdempotencyKey(t *testing.T) {
	t.Parallel()
	fx := newFixture(t, fixtureOptions{sink: true})
	fx.useFS()
	keys := func() int {
		records, _ := filepath.Glob(filepath.Join(fx.root, "teams", fx.teamRef, "idem", fx.senderSessionID, "*.json"))
		return len(records)
	}
	first, second := fx.send("no key"), fx.send("no key")
	if n := keys(); n != 0 || first == second || len(fx.inboxIDs()) != 2 {
		t.Fatalf("two sends with no key left %d idempotency record(s) and %d message(s), %s and %s; want no record and two messages", n, len(fx.inboxIDs()), first, second)
	}
	keyed := fx.sendWith("a key", "key-1")
	if again := fx.sendWith("a key", "key-1"); keys() != 1 || again != keyed || len(fx.inboxIDs()) != 3 {
		t.Fatalf("the control, a send with a key asked twice, left %d idempotency record(s) and %d message(s), %s and %s; want one record and one more message: the test holds nothing otherwise", keys(), len(fx.inboxIDs()), keyed, again)
	}
}

// refusingOnce is the watcher's way to its adapter (Deps.Spawn) with the
// first call whose arguments carry verb refused, as a backend that is busy
// refuses it; every other call goes to the adapter.
func refusingOnce(verb string) adapterclient.SpawnFunc {
	var refused atomic.Bool
	return func(ctx context.Context, spec adapterkit.SpawnSpec) (*adapterkit.SpawnResult, error) {
		if strings.Contains(strings.Join(spec.Argv, " "), " "+verb) && refused.CompareAndSwap(false, true) {
			return nil, &protocol.Error{Code: protocol.CodeUnavailable, Message: "the backend is busy"}
		}
		return adapterkit.Spawn(ctx, spec)
	}
}

// beforeFirst is the watcher's way to its adapter with do run once, on the
// watcher's own goroutine, before the first call whose arguments carry verb
// goes to the adapter.
func beforeFirst(verb string, do func()) adapterclient.SpawnFunc {
	var once sync.Once
	return func(ctx context.Context, spec adapterkit.SpawnSpec) (*adapterkit.SpawnResult, error) {
		if strings.Contains(strings.Join(spec.Argv, " "), " "+verb) {
			once.Do(do)
		}
		return adapterkit.Spawn(ctx, spec)
	}
}

// register registers a session through client (adapterCall).
func (fx *fixture) register(client *adapterclient.Client, reg *protocol.SessionRegistration) *adapterclient.RegisterResult {
	fx.t.Helper()
	return adapterCall(fx, "the registration of the session "+strconv.Quote(reg.SessionName), func(ctx context.Context) (*adapterclient.RegisterResult, error) {
		return client.Register(ctx, reg)
	})
}

// received is what client receives for the session, at most ten messages
// (adapterCall).
func (fx *fixture) received(client *adapterclient.Client, sessionID string) []protocol.MessageEnvelope {
	fx.t.Helper()
	got := adapterCall(fx, "the read of the messages of session "+sessionID, func(ctx context.Context) (*adapterclient.ReceiveResult, error) {
		return client.Receive(ctx, sessionID, 10)
	})
	return got.Messages
}

// sinkRecords parses the sink file.
type sinkRecord struct {
	TS              time.Time `json:"ts"`
	Frame           string    `json:"frame"`
	MessageID       string    `json:"message_id"`
	SenderSessionID string    `json:"sender_session_id"`
}

func (fx *fixture) sinkRecords() []sinkRecord {
	fx.t.Helper()
	data, err := os.ReadFile(fx.sink)
	if err != nil {
		return nil
	}
	var out []sinkRecord
	for _, line := range completeLines(data) {
		var r sinkRecord
		if err := json.Unmarshal(line, &r); err != nil {
			fx.t.Fatalf("sink line is not JSON: %q", line)
		}
		out = append(out, r)
	}
	return out
}

// --- the fs store ---------------------------------------------------------

// storeIDs lists the message ids under <root>/teams/<team>/<kind>/<sid>/.
func (fx *fixture) storeIDs(kind string) []string {
	fx.t.Helper()
	dir := filepath.Join(fx.root, "teams", fx.teamRef, kind, fx.sessionID)
	entries, err := os.ReadDir(dir)
	if err != nil {
		return nil
	}
	var ids []string
	for _, e := range entries {
		// The fs adapter writes atomically through a `.tmp-` sibling; a
		// listing that catches one mid-rename must not read it as an id.
		if !strings.HasSuffix(e.Name(), ".json") {
			continue
		}
		name := strings.TrimSuffix(e.Name(), ".json")
		if _, id, ok := strings.Cut(name, "."); ok {
			ids = append(ids, id)
		}
	}
	return ids
}

func (fx *fixture) inboxIDs() []string { return fx.storeIDs("inbox") }
func (fx *fixture) ackedIDs() []string { return fx.storeIDs("acked") }

// sessionFile is what the fs store holds for the watched session.
type sessionFile struct {
	SessionName string     `json:"session_name"`
	Activity    string     `json:"activity"`
	Inbound     string     `json:"inbound"`
	LastSeenAt  time.Time  `json:"last_seen_at"`
	LeaseUntil  time.Time  `json:"lease_until"`
	ClosedAt    *time.Time `json:"closed_at"`
}

func (fx *fixture) session() sessionFile {
	fx.t.Helper()
	path := filepath.Join(fx.root, "teams", fx.teamRef, "sessions", fx.sessionID+".json")
	data, err := os.ReadFile(path)
	if err != nil {
		fx.t.Fatalf("read session file: %v", err)
	}
	var s sessionFile
	if err := json.Unmarshal(data, &s); err != nil {
		fx.t.Fatalf("session file: %v", err)
	}
	return s
}

// --- fake adapter helpers ---------------------------------------------------

func writeFakeScript(t *testing.T, s fakeadapter.Script) string {
	t.Helper()
	path := filepath.Join(t.TempDir(), "script.json")
	data, err := json.Marshal(&s)
	if err != nil {
		t.Fatalf("marshal script: %v", err)
	}
	if err := os.WriteFile(path, data, 0o600); err != nil {
		t.Fatalf("write script: %v", err)
	}
	return path
}

func rawLine(t *testing.T, v any) jsontext.Value {
	t.Helper()
	b, err := json.Marshal(v)
	if err != nil {
		t.Fatalf("marshal watch line: %v", err)
	}
	return b
}

func readyLine(t *testing.T) fakeadapter.WatchLine {
	t.Helper()
	return fakeadapter.WatchLine{Raw: rawLine(t, &protocol.WatchReady{
		Event: protocol.EventReady, ProtocolVersion: protocol.ProtocolVersion, SessionID: "s1", Mode: protocol.WatchModePush,
	})}
}

func messageLine(t *testing.T, m protocol.MessageEnvelope, delayMS int) fakeadapter.WatchLine {
	t.Helper()
	return fakeadapter.WatchLine{Raw: rawLine(t, &protocol.WatchMessage{Event: protocol.EventMessage, Message: m}), DelayMS: delayMS}
}

// fakeMessage is a valid envelope for the fake adapter's replay.
func fakeMessage(id, sender, body string) protocol.MessageEnvelope {
	return protocol.MessageEnvelope{
		ProtocolVersion:    protocol.ProtocolVersion,
		Kind:               protocol.KindText,
		MessageID:          id,
		TeamRef:            "team-1",
		Sender:             protocol.Sender{PrincipalRef: "p-" + sender, SessionID: sender, SessionName: "peer " + sender},
		RecipientSessionID: "s1",
		Body:               body,
		CreatedAt:          time.Unix(1_700_000_000, 0).UTC(),
		DeliveryState:      protocol.DeliveryStateAccepted,
	}
}

// --- the token grep (U-25, watcher half) -------------------------------------

// assertTokenInNoFile walks every file under the fixture's directories
// and the socket directory and fails when the token appears in any of them.
// A positive control (TestTokenGrepBites) plants the token and proves the
// walk finds it.
func (fx *fixture) assertTokenInNoFile() {
	fx.t.Helper()
	if fx.token == "" {
		return
	}
	hits := tokenHits(fx.t, fx.token, fx.dirs.Root)
	if len(hits) > 0 {
		fx.t.Errorf("the messaging token appears in files: %v", hits)
	}
}

// assertBodiesInNoStateFile is the body half of the grep (P5-9): after the
// watcher has exited, no file under the Brigade STATE directory may carry
// a held message's body. A positive control (TestBodyGrepBites) plants one
// and proves the walk finds it.
func (fx *fixture) assertBodiesInNoStateFile() {
	fx.t.Helper()
	for _, body := range fx.bodies {
		if hits := tokenHits(fx.t, body, fx.dirs.BrigadeState); len(hits) > 0 {
			fx.t.Errorf("a held body appears in state files: %v", hits)
		}
	}
}

// tokenHits lists the regular files under root that contain token.
func tokenHits(t *testing.T, token, root string) []string {
	t.Helper()
	var hits []string
	err := filepath.WalkDir(root, func(path string, d fs.DirEntry, err error) error {
		if err != nil || !d.Type().IsRegular() {
			return nil //nolint:nilerr // an unreadable entry is not a hit
		}
		data, rerr := os.ReadFile(path) //nolint:gosec // G304: walking the test's own tree
		if rerr != nil {
			return nil //nolint:nilerr // same
		}
		if bytes.Contains(data, []byte(token)) {
			hits = append(hits, path)
		}
		return nil
	})
	if err != nil && !errors.Is(err, fs.ErrNotExist) {
		t.Fatalf("walk %s: %v", root, err)
	}
	return hits
}
