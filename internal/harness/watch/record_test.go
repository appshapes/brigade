//go:build !windows

package watch_test

import (
	"encoding/json/v2"
	"os"
	"path/filepath"
	"strings"
	"sync/atomic"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/harness/inbound"
	"github.com/appshapes/brigade/internal/harness/notice"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/harness/watch"
	"github.com/appshapes/brigade/internal/testutil"
	"github.com/appshapes/brigade/internal/testutil/fakeadapter"
)

// recordFixture is a session whose Claude Code keeps a record at path, looked
// at every 20 ms, on a clock that skip moves on.
func recordFixture(t *testing.T, script *fakeadapter.WatchScript) (fx *fixture, path string, deps watch.Deps, skip func(time.Duration)) {
	t.Helper()
	fx = newFixture(t, fixtureOptions{})
	fx.useFake(fakeadapter.Script{Watch: script})
	path = filepath.Join(t.TempDir(), "record.jsonl")
	fx.writeMapWith(func(m *sessionmap.ByPID) { m.TranscriptPath = path })
	deps = fx.deps()
	deps.RecordInterval = 20 * time.Millisecond
	var on atomic.Int64
	deps.Clock = func() time.Time { return time.Now().Add(time.Duration(on.Load())) }
	return fx, path, deps, func(d time.Duration) { on.Add(int64(d)) }
}

func recordLine(t *testing.T, kind string) string {
	t.Helper()
	text, err := json.Marshal(`<cross-session-message from-name="x">` + "\n" + `<brigade-message team="ops" message-id="m1" hops="0">` + "\nhello")
	if err != nil {
		t.Fatal(err)
	}
	switch kind {
	case "queued":
		return `{"type":"queue-operation","operation":"enqueue","content":` + string(text) + `}`
	case "read":
		return `{"type":"attachment","isSidechain":false,"attachment":{"type":"queued_command","prompt":` + string(text) + `}}`
	}
	t.Fatalf("no line of kind %q", kind)
	return ""
}

// TestAckWaitsForTheRecord (work item 730): what Claude Code only has waiting is
// not acknowledged; what its record shows the model was given is, once.
func TestAckWaitsForTheRecord(t *testing.T) {
	t.Parallel()
	fx, path, deps, skip := recordFixture(t, &fakeadapter.WatchScript{Lines: []fakeadapter.WatchLine{
		readyLine(t), messageLine(t, fakeMessage("m1", "sender-a", "hello"), 0),
	}})
	writeTranscript(t, path, modelAttachment("claude-opus-5-6"))
	r := fx.start(deps)
	fx.sock.WaitFrames(1, waitShort)
	fx.waitLog("injection reported", map[string]any{"message_id": "m1", "outcome": "handed_over", "ack": false})
	appendTranscript(t, path, recordLine(t, "queued"))
	testutil.Eventually(t, waitShort, pollEvery, func() bool {
		over, err := os.ReadFile(inbound.OverPath(fx.dirs.BrigadeState, fx.sessionID))
		return err == nil && strings.Contains(string(over), `"stage":"queued"`)
	})
	skip(time.Hour) // a long turn
	time.Sleep(200 * time.Millisecond)
	if n := fx.logCount("ack sent", nil); n != 0 {
		t.Fatalf("acknowledged %d times while it waited with Claude Code", n)
	}
	appendTranscript(t, path, recordLine(t, "read"))
	fx.waitLog("ack sent", nil)
	if code := r.stopAndWait(); code != 0 {
		t.Fatalf("exit %d", code)
	}
	if n := len(fx.sock.Frames()); n != 1 {
		t.Errorf("posted %d times, want once", n)
	}
	fx.assertLogNamesNoPath(path)
}

// TestWhatTheRecordShowsIsNotHandedOverAgain: a watcher that comes after the
// message was read, and before it was acknowledged, acknowledges and posts
// nothing.
func TestWhatTheRecordShowsIsNotHandedOverAgain(t *testing.T) {
	t.Parallel()
	fx, path, deps, _ := recordFixture(t, &fakeadapter.WatchScript{Lines: []fakeadapter.WatchLine{
		readyLine(t), messageLine(t, fakeMessage("m1", "sender-a", "hello"), 300),
	}})
	writeTranscript(t, path, recordLine(t, "queued"), recordLine(t, "read"))
	r := fx.start(deps)
	fx.waitLog("ack sent", nil)
	if code := r.stopAndWait(); code != 0 {
		t.Fatalf("exit %d", code)
	}
	if n := len(fx.sock.Frames()); n != 0 {
		t.Errorf("posted %d times what the session had read", n)
	}
}

// TestAHiddenRefuseIsShown: a Claude Code that takes nothing is shown to
// teammates as refusing, its user is told once, and nothing is acknowledged.
func TestAHiddenRefuseIsShown(t *testing.T) {
	t.Parallel()
	fx, path, deps, skip := recordFixture(t, &fakeadapter.WatchScript{Lines: []fakeadapter.WatchLine{
		readyLine(t), messageLine(t, fakeMessage("m1", "sender-a", "hello"), 0),
	}})
	writeTranscript(t, path, modelAttachment("claude-opus-5-6"))
	looked := countLooks(&deps)
	r := fx.start(deps)
	fx.sock.WaitFrames(1, waitShort)
	fx.waitLog("injection reported", map[string]any{"message_id": "m1", "outcome": "handed_over"})
	skip(15 * time.Second)
	fx.waitLog("what Claude Code does with team messages changed", map[string]any{"taking": "refuse"})
	fx.waitLog("heartbeat", map[string]any{"inbound": "refuse"})
	fx.waitLog("notice written", map[string]any{"topic": notice.TopicTaking})
	// A prompt shows it.
	if shown, err := notice.Take(notice.Path(fx.dirs.BrigadeState, fx.claudePID)); err != nil || len(shown) != 1 || !strings.Contains(shown[0].Text, "refuse") {
		t.Fatalf("the prompt shows %+v, %v", shown, err)
	}
	// Nothing has happened in the session, so nothing is handed over again.
	skip(time.Hour)
	time.Sleep(200 * time.Millisecond)
	if n := len(fx.sock.Frames()); n != 1 {
		t.Fatalf("posted %d times to a session in which nothing happens", n)
	}
	// Its user lets them through and goes on: the message goes out again and is
	// read.
	appendTranscript(t, path, assistantUsage("claude-opus-5-6", 1, 2, 3))
	looked.settle(t, r, watch.LookRecord)
	skip(15 * time.Second)
	fx.waitLog("the session's record says nothing of a message handed over; it is handed over again", nil)
	skip(2 * time.Minute)
	fx.sock.WaitFrames(2, waitShort)
	appendTranscript(t, path, recordLine(t, "queued"), recordLine(t, "read"))
	fx.waitLog("ack sent", nil)
	fx.waitLog("what Claude Code does with team messages changed", map[string]any{"taking": ""})
	testutil.Eventually(t, waitShort, pollEvery, func() bool {
		next, _ := notice.Read(notice.Path(fx.dirs.BrigadeState, fx.claudePID))
		return len(next) == 1 && strings.Contains(next[0].Text, "again")
	})
	if code := r.stopAndWait(); code != 0 {
		t.Fatalf("exit %d", code)
	}
}

// TestARefuseThatIsOverBeforeAPromptIsNotTold: the user is not told that
// messages come "again" when no prompt has said that they did not.
func TestARefuseThatIsOverBeforeAPromptIsNotTold(t *testing.T) {
	t.Parallel()
	fx, path, deps, skip := recordFixture(t, &fakeadapter.WatchScript{Lines: []fakeadapter.WatchLine{
		readyLine(t), messageLine(t, fakeMessage("m1", "sender-a", "hello"), 0),
	}})
	writeTranscript(t, path, modelAttachment("claude-opus-5-6"))
	r := fx.start(deps)
	fx.waitLog("injection reported", map[string]any{"message_id": "m1", "outcome": "handed_over"})
	skip(15 * time.Second)
	fx.waitLog("notice written", map[string]any{"topic": notice.TopicTaking})
	appendTranscript(t, path, recordLine(t, "queued"), recordLine(t, "read"))
	fx.waitLog("what Claude Code does with team messages changed", map[string]any{"taking": ""})
	fx.waitLog("ack sent", nil)
	if code := r.stopAndWait(); code != 0 {
		t.Fatalf("exit %d", code)
	}
	if left, err := notice.Read(notice.Path(fx.dirs.BrigadeState, fx.claudePID)); err != nil || len(left) != 0 {
		t.Errorf("the next prompt would say %+v, %v", left, err)
	}
}

// TestASessionThatKeepsNoRecordIsAcknowledgedAsBefore: no record, though the
// model has worked.
func TestASessionThatKeepsNoRecordIsAcknowledgedAsBefore(t *testing.T) {
	t.Parallel()
	fx, _, deps, skip := recordFixture(t, &fakeadapter.WatchScript{Lines: []fakeadapter.WatchLine{
		readyLine(t), messageLine(t, fakeMessage("m1", "sender-a", "hello"), 0),
	}})
	fx.writeRegistry("receiver", "idle", fx.sock.Path())
	looked := countLooks(&deps)
	r := fx.start(deps)
	fx.sock.WaitFrames(1, waitShort)
	time.Sleep(200 * time.Millisecond)
	if n := fx.logCount("ack sent", nil); n != 0 {
		t.Fatalf("acknowledged %d times before anything is known", n)
	}
	skip(6 * time.Second)
	fx.writeRegistry("receiver", "busy", fx.sock.Path())
	fx.waitLog("activity changed", map[string]any{"activity": "busy"})
	time.Sleep(200 * time.Millisecond)
	if n := fx.logCount("ack sent", nil); n != 0 {
		t.Fatalf("acknowledged %d times, though the record may only be late", n)
	}
	// The message is there for longer than one that leaves a trace, and the
	// missing record is not yet: that is no refusal, not for a moment.
	skip(6 * time.Second)
	looked.settle(t, r, watch.LookRecord)
	skip(5 * time.Second)
	fx.waitLog("ack sent", nil)
	if n := fx.logCount("what Claude Code does with team messages changed", nil); n != 0 {
		t.Errorf("the session was shown as refusing, or its user was told so, %d times", n)
	}
	if code := r.stopAndWait(); code != 0 {
		t.Fatalf("exit %d", code)
	}
}

// TestALateLineStopsTheSecondPost: it comes in the pause, when nothing is with
// Claude Code as far as Brigade knows.
func TestALateLineStopsTheSecondPost(t *testing.T) {
	t.Parallel()
	fx, path, deps, skip := recordFixture(t, &fakeadapter.WatchScript{Lines: []fakeadapter.WatchLine{
		readyLine(t), messageLine(t, fakeMessage("m1", "sender-a", "hello"), 0),
	}})
	writeTranscript(t, path, modelAttachment("claude-opus-5-6"))
	looked := countLooks(&deps)
	r := fx.start(deps)
	fx.sock.WaitFrames(1, waitShort)
	fx.waitLog("injection reported", map[string]any{"message_id": "m1", "outcome": "handed_over"})
	looked.settle(t, r, watch.LookRecord)
	appendTranscript(t, path, assistantUsage("claude-opus-5-6", 1, 2, 3))
	looked.settle(t, r, watch.LookRecord)
	skip(15 * time.Second)
	fx.waitLog("the session's record says nothing of a message handed over; it is handed over again", nil)
	appendTranscript(t, path, recordLine(t, "queued"), recordLine(t, "read"))
	fx.waitLog("ack sent", nil)
	skip(time.Hour)
	time.Sleep(200 * time.Millisecond)
	if code := r.stopAndWait(); code != 0 {
		t.Fatalf("exit %d", code)
	}
	if n := len(fx.sock.Frames()); n != 1 {
		t.Errorf("posted %d times, want once", n)
	}
}

// TestAWatcherThatIsReplacedPostsNothingTwice: the first is stopped before it
// has looked at the record even once.
func TestAWatcherThatIsReplacedPostsNothingTwice(t *testing.T) {
	t.Parallel()
	fx, path, deps, _ := recordFixture(t, &fakeadapter.WatchScript{Lines: []fakeadapter.WatchLine{
		readyLine(t), messageLine(t, fakeMessage("m1", "sender-a", "hello"), 0),
	}})
	deps.RecordInterval = time.Hour
	writeTranscript(t, path, modelAttachment("claude-opus-5-6"))
	first := fx.start(deps)
	fx.sock.WaitFrames(1, waitShort)
	appendTranscript(t, path, recordLine(t, "queued"))
	if code := first.stopAndWait(); code != 0 {
		t.Fatalf("exit %d", code)
	}
	deps.RecordInterval = 20 * time.Millisecond
	second := fx.start(deps)
	fx.waitLog("message offered", map[string]any{"message_id": "m1", "outcome": "pending"})
	appendTranscript(t, path, recordLine(t, "read"))
	fx.waitLog("ack sent", nil)
	if code := second.stopAndWait(); code != 0 {
		t.Fatalf("exit %d", code)
	}
	if n := len(fx.sock.Frames()); n != 1 {
		t.Errorf("posted %d times, want once", n)
	}
}

// TestAResumedSessionIsGivenWhatItsLastProcessHad: the record still says that
// the message waits, with the process that was killed. However late the first
// look at a long record ends, the message is posted.
func TestAResumedSessionIsGivenWhatItsLastProcessHad(t *testing.T) {
	t.Parallel()
	fx, path, deps, _ := recordFixture(t, &fakeadapter.WatchScript{Lines: []fakeadapter.WatchLine{
		readyLine(t), messageLine(t, fakeMessage("m1", "sender-a", "hello"), 0),
	}})
	old := strings.Replace(recordLine(t, "queued"), `{`, `{"timestamp":"2026-12-28T12:00:00.000Z",`, 1)
	filler := strings.Repeat(`{"type":"user","message":{"content":[{"type":"tool_result","content":"`+strings.Repeat("abcdefgh ", 1000)+`"}]}}`+"\n", 3000)
	writeTranscript(t, path, filler+old)
	r := fx.start(deps)
	fx.sock.WaitFrames(1, waitShort)
	appendTranscript(t, path, recordLine(t, "queued"), recordLine(t, "read"))
	fx.waitLog("ack sent", nil)
	if code := r.stopAndWait(); code != 0 {
		t.Fatalf("exit %d", code)
	}
}
