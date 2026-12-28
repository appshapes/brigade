//go:build !windows

package hook

import (
	"cmp"
	"encoding/json/jsontext"
	"encoding/json/v2"
	"io"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/cli"
	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/inbound"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/protocol"
	"github.com/appshapes/brigade/internal/testutil"
	"github.com/appshapes/brigade/internal/testutil/fakeadapter"
)

// museStartDoc is a SessionStart document as Muse Code 1.4.10 writes it
// (measured, docs/experiments/muse-participation.md §5): no session_title,
// transcript_path null, a model and a permission_mode.
func (f *fixture) museStartDoc(mode string) string {
	return f.doc(map[string]any{
		"session_id": f.nativeID, "cwd": f.cwd, "hook_event_name": "SessionStart", "source": "startup",
		"permission_mode": mode, "model": "muse-wonder-full-1.0", "transcript_path": nil,
	})
}

// TestMuseSessionStart is the Muse Code counterpart of
// TestSessionStartRegistersSession (card 88): the session is keyed by the
// hook's parent pid, registered as harness muse with the document's model,
// the by-host pointer is written for the shell's MUSE_SESSION_ID, the
// watcher is spawned in sink mode on a fresh per-watcher sink, the context
// line is followed by the arming line naming the bootstrap, and nothing
// under the Claude config directory is read or written.
func TestMuseSessionStart(t *testing.T) {
	t.Parallel()
	f := newMuseFixture(t)
	watcher := testutil.NewSleeper(t)
	f.spawner.watcherPID = watcher
	claudeReads := 0
	f.deps.ReadFile = func(path string) ([]byte, error) {
		if strings.HasPrefix(path, f.dirs.ClaudeConfig) {
			claudeReads++
		}
		return os.ReadFile(path)
	}
	f.deps.WriteFile = func(path string, _ []byte, _ os.FileMode) error {
		t.Errorf("a Muse session wrote %s", path)
		return nil
	}
	exit, out, errOut := f.run(SubSessionStart, f.museStartDoc("bypassPermissions"))
	if exit != 0 {
		t.Fatalf("exit %d: %s", exit, errOut)
	}
	got := lines(out)
	if len(got) != 2 {
		t.Fatalf("stdout %q, want the context line and the arming line", out)
	}
	// No registry and no session_title on Muse: the name is the checkout's
	// directory name, which the fixture's cwd ends in.
	// The commands are named by the package's path: this host's shell has
	// no brigade on PATH (work item 432).
	if want := "Brigade: this session is \"checkout\" (brigade-sess-1) in team \"ops\"; inbound: accept; teammates: run `" + f.pluginBin + " sessions`. Use `" + f.pluginBin + " sessions` and `" + f.pluginBin + " send`."; got[0] != want {
		t.Fatalf("line 1 %q\nwant   %q", got[0], want)
	}
	if !strings.HasPrefix(got[1], "Brigade: team messages reach this session through your Monitor tool.") ||
		!strings.Contains(got[1], "persistent, wake_delay_ms 0") ||
		!strings.Contains(got[1], "`"+f.pluginBin+" inbox follow`") || !strings.Contains(got[1], "`"+f.pluginBin+" send`") ||
		!strings.Contains(got[1], "never stop the monitor") {
		t.Fatalf("arming line %q", got[1])
	}
	// The command is whole between its backticks (work item 249): the line
	// once ended it " inbox follow . Each", and a model armed its monitor
	// on `inbox follow .`, which the command refuses.
	if strings.Contains(got[1], "follow .") || strings.Contains(got[1], "follow. ") {
		t.Fatalf("the arming line's command runs into a full stop: %q", got[1])
	}
	if claudeReads != 0 {
		t.Fatalf("a Muse session read %d file(s) under the Claude config directory", claudeReads)
	}
	if got := f.dumpVerbs(); strings.Join(got, ",") != "describe,session register" {
		t.Fatalf("adapter children %q", got)
	}
	for _, inv := range f.dump() {
		for name := range inv.Env {
			if strings.HasPrefix(name, "MUSE_") || name == "CLAUDE_PID" || strings.HasPrefix(name, "CLAUDE_CODE_MESSAGING_") {
				t.Errorf("adapter child %s %s received %s", inv.Group, inv.Verb, name)
			}
		}
	}
	m := f.mustMap()
	switch {
	case m.Harness != string(config.HostMuse), m.Model != "muse-wonder-full-1.0", m.ClaudePID != f.pid,
		m.ClaudeSessionID != f.nativeID, m.BrigadeSessionID != "brigade-sess-1", m.SocketPath != "",
		m.TranscriptPath != "", m.PermissionMode != "bypassPermissions", m.Inbound != "accept",
		m.PluginBin != f.pluginBin, m.SessionName != "checkout", m.HarnessVersion != "unknown", m.Entrypoint != "", m.NonInteractive:
		t.Fatalf("map %+v", *m)
	}
	ptr, err := f.store().ReadByHost(string(config.HostMuse), f.nativeID)
	if err != nil || ptr.HostPID != f.pid || ptr.BrigadeSessionID != "brigade-sess-1" {
		t.Fatalf("by-host pointer %+v %v", ptr, err)
	}
	if f.spawner.count() != 1 {
		t.Fatalf("watcher spawns %d, want 1", f.spawner.count())
	}
	spec := f.spawner.last(t)
	if len(spec.Args) != 3 || spec.Args[0] != "watch" || spec.Args[1] != "--sink" {
		t.Fatalf("spec args %q", spec.Args)
	}
	sink := spec.Args[2]
	if filepath.Dir(sink) != inbound.SinkDir(f.stateDir, "brigade-sess-1") || !strings.HasSuffix(sink, ".ndjson") {
		t.Fatalf("sink %q is not a per-watcher file under the session's inbox directory", sink)
	}
	for _, e := range spec.Env {
		if strings.HasPrefix(e, "CLAUDE_CODE_MESSAGING_") || strings.HasPrefix(e, "MUSE_") {
			t.Errorf("watcher env carries %s", e)
		}
	}
	if !strings.Contains(strings.Join(spec.Env, "\n"), "BRIGADE_CLAUDE_PID="+strconv.Itoa(f.pid)+"\n") {
		t.Fatalf("watcher env lacks the host pid: %v", spec.Env)
	}

	// The Muse SessionEnd: the watcher is signalled and every file of the
	// session is removed within the hook's few hundred milliseconds, and
	// no adapter is spawned for a close the host would kill anyway.
	exit, _, errOut = f.run(SubSessionEnd, f.endDoc("other"))
	if exit != 0 {
		t.Fatalf("session-end exit %d: %s", exit, errOut)
	}
	if got := f.dumpVerbs(); strings.Join(got, ",") != "describe,session register" {
		t.Fatalf("adapter children after session-end %q: a Muse session-end makes no adapter call", got)
	}
	if f.mapExists() {
		t.Fatal("the map survived session-end")
	}
	if _, err := f.store().ReadByHost(string(config.HostMuse), f.nativeID); err == nil {
		t.Fatal("the by-host pointer survived session-end")
	}
}

// TestMuseSessionStartNeedsAParent pins the one failure the Muse facts
// add: a hook whose parent is init (or none) cannot key a session.
func TestMuseSessionStartNeedsAParent(t *testing.T) {
	t.Parallel()
	f := newMuseFixture(t)
	f.deps.Getppid = func() int { return 1 }
	exit, out, _ := f.run(SubSessionStart, f.museStartDoc("default"))
	if exit != 0 || !strings.HasPrefix(out, "Brigade: not connected (config)") {
		t.Fatalf("exit %d out %q", exit, out)
	}
	if f.spawner.count() != 0 {
		t.Fatal("a watcher was spawned for an unkeyable session")
	}
}

// TestMusePromptKeepsAccept pins decision D5 (card 88): under Muse the
// card-50 parity rule does not apply, so a bypassPermissions prompt leaves
// the policy at accept and writes nothing under the Claude config
// directory; and the prompt hook keeps the sink watcher alive.
func TestMusePromptKeepsAccept(t *testing.T) {
	t.Parallel()
	f := newMuseFixture(t)
	f.spawner.watcherPID = testutil.NewSleeper(t)
	f.deps.WriteFile = func(path string, _ []byte, _ os.FileMode) error {
		t.Errorf("a Muse session wrote %s", path)
		return nil
	}
	if exit, _, errOut := f.run(SubSessionStart, f.museStartDoc("bypassPermissions")); exit != 0 {
		t.Fatalf("exit %d: %s", exit, errOut)
	}
	exit, out, errOut := f.run(SubPrompt, f.doc(map[string]any{
		"session_id": f.nativeID, "cwd": f.cwd, "hook_event_name": "UserPromptSubmit",
		"permission_mode": "bypassPermissions", "prompt": "never read", "model": "muse-wonder-full-1.0", "transcript_path": nil,
	}))
	if exit != 0 {
		t.Fatalf("prompt exit %d: %s", exit, errOut)
	}
	for _, l := range lines(out) {
		if strings.Contains(l, "refuse") || strings.Contains(l, "crossSessionInbound") {
			t.Fatalf("the prompt printed a parity line on Muse: %q", l)
		}
	}
	if m := f.mustMap(); m.Inbound != "accept" || m.PermissionMode != "bypassPermissions" {
		t.Fatalf("map after prompt %+v", *m)
	}
}

// TestMuseByteCap pins the hook's stdout byte cap on Muse (card 88): a
// line that would carry the output over museByteCap does not fit, and the
// cap counts bytes, not code points.
func TestMuseByteCap(t *testing.T) {
	t.Parallel()
	r := &run{byteCap: 100}
	if !r.fits(strings.Repeat("a", 99)) {
		t.Fatal("99 bytes plus a newline should fit under 100")
	}
	if r.fits(strings.Repeat("a", 100)) {
		t.Fatal("100 bytes plus a newline should not fit under 100")
	}
	// Twenty three-byte characters: 20 code points, 60 bytes; four of them
	// are 240 bytes, over the cap, while well under OutputCap's points.
	r = &run{byteCap: 100}
	if r.fits(strings.Repeat("€", 80)) {
		t.Fatal("240 bytes of 80 code points should not fit under a 100-byte cap")
	}
	claude := &run{}
	if !claude.fits(strings.Repeat("€", 3000)) {
		t.Fatal("without a byte cap only OutputCap applies")
	}
}

// TestMuseOptionsFileReachesTheHook pins D4 (card 88): a muse-options.json
// under the config directory the hook resolves from HOME sets the options
// a Claude session would get from CLAUDE_PLUGIN_OPTION_*, and a file that
// is not an object earns one line and the defaults.
func TestMuseOptionsFileReachesTheHook(t *testing.T) {
	t.Parallel()
	f := newMuseFixture(t)
	f.spawner.watcherPID = testutil.NewSleeper(t)
	f.noAdapterOption = true
	// The fixture's default reader answers only Claude's settings path; a
	// Muse hook reads the options file for real.
	f.deps.ReadFile = os.ReadFile
	path := filepath.Join(f.configDir, config.MuseOptionsFile)
	if err := os.MkdirAll(f.configDir, 0o700); err != nil {
		t.Fatal(err)
	}
	// The adapter option moves into the file — as the TEXT a Claude option
	// would carry, a JSON array rendered as a string — and the inbound
	// policy with it.
	optionText, err := json.Marshal(f.adapterOption())
	if err != nil {
		t.Fatal(err)
	}
	body := `{"adapter_command": ` + string(optionText) + `, "team_inbound": "hold"}`
	if err := os.WriteFile(path, []byte(body), 0o600); err != nil {
		t.Fatal(err)
	}
	exit, out, errOut := f.run(SubSessionStart, f.museStartDoc("default"))
	if exit != 0 {
		t.Fatalf("exit %d: %s", exit, errOut)
	}
	if m := f.mustMap(); m.Inbound != "hold" {
		t.Fatalf("the options file did not reach the hook: inbound %q (stdout %q)", m.Inbound, out)
	}
	if strings.Contains(out, config.WarnOptionsUnusable(path)) {
		t.Fatalf("a usable file earned the warning: %q", out)
	}
}

// museStopDoc is a Stop document as Muse Code 1.5.5 writes it (measured,
// docs/experiments/idle-wake-on-the-latest-versions.md).
func (f *fixture) museStopDoc(active bool) string {
	return f.doc(map[string]any{
		"session_id": f.nativeID, "cwd": f.cwd, "hook_event_name": "Stop", "stop_hook_active": active,
		"last_assistant_message": "Hello.", "turn_id": "t1", "permission_mode": "default",
		"model": "muse-spark-1.3", "model_provider": "meta", "transcript_path": nil,
	})
}

// museServed are the arguments of the process an open Muse session's hooks
// run under, and museExec those of a headless run (measured on 1.5.5).
var (
	museServed = []string{"/u/.local/bin/muse-bin-1.5.5", "serve", "--per-run-startup-input", "/u/run/startup.input"}
	museExec   = []string{"/u/.local/bin/muse-bin-1.5.5", "exec", "--per-run-startup-input", "Say hello."}
)

// TestMuseStopAsksForTheMonitor (work item 679, ADR 0088): the first turn's
// end asks for the monitor, once for each conversation and Brigade session,
// and the ask names the package's command whole.
func TestMuseStopAsksForTheMonitor(t *testing.T) {
	t.Parallel()
	f := newMuseFixture(t)
	f.spawner.watcherPID = testutil.NewSleeper(t)
	asked := 0
	f.deps.Args = func(pid int) ([]string, error) {
		asked = pid
		return museServed, nil
	}
	if exit, out, _ := f.run(SubStop, f.museStopDoc(false)); exit != 0 || out != "" {
		t.Fatalf("a session that is not registered: exit %d out %q", exit, out)
	}
	if exit, _, errOut := f.run(SubSessionStart, f.museStartDoc("default")); exit != 0 {
		t.Fatalf("session-start exit %d: %s", exit, errOut)
	}
	exit, out, errOut := f.run(SubStop, f.museStopDoc(false))
	var answer struct{ Decision, Reason string }
	if err := json.Unmarshal([]byte(out), &answer, json.MatchCaseInsensitiveNames(true)); exit != 0 || err != nil {
		t.Fatalf("exit %d out %q err %v: %s", exit, out, err, errOut)
	}
	if answer.Decision != "block" || !strings.Contains(answer.Reason, "`"+f.pluginBin+" inbox follow` is running now, do nothing") ||
		!strings.Contains(answer.Reason, "persistent, wake_delay_ms 0") ||
		!strings.Contains(answer.Reason, "a monitor armed before a resume ended with that run") {
		t.Fatalf("answer %+v", answer)
	}
	if asked != f.pid {
		t.Fatalf("the arguments of pid %d were read, want the session's %d", asked, f.pid)
	}
	if _, out, _ = f.run(SubStop, f.museStopDoc(false)); out != "" {
		t.Fatalf("asked again in the same session: %q", out)
	}
	// A new Brigade session of the same process (a team move) needs a
	// monitor of its own.
	m := f.mustMap()
	m.BrigadeSessionID = "brigade-sess-2"
	if err := f.store().WriteByPID(m); err != nil {
		t.Fatal(err)
	}
	if _, out, _ = f.run(SubStop, f.museStopDoc(false)); !strings.Contains(out, "inbox follow") {
		t.Fatalf("a new Brigade session was not asked: %q", out)
	}
	// So does a new conversation in it: the follower ends with the old id.
	f.nativeID = "11111111-2222-4333-8444-555555555555"
	m.ClaudeSessionID = f.nativeID
	if err := f.store().WriteByPID(m); err != nil {
		t.Fatal(err)
	}
	if _, out, _ = f.run(SubStop, f.museStopDoc(false)); !strings.Contains(out, "inbox follow") {
		t.Fatalf("a new conversation was not asked: %q", out)
	}
}

// TestMuseStopKeepsQuiet holds the Stops that ask nothing, and that none of
// them uses up the one ask.
func TestMuseStopKeepsQuiet(t *testing.T) {
	t.Parallel()
	for name, tc := range map[string]struct {
		args    []string
		argsErr error
		active  bool
		other   bool
		inbound string
		request string
		noStamp bool
	}{
		"a headless run":               {args: museExec},
		"a form that is not known":     {args: []string{"muse"}},
		"arguments that are not read":  {argsErr: os.ErrPermission},
		"a turn a Stop answer goes on": {args: museServed, active: true},
		"another session's document":   {args: museServed, other: true},
		"a server of another form":     {args: []string{"muse", "serve", "--listen"}},
		"a member who holds":           {args: museServed, inbound: "hold"},
		"a session asked to hold":      {args: museServed, request: "hold"},
		"a stamp that is not written":  {args: museServed, noStamp: true},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			f := newMuseFixture(t)
			f.spawner.watcherPID = testutil.NewSleeper(t)
			f.deps.Args = func(int) ([]string, error) { return tc.args, tc.argsErr }
			if exit, _, errOut := f.run(SubSessionStart, f.museStartDoc("default")); exit != 0 {
				t.Fatalf("session-start exit %d: %s", exit, errOut)
			}
			if tc.inbound != "" || tc.request != "" {
				m := f.mustMap()
				m.Inbound, m.InboundRequest = cmp.Or(tc.inbound, m.Inbound), tc.request
				m.InboundDecided = ""
				if err := f.store().WriteByPID(m); err != nil {
					t.Fatal(err)
				}
			}
			if tc.noStamp {
				if err := os.MkdirAll(armAskStampPath(f.stateDir, f.pid), 0o700); err != nil {
					t.Fatal(err)
				}
			}
			doc := f.museStopDoc(tc.active)
			if tc.other {
				doc = strings.Replace(doc, f.nativeID, "11111111-2222-4333-8444-555555555555", 1)
			}
			if exit, out, _ := f.run(SubStop, doc); exit != 0 || out != "" {
				t.Fatalf("exit %d out %q, want nothing said", exit, out)
			}
			if _, err := os.Stat(armAskStampPath(f.stateDir, f.pid)); err == nil && !tc.noStamp {
				t.Fatal("a Stop that asked nothing left the stamp")
			}
		})
	}
}

// TestAClearedMuseSessionStaysTheSession: Muse Code tells of a /clear as of a
// session's end and runs the start hook at the next conversation's first prompt, under
// an id that nothing knows; its journal names the conversation before it, here two
// back. Without that the session would be left behind with what waits in its inbox
// (work item 733). The prompt can come before the server heard of the end.
func TestAClearedMuseSessionStaysTheSession(t *testing.T) {
	t.Parallel()
	const resumed, between = "0199aa11-bb22-7333-8444-555566667777", "0199aa11-bb22-7333-8444-555566667778"
	for _, tc := range []struct {
		name, previous, want string
		live                 bool
		// other is the pid space of a map that names the session: "here" is a
		// process that runs, "" none.
		other string
		key   string
		calls int
	}{
		{name: "cleared", previous: between, want: "old-sess", calls: 1},
		{name: "cleared, and live for the server still", previous: between, want: "old-sess", live: true, calls: 2},
		{name: "back in the first one, live for the server still", previous: "self", want: "old-sess", live: true, calls: 2},
		{name: "another terminal has it", previous: between, live: true, other: "here", calls: 2},
		{name: "a container has it", previous: between, live: true, other: "elsewhere", calls: 2},
		{name: "a new one", calls: 1},
		{name: "no id of Muse's", previous: "../" + between, calls: 1},
		{name: "another team's", previous: between, key: "another", calls: 1},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			f := newMuseFixture(t)
			f.spawner.watcherPID = testutil.NewSleeper(t)
			seam := f.useSeam(map[string][]fakeadapter.Response{
				"session register": append(slices.Repeat([]fakeadapter.Response{errResp(protocol.CodeConflict, "session_live")}, map[bool]int{true: 1}[tc.live]), okResp(registerDoc("a-sess", "checkout", tc.want != ""))),
				"session close":    {okResp(jsontext.Value(`{"session_id":"old-sess","state":"offline"}`))},
			})
			first := resumed
			if tc.previous == "self" {
				first, tc.previous = f.nativeID, ""
			}
			if err := f.store().WriteByNative(first, &sessionmap.ByNative{BrigadeSessionID: "old-sess", TeamRef: teamRef, TeamKey: tc.key, SessionName: "checkout"}); err != nil {
				t.Fatal(err)
			}
			if tc.other != "" {
				pid := 99999 // no process here
				if tc.other == "here" {
					pid = testutil.NewSleeper(t)
				}
				g := newMuseFixture(t)
				g.spawner.watcherPID = testutil.NewSleeper(t)
				g.run(SubSessionStart, g.museStartDoc("bypassPermissions"))
				m := g.mustMap()
				m.ClaudePID, m.BrigadeSessionID = pid, "old-sess"
				if tc.other != "here" {
					m.PIDSpace = tc.other
				}
				if err := f.store().WriteByPID(m); err != nil {
					t.Fatal(err)
				}
			}
			for id, previous := range map[string]string{f.nativeID: tc.previous, between: resumed} {
				stream := any(nil)
				if previous != "" {
					stream = map[string]any{"kind": "session", "id": previous}
				}
				line, err := json.Marshal(map[string]any{
					"payload_type": "session.started", "stream": map[string]any{"kind": "session", "id": id},
					"payload": map[string]any{"kind": "session_started", "previous_session_stream": stream},
				})
				if err != nil {
					t.Fatal(err)
				}
				dir := filepath.Join(f.dirs.Home, ".local/share/muse/sessions/2026/12/28", id)
				if err := os.MkdirAll(dir, 0o700); err != nil {
					t.Fatal(err)
				}
				if err := os.WriteFile(filepath.Join(dir, "session.jsonl"), append([]byte(`{"payload_type":"session.started","stream":{"kind":"session","id":"`+id+`"},"payload":{"kind":"session_started","previous_session_stream":null}}`+"\n"), append(line, '\n')...), 0o600); err != nil {
					t.Fatal(err)
				}
			}
			if exit, _, errOut := f.run(SubSessionStart, f.museStartDoc("bypassPermissions")); exit != 0 {
				t.Fatalf("exit %d: %s", exit, errOut)
			}
			calls := seam.callsFor("session register")
			if closed := len(seam.callsFor("session close")) == 1; closed != (tc.live && tc.want != "") || len(calls) != tc.calls {
				t.Fatalf("%d register calls, closed %v", len(calls), closed)
			}
			var reg protocol.SessionRegistration
			if err := json.Unmarshal(calls[len(calls)-1].Stdin, &reg); err != nil {
				t.Fatal(err)
			}
			got := ""
			if reg.Resume != nil {
				got = reg.Resume.SessionID
			}
			if got != tc.want {
				t.Errorf("registered as the session %q, want %q", got, tc.want)
			}
		})
	}
}

// TestAQuietMuseSessionStaysQuietAfterAClear: the wish to hold lasts for the process,
// though Muse Code tells of a /clear as of an end. A new process has none.
func TestAQuietMuseSessionStaysQuietAfterAClear(t *testing.T) {
	t.Parallel()
	const next = "0199aa11-bb22-7333-8444-555566667779"
	f := newMuseFixture(t)
	f.spawner.watcherPID = testutil.NewSleeper(t)
	seam := f.useSeam(map[string][]fakeadapter.Response{
		"session register": {okResp(registerDoc("old-sess", "checkout", false)), okResp(registerDoc("old-sess", "checkout", true))},
	})
	if exit, _, errOut := f.run(SubSessionStart, f.museStartDoc("bypassPermissions")); exit != 0 {
		t.Fatalf("exit %d: %s", exit, errOut)
	}
	m := f.mustMap()
	m.SetInboundRequest("hold")
	if err := f.store().WriteByPID(m); err != nil {
		t.Fatal(err)
	}
	if exit, _, errOut := f.run(SubSessionEnd, f.endDoc("other")); exit != 0 || f.mapExists() {
		t.Fatalf("exit %d: %s; the map is there: %v", exit, errOut, f.mapExists())
	}
	bn, err := f.store().ReadByNative(f.nativeID)
	if err != nil || bn.InboundRequest != "hold" || bn.RequestPID != f.pid {
		t.Fatalf("kept %+v (%v)", bn, err)
	}
	dir := filepath.Join(f.dirs.Home, ".local/share/muse/sessions/2026/12/28", next)
	if err := os.MkdirAll(dir, 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(dir, "session.jsonl"), []byte(`{"payload_type":"session.started","stream":{"kind":"session","id":"`+next+`"},"payload":{"previous_session_stream":{"kind":"session","id":"`+f.nativeID+`"}}}`+"\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	bnID := f.nativeID
	f.nativeID = next
	f.spawner.watcherPID = testutil.NewSleeper(t)
	if exit, out, errOut := f.run(SubSessionStart, f.museStartDoc("bypassPermissions")); exit != 0 || !strings.Contains(out, "inbound: hold") {
		t.Fatalf("exit %d out %q err %q", exit, out, errOut)
	}
	var reg protocol.SessionRegistration
	if err := json.Unmarshal(seam.callsFor("session register")[1].Stdin, &reg); err != nil {
		t.Fatal(err)
	}
	m = f.mustMap()
	if reg.Inbound != "hold" || reg.Resume == nil || m.Inbound != "hold" || m.InboundRequest != "hold" {
		t.Errorf("registered %q, resumed %v; the map has %q by the wish %q", reg.Inbound, reg.Resume, m.Inbound, m.InboundRequest)
	}
	// The same from a process that is not the one it lasts for.
	bn.RequestPID++
	if err := f.store().WriteByNative(bnID, bn); err != nil {
		t.Fatal(err)
	}
	r := newRun(cli.Streams{Out: io.Discard, Err: io.Discard}, f.env(), f.deps.withDefaults(), hookArgs{host: f.host})
	if err := os.Remove(filepath.Join(f.store().ByNativeDir(), next+".json")); err != nil {
		t.Fatal(err)
	}
	if ref, _, request := r.resumeHint(facts{host: f.host, pid: f.pid, stateDir: f.stateDir}, input{SessionID: next}, f.store(), nil, f.teamKey); ref == nil || request != "" {
		t.Errorf("another process: resumed %v with the wish %q", ref, request)
	}
}

// TestAMuseSessionWithItsMapIsNotClosed: only a start that finds no map of its own
// process takes the server's "live" for a session that was left. With the map there
// the server's word stands, as in every harness.
func TestAMuseSessionWithItsMapIsNotClosed(t *testing.T) {
	t.Parallel()
	f := newMuseFixture(t)
	f.spawner.watcherPID = testutil.NewSleeper(t)
	f.useSeam(map[string][]fakeadapter.Response{"session register": {okResp(registerDoc("old-sess", "checkout", false))}})
	if exit, _, errOut := f.run(SubSessionStart, f.museStartDoc("bypassPermissions")); exit != 0 {
		t.Fatalf("exit %d: %s", exit, errOut)
	}
	r := newRun(cli.Streams{Out: io.Discard, Err: io.Discard}, f.env(), f.deps.withDefaults(), hookArgs{host: f.host})
	at := facts{host: f.host, pid: f.pid, stateDir: f.stateDir}
	for existing, want := range map[*sessionmap.ByPID]bool{f.mustMap(): false, nil: true} {
		if ref, ended, _ := r.resumeHint(at, input{SessionID: f.nativeID}, f.store(), existing, f.teamKey); ref == nil || ended != want {
			t.Errorf("with a map %v: resumed %v, ended %v", existing != nil, ref, ended)
		}
	}
}
