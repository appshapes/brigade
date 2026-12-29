package commands

import (
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/harness/workitem"
)

func TestReleases(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	none, with := ProjectOptions{}, WorkItemOptions{}
	f.say(t, Project, none, "", "add", "Lantern")
	f.say(t, Requirement, none, "A note is on every machine", "add", "Lantern")
	f.say(t, Requirement, none, "Only members read", "add", "Lantern")
	hasAll(t, f.say(t, Release, none, "", "Lantern"), "Lantern has no release: brigade release add Lantern <name> adds one")
	hasAll(t, f.say(t, Release, ProjectOptions{Published: ptrTo("2026-01-02")}, "", "add", "Lantern", "1.0"), `added: the release "Lantern 1.0", out since 2026-01-02`)
	hasAll(t, f.say(t, Release, none, "", "add", "Lantern", "1.1"), `added: the release "Lantern 1.1", not out`)
	f.say(t, Release, none, "", "add", "Lantern", "1.2")
	hasAll(t, f.say(t, Release, ProjectOptions{Line: ptrTo("server")}, "", "add", "Lantern", "1.2"), `added: the release "Lantern server 1.2", not out`)
	if got := f.refused(t, Release(f.inv(f.sessionEnv(), "", "show", "Lantern", "1.2"), none)); !strings.HasPrefix(got, `invalid_input which_release: two lines of Lantern have a release of that name: name it with its line before it, "1.2" or "server 1.2"`) {
		t.Errorf("one name on two lines: %s", got)
	}
	for _, title := range []string{"Sync", "Lock", "Page", "Waiter"} {
		f.workItem(t, with, title, "add")
	}
	f.workItem(t, with, "", "serves", "1", "Lantern", "R1")
	f.workItem(t, with, "", "serves", "2", "Lantern", "R2")
	for _, n := range []string{"1", "2", "3"} {
		hasAll(t, f.workItem(t, with, "", "release", n, "Lantern", "1.1"), " goes out in Lantern 1.1\n")
	}
	f.say(t, Requirement, ProjectOptions{Since: ptrTo("before")}, "", "mark", "Lantern", "R2", "holds")
	hasAll(t, f.workItem(t, WorkItemOptions{Releases: []string{"1.1"}}, "", "waits", "4"), `waits: 4 "Waiter" waits on Lantern 1.1`)
	hasAll(t, f.say(t, Requirement, ProjectOptions{Since: ptrTo("1.1")}, "", "mark", "Lantern", "R1", "holds"), "marked: Lantern R1 holds, since Lantern 1.1, which is not out: said ahead")
	hasAll(t, f.say(t, Requirement, none, "", "show", "Lantern", "R1"), "    said ahead: holds, since Lantern 1.1 (said ", "    nobody has said whether it holds\n")
	f.workItem(t, with, "", "move", "1", "done")

	// Nothing comes out before each thing that is not done has a place.
	publish := func(o ProjectOptions) error {
		f.out.Reset()
		return Release(f.inv(f.sessionEnv(), "", "publish", "Lantern", "1.1"), o)
	}
	if got := f.refused(t, publish(none)); !strings.HasPrefix(got, `conflict unfinished: work that is to go out in "Lantern 1.1" is not done: 2 "Lock" (Todo); 3 "Page" (Todo). Say where it goes`) {
		t.Errorf("publish: %s", got)
	}
	if err := publish(ProjectOptions{Unfinished: ptrTo("server 1.2")}); err != nil {
		t.Fatal(err)
	}
	hasAll(t, f.out.String(),
		"published: \"Lantern 1.1\", with 1 work item\nto go out in \"Lantern server 1.2\" now: 2, 3\n4 waited on it and waits on nothing now\n",
		"said ahead of it, and confirmed by nobody. Is each so now? Ask your user, or whoever knows: that the release is out, or its work done, does not show it.\n  Lantern R1 \"A note is on every machine\": holds (said ",
		"  of those they say are so: brigade release confirm Lantern 1.1 <label>… (--all when they said it of every one)",
		"in doubt: Lantern R2 \"Only members read\", of which somebody said that it holds: 2 \"Lock\" is not to go out in Lantern 1.1 any more\n")
	// That it came out makes nothing true by itself.
	hasAll(t, f.say(t, Requirement, none, "", "show", "Lantern", "R1"), "    nobody has said whether it holds\n")
	hasAll(t, f.say(t, Release, ProjectOptions{All: true}, "", "confirm", "Lantern", "1.1"), "confirmed: Lantern R1 holds, since Lantern 1.1 (version ")
	hasAll(t, f.say(t, Requirement, none, "", "show", "Lantern", "R1"), "    holds, since Lantern 1.1 (said ")
	hasAll(t, f.say(t, Release, ProjectOptions{All: true}, "", "confirm", "Lantern", "1.1"), "unchanged: nothing that was said ahead of")
	if got := f.say(t, Release, none, "", "list", "Lantern"); got != "RELEASE     OUT         WORK ITEMS           TO CONFIRM\n1.0         2026-01-02  0 carried            -\n1.1         2026-09-02  1 carried            -\n"+
		"1.2         no          0 to go out, 0 done  -\nserver 1.2  no          2 to go out, 0 done  -\n" {
		t.Errorf("the releases:\n%s", got)
	}

	// What it carried is off the board, until it is opened again.
	list := func(o WorkItemOptions) string { return f.workItem(t, o, "", "list") }
	if got := list(WorkItemOptions{}); strings.Contains(got, "Sync") {
		t.Errorf("a work item that is out is on the board:\n%s", got)
	}
	hasAll(t, list(WorkItemOptions{Closed: true}), "Sync")
	hasAll(t, f.workItem(t, with, "", "show", "1"), "  release: out in Lantern 1.1\n")
	f.workItem(t, with, "", "move", "1", "doing")
	f.workItem(t, with, "", "move", "1", "done")
	hasAll(t, list(WorkItemOptions{}), "Lantern 1.1 came out with it before it was opened again")
	hasAll(t, f.say(t, Release, none, "", "show", "Lantern", "1.1"), "\nit carried:\n  1 \"Sync\"\n", "\nopened again since it carried them:\n  1 \"Sync\"\n")
	hasAll(t, f.say(t, Release, ProjectOptions{Not: true}, "", "carried", "Lantern", "1.1", "1"), `said: "Lantern 1.1" came out without 1`)
	hasAll(t, list(WorkItemOptions{}), "Lantern 1.1 came out without it")
	hasAll(t, f.say(t, Release, none, "", "carried", "Lantern", "1.1", "1"), `said: "Lantern 1.1" carried 1`)
	hasAll(t, f.say(t, Release, none, "", "carried", "Lantern", "1.1", "1"), "unchanged: ")

	// Work that is put off is to go out in nothing.
	f.workItem(t, with, "", "later", "3")
	if it := readBoard(t, folder).ByNumber(3)[0]; len(it.Releases) != 0 {
		t.Errorf("put off, and still to go out in %v", it.Releases)
	}
	f.workItem(t, WorkItemOptions{Releases: []string{"Lantern server 1.2"}}, "", "waits", "4")
	hasAll(t, f.say(t, Release, none, "", "drop", "Lantern", "server 1.2"), "to go out in it, and in none now unless they name another: 2\n", "4 waited on it: ask whether it is still needed")
	hasAll(t, f.say(t, Release, none, "", "drop", "Lantern", "1.1"), "in doubt: Lantern R1", "the release Lantern 1.1, which it was said of, was dropped")
	id := readBoard(t, folder).Releases(readBoard(t, folder).Projects()[0].ID)[1].ID
	hasAll(t, f.say(t, Release, ProjectOptions{Back: true}, "", "drop", "Lantern", id), `taken back: "Lantern 1.1"`)
	hasAll(t, f.say(t, Release, ProjectOptions{Published: ptrTo("2026-01-05")}, "", "publish", "Lantern", "1.1"), `published: "Lantern 1.1" came out on 2026-01-05`)
	hasAll(t, f.say(t, Release, none, "", "rename", "Lantern", "1.1", "1.1.0"), `renamed: "Lantern 1.1" is now "1.1.0"`)
}

func TestReleaseRefusals(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	f.withBoard(t)
	none := ProjectOptions{}
	f.say(t, Project, none, "", "add", "Lantern")
	f.say(t, Requirement, none, "One", "add", "Lantern")
	f.say(t, Release, ProjectOptions{Published: ptrTo("2026-01-02")}, "", "add", "Lantern", "1.0")
	f.say(t, Release, none, "", "add", "Lantern", "1.1")
	f.workItem(t, WorkItemOptions{}, "Sync", "add")
	ahead := f.inv(nil, "").Deps.now().Add(72 * time.Hour).Format(time.DateOnly)
	for _, tc := range []struct {
		opts ProjectOptions
		args []string
		want string
	}{
		{none, nil, "usage "},
		{none, []string{"Lamp"}, "not_found no_such_project"},
		{none, []string{"show", "Lantern"}, "usage "},
		{none, []string{"show", "Lantern", "2.0"}, "not_found no_such_release"},
		{none, []string{"add", "Lantern", "1.1"}, "invalid_input name_taken"},
		{none, []string{"rename", "Lantern", "1.1", "1.0"}, "invalid_input name_taken"},
		{none, []string{"add", "Lantern", "2026-01-02"}, "invalid_input name_form"},
		{none, []string{"add", "Lantern", "before"}, "invalid_input name_form"},
		{none, []string{"add", "Lantern", "1.0,1.1"}, "invalid_input name_form"},
		{none, []string{"add", "Lantern", strings.Repeat("x", workitem.MaxReleaseChars+1)}, "invalid_input too_long"},
		{ProjectOptions{Published: ptrTo("today")}, []string{"add", "Lantern", "2.0"}, "invalid_input day_form"},
		{ProjectOptions{Published: &ahead}, []string{"publish", "Lantern", "1.1"}, "invalid_input day_ahead"},
		{ProjectOptions{Unfinished: ptrTo("1.0")}, []string{"publish", "Lantern", "1.1"}, "invalid_input not_out"},
		{none, []string{"confirm", "Lantern", "1.0"}, "usage "},
		{ProjectOptions{All: true}, []string{"confirm", "Lantern", "1.0", "R1"}, "usage "},
		{ProjectOptions{All: true}, []string{"confirm", "Lantern", "1.1"}, "invalid_input not_out"},
		{none, []string{"confirm", "Lantern", "1.0", "R1"}, "not_found no_such_mark"},
		{none, []string{"carried", "Lantern", "1.1", "1"}, "invalid_input not_out"},
		{none, []string{"carried", "Lantern", "1.0", "1"}, "invalid_input not_done"},
		{none, []string{"carried", "Lantern", "1.0", "9"}, "not_found no_such_work_item"},
		{ProjectOptions{Not: true}, []string{"publish", "Lantern", "1.1"}, "usage : release publish takes no --not"},
	} {
		if got := f.refused(t, Release(f.inv(f.sessionEnv(), "", tc.args...), tc.opts)); !strings.HasPrefix(got, tc.want) {
			t.Errorf("%v: %s, want %s", tc.args, got, tc.want)
		}
	}
	for _, tc := range []struct {
		opts WorkItemOptions
		args []string
		want string
	}{
		{WorkItemOptions{}, []string{"release", "1", "Lantern", "1.0"}, "invalid_input not_out"},
		{WorkItemOptions{}, []string{"release", "1", "Lantern"}, "usage "},
		{WorkItemOptions{Releases: []string{"2.0"}}, []string{"waits", "1"}, "not_found no_such_release"},
		{WorkItemOptions{Releases: []string{"1.1"}}, []string{"waits", "1", "none"}, "invalid_input none_alone"},
		{WorkItemOptions{Releases: []string{"1.1"}}, []string{"close", "1", "done"}, "usage "},
	} {
		if got := f.refused(t, WorkItem(f.inv(f.sessionEnv(), "", tc.args...), tc.opts)); !strings.HasPrefix(got, tc.want) {
			t.Errorf("%v: %s, want %s", tc.args, got, tc.want)
		}
	}
	f.workItem(t, WorkItemOptions{}, "", "later", "1")
	if got := f.refused(t, WorkItem(f.inv(f.sessionEnv(), "", "release", "1", "Lantern", "1.1"), WorkItemOptions{})); !strings.HasPrefix(got, "invalid_input not_on_the_lists") {
		t.Errorf("a release for what is put off: %s", got)
	}
	if got := f.refused(t, Requirement(f.inv(f.sessionEnv(), "", "mark", "Lantern", "R1", "holds"), ProjectOptions{Since: ptrTo("2.0")})); !strings.HasPrefix(got, "not_found no_such_release") {
		t.Errorf("since a release the board has not: %s", got)
	}
}

// TestReleaseTellsWhatItTurned holds that an act says how a requirement reads
// after it, where that is not what the act said of it.
func TestReleaseTellsWhatItTurned(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	f.withBoard(t)
	none, day := ProjectOptions{}, func(d string) ProjectOptions { return ProjectOptions{Published: &d} }
	since := func(names string) ProjectOptions { return ProjectOptions{Since: &names} }
	f.say(t, Project, none, "", "add", "Lantern")
	for range 3 {
		f.say(t, Requirement, none, "A note is everywhere", "add", "Lantern")
	}
	for _, name := range []string{"1.0", "2.0", "3.0"} {
		f.say(t, Release, none, "", "add", "Lantern", name)
	}

	// Said ahead of a release, over a mark of today.
	f.say(t, Requirement, none, "", "mark", "Lantern", "R1", "does-not-hold")
	if got := f.say(t, Requirement, since("1.0"), "", "mark", "Lantern", "R1", "holds"); strings.Contains(got, "of a later day") {
		t.Errorf("a mark said ahead has the ending of one of an older day:\n%s", got)
	}
	// Of two that name the release the last one said is confirmed.
	f.say(t, Requirement, since("1.0,2.0"), "", "mark", "Lantern", "R2", "holds")
	f.say(t, Requirement, since("2.0"), "", "mark", "Lantern", "R2", "does-not-hold")
	hasAll(t, f.say(t, Release, day("2026-01-05"), "", "publish", "Lantern", "2.0"), `R2`)
	hasAll(t, f.say(t, Release, none, "", "confirm", "Lantern", "2.0", "R2"), "confirmed: Lantern R2 does not hold")
	// One that is confirmed and is of an older day than another says so.
	f.say(t, Release, day("2026-01-04"), "", "publish", "Lantern", "1.0")
	hasAll(t, f.say(t, Release, ProjectOptions{All: true}, "", "confirm", "Lantern", "1.0"), "confirmed: Lantern R1 holds, since Lantern 1.0; today it ")
	// Said of a release that was dropped, it is so never.
	f.say(t, Requirement, since("1.0,3.0"), "", "mark", "Lantern", "R3", "holds")
	f.say(t, Release, none, "", "drop", "Lantern", "3.0")
	hasAll(t, f.say(t, Release, ProjectOptions{All: true}, "", "confirm", "Lantern", "1.0"), `left: Lantern R3 holds was said of "Lantern 3.0" too, which was dropped`)
	// Another day turns what was said of it.
	f.say(t, Requirement, since("1.0"), "", "mark", "Lantern", "R3", "does-not-hold")
	f.say(t, Requirement, since("2.0"), "", "mark", "Lantern", "R3", "holds")
	hasAll(t, f.say(t, Release, day("2026-01-03"), "", "publish", "Lantern", "2.0"), "turned: Lantern R3 no longer holds now, where it holds before")
}

// What was said ahead of a requirement that was dropped or replaced since is
// not asked: to confirm it would take the requirement up again. Its label does.
func TestWhatIsGivenUpIsNotConfirmedWithTheRest(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	f.withBoard(t)
	none, with := ProjectOptions{}, "1.4"
	f.say(t, Project, none, "", "add", "Lantern")
	for range 3 {
		f.say(t, Requirement, none, "A note is everywhere", "add", "Lantern")
	}
	f.say(t, Release, none, "", "add", "Lantern", "1.4")
	for _, label := range []string{"R1", "R2", "R3"} {
		f.say(t, Requirement, ProjectOptions{Since: &with}, "", "mark", "Lantern", label, "holds")
	}
	f.say(t, Requirement, none, "", "mark", "Lantern", "R1", "dropped")
	f.say(t, Requirement, none, "", "mark", "Lantern", "R2", "holds")
	f.say(t, Requirement, ProjectOptions{Demand: true}, "Something else", "edit", "Lantern", "R2")
	f.say(t, Requirement, none, "", "mark", "Lantern", "R4", "holds")
	for _, got := range []string{
		f.say(t, Release, none, "", "publish", "Lantern", "1.4"),
		f.say(t, Release, none, "", "show", "Lantern", "1.4"),
		f.say(t, Release, ProjectOptions{All: true}, "", "confirm", "Lantern", "1.4"),
	} {
		if !strings.Contains(got, "Lantern R3") || strings.Contains(got, "Lantern R1") || strings.Contains(got, "Lantern R2") {
			t.Errorf("only R3 is to confirm:\n%s", got)
		}
	}
	hasAll(t, f.say(t, Release, none, "", "confirm", "Lantern", "1.4", "R1"), "confirmed: Lantern R1 holds, since Lantern 1.4")
}

// TestReleaseNotes: a release's notes are written, corrected and removed as the
// opening text of a project is, and a listing says only that there are some.
func TestReleaseNotes(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	none := ProjectOptions{}
	const notes = "**Who must act:** nobody.\n\n## New\n\n- A note is on every machine\n"
	release := func() *workitem.Release { return readBoard(t, folder).AllReleases()[0] }
	f.say(t, Project, none, "", "add", "Lantern")
	f.say(t, Release, none, "", "add", "Lantern", "1.0")
	if got := f.say(t, Release, none, "", "show", "Lantern", "1.0"); strings.Contains(got, "notes") {
		t.Errorf("a release that never had notes speaks of them:\n%s", got)
	}

	// Before it is out, as well as after.
	hasAll(t, f.say(t, Release, none, notes, "notes", "Lantern", "1.0"), `written: the notes of "Lantern 1.0"`)
	hasAll(t, f.say(t, Release, none, notes, "notes", "Lantern", "1.0"), "unchanged: the notes of \"Lantern 1.0\" already read so")
	file := filepath.Join(t.TempDir(), "notes.md")
	if err := os.WriteFile(file, []byte("# Out\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	hasAll(t, f.say(t, Release, ProjectOptions{NotesFile: &file}, "", "publish", "Lantern", "1.0"), `published: "Lantern 1.0", with 0 work items`, "written: its notes")
	if r := release(); r.Notes.Text != "# Out" || !r.Out() || len(r.Notes.Beside) > 0 {
		t.Errorf("published with its notes: %+v", r.Notes)
	}
	f.workItem(t, WorkItemOptions{}, "Sync", "add")
	f.workItem(t, WorkItemOptions{}, "", "move", "1", "done")
	f.say(t, Release, none, "", "carried", "Lantern", "1.0", "1")
	version := release().Notes.Version
	got := f.say(t, Release, none, "", "show", "Lantern", "1.0")
	hasAll(t, got, "# Out", "version of the notes: "+version, "it carried:")
	if strings.Index(got, "# Out") > strings.Index(got, "it carried:") {
		t.Errorf("the notes stand below what it carried:\n%s", got)
	}
	// Published already: the file has only the notes to give.
	if err := os.WriteFile(file, []byte(notes), 0o600); err != nil {
		t.Fatal(err)
	}
	hasAll(t, f.say(t, Release, ProjectOptions{NotesFile: &file}, "", "publish", "Lantern", "1.0"), "is out since", "written: its notes")
	hasAll(t, f.say(t, Release, ProjectOptions{NotesFile: &file}, "", "publish", "Lantern", "1.0"), "unchanged: ")

	// The listing says that there are notes, and leaves out what they say.
	f.out.Reset()
	inv := f.inv(f.sessionEnv(), "", "Lantern")
	inv.JSON = true
	if err := Release(inv, none); err != nil {
		t.Fatal(err)
	}
	if listed := f.out.String(); !strings.Contains(listed, `"has_notes":true`) || strings.Contains(listed, "Who must act") {
		t.Errorf("the listing:\n%s", listed)
	}

	// An edit made from a version that stands no more is refused.
	if got := f.refused(t, Release(f.inv(f.sessionEnv(), "Other.", "notes", "Lantern", "1.0"), ProjectOptions{Over: &version})); !strings.HasPrefix(got, "conflict text_changed: the text of the notes of \"Lantern 1.0\" was changed since") {
		t.Errorf("over an earlier version: %s", got)
	}
	// Two at once are both kept, and settled by who read both.
	r := release()
	store := workitem.Store{Folder: folder}
	for _, text := range []string{"Dana's.", "Sam's."} {
		if err := store.ChangeRelease(r, workitem.ReleaseFields{Notes: &text}, workitem.Author{Member: "sam@example.com"}); err != nil {
			t.Fatal(err)
		}
	}
	hasAll(t, f.say(t, Release, none, "", "show", "Lantern", "1.0"), "has another text of its notes too, written at the same time", "brigade release show Lantern 1.0 --beside")
	got = f.say(t, Release, ProjectOptions{Beside: true}, "", "show", "Lantern", "1.0")
	hasAll(t, got, "Dana's.", "Sam's.", "brigade release notes Lantern 1.0 --settle ")
	_, rest, _ := strings.Cut(got, "--settle ")
	settles, _, _ := strings.Cut(rest, " ")
	hasAll(t, f.say(t, Release, ProjectOptions{Settle: &settles}, "Both.", "notes", "Lantern", "1.0"), "written: ")
	if r := release(); r.Notes.Text != "Both." || len(r.Notes.Beside) > 0 {
		t.Errorf("settled: %+v", r.Notes)
	}
	hasAll(t, f.say(t, Release, ProjectOptions{None: true}, "", "notes", "Lantern", "1.0"), "removed: the notes of")
	hasAll(t, f.say(t, Release, ProjectOptions{None: true}, "", "notes", "Lantern", "1.0"), `unchanged: "Lantern 1.0" has no notes`)

	// One removes them while another writes them anew: each command that speaks of the notes says that there is a text still.
	f.say(t, Release, none, "First.", "notes", "Lantern", "1.0")
	r = release()
	for _, text := range []string{"Dana's edit.", ""} {
		if err := store.ChangeRelease(r, workitem.ReleaseFields{Notes: &text}, workitem.Author{Member: "sam@example.com"}); err != nil {
			t.Fatal(err)
		}
	}
	// Which of the two stands is a matter of their versions; the other one is beside it either way.
	const beside = "has another text of its notes too"
	if r := release(); !r.HasNotes() || len(r.Notes.Beside) != 1 {
		t.Fatalf("one of the two is lost: %+v", r.Notes)
	}
	if release().Notes.Text == "" {
		hasAll(t, f.say(t, Release, ProjectOptions{None: true}, "", "notes", "Lantern", "1.0"), "has no notes", beside)
	}
	for _, day := range []*string{nil, ptrTo("2026-01-02")} {
		if err := os.WriteFile(file, []byte("Third, of "+strconv.FormatBool(day != nil)), 0o600); err != nil {
			t.Fatal(err)
		}
		hasAll(t, f.say(t, Release, ProjectOptions{NotesFile: &file, Published: day}, "", "publish", "Lantern", "1.0"), "written: its notes", beside)
	}
}

// TestReleaseNotesRefusals: notes that are refused leave the release as it was,
// also when they come with its publishing.
func TestReleaseNotesRefusals(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	f.say(t, Project, ProjectOptions{}, "", "add", "Lantern")
	f.say(t, Release, ProjectOptions{}, "", "add", "Lantern", "1.0")
	file := func(text string) *string {
		path := filepath.Join(t.TempDir(), "notes.md")
		if err := os.WriteFile(path, []byte(text), 0o600); err != nil {
			t.Fatal(err)
		}
		return &path
	}
	secret := "The key is ghp_" + strings.Repeat("a1B2", 9) + "."
	missing := filepath.Join(t.TempDir(), "none.md")
	for name, c := range map[string]struct {
		opts  ProjectOptions
		stdin string
		args  []string
		want  string
	}{
		"empty":             {args: []string{"notes", "Lantern", "1.0"}, want: "invalid_input empty: "},
		"a secret":          {stdin: secret, args: []string{"notes", "Lantern", "1.0"}, want: "invalid_input secret_shaped: "},
		"too long":          {stdin: strings.Repeat("a", workitem.MaxNotesChars+1), args: []string{"notes", "Lantern", "1.0"}, want: "invalid_input too_long: "},
		"a secret's file":   {opts: ProjectOptions{NotesFile: file(secret)}, args: []string{"publish", "Lantern", "1.0"}, want: "invalid_input secret_shaped: "},
		"too long a file":   {opts: ProjectOptions{NotesFile: file(strings.Repeat("a", 5*workitem.MaxNotesChars))}, args: []string{"publish", "Lantern", "1.0"}, want: "invalid_input too_long: "},
		"an empty file":     {opts: ProjectOptions{NotesFile: file(" \n")}, args: []string{"publish", "Lantern", "1.0"}, want: "invalid_input empty: the --notes-file is empty; nothing was changed"},
		"no such file":      {opts: ProjectOptions{NotesFile: &missing}, args: []string{"publish", "Lantern", "1.0"}, want: "invalid_input unreadable_file: "},
		"a file with notes": {opts: ProjectOptions{NotesFile: file("One.")}, stdin: "One.", args: []string{"notes", "Lantern", "1.0"}, want: "usage : release notes takes no --notes-file"},
		"no such release":   {stdin: "One.", args: []string{"notes", "Lantern", "2.0"}, want: "not_found no_such_release: "},
	} {
		if got := f.refused(t, Release(f.inv(f.sessionEnv(), c.stdin, c.args...), c.opts)); !strings.HasPrefix(got, c.want) {
			t.Errorf("%s: %s", name, got)
		}
	}
	if r := readBoard(t, folder).AllReleases()[0]; r.Out() || r.Notes.Version != "" {
		t.Errorf("a refusal left something behind: %+v", r)
	}
}
