package commands

import (
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
)

// putThere writes a work item that came from a board in another tool.
func putThere(t *testing.T, folder, id, number, board, boardID, stands string) {
	t.Helper()
	path := filepath.Join(folder, "items", id, "000000001-1767225610000-"+id[8:]+".json")
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		t.Fatal(err)
	}
	text := `{"v":1,"item":"` + id + `","seq":1,"at":"2026-01-01T00:00:10Z","set":{"number":` + number + `,"title":"From there","list":"todo",` +
		`"elsewhere":{"tool":"trello","id":"c` + number + `","board":"` + board + `","board_id":"` + boardID + `","stands":"` + stands + `"}},"theirs":{"tool":"trello"}}`
	if err := os.WriteFile(path, []byte(text), 0o600); err != nil {
		t.Fatal(err)
	}
}

func (f *fixture) ontoRefused(opts WorkItemOptions, args ...string) error {
	return WorkItem(f.inv(f.sessionEnv(), "", args...), opts)
}

// TestWorkItemOnto says that work goes on a board in another tool too, or
// that it stays here alone (work item 762).
func TestWorkItemOnto(t *testing.T) {
	f := newFixture(t)
	folder := f.withBoard(t)
	f.workItem(t, WorkItemOptions{}, "One\n", "add")
	none := "none"

	// With no board there, only the word to stay here is one.
	err := f.ontoRefused(WorkItemOptions{}, "onto", "1", "Ferry app")
	if reasonOf(err) != ReasonNoSuchBoard {
		t.Errorf("without a board there: %v", err)
	}
	if !strings.Contains(err.Error(), "and none is on any") {
		t.Errorf("without a board there: %v", err)
	}

	putThere(t, folder, "00000000000000f1", "101", "Ferry app", "board1", "open")
	putThere(t, folder, "00000000000000f2", "102", "Quays", "board2", "open")
	putThere(t, folder, "00000000000000f3", "103", "quays", "board3", "open")
	putThere(t, folder, "00000000000000f4", "104", "Let go of", "board4", "let go")

	for _, step := range []struct {
		opts       WorkItemOptions
		stdin      string
		args, want string
	}{
		{WorkItemOptions{}, "", "onto|1|ferry APP", "goes on Ferry app too: 1 \"One\"\nthe team's server makes its card on Ferry app now; if no owner of the team lets changes go there yet, it makes none: say this again once one does\n"},
		{WorkItemOptions{}, "", "onto|1|board1", "goes on Ferry app too: 1 \"One\"\n"},
		{WorkItemOptions{}, "", "show|1", "\nmeant for: Ferry app, and has no card there yet\n"},
		{WorkItemOptions{}, "", "onto|1|none", "stays here alone: 1 \"One\"\n"},
		{WorkItemOptions{}, "", "onto|1|none", "unchanged: 1 \"One\" stays here alone already\n"},
		{WorkItemOptions{}, "", "show|1", "\nstays here alone: yes\n"},
		{WorkItemOptions{}, "", "onto|1|board3", "goes on quays too: 1 \"One\"\n"},
		{WorkItemOptions{Onto: new("Ferry app")}, "Two\n", "add", "\nmeant for: Ferry app, and has no card there yet\nthe team's server makes its card"},
		{WorkItemOptions{Onto: &none}, "Three\n", "add", "\nstays here alone: yes\n"},
	} {
		if got := f.workItem(t, step.opts, step.stdin, strings.Split(step.args, "|")...); !strings.Contains(got, step.want) {
			t.Errorf("%s = %q, want %q in it", step.args, got, step.want)
		}
	}
	// Its files go along (work item 799): one that has any says how many.
	path := filepath.Join(folder, "items", "00000000000000f5", "000000001-1767225610000-000000f5.json")
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		t.Fatal(err)
	}
	file := func(id string) string {
		return `{"id":"` + strings.Repeat(id, 16) + `","name":"` + id + `.png","size":12,"kind":"image/png","print":"sha256:` + strings.Repeat(id, 64) + `"}`
	}
	text := `{"v":1,"item":"00000000000000f5","seq":1,"at":"2026-01-01T00:00:10Z","set":{"number":90,"title":"With files","list":"todo"},"files":[` + file("a") + `,` + file("b") + `]}`
	if err := os.WriteFile(path, []byte(text), 0o600); err != nil {
		t.Fatal(err)
	}
	const along = "\nwhere an owner of the team lets files go there, all files of this work item go onto the card too, 2 now, and everybody who can read that board can open them\n"
	if got := f.workItem(t, WorkItemOptions{}, "", "onto", "90", "Ferry app"); !strings.Contains(got, along) {
		t.Errorf("onto with two files = %q, want %q in it", got, along)
	}
	if got := f.workItem(t, WorkItemOptions{}, "", "onto", "90", "none"); strings.Contains(got, "onto the card") {
		t.Errorf("one that stays here speaks of its files: %q", got)
	}
	if got := f.workItem(t, WorkItemOptions{}, "", "show", "101"); strings.Contains(got, "meant for:") {
		t.Errorf("what has its card there is said to wait for one:\n%s", got)
	}

	f.roadmap(t, RoadmapOptions{}, "A goal\n", "add")
	for _, step := range []struct {
		args, reason, says string
	}{
		{"onto|1|Quays", ReasonNoSuchBoard, "name it by its id; the boards are Quays (board2), quays (board3)"},
		{"onto|1|Let go of", ReasonNoSuchBoard, "the boards are Ferry app (board1), Quays (board2), quays (board3)"},
		{"onto|101|Ferry app", ReasonHasACard, "has its card on Trello already"},
		{"onto|101|none", ReasonHasACard, ""},
		{"onto|107|Ferry app", ReasonIsRoadmapItem, ""},
		{"onto|41|Ferry app", ReasonNoSuchWorkItem, ""},
		{"onto|1", "", "names one work item"},
		{"onto|1|Ferry|app", "", "names one work item"},
		{"onto", "", "names one work item"},
	} {
		err := f.ontoRefused(WorkItemOptions{}, strings.Split(step.args, "|")...)
		if err == nil || reasonOf(err) != step.reason || !strings.Contains(err.Error(), step.says) {
			t.Errorf("%s = %v, want %q in it", step.args, err, step.says)
		}
	}
	if err := f.ontoRefused(WorkItemOptions{Onto: &none}, "show", "1"); err == nil || !strings.Contains(err.Error(), "takes no --onto") {
		t.Errorf("show --onto = %v", err)
	}
}

// TestWorkItemListOfABoardThere narrows a listing to the work of one board in
// another tool (work item 764).
func TestWorkItemListOfABoardThere(t *testing.T) {
	f := newFixture(t)
	folder := f.withBoard(t)
	f.workItem(t, WorkItemOptions{}, "One\n", "add")
	name, none := "ferry APP", "none"

	err := f.ontoRefused(WorkItemOptions{Onto: &name}, "list")
	if reasonOf(err) != ReasonNoSuchBoard || !strings.Contains(err.Error(), "and none is from any") {
		t.Errorf("without a board there: %v", err)
	}

	putThere(t, folder, "00000000000000f1", "101", "Ferry app", "board1", "open")
	putThere(t, folder, "00000000000000f2", "102", "Quays", "board2", "open")
	putThere(t, folder, "00000000000000f3", "103", "quays", "board3", "open")
	putThere(t, folder, "00000000000000f4", "104", "Let go of", "board4", "let go")
	all := []string{"1", "101", "102", "103", "104"}
	for onto, want := range map[string][]string{
		"ferry APP": {"101"}, "board3": {"103"}, "Quays": {"102", "103"}, "let go of": {"104"}, none: {"1"},
	} {
		got := f.workItem(t, WorkItemOptions{Onto: &onto}, "", "list")
		for _, number := range all {
			if is := strings.Contains(got, "  "+number+"  "); is != slices.Contains(want, number) {
				t.Errorf("list --onto %s: %s is there: %t\n%s", onto, number, is, got)
			}
		}
	}

	wrong := "Crew rota"
	err = f.ontoRefused(WorkItemOptions{Onto: &wrong}, "list")
	if reasonOf(err) != ReasonNoSuchBoard || !strings.Contains(err.Error(), "there is work from Ferry app, Let go of, Quays, quays") {
		t.Errorf("a board that is not there: %v", err)
	}
}
