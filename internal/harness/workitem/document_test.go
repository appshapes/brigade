package workitem

import (
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"
)

const lantern = `# Lantern

Lantern keeps a team's notes on every machine.

` + "```sh\n# not a heading\nlantern start\n```" + `

## Notes

What a note is.

### R3: A note is on every machine within a minute ##

Also after a night without a network.

#### How it is measured

Two machines, one clock.

### A note can be searched

~~~
### neither is this
~~~

## Members

### AUTH-3: Only members read a note
### UTF-8 is read

## Non-goals

Sending mail.

### Not even invitations

## Speed
`

func TestReadDocument(t *testing.T) {
	t.Parallel()
	d := ReadDocument(lantern)
	if want := "Lantern keeps a team's notes on every machine.\n\n```sh\n# not a heading\nlantern start\n```\n\n## Notes\n\nWhat a note is."; d.Text != want {
		t.Errorf("the opening text:\n%s", d.Text)
	}
	if want := "Sending mail.\n\n### Not even invitations"; d.OutOfScope != want {
		t.Errorf("out of scope: %q", d.OutOfScope)
	}
	want := []DocumentRequirement{
		{14, "R3", "A note is on every machine within a minute", "Also after a night without a network.\n\n#### How it is measured\n\nTwo machines, one clock.", "Notes"},
		{22, "", "A note can be searched", "~~~\n### neither is this\n~~~", "Notes"},
		{30, "AUTH-3", "Only members read a note", "", "Members"},
		{31, "", "UTF-8 is read", "", "Members"},
		{39, "", "Speed", "", ""},
	}
	if len(d.Requirements) != len(want) {
		t.Fatalf("%d requirements: %+v", len(d.Requirements), d.Requirements)
	}
	for i, r := range d.Requirements {
		if r != want[i] {
			t.Errorf("%d: %+v\nwant %+v", i, r, want[i])
		}
	}
	// Two top headings: the first is no title but a part like the other.
	if d := ReadDocument("# A\nof a\n## B\n# C\n## D"); d.Text != "# A\n\nof a" || d.Requirements[0].Heading != "A" || d.Requirements[1].Heading != "C" {
		t.Errorf("two parts at the top: %+v", d)
	}
	if d := ReadDocument("Words alone."); d.Text != "Words alone." || d.Requirements != nil {
		t.Errorf("no heading: %+v", d)
	}
}

func TestImport(t *testing.T) {
	t.Parallel()
	s, read := projectStore(t)
	project := must[string](t)(s.AddProject(read(), ProjectFields{Name: str("Lantern")}, dana))
	d := ReadDocument(lantern)
	labels := func() string {
		b := read()
		if c := b.LabelClashes(); len(c) > 0 {
			t.Errorf("clashes: %+v", c)
		}
		var out []string
		for _, r := range b.Requirements(project) {
			out = append(out, r.Label)
		}
		return strings.Join(out, " ")
	}
	// A run that stopped after some of them: here the disk refuses the one
	// whose directory is a file.
	b := read()
	plan, faults := b.PlanImport(b.Project(project), d)
	if faults != nil || len(plan.Add) != 5 {
		t.Fatalf("%+v, %+v", plan, faults)
	}
	block := filepath.Join(s.Folder, RequirementsDir, plan.Add[2].ID)
	if err := os.MkdirAll(filepath.Dir(block), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(block, nil, 0o600); err != nil {
		t.Fatal(err)
	}
	if n, err := s.Import(b.Project(project), plan, dana); err == nil || n != 2 {
		t.Fatalf("wrote %d, %v", n, err)
	}
	if err := os.Remove(block); err != nil {
		t.Fatal(err)
	}
	// The last one of all came from the other machine meanwhile.
	if _, err := s.Import(b.Project(project), Import{Add: plan.Add[4:]}, dana); err != nil {
		t.Fatal(err)
	}
	b = read()
	rest, faults := b.PlanImport(b.Project(project), d)
	if faults != nil || rest.Here != 3 || len(rest.Add) != 2 {
		t.Fatalf("the second run: %+v, %+v", rest, faults)
	}
	if _, err := s.Import(b.Project(project), rest, dana); err != nil {
		t.Fatal(err)
	}
	if got := labels(); got != "R3 R4 AUTH-3 R7 R6" {
		t.Errorf("after the second run: %s", got)
	}
	p := read().Project(project)
	if p.Text.Text != d.Text || p.OutOfScope.Text != "Sending mail.\n\n### Not even invitations" {
		t.Errorf("the project: %+v", p)
	}
}

// Two machines that import one document at one moment write into the same
// directories, and one requirement of each stands there.
func TestImportTwiceAtOnce(t *testing.T) {
	t.Parallel()
	s, read := projectStore(t)
	project := must[string](t)(s.AddProject(read(), ProjectFields{Name: str("Lantern")}, dana))
	d := ReadDocument(lantern)
	b := read()
	plan, _ := b.PlanImport(b.Project(project), d)
	for range 2 {
		if _, err := s.Import(b.Project(project), plan, dana); err != nil {
			t.Fatal(err)
		}
	}
	b = read()
	if len(b.Requirements(project)) != 5 || len(b.Project(project).Text.Beside) != 0 {
		t.Errorf("made twice: %+v", b.Project(project))
	}
	if got := b.Requirements(project)[1].Label; got != "R4" {
		t.Errorf("the second is %s", got)
	}
	// The same document again adds nothing and changes nothing.
	again, faults := b.PlanImport(b.Project(project), d)
	if len(again.Add) != 0 || again.Here != 5 || again.Text != "" || again.KeptText || faults != nil {
		t.Errorf("again: %+v %+v", again, faults)
	}
	// Another opening text stays.
	if err := s.ChangeProject(b.Project(project), &ProjectFields{Text: str("Ours.")}, "", dana); err != nil {
		t.Fatal(err)
	}
	b = read()
	if again, _ = b.PlanImport(b.Project(project), d); !again.KeptText || again.Text != "" {
		t.Errorf("over another text: %+v", again)
	}
}

func TestImportFaults(t *testing.T) {
	t.Parallel()
	s, read := projectStore(t)
	project := must[string](t)(s.AddProject(read(), ProjectFields{Name: str("Lantern")}, dana))
	if _, err := s.AddRequirement(read(), RequirementFields{Project: &project, Title: str("Here before"), Label: str("R2")}, dana); err != nil {
		t.Fatal(err)
	}
	b := read()
	_, faults := b.PlanImport(b.Project(project), ReadDocument("# R2 Another\n# One\n# One\n# R7 Two\n# R7 Three\n# "+strings.Repeat("x", 201)))
	var got []string
	for _, f := range faults {
		got = append(got, f.Says)
	}
	if want := `R2 is another requirement of the project: "Here before"|the demand is that of line 2 too|the label R7 is that of line 4 too|the demand has 201 characters, at most 200`; strings.Join(got, "|") != want {
		t.Errorf("got  %s\nwant %s", strings.Join(got, "|"), want)
	}
	if faults[1].Line != 3 {
		t.Errorf("lines: %+v", faults)
	}
}

// Two machines import one demand with two texts under it: neither is lost.
func TestImportOfTwoTextsAtOnce(t *testing.T) {
	t.Parallel()
	s, read := projectStore(t)
	project := must[string](t)(s.AddProject(read(), ProjectFields{Name: str("Lantern")}, dana))
	b := read()
	for _, text := range []string{"Even after a restart.", "Even after a crash."} {
		plan, faults := b.PlanImport(b.Project(project), ReadDocument("# One\n"+text+"\n# Two\n"))
		if len(faults) != 0 {
			t.Fatal(faults)
		}
		if _, err := s.Import(b.Project(project), plan, dana); err != nil {
			t.Fatal(err)
		}
	}
	of := read().Requirements(project)
	if len(of) != 2 || len(of[0].Text.Beside) != 1 || len(of[0].Title.Beside) != 0 {
		t.Errorf("%+v", of[0])
	}
}

// A demand that somebody typed is not added a second time, and its text stays.
func TestImportOfWhatWasTyped(t *testing.T) {
	t.Parallel()
	s, read := projectStore(t)
	project := must[string](t)(s.AddProject(read(), ProjectFields{Name: str("Lantern")}, dana))
	must[string](t)(s.AddRequirement(read(), RequirementFields{Project: &project, Title: str("One")}, dana))
	b := read()
	plan, faults := b.PlanImport(b.Project(project), ReadDocument("# One\nText.\n# Two\n"))
	if faults != nil || plan.Here != 1 || plan.Differ != 1 || len(plan.Add) != 1 || plan.Add[0].Label != "R2" {
		t.Errorf("%+v %+v", plan, faults)
	}
}

func TestReadDocumentUnderlined(t *testing.T) {
	t.Parallel()
	d := ReadDocument("---\ntitle: x\n---\nLantern\n===\nKeeps notes.\n\nR1 One thing\nin two lines\n---\nText.\n\n---\n\n- a list\n  goes on\n---\n\na | b\n--- | ---\nc | d\n---\n| a |\n---\n```\ncode\n---\n```\n\n**Two**\n---\n")
	want := []DocumentRequirement{
		{Line: 8, Label: "R1", Title: "One thing in two lines", Text: "Text.\n\n---\n\n- a list\n  goes on\n---\n\na | b\n--- | ---\nc | d\n---\n| a |\n---\n```\ncode\n---\n```"},
		{Line: 30, Title: "Two"},
	}
	if !slices.Equal(d.Requirements, want) {
		t.Errorf("%+v", d.Requirements)
	}
	if want := "---\ntitle: x\n---\n\nKeeps notes."; d.Text != want {
		t.Errorf("%q", d.Text)
	}
	if faults := documentFaults(ReadDocument("Words alone.\n")); len(faults) != 1 {
		t.Errorf("no requirement: %+v", faults)
	}
}

// How people write headings, each with what it is read as: label, words,
// the headings over it and its text.
func TestReadDocumentHeadings(t *testing.T) {
	t.Parallel()
	for doc, want := range map[string]string{
		"# R1.2 One":     "R1.2|One||",
		"# R1.2: One":    "R1.2|One||",
		"# R1.One":       "R1|One||",
		"# R1.2nd one":   "|R1.2nd one||",
		"# **R17**: One": "R17|One||",
		"# **R17:** One": "R17|One||",
		"# **R18: One**": "R18|One||",
		"# `AUTH-3` One": "AUTH-3|One||",
		"# [AUTH-3] One": "AUTH-3|One||",
		"# [R19](https://x.example/19): One\nText.": "R19|One||[R19](https://x.example/19)\n\nText.",
		"# AUTH-3 One":        "|AUTH-3 One||",
		"# UTF-8 is read":     "|UTF-8 is read||",
		"# **One** and *two*": "|**One** and *two*||",
		"\ufeff# R1 One":      "R1|One||",
		"# R1 One\n```brigade x``` runs it.\n# R2 Two":   "R1|One||```brigade x``` runs it.;R2|Two||",
		"# One\n<!--\n# Old\n-->\n# Two":                 "|One||<!--\n# Old\n-->;|Two||",
		"# One\n<!-- not ended\n# Two":                   "|One||<!-- not ended;|Two||",
		"# One\n<!-- a --> b\n# Two":                     "|One||<!-- a --> b;|Two||",
		"---\n# One\n---\n# Two":                         "|One||---;|Two||",
		"# P\n## Export\nText.\n### Out of scope\nMail.": "|Export||Text.\n### Out of scope\nMail.",
	} {
		var got []string
		for _, r := range ReadDocument(doc).Requirements {
			got = append(got, strings.Join([]string{r.Label, r.Title, r.Heading, r.Text}, "|"))
		}
		if got := strings.Join(got, ";"); got != want {
			t.Errorf("%q\n got %q\nwant %q", doc, got, want)
		}
	}
	for _, words := range []string{"Out of scope:", "Out-of-scope", "5. Out of scope", "Non-Goals", "Nongoals", "**Not in scope**"} {
		if d := ReadDocument("# One\n# " + words + "\nMail."); d.OutOfScope != "Mail." || len(d.Requirements) != 1 {
			t.Errorf("%s: %+v", words, d)
		}
	}
	if d := ReadDocument("# P\n## Notes\n### One\n### Out of scope\nMail.\n## Out of scope\nChat."); d.OutOfScope != "Notes:\n\nMail.\n\nChat." {
		t.Errorf("of a part: %q", d.OutOfScope)
	}
}

// A document that is new to a project goes behind what it has, and one that
// was imported before has its new demands where they stand in it.
func TestImportGoesWhereItBelongs(t *testing.T) {
	t.Parallel()
	s, read := projectStore(t)
	project := must[string](t)(s.AddProject(read(), ProjectFields{Name: str("Lantern")}, dana))
	must[string](t)(s.AddRequirement(read(), RequirementFields{Project: &project, Title: str("Typed")}, dana))
	bring := func(doc string) string {
		t.Helper()
		b := read()
		plan, faults := b.PlanImport(b.Project(project), ReadDocument(doc))
		if faults != nil {
			t.Fatal(faults[0])
		}
		if _, err := s.Import(b.Project(project), plan, dana); err != nil {
			t.Fatal(err)
		}
		var order []string
		for _, r := range read().Requirements(project) {
			order = append(order, r.Title.Text)
		}
		return strings.Join(order, " ")
	}
	if got := bring("# B\n# D\n"); got != "Typed B D" {
		t.Error(got)
	}
	if got := bring("# A\n# B\n# C\n# D\n# E\n"); got != "Typed A B C D E" {
		t.Error(got)
	}
	var many strings.Builder
	for i := range 1500 {
		many.WriteString("# Demand " + strings.Repeat("i", i%7) + " " + string(rune('a'+i%26)) + " " + time.Duration(i).String() + "\n")
	}
	b := read()
	if plan, faults := b.PlanImport(b.Project(project), ReadDocument(many.String())); faults != nil || len(plan.Add) != 1500 || len(plan.Add[1499].Place) > 12 {
		t.Errorf("%d of a long document, %v", len(plan.Add), faults)
	}
}

// After the greatest number a label has room for come the lowest that were
// not given.
func TestLabelsPastTheGreatest(t *testing.T) {
	t.Parallel()
	s, read := projectStore(t)
	project := must[string](t)(s.AddProject(read(), ProjectFields{Name: str("Lantern")}, dana))
	for _, label := range []string{"R999999999", "R1", "R999999999", "R999999999"} {
		must[string](t)(s.AddRequirement(read(), RequirementFields{Project: &project, Label: &label, Title: str("x")}, dana))
	}
	done, err := s.RepairLabels(read(), dana)
	if err != nil || len(done) != 2 || done[0].To != "R2" || done[1].To != "R3" {
		t.Errorf("%+v %v", done, err)
	}
	if b := read(); b.NextLabel(project) != "R4" || len(b.LabelClashes()) != 0 {
		t.Errorf("next %s, %d clashes", b.NextLabel(project), len(b.LabelClashes()))
	}
}
