package commands

import (
	"slices"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/harness/workitem"
)

// mooring is a board with a release to come and the one after it, and a roadmap
// item in the first with three pieces of work: 2 done, 3 in progress, and 4 that
// names the one after it. 5 is under none.
func (f *fixture) mooring(t *testing.T) string {
	t.Helper()
	folder := f.withBoard(t)
	none, with := ProjectOptions{}, WorkItemOptions{}
	f.say(t, Project, none, "", "add", "Mooring")
	f.say(t, Release, none, "", "add", "Mooring", "1.5")
	f.say(t, Release, none, "", "add", "Mooring", "1.6")
	f.roadmap(t, RoadmapOptions{Project: "Mooring"}, "Skippers change a booking", "add")
	for _, title := range []string{"Open a booking", "Work out the cost", "Ask first"} {
		f.workItem(t, with, title, "add")
	}
	f.workItem(t, with, "Begin the week on Sunday", "add")
	for _, n := range []string{"2", "3", "4"} {
		f.roadmap(t, RoadmapOptions{}, "", "put", n, "1")
	}
	f.workItem(t, with, "", "release", "1", "Mooring", "1.5")
	f.workItem(t, with, "", "release", "4", "Mooring", "1.6")
	f.workItem(t, with, "", "release", "5", "Mooring", "1.5")
	f.workItem(t, with, "", "move", "2", "done")
	f.workItem(t, with, "", "move", "3", "doing")
	return folder
}

func TestAReleaseShowsItsRoadmapItems(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.mooring(t)
	none, with := ProjectOptions{}, WorkItemOptions{}
	f.roadmap(t, RoadmapOptions{Project: "Mooring"}, "Receipts", "add")
	f.workItem(t, with, "", "release", "6", "Mooring", "1.5")
	hasAll(t, f.say(t, Release, none, "", "show", "Mooring", "1.5"), "\nto go out in it:\n"+
		"  1 \"Skippers change a booking\": 1 done, 1 on the lists; 1 more under it is not in this release\n"+
		"      2 \"Open a booking\"\n"+
		"      3 \"Work out the cost\" (Doing)\n"+
		"  6 \"Receipts\": nothing under it\n"+
		"  under no roadmap item:\n"+
		"      5 \"Begin the week on Sunday\" (Todo)\n")
	hasAll(t, f.say(t, Release, none, "", "show", "Mooring", "1.6"), "\nto go out in it:\n  1 \"Skippers change a booking\": 0 done, 1 on the lists; 2 more under it are not in this release\n      4 ")
	// Work items are counted, and no roadmap items.
	hasAll(t, f.say(t, Release, none, "", "list", "Mooring"), "1.5      no   3 to go out, 1 done  -\n", "1.6      no   1 to go out, 0 done  -\n")

	hasAll(t, f.roadmap(t, RoadmapOptions{}, ""), `1 "Skippers change a booking": 1 done, 2 on the lists; to go out in Mooring 1.5`)
	hasAll(t, f.workItem(t, with, "", "show", "1"), "  release: to go out in Mooring 1.5\n")
	hasAll(t, f.workItem(t, with, "", "show", "3"), "  release: to go out in Mooring 1.5, as its roadmap item\n")
	// All that is under it goes out elsewhere: that is no roadmap item with nothing under it.
	f.workItem(t, with, "The Danish receipts", "add")
	f.roadmap(t, RoadmapOptions{}, "", "put", "7", "6")
	f.workItem(t, with, "", "release", "7", "Mooring", "1.6")
	hasAll(t, f.say(t, Release, none, "", "show", "Mooring", "1.5"), "\n  6 \"Receipts\": none of its work is in this release\n  under")
	if got := f.workItem(t, with, "", "show", "4"); !strings.Contains(got, "  release: to go out in Mooring 1.6\n") || strings.Contains(got, "1.5") {
		t.Errorf("a work item that names a release of its own:\n%s", got)
	}
	// It is never written on the item: off the roadmap item, it is in none.
	if it := readBoard(t, folder).ByNumber(3)[0]; len(it.Releases) != 0 {
		t.Errorf("3 names %v", it.Releases)
	}
	f.roadmap(t, RoadmapOptions{}, "", "put", "3", "none")
	if got := f.say(t, Release, none, "", "show", "Mooring", "1.5"); strings.Contains(got, "Work out") {
		t.Errorf("a work item that is under no roadmap item any more:\n%s", got)
	}
}

func TestPublishingCarriesTheWorkUnderARoadmapItem(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.mooring(t)
	none, with := ProjectOptions{}, WorkItemOptions{}
	f.workItem(t, with, "", "move", "5", "done")
	publish := func(o ProjectOptions) error {
		f.out.Reset()
		return Release(f.inv(f.sessionEnv(), "", "publish", "Mooring", "1.5"), o)
	}
	want := `conflict unfinished: roadmap item 1 "Skippers change a booking" is to go out in "Mooring 1.5" and nobody has said that it ended: close it if it has (brigade work-item close 1 done), ` +
		"or say where it goes on with --unfinished <release> or --unfinished none; either way its finished work goes out now, and the rest goes where it goes; nothing was changed"
	if got := f.refused(t, publish(none)); got != want {
		t.Errorf("an open roadmap item:\n%s\nwant\n%s", got, want)
	}
	if err := publish(ProjectOptions{Unfinished: ptrTo("1.6")}); err != nil {
		t.Fatal(err)
	}
	hasAll(t, f.out.String(), "published: \"Mooring 1.5\", with 2 work items\nto go out in \"Mooring 1.6\" now: 1\nnot done, and goes where its roadmap item does: 3\n")
	hasAll(t, f.say(t, Release, none, "", "show", "Mooring", "1.5"), "\nit carried:\n  1 \"Skippers change a booking\": 1 done; 2 more under it are not in this release\n      2 \"Open a booking\"\n  under no roadmap item:\n      5 ")
	hasAll(t, f.say(t, Release, none, "", "show", "Mooring", "1.6"), "\n  1 \"Skippers change a booking\": 0 done, 2 on the lists\n      3 \"Work out the cost\" (Doing)\n      4 ")
	hasAll(t, f.workItem(t, with, "", "show", "2"), "  release: out in Mooring 1.5\n")
	if got := f.workItem(t, with, "", "list"); strings.Contains(got, "Open a booking") {
		t.Errorf("work that went out with its roadmap item is on the lists:\n%s", got)
	}
	// What went out is said before the roadmap item goes on, and the day last: whoever stops between
	// the two has lost nothing.
	b := readBoard(t, folder)
	r := b.ReleasesNamed(b.Projects()[0].ID, "1.5")[0]
	var what []string
	for _, h := range r.History {
		what = append(what, h.What)
	}
	if want := []string{"created", "said what it carried", "published"}; !slices.Equal(what, want) {
		t.Errorf("the release's history is %q, want %q", what, want)
	}
	// Opened again, it goes out with its roadmap item once more, and is still what 1.5 carried.
	f.workItem(t, with, "", "move", "2", "doing")
	hasAll(t, f.workItem(t, with, "", "show", "2"), "  release: to go out in Mooring 1.6, as its roadmap item\n")
	hasAll(t, f.say(t, Release, none, "", "show", "Mooring", "1.5"), "\"Skippers change a booking\": 1 done")
}

// A publish that stopped after the roadmap item went on is sent again, and what
// was finished still goes out in the release it was finished for.
func TestAPublishThatStoppedHalfWay(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.mooring(t)
	none, with := ProjectOptions{}, WorkItemOptions{}
	f.workItem(t, with, "", "move", "5", "done")
	b := readBoard(t, folder)
	r, two := b.ReleasesNamed(b.Projects()[0].ID, "1.5")[0], b.ByNumber(2)[0]
	if err := (workitem.Store{Folder: folder}).ChangeRelease(r, workitem.ReleaseFields{Carried: map[string]string{two.ID: b.DoneBy(two)}}, workitem.Author{Member: "alice@example.com"}); err != nil {
		t.Fatal(err)
	}
	f.workItem(t, WorkItemOptions{Not: true}, "", "release", "1", "Mooring", "1.5")
	f.workItem(t, with, "", "release", "1", "Mooring", "1.6")
	hasAll(t, f.say(t, Release, none, "", "publish", "Mooring", "1.5"), "published: \"Mooring 1.5\", with 2 work items\n")
	hasAll(t, f.workItem(t, with, "", "show", "2"), "  release: out in Mooring 1.5\n")
}

func TestPublishingWhatEndedAndWhatIsSpread(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	f.mooring(t)
	none, with := ProjectOptions{}, WorkItemOptions{}
	f.workItem(t, with, "", "move", "5", "done")

	// In both, it is asked nothing: what is not finished goes out in the other.
	f.workItem(t, with, "", "release", "1", "Mooring", "1.6")
	hasAll(t, f.workItem(t, with, "", "show", "3"), "  release: to go out in Mooring 1.5, as its roadmap item\n  release: to go out in Mooring 1.6, as its roadmap item\n")
	hasAll(t, f.say(t, Release, none, "", "publish", "Mooring", "1.5"), "with 2 work items\ngoes on: 1, to go out in Mooring 1.6\nnot done, and goes where its roadmap item does: 3\n")

	// It ended, and work under it is left: that is asked for by itself.
	f.say(t, Release, none, "", "add", "Mooring", "1.7")
	f.workItem(t, with, "", "close", "1", "done")
	f.workItem(t, with, "", "move", "4", "done")
	f.out.Reset()
	if got := f.refused(t, Release(f.inv(f.sessionEnv(), "", "publish", "Mooring", "1.6"), none)); !strings.HasPrefix(got, `conflict unfinished: work that is to go out in "Mooring 1.6" is not done: 3 "Work out the cost" (Doing). Say where it goes`) || strings.Contains(got, "roadmap item") {
		t.Errorf("work left under what ended: %s", got)
	}
	hasAll(t, f.say(t, Release, ProjectOptions{Unfinished: ptrTo("1.7")}, "", "publish", "Mooring", "1.6"), "with 1 work item\nto go out in \"Mooring 1.7\" now: 3\n")
	hasAll(t, f.workItem(t, with, "", "show", "3"), "  release: to go out in Mooring 1.7\n")
}

// A Brigade from before this one says of the roadmap item alone that the release
// carried it.
func TestAReleaseThatAnOlderBrigadePublished(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.mooring(t)
	none, with := ProjectOptions{}, WorkItemOptions{}
	f.workItem(t, with, "", "close", "1", "done")
	b := readBoard(t, folder)
	r, goal := b.ReleasesNamed(b.Projects()[0].ID, "1.5")[0], b.ByNumber(1)[0]
	now := b.NextOut(r.Project, f.inv(nil, "").Deps.now())
	if err := (workitem.Store{Folder: folder}).ChangeRelease(r, workitem.ReleaseFields{Published: &now, Carried: map[string]string{goal.ID: b.DoneBy(goal)}}, workitem.Author{Member: "alice@example.com"}); err != nil {
		t.Fatal(err)
	}
	hasAll(t, f.say(t, Release, none, "", "show", "Mooring", "1.5"), "\nnobody has said whether it carried (release carried says it, with --not when it did not):\n  2 \"Open a booking\"\n")
	hasAll(t, f.say(t, Release, none, "", "show", "Mooring", "1.5"), "\n  1 \"Skippers change a booking\": nobody has said whether its finished work was in this release\n")
	hasAll(t, f.workItem(t, with, "", "list"), "nobody has said whether Mooring 1.5 came out with it, as with its roadmap item")
	hasAll(t, f.say(t, Release, none, "", "carried", "Mooring", "1.5", "2"), `said: "Mooring 1.5" carried 2`)
	if got := f.workItem(t, with, "", "list"); strings.Contains(got, "Open a booking") {
		t.Errorf("it is on the lists still:\n%s", got)
	}
}

// What was to go out in a release that is dropped goes out with its roadmap item
// again, or in the other one that it names, and the command says which.
func TestDroppingAReleaseSaysWhereItsWorkGoes(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	f.mooring(t)
	none, with := ProjectOptions{}, WorkItemOptions{}
	f.workItem(t, with, "", "release", "5", "Mooring", "1.6")
	f.workItem(t, with, "Under none", "add")
	f.workItem(t, with, "", "release", "6", "Mooring", "1.6")
	hasAll(t, f.say(t, Release, none, "", "drop", "Mooring", "1.6"),
		"\nwas to go out in it, and goes out in none now: 6\ngoes on: 4, to go out in Mooring 1.5, as its roadmap item\ngoes on: 5, to go out in Mooring 1.5\n")
}
