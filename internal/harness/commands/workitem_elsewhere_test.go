package commands

import (
	"errors"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

const (
	mira     = "3a17a00000000007"
	miraItem = "00000000000000f1"
)

// fromTrello puts into the folder what a server writes for a card: Mira, who is
// known from there alone, and a work item of hers with three comments, of which
// one was changed there and one deleted.
func fromTrello(t *testing.T, folder string) {
	t.Helper()
	put := func(dir, name, doc string) {
		t.Helper()
		dir = filepath.Join(folder, filepath.FromSlash(dir))
		if err := os.MkdirAll(dir, 0o700); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(filepath.Join(dir, name), []byte(doc), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	put("people/"+mira, "000000001-1767225600000-00000001.json", `{"v":1,"item":"`+mira+`","seq":1,"at":"2026-01-01T00:00:00Z","person":{"name":"Mira Lund","elsewhere":[{"tool":"trello","id":"m1","name":"miralund"}],"not_here":true}}`)
	head := `{"v":1,"item":"` + miraItem + `","seq":`
	by := `,"by":"Mira Lund, on Trello","theirs":{"tool":"trello","by":"m1"`
	for i, rest := range []string{
		`"at":"2026-01-01T01:00:00Z"` + by + `},"set":{"number":41,"title":"The pass does not open","list":"doing","description":"No signal at the quay.","assignee":"Mira Lund","assignee_id":"` + mira + `","elsewhere":{"tool":"trello","id":"k41","number":41,"link":"https://trello.com/c/MadeUp","board":"Ferry app","list":"Next up","stands":"open","people":[{"id":"m1","name":"Mira Lund","person_id":"` + mira + `"},{"name":"Sam Okafor"}],"links":[{"name":"https://trello.com/c/Other/7-x","link":"https://trello.com/c/Other/7-x"},{"name":"Plan of the\u001b quays","link":"https://quays.example/plan"},{"link":"https://trello.com/c/MadeUp"},{"link":"javascript:alert(1)"}],"files":2,"comments_left":1,"added":{"title":"The pass does not open, told at length","ticks":[{"name":"What to try it on","items":[{"text":"An old Android","done":true},{"text":"A borrowed iPad"}]}],"due":"2027-01-05T17:00:00Z","complete":true}}}}`,
		`"at":"2026-01-01T02:00:00Z"` + by + `,"id":"c1"},"comment":"The first words."}`,
		`"at":"2026-01-01T03:00:00Z"` + by + `,"id":"c2"},"comment":"A phone number."}`,
		`"at":"2026-01-01T04:00:00Z"` + by + `,"id":"c1"},"comment":"The second words."}`,
		`"at":"2026-01-01T05:00:00Z"` + by + `,"id":"c2","deleted":true}}`,
	} {
		n := itoa(i + 1)
		put("items/"+miraItem, "00000000"+n+"-176722920000"+n+"-0000000"+n+".json", head+n+","+rest)
	}
}

// TestWorkItemFromElsewhere (work item 757): `show` says where a work item comes
// from, sets apart what only that tool has, and shows of a comment what it says
// there now.
func TestWorkItemFromElsewhere(t *testing.T) {
	t.Parallel()
	f, folder := withNotes(t)
	fromTrello(t, folder)
	show := f.workItem(t, WorkItemOptions{}, "", "show", "41")
	hasAll(
		t, show,
		"assigned: Mira Lund (from Trello, not on this board yet)\n",
		"from Trello: card 41 of the board Ferry app, in Next up there (https://trello.com/c/MadeUp)\n  also on it there: Sam Okafor\n  links to: https://trello.com/c/Other/7-x\n  links to: Plan of the quays (https://quays.example/plan)\n  links to: 41 \"The pass does not open\"\n  stayed there: 2 files\n  stayed there: 1 comment\n",
		"by Mira Lund, on Trello\n",
		"description:\n    No signal at the quay.\n\non Trello beside the description, and changed only there:\n    The whole title: The pass does not open, told at length\n\n    What to try it on\n    [x] An old Android\n    [ ] A borrowed iPad\n\n    Due on Trello: 2027-01-05. Marked complete there.\n",
		"  2026-01-01 02:00 UTC by Mira Lund, on Trello, changed on Trello 2026-01-01 04:00 UTC:\n    The second words.\n",
		"  2026-01-01 03:00 UTC by Mira Lund, on Trello, deleted on Trello 2026-01-01 05:00 UTC\n",
	)
	for _, never := range []string{"The first words.", "A phone number.", notConfirmed} {
		if strings.Contains(show, never) {
			t.Errorf("show has %q:\n%s", never, show)
		}
	}
	// Whoever writes the description anew leaves the rest as it is.
	f.workItem(t, WorkItemOptions{}, "The pass does not open\n\nWritten anew.\n", "edit", "41")
	hasAll(t, f.workItem(t, WorkItemOptions{}, "", "show", "41"), "    Written anew.\n\non Trello beside the description")
	// Once it is somebody else's here, who was on the card is worth knowing.
	f.workItem(t, WorkItemOptions{Nobody: true}, "", "assign", "41")
	hasAll(t, f.workItem(t, WorkItemOptions{}, "", "show", "41"), "  also on it there: Mira Lund, Sam Okafor\n")
}

// TestSomebodyNotHereYet (work item 757): work can be theirs and a comment can be
// for them; nothing is asked of them, nothing waits for them, and whoever has
// joined under their name is somebody else.
func TestSomebodyNotHereYet(t *testing.T) {
	t.Parallel()
	f, folder := withNotes(t)
	fromTrello(t, folder)
	f.workItem(t, WorkItemOptions{To: "Mira Lund"}, "", "assign", "1")
	if it := readBoard(t, folder).ByNumber(1)[0]; it.AssigneeID != mira {
		t.Errorf("1 is assigned to %q (%s)", it.Assignee, it.AssigneeID)
	}
	told := f.workItem(t, WorkItemOptions{For: ptrTo("Mira Lund")}, "Can you try it?", "comment", "1")
	hasAll(t, told, "for: Mira Lund", "they came with Trello and cannot read this board yet")
	board := readBoard(t, folder)
	notes := board.ByNumber(1)[0]
	if n := len(notes.NotesFor(workitem.Member{ID: mira})); n != 1 {
		t.Errorf("%d comments are for Mira", n)
	}
	if n := len(notes.NotesFor(workitem.Member{Label: "Mira Lund"})); n != 0 {
		t.Errorf("whoever joined under her name has %d comments of hers", n)
	}

	before := len(changeFiles(t, folder))
	refused := func(name string, err error) {
		t.Helper()
		var is *protocol.Error
		if !errors.As(err, &is) || is.Details["reason"] != ReasonNotHereYet || !strings.HasPrefix(is.Message, "Mira Lund came with Trello and cannot read this board yet") {
			t.Errorf("%s: %v", name, err)
		}
	}
	refused("waits", WorkItem(f.inv(f.sessionEnv(), "the numbers", "waits", "1"), WorkItemOptions{Each: []string{"Mira Lund"}}))
	refused("next", Decision(f.inv(f.sessionEnv(), "question: Which?\nanswer: Red\nnext: Mira Lund | the numbers\n", "record", "1"), DecisionOptions{GivenBy: "me"}))
	refused("ask", Decision(f.inv(f.sessionEnv(), "Which?"), DecisionOptions{To: "Mira Lund", Card: 1}))
	if after := len(changeFiles(t, folder)); after != before {
		t.Errorf("%d files were written", after-before)
	}
}
