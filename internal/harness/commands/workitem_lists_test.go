package commands

import (
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/protocol"
)

// TestEachChangeOfTheListsSaysWhatTheyWere: --json of whatever changes the
// lists has them as they were too, so that a script can put them back.
func TestEachChangeOfTheListsSaysWhatTheyWere(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	f.withBoard(t)
	run := func(args ...string) map[string]any {
		t.Helper()
		f.out.Reset()
		inv := f.inv(f.sessionEnv(), "", args...)
		inv.JSON = true
		if err := WorkItem(inv, WorkItemOptions{}); err != nil {
			t.Fatalf("work-item %v: %v", args, err)
		}
		_, result := envelopeOf(t, f.out.String())
		return result
	}
	said := func(lists any) string {
		var out []string
		all, _ := lists.([]any)
		for _, l := range all {
			one := l.(map[string]any)
			word := one["key"].(string) + "=" + one["name"].(string)
			if one["hidden"] == true {
				word += " hidden"
			}
			out = append(out, word)
		}
		return strings.Join(out, ", ")
	}
	were := said(run("lists")["lists"])
	for _, args := range [][]string{
		{"rename-list", "todo", "Next up"}, {"hide-list", "doing"}, {"unhide-list", "doing"}, {"set-lists", "Done", "Doing", "Next up", "Parked"},
	} {
		got := run(args...)
		if before := said(got["lists_before"]); before != were {
			t.Errorf("%v: lists_before is %q, and they were %q", args, before, were)
		}
		were = said(got["lists"])
	}
	if got := run("hide-list", "parked"); said(got["lists"]) == were {
		t.Errorf("hide-list says no change: %v", got)
	}
	if again := run("hide-list", "parked"); again["lists_before"] != nil {
		t.Errorf("nothing changed, and lists_before is %v", again["lists_before"])
	}
}

// TestSetListsNamesARoadmapItemFromBeforeAsOne: a roadmap item that a Brigade
// from before put in a list is no work item that a listing shows, so the
// refusal says what it is.
func TestSetListsNamesARoadmapItemFromBeforeAsOne(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	f.roadmap(t, RoadmapOptions{}, "A goal", "add")
	listedBefore(t, folder, 1, "todo")
	if got := f.workItem(t, WorkItemOptions{}, "", "list"); !strings.Contains(got, "Todo (0)") {
		t.Fatalf("list = %q", got)
	}
	perr := wantCodeErr(t, WorkItem(f.inv(f.sessionEnv(), "", "set-lists", "Doing", "Done"), WorkItemOptions{}), protocol.CodeInvalidInput, ReasonListNotEmpty)
	if !strings.Contains(perr.Message, `without todo ("Todo") with 1 open roadmap item: nothing was changed`) {
		t.Errorf("a list with no work and a roadmap item from before: %s", perr.Message)
	}
	f.workItem(t, WorkItemOptions{}, "One", "add")
	f.workItem(t, WorkItemOptions{}, "Two", "add")
	perr = wantCodeErr(t, WorkItem(f.inv(f.sessionEnv(), "", "set-lists", "Doing", "Done"), WorkItemOptions{}), protocol.CodeInvalidInput, ReasonListNotEmpty)
	if !strings.Contains(perr.Message, `without todo ("Todo") with 2 open work items and 1 open roadmap item: nothing was changed`) {
		t.Errorf("a list with both: %s", perr.Message)
	}
}

// TestARoadmapItemFromBeforeIsBackOnTheRoadmap: one that stood as done by a
// finished list that goes is on the roadmap again, and on no list.
func TestARoadmapItemFromBeforeIsBackOnTheRoadmap(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	f.roadmap(t, RoadmapOptions{}, "A goal", "add")
	f.workItem(t, WorkItemOptions{}, "Some work", "add")
	listedBefore(t, folder, 1, "done")
	f.workItem(t, WorkItemOptions{}, "", "move", "2", "done")
	got := f.workItem(t, WorkItemOptions{Drops: []string{"done"}}, "", "set-lists", "Todo", "Doing")
	for _, want := range []string{"back on the roadmap: 1\n", "back on the lists: 2\n"} {
		if !strings.Contains(got, "\n"+want) {
			t.Errorf("no %q in %q", want, got)
		}
	}
}

// TestSetListsTakesReleasedWorkForNoOpenWork: what a release carried is off
// the lists, though nobody closed it, so it holds no list back.
func TestSetListsTakesReleasedWorkForNoOpenWork(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	f.withBoard(t)
	none, with := ProjectOptions{}, WorkItemOptions{}
	f.say(t, Project, none, "", "add", "Lantern")
	f.say(t, Release, none, "", "add", "Lantern", "1.0")
	f.workItem(t, with, "Sync", "add")
	f.workItem(t, with, "", "release", "1", "Lantern", "1.0")
	f.workItem(t, with, "", "move", "1", "done")
	perr := wantCodeErr(t, WorkItem(f.inv(f.sessionEnv(), "", "set-lists", "Todo", "Doing"), with), protocol.CodeInvalidInput, ReasonListNotEmpty)
	if !strings.Contains(perr.Message, `done ("Done") with 1 open work item:`) {
		t.Fatalf("before the release is out: %s", perr.Message)
	}
	f.say(t, Release, none, "", "publish", "Lantern", "1.0")
	if got := f.workItem(t, with, "", "set-lists", "Todo", "Doing"); !strings.HasPrefix(got, "KEY    NAME   SHOWN\ntodo   Todo   yes\ndoing  Doing  yes\n") {
		t.Errorf("once it is out: %q", got)
	}
}
