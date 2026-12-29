package commands

import (
	"errors"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/harness/digest"
	"github.com/appshapes/brigade/internal/harness/state"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// withGiver is alice's session on a board that knows its people, with three
// work items of nobody's, bob on the roster and, with slack, a gateway.
func withGiver(t *testing.T, slack bool) (f *fixture, folder string) {
	t.Helper()
	f, folder = withNotes(t)
	f.workItem(t, WorkItemOptions{}, "Import", "add")
	f.workItem(t, WorkItemOptions{}, "Report", "add")
	f.rec.on("session list", okAnswer(rosterWith(slack, false)))
	f.rec.on("message send", okAnswer(sendResultTo("msg-1", bobSessionID, false)))
	return f, folder
}

// TestGivenAWorkItem (work item 640): whoever is given a work item, or is
// waited for, is told once for one command, by their own recipients or at a
// session of theirs, and the command says which.
func TestGivenAWorkItem(t *testing.T) {
	t.Parallel()
	const (
		slack   = "told: Bob Berg at @bob through the slack gateway, message msg-1\n"
		session = "told: Bob Berg at their session "
	)
	for _, tc := range []struct {
		name       string
		subscribed bool
		opts       WorkItemOptions
		stdin      string
		args       []string
		// want is what is printed, summary and body what is sent.
		want, summary, body string
	}{
		{
			name: "assigned", subscribed: true, opts: WorkItemOptions{To: "bob@example.com"}, args: []string{"assign", "2"},
			want: "assigned: 2 \"Import\" to bob@example.com\n" + slack, summary: "Work item 2 Import is yours now", body: "to: @bob\n\nalice@example.com assigned work item 2 Import to you.",
		},
		{
			name: "assigned by the name the board shows", opts: WorkItemOptions{To: "Bob Berg"}, args: []string{"assign", "2"},
			want: session, summary: "Work item 2 Import is yours now", body: "For the person whose session this is, not for the session: tell them, and start nothing without their word.\n\nalice@example.com assigned work item 2 Import to you.\n\nbrigade work-item show 2 prints it.",
		},
		{
			name: "several at once", subscribed: true, opts: WorkItemOptions{To: "bob@example.com"}, args: []string{"assign", "3", "#1", "2", "1"},
			want:    "assigned: 3 \"Report\" to bob@example.com\nassigned: 1 \"Export\" to bob@example.com\nassigned: 2 \"Import\" to bob@example.com\n" + slack,
			summary: "3 work items are yours now", body: "to: @bob\n\nalice@example.com assigned 3 work items to you:\n\n- 3 Report\n- 1 Export\n- 2 Import",
		},
		{
			name: "added", subscribed: true, opts: WorkItemOptions{To: "bob@example.com"}, stdin: "Write the page", args: []string{"add"},
			want: "added: 4 \"Write the page\" in Todo, assigned to Bob Berg\n" + slack, summary: "Work item 4 Write the page is yours now", body: "to: @bob\n\nalice@example.com assigned work item 4 Write the page to you.",
		},
		{
			name: "waited for", subscribed: true, opts: WorkItemOptions{To: "bob@example.com"}, stdin: "a yes to the design", args: []string{"waits", "2"},
			want: "waits: 2 \"Import\" waits on bob@example.com for: a yes to the design\n" + slack, summary: "Work item 2 Import waits on you", body: "to: @bob\n\nalice@example.com said that work item 2 Import waits on you, for: a yes to the design",
		},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			f, _ := withGiver(t, true)
			if tc.subscribed {
				writeReports(t, f.noteStateFolder(), reportsDoc)
			}
			if got := f.workItem(t, tc.opts, tc.stdin, tc.args...); got != tc.want && (tc.want != session || !strings.Contains(got, session)) {
				t.Errorf("printed %q\nwant    %q", got, tc.want)
			}
			doc := sendDoc(t, f)
			if doc["summary"] != tc.summary || doc["body"] != tc.body {
				t.Errorf("sent %q\n%q\nwant %q\n%q", doc["summary"], doc["body"], tc.summary, tc.body)
			}
			// The same again changes nothing, and nobody hears of it.
			if tc.args[0] != "add" {
				if got := f.workItem(t, tc.opts, tc.stdin, tc.args...); strings.Contains(got, "told") {
					t.Errorf("again: %q", got)
				}
				sendDoc(t, f)
			}
		})
	}
}

// TestGivenAndNotTold: nobody hears of what they did themselves, of what has
// ended, or of what was taken from them; and who cannot be reached is named.
func TestGivenAndNotTold(t *testing.T) {
	t.Parallel()
	f, _ := withGiver(t, false)
	f.workItem(t, WorkItemOptions{}, "", "close", "3", "done")
	for _, step := range []struct {
		opts  WorkItemOptions
		stdin string
		args  []string
		want  string
	}{
		{WorkItemOptions{Mine: true}, "", []string{"assign", "1", "2"}, "assigned: 1 \"Export\" to alice@example.com\nassigned: 2 \"Import\" to alice@example.com\n"},
		{WorkItemOptions{To: "alice@example.com"}, "her own look", []string{"waits", "1"}, "waits: 1 \"Export\" waits on alice@example.com for: her own look\n"},
		{WorkItemOptions{Nobody: true}, "", []string{"assign", "1", "2"}, "unassigned: 1 \"Export\"\nunassigned: 2 \"Import\"\n"},
		{WorkItemOptions{To: "bob@example.com"}, "", []string{"assign", "3"}, "assigned: 3 \"Report\" to bob@example.com\nnobody was told: there is nothing left to do on what has ended\n"},
		{WorkItemOptions{To: "carol@example.com"}, "", []string{"assign", "1"}, "assigned: 1 \"Export\" to carol@example.com\nnobody was told: they have not subscribed, and have no session that can receive a message\n"},
	} {
		if got := f.workItem(t, step.opts, step.stdin, step.args...); got != step.want {
			t.Errorf("%v printed %q\nwant %q", step.args, got, step.want)
		}
	}
	if n := len(f.rec.specsOf("message send")); n != 0 {
		t.Fatalf("%d messages", n)
	}
	got := f.workItem(t, WorkItemOptions{To: "bob@example.com", Each: []string{"bob@example.com", "carol@example.com"}}, "a yes\na picture", "waits", "2")
	if !strings.Contains(got, "\ntold: Bob Berg at their session ") || !strings.HasSuffix(got, "\nnot told: carol@example.com: they have not subscribed, and have no session that can receive a message\n") {
		t.Fatalf("two members: %q", got)
	}
	if n := len(f.rec.specsOf("session list")); n != 2 {
		t.Fatalf("the roster was read %d times, want once for each command that told somebody", n)
	}
	sendDoc(t, f)
}

// TestAssignSeveralIsAllOrNothing: a number that is no work item's stops the
// call before anything is written.
func TestAssignSeveralIsAllOrNothing(t *testing.T) {
	t.Parallel()
	f, folder := withGiver(t, false)
	if err := WorkItem(f.inv(f.sessionEnv(), "", "assign", "1", "99"), WorkItemOptions{To: "bob@example.com"}); err == nil {
		t.Fatal("99 was taken")
	}
	if it := readBoard(t, folder).ByNumber(1)[0]; !it.Unassigned() {
		t.Fatalf("1 is assigned to %q", it.Assignee)
	}
	many := []string{"assign"}
	for range maxAssigned + 1 {
		many = append(many, "1")
	}
	if err := WorkItem(f.inv(f.sessionEnv(), "", many...), WorkItemOptions{To: "bob@example.com"}); !isReason(err, ReasonTooMany) {
		t.Fatalf("too many: %v", err)
	}
}

// TestGivenMessage: a long list is cut, and a team whose board has an app hears
// of its Home.
func TestGivenMessage(t *testing.T) {
	t.Parallel()
	g := given{}
	for n := range toldTitles + 2 {
		g.items = append(g.items, &workitem.Item{Number: n + 1, Title: "One"})
	}
	body, summary := givenMessage(g, workitem.Author{Member: "alice@example.com"}, digest.Delivery{How: state.SentSlack, To: "@bob"}, boardReach{home: true})
	if summary != "22 work items are yours now" || !strings.HasSuffix(body, "\n- 20 One\n- and 2 more\n\nThey stand on your Home of the board.") {
		t.Fatalf("%q\n%q", summary, body)
	}
}

// TestGivenByADecision: whoever a decision leaves a work item waiting on is
// told, but for the one whose decision it was.
func TestGivenByADecision(t *testing.T) {
	t.Parallel()
	f, _ := withGiver(t, true)
	writeReports(t, f.noteStateFolder(), reportsDoc)
	form := "question: Which page?\nanswer: The second\nnext: bob@example.com | a look at it\n"
	out := f.decision(t, DecisionOptions{GivenBy: "me"}, form, "record", "2")
	if !strings.Contains(out, "\ntold: Bob Berg at @bob through the slack gateway, message msg-1\n") {
		t.Fatalf("printed %q", out)
	}
	if doc := sendDoc(t, f); doc["body"] != "to: @bob\n\nalice@example.com said that work item 2 Import waits on you, for: a look at it" {
		t.Fatalf("sent %q", doc["body"])
	}
	// It waits on them already, and then by their own word.
	for _, step := range [][2]string{{"2", "me"}, {"1", "bob@example.com"}} {
		out = f.decision(t, DecisionOptions{GivenBy: step[1]}, strings.Replace(form, "Which", "Whose", 1), "record", step[0])
		if strings.Contains(out, "told") {
			t.Fatalf("%v: printed %q", step, out)
		}
	}
	sendDoc(t, f)
}

// TestGivenOnceForOneCommand: two waits on one person are one message, by
// `waits` and by a decision.
func TestGivenOnceForOneCommand(t *testing.T) {
	t.Parallel()
	const want = "to: @bob\n\nalice@example.com said that work item 2 Import waits on you, for:\n\n- a look\n- a day"
	for name, run := range map[string]func(f *fixture) string{
		"waits": func(f *fixture) string {
			return f.workItem(t, WorkItemOptions{To: "bob@example.com", Each: []string{"bob@example.com", "bob@example.com"}}, "a look\na day", "waits", "2")
		},
		"decision": func(f *fixture) string {
			return f.decision(t, DecisionOptions{GivenBy: "me"}, "question: Which?\nanswer: This\nnext: bob@example.com | a look\nnext: bob@example.com | a day\n", "record", "2")
		},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			f, _ := withGiver(t, true)
			writeReports(t, f.noteStateFolder(), reportsDoc)
			if out := run(f); strings.Count(out, "told: ") != 1 {
				t.Errorf("printed %q", out)
			}
			if doc := sendDoc(t, f); doc["body"] != want {
				t.Errorf("sent %q", doc["body"])
			}
		})
	}
}

// TestGivenToWhom: a session whose map names no person is told of nothing it
// did, a label of two people is nobody's, a name on the board that is another
// person's label finds nobody, and what has ended is named as left out.
func TestGivenToWhom(t *testing.T) {
	t.Parallel()
	f, folder := withGiver(t, false)
	const pat = "0111e40000000002"
	writePerson(t, folder, pat, "bob@example.com", "pat@example.com")
	writePerson(t, folder, "0111e40000000004", "Lee One", "lee@example.com")
	writePerson(t, folder, "0111e40000000005", "Lee Two", "lee@example.com")
	f.workItem(t, WorkItemOptions{}, "", "close", "3", "done")
	told := func(to, want string, numbers ...string) {
		t.Helper()
		if got := f.workItem(t, WorkItemOptions{To: to}, "", append([]string{"assign"}, numbers...)...); !strings.Contains(got, want) || want == "" && strings.Contains(got, "told") {
			t.Errorf("to %s printed %q, want %q in it", to, got, want)
		}
	}
	told("lee@example.com", "\nnobody was told: 2 people go by lee@example.com, and nobody was picked\n", "1")
	told("pat@example.com", "\nnobody was told: they have not subscribed", "1")
	if n := len(f.rec.specsOf("message send")); n != 0 {
		t.Fatalf("%d messages", n)
	}
	told("zoe@example.com", "\nnobody was told: they have not subscribed", "2")
	f.workItem(t, WorkItemOptions{Nobody: true}, "", "assign", "1", "2")
	f.asNoter(t, folder, "alice@example.com", "")
	told("Alice", "", "1", "2")
	if n := len(f.rec.specsOf("message send")); n != 0 {
		t.Fatalf("%d messages after their own", n)
	}
	told("Bob Berg", "\nnot in it, because there is nothing left to do on what has ended: 3\n", "1", "2", "3")
	if body, _ := sendDoc(t, f)["body"].(string); !strings.Contains(body, "assigned 2 work items to you:\n\n- 1 Export\n- 2 Import\n") {
		t.Fatalf("sent %q", body)
	}
}

// TestAssignStoppedOnTheWay: what was written is theirs and they hear of it,
// and the call fails and says where it stopped.
func TestAssignStoppedOnTheWay(t *testing.T) {
	t.Parallel()
	if runtime.GOOS == "windows" || os.Getuid() == 0 {
		t.Skip("a directory nobody may write to")
	}
	f, folder := withGiver(t, true)
	writeReports(t, f.noteStateFolder(), reportsDoc)
	dir := filepath.Join(folder, workitem.ItemsDir, readBoard(t, folder).ByNumber(2)[0].ID)
	if err := os.Chmod(dir, 0o500); err != nil { //nolint:gosec // G302: a directory
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = os.Chmod(dir, 0o700) }) //nolint:gosec // G302: a directory
	f.out.Reset()
	err := WorkItem(f.inv(f.sessionEnv(), "", "assign", "1", "2", "3"), WorkItemOptions{To: "bob@example.com"})
	if !isReason(err, ReasonStopped) || !strings.Contains(err.Error(), "assigned 1, and stopped at 2") {
		t.Fatalf("err = %v", err)
	}
	if got := f.out.String(); !strings.HasPrefix(got, "assigned: 1 ") || !strings.Contains(got, "\ntold: Bob Berg ") {
		t.Fatalf("printed %q", got)
	}
	if doc := sendDoc(t, f); doc["summary"] != "Work item 1 Export is yours now" {
		t.Fatalf("sent %q", doc["summary"])
	}
	// With --json the error says it.
	f.workItem(t, WorkItemOptions{Nobody: true}, "", "assign", "1")
	f.out.Reset()
	inv := f.inv(f.sessionEnv(), "", "assign", "1", "2")
	inv.JSON = true
	var e *protocol.Error
	if err := WorkItem(inv, WorkItemOptions{To: "bob@example.com"}); !errors.As(err, &e) || !strings.HasPrefix(e.Details["told"], "told: Bob Berg ") || f.out.Len() != 0 {
		t.Fatalf("err = %+v, printed %q", err, f.out.String())
	}
}
