package workitem

import (
	"os"
	"path/filepath"
	"strconv"
	"testing"
)

// The board's state (work item 501, ADR 0047) is read from the names of
// its change files, which works only while the store never writes a name
// twice: each of these changes adds a name of its own, and so moves the
// state, and what file sync puts beside the changes does not.
func TestStateMovesWithEveryChange(t *testing.T) {
	t.Parallel()
	folder := filepath.Join(t.TempDir(), "board")
	empty, err := State(folder)
	if err != nil {
		t.Fatalf("State of a folder not made yet: %v", err)
	}
	s := Store{Folder: folder}
	seen := map[string]bool{empty: true}
	step := func(what string, write func(b *Board) error) {
		t.Helper()
		b, err := Read(folder)
		if err != nil {
			t.Fatal(err)
		}
		if err := write(b); err != nil {
			t.Fatalf("%s: %v", what, err)
		}
		got, err := State(folder)
		if err != nil {
			t.Fatal(err)
		}
		if seen[got] {
			t.Fatalf("%s: the state did not move", what)
		}
		seen[got] = true
	}
	var id string
	step("add", func(b *Board) error {
		var err error
		id, err = s.Add(b, Fields{Title: ptr("one"), List: ptr("wanting")}, Author{})
		return err
	})
	for i := range 5 {
		step("comment", func(b *Board) error { return s.Change(b.ByID(id), nil, "comment "+strconv.Itoa(i), Author{}) })
	}
	// What is said of a project, its requirements and its releases is under a
	// directory each.
	var project, release string
	step("project", func(b *Board) error {
		var err error
		project, err = s.AddProject(b, ProjectFields{Name: ptr("Lantern")}, Author{})
		return err
	})
	step("requirement", func(b *Board) error {
		_, err := s.AddRequirement(b, RequirementFields{Project: ptr(project), Label: ptr("R1"), Title: ptr("A note is everywhere")}, Author{})
		return err
	})
	step("release", func(b *Board) error {
		var err error
		release, err = s.AddRelease(b, ReleaseFields{Project: ptr(project), Name: ptr("1.0")}, Author{})
		return err
	})
	step("publish", func(b *Board) error {
		return s.ChangeRelease(b.Release(release), ReleaseFields{Published: ptr("2026-01-01")}, Author{})
	})
	step("lists", func(b *Board) error { return s.RenameList(b, List{Key: "wanting", Name: "Later"}, Author{}) })
	// The roadmap's order is a change file of its own, under roadmap/.
	var road string
	step("roadmap item", func(b *Board) error {
		var err error
		road, err = s.Add(b, Fields{Title: ptr("a goal"), List: ptr("wanting"), Kind: ptr(KindRoadmap)}, Author{})
		return err
	})
	step("roadmap order", func(b *Board) error { return s.SetOrder(b, []string{road}, Author{}) })
	if names, err := os.ReadDir(filepath.Join(folder, RoadmapDir)); err != nil || len(names) != 1 {
		t.Fatalf("the roadmap's order: %d files, %v; want one", len(names), err)
	}
	// Every change is a file of its own: none was written over another.
	files, err := os.ReadDir(filepath.Join(folder, ItemsDir, id))
	if err != nil {
		t.Fatal(err)
	}
	if len(files) != 6 {
		t.Fatalf("%d change files for six changes: the store wrote a name twice", len(files))
	}

	before, err := State(folder)
	if err != nil {
		t.Fatal(err)
	}
	for _, name := range []string{
		filepath.Join(folder, ".stfolder"),
		filepath.Join(folder, ItemsDir, id, ".syncthing.000000001-x.json.tmp"),
		filepath.Join(folder, ItemsDir, id, "~syncthing~000000001.json.tmp"),
		filepath.Join(folder, ListsDir, "notes.txt"),
	} {
		if err := os.WriteFile(name, []byte("x"), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	if err := os.Mkdir(filepath.Join(folder, ItemsDir, "not-an-id"), 0o700); err != nil {
		t.Fatal(err)
	}
	after, err := State(folder)
	if err != nil {
		t.Fatal(err)
	}
	if after != before {
		t.Fatal("a file that is no change moved the state")
	}
}
