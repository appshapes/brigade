package commands

import (
	"path/filepath"
	"regexp"
	"strings"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/harness/boardexchange"
	"github.com/appshapes/brigade/internal/harness/foldersync"
	"github.com/appshapes/brigade/internal/harness/state"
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

	asked := asks(t, place.Folder, colour())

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
		{"an answer that another takes the place of", ReasonVersion, func() error {
			return Decision(f.inv(f.sessionEnv(), "chosen: Red\n", "answer", "1", asked), DecisionOptions{GivenBy: "me", Over: version})
		}},
		{"a decision that a change follows from", ReasonNoSuchDecision, func() error {
			return Project(f.inv(f.sessionEnv(), "Another opening.", "edit", "Lantern"), ProjectOptions{Decided: "1 " + version})
		}},
		{"a roadmap item", ReasonNoSuchWorkItem, func() error { return Roadmap(f.inv(f.sessionEnv(), "", "put", "41", "42"), RoadmapOptions{}) }},
	}
	hold := func(name string, behind bool) {
		t.Helper()
		for _, tc := range cases {
			err := tc.run()
			if reasonOf(err) != tc.reason {
				t.Fatalf("%s, %s: %v", name, tc.name, err)
			}
			if says := strings.Contains(err.Error(), ". "+boardBehind+boardLastCame); says != behind || behind && !strings.HasSuffix(err.Error(), boardMayBeThere+boardRunAgain) {
				t.Errorf("%s, %s: %v", name, tc.name, err)
			}
		}
	}
	hold("the whole of it", false)

	f.rec.on("board changes", awayAnswer())
	hold("the server away", true)

	f.rec.used["board changes"] = 0
	f.rec.on("board changes", changesDoc(t, "2", true), awayAnswer())
	f.workItem(t, with, "", "list")
	x, err := boardexchange.Take(place, nil, nil)
	if err != nil {
		t.Fatal(err)
	}
	defer x.Release()
	hold("a watcher that still reads", true)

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
		if err := tc.run(); err == nil || tc.reason != "" && reasonOf(err) != tc.reason || strings.Contains(err.Error(), boardBehind) {
			t.Errorf("%s: %v", name, err)
		}
	}
}

// TestWhatIsMissingWithoutAWorkItem: a board that has a project and not one
// work item is as little up to date when the server is away.
func TestWhatIsMissingWithoutAWorkItem(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	f.withServedBoard(t)
	f.rec.on("board push", awayAnswer())
	f.rec.on("board changes", changesDoc(t, "1", false))
	f.say(t, Project, ProjectOptions{}, "", "add", "Lantern")
	show := func() string {
		return f.refused(t, Requirement(f.inv(f.sessionEnv(), "", "show", "Lantern", "R7"), ProjectOptions{}))
	}
	if got := show(); strings.Contains(got, boardBehind) {
		t.Errorf("on the whole of it: %s", got)
	}
	f.rec.on("board changes", awayAnswer())
	if got := show(); !strings.Contains(got, ". "+boardBehind) || !strings.HasSuffix(got, boardMayBeThere+boardRunAgain) {
		t.Errorf("with the server away: %s", got)
	}
}

// TestAnAskOnAPartOfTheBoardIsMadeOnce: an ask or a close goes on without the
// board, so what it says of the board never tells a session to run it again.
func TestAnAskOnAPartOfTheBoardIsMadeOnce(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	shared := f.withStateFolder(t)
	f.withServedBoard(t)
	m := f.byPID()
	m.SyncAdapter, m.SyncRoot, m.LabelOption = "syncthing", filepath.Join(f.dirs.Root, "checkout"), "alice@example.com"
	m.StateFolder, m.BoardFolder, m.BoardExchange = shared, foldersync.BoardPath(f.stateDir, fixtureTeamRef), true
	f.writeMap(t, m)
	f.rec.on("session list", okAnswer(rosterWith(false, false)))
	f.rec.on("board push", awayAnswer())
	f.rec.on("board changes", changesDoc(t, "1", false, boardItem("00000000000000aa", "01", "First")))
	f.workItem(t, WorkItemOptions{}, "", "list")
	holds := func(behind bool, card int) {
		t.Helper()
		says := func(what, out string) {
			t.Helper()
			if !strings.Contains(out, "not on the board: ") || strings.Contains(out, boardMayBeThere+boardAskStands) != behind || strings.Contains(out, boardRunAgain) {
				t.Errorf("behind %v, %s: %s", behind, what, out)
			}
		}
		out := f.decision(t, DecisionOptions{To: "dana@example.com", Options: "Red | Blue", Default: "Red", Card: 99}, "Which colour?\n")
		says("an ask", out)
		d, err := state.ReadDecision(shared, regexp.MustCompile(`recorded: decision (\S+)`).FindStringSubmatch(out)[1])
		if err != nil {
			t.Fatal(err)
		}
		d.Card = card
		if err := (state.Store{StateDir: f.stateDir, Folder: shared}).SaveDecision(d); err != nil {
			t.Fatal(err)
		}
		says("a close", f.decision(t, DecisionOptions{Close: d.ID, DefaultTaken: true}, ""))
	}
	// The work item is not there, and then the question alone is not.
	holds(false, 99)
	holds(false, 1)
	f.rec.on("board changes", awayAnswer())
	holds(true, 99)
	holds(true, 1)
}

// TestAnAskWithNothingOfTheBoardIsMadeOnce: so it is on a machine that has none
// of the board yet, where a close is refused and closes nothing.
func TestAnAskWithNothingOfTheBoardIsMadeOnce(t *testing.T) {
	t.Parallel()
	for _, reads := range []bool{false, true} {
		f := newFixture(t)
		f.boardBudget = time.Millisecond
		shared := f.withStateFolder(t)
		place := f.withServedBoard(t)
		m := f.byPID()
		m.SyncAdapter, m.SyncRoot, m.LabelOption = "syncthing", filepath.Join(f.dirs.Root, "checkout"), "alice@example.com"
		m.StateFolder, m.BoardFolder, m.BoardExchange = shared, place.Folder, true
		f.writeMap(t, m)
		f.rec.on("session list", okAnswer(rosterWith(false, false)))
		f.rec.on("board changes", awayAnswer())
		if reads {
			x, err := boardexchange.Take(place, nil, nil)
			if err != nil {
				t.Fatal(err)
			}
			defer x.Release()
		}
		out := f.decision(t, DecisionOptions{To: "dana@example.com", Card: 41}, "Which colour?\n")
		if !strings.Contains(out, "not on the board: "+boardNothingYet+boardAskStands) || strings.Contains(out, "nothing was") || strings.Contains(out, "run the command again in") {
			t.Errorf("a watcher reads %v, an ask: %s", reads, out)
		}
		id := regexp.MustCompile(`recorded: decision (\S+)`).FindStringSubmatch(out)[1]
		if err := Decision(f.inv(f.sessionEnv(), "red\n"), DecisionOptions{Close: id}); reasonOf(err) != ReasonBoardArriving {
			t.Errorf("a watcher reads %v, a close: %v", reads, err)
		}
		if d, err := state.ReadDecision(shared, id); err != nil || !d.Open() {
			t.Errorf("a watcher reads %v: closed at %v, %v", reads, d.ClosedAt, err)
		}
	}
}

// TestWhatIsMissingBesideAWatcher: a watcher that has read the board to its end
// learns nothing of a line that is lost, so a refusal asks the server itself,
// once, and a command that finds what it was given asks nothing.
func TestWhatIsMissingBesideAWatcher(t *testing.T) {
	t.Parallel()
	first, second := boardItem("00000000000000aa", "01", "First"), boardItem("00000000000000bb", "02", "Second")
	for name, tc := range map[string]struct {
		answers answer
		behind  bool
	}{
		"nothing is new":            {changesDoc(t, "1", false), false},
		"what this machine pushed":  {changesDoc(t, "2", false, first), false},
		"a change that is not here": {changesDoc(t, "2", false, second), true},
		"more than one answer":      {changesDoc(t, "2", true, first), true},
		"the server is away":        {awayAnswer(), true},
		"the server says nothing":   {answer{hangs: true}, true},
		"the server keeps no board": {answer{errObj: &protocol.ErrorObject{Code: protocol.CodeConfig, Message: "none", Details: map[string]string{"reason": protocol.ReasonServerLacksBoard}}}, false},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			f := newFixture(t)
			f.boardBudget = 5 * time.Second
			place := f.withServedBoard(t)
			f.rec.on("board changes", changesDoc(t, "1", false, first))
			f.workItem(t, WorkItemOptions{}, "", "list")
			x, err := boardexchange.Take(place, nil, nil)
			if err != nil {
				t.Fatal(err)
			}
			defer x.Release()
			if tc.answers.hangs {
				f.boardBudget = 50 * time.Millisecond
			}
			f.rec.on("board changes", tc.answers)
			asked := f.rec.count()
			f.workItem(t, WorkItemOptions{}, "", "show", "1")
			if got := f.rec.count(); got != asked {
				t.Errorf("a command that found its work item asked the server: %s", f.verbs())
			}
			err = WorkItem(f.inv(f.sessionEnv(), "", "show", "41"), WorkItemOptions{})
			if reasonOf(err) != ReasonNoSuchWorkItem || strings.Contains(err.Error(), ". "+boardBehind+boardLastCame) != tc.behind {
				t.Errorf("behind %v: %v", tc.behind, err)
			}
			if got := f.rec.count(); got != asked+1 {
				t.Errorf("the refusal asked %d times: %s", got-asked, f.verbs())
			}
		})
	}
}
