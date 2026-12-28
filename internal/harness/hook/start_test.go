//go:build !windows

package hook

import (
	"encoding/json/jsontext"
	"encoding/json/v2"
	"io"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"syscall"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/buildinfo"
	"github.com/appshapes/brigade/internal/cli"
	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/pidfile"
	"github.com/appshapes/brigade/internal/harness/policy"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/procutil"
	"github.com/appshapes/brigade/internal/protocol"
	"github.com/appshapes/brigade/internal/testutil"
	"github.com/appshapes/brigade/internal/testutil/fakeadapter"
	"github.com/appshapes/brigade/internal/testutil/fakeregistry"
)

// TestSessionStartRegistersSession is the happy path through the REAL
// fake-adapter binary: describe then register as real children with the
// from-scratch environment, both maps written with the resolved values
// (and never the token), the watcher spawned with the hook-built
// environment, the pidfile awaited, and the one context line printed.
func TestSessionStartRegistersSession(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	watcher := testutil.NewSleeper(t)
	f.spawner.watcherPID = watcher
	exit, out, errOut := f.run(SubSessionStart, f.startDoc("startup"))
	if exit != 0 {
		t.Fatalf("exit %d: %s", exit, errOut)
	}
	want := "Brigade: this session is \"payments-api\" (brigade-sess-1) in team \"ops\"; inbound: accept; teammates: run `brigade sessions`. Use `brigade sessions` and `brigade send`."
	if got := lines(out); len(got) != 1 || got[0] != want {
		t.Fatalf("stdout %q\nwant  %q", out, want)
	}
	if got := f.dumpVerbs(); strings.Join(got, ",") != "describe,session register" {
		t.Fatalf("adapter children %q", got)
	}
	for _, inv := range f.dump() {
		for name := range inv.Env {
			if strings.HasPrefix(name, "CLAUDE_CODE_MESSAGING_") || name == "CLAUDE_PID" || strings.HasPrefix(name, "CLAUDE_PLUGIN_OPTION_") {
				t.Errorf("adapter child %s %s received %s", inv.Group, inv.Verb, name)
			}
		}
		if inv.Env["BRIGADE_PROFILE"] != f.teamKey || inv.Env["BRIGADE_STATE_DIR"] != f.stateDir || inv.Env["BRIGADE_CONFIG_DIR"] != f.configDir {
			t.Errorf("adapter child env %v", inv.Env)
		}
	}
	m := f.mustMap()
	wantArgv := []string{fakeAdapterBin, "--script", f.scriptPath}
	switch {
	case m.ClaudePID != f.pid, m.ClaudeSessionID != f.nativeID, m.BrigadeSessionID != "brigade-sess-1",
		m.TeamRef != teamRef, m.TeamName != teamName, m.SessionName != "payments-api", m.PermissionMode != "",
		m.NonInteractive, m.Inbound != "accept", m.SocketPath != f.socket, m.TranscriptPath != "/never/read.jsonl", m.TeamKey != f.teamKey,
		m.ConfigDir != f.configDir, strings.Join(m.AdapterCommand, "\x00") != strings.Join(wantArgv, "\x00"),
		m.PluginBin != f.pluginBin, m.HarnessVersion != "2.1.259", !m.RegisteredAt.Equal(fixedTime), !m.UpdatedAt.Equal(fixedTime):
		t.Fatalf("map %+v", *m)
	}
	mapPath, _ := f.store().ByPIDPath(f.pid)
	if fi, err := os.Stat(mapPath); err != nil || fi.Mode().Perm() != 0o600 {
		t.Fatalf("map mode: %v %v", fi, err)
	}
	bn, err := f.store().ReadByNative(f.nativeID)
	if err != nil || bn.BrigadeSessionID != "brigade-sess-1" || bn.TeamRef != teamRef || bn.SessionName != "payments-api" {
		t.Fatalf("by-native %+v %v", bn, err)
	}
	if f.spawner.count() != 1 {
		t.Fatalf("watcher spawns %d, want 1", f.spawner.count())
	}
	spec := f.spawner.last(t)
	if strings.Join(spec.Args, " ") != "watch" || spec.Dir != f.dirs.Home || spec.LogPath != filepath.Join(f.stateDir, "logs", "watcher-"+strconv.Itoa(f.pid)+".log") {
		t.Fatalf("spec %+v", spec)
	}
	assertWatcherEnv(t, spec.Env, f)
	v, err := pidfile.Check(f.pidfilePath(), f.deps.Lookup)
	if err != nil || !v.Found || !v.Alive || v.Entry.PID != watcher || v.Entry.BrigadeSessionID != "brigade-sess-1" {
		t.Fatalf("pidfile %+v %v", v, err)
	}
}

// assertWatcherEnv checks the hook-built watcher environment (6.6): the
// six BRIGADE_* of the hook, the log level, the socket and the token each
// exactly once; the allow-listed inherited names; nothing of the session.
func assertWatcherEnv(t *testing.T, env []string, f *fixture) {
	t.Helper()
	want := map[string]string{
		"BRIGADE_CLAUDE_PID":           strconv.Itoa(f.pid),
		"BRIGADE_PROFILE":              f.teamKey,
		"BRIGADE_CONFIG_DIR":           f.configDir,
		"BRIGADE_STATE_DIR":            f.stateDir,
		"BRIGADE_ADAPTER_COMMAND":      f.adapterOption(),
		"BRIGADE_TEAM_INBOUND":         "accept",
		"BRIGADE_LOG_LEVEL":            "info",
		"CLAUDE_CODE_MESSAGING_SOCKET": f.socket,
		"CLAUDE_CODE_MESSAGING_TOKEN":  msgTok,
		"HOME":                         f.dirs.Home,
		"CLAUDE_CONFIG_DIR":            f.dirs.ClaudeConfig,
		"XDG_STATE_HOME":               f.dirs.XDGState,
	}
	for name, value := range want {
		if n := countEnv(env, name); n != 1 {
			t.Errorf("watcher env: %d %s entries, want 1", n, name)
		}
		if got := envValue(env, name); got != value {
			t.Errorf("watcher env: %s=%q, want %q", name, got, value)
		}
	}
	for _, forbidden := range []string{"CLAUDE_PID", "CLAUDECODE", "CLAUDE_CODE_SESSION_ID", "CLAUDE_CODE_ENTRYPOINT", "CLAUDE_PLUGIN_ROOT", "CLAUDE_PLUGIN_OPTION_ADAPTER_COMMAND", "BRIGADE_FS_ROOT"} {
		if countEnv(env, forbidden) != 0 {
			t.Errorf("watcher env carries %s", forbidden)
		}
	}
	if _, err := config.FromWatcherEnv(env); err != nil {
		t.Errorf("the watcher cannot read its own environment: %v", err)
	}
}

// TestRegistrationCarriesNoLocalFacts is U-22 and I-33's harness half:
// the SessionRegistration document has exactly the 4.4.2 members — no cwd,
// hostname, username, native id or transcript path; lease_seconds is the
// lease the watcher's heartbeats ask for (card 53, TestRegistrationAsksTheWatchersLease). The workspace label
// is the repository's NAME by default (P11-5: the fixture's checkout
// directory, which has no remote), the user's own when set, and absent
// only when share_workspace_label is off; it is never the path.
func TestRegistrationCarriesNoLocalFacts(t *testing.T) {
	t.Parallel()
	hostname, _ := os.Hostname()
	for _, tc := range []struct {
		name      string
		extra     []string
		wantLabel string
		wantKey   bool
	}{
		{"default: the repository name", nil, "checkout", true},
		{"the user's label replaces the name", []string{config.OptionWorkspaceLabel + "=repo brigade"}, "repo brigade", true},
		{"share on is the default spelled out", []string{config.OptionShareWorkspaceLabel + "=true", config.OptionWorkspaceLabel + "=repo brigade"}, "repo brigade", true},
		{"share off sends no label", []string{config.OptionShareWorkspaceLabel + "=false", config.OptionWorkspaceLabel + "=repo brigade"}, "", false},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			f := newFixture(t)
			seam := f.useSeam(map[string][]fakeadapter.Response{"session register": {okResp(registerDoc("brigade-sess-1", "payments-api", false))}})
			if exit, _, errOut := f.run(SubSessionStart, f.startDoc("startup"), tc.extra...); exit != 0 {
				t.Fatalf("exit %d: %s", exit, errOut)
			}
			calls := seam.callsFor("session register")
			if len(calls) != 1 {
				t.Fatalf("%d register calls", len(calls))
			}
			raw := calls[0].Stdin
			var members map[string]any
			if err := json.Unmarshal(raw, &members); err != nil {
				t.Fatal(err)
			}
			allowed := map[string]bool{"harness": true, "harness_version": true, "session_name": true, "activity": true, "inbound": true, "workspace_label": true, "lease_seconds": true}
			for k := range members {
				if !allowed[k] {
					t.Errorf("registration carries member %q", k)
				}
			}
			for _, must := range []string{"harness", "harness_version", "session_name", "activity", "inbound"} {
				if _, ok := members[must]; !ok {
					t.Errorf("registration lacks %q", must)
				}
			}
			for _, secret := range []string{"/work/project", f.nativeID, "/never/read.jsonl", msgTok, "transcript"} {
				if strings.Contains(string(raw), secret) {
					t.Errorf("registration carries %q: %s", secret, raw)
				}
			}
			if hostname != "" && strings.Contains(string(raw), hostname) {
				t.Errorf("registration carries the hostname: %s", raw)
			}
			if user := os.Getenv("USER"); user != "" && strings.Contains(string(raw), user) {
				t.Errorf("registration carries the username: %s", raw)
			}
			label, has := members["workspace_label"]
			if has != tc.wantKey || (has && label != tc.wantLabel) {
				t.Errorf("workspace_label %v %v, want %v %q", has, label, tc.wantKey, tc.wantLabel)
			}
		})
	}
}

// TestTranscriptPathIsKeptForTheWatcherOnly (T10): the document's
// transcript_path lands in the by-pid map when absolute and is dropped
// when relative or absent; the registration carries no trace of it (the
// two facts derived from the file are the watcher's to report); a
// /compact or /clear document naming another absolute path refreshes it,
// a relative one on /compact leaves it alone.
func TestTranscriptPathIsKeptForTheWatcherOnly(t *testing.T) {
	t.Parallel()
	for _, tc := range []struct {
		name string
		path any // the document member; nil omits it
		want string
	}{
		{"absolute path is kept", "/home/u/.claude/projects/-work/native-1.jsonl", "/home/u/.claude/projects/-work/native-1.jsonl"},
		{"relative path is dropped", "projects/native-1.jsonl", ""},
		{"empty path is dropped", "", ""},
		{"absent member is none", nil, ""},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			f := newFixture(t)
			f.spawner.watcherPID = testutil.NewSleeper(t)
			seam := f.useSeam(map[string][]fakeadapter.Response{
				"session register":  {okResp(registerDoc("brigade-sess-1", "payments-api", false))},
				"session heartbeat": {okResp(heartbeatDoc())},
			})
			doc := map[string]any{"session_id": f.nativeID, "cwd": f.cwd, "hook_event_name": "SessionStart", "source": "startup", "session_title": "payments-api"}
			if tc.path != nil {
				doc["transcript_path"] = tc.path
			}
			if exit, out, _ := f.run(SubSessionStart, f.doc(doc)); exit != 0 || !strings.Contains(out, "(brigade-sess-1)") {
				t.Fatalf("exit %d out %q", exit, out)
			}
			if m := f.mustMap(); m.TranscriptPath != tc.want {
				t.Fatalf("map transcript_path %q, want %q", m.TranscriptPath, tc.want)
			}
			raw := seam.callsFor("session register")[0].Stdin
			if strings.Contains(string(raw), "transcript") || strings.Contains(string(raw), "native-1.jsonl") || strings.Contains(string(raw), "model") {
				t.Fatalf("the registration carries the transcript: %s", raw)
			}
			// /compact with another absolute path refreshes the map, no
			// network; a relative one leaves the value alone.
			f.now = fixedTime.Add(time.Minute)
			doc["source"], doc["transcript_path"] = "compact", "/home/u/.claude/projects/-work/native-1.compacted.jsonl"
			if exit, out, _ := f.run(SubSessionStart, f.doc(doc)); exit != 0 || out != "" {
				t.Fatalf("compact: exit %d out %q", exit, out)
			}
			if m := f.mustMap(); m.TranscriptPath != "/home/u/.claude/projects/-work/native-1.compacted.jsonl" || !m.UpdatedAt.Equal(f.now) {
				t.Fatalf("map after compact %+v", *m)
			}
			doc["transcript_path"] = "relative.jsonl"
			if exit, _, _ := f.run(SubSessionStart, f.doc(doc)); exit != 0 {
				t.Fatal(exit)
			}
			if m := f.mustMap(); m.TranscriptPath != "/home/u/.claude/projects/-work/native-1.compacted.jsonl" {
				t.Fatalf("a relative path on compact changed the map: %q", m.TranscriptPath)
			}
			// /clear: a new native session and transcript; the rewritten
			// map carries the new path (the watcher picks it up from there).
			f.nativeID = "d2c72366-0000-4000-8000-000000000002"
			doc["session_id"], doc["source"], doc["transcript_path"] = f.nativeID, "clear", "/home/u/.claude/projects/-work/native-2.jsonl"
			if exit, out, _ := f.run(SubSessionStart, f.doc(doc)); exit != 0 || !strings.Contains(out, "(brigade-sess-1)") {
				t.Fatalf("clear: exit %d out %q", exit, out)
			}
			if m := f.mustMap(); m.TranscriptPath != "/home/u/.claude/projects/-work/native-2.jsonl" || m.ClaudeSessionID != f.nativeID {
				t.Fatalf("map after clear %+v", *m)
			}
			for _, c := range seam.calls {
				if strings.Contains(string(c.Stdin), ".jsonl") {
					t.Fatalf("an adapter call carries the transcript path: %s", c.Stdin)
				}
			}
		})
	}
}

// TestCompactRefreshesMapOnly: `source = compact` re-resolves the name
// and rewrites updated_at, with no adapter call, no spawn and no output.
func TestCompactRefreshesMapOnly(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	f.spawner.watcherPID = testutil.NewSleeper(t)
	seam := f.useSeam(map[string][]fakeadapter.Response{"session register": {okResp(registerDoc("brigade-sess-1", "payments-api", false))}})
	if exit, _, _ := f.run(SubSessionStart, f.startDoc("startup")); exit != 0 {
		t.Fatal(exit)
	}
	before := f.mustMap()
	calls, spawns := len(seam.calls), f.spawner.count()
	f.registry = fakeregistry.New(t, map[int]string{f.pid: fakeregistry.Observed(f.pid, "renamed", "busy", f.socket)})
	f.deps.Registry = f.registry
	f.now = fixedTime.Add(time.Hour)
	exit, out, _ := f.run(SubSessionStart, f.startDoc("compact"))
	if exit != 0 || out != "" {
		t.Fatalf("exit %d out %q", exit, out)
	}
	after := f.mustMap()
	if after.SessionName != "renamed" || !after.UpdatedAt.Equal(f.now) || !after.RegisteredAt.Equal(before.RegisteredAt) || after.BrigadeSessionID != before.BrigadeSessionID {
		t.Fatalf("map after compact %+v", *after)
	}
	if len(seam.calls) != calls || f.spawner.count() != spawns {
		t.Fatalf("compact made %d adapter calls and %d spawns", len(seam.calls)-calls, f.spawner.count()-spawns)
	}
	// Without a map there is nothing to refresh; still exit 0, silent.
	if err := f.store().DeleteByPID(f.pid); err != nil {
		t.Fatal(err)
	}
	if exit, out, _ := f.run(SubSessionStart, f.startDoc("compact")); exit != 0 || out != "" || f.mapExists() {
		t.Fatalf("compact without a map: exit %d out %q map %v", exit, out, f.mapExists())
	}
}

// TestClearKeepsSessionAndHeartbeats is the idempotence of 6.3 (E0-8:
// SessionStart re-fires on /clear): a live watcher for this pid serving
// the map's session, with the same socket and token hash, means ONE
// heartbeat, no registration, no respawn; the map keeps its Brigade id and
// gains the new native id, and both native ids resolve to it.
func TestClearKeepsSessionAndHeartbeats(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	watcher := testutil.NewSleeper(t)
	f.spawner.watcherPID = watcher
	seam := f.useSeam(map[string][]fakeadapter.Response{
		"session register":  {okResp(registerDoc("brigade-sess-1", "payments-api", false))},
		"session heartbeat": {okResp(heartbeatDoc())},
	})
	if exit, _, _ := f.run(SubSessionStart, f.startDoc("startup")); exit != 0 {
		t.Fatal(exit)
	}
	first := f.nativeID
	f.nativeID = "d2c72366-0000-4000-8000-000000000002"
	f.now = fixedTime.Add(time.Minute)
	exit, out, errOut := f.run(SubSessionStart, f.startDoc("clear"))
	if exit != 0 {
		t.Fatalf("exit %d: %s", exit, errOut)
	}
	if got := seam.verbs(); strings.Join(got, ",") != "describe,session register,session heartbeat" {
		t.Fatalf("calls %q", got)
	}
	var hb protocol.HeartbeatRequest
	if err := json.Unmarshal(seam.callsFor("session heartbeat")[0].Stdin, &hb); err != nil {
		t.Fatal(err)
	}
	if hb.SessionName == nil || *hb.SessionName != "payments-api" || hb.Activity == nil || *hb.Activity != "busy" || hb.Inbound == nil || *hb.Inbound != "accept" {
		t.Fatalf("heartbeat %+v", hb)
	}
	// The hook never reads the transcript: the model and context members
	// are the watcher's alone.
	if hb.Model != nil || hb.ContextUsedTokens != nil {
		t.Fatalf("the hook's heartbeat carries transcript facts: %+v", hb)
	}
	m := f.mustMap()
	if m.BrigadeSessionID != "brigade-sess-1" || m.ClaudeSessionID != f.nativeID || !m.RegisteredAt.Equal(fixedTime) || !m.UpdatedAt.Equal(f.now) {
		t.Fatalf("map after clear %+v", *m)
	}
	for _, id := range []string{first, f.nativeID} {
		bn, err := f.store().ReadByNative(id)
		if err != nil || bn.BrigadeSessionID != "brigade-sess-1" {
			t.Fatalf("by-native %s: %+v %v", id, bn, err)
		}
	}
	if f.spawner.count() != 1 || !alive(watcher) {
		t.Fatalf("the watcher was respawned (%d) or killed (%v) on /clear", f.spawner.count(), alive(watcher))
	}
	if !strings.Contains(out, "(brigade-sess-1)") {
		t.Fatalf("stdout %q", out)
	}
}

// TestClearRespawnsWhenCoordinatesChange is D9's respawn branch (cold in
// practice, E0-5 (c)): the same session with a rotated token hash or a
// new socket path SIGTERMs the watcher and spawns a new one, then
// heartbeats. The unchanged case above is the control.
func TestClearRespawnsWhenCoordinatesChange(t *testing.T) {
	t.Parallel()
	for _, tc := range []struct {
		name   string
		mutate func(f *fixture, e *pidfile.Entry)
	}{
		{"rotated token hash", func(_ *fixture, e *pidfile.Entry) { e.TokenSHA256 = forge(e.TokenSHA256) }},
		{"new socket path", func(f *fixture, _ *pidfile.Entry) { f.socket = filepath.Join(f.dirs.Root, "moved.sock") }},
		{"another Brigade version", func(_ *fixture, e *pidfile.Entry) { e.Version = "0.4.1" }},
		{"no version at all (a 0.5.0 watcher)", func(_ *fixture, e *pidfile.Entry) { e.Version = "" }},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			f := newFixture(t)
			old := testutil.NewSleeper(t)
			f.spawner.watcherPID = old
			seam := f.useSeam(map[string][]fakeadapter.Response{
				"session register":  {okResp(registerDoc("brigade-sess-1", "payments-api", false))},
				"session heartbeat": {okResp(heartbeatDoc())},
			})
			if exit, _, _ := f.run(SubSessionStart, f.startDoc("startup")); exit != 0 {
				t.Fatal(exit)
			}
			e, err := pidfile.Read(f.pidfilePath())
			if err != nil {
				t.Fatal(err)
			}
			tc.mutate(f, &e)
			if err := os.WriteFile(f.pidfilePath(), pidfile.Encode(e), 0o600); err != nil {
				t.Fatal(err)
			}
			replacement := testutil.NewSleeper(t)
			f.spawner.watcherPID = replacement
			if exit, _, errOut := f.run(SubSessionStart, f.startDoc("clear")); exit != 0 {
				t.Fatalf("exit %d: %s", exit, errOut)
			}
			testutil.Eventually(t, pollTimeout, pollInterval, func() bool { return !alive(old) })
			if f.spawner.count() != 2 {
				t.Fatalf("spawns %d, want 2", f.spawner.count())
			}
			if got := seam.verbs(); strings.Join(got, ",") != "describe,session register,session heartbeat" {
				t.Fatalf("calls %q (no second registration expected)", got)
			}
			v, err := pidfile.Check(f.pidfilePath(), f.deps.Lookup)
			if err != nil || !v.Alive || v.Entry.PID != replacement || v.Entry.SocketPath != f.socket || v.Entry.TokenSHA256 != pidfile.TokenSHA256(msgTok) || v.Entry.Version != buildinfo.String() {
				t.Fatalf("new pidfile %+v %v", v, err)
			}
			if m := f.mustMap(); m.SocketPath != f.socket || m.BrigadeSessionID != "brigade-sess-1" {
				t.Fatalf("map %+v", *m)
			}
		})
	}
}

// TestHeartbeatGoneReRegisters: a heartbeat answered with conflict or
// not_found means the server no longer has the session; the hook retires
// the watcher, registers again with the map's id as the hint, and
// respawns.
func TestHeartbeatGoneReRegisters(t *testing.T) {
	t.Parallel()
	for _, code := range []protocol.Code{protocol.CodeConflict, protocol.CodeNotFound} {
		t.Run(string(code), func(t *testing.T) {
			t.Parallel()
			f := newFixture(t)
			old := testutil.NewSleeper(t)
			f.spawner.watcherPID = old
			seam := f.useSeam(map[string][]fakeadapter.Response{
				"session register":  {okResp(registerDoc("brigade-sess-1", "payments-api", false)), okResp(registerDoc("brigade-sess-1", "payments-api", true))},
				"session heartbeat": {errResp(code, "")},
			})
			if exit, _, _ := f.run(SubSessionStart, f.startDoc("startup")); exit != 0 {
				t.Fatal(exit)
			}
			f.spawner.watcherPID = testutil.NewSleeper(t)
			if exit, out, _ := f.run(SubSessionStart, f.startDoc("clear")); exit != 0 || !strings.Contains(out, "(brigade-sess-1)") {
				t.Fatalf("exit %d out %q", exit, out)
			}
			if got := seam.verbs(); strings.Join(got, ",") != "describe,session register,session heartbeat,session register" {
				t.Fatalf("calls %q", got)
			}
			var reg protocol.SessionRegistration
			if err := json.Unmarshal(seam.callsFor("session register")[1].Stdin, &reg); err != nil {
				t.Fatal(err)
			}
			if reg.Resume == nil || reg.Resume.SessionID != "brigade-sess-1" {
				t.Fatalf("second registration resume %+v, want the map's id", reg.Resume)
			}
			testutil.Eventually(t, pollTimeout, pollInterval, func() bool { return !alive(old) })
			if f.spawner.count() != 2 {
				t.Fatalf("spawns %d, want 2", f.spawner.count())
			}
		})
	}
}

// TestResumeHint is the 3.7 / E0-5 (f) table: the by-native hint is sent
// for any source, a not_found or conflict answer falls back to a fresh
// registration (and rewrites by-native), and the hint is skipped when a
// live pidfile of another pid names the same Brigade session. A watcher whose
// host process is gone does not count: it is stopped, or a session that was
// killed and resumed at once would leave what waits for it behind.
func TestResumeHint(t *testing.T) {
	t.Parallel()
	for _, tc := range []struct {
		name        string
		source      string
		hint        bool
		otherLive   bool
		hostGone    bool
		responses   []fakeadapter.Response
		wantCalls   int
		wantResume  []string // per register call: the resume id or ""
		wantSession string
	}{
		{"hint honoured on resume", "resume", true, false, false, []fakeadapter.Response{okResp(registerDoc("old-sess", "payments-api", true))}, 1, []string{"old-sess"}, "old-sess"},
		{"hint honoured on startup too", "startup", true, false, false, []fakeadapter.Response{okResp(registerDoc("old-sess", "payments-api", true))}, 1, []string{"old-sess"}, "old-sess"},
		{"not_found falls back", "resume", true, false, false, []fakeadapter.Response{errResp(protocol.CodeNotFound, ""), okResp(registerDoc("new-sess", "payments-api", false))}, 2, []string{"old-sess", ""}, "new-sess"},
		{"conflict session_live falls back", "resume", true, false, false, []fakeadapter.Response{errResp(protocol.CodeConflict, "session_live"), okResp(registerDoc("new-sess", "payments-api", false))}, 2, []string{"old-sess", ""}, "new-sess"},
		{"hint skipped for another live watcher", "resume", true, true, false, []fakeadapter.Response{okResp(registerDoc("new-sess", "payments-api", false))}, 1, []string{""}, "new-sess"},
		{"no hint without by-native", "resume", false, false, false, []fakeadapter.Response{okResp(registerDoc("new-sess", "payments-api", false))}, 1, []string{""}, "new-sess"},
		{"a watcher of a process that is gone is stopped", "resume", true, true, true, []fakeadapter.Response{okResp(registerDoc("old-sess", "payments-api", true))}, 1, []string{"old-sess"}, "old-sess"},
		{"a session whose process is gone is closed for a server that has it as live", "resume", true, true, true, []fakeadapter.Response{errResp(protocol.CodeConflict, "session_live"), okResp(registerDoc("old-sess", "payments-api", true))}, 2, []string{"old-sess", "old-sess"}, "old-sess"},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			f := newFixture(t)
			seam := f.useSeam(map[string][]fakeadapter.Response{
				"session register": tc.responses,
				"session close":    {okResp(jsontext.Value(`{"session_id":"old-sess","state":"offline"}`))},
			})
			if tc.hint {
				if err := f.store().WriteByNative(f.nativeID, &sessionmap.ByNative{BrigadeSessionID: "old-sess", TeamRef: teamRef, SessionName: "payments-api"}); err != nil {
					t.Fatal(err)
				}
			}
			var other int
			if tc.otherLive {
				other = testutil.NewSleeper(t)
				host := 99999 // no process
				if !tc.hostGone {
					host = testutil.NewSleeper(t)
				}
				e := liveEntry(t, other, "old-sess", f.socket, pidfile.TokenSHA256("other"))
				if err := pidfile.Create(pidfile.Path(f.stateDir, host), e); err != nil {
					t.Fatal(err)
				}
			}
			if exit, out, errOut := f.run(SubSessionStart, f.startDoc(tc.source)); exit != 0 || !strings.Contains(out, "("+tc.wantSession+")") {
				t.Fatalf("exit %d out %q err %q", exit, out, errOut)
			}
			if got, want := len(seam.callsFor("session close")) == 1, tc.hostGone && tc.wantCalls == 2; got != want {
				t.Errorf("closed: %v, want %v", got, want)
			}
			calls := seam.callsFor("session register")
			if len(calls) != tc.wantCalls {
				t.Fatalf("%d register calls, want %d", len(calls), tc.wantCalls)
			}
			for i, c := range calls {
				var reg protocol.SessionRegistration
				if err := json.Unmarshal(c.Stdin, &reg); err != nil {
					t.Fatal(err)
				}
				got := ""
				if reg.Resume != nil {
					got = reg.Resume.SessionID
				}
				if got != tc.wantResume[i] {
					t.Errorf("register call %d resume %q, want %q", i, got, tc.wantResume[i])
				}
			}
			if m := f.mustMap(); m.BrigadeSessionID != tc.wantSession {
				t.Fatalf("map session %q, want %q", m.BrigadeSessionID, tc.wantSession)
			}
			if tc.otherLive && alive(other) == tc.hostGone {
				t.Errorf("the other watcher runs: %v", tc.hostGone)
			}
			bn, err := f.store().ReadByNative(f.nativeID)
			if err != nil || bn.BrigadeSessionID != tc.wantSession {
				t.Fatalf("by-native %+v %v, want %q", bn, err, tc.wantSession)
			}
		})
	}
}

// A session killed together with its watcher left its map behind, which says that
// its process is gone. With the process still there, the server's word stands.
func TestAMapLeftBehindSaysWhoseSessionEnded(t *testing.T) {
	t.Parallel()
	for name, gone := range map[string]bool{
		"its process is gone": true,
		"its process runs":    false,
		// In a home that a container or another machine shares, no process of
		// that number is here, and it runs all the same.
		"it was written elsewhere":                 false,
		"another start had the session in between": false,
	} {
		f := newFixture(t)
		seam := f.useSeam(map[string][]fakeadapter.Response{
			"session register": {
				okResp(registerDoc("old-sess", "payments-api", false)),
				errResp(protocol.CodeConflict, "session_live"), okResp(registerDoc("next-sess", "payments-api", false)),
			},
			"session close": {okResp(jsontext.Value(`{"session_id":"old-sess","state":"offline"}`))},
		})
		f.spawner.watcherPID = testutil.NewSleeper(t)
		if exit, out, errOut := f.run(SubSessionStart, f.startDoc("startup")); exit != 0 {
			t.Fatalf("exit %d out %q err %q", exit, out, errOut)
		}
		m := f.mustMap()
		if err := os.Remove(f.pidfilePath()); err != nil {
			t.Fatal(err)
		}
		if err := f.store().DeleteByPID(m.ClaudePID); err != nil {
			t.Fatal(err)
		}
		m.ClaudePID = 99999
		switch name {
		case "its process runs":
			m.ClaudePID = testutil.NewSleeper(t)
		case "it was written elsewhere":
			m.PIDSpace = "elsewhere"
		case "another start had the session in between":
			other, lookup := *m, f.deps.Lookup
			other.ClaudePID = testutil.NewSleeper(t)
			// After this start looked who had the session, and before it takes it.
			f.deps.Lookup = func(pid int) (procutil.Info, error) {
				if pid == 99999 {
					if err := f.store().WriteByPID(&other); err != nil {
						t.Error(err)
					}
				}
				return lookup(pid)
			}
		}
		if err := f.store().WriteByPID(m); err != nil {
			t.Fatal(err)
		}
		if exit, out, errOut := f.run(SubSessionStart, f.startDoc("resume")); exit != 0 {
			t.Fatalf("exit %d out %q err %q", exit, out, errOut)
		}
		if closed := len(seam.callsFor("session close")) == 1; closed != gone {
			t.Errorf("%s: closed %v", name, closed)
		}
	}
}

// Where a map is keyed by the conversation, the one of the process that was
// killed has this start's own key, and says by the process it names whose it is.
func TestAConversationsOwnMapSaysWhoseItIs(t *testing.T) {
	t.Parallel()
	f := newCodexFixture(t)
	r := newRun(cli.Streams{Out: io.Discard, Err: io.Discard}, f.env(), f.deps.withDefaults(), hookArgs{host: f.host})
	f.spawner.watcherPID = testutil.NewSleeper(t)
	f.useSeam(map[string][]fakeadapter.Response{"session register": {okResp(registerDoc("old-sess", "checkout", false))}})
	f.run(SubSessionStart, f.codexDoc("SessionStart", "startup"))
	m := f.mustMap()
	if m.PIDSpace == "" || m.PIDSpace != procutil.Space() {
		t.Fatalf("pid_space %q", m.PIDSpace)
	}
	other := testutil.NewSleeper(t)
	for host, want := range map[int]bool{99999: true, other: false, f.pid: false} {
		m.HostProcessPID = host
		if err := f.store().WriteByPID(m); err != nil {
			t.Fatal(err)
		}
		if got := r.leftByEnded(facts{host: f.host, pid: f.key(), stateDir: f.stateDir, hostProcessPID: f.pid}, f.store(), "old-sess"); got != want {
			t.Errorf("host %d of %d, %d: ended %v", host, f.pid, other, got)
		}
	}
}

// TestAdapterResolutionFailureLine is D36's context line: an adapter that
// cannot be resolved names the source (never the value), spawns nothing
// and writes no map. The option path of every other test is the control.
func TestAdapterResolutionFailureLine(t *testing.T) {
	t.Parallel()
	for _, tc := range []struct {
		name       string
		setup      func(f *fixture) []string
		wantName   string
		wantSource string
	}{
		{"relative option", func(*fixture) []string { return []string{config.OptionAdapterCommand + "=adapters/fake"} }, "supabase", "option"},
		{"unregistered team-file name", func(f *fixture) []string {
			// P7-6: the file names a dialect with no adapters.json entry;
			// the refusal fires at resolution, never execution.
			f.noAdapterOption = true
			f.seedTeamAdapter(f.t, "fs")
			return nil
		}, "fs", "profile"},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			f := newFixture(t)
			seam := f.useSeam(nil)
			extra := tc.setup(f)
			exit, out, errOut := f.run(SubSessionStart, f.startDoc("startup"), extra...)
			if exit != 0 {
				t.Fatal(exit)
			}
			want := "Brigade: not connected (config): the team's adapter \"" + tc.wantName + "\" could not be resolved from " + tc.wantSource + "; run `brigade team status` in a terminal"
			if got := lines(out); len(got) != 1 || got[0] != want {
				t.Fatalf("stdout %q\nwant  %q", out, want)
			}
			if strings.Contains(out, "adapters/fake") || strings.Contains(errOut, "adapters/fake") {
				t.Fatal("the value was echoed")
			}
			if len(seam.calls) != 0 || f.spawner.count() != 0 || f.mapExists() {
				t.Fatalf("calls %d spawns %d map %v after a resolution failure", len(seam.calls), f.spawner.count(), f.mapExists())
			}
		})
	}
}

// TestPolicyWarnings is 6.8/6.10 in the hook: the effective policy lands
// in the map, the registration and the context line, and each way of
// arriving at refuse prints its fixed warning as a line of its own.
func TestPolicyWarnings(t *testing.T) {
	t.Parallel()
	for _, tc := range []struct {
		name        string
		extra       []string
		readFile    func(settings string) func(string) ([]byte, error)
		wantPolicy  string
		wantWarning func(settings string) string
	}{
		{"default accept", nil, nil, "accept", nil},
		{"option refuse", []string{config.OptionTeamInbound + "=refuse"}, nil, "refuse", nil},
		{"option hold is hold with no warning (P5-9)", []string{config.OptionTeamInbound + "=hold"}, nil, "hold", nil},
		{"option junk is refuse with a warning", []string{config.OptionTeamInbound + "=sometimes"}, nil, "refuse", func(string) string { return config.WarnInboundInvalid }},
		{"native refuse in the project file", nil, func(settings string) func(string) ([]byte, error) {
			return func(p string) ([]byte, error) {
				if p == settings {
					return []byte(`{"crossSessionInbound": "refuse"}`), nil
				}
				return nil, os.ErrNotExist
			}
		}, "refuse", func(settings string) string {
			return policy.Scan{Found: true, Value: "refuse", File: settings}.Warning()
		}},
		{"native hold in the user file", nil, func(settings string) func(string) ([]byte, error) {
			return func(p string) ([]byte, error) {
				if strings.HasSuffix(p, "/settings.json") && p != settings {
					return []byte(`{"crossSessionInbound": "hold"}`), nil
				}
				return nil, os.ErrNotExist
			}
		}, "refuse", nil},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			f := newFixture(t)
			// P7-6: the project settings file lives under the seeded
			// checkout the session actually runs in.
			settings := filepath.Join(f.cwd, ".claude", "settings.json")
			if tc.readFile != nil {
				f.deps.ReadFile = tc.readFile(settings)
			}
			wantWarning := ""
			if tc.wantWarning != nil {
				wantWarning = tc.wantWarning(settings)
			}
			seam := f.useSeam(map[string][]fakeadapter.Response{"session register": {okResp(registerDoc("brigade-sess-1", "payments-api", false))}})
			exit, out, _ := f.run(SubSessionStart, f.startDoc("startup"), tc.extra...)
			if exit != 0 {
				t.Fatal(exit)
			}
			got := lines(out)
			if !strings.Contains(got[0], "; inbound: "+tc.wantPolicy+";") {
				t.Fatalf("line %q lacks inbound %s", got[0], tc.wantPolicy)
			}
			switch {
			case wantWarning == "" && tc.name != "native hold in the user file" && len(got) != 1:
				t.Fatalf("%d lines, want 1: %q", len(got), got)
			case wantWarning != "" && (len(got) != 2 || got[1] != wantWarning):
				t.Fatalf("lines %q, want the warning %q second", got, wantWarning)
			case tc.name == "native hold in the user file" && (len(got) != 2 || !strings.Contains(got[1], `"crossSessionInbound": "hold"`) || !strings.Contains(got[1], f.dirs.ClaudeConfig)):
				t.Fatalf("lines %q, want a warning naming hold and the user file", got)
			}
			if m := f.mustMap(); m.Inbound != tc.wantPolicy {
				t.Fatalf("map inbound %q", m.Inbound)
			}
			var reg protocol.SessionRegistration
			if err := json.Unmarshal(seam.callsFor("session register")[0].Stdin, &reg); err != nil {
				t.Fatal(err)
			}
			if reg.Inbound != tc.wantPolicy {
				t.Fatalf("registered inbound %q", reg.Inbound)
			}
			if spec := f.spawner.last(t); envValue(spec.Env, "BRIGADE_TEAM_INBOUND") != tc.wantPolicy {
				t.Fatalf("watcher BRIGADE_TEAM_INBOUND=%q", envValue(spec.Env, "BRIGADE_TEAM_INBOUND"))
			}
		})
	}
}

// TestAnOptionTheParserRefusesIsNamedInTheLine (work item 439): a value
// that is no true/false for one of the four options that take one, or a
// config_dir that is not an absolute path, leaves the session without
// Brigade, as it did, and the one line names the option and where it is
// fixed. It used to read `not connected (config); run `brigade team
// join“, which named no option and a remedy that cures none. The value is
// never in the line, nothing is spawned and no map is written.
func TestAnOptionTheParserRefusesIsNamedInTheLine(t *testing.T) {
	t.Parallel()
	for _, tc := range []struct {
		option, variable, reason string
	}{
		{"share_workspace_label", config.OptionShareWorkspaceLabel, config.ReasonInvalidBoolean},
		{"share_doing", config.OptionShareDoing, config.ReasonInvalidBoolean},
		{"poll_on_prompt", config.OptionPollOnPrompt, config.ReasonInvalidBoolean},
		{"claude_inbound_setting", config.OptionClaudeInboundSetting, config.ReasonInvalidBoolean},
		{"config_dir", config.OptionConfigDir, config.ReasonRelativePath},
	} {
		t.Run(tc.option, func(t *testing.T) {
			t.Parallel()
			f := newFixture(t)
			seam := f.useSeam(map[string][]fakeadapter.Response{"session register": {okResp(registerDoc("brigade-sess-1", "payments-api", false))}})
			const value = "a-value-nobody-meant"
			exit, out, errOut := f.run(SubSessionStart, f.startDoc("startup"), tc.variable+"="+value)
			if exit != 0 {
				t.Fatalf("exit %d: %s", exit, errOut)
			}
			want := "Brigade: not connected (config: " + tc.reason + "); fix the `" + tc.option + "` option in your settings"
			if got := lines(out); len(got) != 1 || got[0] != want {
				t.Fatalf("stdout %q\nwant  %q", out, want)
			}
			if strings.Contains(out, value) || strings.Contains(out, "team join") {
				t.Fatalf("the line carries the value or names a join: %q", out)
			}
			if len(seam.calls) != 0 || f.spawner.count() != 0 || f.mapExists() {
				t.Fatalf("calls %d spawns %d map %v after an option the parser refused", len(seam.calls), f.spawner.count(), f.mapExists())
			}
		})
	}
	// A config failure that names no option keeps the line it had.
	if got, want := optionsLine(&protocol.Error{Code: protocol.CodeConfig}), notConnected(protocol.CodeConfig); got != want {
		t.Fatalf("a failure with no option: %q, want %q", got, want)
	}
}

// TestAStatusThatIsNeitherWordIsSaidAtTheStart (work item 439): `status`
// set to anything but on or off switches the end-of-turn ask off, and the
// session says so in a line of its own at its start, as it does for every
// other option whose values are on and off. The line was written with the
// option and said by nothing. A JSON true in an options file is such a
// value: the file's `"status": true` is read as off, with the line.
func TestAStatusThatIsNeitherWordIsSaidAtTheStart(t *testing.T) {
	t.Parallel()
	t.Run("the option in Claude Code", func(t *testing.T) {
		t.Parallel()
		for value, wantLine := range map[string]bool{"maybe": true, "true": true, "off": false, "on": false} {
			f := newFixture(t)
			f.useSeam(map[string][]fakeadapter.Response{"session register": {okResp(registerDoc("brigade-sess-1", "payments-api", false))}})
			exit, out, errOut := f.run(SubSessionStart, f.startDoc("startup"), config.OptionStatus+"="+value)
			if exit != 0 {
				t.Fatalf("%s: exit %d: %s", value, exit, errOut)
			}
			if got := slices.Contains(lines(out), config.WarnStatusInvalid); got != wantLine {
				t.Fatalf("status %q: the line said %v, want %v:\n%s", value, got, wantLine, out)
			}
		}
	})
	t.Run("a JSON true in Muse Code's options file", func(t *testing.T) {
		t.Parallel()
		f := newMuseFixture(t)
		f.deps.ReadFile = os.ReadFile
		if err := os.MkdirAll(f.configDir, 0o700); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(filepath.Join(f.configDir, config.MuseOptionsFile), []byte(`{"status": true}`), 0o600); err != nil {
			t.Fatal(err)
		}
		f.useSeam(map[string][]fakeadapter.Response{"session register": {okResp(registerDoc("brigade-sess-1", "payments-api", false))}})
		exit, out, errOut := f.run(SubSessionStart, f.startDoc("startup"))
		if exit != 0 {
			t.Fatalf("exit %d: %s", exit, errOut)
		}
		if !slices.Contains(lines(out), config.WarnStatusInvalid) {
			t.Fatalf("the start did not say that `status` is neither word:\n%s", out)
		}
	})
}

// TestRegistrationCarriesTheBrigadeVersion pins card 29's hook half
// (brigade_version, C-46): the registration names the version of the
// binary registering — Brigade's own, beside the host's, which
// harness_version has always carried — and a binary with no version to
// claim sends no member at all rather than the word "unknown". A test
// binary IS such a binary, which is why the version is injected.
func TestRegistrationCarriesTheBrigadeVersion(t *testing.T) {
	t.Parallel()
	for name, claimed := range map[string]*string{"a stamped binary": new("0.10.0"), "a binary with no version": nil} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			f := newFixture(t)
			f.deps.BrigadeVersion = func() *string { return claimed }
			seam := f.useSeam(map[string][]fakeadapter.Response{"session register": {okResp(registerDoc("brigade-sess-1", "payments-api", false))}})
			if exit, _, _ := f.run(SubSessionStart, f.startDoc("startup")); exit != 0 {
				t.Fatal(exit)
			}
			raw := seam.callsFor("session register")[0].Stdin
			var reg protocol.SessionRegistration
			if err := json.Unmarshal(raw, &reg); err != nil {
				t.Fatal(err)
			}
			switch {
			case claimed == nil && strings.Contains(string(raw), "brigade_version"):
				t.Errorf("the registration names brigade_version from a binary with no version: %s", raw)
			case claimed != nil && (reg.BrigadeVersion == nil || *reg.BrigadeVersion != *claimed):
				t.Errorf("registered brigade_version %v, want %q: %s", reg.BrigadeVersion, *claimed, raw)
			}
			// The host's version is a different fact and still travels.
			if reg.HarnessVersion == "" {
				t.Errorf("harness_version is empty: %s", raw)
			}
		})
	}
}

// TestRegistrationAndStartHeartbeatCarryTheSyncPeer pins card 33's hook
// half (sync_peer, C-47; plan folder-sync.md 4.2): when the hook knows a
// sync peer the registration and the continue path's heartbeat both name
// it, and when it knows none — production at this commit, since the
// watcher's sync adapter attaches after the registration — neither call
// carries the member at all, which is what leaves a stored peer standing.
func TestRegistrationAndStartHeartbeatCarryTheSyncPeer(t *testing.T) {
	t.Parallel()
	known := "syncthing:AAAAAAA-BBBBBBB"
	for name, peer := range map[string]*string{"a known peer": &known, "no peer": nil} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			f := newFixture(t)
			f.spawner.watcherPID = testutil.NewSleeper(t)
			if peer != nil {
				f.deps.SyncPeer = func() *string { return peer }
			}
			seam := f.useSeam(map[string][]fakeadapter.Response{
				"session register":  {okResp(registerDoc("brigade-sess-1", "payments-api", false))},
				"session heartbeat": {okResp(heartbeatDoc())},
			})
			if exit, _, errOut := f.run(SubSessionStart, f.startDoc("startup")); exit != 0 {
				t.Fatalf("exit %d: %s", exit, errOut)
			}
			// /clear keeps the session: the continue path heartbeats.
			f.nativeID = "d2c72366-0000-4000-8000-000000000002"
			if exit, _, errOut := f.run(SubSessionStart, f.startDoc("clear")); exit != 0 {
				t.Fatalf("clear: exit %d: %s", exit, errOut)
			}
			for _, verb := range []string{"session register", "session heartbeat"} {
				calls := seam.callsFor(verb)
				if len(calls) != 1 {
					t.Fatalf("%d %q calls, want one", len(calls), verb)
				}
				var members map[string]any
				if err := json.Unmarshal(calls[0].Stdin, &members); err != nil {
					t.Fatal(err)
				}
				got, present := members["sync_peer"]
				switch {
				case peer == nil && present:
					t.Errorf("%s names sync_peer %v from a hook that knows none: %s", verb, got, calls[0].Stdin)
				case peer != nil && got != *peer:
					t.Errorf("%s sync_peer %v, want %q: %s", verb, got, *peer, calls[0].Stdin)
				}
			}
		})
	}
}

// TestShadowingWarning is E0-8 (e): any `brigade` on the hook's PATH
// other than the plugin's own bootstrap earns the warning; none, or a
// symlink to the plugin's, does not.
func TestShadowingWarning(t *testing.T) {
	t.Parallel()
	for _, tc := range []struct {
		name string
		kind string // "shadow", "symlink", "none", "nonexec"
		warn bool
	}{
		{"another brigade first on PATH", "shadow", true},
		{"a symlink to the plugin's bootstrap", "symlink", false},
		{"nothing on PATH", "none", false},
		{"a non-executable file is not a shadow", "nonexec", false},
		// With no absolute CLAUDE_PLUGIN_ROOT the hook cannot tell the plugin's
		// own bootstrap from a shadow; it stays silent rather than name a path
		// that could be the plugin's (F1, P5-13).
		{"no plugin path known: fail closed, no warning", "noplugin", false},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			f := newFixture(t)
			f.useSeam(map[string][]fakeadapter.Response{"session register": {okResp(registerDoc("brigade-sess-1", "payments-api", false))}})
			dir := filepath.Join(f.dirs.Root, "path-bin")
			if err := os.MkdirAll(dir, 0o700); err != nil {
				t.Fatal(err)
			}
			decoy := filepath.Join(dir, "brigade")
			switch tc.kind {
			case "shadow":
				testutil.WriteExecutable(t, decoy, []byte("#!/bin/sh\nexit 0\n"))
			case "symlink":
				if err := os.Symlink(f.pluginBin, decoy); err != nil {
					t.Fatal(err)
				}
			case "nonexec":
				if err := os.WriteFile(decoy, []byte("not a program"), 0o600); err != nil {
					t.Fatal(err)
				}
			case "noplugin":
				testutil.WriteExecutable(t, decoy, []byte("#!/bin/sh\nexit 0\n"))
			}
			env := []string{"PATH=" + dir + string(os.PathListSeparator) + f.emptyPath()}
			if tc.kind == "noplugin" {
				env = append(env, "CLAUDE_PLUGIN_ROOT=relative-plugin-root") // not absolute: the hook resolves no pluginBin
			}
			exit, out, _ := f.run(SubSessionStart, f.startDoc("startup"), env...)
			if exit != 0 {
				t.Fatal(exit)
			}
			got := lines(out)
			if tc.warn {
				want := shadowLine(decoy)
				if len(got) != 2 || got[1] != want {
					t.Fatalf("lines %q, want the warning %q", got, want)
				}
				return
			}
			if len(got) != 1 {
				t.Fatalf("lines %q, want no warning", got)
			}
		})
	}
}

// TestNoSocketNoWatcher: a host without an inbox socket registers, records
// an empty socket_path and starts no watcher (poll_on_prompt is the
// fallback); the socket case above is the control.
func TestNoSocketNoWatcher(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	f.seedTeam(t)
	f.noSocket = true
	f.useSeam(map[string][]fakeadapter.Response{"session register": {okResp(registerDoc("brigade-sess-1", "payments-api", false))}})
	exit, out, errOut := f.run(SubSessionStart, f.startDoc("startup"))
	if exit != 0 || !strings.Contains(out, "(brigade-sess-1)") {
		t.Fatalf("exit %d out %q", exit, out)
	}
	if f.spawner.count() != 0 || !strings.Contains(errOut, "watcher is not started") {
		t.Fatalf("spawns %d stderr %q", f.spawner.count(), errOut)
	}
	if m := f.mustMap(); m.SocketPath != "" {
		t.Fatalf("socket_path %q", m.SocketPath)
	}
}

// TestPermissionModeRecorded: the SessionStart document's permission_mode
// lands in the map when present and is diagnostics only (the policy above
// never depends on it).
func TestPermissionModeRecorded(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	f.seedTeam(t)
	f.useSeam(map[string][]fakeadapter.Response{"session register": {okResp(registerDoc("brigade-sess-1", "payments-api", false))}})
	doc := f.doc(map[string]any{"session_id": f.nativeID, "cwd": f.cwd, "hook_event_name": "SessionStart", "source": "startup", "permission_mode": "bypassPermissions"})
	if exit, out, _ := f.run(SubSessionStart, doc); exit != 0 || !strings.Contains(out, "inbound: accept") {
		t.Fatalf("exit %d out %q", exit, out)
	}
	if m := f.mustMap(); m.PermissionMode != "bypassPermissions" {
		t.Fatalf("permission_mode %q", m.PermissionMode)
	}
}

// TestPlantedMapIsReplaced: a by-pid map that fails the privacy check is
// not trusted and is overwritten by the registration (3.2: a planted map
// cannot survive to the first Bash call).
func TestPlantedMapIsReplaced(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	f.seedTeam(t)
	f.useSeam(map[string][]fakeadapter.Response{"session register": {okResp(registerDoc("brigade-sess-1", "payments-api", false))}})
	path, _ := f.store().ByPIDPath(f.pid)
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		t.Fatal(err)
	}
	planted := `{"claude_pid":` + strconv.Itoa(f.pid) + `,"brigade_session_id":"planted","team_key":"evil","config_dir":"/evil","inbound":"accept","adapter_command":["/evil/adapter"]}`
	if err := os.WriteFile(path, []byte(planted), 0o644); err != nil { //nolint:gosec // G306: the planted, world-readable map is the PRECONDITION
		t.Fatal(err)
	}
	if exit, out, _ := f.run(SubSessionStart, f.startDoc("startup")); exit != 0 || !strings.Contains(out, "(brigade-sess-1)") {
		t.Fatalf("exit %d out %q", exit, out)
	}
	m := f.mustMap()
	if m.BrigadeSessionID != "brigade-sess-1" || m.TeamKey != f.teamKey {
		t.Fatalf("map %+v", *m)
	}
	if fi, err := os.Stat(path); err != nil || fi.Mode().Perm() != 0o600 {
		t.Fatalf("map mode after rewrite: %v %v", fi, err)
	}
}

// TestStopWatcherIgnoresGonePid: the SIGTERM path tolerates a pid that
// vanished between the check and the signal.
func TestStopWatcherIgnoresGonePid(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	r := newRun(streamsOf(t), f.env(), f.deps.withDefaults(), hookArgs{level: "info"})
	dead := testutil.NewSleeper(t)
	if err := syscall.Kill(dead, syscall.SIGTERM); err != nil {
		t.Fatal(err)
	}
	testutil.Eventually(t, pollTimeout, pollInterval, func() bool { return !alive(dead) })
	r.stopWatcher(pidfile.Entry{PID: dead, StartToken: "x"}, facts{pid: f.pid, stateDir: f.stateDir})
}
