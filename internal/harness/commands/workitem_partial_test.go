package commands

import (
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/harness/boardexchange"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// TestWhatIsMissingOnAPartOfTheBoard (work item 818): a command that does not
// find what it was given says on a part of the board that this may not be so,
// and on the whole of it nothing of the kind.
func TestWhatIsMissingOnAPartOfTheBoard(t *testing.T) {
	t.Parallel()
	const version = "5c1f09ab"
	f := newFixture(t)
	place := f.withServedBoard(t)
	writePerson(t, place.Folder, noteBob, "Bob Berg", "bob@example.com")
	f.rec.on("board push", awayAnswer())
	f.rec.on("board changes", changesDoc(t, "1", false, boardItem("00000000000000aa", "01", "First")))
	none, with := ProjectOptions{}, WorkItemOptions{}
	f.say(t, Project, none, "", "add", "Lantern")
	f.say(t, Requirement, none, "A note is on every machine", "add", "Lantern")
	f.say(t, Release, none, "", "add", "Lantern", "1.0")
	f.say(t, Release, none, "", "add", "Lantern", "1.1")
	dropped := readBoard(t, place.Folder).ReleasesNamed(readBoard(t, place.Folder).ProjectsNamed("Lantern")[0].ID, "1.1")[0].ID
	f.say(t, Release, none, "", "drop", "Lantern", "1.1")
	putThere(t, place.Folder, "00000000000000f2", "102", "Quays", "board2", "open")
	putThere(t, place.Folder, "00000000000000f3", "103", "quays", "board3", "open")
	store := workitem.Store{Folder: place.Folder}
	for _, is := range []workitem.FileFields{
		{ID: "00000000000000e1", Name: "old.txt", Size: 3, Kind: "text/plain", Print: "sha256:" + strings.Repeat("a", 64)},
		{ID: "00000000000000e1", Gone: new(true)},
	} {
		if err := store.ChangeFile(readBoard(t, place.Folder).ByNumber(1)[0], is, workitem.Author{Member: "Bob"}); err != nil {
			t.Fatal(err)
		}
	}

	workItem := func(opts WorkItemOptions, stdin string, args ...string) func() error {
		return func() error { return WorkItem(f.inv(f.sessionEnv(), stdin, args...), opts) }
	}
	project := func(run projectCommand, opts ProjectOptions, args ...string) func() error {
		return func() error { return run(f.inv(f.sessionEnv(), "", args...), opts) }
	}
	decision := func(args ...string) func() error {
		return func() error { return Decision(f.inv(f.sessionEnv(), "", args...), DecisionOptions{}) }
	}
	cases := []struct {
		name, reason string
		run          func() error
	}{
		{"a work item", ReasonNoSuchWorkItem, workItem(with, "", "show", "41")},
		{"a work item for a link", ReasonNoSuchWorkItem, workItem(with, "", "serves", "41", "Lantern", "R1")},
		{"a file", protocol.ReasonNoSuchFile, workItem(with, "", "file", "get", "1", "plan.md")},
		{"an earlier description", ReasonNoEarlierDescription, workItem(WorkItemOptions{Earlier: new(1)}, "", "show", "1")},
		{"a list", ReasonNoSuchList, workItem(with, "", "move", "1", "Review")},
		{"a person", ReasonNoSuchMember, workItem(WorkItemOptions{For: new("Mira")}, "Look at this.", "comment", "1")},
		{"a board of another tool", ReasonNoSuchBoard, workItem(with, "", "onto", "1", "Ferry app")},
		{"a project", ReasonNoSuchProject, project(Project, none, "show", "Harbour")},
		{"a requirement", ReasonNoSuchRequirement, project(Requirement, none, "show", "Lantern", "R7")},
		{"a mark", ReasonNoSuchMark, project(Requirement, none, "mark", "Lantern", "R1", "still-so")},
		{"a release", ReasonNoSuchRelease, project(Release, none, "show", "Lantern", "2.0")},
		{"a decision", ReasonNoSuchDecision, decision("show", "1", version)},
		{"a decision that a change follows from", ReasonNoSuchDecision, func() error {
			return Project(f.inv(f.sessionEnv(), "Another opening.", "edit", "Lantern"), ProjectOptions{Decided: "1 " + version})
		}},
		{"a roadmap item", ReasonNoSuchWorkItem, func() error { return Roadmap(f.inv(f.sessionEnv(), "", "put", "41", "42"), RoadmapOptions{}) }},
	}
	hold := func(name, want string) {
		t.Helper()
		for _, tc := range cases {
			err := tc.run()
			if reasonOf(err) != tc.reason {
				t.Fatalf("%s, %s: %v", name, tc.name, err)
			}
			if says := strings.Contains(err.Error(), "may not be so"); says != (want != "") || want != "" && !strings.HasSuffix(err.Error(), ". "+want) {
				t.Errorf("%s, %s: %v", name, tc.name, err)
			}
		}
	}
	hold("the whole of it", "")

	f.rec.on("board changes", awayAnswer())
	hold("the server away", workItemNotAsked)

	f.rec.used["board changes"] = 0
	f.rec.on("board changes", changesDoc(t, "2", true), awayAnswer())
	f.workItem(t, with, "", "list")
	x, err := boardexchange.Take(place, nil, nil)
	if err != nil {
		t.Fatal(err)
	}
	defer x.Release()
	hold("a watcher that still reads", workItemStillComes)

	// What was found, and a word that is wrong, are so on any part of the board.
	for name, tc := range map[string]struct {
		reason string
		run    func() error
	}{
		"a number that is none":       {"", workItem(with, "", "show", "one")},
		"a release that was dropped":  {ReasonNoSuchRelease, workItem(with, "", "release", "1", "Lantern", dropped)},
		"a file that was removed":     {protocol.ReasonNoSuchFile, workItem(with, "", "file", "get", "1", "old.txt")},
		"two boards of the same name": {ReasonNoSuchBoard, workItem(with, "", "onto", "1", "Quays")},
	} {
		if err := tc.run(); err == nil || tc.reason != "" && reasonOf(err) != tc.reason || strings.Contains(err.Error(), "may not be so") {
			t.Errorf("%s: %v", name, err)
		}
	}
}
