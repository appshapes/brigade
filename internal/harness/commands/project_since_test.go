package commands

import (
	"encoding/json/v2"
	"strings"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/harness/workitem"
)

// TestProjectSince reads what changed since a day, which whoever comes back to
// a project asks first.
func TestProjectSince(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	f.withBoard(t)
	none, with := ProjectOptions{}, WorkItemOptions{}
	f.say(t, Project, none, "", "add", "Lantern")
	f.say(t, Project, none, "", "add", "Lamp")
	f.say(t, Requirement, none, "A note is on every machine", "add", "Lantern")
	f.say(t, Requirement, none, "It gives light", "add", "Lamp")
	f.say(t, Requirement, none, "", "mark", "Lantern", "R1", "holds")
	f.roadmap(t, RoadmapOptions{Serves: []string{"Lantern R1"}}, "Notes", "add")
	f.workItem(t, with, "Sync the notes", "add")
	f.workItem(t, with, "", "breaks", "2", "Lantern", "R1")
	f.say(t, Release, none, "", "add", "Lantern", "1.0")
	f.workItem(t, with, "", "release", "2", "Lantern", "1.0")
	f.workItem(t, WorkItemOptions{Not: true}, "", "release", "2", "Lantern", "1.0")
	f.workItem(t, with, "", "later", "1")

	since := func(day string) ProjectOptions { return ProjectOptions{Since: &day} }
	got := f.say(t, Project, since("2025-01-01"), "", "show", "Lantern")
	hasAll(t, got, "what changed for \"Lantern\" since 2025-01-01, the latest first:\n",
		`: roadmap item 1 "Notes" was put off`, `: 2 "Sync the notes" is not to go out in Lantern 1.0 any more`,
		`: R1 "A note is on every machine" was marked holds`,
		`: R1 "A note is on every machine" is new`,
		`: R1 "A note is on every machine" is in doubt: 1 "Notes" was put off`, `: R1 "A note is on every machine" is in doubt: 2 "Sync the notes" breaks it`)
	if strings.Contains(got, "light") {
		t.Errorf("another project's:\n%s", got)
	}
	f.say(t, Release, none, "", "publish", "Lantern", "1.0")
	hasAll(t, f.say(t, Project, since("2025-01-01"), "", "show", "Lantern"), ": Lantern 1.0 came out\n")

	f.out.Reset()
	inv := f.inv(f.sessionEnv(), "", "show", "Lantern")
	inv.JSON = true
	if err := Project(inv, since("2025-01-01")); err != nil {
		t.Fatal(err)
	}
	var said struct {
		Result struct {
			Changes []workitem.Happened `json:"changes"`
			More    int                 `json:"changes_more"`
		} `json:"result"`
	}
	if err := json.Unmarshal(f.out.Bytes(), &said); err != nil || len(said.Result.Changes) != 8 || said.Result.More != 0 {
		t.Errorf("in JSON: %v, %+v", err, said.Result)
	}

	// What a publish moves on slipped out of that release, though the publish
	// took its moment first.
	f.say(t, Release, none, "", "add", "Lantern", "1.1")
	f.say(t, Release, none, "", "add", "Lantern", "1.2")
	f.workItem(t, with, "Send them", "add")
	f.workItem(t, with, "", "release", "3", "Lantern", "1.1")
	f.say(t, Release, ProjectOptions{Unfinished: ptrTo("1.2")}, "", "publish", "Lantern", "1.1")
	hasAll(t, f.say(t, Project, since("2025-01-01"), "", "show", "Lantern"), `: 3 "Send them" did not go out in Lantern 1.1`)

	// So did what was put off or dropped out of one that is still to come.
	f.workItem(t, with, "Print them", "add")
	f.workItem(t, with, "", "release", "4", "Lantern", "1.2")
	f.workItem(t, with, "", "later", "4")
	hasAll(t, f.say(t, Project, since("2025-01-01"), "", "show", "Lantern"), `: 4 "Print them" is not to go out in Lantern 1.2 any more`)

	// What somebody answered is no news any more.
	f.say(t, Requirement, none, "", "mark", "Lantern", "R1", "still-so")
	got = f.say(t, Project, since("2025-01-01"), "", "show", "Lantern")
	hasAll(t, got, `: R1 "A note is on every machine" is still so, as it was marked`, `: 2 "Sync the notes" breaks R1 "A note is on every machine"`)
	if strings.Contains(got, "in doubt") {
		t.Errorf("it was answered:\n%s", got)
	}

	// A demand that is made in place of another names both that one and the
	// decision it follows from, with the day that was made.
	v := written(t, f.decision(t, DecisionOptions{GivenBy: "me", Given: "2026-08-30"}, "question: How soon?\nchosen: Within a minute\nnext: nothing\n", "record", "2"))
	f.say(t, Requirement, ProjectOptions{Demand: true, Decided: "2 " + v}, "A note is on every machine within a minute", "edit", "Lantern", "R1")
	hasAll(t, f.say(t, Project, since("2025-01-01"), "", "show", "Lantern"),
		`: R2 "A note is on every machine within a minute" is new, and takes the place of Lantern R1 once it holds, by decision 2 `+v+", decided by alice@example.com on 2026-08-30, written by session payments-api of alice@example.com: Within a minute\n",
		": the project is new\n")
	hasAll(t, f.say(t, Project, none, "", "show", "Lantern"), "R1  A note is on every machine\n", "Lantern R2 takes its place once that holds")

	// The mark by which it takes that place says so, and what was written of
	// the project itself is told, with its decision.
	f.say(t, Requirement, ProjectOptions{Decided: "2 " + v}, "", "mark", "Lantern", "R2", "holds")
	f.say(t, Project, ProjectOptions{Decided: "2 " + v}, "Notes, soon.", "edit", "Lantern")
	f.say(t, Project, none, "Mail.", "scope", "Lantern")
	hasAll(t, f.say(t, Project, since("2025-01-01"), "", "show", "Lantern"),
		`: R2 "A note is on every machine within a minute" was marked holds, and takes the place of Lantern R1, by decision 2 `+v,
		": the opening text was changed, by decision 2 "+v, ": what is out of scope was changed\n")

	run := func(o ProjectOptions, args ...string) error { return Project(f.inv(f.sessionEnv(), "", args...), o) }
	for day, want := range map[string]string{"yesterday": "invalid_input", "2999-01-01": "invalid_input"} {
		if got := f.refused(t, run(since(day), "show", "Lantern")); !strings.HasPrefix(got, want) {
			t.Errorf("%s: %s", day, got)
		}
	}
}

// TestRoadmapInAProject: a roadmap item says what it is for when it is added,
// and is read by its project.
func TestRoadmapInAProject(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	none := ProjectOptions{}
	f.say(t, Project, none, "", "add", "Lantern")
	f.say(t, Project, none, "", "add", "Lamp")
	f.say(t, Requirement, none, "A note is on every machine", "add", "Lantern")
	hasAll(t, f.roadmap(t, RoadmapOptions{Serves: []string{"Lantern R1"}}, "Notes", "add"), `added: roadmap item 1 "Notes"`, ", in the project Lantern, and serves Lantern R1")
	hasAll(t, f.roadmap(t, RoadmapOptions{Project: "Lamp"}, "Light", "add"), ", in the project Lamp", "what is it for? brigade work-item serves 2 <project> <label>…")
	f.roadmap(t, RoadmapOptions{}, "Neither", "add")
	got := f.roadmap(t, RoadmapOptions{Project: "Lantern"}, "")
	if !strings.Contains(got, "Notes") || strings.Contains(got, "Light") || strings.Contains(got, "Neither") {
		t.Errorf("one project's roadmap:\n%s", got)
	}
	b := readBoard(t, folder)
	if it := b.ByNumber(1)[0]; it.List != "" || it.Project == "" || len(it.Serves) != 1 || b.Part(it) != workitem.PartNext {
		t.Errorf("the roadmap item: %+v", it)
	}

	// Work in no project is in that of what it serves, where it can be read
	// what is out of scope; and work that is in one stays there.
	f.workItem(t, WorkItemOptions{}, "Send them", "add")
	hasAll(t, f.workItem(t, WorkItemOptions{}, "", "serves", "4", "Lantern", "R1"), "serves Lantern R1, and is in Lantern")
	f.say(t, Requirement, none, "It gives light", "add", "Lamp")
	if got := f.workItem(t, WorkItemOptions{}, "", "serves", "4", "Lamp", "R1"); strings.Contains(got, "and is in") {
		t.Errorf("it moved to another project: %s", got)
	}

	// Nobody puts one in a list, and each of the refusals says what to do.
	refusal := func(err error) string {
		t.Helper()
		if got := f.refused(t, err); !strings.HasPrefix(got, "invalid_input "+ReasonIsRoadmapItem) {
			t.Errorf("refused as %s", got)
		}
		return err.Error()
	}
	for _, said := range []string{
		refusal(WorkItem(f.inv(f.sessionEnv(), "", "move", "1", "doing"), WorkItemOptions{})),
		refusal(Roadmap(f.inv(f.sessionEnv(), "Another", "add"), RoadmapOptions{List: "todo"})),
	} {
		hasAll(t, said, "is in no list", "brigade work-item close ", " done | dropped", "brigade work-item later ", "brigade work-item reopen ", "brigade roadmap order")
	}
	if got := f.refused(t, Roadmap(f.inv(f.sessionEnv(), "", "put", "2", "1"), RoadmapOptions{Project: "Lamp"})); !strings.HasPrefix(got, "usage") {
		t.Errorf("--project with put: %s", got)
	}
}

// TestProjectSinceTellsOfFinishedWork: each day's work is a line for each
// roadmap item with whoever finished it, after the rest of the day.
func TestProjectSinceTellsOfFinishedWork(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	f.withBoard(t)
	none, with := ProjectOptions{}, WorkItemOptions{}
	f.say(t, Project, none, "", "add", "Lantern")
	f.roadmap(t, RoadmapOptions{Project: "Lantern"}, "Notes", "add")
	for _, title := range []string{"Sync them", "Send them", "Print them", "Sort them", "Sign them"} {
		f.workItem(t, with, title, "add")
	}
	for _, number := range []string{"2", "3", "4", "5", "6"} {
		f.roadmap(t, RoadmapOptions{}, "", "put", number, "1")
	}
	f.workItem(t, WorkItemOptions{Project: "Lantern"}, "Mend the door", "add")
	f.workItem(t, with, "", "move", "2", "done")
	f.workItem(t, with, "", "move", "3", "done")
	f.workItem(t, with, "", "close", "3", "done")
	f.workItem(t, with, "", "close", "4", "dropped")
	f.workItem(t, with, "", "later", "5")
	f.workItem(t, with, "", "close", "6", "done")
	f.workItem(t, with, "", "reopen", "6")
	f.workItem(t, with, "", "move", "7", "done")

	day := fixtureNow.UTC().Format(time.DateOnly)
	since := ProjectOptions{Since: ptrTo("2025-01-01")}
	got := f.say(t, Project, since, "", "show", "Lantern")
	lines := strings.Split(strings.TrimSpace(got), "\n")
	if n := len(lines); n < 5 {
		t.Fatalf("too little of it:\n%s", got)
	}
	// All of it is of one moment here, so what is alike stands in any order.
	work := strings.Join(lines[len(lines)-4:len(lines)-2], "\n")
	if !strings.Contains(work, `: 7 "Mend the door" is done`) || !strings.Contains(work, " by alice@example.com (session ") ||
		!strings.Contains(work, "  "+day+` by alice@example.com: 2 work items under 1 "Notes" are done: `) {
		t.Errorf("what was finished:\n%s", work)
	}
	if put, dropped := lines[len(lines)-2], lines[len(lines)-1]; !strings.HasSuffix(put, `: 5 "Sort them" was put off`) || !strings.HasSuffix(dropped, `: 4 "Print them" was dropped`) {
		t.Errorf("what was put off, and what was dropped:\n%s\n%s", put, dropped)
	}
	if strings.Contains(got, "Sign them") {
		t.Errorf("what was taken up again:\n%s", got)
	}

	f.out.Reset()
	inv := f.inv(f.sessionEnv(), "", "show", "Lantern")
	inv.JSON = true
	if err := Project(inv, since); err != nil {
		t.Fatal(err)
	}
	var said struct {
		Result struct {
			Finished []workitem.Finished `json:"finished"`
		} `json:"result"`
	}
	if err := json.Unmarshal(f.out.Bytes(), &said); err != nil || len(said.Result.Finished) != 5 || said.Result.Finished[0].By == "" {
		t.Errorf("in JSON: %v, %+v", err, said.Result)
	}
}

// TestWholeDays: where there is more finished work than is there, a day whose
// work may be there in part is not told.
func TestWholeDays(t *testing.T) {
	t.Parallel()
	at := func(days ...int) []workitem.Finished {
		var out []workitem.Finished
		for n, day := range days {
			out = append(out, workitem.Finished{At: time.Date(2026, 12, day, 23-n, 0, 0, 0, time.UTC)})
		}
		return out
	}
	for _, c := range []struct {
		days []int
		more int
		want int
	}{{[]int{19, 19, 18, 18}, 0, 4}, {[]int{19, 19, 18, 18}, 3, 2}, {[]int{19, 19, 18}, 1, 2}, {[]int{19, 19}, 7, 2}, {nil, 0, 0}} {
		if got := wholeDays(at(c.days...), c.more); len(got) != c.want {
			t.Errorf("of %v with %d more, %d are told, not %d", c.days, c.more, len(got), c.want)
		}
	}
}
