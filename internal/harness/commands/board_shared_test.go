package commands

import (
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/harness/foldersync"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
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
	const why = BoardUnsharedWords + "the team's server keeps no board, and file sync cannot run here (syncthing is not on PATH). " +
		"Whoever runs the server updates it to 0.11.0 or later, and sessions that start after that share the board"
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
		"decision": func(inv Invocation) error {
			inv.Args = []string{"list", "1"}
			return Decision(inv, DecisionOptions{})
		},
	}
	f.syncMissing = "syncthing"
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
	f.syncMissing = ""
	for name := range commands {
		if got := run(name, false) + run(name, true); strings.Contains(got, "not shared") {
			t.Errorf("%s with Syncthing there = %q", name, got)
		}
	}
	f.syncMissing = "syncthing"
	m.AdapterCommand = []string{}
	f.writeMap(t, m)
	if got := run("work-item", false); !strings.HasPrefix(got, BoardUnsharedWords+"file sync cannot run here (syncthing is not on PATH), and the team is on no Brigade server") {
		t.Errorf("on another backend = %q", got)
	}
}
