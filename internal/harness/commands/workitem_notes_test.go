package commands

import (
	"errors"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/harness/digest"
	"github.com/appshapes/brigade/internal/harness/state"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

const (
	noteAlice = "a11ce00000000001"
	noteBob   = "b0b0000000000003"
)

// withNotes is a session of alice's on a board that knows its people, with a
// state folder, and one work item.
func withNotes(t *testing.T) (f *fixture, folder string) {
	t.Helper()
	f = newFixture(t)
	folder = f.withBoard(t)
	writePerson(t, folder, noteAlice, "Alice", "alice@example.com")
	writePerson(t, folder, noteBob, "Bob Berg", "bob@example.com")
	f.asNoter(t, folder, "alice@example.com", noteAlice)
	f.workItem(t, WorkItemOptions{}, "Export", "add")
	return f, folder
}

// asNoter makes the fixture's session somebody's.
func (f *fixture) asNoter(t *testing.T, folder, label, id string) {
	t.Helper()
	m := f.byPID()
	m.SyncAdapter, m.SyncRoot = "syncthing", filepath.Join(f.dirs.Root, "checkout")
	m.StateFolder = filepath.Join(m.SyncRoot, ".brigade", "state")
	m.BoardFolder, m.LabelOption, m.PersonID = folder, label, id
	f.writeMap(t, m)
}

func (f *fixture) noteStateFolder() string {
	return filepath.Join(f.dirs.Root, "checkout", ".brigade", "state")
}

// TestWorkItemCommentFor (work item 639): a comment that is for somebody names
// them on the board and goes out as a question does; the command says which
// way, or why nobody was told.
func TestWorkItemCommentFor(t *testing.T) {
	t.Parallel()
	const head = "commented: 1 \"Export\"\nfor: Bob Berg, as the work item says\n"
	const read = "\nthe whole team can read it, as it can every comment\n"
	for _, tc := range []struct {
		name, reports, to string
		slack             bool
		told, recipient   string
	}{
		{"subscribed", reportsDoc, "bob@example.com", true, "told: Bob Berg at @bob through the slack gateway, message msg-1", slackGatewayID},
		{"subscribed, and named as the board shows them", reportsDoc, "Bob Berg", true, "told: Bob Berg at @bob through the slack gateway, message msg-1", slackGatewayID},
		{"not subscribed", "", "Bob Berg", true, "told: Bob Berg at their session " + bobSessionID[:5] + " as a team message (not subscribed, or no gateway of their recipients on the roster), message msg-1", bobSessionID},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			f, folder := withNotes(t)
			if tc.reports != "" {
				writeReports(t, f.noteStateFolder(), tc.reports)
			}
			f.rec.on("session list", okAnswer(rosterWith(tc.slack, false)))
			f.rec.on("message send", okAnswer(sendResultTo("msg-1", tc.recipient, false)))
			if got := f.workItem(t, WorkItemOptions{For: new(tc.to)}, "Look at the export.", "comment", "1"); got != head+tc.told+read {
				t.Fatalf("stdout %q\nwant %q", got, head+tc.told+read)
			}
			doc := sendDoc(t, f)
			body, _ := doc["body"].(string)
			if doc["recipient_session_id"] != tc.recipient || doc["summary"] != "A comment for you on work item 1 Export" || !strings.Contains(body, "alice@example.com wrote a comment for you on work item 1 Export:\n\nLook at the export.") || strings.Contains(body, "Home") {
				t.Fatalf("send %v", doc)
			}
			if toSlack := strings.HasPrefix(body, "to: @bob\n\n"); toSlack != (tc.recipient == slackGatewayID) {
				t.Fatalf("body %q", body)
			}
			c := readBoard(t, folder).Items[0].Comments[0]
			if c.ForID != noteBob || c.Answered || !c.IsNote() {
				t.Fatalf("comment %+v", c)
			}
			if got := f.workItem(t, WorkItemOptions{}, "", "show", "1"); !strings.Contains(got, ", for Bob Berg:\n") {
				t.Fatalf("show %q", got)
			}
		})
	}
	for _, tc := range []struct {
		name, roster, want string
		failed             bool
	}{
		{"nobody to send to", strings.ReplaceAll(rosterWith(false, false), "bob@example.com", "carol@example.com"), "nobody was told: they have not subscribed, and have no session that can receive a message", false},
		{"the roster unreadable", "", "nobody was told: the roster could not be read (unavailable)", true},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			f, folder := withNotes(t)
			f.rec.on("session list", okAnswer(tc.roster))
			if tc.failed {
				f.rec.on("session list", failAnswer(protocol.CodeUnavailable, "down"))
			}
			if got := f.workItem(t, WorkItemOptions{For: new("Bob Berg")}, "Look at it.", "comment", "1"); got != head+tc.want+read {
				t.Fatalf("stdout %q", got)
			}
			if n := len(f.rec.specsOf("message send")); n != 0 {
				t.Fatalf("%d sends", n)
			}
			if c := readBoard(t, folder).Items[0].Comments; len(c) != 1 || c[0].ForID != noteBob {
				t.Fatalf("comments %+v", c)
			}
		})
	}
}

// TestWorkItemCommentForOneself: nothing is sent, and no child is spawned.
func TestWorkItemCommentForOneself(t *testing.T) {
	t.Parallel()
	f, _ := withNotes(t)
	for _, to := range []string{"me", "Alice", "alice@example.com"} {
		if got := f.workItem(t, WorkItemOptions{For: new(to)}, "Do not forget.", "comment", "1"); !strings.Contains(got, "for you: ") || !strings.Contains(got, "nothing was sent") {
			t.Fatalf("--for %s: %q", to, got)
		}
	}
	if got := f.rec.verbs(); slices.Contains(got, "message send") || slices.Contains(got, "session list") {
		t.Fatalf("verbs %v", got)
	}
}

// TestWorkItemCommentForRefusals: a name that is nobody's or several people's,
// a flag of another verb and the eleventh in a day write nothing.
func TestWorkItemCommentForRefusals(t *testing.T) {
	t.Parallel()
	f, folder := withNotes(t)
	writePerson(t, folder, "5a1100000000005a", "Sal One", "sal@example.com")
	writePerson(t, folder, "5a1200000000005a", "Sal Two", "sal@example.com")
	refused := func(to, reason string) {
		t.Helper()
		var e *protocol.Error
		err := WorkItem(f.inv(f.sessionEnv(), "Text.", "comment", "1"), WorkItemOptions{For: new(to)})
		if !errors.As(err, &e) || e.Code != protocol.CodeInvalidInput || e.Details["reason"] != reason || e.Details["field"] != "for" {
			t.Fatalf("--for %q: %v", to, err)
		}
	}
	refused("stranger", ReasonNoSuchMember)
	refused("", "empty")
	refused("sal@example.com", ReasonManyMembers)
	if err := WorkItem(f.inv(f.sessionEnv(), "Text.", "edit", "1"), WorkItemOptions{For: new("Bob Berg")}); err == nil {
		t.Fatal("edit took --for")
	}
	// What a person leaves for themselves is not counted, in neither direction.
	for range notesInADay + 1 {
		f.workItem(t, WorkItemOptions{For: new("me")}, "Text.", "comment", "1")
	}
	f.asNoter(t, folder, "bob@example.com", noteBob)
	for range notesInADay {
		f.workItem(t, WorkItemOptions{For: new("Alice")}, "Text.", "comment", "1")
	}
	refused("Alice", ReasonNotesInADay)
	f.asNoter(t, folder, "alice@example.com", noteAlice)
	f.workItem(t, WorkItemOptions{For: new("me")}, "Text.", "comment", "1")
	if n := len(readBoard(t, folder).Items[0].Comments); n != 2*notesInADay+2 {
		t.Fatalf("%d comments", n)
	}
	// A day later they are as many as nobody's.
	f.asNoter(t, folder, "bob@example.com", noteBob)
	inv := f.inv(f.sessionEnv(), "Text.", "comment", "1")
	inv.Deps.Now = func() time.Time { return fixtureNow.Add(25 * time.Hour) }
	if err := WorkItem(inv, WorkItemOptions{For: new("Alice")}); err != nil {
		t.Fatal(err)
	}
}

// TestWorkItemCommentAnswers: a session's comment leaves a comment for its
// member as it is and says so; with --answers it is their answer.
func TestWorkItemCommentAnswers(t *testing.T) {
	t.Parallel()
	f, folder := withNotes(t)
	f.rec.on("session list", okAnswer(rosterWith(false, false)))
	f.rec.on("message send", okAnswer(sendResultTo("msg-1", bobSessionID, false)))
	f.workItem(t, WorkItemOptions{For: new("Bob Berg")}, "Look at it.", "comment", "1")
	if got := f.workItem(t, WorkItemOptions{}, "By the way.", "comment", "1"); got != "commented: 1 \"Export\"\n" {
		t.Fatalf("a comment of somebody it is not for: %q", got)
	}
	f.asNoter(t, folder, "bob@example.com", noteBob)
	const stands = "a comment for you stands here and is not answered: this one leaves that as it is (--answers, only when your user has answered in words)\n"
	if got := f.workItem(t, WorkItemOptions{}, "Work goes on.", "comment", "1"); got != "commented: 1 \"Export\"\n"+stands {
		t.Fatalf("a report: %q", got)
	}
	if readBoard(t, folder).Items[0].Comments[0].Answered {
		t.Fatal("a session's comment answered")
	}
	if got := f.workItem(t, WorkItemOptions{Answers: true}, "Bob says: ship it.", "comment", "1"); got != "commented: 1 \"Export\"\n" {
		t.Fatalf("an answer: %q", got)
	}
	if !readBoard(t, folder).Items[0].Comments[0].Answered {
		t.Fatal("not answered")
	}
	if got := f.workItem(t, WorkItemOptions{}, "", "show", "1"); !strings.Contains(got, ", for Bob Berg, who has answered:\n") {
		t.Fatalf("show %q", got)
	}
}

// TestWorkItemCommentOfAJoinedMember: a session whose person was joined into
// another is that one, for a note of theirs and for one that is for them.
func TestWorkItemCommentOfAJoinedMember(t *testing.T) {
	t.Parallel()
	f, folder := withNotes(t)
	const hill = "a11ce0000000a11c"
	writePerson(t, folder, hill, "Alice Hill", "hill@example.com")
	doc := `{"v":1,"item":"` + noteAlice + `","seq":2,"at":"2026-01-02T00:00:00Z","person":{"into":"` + hill + `"}}`
	if err := os.WriteFile(filepath.Join(folder, workitem.PeopleDir, noteAlice, "000000002-1767312000000-00000002.json"), []byte(doc), 0o600); err != nil {
		t.Fatal(err)
	}
	if got := f.workItem(t, WorkItemOptions{For: new("me")}, "Do not forget.", "comment", "1"); !strings.Contains(got, "for you: ") || !strings.Contains(got, "nothing was sent") {
		t.Fatalf("--for me: %q", got)
	}
	if got := f.workItem(t, WorkItemOptions{}, "Work goes on.", "comment", "1"); !strings.Contains(got, "a comment for you stands here and is not answered") {
		t.Fatalf("a report: %q", got)
	}
	f.workItem(t, WorkItemOptions{Answers: true}, "Alice says: done.", "comment", "1")
	if !readBoard(t, folder).Items[0].Comments[0].Answered {
		t.Fatal("not answered")
	}
	if got := f.workItem(t, WorkItemOptions{Answers: true}, "Alice says: done.", "comment", "1"); !strings.Contains(got, "no comment for you stood here") {
		t.Fatalf("an answer to nothing: %q", got)
	}
}

// TestWorkItemCommentForAJoinedMember: a person into whom another was joined is
// told by what the other goes by, whichever name of theirs is given.
func TestWorkItemCommentForAJoinedMember(t *testing.T) {
	t.Parallel()
	for _, tc := range []struct{ name, reports, to, told string }{
		{"by the label of their session", "", "bob@example.com", "told: Kim Ortiz at their session " + bobSessionID[:5]},
		{"by the name the board shows", "", "Kim Ortiz", "told: Kim Ortiz at their session " + bobSessionID[:5]},
		{"subscribed", reportsDoc, "Kim Ortiz", "told: Kim Ortiz at @bob through the slack gateway"},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			f, folder := withNotes(t)
			const kim = "c0b000000000c0b0"
			writePerson(t, folder, kim, "Kim Ortiz")
			doc := `{"v":1,"item":"` + noteBob + `","seq":2,"at":"2026-01-02T00:00:00Z","person":{"name":"Bob Berg","labels":[{"label":"bob@example.com"}],"into":"` + kim + `"}}`
			if err := os.WriteFile(filepath.Join(folder, workitem.PeopleDir, noteBob, "000000002-1767312000000-00000002.json"), []byte(doc), 0o600); err != nil {
				t.Fatal(err)
			}
			if tc.reports != "" {
				writeReports(t, f.noteStateFolder(), tc.reports)
			}
			f.rec.on("session list", okAnswer(rosterWith(true, false)))
			f.rec.on("message send", okAnswer(sendResultTo("msg-1", bobSessionID, false)))
			if got := f.workItem(t, WorkItemOptions{For: new(tc.to)}, "It works.", "comment", "1"); !strings.Contains(got, tc.told) {
				t.Fatalf("printed %q", got)
			}
		})
	}
}

// TestNoteMessage: a team whose board has an app hears of its Home, and a
// comment that is too long for a message says where the rest is.
func TestNoteMessage(t *testing.T) {
	t.Parallel()
	_, folder := withNotes(t)
	it := readBoard(t, folder).Items[0]
	body, _ := noteMessage(it, workitem.Author{Member: "alice@example.com"}, strings.Repeat("x", noteSentChars+1), digest.Delivery{How: state.SentSlack, To: "@bob"}, boardReach{home: true})
	if !strings.Contains(body, "\n\n(The rest is on the work item.)\n\nIt stands on your Home of the board until you put it away or answer there.") || len(body) > noteSentChars+300 {
		t.Fatalf("body %q", body[len(body)-200:])
	}
}
