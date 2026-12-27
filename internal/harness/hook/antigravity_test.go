//go:build !windows

package hook

import (
	"bytes"
	"encoding/json/v2"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/cli"
	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/inbound"
	"github.com/appshapes/brigade/internal/harness/pidfile"
	"github.com/appshapes/brigade/internal/testutil"
)

// agyFixture is a session of Antigravity CLI (work item 532): its options
// in antigravity-options.json, as a Grok Build session's are in its file.
func agyFixture(t *testing.T) *fixture {
	t.Helper()
	f := buildFixture(t, config.HostAntigravity)
	f.deps.ReadFile = os.ReadFile
	f.spawner.watcherPID = testutil.NewSleeper(t)
	body, _ := json.Marshal(map[string]string{"adapter_command": f.adapterOption(), "sync": "off"})
	if err := os.MkdirAll(f.configDir, 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(f.configDir, config.AntigravityOptionsFile), body, 0o600); err != nil {
		t.Fatal(err)
	}
	return f
}

// agyDoc is a hook document as agy 1.5.18 writes it (work item 531): camelCase,
// the conversation's id, the model, and per event invocationNum (PreInvocation)
// or fullyIdle and continuationActive (Stop).
func agyDoc(f *fixture, event string, extra map[string]any) string {
	d := map[string]any{
		"conversationId": f.nativeID, "cwd": f.cwd, "workspacePaths": []string{f.cwd}, "hookEventName": event,
		"modelName": "gemini-4-hydrogen-high", "transcriptPath": "/never/read/transcript.jsonl", "lastUserInput": "never read",
	}
	for k, v := range extra {
		d[k] = v
	}
	b, _ := json.Marshal(d)
	return string(b)
}

// agyRun runs a hook as agy's hooks.json does: the package's bootstrap with
// --host antigravity and --plugin-root, the conversation's id as the one
// ANTIGRAVITY_* variable of the environment.
func agyRun(f *fixture, sub, doc string) (int, string, string) {
	f.t.Helper()
	var out, errOut bytes.Buffer
	env := []string{"HOME=" + f.dirs.Home, "PATH=/usr/bin:/bin", config.AntigravitySessionIDVar + "=" + f.nativeID}
	f.writeScript()
	code := Run([]string{sub, "--host", "antigravity", "--plugin-root", f.dirs.PluginRoot},
		cli.Streams{In: strings.NewReader(doc), Out: &out, Err: &errOut}, env, f.deps)
	return code, out.String(), errOut.String()
}

// agyAnswer decodes the one JSON document a hook printed, and fails on
// anything else: agy takes nothing but JSON from a hook.
func agyAnswer(t *testing.T, out string) map[string]any {
	t.Helper()
	if strings.Count(strings.TrimSpace(out), "\n") != 0 {
		t.Fatalf("stdout is not one line: %q", out)
	}
	var m map[string]any
	if err := json.Unmarshal([]byte(out), &m); err != nil {
		t.Fatalf("stdout is not JSON: %q", out)
	}
	return m
}

// injected is the text of the user messages an answer adds, one after the
// other, "" for none. It fails on a system message: nothing a hook adds to
// an agy conversation is one (work item 532, the owner's review).
func injected(t *testing.T, m map[string]any) string {
	t.Helper()
	steps, _ := m["injectSteps"].([]any)
	var texts []string
	for _, raw := range steps {
		step, _ := raw.(map[string]any)
		u, ok := step["userMessage"].(string)
		if len(step) != 1 || !ok {
			t.Fatalf("a step that is not one user message: %v", raw)
		}
		texts = append(texts, u)
	}
	return strings.Join(texts, "\n")
}

// TestAntigravitySessionStart: the conversation is the session's key, the
// agy process is kept for liveness, the model comes from the document,
// no transcript path is kept (agy's is not Claude Code's), the watcher is
// spawned with a sink, and the answer is one JSON document whose user
// message is the context line and the line on how a message arrives.
func TestAntigravitySessionStart(t *testing.T) {
	t.Parallel()
	f := agyFixture(t)
	exit, out, errOut := agyRun(f, SubSessionStart, agyDoc(f, "SessionStart", nil))
	if exit != 0 {
		t.Fatalf("exit %d: %s", exit, errOut)
	}
	text := injected(t, agyAnswer(t, out))
	if strings.Contains(text, " follows (") {
		t.Fatalf("a start with no message waiting hands one over: %q", text)
	}
	if !strings.Contains(text, "Brigade: this session is") || !strings.Contains(text, "before its next model call") ||
		!strings.Contains(text, f.pluginBin+" send") || !strings.Contains(text, "\nBrigade: no idle waker is running for this session. Start `"+f.pluginBin+" inbox wake` once now") {
		t.Fatalf("the start's message %q", text)
	}
	m := f.mustMap()
	key := conversationKey(f.nativeID)
	if key == codexKey(f.nativeID) || key < 1<<30+1<<29 || key >= 1<<31 {
		t.Fatalf("conversationKey %d is not in a range of its own above every pid", key)
	}
	switch {
	case m.Harness != string(config.HostAntigravity), m.Model != "gemini-4-hydrogen-high", m.ClaudePID != key,
		m.HostProcessPID != f.pid, m.LivenessPID() != f.pid, m.ClaudeSessionID != f.nativeID, m.TranscriptPath != "",
		m.PluginBin != f.pluginBin:
		t.Fatalf("map %+v", *m)
	}
	ptr, err := f.store().ReadByHost(string(config.HostAntigravity), f.nativeID)
	if err != nil || ptr.HostPID != key {
		t.Fatalf("by-host pointer %+v %v", ptr, err)
	}
	spec := f.spawner.last(t)
	// As Muse Code's: the watcher learns the host from the map, and writes
	// the sink the hook reads.
	if len(spec.Args) != 3 || spec.Args[0] != "watch" || spec.Args[1] != "--sink" || !filepath.IsAbs(spec.Args[2]) {
		t.Fatalf("watcher args %q, want watch --sink <file>", spec.Args)
	}
}

// TestAntigravityPreInvocationHandsOverWaitingMessages: a message the
// watcher put in the sink reaches the model at the next model call, once;
// a later call with nothing new answers "{}"; a call after the first of a
// turn does not run the prompt hook again.
func TestAntigravityPreInvocationHandsOverWaitingMessages(t *testing.T) {
	t.Parallel()
	f := agyFixture(t)
	if exit, out, errOut := agyRun(f, SubSessionStart, agyDoc(f, "SessionStart", nil)); exit != 0 {
		t.Fatalf("start exit %d: %s %s", exit, out, errOut)
	}
	m := f.mustMap()
	sink := inbound.NewestSink(f.stateDir, m.BrigadeSessionID)
	if sink == "" {
		sink = inbound.NewSinkPath(f.stateDir, m.BrigadeSessionID, time.Now())
	}
	rec, _ := json.Marshal(inbound.SinkRecord{TS: time.Now().UTC(), Frame: "<brigade-message>hello</brigade-message>", MessageID: "msg-1"})
	if err := os.MkdirAll(filepath.Dir(sink), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(sink, append(rec, '\n'), 0o600); err != nil {
		t.Fatal(err)
	}
	exit, out, errOut := agyRun(f, SubPrompt, agyDoc(f, "PreInvocation", map[string]any{"invocationNum": 2, "initialNumSteps": 9}))
	if exit != 0 {
		t.Fatalf("exit %d: %s", exit, errOut)
	}
	// A teammate's message is a user message, never the system's words.
	if text := injected(t, agyAnswer(t, out)); !strings.Contains(text, "team message msg-1 follows") || !strings.Contains(text, "hello") {
		t.Fatalf("the call's message %q", text)
	}
	exit, out, _ = agyRun(f, SubPrompt, agyDoc(f, "PreInvocation", map[string]any{"invocationNum": 3}))
	if exit != 0 || strings.TrimSpace(out) != "{}" {
		t.Fatalf("a call with nothing new: exit %d, %q", exit, out)
	}
}

// TestAntigravityStopGoesOnWithAMessageThatArrived: a message that arrived
// while the turn ran makes the turn go on with a line that says so; the
// message itself follows at the next model call, as a user message, since
// a Stop answer's reason is a system message. With nothing to say, the
// answer is "{}".
func TestAntigravityStopGoesOnWithAMessageThatArrived(t *testing.T) {
	t.Parallel()
	f := agyFixture(t)
	if exit, _, errOut := agyRun(f, SubSessionStart, agyDoc(f, "SessionStart", nil)); exit != 0 {
		t.Fatalf("start: %s", errOut)
	}
	stop := agyDoc(f, "Stop", map[string]any{"fullyIdle": true, "terminationReason": "NO_TOOL_CALL", "executionNum": 1})
	exit, out, _ := agyRun(f, SubStop, stop)
	if exit != 0 || strings.TrimSpace(out) != "{}" {
		t.Fatalf("an empty stop: exit %d, %q", exit, out)
	}
	m := f.mustMap()
	sink := inbound.NewestSink(f.stateDir, m.BrigadeSessionID)
	if sink == "" {
		sink = inbound.NewSinkPath(f.stateDir, m.BrigadeSessionID, time.Now())
	}
	rec, _ := json.Marshal(inbound.SinkRecord{TS: time.Now().UTC(), Frame: "late news", MessageID: "msg-2"})
	if err := os.MkdirAll(filepath.Dir(sink), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(sink, append(rec, '\n'), 0o600); err != nil {
		t.Fatal(err)
	}
	exit, out, _ = agyRun(f, SubStop, stop)
	answer := agyAnswer(t, out)
	reason, _ := answer["reason"].(string)
	if exit != 0 || answer["decision"] != "continue" || !strings.Contains(reason, messagesWaitLine) || strings.Contains(reason, "late news") {
		t.Fatalf("stop with a message: exit %d, %v", exit, answer)
	}
	exit, out, _ = agyRun(f, SubPrompt, agyDoc(f, "PreInvocation", map[string]any{"invocationNum": 4}))
	if user := injected(t, agyAnswer(t, out)); exit != 0 || !strings.Contains(user, "late news") {
		t.Fatalf("the call after the stop: exit %d, %q", exit, out)
	}
}

// TestAntigravityAnswersJSONOnEveryFailure: bad stdin, and a document that
// names another conversation than the environment, are the empty answer:
// a hook never prints text agy cannot read.
func TestAntigravityAnswersJSONOnEveryFailure(t *testing.T) {
	t.Parallel()
	f := agyFixture(t)
	for _, doc := range []string{"", "not json", `{"conversationId":"another-conversation-id"}`} {
		for _, sub := range []string{SubSessionStart, SubPrompt, SubStop} {
			exit, out, _ := agyRun(f, sub, doc)
			if exit != 0 {
				t.Fatalf("%s %q: exit %d", sub, doc, exit)
			}
			if m := agyAnswer(t, out); len(m) != 0 && sub != SubSessionStart {
				t.Fatalf("%s %q: %v", sub, doc, m)
			}
		}
	}
}

// seedSink puts one record in the session's sink, as the watcher would.
func seedSink(t *testing.T, f *fixture, id, frame string) {
	t.Helper()
	m := f.mustMap()
	sink := inbound.NewestSink(f.stateDir, m.BrigadeSessionID)
	if sink == "" {
		sink = inbound.NewSinkPath(f.stateDir, m.BrigadeSessionID, time.Now())
	}
	rec, _ := json.Marshal(inbound.SinkRecord{TS: time.Now().UTC(), Frame: frame, MessageID: id})
	if err := os.MkdirAll(filepath.Dir(sink), 0o700); err != nil {
		t.Fatal(err)
	}
	file, err := os.OpenFile(sink, os.O_CREATE|os.O_APPEND|os.O_WRONLY, 0o600)
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = file.Close() }()
	if _, err := file.Write(append(rec, '\n')); err != nil {
		t.Fatal(err)
	}
}

// TestAntigravityTakesNoMessageForAnotherConversation: a document that
// names another conversation than the hook's environment takes none of
// this session's messages; they wait for a call that is this session's
// (review of work item 532).
func TestAntigravityTakesNoMessageForAnotherConversation(t *testing.T) {
	t.Parallel()
	f := agyFixture(t)
	if exit, _, errOut := agyRun(f, SubSessionStart, agyDoc(f, "SessionStart", nil)); exit != 0 {
		t.Fatalf("start: %s", errOut)
	}
	seedSink(t, f, "msg-9", "kept for its own session")
	for _, doc := range []string{
		`{"conversationId":"0199c0de-0000-7000-8000-00000000beef","hookEventName":"PreInvocation","invocationNum":0}`,
		`{"conversationId":"0199c0de-0000-7000-8000-00000000beef","hookEventName":"PreInvocation","invocationNum":3}`,
	} {
		_, out, _ := agyRun(f, SubPrompt, doc)
		if user := injected(t, agyAnswer(t, out)); strings.Contains(user, "kept for its own session") {
			t.Fatalf("another conversation's call took %q", user)
		}
	}
	_, out, _ := agyRun(f, SubPrompt, agyDoc(f, "PreInvocation", map[string]any{"invocationNum": 1}))
	if user := injected(t, agyAnswer(t, out)); !strings.Contains(user, "kept for its own session") {
		t.Fatalf("the session's own call: %q", out)
	}
}

// failingWriter is a stdout whose reader is gone.
type failingWriter struct{}

func (failingWriter) Write([]byte) (int, error) { return 0, os.ErrClosed }

// TestAntigravityAnswerNotWrittenLeavesTheMessages: an answer that could
// not be written moves no cursor, so its messages come at the next call.
func TestAntigravityAnswerNotWrittenLeavesTheMessages(t *testing.T) {
	t.Parallel()
	f := agyFixture(t)
	if exit, _, errOut := agyRun(f, SubSessionStart, agyDoc(f, "SessionStart", nil)); exit != 0 {
		t.Fatalf("start: %s", errOut)
	}
	seedSink(t, f, "msg-7", "not lost")
	var errOut bytes.Buffer
	env := []string{"HOME=" + f.dirs.Home, "PATH=/usr/bin:/bin", config.AntigravitySessionIDVar + "=" + f.nativeID}
	code := Run([]string{SubPrompt, "--host", "antigravity", "--plugin-root", f.dirs.PluginRoot},
		cli.Streams{In: strings.NewReader(agyDoc(f, "PreInvocation", map[string]any{"invocationNum": 2})), Out: failingWriter{}, Err: &errOut}, env, f.deps)
	if code != 0 {
		t.Fatalf("exit %d", code)
	}
	_, out, _ := agyRun(f, SubPrompt, agyDoc(f, "PreInvocation", map[string]any{"invocationNum": 3}))
	if user := injected(t, agyAnswer(t, out)); !strings.Contains(user, "not lost") {
		t.Fatalf("after a failed write: %q", out)
	}
}

// TestAntigravityStopDoesNotKeepTheSessionTurning: a turn that a Stop
// answer already continued is not told again that a message waits, and a
// line that is no record is passed over at the next call, so it is not new
// at every Stop (code review of work item 532).
func TestAntigravityStopDoesNotKeepTheSessionTurning(t *testing.T) {
	t.Parallel()
	f := agyFixture(t)
	if exit, _, errOut := agyRun(f, SubSessionStart, agyDoc(f, "SessionStart", nil)); exit != 0 {
		t.Fatalf("start: %s", errOut)
	}
	seedSink(t, f, "msg-1", "waits")
	_, out, _ := agyRun(f, SubStop, agyDoc(f, "Stop", map[string]any{"fullyIdle": true, "continuationActive": true}))
	if strings.TrimSpace(out) != "{}" {
		t.Fatalf("a continued turn's stop: %q", out)
	}
	_, _, _ = agyRun(f, SubPrompt, agyDoc(f, "PreInvocation", map[string]any{"invocationNum": 1}))
	m := f.mustMap()
	sink := inbound.NewestSink(f.stateDir, m.BrigadeSessionID)
	file, err := os.OpenFile(sink, os.O_APPEND|os.O_WRONLY, 0o600)
	if err != nil {
		t.Fatal(err)
	}
	_, _ = file.WriteString("\n")
	_ = file.Close()
	_, out, _ = agyRun(f, SubPrompt, agyDoc(f, "PreInvocation", map[string]any{"invocationNum": 2}))
	if strings.TrimSpace(out) != "{}" {
		t.Fatalf("a call with only an empty line: %q", out)
	}
	_, out, _ = agyRun(f, SubStop, agyDoc(f, "Stop", map[string]any{"fullyIdle": true}))
	if strings.TrimSpace(out) != "{}" {
		t.Fatalf("a stop after the empty line was passed over: %q", out)
	}
}

// TestAntigravityRefusesACompetingMarker: an agy started from another
// host's shell inherits that host's marker; its hook takes no session,
// rewrites no other host's map, and says so at the start (Grok review of
// work item 532).
func TestAntigravityRefusesACompetingMarker(t *testing.T) {
	t.Parallel()
	f := agyFixture(t)
	var out, errOut bytes.Buffer
	env := []string{"HOME=" + f.dirs.Home, "PATH=/usr/bin:/bin", config.AntigravitySessionIDVar + "=" + f.nativeID, "CODEX_THREAD_ID=0199c0de-0000-7000-8000-000000000042"}
	f.writeScript()
	code := Run([]string{SubSessionStart, "--host", "antigravity", "--plugin-root", f.dirs.PluginRoot},
		cli.Streams{In: strings.NewReader(agyDoc(f, "SessionStart", nil)), Out: &out, Err: &errOut}, env, f.deps)
	if code != 0 {
		t.Fatalf("exit %d", code)
	}
	if text := injected(t, agyAnswer(t, out.String())); text != competingRefusal {
		t.Fatalf("start under a competing marker: %q", out.String())
	}
	if f.spawner.count() != 0 {
		t.Fatal("a watcher was spawned under a competing marker")
	}
	if _, err := f.store().ReadByPID(codexKey("0199c0de-0000-7000-8000-000000000042")); err == nil {
		t.Fatal("the Codex thread's map was written")
	}
}

// TestACodexHookUnderAnInheritedAgyMarkerIsCodexs: a Codex CLI started
// from an agy agent's command inherits ANTIGRAVITY_CONVERSATION_ID; its
// hook names --host codex, and it registers as Codex, as on master (Rjae's
// ruling of 2026-11-27, work item 532).
func TestACodexHookUnderAnInheritedAgyMarkerIsCodexs(t *testing.T) {
	t.Parallel()
	f := newCodexFixture(t)
	f.spawner.watcherPID = testutil.NewSleeper(t)
	exit, out, errOut := f.run(SubSessionStart, f.codexDoc("SessionStart", "startup"),
		"CODEX_HOME="+f.dirs.Home+"/.codex", config.AntigravitySessionIDVar+"=0199c0de-0000-7000-8000-0000000a9a9a")
	if exit != 0 {
		t.Fatalf("exit %d: %s", exit, errOut)
	}
	if strings.Contains(out, "injectSteps") {
		t.Fatalf("a Codex hook answered in agy's dialect: %q", out)
	}
	if m := f.mustMap(); m.Harness != string(config.HostCodex) {
		t.Fatalf("registered as %q, want codex", m.Harness)
	}
}

// TestAntigravityStopGoesOnOnlyAfterATurnThatEndedByItself: after an
// error, max_steps_exceeded or a cancel, a Stop does not make the turn go
// on, though a message waits; after NO_TOOL_CALL it does (the owner's
// review of work item 532).
func TestAntigravityStopGoesOnOnlyAfterATurnThatEndedByItself(t *testing.T) {
	t.Parallel()
	f := agyFixture(t)
	if exit, _, errOut := agyRun(f, SubSessionStart, agyDoc(f, "SessionStart", nil)); exit != 0 {
		t.Fatalf("start: %s", errOut)
	}
	seedSink(t, f, "msg-3", "waits")
	for _, extra := range []map[string]any{
		{"terminationReason": "error", "error": "the model failed"},
		{"terminationReason": "NO_TOOL_CALL", "error": "a late error"},
		{"terminationReason": "max_steps_exceeded"},
		{"terminationReason": "user_cancelled"},
	} {
		if _, out, _ := agyRun(f, SubStop, agyDoc(f, "Stop", extra)); strings.TrimSpace(out) != "{}" {
			t.Fatalf("stop after %v: %q", extra, out)
		}
	}
	_, out, _ := agyRun(f, SubStop, agyDoc(f, "Stop", map[string]any{"terminationReason": "NO_TOOL_CALL"}))
	if answer := agyAnswer(t, out); answer["decision"] != "continue" || answer["reason"] != messagesWaitLine {
		t.Fatalf("stop after a turn that ended by itself: %v", answer)
	}
}

// TestAntigravityStartWithWorkspacePathsAlone: a document with
// workspacePaths and no cwd registers the session from the first
// workspace (the owner's review of work item 532).
func TestAntigravityStartWithWorkspacePathsAlone(t *testing.T) {
	t.Parallel()
	f := agyFixture(t)
	doc := map[string]any{}
	if err := json.Unmarshal([]byte(agyDoc(f, "SessionStart", nil)), &doc); err != nil {
		t.Fatal(err)
	}
	delete(doc, "cwd")
	b, _ := json.Marshal(doc)
	if exit, out, errOut := agyRun(f, SubSessionStart, string(b)); exit != 0 || !strings.Contains(injected(t, agyAnswer(t, out)), "Brigade: this session is") {
		t.Fatalf("start with workspacePaths alone: exit %d, %q\n%s", exit, out, errOut)
	}
	if m := f.mustMap(); m.Harness != string(config.HostAntigravity) {
		t.Fatalf("map %+v", *m)
	}
}

// writeAgyTitle writes the conversation's annotation file as agy 1.5.19
// does on a title or a /rename: one protobuf text line (work item 544).
func writeAgyTitle(t *testing.T, f *fixture, title string) {
	t.Helper()
	dir := filepath.Join(f.dirs.Home, ".gemini", "antigravity-cli", "annotations")
	if err := os.MkdirAll(dir, 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(dir, f.nativeID+".pbtxt"), []byte(`title:"`+title+`"`), 0o600); err != nil {
		t.Fatal(err)
	}
}

// TestAntigravityRegistersUnderTheConversationsTitle: a session registers
// under the conversation's title when agy has written one, and under its
// folder's name while it has none; a later /rename reaches the map at the
// first model call of the next turn (work item 544).
func TestAntigravityRegistersUnderTheConversationsTitle(t *testing.T) {
	t.Parallel()
	f := agyFixture(t)
	if exit, out, errOut := agyRun(f, SubSessionStart, agyDoc(f, "SessionStart", nil)); exit != 0 {
		t.Fatalf("start exit %d: %s %s", exit, out, errOut)
	}
	if m := f.mustMap(); m.SessionName != filepath.Base(f.cwd) {
		t.Fatalf("with no title the name is %q, want the folder's, %q", m.SessionName, filepath.Base(f.cwd))
	}
	writeAgyTitle(t, f, "frank-brigade-antigravity-hydro")
	if exit, out, errOut := agyRun(f, SubPrompt, agyDoc(f, "PreInvocation", map[string]any{"invocationNum": 0})); exit != 0 {
		t.Fatalf("prompt exit %d: %s %s", exit, out, errOut)
	}
	if m := f.mustMap(); m.SessionName != "frank-brigade-antigravity-hydro" {
		t.Fatalf("after a /rename the name is %q", m.SessionName)
	}

	g := agyFixture(t)
	writeAgyTitle(t, g, "Brigade Sessions Command")
	if exit, out, errOut := agyRun(g, SubSessionStart, agyDoc(g, "SessionStart", nil)); exit != 0 {
		t.Fatalf("start exit %d: %s %s", exit, out, errOut)
	}
	if m := g.mustMap(); m.SessionName != "Brigade Sessions Command" {
		t.Fatalf("a start with a title registers %q", m.SessionName)
	}
}

// TestAntigravityPromptRefreshesHostProcessPIDOnResume: when an agy
// conversation is resumed in a new agy process without SessionStart firing,
// PreInvocation updates host_process_pid in the by-pid map before spawning
// or replacing the watcher, so the watcher monitors the live agy process
// instead of closing the session on the dead prior pid (work item 559).
func TestAntigravityPromptRefreshesHostProcessPIDOnResume(t *testing.T) {
	t.Parallel()
	f := agyFixture(t)
	firstHost := f.pid
	if exit, out, errOut := agyRun(f, SubSessionStart, agyDoc(f, "SessionStart", nil)); exit != 0 {
		t.Fatalf("start exit %d: %s %s", exit, out, errOut)
	}
	if m := f.mustMap(); m.HostProcessPID != firstHost {
		t.Fatalf("initial host_process_pid %d, want %d", m.HostProcessPID, firstHost)
	}

	// Simulate the prior agy process and its watcher exiting, then resuming
	// the same conversation in a new agy process without SessionStart.
	if err := os.Remove(pidfile.Path(f.stateDir, conversationKey(f.nativeID))); err != nil {
		t.Fatal(err)
	}
	secondHost := testutil.NewSleeper(t)
	f.deps.Getppid = func() int { return secondHost }
	f.spawner.watcherPID = testutil.NewSleeper(t)
	if exit, out, errOut := agyRun(f, SubPrompt, agyDoc(f, "PreInvocation", map[string]any{"invocationNum": 0})); exit != 0 {
		t.Fatalf("resumed prompt exit %d: %s %s", exit, out, errOut)
	}
	if m := f.mustMap(); m.HostProcessPID != secondHost || m.LivenessPID() != secondHost {
		t.Fatalf("after resume without watcher: host_process_pid %d (liveness %d), want %d", m.HostProcessPID, m.LivenessPID(), secondHost)
	}
	if f.spawner.count() != 2 {
		t.Fatalf("watcher spawns %d, want 2", f.spawner.count())
	}
	if seen := f.spawner.lastMap(t); seen.HostProcessPID != secondHost {
		t.Fatalf("map on disk when replacement watcher spawned had host_process_pid %d, want %d", seen.HostProcessPID, secondHost)
	}

	// Even when a live watcher is still running for the prior host pid, a
	// prompt from a newer host pid updates host_process_pid and replaces it.
	thirdHost := testutil.NewSleeper(t)
	f.deps.Getppid = func() int { return thirdHost }
	f.spawner.watcherPID = testutil.NewSleeper(t)
	if exit, out, errOut := agyRun(f, SubPrompt, agyDoc(f, "PreInvocation", map[string]any{"invocationNum": 0})); exit != 0 {
		t.Fatalf("host change prompt exit %d: %s %s", exit, out, errOut)
	}
	if m := f.mustMap(); m.HostProcessPID != thirdHost || m.LivenessPID() != thirdHost {
		t.Fatalf("after host change with live watcher: host_process_pid %d (liveness %d), want %d", m.HostProcessPID, m.LivenessPID(), thirdHost)
	}
	if f.spawner.count() != 3 {
		t.Fatalf("watcher spawns %d, want 3 (old live watcher replaced)", f.spawner.count())
	}
	if seen := f.spawner.lastMap(t); seen.HostProcessPID != thirdHost {
		t.Fatalf("map on disk when live replacement spawned had host_process_pid %d, want %d", seen.HostProcessPID, thirdHost)
	}

	// Steady state: another prompt from the same host pid does not respawn.
	if exit, out, errOut := agyRun(f, SubPrompt, agyDoc(f, "PreInvocation", map[string]any{"invocationNum": 0})); exit != 0 {
		t.Fatalf("steady prompt exit %d: %s %s", exit, out, errOut)
	}
	if f.spawner.count() != 3 {
		t.Fatalf("steady-state prompt spawned again: %d, want 3", f.spawner.count())
	}

	// SessionStart continue path with a live watcher and a new host pid also
	// updates host_process_pid on disk and replaces the watcher.
	fourthHost := testutil.NewSleeper(t)
	f.deps.Getppid = func() int { return fourthHost }
	f.spawner.watcherPID = testutil.NewSleeper(t)
	if exit, out, errOut := agyRun(f, SubSessionStart, agyDoc(f, "SessionStart", nil)); exit != 0 {
		t.Fatalf("continue start exit %d: %s %s", exit, out, errOut)
	}
	if m := f.mustMap(); m.HostProcessPID != fourthHost || m.LivenessPID() != fourthHost {
		t.Fatalf("after continue start: host_process_pid %d (liveness %d), want %d", m.HostProcessPID, m.LivenessPID(), fourthHost)
	}
	if f.spawner.count() != 4 {
		t.Fatalf("watcher spawns after continue start %d, want 4", f.spawner.count())
	}
	if seen := f.spawner.lastMap(t); seen.HostProcessPID != fourthHost {
		t.Fatalf("map on disk at continue respawn had host_process_pid %d, want %d", seen.HostProcessPID, fourthHost)
	}
}

// TestAntigravityPromptDoesNotReplaceWatcherWhenMapWriteFails: if the by-pid
// map cannot be written while a live watcher is running, prompt must not
// churn the live watcher (which would only read the old host_process_pid
// from disk; work item 559).
func TestAntigravityPromptDoesNotReplaceWatcherWhenMapWriteFails(t *testing.T) {
	t.Parallel()
	if os.Geteuid() == 0 {
		t.Skip("root ignores directory mode bits")
	}
	f := agyFixture(t)
	firstHost := f.pid
	if exit, out, errOut := agyRun(f, SubSessionStart, agyDoc(f, "SessionStart", nil)); exit != 0 {
		t.Fatalf("start exit %d: %s %s", exit, out, errOut)
	}
	byPIDDir := f.store().ByPIDDir()
	if err := os.Chmod(byPIDDir, 0o500); err != nil { //nolint:gosec // read-only dir test
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = os.Chmod(byPIDDir, 0o700) }) //nolint:gosec // restore temp test dir
	newHost := testutil.NewSleeper(t)
	f.deps.Getppid = func() int { return newHost }
	if exit, out, errOut := agyRun(f, SubPrompt, agyDoc(f, "PreInvocation", map[string]any{"invocationNum": 0})); exit != 0 {
		t.Fatalf("read-only map prompt exit %d: %s %s", exit, out, errOut)
	}
	if err := os.Chmod(byPIDDir, 0o700); err != nil { //nolint:gosec // restore temp test dir
		t.Fatal(err)
	}
	if f.spawner.count() != 1 {
		t.Fatalf("failed WriteByPID still replaced live watcher: spawns %d, want 1", f.spawner.count())
	}
	if m := f.mustMap(); m.HostProcessPID != firstHost {
		t.Fatalf("read-only map unexpectedly changed to %d", m.HostProcessPID)
	}
}

// TestAntigravityWakeNudgeOnResume: SessionStart already asks to start
// `brigade inbox wake`, so the first PreInvocation in the same host process
// stays silent; a resumed conversation in a new host process without a live
// waker nudges once and does not repeat on the next turn; and a second resume
// is asked again though the waker before it still holds its lock (work item
// 533).
func TestAntigravityWakeNudgeOnResume(t *testing.T) {
	t.Parallel()
	f := agyFixture(t)
	if exit, out, errOut := agyRun(f, SubSessionStart, agyDoc(f, "SessionStart", nil)); exit != 0 {
		t.Fatalf("start exit %d: %s %s", exit, out, errOut)
	}
	// Same host process after SessionStart: no repeated nudge.
	_, out, _ := agyRun(f, SubPrompt, agyDoc(f, "PreInvocation", map[string]any{"invocationNum": 0}))
	if strings.Contains(injected(t, agyAnswer(t, out)), "inbox wake") {
		t.Fatalf("first prompt repeated wake nudge after SessionStart: %q", out)
	}

	// Resumed in a new agy process without a running waker: nudges once.
	secondHost := testutil.NewSleeper(t)
	f.deps.Getppid = func() int { return secondHost }
	f.spawner.watcherPID = testutil.NewSleeper(t)
	_, out, _ = agyRun(f, SubPrompt, agyDoc(f, "PreInvocation", map[string]any{"invocationNum": 0}))
	if text := injected(t, agyAnswer(t, out)); !strings.Contains(text, f.pluginBin+" inbox wake") {
		t.Fatalf("resumed prompt missing wake nudge: %q", text)
	}
	// Next turn in the same resumed process: never repeats.
	_, out, _ = agyRun(f, SubPrompt, agyDoc(f, "PreInvocation", map[string]any{"invocationNum": 0}))
	if strings.Contains(injected(t, agyAnswer(t, out)), "inbox wake") {
		t.Fatalf("second turn in same resumed process repeated wake nudge: %q", out)
	}

	// Resumed again at once, while the waker of the process before may still
	// hold the lock: asked, because that waker gives it back.
	m := f.mustMap()
	lock, err := os.OpenFile(inbound.WakeLockPath(f.stateDir, m.BrigadeSessionID), os.O_CREATE|os.O_RDWR, 0o600)
	if err != nil {
		t.Fatal(err)
	}
	if err := adapterkit.TryLockFile(lock); err != nil {
		t.Fatal(err)
	}
	defer adapterkit.UnlockFile(lock)
	thirdHost := testutil.NewSleeper(t)
	f.deps.Getppid = func() int { return thirdHost }
	f.spawner.watcherPID = testutil.NewSleeper(t)
	_, out, _ = agyRun(f, SubPrompt, agyDoc(f, "PreInvocation", map[string]any{"invocationNum": 0}))
	if !strings.Contains(injected(t, agyAnswer(t, out)), "inbox wake") {
		t.Fatalf("a second resume was not asked for a waker: %q", out)
	}
	// Back in the process before, which is still open: its waker stands by,
	// so it is not asked a second time.
	f.deps.Getppid = func() int { return secondHost }
	_, out, _ = agyRun(f, SubPrompt, agyDoc(f, "PreInvocation", map[string]any{"invocationNum": 0}))
	if strings.Contains(injected(t, agyAnswer(t, out)), "inbox wake") {
		t.Fatalf("a process that was asked before is asked again: %q", out)
	}
	stamps := wakeNudgeStamps(wakeNudgeStampPath(f.stateDir, m.ClaudePID))
	if !slices.Contains(stamps, wakeNudgeStamp(secondHost, m.BrigadeSessionID)) || slices.Contains(stamps, wakeNudgeStamp(secondHost, "after-a-team-move")) {
		t.Fatalf("the stamps do not name process and session: %q", stamps)
	}

	// PreInvocation marks the turn active; Stop keeps it active when it
	// continues the turn for a waiting message, and clears it when the turn
	// actually ends.
	if !inbound.TurnActive(f.stateDir, m.BrigadeSessionID, time.Now(), time.Minute) {
		t.Fatal("PreInvocation did not mark turn active")
	}
	seedSink(t, f, "msg-turn", "mid-turn message")
	_, out, _ = agyRun(f, SubStop, agyDoc(f, "Stop", map[string]any{"terminationReason": "NO_TOOL_CALL"}))
	if answer := agyAnswer(t, out); answer["decision"] != "continue" {
		t.Fatalf("expected continue on waiting message: %v", answer)
	}
	if !inbound.TurnActive(f.stateDir, m.BrigadeSessionID, time.Now(), time.Minute) {
		t.Fatal("Stop cleared turn-active while continuing the turn")
	}
	_, _, _ = agyRun(f, SubPrompt, agyDoc(f, "PreInvocation", map[string]any{"invocationNum": 1}))
	_, _, _ = agyRun(f, SubStop, agyDoc(f, "Stop", map[string]any{"terminationReason": "NO_TOOL_CALL"}))
	if inbound.TurnActive(f.stateDir, m.BrigadeSessionID, time.Now(), time.Minute) {
		t.Fatal("Stop did not clear turn-active marker when turn ended")
	}
}

// TestAntigravityWakeOption: antigravity_wake "off" omits the waker request
// from SessionStart and suppresses the resumed-session PreInvocation nudge;
// a value that is neither "on" nor "off" fails closed to off and prints
// WarnAntigravityWakeInvalid at SessionStart (work item 533).
func TestAntigravityWakeOption(t *testing.T) {
	t.Parallel()
	for _, tc := range []struct {
		name     string
		value    any
		rawBody  string
		wantWarn string
	}{
		{name: "off", value: "off"},
		{name: "invalid_bool", value: true, wantWarn: config.WarnAntigravityWakeInvalid},
		{name: "empty", value: "", wantWarn: config.WarnAntigravityWakeInvalid},
		{name: "invalid_word", value: "sometimes", wantWarn: config.WarnAntigravityWakeInvalid},
		{name: "invalid_null", value: nil, wantWarn: config.WarnAntigravityWakeInvalid},
		{name: "invalid_array", value: []string{"off"}, wantWarn: config.WarnAntigravityWakeInvalid},
		{name: "invalid_object", value: map[string]bool{"on": false}, wantWarn: config.WarnAntigravityWakeInvalid},
		{name: "invalid_json", rawBody: `{"antigravity_wake": off}`, wantWarn: config.WarnAntigravityWakeUnusable(config.AntigravityOptionsFile)},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			f := agyFixture(t)
			var body []byte
			if tc.rawBody != "" {
				// Register the seam adapter in adapters.json so the session
				// still connects when antigravity-options.json is invalid JSON.
				f.seedTeamAdapter(t, "fake")
				var argv []string
				if err := json.Unmarshal([]byte(f.adapterOption()), &argv); err != nil {
					t.Fatal(err)
				}
				if err := config.RegisterAdapter(f.configDir, "fake", argv); err != nil {
					t.Fatal(err)
				}
				body = []byte(tc.rawBody)
			} else {
				body, _ = json.Marshal(map[string]any{
					"adapter_command":  f.adapterOption(),
					"sync":             "off",
					"antigravity_wake": tc.value,
				})
			}
			if err := os.WriteFile(filepath.Join(f.configDir, config.AntigravityOptionsFile), body, 0o600); err != nil {
				t.Fatal(err)
			}
			exit, out, errOut := agyRun(f, SubSessionStart, agyDoc(f, "SessionStart", nil))
			if exit != 0 {
				t.Fatalf("start exit %d: %s %s", exit, out, errOut)
			}
			text := injected(t, agyAnswer(t, out))
			if strings.Contains(text, "inbox wake") {
				t.Fatalf("SessionStart asked for inbox wake when antigravity_wake=%v: %q", tc.value, text)
			}
			if !strings.Contains(text, "Idle wake is off") {
				t.Fatalf("SessionStart missing idle-wake-off notice: %q", text)
			}
			if tc.wantWarn == "" && strings.Contains(text, config.WarnAntigravityWakeInvalid) {
				t.Fatalf("unexpected warning for off: %q", text)
			}
			if tc.wantWarn != "" && !strings.Contains(text, tc.wantWarn) {
				t.Fatalf("missing warning %q in %q", tc.wantWarn, text)
			}

			firstHost := f.deps.Getppid
			// Resumed in a new host process without a live waker: still no nudge.
			secondHost := testutil.NewSleeper(t)
			f.deps.Getppid = func() int { return secondHost }
			f.spawner.watcherPID = testutil.NewSleeper(t)
			_, out, _ = agyRun(f, SubPrompt, agyDoc(f, "PreInvocation", map[string]any{"invocationNum": 0}))
			if strings.Contains(injected(t, agyAnswer(t, out)), "inbox wake") {
				t.Fatalf("resumed prompt nudged when antigravity_wake=%v: %q", tc.value, out)
			}

			// Switched on while the first process still runs: that process was
			// not asked before, so it is asked now, once.
			f.deps.Getppid = firstHost
			if err := os.WriteFile(filepath.Join(f.configDir, config.AntigravityOptionsFile), []byte(`{"antigravity_wake":"on"}`), 0o600); err != nil {
				t.Fatal(err)
			}
			for i, want := range []bool{true, false} {
				_, out, _ = agyRun(f, SubPrompt, agyDoc(f, "PreInvocation", map[string]any{"invocationNum": 0}))
				if got := strings.Contains(injected(t, agyAnswer(t, out)), "inbox wake"); got != want {
					t.Fatalf("prompt %d after the switch to on: asked %v, want %v", i+1, got, want)
				}
			}
		})
	}
}
