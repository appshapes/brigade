package commands

import (
	"regexp"
	"strings"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/harness/workitem"
)

func TestMarksAndDoubt(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	none, with := ProjectOptions{}, WorkItemOptions{}
	f.say(t, Project, none, "", "add", "Lantern")
	f.say(t, Requirement, ProjectOptions{Heading: ptrTo("Notes")}, "A note is on every machine\n\nWithin a minute.", "add", "Lantern")
	f.say(t, Requirement, none, "Only members read", "add", "Lantern")
	f.workItem(t, with, "Sync the notes", "add")
	f.workItem(t, with, "", "serves", "1", "Lantern", "R1")
	hasAll(t, f.say(t, Requirement, none, "", "show", "Lantern", "R1"), "\n    nobody has said whether it holds\n")

	hasAll(t, f.workItem(t, with, "", "close", "1", "done"), "to say: does Lantern R1 \"A note is on every machine\" hold? 1 \"Sync the notes\" is done\n  ask your user, or whoever knows. What they say is written down, and nothing is checked, by brigade requirement mark Lantern R1 holds | in-part | does-not-hold | dropped\n")
	hasAll(t, f.say(t, Requirement, ProjectOptions{Since: ptrTo("before")}, "", "mark", "Lantern", "R1", "holds"), "marked: Lantern R1 holds, since before this was kept (version ")
	hasAll(t, f.say(t, Requirement, none, "", "mark", "Lantern", "R1", "still-so"), "unchanged: Lantern R1 holds, and nothing puts that in doubt")
	hasAll(t, f.workItem(t, with, "", "reopen", "1"), "in doubt: Lantern R1 \"A note is on every machine\", of which somebody said that it holds: 1 \"Sync the notes\" was opened again\n  ask your user, or whoever knows, whether it is still so. What they say is written down, and nothing is checked, by brigade requirement mark Lantern R1 still-so | holds | in-part")
	got := f.say(t, Project, none, "", "show", "Lantern")
	hasAll(t, got, "      holds, since before this was kept (said ", "      in doubt since ", "        1 \"Sync the notes\" was opened again, ")
	if got := f.say(t, Project, none, "", "list"); got != "PROJECT  REQUIREMENTS  HOLD                     WORK ITEMS\nLantern  2             1, 1 unsaid, 1 in doubt  0 done, 1 on the lists\n" {
		t.Errorf("list: %q", got)
	}
	hasAll(t, f.workItem(t, with, "", "show", "1"), "  serves Lantern R1: A note is on every machine\n", "    holds, since before this was kept (said ", "    in doubt since ")
	// Another cause asks once more, and one that is there already does not.
	if got := f.workItem(t, with, "Another thing", "add"); strings.Contains(got, "in doubt") {
		t.Errorf("asked again with nothing new:\n%s", got)
	}
	hasAll(t, f.workItem(t, with, "", "breaks", "2", "Lantern", "R1"), "in doubt: Lantern R1", "2 \"Another thing\" breaks it\n")
	hasAll(t, f.say(t, Requirement, none, "", "mark", "Lantern", "R1", "still-so"), "answered: Lantern R1 holds still, after 2 \"Another thing\" breaks it; 1 \"Sync the notes\" was opened again")
	hasAll(t, f.workItem(t, with, "", "later", "1"), "in doubt: Lantern R1", "was put off")

	if got := f.refused(t, Requirement(f.inv(f.sessionEnv(), "only on two machines", "mark", "Lantern", "R1", "holds"), none)); !strings.HasPrefix(got, "invalid_input mark_form: holds takes no words on stdin") {
		t.Errorf("words that a mark does not take: %s", got)
	}
	hasAll(t, f.say(t, Requirement, none, "", "show", "Lantern", "R1"), "    still so (said ")
	if got := f.refused(t, Requirement(f.inv(f.sessionEnv(), "but not on the third", "mark", "Lantern", "R1", "still-so"), none)); !strings.HasPrefix(got, "invalid_input mark_form: still-so takes no words on stdin") {
		t.Errorf("words that still-so does not take: %s", got)
	}
	if got := f.refused(t, Release(f.inv(f.sessionEnv(), "only half of it", "confirm", "Lantern", "1.0", "R1"), none)); !strings.HasPrefix(got, "invalid_input mark_form: confirm takes no words on stdin") {
		t.Errorf("words that confirm does not take: %s", got)
	}
	hasAll(t, f.say(t, Requirement, none, "DOES: On one machine.\nAnd here.\ndoes not:\nOn two.\n", "mark", "Lantern", "R1", "in-part"), "marked: Lantern R1 holds in part, after 1 \"Sync the notes\" was put off (version ")
	if got := f.say(t, Requirement, none, "", "show", "Lantern", "R1"); strings.Contains(got, "still so (said ") {
		t.Errorf("an answer to the mark before counts for this one:\n%s", got)
	}
	hasAll(t, f.say(t, Requirement, none, "", "show", "Lantern", "R1"), "    holds in part (said ", "      does: On one machine.\n", "And here.\n", "      does not: On two.\n", "\nmarks:\n", ": still so (version ")

	// An edit of one that holds says what it is.
	edit := func(o ProjectOptions, text string) error {
		f.out.Reset()
		return Requirement(f.inv(f.sessionEnv(), text, "edit", "Lantern", "R1"), o)
	}
	if got := f.refused(t, edit(none, "A note is on all machines")); !strings.HasPrefix(got, "invalid_input wording_or_demand: somebody said that Lantern R1 holds in part") {
		t.Errorf("edit: %s", got)
	}
	if err := edit(none, "A note is on every machine"); err != nil || !strings.HasPrefix(f.out.String(), "unchanged") {
		t.Errorf("an edit that changes nothing: %v %s", err, f.out.String())
	}
	if err := edit(ProjectOptions{Wording: true}, "A note is on all machines"); err != nil || strings.Contains(f.out.String(), "in doubt") {
		t.Errorf("wording: %v %s", err, f.out.String())
	}
	if err := edit(ProjectOptions{Demand: true}, "A note is on all machines at once"); err != nil {
		t.Fatal(err)
	}
	hasAll(t, f.out.String(), `added: Lantern R3 "A note is on all machines at once", which takes the place of Lantern R1 once it holds`)
	of := readBoard(t, folder).AllRequirements()
	if r := of[1]; r.Label != "R3" || r.Heading != "Notes" || r.Text.Text != "Within a minute." || r.Replaces != of[0].ID {
		t.Errorf("the new demand: %+v", r)
	}
	hasAll(t, f.say(t, Requirement, none, "", "show", "Lantern", "R1"), "    Lantern R3 takes its place once that holds\n")
	f.say(t, Requirement, none, "", "mark", "Lantern", "R3", "holds")
	hasAll(t, f.say(t, Requirement, none, "", "show", "Lantern", "R1"), "    replaced by Lantern R3\n")
	hasAll(t, f.say(t, Requirement, none, "", "show", "Lantern", "R3"), "    replaces Lantern R1\n")

	// A mark that was wrong, and one of an older day.
	version := regexp.MustCompile(`version ([0-9a-f]{8})\)`).FindStringSubmatch(f.say(t, Requirement, none, "", "show", "Lantern", "R3"))[1]
	f.say(t, Requirement, ProjectOptions{Correct: &version}, "", "mark", "Lantern", "R3", "does-not-hold")
	hasAll(t, f.say(t, Requirement, none, "", "show", "Lantern", "R3"), "    does not hold yet (said ", "holds; it was wrong, and counts for nothing (version "+version)
	hasAll(t, f.say(t, Requirement, ProjectOptions{Since: ptrTo("before")}, "", "mark", "Lantern", "R3", "holds"), "; today it no longer holds, as was said of a later day; without --since it counts from now on")
}

// What is said again is written when something behind it stands otherwise than
// when it was said last, though that puts nothing in doubt: what happens next
// is held against the last word.
func TestMarkSaidAgain(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	f.withBoard(t)
	none, with := ProjectOptions{}, WorkItemOptions{}
	f.say(t, Project, none, "", "add", "Lantern")
	f.say(t, Requirement, none, "A note is on every machine", "add", "Lantern")
	f.roadmap(t, RoadmapOptions{}, "Notes", "add")
	f.workItem(t, with, "", "serves", "1", "Lantern", "R1")
	f.workItem(t, with, "Sync the notes", "add")
	f.roadmap(t, RoadmapOptions{}, "", "put", "2", "1")
	f.say(t, Requirement, none, "", "mark", "Lantern", "R1", "holds")
	hasAll(t, f.say(t, Requirement, none, "", "mark", "Lantern", "R1", "holds"), "unchanged: ")
	if got := f.workItem(t, with, "", "close", "2", "done"); strings.Contains(got, "in doubt") {
		t.Errorf("asked of what went as it was meant to:\n%s", got)
	}
	hasAll(t, f.say(t, Requirement, none, "", "mark", "Lantern", "R1", "holds"), "marked: Lantern R1 holds (version ")
	hasAll(t, f.say(t, Requirement, none, "", "mark", "Lantern", "R1", "still-so"), "unchanged: ")
	hasAll(t, f.workItem(t, with, "", "reopen", "2"), "in doubt: Lantern R1", "2 \"Sync the notes\" was opened again")
	// Today is from now on: after everything that was said so far.
	f.say(t, Requirement, ProjectOptions{Since: ptrTo("2025-10-01")}, "", "mark", "Lantern", "R1", "does-not-hold")
	today := fixtureNow.Format(time.DateOnly)
	hasAll(t, f.say(t, Requirement, ProjectOptions{Since: &today}, "", "mark", "Lantern", "R1", "holds"), "marked: Lantern R1 holds, after 2 \"Sync the notes\" was opened again")
	f.workItem(t, with, "", "later", "2")
	hasAll(t, f.say(t, Requirement, ProjectOptions{Since: ptrTo("2025-11-01")}, "", "mark", "Lantern", "R1", "does-not-hold"), "; today it holds, as was said of a later day; without --since it counts from now on, and that is in doubt still (version ")
}

func TestMarkRefusals(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	f.withBoard(t)
	none := ProjectOptions{}
	f.say(t, Project, none, "", "add", "Lantern")
	f.say(t, Requirement, none, "One", "add", "Lantern")
	ahead := time.Now().Add(72 * time.Hour).Format(time.DateOnly)
	if now := f.inv(nil, "").Deps.Now; now != nil {
		ahead = now().Add(72 * time.Hour).Format(time.DateOnly)
	}
	secret := "sbp_" + strings.Repeat("0123456789", 4)
	for _, tc := range []struct {
		opts  ProjectOptions
		stdin string
		args  []string
		want  string
	}{
		{none, "", []string{"mark", "Lantern", "R1", "still-so"}, "not_found no_such_mark"},
		{none, "", []string{"mark", "Lantern", "R1"}, "usage "},
		{none, "", []string{"mark", "Lantern", "R1", "maybe"}, "usage : requirement mark takes still-so, holds"},
		{none, "", []string{"mark", "Lantern", "R1", "in-part"}, "invalid_input mark_form"},
		{none, "It mostly works.", []string{"mark", "Lantern", "R1", "in-part"}, "invalid_input mark_form"},
		{none, "does: a", []string{"mark", "Lantern", "R1", "in-part"}, "invalid_input mark_form"},
		{none, "does not: a\ndoes: b", []string{"mark", "Lantern", "R1", "in-part"}, "invalid_input mark_form"},
		{none, "does: a\ndoes not: " + secret, []string{"mark", "Lantern", "R1", "in-part"}, "invalid_input secret_shaped"},
		{none, "does: a\ndoes not: " + strings.Repeat("x", workitem.MaxMarkTextChars+1), []string{"mark", "Lantern", "R1", "in-part"}, "invalid_input too_long"},
		{ProjectOptions{Since: ptrTo("yesterday")}, "", []string{"mark", "Lantern", "R1", "holds"}, "not_found no_such_release: --since takes a day"},
		{ProjectOptions{Since: ptrTo("2026-02-30")}, "", []string{"mark", "Lantern", "R1", "holds"}, "invalid_input mark_form"},
		{ProjectOptions{Since: &ahead}, "", []string{"mark", "Lantern", "R1", "holds"}, "invalid_input since_ahead"},
		{ProjectOptions{Correct: ptrTo("x")}, "", []string{"mark", "Lantern", "R1", "holds"}, "invalid_input version"},
		{ProjectOptions{Correct: ptrTo("00000000")}, "", []string{"mark", "Lantern", "R1", "holds"}, "not_found no_such_mark"},
		{ProjectOptions{Wording: true, Demand: true}, "Two", []string{"edit", "Lantern", "R1"}, "usage "},
		{ProjectOptions{Settle: ptrTo("00000000"), Demand: true}, "Two", []string{"edit", "Lantern", "R1"}, "usage "},
		{ProjectOptions{Wording: true}, "", []string{"mark", "Lantern", "R1", "still-so"}, "usage : requirement mark takes no --wording"},
		{ProjectOptions{Since: ptrTo("before")}, "", []string{"mark", "Lantern", "R1", "still-so"}, "usage : requirement mark still-so"},
		{none, "", []string{"same", "Lantern", "R1"}, "usage : requirement takes one verb"},
	} {
		if got := f.refused(t, Requirement(f.inv(f.sessionEnv(), tc.stdin, tc.args...), tc.opts)); !strings.HasPrefix(got, tc.want) {
			t.Errorf("%v: %s, want %s", tc.args, got, tc.want)
		}
	}
}

// TestTakingAnAnswerBack: what was given in error counts for nothing, the
// question is there again, and nobody's answer goes without a line that says so.
func TestTakingAnAnswerBack(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	none, with := ProjectOptions{}, WorkItemOptions{}
	version := func(said string) string {
		t.Helper()
		_, rest, ok := strings.Cut(said, "(version ")
		if !ok {
			t.Fatalf("no version in %q", said)
		}
		return rest[:8]
	}
	back := func(version string) string {
		t.Helper()
		return f.say(t, Requirement, ProjectOptions{TakeBack: &version}, "", "mark", "Lantern", "R1")
	}
	f.say(t, Project, none, "", "add", "Lantern")
	f.say(t, Requirement, none, "A note is on every machine", "add", "Lantern")
	f.workItem(t, with, "Sync the notes", "add")
	f.workItem(t, with, "", "serves", "1", "Lantern", "R1")
	holds := version(f.say(t, Requirement, ProjectOptions{Since: ptrTo("before")}, "", "mark", "Lantern", "R1", "holds"))
	f.workItem(t, with, "", "later", "1")
	still := version(f.say(t, Requirement, none, "", "mark", "Lantern", "R1", "still-so"))

	got := back(still)
	hasAll(t, got, "taken back: that Lantern R1 is still so, said ", "in doubt: Lantern R1", "1 \"Sync the notes\" was put off\n", "  ask your user, or whoever knows")
	// The last line says that the mark under it is there still.
	if _, last, _ := strings.Cut(got, "ask your user"); !strings.Contains(last, "\nwhat stands now: Lantern R1 holds, as said ") {
		t.Errorf("does not end with what stands now:\n%s", got)
	}
	hasAll(t, f.say(t, Requirement, none, "", "show", "Lantern", "R1"), ": still so; taken back, and counts for nothing (version "+still+")\n", ": took back version "+still+"\n", "took back that nothing changed, which alice@example.com had said")

	f.say(t, Requirement, none, "", "mark", "Lantern", "R1", "still-so")
	f.workItem(t, with, "", "close", "1", "done")
	hasAll(t, back(holds), "taken back: that Lantern R1 holds, said ", "with it goes that it is still so, said ", "what stands now: nobody has said whether Lantern R1 holds\n", "to say: does Lantern R1", "1 \"Sync the notes\" is done\n")
	hasAll(t, f.say(t, Requirement, none, "", "show", "Lantern", "R1"), ": still so; it was said over a mark that was taken back, and counts for nothing (version ", ": holds, since before this was kept; taken back, and counts for nothing (version "+holds+")\n")
	hasAll(t, f.say(t, Project, ProjectOptions{Since: ptrTo("2025-01-01")}, "", "show", "Lantern"), "an answer on R1 \"A note is on every machine\" was taken back\n")

	r := readBoard(t, folder).AllRequirements()[0]
	taken := r.Marks[len(r.Marks)-1].Version
	for _, c := range []struct {
		version, stdin string
		args           []string
		want           string
	}{
		{holds, "", nil, "invalid_input mark_gone: that answer was taken back already"},
		{r.Marks[len(r.Marks)-2].Version, "", nil, "invalid_input mark_gone: the mark that this was still so of was taken back"},
		{taken, "", nil, "invalid_input mark_taken_back: that version took an answer back"},
		{"0000abcd", "", nil, "not_found no_such_mark: nobody said anything of Lantern R1 under that version"},
		{"nope", "", nil, "invalid_input version: --take-back takes the version of an answer"},
		{holds, "it was wrong", nil, "invalid_input mark_form: --take-back takes no words"},
		{holds, "", []string{"holds"}, "usage : requirement mark does not take these words"},
	} {
		args := append([]string{"mark", "Lantern", "R1"}, c.args...)
		if got := f.refused(t, Requirement(f.inv(f.sessionEnv(), c.stdin, args...), ProjectOptions{TakeBack: &c.version})); !strings.HasPrefix(got, c.want) {
			t.Errorf("%s %q: %s", c.version, c.stdin, got)
		}
	}
}
