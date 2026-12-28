//go:build !windows

package watch_test

import (
	"encoding/json/v2"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/harness/inbound"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/testutil"
)

const museConversation = "0199aa11-bb22-7333-8444-555566667777"

// museJournalLine is a line of Muse's journal about what its monitor printed.
func museJournalLine(t *testing.T, conversation, kind string, ids ...string) string {
	t.Helper()
	return museJournalText(t, conversation, kind, museFrames(ids...))
}

func museFrames(ids ...string) string {
	var body strings.Builder
	for _, id := range ids {
		body.WriteString("Brigade: team message " + id + " follows\n<brigade-message team=\"ops\" message-id=\"" + id + "\" hops=\"0\">\nhello\n</brigade-message>\nBrigade: end of message " + id + "\n")
	}
	return body.String()
}

func museJournalText(t *testing.T, conversation, kind, body string) string {
	t.Helper()
	event := map[string]any{"kind": kind, "delivery_snapshot": map[string]any{"body": body}}
	if kind == "inbox_item_queued" {
		event = map[string]any{"kind": kind, "body": body, "summary": "a line", "disposition": "queue"}
	}
	line, err := json.Marshal(map[string]any{
		"payload_type": "runtime.session",
		"stream":       map[string]any{"kind": "session", "id": conversation},
		"payload":      map[string]any{"kind": "run", "event": event},
	})
	if err != nil {
		t.Fatal(err)
	}
	return string(line)
}

// TestAMuseWatcherCarriesOverWhatWasNotRead: Muse was killed with messages in
// the file of the watcher that ended with it. The model had one, and one waits in
// Muse's own queue, which Muse gives by itself after the resume.
func TestAMuseWatcherCarriesOverWhatWasNotRead(t *testing.T) {
	t.Parallel()
	fx := newFixture(t, fixtureOptions{host: "muse"})
	fx.useHelper("record=" + filepath.Join(t.TempDir(), "commands.ndjson"))
	fx.writeMapWith(func(m *sessionmap.ByPID) { m.ClaudeSessionID = museConversation; m.Inbound = "hold" })
	stateDir := fx.dirs.BrigadeState
	at := func(second int64) string { return inbound.NewSinkPath(stateDir, fx.sessionID, time.Unix(second, 0)) }
	old := at(1)
	if err := os.MkdirAll(filepath.Dir(old), 0o700); err != nil {
		t.Fatal(err)
	}
	var lines strings.Builder
	for _, id := range []string{"m1", "m2", "m3", "m4", "m5", "m6"} {
		lines.WriteString(`{"frame":"text","message_id":"` + id + `"}` + "\n")
	}
	if err := os.WriteFile(old, []byte(lines.String()), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := inbound.NoteConversation(old, museConversation); err != nil {
		t.Fatal(err)
	}
	journal := filepath.Join(fx.dirs.Home, ".local/share/muse/sessions/2026/12/28", museConversation, "session.jsonl")
	if err := os.MkdirAll(filepath.Dir(journal), 0o700); err != nil {
		t.Fatal(err)
	}
	writeTranscript(t, journal,
		museJournalLine(t, museConversation, "inbox_item_queued", "m1"),
		museJournalLine(t, museConversation, "inbox_item_queued", "m5"),
		// Of m6 the monitor had printed no more than the beginning.
		museJournalText(t, museConversation, "inbox_item_queued", strings.TrimSuffix(museFrames("m6"), "Brigade: end of message m6\n")),
		museJournalLine(t, museConversation, "inbox_item_drained", "m1"),
		museJournalLine(t, "0199aa11-bb22-7333-8444-555566667778", "inbox_item_drained", "m3"),
		// Muse makes an event of each line: of m4 all but the last came there.
		museJournalText(t, museConversation, "inbox_item_drained", strings.TrimSuffix(museFrames("m4"), "Brigade: end of message m4\n")))
	fx.sink = at(2)
	r := fx.start(fx.deps(), fx.args()...)
	// While the session holds, it is given nothing, and the old file is not
	// the newest one any more.
	testutil.Eventually(t, waitShort, pollEvery, func() bool { return inbound.NewestSink(stateDir, fx.sessionID) == fx.sink })
	fx.waitLog("watch ready", nil)
	if data, err := os.ReadFile(fx.sink); err != nil || len(data) != 0 {
		t.Fatalf("a holding session was given %q (%v)", data, err)
	}
	fx.writeMapWith(func(m *sessionmap.ByPID) { m.ClaudeSessionID = museConversation })
	testutil.Eventually(t, waitShort, pollEvery, func() bool {
		data, _ := os.ReadFile(fx.sink)
		return len(data) > 0
	})
	fx.waitLog("what an earlier watcher left unread was carried over", nil)
	if code := r.stopAndWait(); code != 0 {
		t.Fatalf("exit %d", code)
	}
	data, err := os.ReadFile(fx.sink)
	if err != nil {
		t.Fatal(err)
	}
	if got := string(data); strings.Contains(got, `"m1"`) || strings.Contains(got, `"m5"`) || strings.Count(got, `"m6"`) != 1 || strings.Count(got, `"m2"`) != 1 || strings.Count(got, `"m3"`) != 1 || strings.Count(got, `"m4"`) != 1 {
		t.Errorf("the new file holds %q, want m2, m3, m4 and m6", got)
	}
	// Muse still has m5 in its queue: until the model had it, the old file is not let go of.
	if named, err := os.ReadFile(filepath.Join(filepath.Dir(old), "conversations.json")); err != nil || !strings.Contains(string(named), filepath.Base(old)) {
		t.Errorf("the file that holds m5 is not named any more: %s (%v)", named, err)
	}
	fx.assertLogNamesNoPath(journal, museConversation)
}
