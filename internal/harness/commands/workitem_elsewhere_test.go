package commands

import (
	"errors"
	"os"
	"path/filepath"
	"regexp"
	"strconv"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/harness/state"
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
		"from Trello: card 41 of the board Ferry app, in Next up there, marked complete there (https://trello.com/c/MadeUp)\n  also on it there: Sam Okafor\n  links to: https://trello.com/c/Other/7-x\n  links to: Plan of the quays (https://quays.example/plan)\n  links to: 41 \"The pass does not open\"\n  stayed there: 2 files\n  stayed there: 1 comment\n",
		"by Mira Lund, on Trello\n",
		"description:\n    No signal at the quay.\n\non Trello beside the description, and changed only there:\n    The whole title: The pass does not open, told at length\n\n    What to try it on\n    [x] An old Android\n    [ ] A borrowed iPad\n\n    Due on Trello: 2027-01-05. Marked complete there.\n",
		"  2026-01-01 02:00 UTC by Mira Lund, on Trello, changed on Trello 2026-01-01 04:00 UTC:\n    The second words.\n",
		"  2026-01-01 03:00 UTC by Mira Lund, on Trello, deleted on Trello 2026-01-01 05:00 UTC\n",
	)
	// Whoever looks for work reads that this seems to be done, and in the list
	// for finished work nobody needs to.
	hasAll(t, f.workItem(t, WorkItemOptions{}, "", "list"), "  ↳ complete on Trello\n")
	inv := f.inv(f.sessionEnv(), "", "list")
	inv.JSON = true
	f.out.Reset()
	if err := WorkItem(inv, WorkItemOptions{}); err != nil || !strings.Contains(f.out.String(), `"complete_on":"trello"`) {
		t.Errorf("list --json: %v\n%s", err, f.out.String())
	}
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

// TestWorkFromAToolWithKeys (work item 832): a work item has the whole key that
// people call it by there and that tool's fields as lines, and a release says
// which version or which epic it is, and that it was taken back there.
func TestWorkFromAToolWithKeys(t *testing.T) {
	t.Parallel()
	f, folder := withNotes(t)
	project, epic, second := "00000000000000d1", "00000000000000f2", "00000000000000f3"
	n := 0
	put := func(place, id string, seq int, rest string) {
		t.Helper()
		n++
		dir := filepath.Join(folder, place, id)
		if err := os.MkdirAll(dir, 0o700); err != nil {
			t.Fatal(err)
		}
		at := "-17672256000" + itoa(10+n) + "-000000" + itoa(10+n) + ".json"
		doc := `{"v":1,"item":"` + id + `","seq":` + itoa(seq) + `,"at":"2026-01-01T00:` + itoa(10+n) + `:00Z","by":"Mira Lund, on Jira","theirs":{"tool":"jira","by":"m1"},` + rest + `}`
		if err := os.WriteFile(filepath.Join(dir, "00000000"+itoa(seq)+at), []byte(doc), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	put("projects", project, 1, `"project":{"name":"Ferry app"}`)
	put("releases", epic, 1, `"release":{"project":"`+project+`","name":"The winter timetable","elsewhere":{"tool":"jira","id":"10015","is":"epic","key":"FERRY-15","name":"The winter timetable, in all four languages","link":"https://ferry.example.com/browse/FERRY-15"}}`)
	put("items", miraItem, 1, `"set":{"number":41,"title":"The pass does not open","list":"doing","project":"`+project+`","releases":{"add":["`+epic+`"]},"elsewhere":{"tool":"jira","id":"10041","number":41,"key":"FERRY-41","link":"https://ferry.example.com/browse/FERRY-41","board":"Ferry app","list":"In Progress","stands":"open","added":{"lines":[{"name":"Priority","text":"High"},{"name":"Linked","text":"blocks","key":"FERRY-42"},{"name":"Linked","text":"relates to","key":"HARBOUR-112","link":"https://ferry.example.com/browse/HARBOUR-112"}]}}}`)
	put("items", second, 1, `"set":{"number":42,"title":"The timetable aloud","list":"todo","elsewhere":{"tool":"jira","id":"10042","number":42,"key":"FERRY-42","board":"Ferry app","list":"Done","stands":"done","added":{"lines":[{"name":"Resolution","text":"Won't Do"}]}}}`)
	hasAll(
		t, f.workItem(t, WorkItemOptions{}, "", "show", "41"),
		"from Jira: FERRY-41 of Ferry app, in In Progress there (https://ferry.example.com/browse/FERRY-41)\n",
		"Priority: High\n    Linked: blocks FERRY-42 \"The timetable aloud\" (42 here)\n    Linked: relates to HARBOUR-112 (https://ferry.example.com/browse/HARBOUR-112)\n",
	)
	hasAll(t, f.workItem(t, WorkItemOptions{}, "", "show", "42"), "from Jira: FERRY-42 of Ferry app", "done there", `done there, as "Won't Do"`)
	hasAll(t, f.say(t, Release, ProjectOptions{}, "", "show", "Ferry app", "The winter timetable"), `from Jira: the epic FERRY-15 "The winter timetable, in all four languages" (https://ferry.example.com/browse/FERRY-15)`+"\n")
	gone := func(seq int, rest string) string {
		t.Helper()
		put("items", second, seq, `"set":{"elsewhere":{"tool":"jira","id":"10042","number":42,"key":"FERRY-42","link":"https://ferry.example.com/browse/FERRY-42","board":"Ferry app","list":"Done",`+rest+`,"added":{"lines":[{"name":"Resolution","text":"Won't Do"}]}}}`)
		return f.workItem(t, WorkItemOptions{}, "", "show", "42")
	}
	hasAll(t, gone(2, `"stands":"deleted","gone":"for some"`), "FERRY-42 of Ferry app, shown only to some people there, followed no more (https://ferry.example.com/browse/FERRY-42)\n", "is shown only to some people in Jira\n")
	hasAll(t, gone(3, `"stands":"deleted","gone":"unreadable"`), "FERRY-42 of Ferry app, cannot be read there any more\n", "cannot be read in Jira any more\n")
	hasAll(t, gone(4, `"stands":"open"`), "FERRY-42 of Ferry app, in Done there, as \"Won't Do\" (https://ferry.example.com/browse/FERRY-42)\n", "comes from Jira again\n")
	// What is dropped here is done nowhere, also where Jira does not say why.
	put("items", second, 5, `"set":{"state":"dropped","elsewhere":{"tool":"jira","id":"10042","number":42,"key":"FERRY-42","board":"Ferry app","list":"Done","stands":"done"}}`)
	hasAll(t, f.workItem(t, WorkItemOptions{}, "", "show", "42"), "from Jira: FERRY-42 of Ferry app, finished there\n")
	put("releases", epic, 2, `"release":{"published":"2026-01-01"}`)
	put("releases", epic, 3, `"release":{"published":""}`)
	hasAll(t, f.say(t, Project, ProjectOptions{Since: ptrTo("2026-01-01")}, "", "show", "Ferry app"), "The winter timetable is not out after all")
	// Another space counts from 1 too, so its work has the same number there and another one here.
	const third = "00000000000000f4"
	put("items", third, 1, `"set":{"number":10041,"title":"The quay has no light","list":"todo","elsewhere":{"tool":"jira","id":"20041","number":41,"key":"QUAY-41","board_id":"10003","board":"Quay app","list":"To Do","stands":"open"}}`)
	hasAll(t, f.workItem(t, WorkItemOptions{}, "", "show", "41"), `QUAY-41 in Jira: "The quay has no light" is 10041 here; 41 is "The pass does not open"`+"\n")
	hasAll(t, f.workItem(t, WorkItemOptions{}, "", "show", "10041"), "from Jira: QUAY-41 of Quay app")

	// It is moved to another space there: a link that names the key from before finds it still, and one to a space that nobody follows says that.
	moved := `"set":{"elsewhere":{"tool":"jira","id":"10042","number":7,"key":"PIER-7","board_id":"10002","board":"Pier desk","list":"To Do","stands":`
	put("items", second, 6, moved+`"open"}}`)
	hasAll(t, f.workItem(t, WorkItemOptions{}, "", "show", "42"), "from Jira: PIER-7 of Pier desk", "moved to the space Pier desk in Jira; is PIER-7 in Jira now")
	hasAll(t, f.workItem(t, WorkItemOptions{}, "", "show", "41"), "FERRY-42")
	put("items", second, 7, moved+`"moved"}}`)
	hasAll(t, f.workItem(t, WorkItemOptions{}, "", "show", "42"), "PIER-7 of Pier desk, moved there to a space that is not followed", "moved to a space that is not followed in Jira")
	put("items", second, 8, moved+`"open"}}`)
	namedByKey(t, f, folder)
}

// askedByKey (work item 933): a question is put to a person on the work item
// that a key names, and the ask keeps that one's number.
func (f *fixture) askedByKey(t *testing.T, folder, was string) {
	t.Helper()
	shared := f.withStateFolder(t)
	m := f.byPID()
	m.SyncAdapter, m.SyncRoot, m.LabelOption = "syncthing", filepath.Join(f.dirs.Root, "checkout"), "alice@example.com"
	m.StateFolder, m.BoardFolder = shared, folder
	f.writeMap(t, m)
	f.rec.on("session list", okAnswer(rosterWith(false, false)))
	for key, number := range map[string]int{"QUAY-41": 10041, "ferry-42": 42} {
		out := f.decision(t, DecisionOptions{To: "dana@example.com", CardKey: key}, "Is the lamp to be mended?\n")
		id := regexp.MustCompile(`recorded: decision (\S+)`).FindStringSubmatch(out)
		if len(id) != 2 {
			t.Fatalf("the ask on %s prints\n%s", key, out)
		}
		if d, err := state.ReadDecision(shared, id[1]); err != nil || d.Card != number {
			t.Errorf("the ask on %s keeps %+v (%v)", key, d, err)
		}
		hasAll(t, out, "on the board: "+itoa(number)+" ")
		if strings.Contains(out, was) != (key == "ferry-42") {
			t.Errorf("the ask on %s prints\n%s", key, out)
		}
	}
	for key, reason := range map[string]string{"QUAY-99": ReasonNoSuchWorkItem, "lamp": ReasonNotANumber} {
		if err := Decision(f.inv(f.sessionEnv(), "Is it?\n"), DecisionOptions{To: "dana@example.com", CardKey: key}); err == nil || !isReason(err, reason) {
			t.Errorf("an ask on %s is refused with %v", key, err)
		}
	}
}

// namedByKey (work item 933): a session names work by its key in Jira, in
// either case, or by one that it had before it was moved there.
func namedByKey(t *testing.T, f *fixture, folder string) {
	t.Helper()
	do := func(stdin string, args ...string) string {
		t.Helper()
		return f.workItem(t, WorkItemOptions{}, stdin, args...)
	}
	list := do("", "list")
	hasAll(t, list, "LIST", "NUMBER  KEY", "10041   QUAY-41", "41      FERRY-41", "1       -  ")
	if got, want := do("", "show", "QUAY-41"), do("", "show", "10041"); got != want {
		t.Errorf("show QUAY-41 prints\n%s\nand show 10041\n%s", got, want)
	}
	hasAll(t, do("", "show", "quay-41"), "from Jira: QUAY-41 of Quay app")
	const was = `was FERRY-42: "The timetable aloud" is PIER-7 in Jira now, and 42 here` + "\n"
	if said := do("", "show", "FERRY-42"); !strings.HasPrefix(said, was) || !strings.Contains(said, "was FERRY-42 in Jira before\n") {
		t.Errorf("show of an old key prints\n%s", said)
	}
	if said := do("", "show", "PIER-7"); strings.HasPrefix(said, "was ") {
		t.Errorf("show of the key that it has prints\n%s", said)
	}
	hasAll(t, do("It is the old lamp.", "comment", "QUAY-41"), "10041")
	// The other commands that take a work item's number take its key as well.
	hasAll(t, f.decision(t, DecisionOptions{}, "", "list", "quay-41"), "10041")
	hasAll(t, f.roadmap(t, RoadmapOptions{}, "A quay at night", "add"), "10042")
	hasAll(t, f.roadmap(t, RoadmapOptions{}, "", "put", "QUAY-41", "10042"), "10041", "10042")
	hasAll(t, do("", "move", "QUAY-41", "doing"), `moved: 10041 "The quay has no light" to Doing`)
	hasAll(t, do("", "waits", "QUAY-41", "FERRY-42", "FERRY-41"), "42", "41")
	hasAll(t, do("", "place", "QUAY-41", "before", "FERRY-41"), "directly before FERRY-41 in Doing")
	// Every command says the key of now, wherever the old one was named.
	if said := do("", "waits", "41", "FERRY-42"); !strings.Contains(said, was) {
		t.Errorf("waits on an old key prints\n%s", said)
	}
	if said := f.roadmap(t, RoadmapOptions{}, "", "put", "FERRY-42", "10042"); !strings.HasPrefix(said, was) {
		t.Errorf("roadmap put with an old key prints\n%s", said)
	}
	hasAll(t, f.decision(t, DecisionOptions{BySession: true}, "question: Which lamp?\nchosen: The new one\nnext: FERRY-42\n", "record", "QUAY-41"), was)
	// A key that is not here reads like a number that is not, whatever its space.
	for _, key := range []string{"QUAY-99", "TIDE-4"} {
		for _, args := range [][]string{{"list", key}, {"record", key}} {
			err := Decision(f.inv(f.sessionEnv(), "question: Which?\nchosen: This\n", args...), DecisionOptions{BySession: args[0] == "record"})
			if err == nil || !isReason(err, ReasonNoSuchWorkItem) || !strings.Contains(err.Error(), "the board has no work item "+key+": ") {
				t.Errorf("%v is refused with %v", args, err)
			}
		}
	}
	f.askedByKey(t, folder, was)
	hasAll(t, f.workItem(t, WorkItemOptions{Mine: true}, "", "assign", "QUAY-41", "PIER-7"), "10041", "42")
	hasAll(t, do("", "close", "QUAY-41", "done"), "10041")
	hasAll(t, f.workItem(t, WorkItemOptions{Closed: true}, "", "list"), "NUMBER  KEY", "ENDED", "QUAY-41")

	if got, want := andOf([]string{"FERRY-42", "QUAY-3", "PIER-9"}), "FERRY-42, QUAY-3 and PIER-9"; got != want {
		t.Errorf("several old keys read %q, not %q", got, want)
	}
	// Neither a list nor a tag is taken for a key, and a key is no number.
	for word, isKey := range map[string]bool{"QUAY-41": true, "q-1": true, "A_B2-7": true, "QUAY-0": false, "QUAY-": false, "-41": false, "4-1": false, "41": false, "#41": false} {
		if ref, err := workItemNamed(word); (err == nil && ref.key != "") != isKey {
			t.Errorf("%q is read as %+v, %v", word, ref, err)
		}
	}

	// One that no work here has is refused as a number is, and nothing says whether Jira has it.
	refused := func(word string) string {
		t.Helper()
		err := WorkItem(f.inv(f.sessionEnv(), "", "show", word), WorkItemOptions{})
		var said *protocol.Error
		if !errors.As(err, &said) || said.Code != protocol.CodeNotFound || said.Details["reason"] != ReasonNoSuchWorkItem {
			t.Fatalf("show %s is refused with %v", word, err)
		}
		return strings.ReplaceAll(said.Message, word, "<it>")
	}
	if key, number := refused("QUAY-999"), refused("999"); key != number {
		t.Errorf("a key is refused with %q, and a number with %q", key, number)
	}
}

// TestWorkItemNumberedThere (work item 779): a card whose number work here has is
// said where that number is named, and a number that the server gave names nobody.
func TestWorkItemNumberedThere(t *testing.T) {
	t.Parallel()
	f, folder := withNotes(t)
	fromTrello(t, folder)
	says := func(n int, rest string) {
		t.Helper()
		doc := `{"v":1,"item":"` + miraItem + `","seq":` + itoa(n) + `,"at":"2026-01-02T0` + itoa(n) + `:00:00Z",` + rest + `}`
		name := "00000000" + itoa(n) + "-176731200000" + itoa(n) + "-0000000" + itoa(n) + ".json"
		if err := os.WriteFile(filepath.Join(folder, "items", miraItem, name), []byte(doc), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	says(6, `"set":{"number":10003}`)
	show := f.workItem(t, WorkItemOptions{}, "", "show", "10003")
	hasAll(t, show, "  2026-01-02 06:00 UTC Brigade renumbered from 41, a number for cards on Trello, to 10003\n")
	is := func(err error, want string) {
		t.Helper()
		var said *protocol.Error
		if !errors.As(err, &said) || said.Code != protocol.CodeNotFound || !strings.Contains(said.Message, want) {
			t.Errorf("refused with %v, not %q", err, want)
		}
	}
	// One that it had is said once, though its card has that one too.
	is(WorkItem(f.inv(f.sessionEnv(), "", "show", "41"), WorkItemOptions{}), `now: "The pass does not open" had that number and is 10003 (`)

	says(7, `"theirs":{"tool":"trello","old":true},"set":{"elsewhere":{"tool":"trello","id":"k41","number":1}}`)
	holder := readBoard(t, folder).ByNumber(1)[0].Title
	line := `card 1 on Trello: "The pass does not open" is 10003 here; 1 is ` + strconv.Quote(holder) + "\n"
	if got := f.workItem(t, WorkItemOptions{}, "", "show", "1"); !strings.HasPrefix(got, line+"work item 1: ") {
		t.Errorf("show 1 =\n%s\nwant it to begin\n%s", got, line)
	}
	says(8, `"theirs":{"tool":"trello","old":true},"set":{"elsewhere":{"tool":"trello","id":"k41","number":77}}`)
	is(WorkItem(f.inv(f.sessionEnv(), "", "show", "77"), WorkItemOptions{}), `now: "The pass does not open" is card 77 on Trello and 10003 here (`)
	says(9, `"theirs":{"tool":"trello","old":true},"set":{"number":77}`)
	hasAll(t, f.workItem(t, WorkItemOptions{}, "", "show", "77"), "Brigade renumbered from 10003 to its card's number on Trello, 77\n")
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

// TestTwoOfOneNameElsewhere (work item 813): two people of another tool have
// one name there, and each is shown with their username behind it. The name
// that `brigade board people` prints means that one, and the name alone means
// neither and is written nowhere.
func TestTwoOfOneNameElsewhere(t *testing.T) {
	t.Parallel()
	f, folder := withNotes(t)
	const kim, sam = "00000000000000c1", "00000000000000c2"
	person := func(id, name, username, more string) {
		t.Helper()
		dir := filepath.Join(folder, "people", id)
		if err := os.MkdirAll(dir, 0o700); err != nil {
			t.Fatal(err)
		}
		doc := `{"v":1,"item":"` + id + `","seq":1,"at":"2026-01-01T00:00:00Z","person":{"name":"` + name + `","elsewhere":[{"tool":"trello","id":"` + username + `","name":"` + username + `","shown":"Kim Ortiz"}]` + more + `}}`
		if err := os.WriteFile(filepath.Join(dir, "000000001-1767225600000-00000001.json"), []byte(doc), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	person(kim, "Kim Ortiz (kim-ortiz)", "kim-ortiz", `,"not_here":true`)
	person(sam, "Kim Ortiz (sam.okafor)", "sam.okafor", `,"not_here":true`)

	for name, id := range map[string]string{"Kim Ortiz (kim-ortiz)": kim, "kim ortiz (sam.okafor)": sam} {
		f.workItem(t, WorkItemOptions{To: name}, "", "assign", "1")
		if it := readBoard(t, folder).ByNumber(1)[0]; it.AssigneeID != id {
			t.Errorf("--to %q gives it to %q (%s)", name, it.Assignee, it.AssigneeID)
		}
		f.workItem(t, WorkItemOptions{To: name}, "", "list")
	}

	before := len(changeFiles(t, folder))
	for what, run := range map[string]func() error{
		"assign": func() error {
			return WorkItem(f.inv(f.sessionEnv(), "", "assign", "1"), WorkItemOptions{To: "Kim Ortiz"})
		},
		"several": func() error {
			return WorkItem(f.inv(f.sessionEnv(), "", "assign", "1", "2"), WorkItemOptions{To: "KIM ortiz"})
		},
		"add": func() error {
			return WorkItem(f.inv(f.sessionEnv(), "One more\n", "add"), WorkItemOptions{To: "Kim Ortiz"})
		},
		"list": func() error { return WorkItem(f.inv(f.sessionEnv(), "", "list"), WorkItemOptions{To: "Kim Ortiz"}) },
		"comment": func() error {
			return WorkItem(f.inv(f.sessionEnv(), "Can you?", "comment", "1"), WorkItemOptions{For: ptrTo("Kim Ortiz")})
		},
		"waits": func() error {
			return WorkItem(f.inv(f.sessionEnv(), "the numbers", "waits", "1"), WorkItemOptions{Each: []string{"Kim Ortiz"}})
		},
		"a question": func() error {
			return Decision(f.inv(f.sessionEnv(), "Which?"), DecisionOptions{To: "Kim Ortiz", Card: 1})
		},
		"whose word a decision is": func() error {
			return Decision(f.inv(f.sessionEnv(), "question: Which?\noption: North\nanswer: North\nnext: nothing\n", "record", "1"), DecisionOptions{GivenBy: "Kim Ortiz"})
		},
		"what a decision waits for": func() error {
			return Decision(f.inv(f.sessionEnv(), "question: Which?\noption: North\nanswer: North\nnext: Kim Ortiz | the papers\n", "record", "1"), DecisionOptions{BySession: true})
		},
	} {
		var is *protocol.Error
		if err := run(); !errors.As(err, &is) || is.Details["reason"] != ReasonManyMembers ||
			!strings.Contains(is.Message, `2 people have that name on Trello. Name the one you mean: "Kim Ortiz (kim-ortiz)" or "Kim Ortiz (sam.okafor)". Nothing was changed`) {
			t.Errorf("%s: %v", what, err)
		}
	}
	if after := len(changeFiles(t, folder)); after != before {
		t.Errorf("%d files were written", after-before)
	}

	// What has the name alone, from before, is listed under it.
	put := filepath.Join(folder, "items", miraItem)
	if err := os.MkdirAll(put, 0o700); err != nil {
		t.Fatal(err)
	}
	doc := `{"v":1,"item":"` + miraItem + `","seq":1,"at":"2026-01-01T00:00:00Z","by":"dana","set":{"number":77,"title":"From before","list":"todo","assignee":"Kim Ortiz"}}`
	if err := os.WriteFile(filepath.Join(put, "000000001-1767225600000-00000001.json"), []byte(doc), 0o600); err != nil {
		t.Fatal(err)
	}
	hasAll(t, f.workItem(t, WorkItemOptions{To: "Kim Ortiz"}, "", "list"), "From before")

	// One of the two is somebody of the team, who has the name alone here.
	person(kim, "Kim Ortiz", "kim-ortiz", "")
	f.workItem(t, WorkItemOptions{To: "Kim Ortiz"}, "", "assign", "1")
	if it := readBoard(t, folder).ByNumber(1)[0]; it.AssigneeID != kim {
		t.Errorf("the name of somebody of the team gives it to %q (%s)", it.Assignee, it.AssigneeID)
	}
	// They go by another name here: the one with the name behind is not taken in their place.
	person(kim, "Kim from the quay", "kim-ortiz", "")
	var is *protocol.Error
	err := WorkItem(f.inv(f.sessionEnv(), "", "assign", "1"), WorkItemOptions{To: "Kim Ortiz"})
	if !errors.As(err, &is) || !strings.Contains(is.Message, `"Kim from the quay" or "Kim Ortiz (sam.okafor)"`) {
		t.Errorf("one of them goes by another name here: %v", err)
	}
}

// TestTheNameOfSomebodyWhoWaits (work item 813): one person of another tool
// has the tool behind the name, because a colleague joined under it and waits
// for the owner. The board has nobody for that one, and the name means them.
func TestTheNameOfSomebodyWhoWaits(t *testing.T) {
	t.Parallel()
	f, folder := withNotes(t)
	dir := filepath.Join(folder, "people", mira)
	if err := os.MkdirAll(dir, 0o700); err != nil {
		t.Fatal(err)
	}
	doc := `{"v":1,"item":"` + mira + `","seq":1,"at":"2026-01-01T00:00:00Z","person":{"name":"Mira Lund (Trello)","elsewhere":[{"tool":"trello","id":"m1","name":"miralund","shown":"Mira Lund"}],"not_here":true}}`
	if err := os.WriteFile(filepath.Join(dir, "000000001-1767225600000-00000001.json"), []byte(doc), 0o600); err != nil {
		t.Fatal(err)
	}
	f.workItem(t, WorkItemOptions{To: "Mira Lund"}, "", "list")
	f.workItem(t, WorkItemOptions{To: "Mira Lund"}, "", "assign", "1")
	if it := readBoard(t, folder).ByNumber(1)[0]; it.Assignee != "Mira Lund" || it.AssigneeID != "" {
		t.Errorf("it is given to %q (%s)", it.Assignee, it.AssigneeID)
	}
	for _, question := range []string{"Which?", "When?"} {
		if err := Decision(f.inv(f.sessionEnv(), question), DecisionOptions{To: "Mira Lund", Card: 1}); err != nil {
			t.Errorf("they can be asked: %v", err)
		}
	}

	// Two on Trello have the name afterwards. The questions were put to the
	// one who waits, and their answers are written down.
	for id, username := range map[string]string{mira: "miralund", "00000000000000c2": "mira.lund"} {
		dir := filepath.Join(folder, "people", id)
		if err := os.MkdirAll(dir, 0o700); err != nil {
			t.Fatal(err)
		}
		doc := `{"v":1,"item":"` + id + `","seq":2,"at":"2026-01-02T00:00:00Z","person":{"name":"Mira Lund (` + username + `)","elsewhere":[{"tool":"trello","id":"` + username + `","name":"` + username + `","shown":"Mira Lund"}],"not_here":true}}`
		if err := os.WriteFile(filepath.Join(dir, "000000002-1767312000000-00000002.json"), []byte(doc), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	asked := workitem.Decisions(readBoard(t, folder).ByNumber(1)[0].Comments)
	if len(asked) != 2 {
		t.Fatalf("%d questions on the board", len(asked))
	}
	says := func(form string, args ...string) error {
		return Decision(f.inv(f.sessionEnv(), form, args...), DecisionOptions{GivenBy: "Mira Lund"})
	}
	if err := says("question: And then?\nanswer: North\nnext: nothing\n", "record", "1"); err == nil {
		t.Error("a decision that nobody was asked for is given to neither")
	}
	if err := says("answer: North\nnext: nothing\n", "answer", "1", asked[0].Version); err != nil {
		t.Errorf("their answer is written down: %v", err)
	}
	// So is one with which the session closes what it asked.
	hasAll(t, f.decision(t, DecisionOptions{Close: asked[1].Ask, GivenBy: "Mira Lund"}, "Noon\n"), "answered on 1 as ")
}
