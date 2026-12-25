//go:build !windows

package e2e

import (
	"bytes"
	"context"
	"encoding/json/v2"
	"errors"
	"fmt"
	"io/fs"
	"os"
	"os/exec"
	"path/filepath"
	"strconv"
	"strings"
	"sync"
	"syscall"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/pidfile"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/harness/teamfile"
	"github.com/appshapes/brigade/internal/harness/teamstore"
	"github.com/appshapes/brigade/internal/harness/teamstore/write"
	"github.com/appshapes/brigade/internal/procutil"
	"github.com/appshapes/brigade/internal/protocol"
	"github.com/appshapes/brigade/internal/testutil"
	"github.com/appshapes/brigade/internal/testutil/fakeregistry"
)

// Hang catchers, never performance bounds (plan 7.3): the fs adapter's
// watch polls every 200 ms and the production watcher polls liveness
// every 2 s, so an expected step is well under a second; a loaded -race
// run on a slow CI runner still has an order of magnitude to spare.
const (
	waitLong  = 60 * time.Second
	pollEvery = 20 * time.Millisecond
)

// The two principals of every test: alice creates the team and is the
// watched session; bob joins with the secret and sends to her.
const (
	teamName   = "ops"
	aliceLabel = "alice@example.com"
	bobLabel   = "bob@example.com"
	aliceName  = "payments-api"
	bobName    = "billing"
)

// A rig is one hermetic machine: the built binaries, a temp XDG triple
// and Claude config dir, the fs store, a recording adapter wrapper, and
// the sessions the test registers. Nothing in it touches the developer's
// account; every path is under t.TempDir except the fake socket, which
// lives under /tmp for sun_path's sake (7.3).
type rig struct {
	t          *testing.T
	debug      bool // restHook has the watchers it starts say all they do
	dirs       testutil.Dirs
	brigade    string // the built bin/brigade
	fsAdapter  string // the built bin/brigade-adapter-fs
	wrapper    string // the recording adapter wrapper (a shebang adapter)
	argvLog    string // every adapter child's argv, one argument per line
	envLog     string // every adapter child's exported environment
	root       string // the fs store
	configDir  string // ${XDG_CONFIG_HOME}/brigade, the in-session config dir
	stateDir   string // ${XDG_STATE_HOME}/brigade, the in-session state dir
	pluginBin  string // ${CLAUDE_PLUGIN_ROOT}/bin/brigade
	emptyPath  string // an empty PATH entry (the shadowing check must see nothing)
	secretFile string
	teamRef    string
	teamKey    string   // the derived team key both stores bind under (P7-6)
	checkout   string   // the project checkout whose .brigade.json names the team
	configDirB string   // bob's own store: two personas, two config dirs (P7-6)
	adapterCmd []string // the by-pid map's adapter_command: the wrapper with --root

	mu       sync.Mutex
	watchers []int // every watcher pid seen, for cleanup
	// stateDirs are the sessions' own state dirs (session.stateHome)
	// beside stateDir, whose watcher pidfiles the cleanup reaps too.
	stateDirs []string
	// lastHook is the most recent hook result per session pid. The
	// SessionStart hook returns 0 whether or not it connected (start.go's
	// unconditional `return 0`), and only the connected path writes the
	// by-pid map — so when mustMap finds no map the hook's own stderr is
	// the only account of why, and it is otherwise discarded.
	lastHook map[int]result
}

// newRig builds the binaries, lays out the directories and writes the
// recording wrapper. The token grep and the watcher reaping are registered
// here, before any process starts, so they run after every later Cleanup
// (Cleanup is LIFO): the sleepers registered later die first, then the
// watchers are reaped, then the grep walks the tree.
func newRig(t *testing.T) *rig {
	t.Helper()
	dirs := testutil.NewDirs(t.TempDir())
	if err := dirs.Mkdir(); err != nil {
		t.Fatal(err)
	}
	r := &rig{
		t:         t,
		dirs:      dirs,
		brigade:   testutil.Build(t, "./cmd/brigade"),
		fsAdapter: testutil.Build(t, "./cmd/brigade-adapter-fs"),
		root:      dirs.FSRoot,
		configDir: filepath.Join(dirs.XDGConfig, "brigade"),
		stateDir:  filepath.Join(dirs.XDGState, "brigade"),
		emptyPath: filepath.Join(dirs.Root, "path-empty"),
		argvLog:   filepath.Join(dirs.Root, "adapter-argv.log"),
		envLog:    filepath.Join(dirs.Root, "adapter-env.log"),
		lastHook:  map[int]result{},
	}
	r.checkout = filepath.Join(dirs.Root, "checkout")
	r.configDirB = filepath.Join(dirs.Root, "config-bob")
	for _, d := range []string{r.emptyPath, filepath.Join(dirs.PluginRoot, "bin"), filepath.Join(dirs.ClaudeConfig, "sessions"), filepath.Join(dirs.Root, "xdg", "data"), filepath.Join(r.checkout, ".git"), r.configDirB} {
		if err := os.MkdirAll(d, 0o700); err != nil {
			t.Fatal(err)
		}
	}
	// The plugin root the hook resolves plugin_bin and VERSION from (3.2,
	// the weekly prune): a stub bootstrap and the pre-release version.
	bootstrap := filepath.Join(dirs.PluginRoot, "bin", "brigade")
	writeExecutable(t, bootstrap, "#!/bin/sh\nexit 0\n")
	if err := os.WriteFile(filepath.Join(dirs.PluginRoot, "bin", "VERSION"), []byte("0.0.0\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	r.pluginBin = realpath(t, bootstrap)
	// The recording wrapper: an adapter with a shebang line that appends
	// its argv and its exported environment to two files and execs the
	// fs adapter. The harness execs the file (docs/adapter-authors.md); it
	// never spawns a shell of its own. Only shell builtins are used, so it
	// works with the empty PATH the hook and the commands hand their
	// children.
	r.wrapper = filepath.Join(dirs.Root, "adapter.sh")
	writeExecutable(t, r.wrapper, "#!/bin/sh\nprintf '%s\\n' \"$@\" >> "+shellQuote(r.argvLog)+"\n"+
		"export -p >> "+shellQuote(r.envLog)+"\nexec "+shellQuote(r.fsAdapter)+" \"$@\"\n")
	r.adapterCmd = []string{r.wrapper, "--root", r.root}
	r.secretFile = filepath.Join(dirs.Root, "join.secret")
	r.warmExecutables()
	t.Cleanup(r.reapWatchers)
	return r
}

// warmExecutables runs each freshly created executable once, with no
// deadline, before any test does.
//
// On macOS the FIRST exec of a freshly created executable is suspended
// while the system assesses it — measured 2026-09-03 (env-isolation.txtar):
// 0.2-0.5 s idle and 3-6 s while a whole-tree `go test` creates every
// package's binaries at once; the second exec costs ~10 ms. The harness's
// describe budget is 3 s (adapterclient.DescribeTimeout), so inside a
// whole-tree run that first exec can lose the race and the adapter call
// fails with "adapter did not finish within its deadline". The SessionStart
// hook returns 0 either way (start.go's unconditional `return 0`) and only
// the connected path writes the by-pid map, so the symptom surfaced far
// from its cause, as a missing map in mustMap.
//
// The txtar fixtures warm their executables for the same reason; the rig
// did not, which is why e2e failed intermittently under `make test` alone.
// Best effort throughout: a warm-up that cannot run leaves the rig exactly
// as it was, and the recorders are truncated afterwards so a warmed
// wrapper leaves no argv or environment behind for the assertions.
func (r *rig) warmExecutables() {
	r.t.Helper()
	warm := func(name string, args ...string) {
		cmd := exec.CommandContext(r.t.Context(), name, args...) // #nosec G204 -- test-built executable paths under its own temp dir
		cmd.Env = r.baseEnv()
		cmd.Stdin, cmd.Stdout, cmd.Stderr = nil, nil, nil
		_ = cmd.Run()
	}
	warm(r.brigade, "version")
	warm(r.fsAdapter, "describe")
	warm(r.adapterCmd[0], append(append([]string{}, r.adapterCmd[1:]...), "describe")...)
	for _, p := range []string{r.argvLog, r.envLog} {
		if err := os.Truncate(p, 0); err != nil && !errors.Is(err, fs.ErrNotExist) {
			r.t.Fatalf("truncate %s after warming: %v", p, err)
		}
	}
}

// adapterJSON is the adapter command in the D36 array form: the value of
// the adapter_command option and of `profile init --adapter`.
func (r *rig) adapterJSON() string {
	b, err := json.Marshal(r.adapterCmd)
	if err != nil {
		r.t.Fatal(err)
	}
	return string(b)
}

// baseEnv is the environment every process starts from: an empty PATH
// entry, the temp HOME, the XDG dirs, the Claude config dir and the plugin
// root. No BRIGADE_* at all, so inside and outside a session the config
// and state dirs resolve to the same XDG defaults. GOCOVERDIR travels
// when the ambient run has one (plan 9.4).
func (r *rig) baseEnv() []string {
	env := []string{
		"PATH=" + r.emptyPath,
		"HOME=" + r.dirs.Home,
		"XDG_CONFIG_HOME=" + r.dirs.XDGConfig,
		"XDG_STATE_HOME=" + r.dirs.XDGState,
		"XDG_CACHE_HOME=" + r.dirs.XDGCache,
		"XDG_DATA_HOME=" + filepath.Join(r.dirs.Root, "xdg", "data"),
		"CLAUDE_CONFIG_DIR=" + r.dirs.ClaudeConfig,
		"CLAUDE_PLUGIN_ROOT=" + r.dirs.PluginRoot,
	}
	if dir := os.Getenv("GOCOVERDIR"); dir != "" {
		env = append(env, "GOCOVERDIR="+dir)
	}
	return env
}

// A session is one Claude Code process as the hooks see it: a reaped
// sleeper as CLAUDE_PID, a native session id, the profile, and the inbox
// socket and token when the host has one. stateHome, when set, is the
// session's own XDG_STATE_HOME (a second machine's state dir, set with
// ownStateHome), and extraEnv is appended to its hook environment, where
// it overrides the base entries (the last duplicate wins in os/exec).
type session struct {
	pid       int
	nativeID  string
	profile   string
	title     string
	socket    string
	token     string
	cwd       string
	stateHome string
	extraEnv  []string
}

// newSession starts a sleeper and returns the session facts. A registry
// entry (the A.3 shape) is written for it when name is set, so the hook's
// identity resolution and the watcher's per-poll registry read run against
// the real reader.
func (r *rig) newSession(profile, title, name, socket, token string) session {
	r.t.Helper()
	pid := testutil.NewSleeper(r.t)
	s := session{pid: pid, nativeID: "native-" + profile + "-" + strconv.Itoa(pid), profile: profile, title: title, socket: socket, token: token, cwd: r.checkout}
	if name != "" {
		entry := fakeregistry.Observed(pid, name, "busy", socket)
		path := filepath.Join(r.dirs.ClaudeConfig, "sessions", strconv.Itoa(pid)+".json")
		if err := os.WriteFile(path, []byte(entry+"\n"), 0o600); err != nil {
			r.t.Fatal(err)
		}
	}
	return s
}

// env is the hook environment of s (6.5): the base environment, the
// session facts and the plugin options — the profile and the adapter
// command as the JSON array with --root.
func (r *rig) env(s session) []string {
	env := append(r.baseEnv(),
		"CLAUDE_PID="+strconv.Itoa(s.pid),
		"CLAUDE_CODE_SESSION_ID="+s.nativeID,
		"CLAUDECODE=1",
		"CLAUDE_CODE_ENTRYPOINT=cli",
		config.OptionAdapterCommand+"="+r.adapterJSON(),
	)
	if s.profile == "bob" {
		// Two personas, two config dirs (P7-6): bob's sessions read
		// bob's own store through the config_dir option.
		env = append(env, config.OptionConfigDir+"="+r.configDirB)
	}
	if s.socket != "" {
		env = append(env, "CLAUDE_CODE_MESSAGING_SOCKET="+s.socket, "CLAUDE_CODE_MESSAGING_TOKEN="+s.token)
	}
	if s.stateHome != "" {
		env = append(env, "XDG_STATE_HOME="+s.stateHome)
	}
	return append(env, s.extraEnv...)
}

// ownStateHome gives s, always bob's session, a state dir of its own: the by-pid map,
// the pidfile, the watcher log and everything the watcher's children keep
// under the state dir (a sync engine's home) live there instead of in the
// rig's, as they would on a second machine.
func (r *rig) ownStateHome(s *session) {
	r.t.Helper()
	s.stateHome = filepath.Join(r.dirs.Root, "xdg-state-bob")
	if err := os.MkdirAll(s.stateHome, 0o700); err != nil {
		r.t.Fatal(err)
	}
	r.mu.Lock()
	r.stateDirs = append(r.stateDirs, r.stateDirOf(*s))
	r.mu.Unlock()
}

// stateDirOf is the in-session state dir of s: its own when it has one,
// else the rig's.
func (r *rig) stateDirOf(s session) string {
	if s.stateHome != "" {
		return filepath.Join(s.stateHome, "brigade")
	}
	return r.stateDir
}

// hookDoc is a hook stdin document (the 2.1.251 shape). transcript_path
// and prompt are present and never read.
func (s session) hookDoc(event string, extra map[string]any) string {
	m := map[string]any{
		"session_id": s.nativeID, "cwd": s.cwd, "hook_event_name": event,
		"transcript_path": "/never/read.jsonl",
	}
	if s.title != "" {
		m["session_title"] = s.title
	}
	for k, v := range extra {
		m[k] = v
	}
	b, err := json.Marshal(m)
	if err != nil {
		panic(err)
	}
	return string(b)
}

// result is what one process left behind.
type result struct {
	exit   int
	stdout string
	stderr string
}

// run executes the built brigade binary with env and stdin and waits for
// it. The hook's own children (adapter calls) finish before it exits; the
// watcher it detaches holds none of these pipes (Setsid, null stdin, the
// log file for both outputs), so Wait returns when the hook does.
func (r *rig) run(env []string, stdin string, args ...string) result {
	r.t.Helper()
	//nolint:gosec // G204: the argv is a binary this test built; no shell is involved
	cmd := exec.CommandContext(r.t.Context(), r.brigade, args...)
	cmd.Env = env
	cmd.Dir = r.dirs.Home
	if stdin != "" {
		cmd.Stdin = strings.NewReader(stdin)
	}
	var out, errb bytes.Buffer
	cmd.Stdout, cmd.Stderr = &out, &errb
	err := cmd.Run()
	res := result{stdout: out.String(), stderr: errb.String()}
	var exitErr *exec.ExitError
	switch {
	case err == nil:
	case errors.As(err, &exitErr) && exitErr.ExitCode() >= 0:
		res.exit = exitErr.ExitCode()
	default:
		r.t.Fatalf("brigade %v did not run to completion: %v (stderr %q)", args, err, errb.String())
	}
	return res
}

// mustRun is run asserting exit 0.
func (r *rig) mustRun(env []string, stdin string, args ...string) result {
	r.t.Helper()
	res := r.run(env, stdin, args...)
	if res.exit != 0 {
		r.t.Fatalf("brigade %v: exit %d\nstdout: %s\nstderr: %s", args, res.exit, res.stdout, res.stderr)
	}
	return res
}

// hook runs `brigade hook <sub>` for s with the given document and asserts
// exit 0: a hook never fails its session (6.3).
func (r *rig) hook(s session, sub, doc string) result {
	r.t.Helper()
	res := r.run(r.env(s), doc, "hook", sub)
	r.mu.Lock()
	r.lastHook[s.pid] = res
	r.mu.Unlock()
	if res.exit != 0 {
		r.t.Fatalf("hook %s: exit %d\nstdout: %s\nstderr: %s", sub, res.exit, res.stdout, res.stderr)
	}
	return res
}

// jsonResult decodes the `result` member of a --json envelope on stdout.
func jsonResult[T any](t *testing.T, stdout string) T {
	t.Helper()
	var env struct {
		OK     bool `json:"ok"`
		Result T    `json:"result"`
	}
	if err := json.Unmarshal([]byte(stdout), &env); err != nil {
		t.Fatalf("stdout is not an envelope: %v\n%s", err, stdout)
	}
	if !env.OK {
		t.Fatalf("envelope is not ok: %s", stdout)
	}
	return env.Result
}

// createTeam is the terminal half (CLAUDE_PID unset, the pass-through with
// piped stdin): both profiles bound to the fs adapter through `profile init
// --adapter`, alice creates the team with the secret written to a file,
// bob joins with the secret from that file.
func (r *rig) createTeam() {
	t := r.t
	t.Helper()
	// P7-6, the project owns the team: alice's NEW-form `team create`
	// runs in the checkout and writes the .brigade.json, her binding and
	// her pin; bob joins through the frozen adapter protocol directly
	// into HIS OWN config dir (the two-personas shape) and his pin and
	// binding are completed exactly as the harness join would.
	env := r.baseEnv()
	if err := config.RegisterAdapter(r.configDir, "fs", r.adapterCmd); err != nil {
		t.Fatal(err)
	}
	res := r.runIn(r.checkout, env, "", "team", "create", "--adapter", "fs",
		"--url", "http://127.0.0.1:1", "--key", "placeholder",
		"--name", teamName, "--label", aliceLabel, "--secret-file", r.secretFile)
	if res.exit != 0 {
		t.Fatalf("team create: exit %d\nstdout: %s\nstderr: %s", res.exit, res.stdout, res.stderr)
	}
	canon, err := teamfile.Canonicalize(r.checkout)
	if err != nil {
		t.Fatal(err)
	}
	pin, ok, err := teamstore.LookupPin(r.configDir, canon)
	if err != nil || !ok {
		t.Fatalf("alice's pin after create: %v %v", ok, err)
	}
	r.teamRef = pin.TeamRef
	r.teamKey = teamstore.Key("fs", "http://127.0.0.1:1", pin.TeamRef)
	secret, err := os.ReadFile(r.secretFile)
	if err != nil {
		t.Fatalf("the secret file the fs adapter writes: %v", err)
	}
	if strings.Contains(res.stdout, strings.TrimSpace(string(secret))) {
		t.Fatal("the join secret reached stdout")
	}

	if err := config.RegisterAdapter(r.configDirB, "fs", r.adapterCmd); err != nil {
		t.Fatal(err)
	}
	join, err := json.Marshal(&protocol.TeamJoinRequest{JoinSecret: strings.TrimSpace(string(secret)), HumanLabel: bobLabel})
	if err != nil {
		t.Fatal(err)
	}
	envB := append(r.baseEnv(), "BRIGADE_CONFIG_DIR="+r.configDirB)
	jr := r.runAdapter(envB, string(join), "--profile", r.teamKey, "team", "join")
	if jr.exit != 0 {
		t.Fatalf("adapter team join (bob): exit %d\nstdout: %s\nstderr: %s", jr.exit, jr.stdout, jr.stderr)
	}
	joined := jsonResult[protocol.TeamJoinResult](t, jr.stdout)
	if joined.TeamRef != r.teamRef || joined.Rejoined {
		t.Fatalf("team join: %+v", joined)
	}
	if err := write.EnsureBinding(r.configDirB, r.teamKey, "fs", "http://127.0.0.1:1", "placeholder", "", r.teamRef, teamName, ""); err != nil {
		t.Fatal(err)
	}
	if err := write.Pin(r.configDirB, canon, teamstore.Pin{
		Adapter: "fs", URL: "http://127.0.0.1:1", PublishableKey: "placeholder", TeamRef: r.teamRef,
	}); err != nil {
		t.Fatal(err)
	}
}

// runIn is run with the child's working directory set (the repo-file
// commands resolve the checkout from their cwd).
func (r *rig) runIn(dir string, env []string, stdin string, args ...string) result {
	r.t.Helper()
	//nolint:gosec // G204: the argv is a binary this test built; no shell is involved
	cmd := exec.CommandContext(r.t.Context(), r.brigade, args...)
	cmd.Env = env
	cmd.Dir = dir
	if stdin != "" {
		cmd.Stdin = strings.NewReader(stdin)
	}
	var out, errb bytes.Buffer
	cmd.Stdout, cmd.Stderr = &out, &errb
	err := cmd.Run()
	res := result{stdout: out.String(), stderr: errb.String()}
	var exit *exec.ExitError
	if errors.As(err, &exit) {
		res.exit = exit.ExitCode()
	} else if err != nil {
		r.t.Fatalf("%s %v: %v", r.brigade, args, err)
	}
	return res
}

// runAdapter drives the fs adapter DIRECTLY over the frozen protocol —
// what a scripted join does.
func (r *rig) runAdapter(env []string, stdin string, args ...string) result {
	r.t.Helper()
	argv := append(append([]string{}, r.adapterCmd[1:]...), args...)
	//nolint:gosec // G204: the argv is a binary this test built; no shell is involved
	cmd := exec.CommandContext(r.t.Context(), r.adapterCmd[0], argv...)
	cmd.Env = env
	cmd.Dir = r.dirs.Home
	if stdin != "" {
		cmd.Stdin = strings.NewReader(stdin)
	}
	var out, errb bytes.Buffer
	cmd.Stdout, cmd.Stderr = &out, &errb
	err := cmd.Run()
	res := result{stdout: out.String(), stderr: errb.String()}
	var exit *exec.ExitError
	if errors.As(err, &exit) {
		res.exit = exit.ExitCode()
	} else if err != nil {
		r.t.Fatalf("%s %v: %v", r.adapterCmd[0], args, err)
	}
	return res
}

// store is the by-pid map store the hooks write to.
func (r *rig) store() sessionmap.Store { return sessionmap.Store{StateDir: r.stateDir} }

// storeOf is the by-pid map store of s's own state dir.
func (r *rig) storeOf(s session) sessionmap.Store {
	return sessionmap.Store{StateDir: r.stateDirOf(s)}
}

// mustMap reads s's by-pid map.
func (r *rig) mustMap(s session) *sessionmap.ByPID {
	r.t.Helper()
	m, err := r.storeOf(s).ReadByPID(s.pid)
	if err != nil {
		r.t.Fatalf("by-pid map of %d: %v\n%s", s.pid, err, r.whyNoMap(s))
	}
	return m
}

// whyNoMap is mustMap's diagnosis: the last hook's streams for this
// session, what the by-pid directory actually holds, and the session's
// watcher log. Without it a missing map says only that it is missing —
// the hook exits 0 on a failed connect, so the reason lives in its stderr.
func (r *rig) whyNoMap(s session) string {
	r.mu.Lock()
	last := r.lastHook[s.pid]
	r.mu.Unlock()
	var b strings.Builder
	fmt.Fprintf(&b, "--- last hook for pid %d: exit=%d\nstdout: %q\nstderr: %q\n", s.pid, last.exit, last.stdout, last.stderr)
	dir := filepath.Join(r.stateDirOf(s), "sessions", "by-pid")
	entries, derr := os.ReadDir(dir)
	fmt.Fprintf(&b, "--- %s (err=%v):\n", dir, derr)
	for _, e := range entries {
		fmt.Fprintf(&b, "    %s\n", e.Name())
	}
	logPath := filepath.Join(r.stateDirOf(s), "logs", "watcher-"+strconv.Itoa(s.pid)+".log")
	data, lerr := os.ReadFile(logPath)
	fmt.Fprintf(&b, "--- %s (err=%v):\n%s\n", logPath, lerr, data)
	fmt.Fprintf(&b, "--- process %d alive: %v\n", s.pid, alive(s.pid))
	return b.String()
}

// mapExists reports whether s's by-pid map file exists.
func (r *rig) mapExists(s session) bool {
	p, _ := r.storeOf(s).ByPIDPath(s.pid)
	_, err := os.Lstat(p)
	return err == nil
}

// pidfilePath is s's watcher pidfile.
func (r *rig) pidfilePath(s session) string { return pidfile.Path(r.stateDirOf(s), s.pid) }

// liveWatcher waits for s's pidfile to name a live watcher and returns
// the entry; the pid is remembered for cleanup.
func (r *rig) liveWatcher(s session) pidfile.Entry {
	r.t.Helper()
	var v pidfile.Verdict
	testutil.Eventually(r.t, waitLong, pollEvery, func() bool {
		var err error
		v, err = pidfile.Check(r.pidfilePath(s), procutil.Lookup)
		return err == nil && v.Found && v.Alive
	})
	r.track(v.Entry.PID)
	return v.Entry
}

// track remembers a watcher pid for cleanup.
func (r *rig) track(pid int) {
	r.mu.Lock()
	defer r.mu.Unlock()
	r.watchers = append(r.watchers, pid)
}

// alive reports whether pid is a live, non-zombie process.
func alive(pid int) bool {
	info, err := procutil.Lookup(pid)
	return err == nil && info.Exists && !info.Zombie
}

// crash SIGKILLs pid and waits for it to be gone: a watcher that died
// without running its exit path, so its pidfile stays behind (dead) and the
// Brigade session stays open in the store. A SIGTERM would be the clean
// exit path (the watcher removes its own pidfile and closes the session),
// which would make the later session-end assertions vacuous.
func crash(t *testing.T, pid int) {
	t.Helper()
	if err := syscall.Kill(pid, syscall.SIGKILL); err != nil && !errors.Is(err, syscall.ESRCH) {
		t.Fatalf("SIGKILL %d: %v", pid, err)
	}
	testutil.Eventually(t, waitLong, pollEvery, func() bool { return !alive(pid) })
}

// reapWatchers is the cleanup: every watcher pid a test saw, plus whatever
// a pidfile still names, is SIGTERMed and must be gone; a survivor is
// SIGKILLed and reported. The detached watchers are not this process's
// children (Setsid, released by the hook), so "gone" is procutil's verdict
// after init reaped them.
func (r *rig) reapWatchers() {
	t := r.t
	pids := map[int]bool{}
	r.mu.Lock()
	for _, pid := range r.watchers {
		pids[pid] = true
	}
	stateDirs := append([]string{r.stateDir}, r.stateDirs...)
	r.mu.Unlock()
	for _, dir := range stateDirs {
		entries, _ := os.ReadDir(filepath.Join(dir, "watchers"))
		for _, e := range entries {
			if v, err := pidfile.Check(filepath.Join(dir, "watchers", e.Name()), procutil.Lookup); err == nil && v.Found {
				pids[v.Entry.PID] = true
			}
		}
	}
	for pid := range pids {
		_ = syscall.Kill(pid, syscall.SIGTERM)
	}
	deadline := time.Now().Add(waitLong)
	for pid := range pids {
		for alive(pid) {
			if time.Now().After(deadline) {
				_ = syscall.Kill(pid, syscall.SIGKILL)
				t.Errorf("watcher %d survived cleanup; SIGKILLed", pid)
				break
			}
			time.Sleep(pollEvery)
		}
	}
}

// --- the fs store ---------------------------------------------------------

// storeIDs lists the message ids under <root>/teams/<team>/<kind>/<sid>/.
func (r *rig) storeIDs(kind, sessionID string) []string {
	entries, err := os.ReadDir(filepath.Join(r.root, "teams", r.teamRef, kind, sessionID))
	if err != nil {
		return nil
	}
	var ids []string
	for _, e := range entries {
		name := strings.TrimSuffix(e.Name(), ".json")
		if _, id, ok := strings.Cut(name, "."); ok {
			ids = append(ids, id)
		}
	}
	return ids
}

// storeMessages decodes every envelope under <kind>/<sid>/.
func (r *rig) storeMessages(kind, sessionID string) []protocol.MessageEnvelope {
	r.t.Helper()
	dir := filepath.Join(r.root, "teams", r.teamRef, kind, sessionID)
	entries, err := os.ReadDir(dir)
	if err != nil {
		return nil
	}
	var out []protocol.MessageEnvelope
	for _, e := range entries {
		data, err := os.ReadFile(filepath.Join(dir, e.Name()))
		if err != nil {
			r.t.Fatal(err)
		}
		var m protocol.MessageEnvelope
		if err := json.Unmarshal(data, &m); err != nil {
			r.t.Fatalf("%s: %v", e.Name(), err)
		}
		out = append(out, m)
	}
	return out
}

// sessionFile is what the fs store holds for a session; closed_at is what
// `session close` sets.
type sessionFile struct {
	SessionName string     `json:"session_name"`
	Activity    string     `json:"activity"`
	Inbound     string     `json:"inbound"`
	ClosedAt    *time.Time `json:"closed_at"`
}

func (r *rig) sessionFile(sessionID string) sessionFile {
	r.t.Helper()
	data, err := os.ReadFile(filepath.Join(r.root, "teams", r.teamRef, "sessions", sessionID+".json"))
	if err != nil {
		r.t.Fatalf("session file: %v", err)
	}
	var s sessionFile
	if err := json.Unmarshal(data, &s); err != nil {
		r.t.Fatalf("session file: %v", err)
	}
	return s
}

// --- the watcher log --------------------------------------------------------

// logHas reports whether s's watcher log has a line with msg.
func (r *rig) logHas(s session, msg string) bool { return r.logCount(s, msg) > 0 }

// logCount counts the lines with msg in s's watcher log (every watcher of
// the session appends to the same file, so a respawn adds its own lines).
func (r *rig) logCount(s session, msg string) int {
	data, err := os.ReadFile(filepath.Join(r.stateDirOf(s), "logs", "watcher-"+strconv.Itoa(s.pid)+".log"))
	if err != nil {
		return 0
	}
	n := 0
	for line := range bytes.SplitSeq(data, []byte("\n")) {
		var m map[string]any
		if json.Unmarshal(line, &m) == nil && m["msg"] == msg {
			n++
		}
	}
	return n
}

// --- U-25: the token in no file, on no argv ---------------------------------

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

// assertTokenNowhere walks every file under the rig's root — the XDG
// triple, the Claude config dir, the fs store, the maps, pidfiles, logs,
// seen files, the recorded adapter argv and environments — and fails on
// any hit; the pidfile's SHA-256 is the one derived form and is asserted
// present as the control that the walk reads the right files.
func (r *rig) assertTokenNowhere(token string) {
	t := r.t
	t.Helper()
	if hits := tokenHits(t, token, r.dirs.Root); len(hits) > 0 {
		t.Errorf("the messaging token appears in files: %v", hits)
	}
	argv, err := os.ReadFile(r.argvLog)
	if err != nil || !bytes.Contains(argv, []byte("--root")) {
		t.Fatalf("the adapter wrapper recorded no argv (%v): the recorder is not live", err)
	}
	if bytes.Contains(argv, []byte(token)) {
		t.Error("the messaging token was on an adapter child's argv")
	}
	env, err := os.ReadFile(r.envLog)
	if err != nil || !bytes.Contains(env, []byte("BRIGADE_PROFILE")) {
		t.Fatalf("the adapter wrapper recorded no environment (%v): the recorder is not live", err)
	}
	if bytes.Contains(env, []byte(token)) || bytes.Contains(env, []byte("CLAUDE_CODE_MESSAGING")) {
		t.Error("the messaging token or its variable reached an adapter child's environment")
	}
	// The positive control: the walk finds a planted token.
	planted := filepath.Join(r.dirs.Root, "planted.txt")
	if err := os.WriteFile(planted, []byte("x"+token+"x"), 0o600); err != nil {
		t.Fatal(err)
	}
	if hits := tokenHits(t, token, r.dirs.Root); len(hits) != 1 || hits[0] != planted {
		t.Errorf("the token walk did not find the planted file: %v", hits)
	}
	if err := os.Remove(planted); err != nil {
		t.Fatal(err)
	}
}

// --- small helpers ------------------------------------------------------------

func writeExecutable(t *testing.T, path, content string) {
	t.Helper()
	testutil.WriteExecutable(t, path, []byte(content))
}

// shellQuote single-quotes s for a POSIX shell.
func shellQuote(s string) string { return "'" + strings.ReplaceAll(s, "'", `'\''`) + "'" }

// realpath resolves symlinks (macOS /var → /private/var), as the hook does
// for plugin_bin.
func realpath(t *testing.T, p string) string {
	t.Helper()
	r, err := filepath.EvalSymlinks(p)
	if err != nil {
		t.Fatal(err)
	}
	return r
}

// A detached is a process a test started with startDetached: the sink
// watcher it runs directly.
type detached struct {
	cmd  *exec.Cmd
	done chan struct{} // closed when Wait returned
	err  error         // readable after done
}

// pid is the process id.
func (d *detached) pid() int { return d.cmd.Process.Pid }

// stop SIGTERMs the process and waits for it; the exit status is
// returned (-1 for a signal death).
func (d *detached) stop(t *testing.T) int {
	t.Helper()
	_ = d.cmd.Process.Signal(syscall.SIGTERM)
	select {
	case <-d.done:
	case <-time.After(waitLong):
		_ = d.cmd.Process.Kill()
		<-d.done
		t.Fatalf("the detached process %d did not exit after SIGTERM", d.pid())
	}
	return d.cmd.ProcessState.ExitCode()
}

// startDetached starts the built binary as a detached process with the
// given environment and argv (the sink watcher a test runs directly), the
// way the hook's RealSpawner does: its own session, a null stdin, the two
// output files. It is waited for in a goroutine so its exit status is
// observable, and Cleanup SIGTERMs it.
func (r *rig) startDetached(env []string, stdoutPath, stderrPath string, args ...string) *detached {
	t := r.t
	t.Helper()
	outF, err := os.OpenFile(stdoutPath, os.O_CREATE|os.O_WRONLY, 0o600)
	if err != nil {
		t.Fatal(err)
	}
	errF, err := os.OpenFile(stderrPath, os.O_CREATE|os.O_WRONLY, 0o600)
	if err != nil {
		t.Fatal(err)
	}
	//nolint:gosec // G204: the argv is a binary this test built; no shell is involved
	cmd := exec.CommandContext(context.WithoutCancel(t.Context()), r.brigade, args...)
	cmd.Env = env
	cmd.Dir = r.dirs.Home
	cmd.Stdin = nil
	cmd.Stdout, cmd.Stderr = outF, errF
	cmd.SysProcAttr = &syscall.SysProcAttr{Setsid: true}
	if err := cmd.Start(); err != nil {
		t.Fatal(err)
	}
	_ = outF.Close()
	_ = errF.Close()
	d := &detached{cmd: cmd, done: make(chan struct{})}
	go func() { d.err = cmd.Wait(); close(d.done) }()
	t.Cleanup(func() {
		_ = cmd.Process.Signal(syscall.SIGTERM)
		select {
		case <-d.done:
		case <-time.After(waitLong):
			_ = cmd.Process.Kill()
			<-d.done
			t.Errorf("the detached process %d survived cleanup; SIGKILLed", cmd.Process.Pid)
		}
	})
	return d
}
