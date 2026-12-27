package commands

import (
	"errors"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// stoodStep is one command on a test's board and what it prints.
type stoodStep struct {
	opts  WorkItemOptions
	stdin string
	args  string
	want  string
}

func (f *fixture) steps(t *testing.T, steps []stoodStep) {
	t.Helper()
	for _, s := range steps {
		if got := f.workItem(t, s.opts, s.stdin, strings.Fields(s.args)...); got != s.want {
			t.Fatalf("work-item %s =\n%s\nwant\n%s", s.args, got, s.want)
		}
	}
}

// A work item ends done or dropped, or is put off, and every line that a
// change prints says how it stands afterwards.
func TestWorkItemEndsAndIsPutOff(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	for _, title := range []string{"One", "Two", "Three"} {
		f.workItem(t, WorkItemOptions{}, title, "add")
	}
	f.steps(t, []stoodStep{
		{args: "close 1 dropped", want: "dropped: 1 \"One\"\n"},
		{args: "close 1 dropped", want: "unchanged: 1 \"One\" is already dropped\n"},
		{args: "close 1 DONE", want: "done: 1 \"One\"\n"},
		{args: "move 1 doing", want: "moved: 1 \"One\" to Doing\n1 stays done: brigade work-item reopen 1 opens it again\n"},
		{args: "later 2", want: "put off: 2 \"Two\"\n"},
		{args: "later 2", want: "unchanged: 2 \"Two\" is already put off\n"},
		{args: "reopen 2", want: "reopened: 2 \"Two\" in Todo\n"},
		{args: "later 2", want: "put off: 2 \"Two\"\n"},
		{args: "move 3 done", want: "moved: 3 \"Three\" to Done\n"},
		{args: "close 3 done", want: "done: 3 \"Three\"\n"},
		{args: "reopen 3", want: "reopened: 3 \"Three\" in Done\n3 still stands as done, as Done is the list for finished work: brigade work-item move 3 <list> takes it out\n"},
		{
			args: "list", want: "LIST  NUMBER  TITLE  ASSIGNED  TAGS\n" +
				"Done  3       Three  -         -\n" +
				"open by list: Todo (0), Doing (0), Done (1); later: 1 (--later shows them)\n",
		},
	})
	if got := f.workItem(t, WorkItemOptions{Later: true}, "", "list"); !strings.Contains(got, "Todo  2       Two") || strings.Contains(got, "Three") {
		t.Errorf("list --later =\n%s", got)
	}
	// A move takes up what was put off, in one change.
	before := len(readBoard(t, folder).ByNumber(2)[0].History)
	f.steps(t, []stoodStep{{args: "move 2 todo", want: "moved: 2 \"Two\" to Todo, and no longer put off\n"}})
	two := readBoard(t, folder).ByNumber(2)[0]
	if two.State != workitem.StateOpen || len(two.History) != before+1 {
		t.Errorf("after the move: %+v", two)
	}
	// What is said of the end is its comment, in the same change.
	f.workItem(t, WorkItemOptions{Comment: true}, "Nobody asked for it since spring.", "close", "2", "dropped")
	two = readBoard(t, folder).ByNumber(2)[0]
	if last := two.History[len(two.History)-1]; two.State != workitem.StateDropped || len(two.Comments) != 1 || len(two.History) != before+2 ||
		!strings.Contains(last.What, "ended: dropped") {
		t.Errorf("after the end with a comment: %+v", two)
	}
}

// A roadmap item that is put off takes its open work items with it, and the
// ones in progress stay.
func TestARoadmapItemIsPutOffWithItsWork(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	for _, title := range []string{"One", "Two", "Three", "Four"} {
		f.workItem(t, WorkItemOptions{}, title, "add")
	}
	f.roadmap(t, RoadmapOptions{}, "Goal", "add")
	for _, n := range []string{"1", "2", "3"} {
		f.roadmap(t, RoadmapOptions{}, "", "put", n, "5")
	}
	f.workItem(t, WorkItemOptions{}, "", "move", "1", "doing")
	f.steps(t, []stoodStep{
		{args: "later 5", want: "put off: 5 \"Goal\"\nput off with it: 2, 3\nin progress, and still on the lists: 1\n"},
		{args: "move 2 doing", want: "moved: 2 \"Two\" to Doing\nroadmap item 5 is put off, and 2 is taken up alone: brigade work-item reopen 5 takes up the rest\n"},
		{args: "move 2 todo", want: "moved: 2 \"Two\" to Todo\n2 stands as put off with roadmap item 5: brigade work-item reopen 5 takes that up, and a list for work in progress takes up 2 alone\n"},
	})
	if got := f.roadmap(t, RoadmapOptions{}, "", "put", "4", "5"); !strings.Contains(got, "put off") {
		t.Errorf("put under one that is put off = %q", got)
	}
	// It is in the later part, with what of it is in progress still.
	if got := f.roadmap(t, RoadmapOptions{}, ""); !strings.Contains(got, "\nlater, put off and not dropped:\n  1. 5 \"Goal\": 0 done, 3 later, 1 on the lists\n       NUMBER  LIST   ASSIGNED  TITLE\n       1       Doing  -         One\n") {
		t.Errorf("the roadmap =\n%s", got)
	}
	f.workItem(t, WorkItemOptions{}, "", "move", "1", "todo")
	if got := f.roadmap(t, RoadmapOptions{}, ""); !strings.Contains(got, "\nlater, put off and not dropped:\n  1. 5 \"Goal\": 0 done, 4 later, 0 on the lists\nunder no") {
		t.Errorf("the roadmap with nothing in progress =\n%s", got)
	}
	for _, n := range []int{2, 3, 4} {
		if it := readBoard(t, folder).ByNumber(n)[0]; it.State != workitem.StateOpen {
			t.Errorf("%d was written as %q: it is put off by reading alone", n, it.State)
		}
	}
	f.steps(t, []stoodStep{
		{args: "reopen 5", want: "reopened: 5 \"Goal\", which is on the roadmap\nback on the lists with it: 1, 2, 3, 4\n"},
		{args: "close 1 done", want: "done: 1 \"One\"\n"},
		{args: "close 2 done", want: "done: 2 \"Two\"\n"},
		{args: "close 3 dropped", want: "dropped: 3 \"Three\"\n"},
		{args: "later 4", want: "put off: 4 \"Four\"\nnothing under 5 is left on the lists: has it ended? brigade work-item close 5 done | dropped, or later 5\n"},
		{args: "reopen 4", want: "reopened: 4 \"Four\" in Todo\n"},
		{args: "close 5 done", want: "done: 5 \"Goal\"\non the lists, and under no roadmap item now: 4\n"},
	})
}

// A wait is entered as data, is over when what it is on is done, and asks a
// person when that was dropped.
func TestWorkItemWaits(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	for _, title := range []string{"One", "Two", "Three", "Four"} {
		f.workItem(t, WorkItemOptions{}, title, "add")
	}
	bob := WorkItemOptions{To: "bob@example.com"}
	f.steps(t, []stoodStep{
		{args: "waits 1 2 #3 2", want: "waits: 1 \"One\" waits on 2; 3\n"},
		{args: "waits 1 2 3", want: "unchanged: 1 \"One\" waits on 2; 3\n"},
		{opts: bob, stdin: "a yes to the design\n", args: "waits 1 2 3", want: "waits: 1 \"One\" waits on 2; 3; bob@example.com for: a yes to the design\nnobody was told: the roster could not be read (internal)\n"},
		{args: "close 2 done", want: "done: 2 \"Two\"\n1 waited on 2 and waits on 3; bob@example.com for: a yes to the design still\n"},
		{args: "later 3", want: "put off: 3 \"Three\"\n1 waits on 3, which was put off\n"},
		{args: "reopen 3", want: "reopened: 3 \"Three\" in Todo\n"},
		{args: "close 3 dropped", want: "dropped: 3 \"Three\"\n1 waited on 3: ask whether it is still needed (brigade work-item waits 1 none, or what it waits on in its place)\n"},
		{args: "reopen 3", want: "reopened: 3 \"Three\" in Todo\n1 waits on 3 again\n"},
		{args: "close 3 dropped", want: "dropped: 3 \"Three\"\n1 waited on 3: ask whether it is still needed (brigade work-item waits 1 none, or what it waits on in its place)\n"},
	})
	if got := f.workItem(t, WorkItemOptions{Waiting: true}, "", "list"); !strings.Contains(got, "waits on bob@example.com for: a yes to the design; waited on 3, which was dropped: is it still needed?") || strings.Contains(got, "Four") {
		t.Errorf("list --waiting =\n%s", got)
	}
	f.steps(t, []stoodStep{
		{args: "waits 1 none", want: "waits: 1 \"One\" waits on nothing\nno longer waited on: 2, 3, bob@example.com\n"},
		{args: "waits 1 none", want: "unchanged: 1 \"One\" waits on nothing\n"},
		{args: "waits 1 4", want: "waits: 1 \"One\" waits on 4\n"},
		{args: "move 4 done", want: "moved: 4 \"Four\" to Done\n1 waited on 4 and waits on nothing now\n"},
	})
	if it := readBoard(t, folder).ByNumber(1)[0]; len(it.WaitsOn) != 1 {
		t.Errorf("the wait that is over was written away: %+v", it.WaitsOn)
	}
	f.workItem(t, WorkItemOptions{}, "", "waits", "1", "2")
	f.workItem(t, WorkItemOptions{}, "", "reopen", "2")
	err := WorkItem(f.inv(f.sessionEnv(), "", "waits", "2", "1"), WorkItemOptions{})
	var perr *protocol.Error
	if !errors.As(err, &perr) || perr.Details["reason"] != ReasonWaitsOnItself || !strings.Contains(perr.Message, "1 waits on 2 already, directly or through others, or would once") {
		t.Errorf("a circle: %v", err)
	}
}

// Several members, a finished item's own waits, and a circle through an item
// that ended: what the review of work item 609 found.
func TestWorkItemWaitsOnSeveralMembersAndNotOnceDone(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	f.withBoard(t)
	for _, title := range []string{"One", "Two", "Three", "Four"} {
		f.workItem(t, WorkItemOptions{}, title, "add")
	}
	both := WorkItemOptions{To: "eve@example.com", Each: []string{"bob@example.com", "eve@example.com"}}
	f.steps(t, []stoodStep{
		{opts: both, stdin: "a yes\n\na picture\n", args: "waits 1 2", want: "waits: 1 \"One\" waits on 2; bob@example.com for: a yes; eve@example.com for: a picture\nnot told: bob@example.com: the roster could not be read (internal)\nnot told: eve@example.com: the roster could not be read (internal)\n"},
		{opts: both, stdin: "a yes\na picture\n", args: "waits 1 2", want: "unchanged: 1 \"One\" waits on 2; bob@example.com for: a yes; eve@example.com for: a picture\n"},
	})
	refused := func(opts WorkItemOptions, stdin, reason string, args ...string) {
		t.Helper()
		var perr *protocol.Error
		if err := WorkItem(f.inv(f.sessionEnv(), stdin, args...), opts); !errors.As(err, &perr) || perr.Details["reason"] != reason {
			t.Errorf("%v: %v, want %s", args, err, reason)
		}
	}
	refused(both, "a yes for both\n", ReasonWordsNeeded, "waits", "1")
	refused(both, "", ReasonOneAssignee, "assign", "1")
	refused(both, "", ReasonOneAssignee, "list")

	// In the list for finished work it waits on nothing, and does again once
	// it is taken out.
	waiting := func() string { return f.workItem(t, WorkItemOptions{Waiting: true}, "", "list") }
	f.workItem(t, WorkItemOptions{}, "", "move", "1", "done")
	if got := waiting(); strings.Contains(got, "One") {
		t.Errorf("a finished work item waits:\n%s", got)
	}
	if got := f.workItem(t, WorkItemOptions{}, "", "show", "2"); strings.Contains(got, "waited on by") {
		t.Errorf("a finished work item waits on 2:\n%s", got)
	}
	f.workItem(t, WorkItemOptions{}, "", "move", "1", "todo")
	if got := waiting(); !strings.Contains(got, "One") {
		t.Errorf("out of the list for finished work it waits on nothing:\n%s", got)
	}

	f.workItem(t, WorkItemOptions{}, "", "waits", "3", "4")
	f.workItem(t, WorkItemOptions{}, "", "close", "3", "dropped")
	refused(WorkItemOptions{}, "", ReasonWaitsOnItself, "waits", "4", "3")
}

// A work item that ended is not put off with the roadmap item it comes under.
func TestRoadmapPutOfAnEndedWorkItemSaysNothingOfPuttingOff(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	f.withBoard(t)
	f.workItem(t, WorkItemOptions{}, "One", "add")
	f.roadmap(t, RoadmapOptions{}, "Goal", "add")
	f.workItem(t, WorkItemOptions{}, "", "later", "2")
	f.workItem(t, WorkItemOptions{}, "", "close", "1", "done")
	if got := f.roadmap(t, RoadmapOptions{}, "", "put", "1", "2"); strings.Contains(got, "put off") {
		t.Errorf("put = %q", got)
	}
}

// Each line that a change prints says how the thing stands after it, what
// would take it up where it is open and not on the lists, and which others
// the change touched: what QA found missing in work item 609.
func TestWorkItemSaysWhatTakesItUpAndWhomItTouched(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	f.workItem(t, WorkItemOptions{}, "", "set-lists", "Parked", "Todo", "Doing", "Done")
	for _, title := range []string{"One", "Two", "Three"} {
		f.workItem(t, WorkItemOptions{List: "todo"}, title, "add")
	}
	f.roadmap(t, RoadmapOptions{}, "Goal", "add")
	f.roadmap(t, RoadmapOptions{}, "", "put", "1", "4")
	f.workItem(t, WorkItemOptions{}, "", "waits", "3", "1")
	f.workItem(t, WorkItemOptions{}, "", "move", "2", "parked")
	f.steps(t, []stoodStep{
		{args: "hide-list parked", want: "hidden: parked (\"Parked\") is left out of brigade work-item list; --all shows every list and --list parked this one, and the work items in it stay in it (it was shown; unhide-list shows it again)\nput off with it: 2\n"},
		{args: "reopen 2", want: "unchanged: 2 \"Two\" is already open\n2 stands as put off, as its list is hidden: brigade work-item move 2 <list> takes it up\n"},
		{args: "later 4", want: "put off: 4 \"Goal\"\nput off with it: 1\n3 waits on 1, which was put off\n"},
		{args: "reopen 1", want: "unchanged: 1 \"One\" is already open\n1 stands as put off with roadmap item 4: brigade work-item reopen 4 takes that up, and a list for work in progress takes up 1 alone\n"},
		{args: "move 1 parked", want: "moved: 1 \"One\" to Parked\n1 stands as put off, as its list is hidden and roadmap item 4 is put off: brigade work-item move 1 <list> takes it up alone when it names a list for work in progress\n"},
		{args: "move 1 doing", want: "moved: 1 \"One\" to Doing\nroadmap item 4 is put off, and 1 is taken up alone: brigade work-item reopen 4 takes up the rest\n"},
		{args: "move 1 todo", want: "moved: 1 \"One\" to Todo\n1 stands as put off with roadmap item 4: brigade work-item reopen 4 takes that up, and a list for work in progress takes up 1 alone\n3 waits on 1, which was put off\n"},
		{args: "reopen 4", want: "reopened: 4 \"Goal\", which is on the roadmap\nback on the lists with it: 1\n"},
	})
	// A build from before left a roadmap item in a list that is hidden: a
	// reopen takes it off the lists and so up.
	listedBefore(t, folder, 4, "parked")
	f.steps(t, []stoodStep{
		{args: "reopen 1", want: "unchanged: 1 \"One\" is already open\n1 stands as put off with roadmap item 4: brigade work-item reopen 4 takes that up, and a list for work in progress takes up 1 alone\n"},
		{args: "reopen 4", want: "reopened: 4 \"Goal\", which is on the roadmap\nback on the lists with it: 1\n"},
		{args: "reopen 4", want: "unchanged: 4 \"Goal\" is on the roadmap already\n"},
		{args: "unhide-list parked", want: "shown: parked (\"Parked\") is in brigade work-item list again (it was hidden; hide-list hides it again)\nback on the lists with it: 2\n"},
		{args: "move 2 done", want: "moved: 2 \"Two\" to Done\n"},
		{args: "reopen 2", want: "unchanged: 2 \"Two\" is already open\n2 still stands as done, as Done is the list for finished work: brigade work-item move 2 <list> takes it out\n"},
		{args: "later 4", want: "put off: 4 \"Goal\"\nput off with it: 1\n3 waits on 1, which was put off\n"},
	})
	if got := f.roadmap(t, RoadmapOptions{}, "", "put", "1", "none"); !strings.HasSuffix(got, "\n1 is back on the lists\n") {
		t.Errorf("put 1 none = %q", got)
	}
	if got := f.roadmap(t, RoadmapOptions{}, "", "put", "1", "4"); !strings.HasSuffix(got, "\n1 stands as put off with roadmap item 4: brigade work-item reopen 4 takes that up, and a list for work in progress takes up 1 alone\n3 waits on 1, which was put off\n") {
		t.Errorf("put 1 4 = %q", got)
	}
}

// A roadmap item that is done by its list gives its work back and says that
// it is done; and a work item in the list for finished work waits on nothing,
// so no line says that it does.
func TestWorkItemLinesOfWhatIsDoneByItsList(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	f.workItem(t, WorkItemOptions{}, "", "set-lists", "Todo", "Parked", "Doing", "Done")
	for _, title := range []string{"One", "Two"} {
		f.workItem(t, WorkItemOptions{}, title, "add")
	}
	f.roadmap(t, RoadmapOptions{}, "Goal", "add")
	f.roadmap(t, RoadmapOptions{}, "", "put", "1", "3")
	f.workItem(t, WorkItemOptions{}, "", "waits", "2", "1")
	f.workItem(t, WorkItemOptions{}, "", "move", "2", "done")
	f.steps(t, []stoodStep{
		{args: "later 3", want: "put off: 3 \"Goal\"\nput off with it: 1\n"},
	})
	listedBefore(t, folder, 3, "done")
	f.steps(t, []stoodStep{
		{args: "reopen 3", want: "reopened: 3 \"Goal\", which is on the roadmap\nback on the lists with it: 1\n"},
		{args: "move 1 parked", want: "moved: 1 \"One\" to Parked\n"},
		{args: "hide-list parked", want: "hidden: parked (\"Parked\") is left out of brigade work-item list; --all shows every list and --list parked this one, and the work items in it stay in it (it was shown; unhide-list shows it again)\nput off with it: 1\n"},
	})
}
