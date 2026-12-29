package commands

import (
	"slices"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/harness/digest"
	"github.com/appshapes/brigade/internal/harness/foldersync"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/harness/state"
	"github.com/appshapes/brigade/internal/harness/workitem"
)

// TestABoardThatNobodyElseSeesSaysSo (work item 741): on a server that
// keeps no board and a machine with no Syncthing, every board command
// begins with it, --json has it in place of the note that names who has the
// board, and the work is done all the same. With Syncthing there, or a
// server that keeps the board, no word of it.
func TestABoardThatNobodyElseSeesSaysSo(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	m := f.byPID()
	m.AdapterCommand = []string{sessionmap.BundledRestCommand}
	m.BoardFolder, m.SyncAdapter, m.SyncRoot = foldersync.BoardPath(f.stateDir, fixtureTeamRef), "syncthing", t.TempDir()
	m.LabelOption = "alice@example.com"
	f.writeMap(t, m)
	const why = BoardUnsharedWords + "the team's server kept no board when this session started, and file sync cannot run here (syncthing is not on PATH). " +
		"Whoever runs the server updates it to 0.11.0 or later, and sessions that start after that share the board"
	// Nothing was looked for in this command's own PATH: the hook's is the
	// watcher's, and what it found is in the map.
	commands := map[string]func(inv Invocation) error{
		"work-item": func(inv Invocation) error {
			inv.Args = []string{"list"}
			return WorkItem(inv, WorkItemOptions{})
		},
		"roadmap": func(inv Invocation) error { return Roadmap(inv, RoadmapOptions{}) },
		"project": func(inv Invocation) error {
			inv.Args = []string{"list"}
			return Project(inv, ProjectOptions{})
		},
		"page": func(inv Invocation) error {
			inv.Args = []string{"page"}
			return WorkItem(inv, WorkItemOptions{NoOpen: true})
		},
		"decision": func(inv Invocation) error {
			inv.Args = []string{"list", "1"}
			return Decision(inv, DecisionOptions{})
		},
	}
	missing := func(program string) {
		m.SyncMissing = program
		f.writeMap(t, m)
	}
	missing("syncthing")
	if got := f.workItem(t, WorkItemOptions{}, "First\n", "add"); !strings.HasPrefix(got, why+"\n") || !strings.Contains(got, "added: 1") {
		t.Fatalf("add = %q", got)
	}
	// The description alone is what a caller edits: nothing stands before it.
	if got := f.workItem(t, WorkItemOptions{Description: true}, "", "show", "1"); strings.Contains(got, "not shared") {
		t.Errorf("show --description = %q", got)
	}
	run := func(name string, asJSON bool) string {
		t.Helper()
		f.out.Reset()
		inv := f.inv(f.sessionEnv(), "")
		inv.JSON = asJSON
		if err := commands[name](inv); err != nil {
			t.Fatalf("%s: %v", name, err)
		}
		return f.out.String()
	}
	for name := range commands {
		if got := run(name, false); !strings.HasPrefix(got, why+"\n") {
			t.Errorf("%s = %q", name, got)
		}
		if got := run(name, true); !strings.Contains(got, `"note":"`+why+";") || strings.Contains(got, "every teammate's machine") {
			t.Errorf("%s --json = %s", name, got)
		}
	}
	missing("")
	for name := range commands {
		if got := run(name, false) + run(name, true); strings.Contains(got, "not shared") {
			t.Errorf("%s with Syncthing there = %q", name, got)
		}
	}
	m.SyncMissing = "syncthing"
	m.AdapterCommand = []string{}
	f.writeMap(t, m)
	if got := run("work-item", false); !strings.HasPrefix(got, BoardUnsharedWords+"file sync cannot run here (syncthing is not on PATH), and the team is on no Brigade server") {
		t.Errorf("on another backend = %q", got)
	}
}

// TestWhoIsToldOfABoardOnlyThisMachineHas: a person who is told of a work
// item is not sent to a command that finds another one, or none, on theirs.
func TestWhoIsToldOfABoardOnlyThisMachineHas(t *testing.T) {
	t.Parallel()
	it := &workitem.Item{Number: 3, Title: "Pay twice"}
	who, route := workitem.Author{Member: "alice@example.com"}, digest.Delivery{How: state.SentSession}
	for _, alone := range []bool{false, true} {
		for _, own := range []bool{false, true} {
			if lines := noteLines(&workItemNoteResult{For: "bob@example.com", Own: own}, boardReach{alone: alone}); slices.Contains(lines, workItemNoteRead) == alone {
				t.Errorf("alone %v, own %v: %q", alone, own, lines)
			}
		}
		assigned, _ := givenMessage(given{items: []*workitem.Item{it}}, who, route, boardReach{alone: alone})
		noted, _ := noteMessage(it, who, "Look", route, boardReach{alone: alone})
		for _, body := range []string{assigned, noted} {
			if strings.Contains(body, "brigade work-item show 3") == alone || !strings.Contains(body, "3 Pay twice") {
				t.Errorf("alone %v: %s", alone, body)
			}
		}
	}
}
