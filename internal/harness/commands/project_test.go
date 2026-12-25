package commands

import (
	"encoding/json/v2"
	"errors"
	"regexp"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

type projectCommand func(Invocation, ProjectOptions) error

// say runs one call of `brigade project` or `brigade requirement`.
func (f *fixture) say(t *testing.T, run projectCommand, opts ProjectOptions, stdin string, args ...string) string {
	t.Helper()
	f.out.Reset()
	if err := run(f.inv(f.sessionEnv(), stdin, args...), opts); err != nil {
		t.Fatalf("%v: %v", args, err)
	}
	return f.out.String()
}

// refused runs one that must be refused, and gives its code and its reason.
func (f *fixture) refused(t *testing.T, err error) string {
	t.Helper()
	perr := new(protocol.Error)
	if !errors.As(err, &perr) {
		t.Fatalf("not refused: %v", err)
	}
	return string(perr.Code) + " " + perr.Details["reason"] + ": " + perr.Message
}

func hasAll(t *testing.T, got string, want ...string) {
	t.Helper()
	for _, w := range want {
		if !strings.Contains(got, w) {
			t.Errorf("no %q in\n%s", w, got)
		}
	}
}

func TestProjectLifecycle(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	none := ProjectOptions{}

	if got := f.say(t, Project, none, ""); got != "the board has no project\n" {
		t.Errorf("no project: %q", got)
	}
	if got := f.say(t, Project, none, "", "add", "Lantern"); got != "added: the project \"Lantern\", with no requirement yet\n" {
		t.Errorf("add: %q", got)
	}
	f.say(t, Project, none, "Lantern keeps notes.", "edit", "lantern")
	f.say(t, Project, none, "Sending mail.", "scope", "Lantern")
	f.say(t, Project, none, "Why there is one.", "comment", "Lantern")
	hasAll(t, f.say(t, Requirement, ProjectOptions{Heading: ptrTo("Notes")}, "A note is on every machine\n\nWithin a minute.", "add", "Lantern"), `added: Lantern R1 "A note is on every machine"`)
	hasAll(t, f.say(t, Requirement, ProjectOptions{Label: ptrTo("AUTH-3")}, "Only members read", "add", "Lantern"), `added: Lantern AUTH-3 "Only members read"`)
	hasAll(t, f.say(t, Requirement, ProjectOptions{Heading: ptrTo("Members")}, "", "place", "Lantern", "auth-3"), "placed: Lantern AUTH-3")
	hasAll(t, f.say(t, Requirement, none, "", "place", "Lantern", "AUTH-3", "before", "R1"), "placed: Lantern AUTH-3")
	hasAll(t, f.say(t, Requirement, none, "", "place", "Lantern", "AUTH-3", "top"), "unchanged: Lantern AUTH-3 stands there already")

	f.workItem(t, WorkItemOptions{}, "Sync the notes\n\nBoth ways.", "add")
	f.roadmap(t, RoadmapOptions{}, "Notes everywhere\n\nWhat we want of it.", "add")
	f.roadmap(t, RoadmapOptions{}, "", "put", "1", "2")
	with := WorkItemOptions{Projects: true}
	hasAll(t, f.workItem(t, with, "", "project", "2", "Lantern"), `put: 2 "Notes everywhere" is in Lantern`)
	hasAll(t, f.workItem(t, with, "", "serves", "2", "Lantern", "R1"), `serves: 2 "Notes everywhere" serves Lantern R1`)
	hasAll(t, f.workItem(t, with, "", "breaks", "1", "Lantern", "R1", "AUTH-3"), `breaks: 1 "Sync the notes" breaks Lantern R1, Lantern AUTH-3`)
	hasAll(t, f.workItem(t, with, "", "breaks", "1", "Lantern", "AUTH-3", "R1"), "unchanged: ")
	not := with
	not.Not = true
	hasAll(t, f.workItem(t, not, "", "breaks", "1", "Lantern", "R1"), `breaks: 1 "Sync the notes" no longer breaks Lantern R1`)

	got := f.say(t, Project, none, "", "show", "Lantern")
	hasAll(t, got, "project: Lantern\n", "\n    Lantern keeps notes.\n", "out of scope:\n    Sending mail.\n",
		"  Members\n  AUTH-3  Only members read\n      nobody has said whether it holds\n      broken by 1 (Todo) Sync the notes\n\n  Notes\n  R1  A note is on every machine\n      Within a minute.\n      nobody has said whether it holds\n      served by 2 (Todo) Notes everywhere\n",
		"    Why there is one.\n", ": what is out of scope changed\n")
	if got := f.say(t, Project, none, "", "list"); got != "PROJECT  REQUIREMENTS  HOLD         WORK ITEMS\nLantern  2             0, 2 unsaid  0 done, 1 on the lists\n" {
		t.Errorf("list: %q", got)
	}

	hasAll(t, f.workItem(t, with, "", "show", "1"), "what it has to satisfy:\n  project: Lantern, its roadmap item's (brigade project show Lantern prints the page)\n  2 Notes everywhere, the roadmap item it is under:\n    What we want of it.\n  serves Lantern R1: A note is on every machine\n    Within a minute.\n    nobody has said whether it holds\n  breaks Lantern AUTH-3: Only members read\n    nobody has said whether it holds\n  out of scope:\n    Sending mail.\n")
	if got := f.workItem(t, WorkItemOptions{}, "", "show", "1"); strings.Contains(got, "satisfy") {
		t.Errorf("show says it with nobody asking:\n%s", got)
	}

	hasAll(t, f.say(t, Requirement, none, "A note is on all machines", "edit", "Lantern", "R1"), `edited: Lantern R1 "A note is on all machines"; the text under it is kept`)
	hasAll(t, f.say(t, Requirement, ProjectOptions{None: true}, "A note is on all machines", "edit", "Lantern", "R1"), "edited: ")
	if r := readBoard(t, folder).AllRequirements()[1]; r.Title.Text != "A note is on all machines" || r.Text.Text != "" {
		t.Errorf("after the edits: %+v", r)
	}
	hasAll(t, f.say(t, Project, none, "", "rename", "Lantern", "Lamp"), `renamed: "Lantern" is now "Lamp"`)
	hasAll(t, f.say(t, Project, none, "", "drop", "Lamp"), `dropped: "Lamp" is in no list`)
	id := readBoard(t, folder).Projects()[0].ID
	hasAll(t, f.say(t, Project, none, "", "list"), "the board has no project\ndropped: Lamp ("+id+")\n")
	hasAll(t, f.say(t, Project, ProjectOptions{Back: true}, "", "drop", id), `taken back: "Lamp"`)
}

func TestProjectRefusals(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	f.withBoard(t)
	none := ProjectOptions{}
	f.say(t, Project, none, "", "add", "Lantern")
	f.say(t, Requirement, none, "One", "add", "Lantern")
	f.workItem(t, WorkItemOptions{}, "An item", "add")
	long := strings.Repeat("x", workitem.MaxTitleChars+1)
	secret := "sbp_" + strings.Repeat("0123456789", 4)
	for _, tc := range []struct {
		run   projectCommand
		opts  ProjectOptions
		stdin string
		args  []string
		want  string
	}{
		{Project, none, "", []string{"add", "LANTERN"}, "invalid_input name_taken"},
		{Project, none, "", []string{"add", "00000000000000d1"}, "invalid_input name_form"},
		{Project, none, "", []string{"add", "None"}, "invalid_input name_form"},
		{Project, none, "", []string{"add", " "}, "invalid_input empty"},
		{Project, none, "", []string{"add", strings.Repeat("x", 49)}, "invalid_input too_long"},
		{Project, none, "", []string{"show", "Lamp"}, "not_found no_such_project: the board has no project of that name; its projects are: Lantern"},
		{Project, none, "", []string{"edit", "Lantern"}, "invalid_input empty: the text is empty; put it on stdin, or give --none"},
		{Project, none, secret, []string{"edit", "Lantern"}, "invalid_input secret_shaped"},
		{Project, none, "# " + secret, []string{"import", "Lantern"}, "invalid_input secret_shaped"},
		{Project, none, "# R1 Another\n# " + long, []string{"import", "Lantern"}, `invalid_input document: nothing was imported: line 1: R1 is another requirement of the project: "One"; line 2: the demand has 201 characters, at most 200`},
		{Project, ProjectOptions{Over: ptrTo("")}, "x", []string{"edit", "Lantern"}, "invalid_input version"},
		{Project, ProjectOptions{Settle: ptrTo("")}, "x", []string{"scope", "Lantern"}, "invalid_input version"},
		{Project, ProjectOptions{Over: ptrTo("00000000")}, "x", []string{"edit", "Lantern"}, "conflict text_changed"},
		{Project, ProjectOptions{Back: true}, "", []string{"show", "Lantern"}, "usage : project show takes no --back"},
		{Project, none, "", []string{"mark", "Lantern"}, "usage : project alone prints"},
		{Requirement, none, "", []string{}, "usage : requirement takes one verb"},
		{Requirement, ProjectOptions{Label: ptrTo("r1")}, "Two", []string{"add", "Lantern"}, "invalid_input label_taken"},
		{Requirement, ProjectOptions{Label: ptrTo("R 2")}, "Two", []string{"add", "Lantern"}, "invalid_input label_form"},
		{Requirement, none, long, []string{"add", "Lantern"}, "invalid_input too_long"},
		{Requirement, none, "", []string{"show", "Lantern", "R9"}, "not_found no_such_requirement"},
		{Requirement, none, "", []string{"place", "Lantern", "R1", "before", "R1"}, "invalid_input not_in_list"},
		{Requirement, none, "", []string{"place", "Lantern", "R1", "left"}, "usage : requirement place takes"},
		{Requirement, ProjectOptions{None: true}, "One\n\nText", []string{"edit", "Lantern", "R1"}, "usage : --none removes"},
	} {
		if got := f.refused(t, tc.run(f.inv(f.sessionEnv(), tc.stdin, tc.args...), tc.opts)); !strings.HasPrefix(got, tc.want) {
			t.Errorf("%v: %s\nwant %s", tc.args, got, tc.want)
		}
	}
	for args, want := range map[string]string{
		"serves 1 Lantern R9":       "not_found no_such_requirement",
		"serves 1 Lantern":          "usage ",
		"project 9 Lantern":         "not_found no_such_work_item",
		"project 1 Lantern Lantern": "usage ",
	} {
		if got := f.refused(t, WorkItem(f.inv(f.sessionEnv(), "", strings.Fields(args)...), WorkItemOptions{Projects: true})); !strings.HasPrefix(got, want) {
			t.Errorf("%s: %s", args, got)
		}
	}
	// None of it is offered: without the option the verbs are unknown.
	if got := f.refused(t, WorkItem(f.inv(f.sessionEnv(), "", "serves", "1", "Lantern", "R1"), WorkItemOptions{})); !strings.HasPrefix(got, "usage ") {
		t.Errorf("serves is offered: %s", got)
	}
}

func TestProjectImport(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	f.say(t, Project, ProjectOptions{}, "", "add", "Lantern")
	doc := "# Lantern\n\nKeeps notes.\n\n## Notes\n### R3 One\nIts text.\n### Two\n## Out of scope\nMail.\n"
	plan := "  Notes\n    R3  One (with 9 characters of text)\n    R4  Two\n  the opening text, 12 characters\n  the text of what is out of scope, 5 characters\n"
	if got := f.say(t, Project, ProjectOptions{DryRun: true}, doc, "import", "Lantern"); got != "would import into \"Lantern\": 2 requirements; nothing was written\n"+plan {
		t.Errorf("--dry-run:\n%s", got)
	}
	if len(readBoard(t, folder).AllRequirements()) != 0 {
		t.Error("--dry-run wrote")
	}
	if got := f.say(t, Project, ProjectOptions{}, doc, "import", "Lantern"); got != "imported into \"Lantern\": 2 requirements; nobody has said yet whether they hold\n"+plan {
		t.Errorf("import:\n%s", got)
	}
	if got := f.say(t, Project, ProjectOptions{}, doc, "import", "Lantern"); got != "unchanged: \"Lantern\" has all of the document; 2 of the document are there already\n" {
		t.Errorf("again:\n%s", got)
	}
	f.say(t, Project, ProjectOptions{}, "Ours.", "edit", "Lantern")
	hasAll(t, f.say(t, Project, ProjectOptions{}, doc+"## Three\n", "import", "Lantern"), "imported into \"Lantern\": 1 requirement; 2 of the document are there already;", "    R5  Three\n", "  the opening text of the project stays as it is; the document has another\n")
}

// Two machines at one moment: one name, one label and one text.
func TestProjectsMadeAtOnce(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	store, none := workitem.Store{Folder: folder}, ProjectOptions{}
	who := workitem.Author{Member: "sam@example.com"}
	stale := readBoard(t, folder)
	var ids []string
	for range 2 {
		id, err := store.AddProject(stale, workitem.ProjectFields{Name: ptrTo("Lantern")}, who)
		if err != nil {
			t.Fatal(err)
		}
		ids = append(ids, id)
	}
	first := readBoard(t, folder).ProjectsNamed("Lantern")
	got := f.say(t, Project, none, "", "show", "Lantern")
	hasAll(t, got, `note: another project is called "Lantern" too, added later: `+first[1].ID+". This is the first, "+first[0].ID)
	hasAll(t, f.say(t, Project, none, ""), "Lantern ("+ids[0]+")", "Lantern ("+ids[1]+")")
	hasAll(t, f.say(t, Project, none, "", "rename", first[1].ID, "Lamp"), `renamed: "Lantern" is now "Lamp"`)
	if got := f.say(t, Project, none, "", "show", "Lantern"); strings.Contains(got, "note:") {
		t.Errorf("after the rename:\n%s", got)
	}

	p := first[0].ID
	stale = readBoard(t, folder)
	for _, title := range []string{"One", "Two"} {
		if _, err := store.AddRequirement(stale, workitem.RequirementFields{Project: &p, Title: &title}, who); err != nil {
			t.Fatal(err)
		}
	}
	other := readBoard(t, folder).LabelClashes()[0].Title.Text
	hasAll(t, f.say(t, Project, none, "", "show", "Lantern"), "relabelled: \""+other+"\" is now Lantern R2; R1 stays with the one that was added first\n", "R2  "+other+" (was R1)")
	hasAll(t, f.say(t, Requirement, none, "", "show", "Lantern", "R1"), "was R1: \""+other+"\" had the label R1 too, and is Lantern R2 now")

	stale = readBoard(t, folder)
	for _, text := range []string{"Dana's.", "Sam's."} {
		if err := store.ChangeProject(stale.Project(p), &workitem.ProjectFields{Text: &text}, "", who); err != nil {
			t.Fatal(err)
		}
		if err := store.ChangeRequirement(stale.Labelled(p, "R1"), &workitem.RequirementFields{Text: &text}, "", who); err != nil {
			t.Fatal(err)
		}
	}
	settle := func(run projectCommand, stdin string, args ...string) {
		t.Helper()
		show := append([]string{"show"}, args...)
		hasAll(t, f.say(t, run, none, "", show...), "too, written at the same time by sam@example.com")
		got := f.say(t, run, ProjectOptions{Beside: true}, "", show...)
		hasAll(t, got, "Dana's.", "Sam's.")
		versions := regexp.MustCompile(`--settle (\S+) keeps`).FindStringSubmatch(got)
		if versions == nil {
			t.Fatalf("no command that settles it:\n%s", got)
		}
		edit := append([]string{"edit"}, args...)
		if got := f.refused(t, run(f.inv(f.sessionEnv(), stdin, edit...), ProjectOptions{Settle: ptrTo(versions[1][:8])})); !strings.HasPrefix(got, "conflict text_changed") {
			t.Errorf("one version alone: %s", got)
		}
		if got := f.say(t, run, ProjectOptions{Settle: &versions[1]}, stdin, edit...); !strings.Contains(got, "edited: ") || strings.Contains(got, "too, written") {
			t.Errorf("settled: %s", got)
		}
	}
	settle(Project, "Both.", "Lantern")
	settle(Requirement, readBoard(t, folder).Labelled(p, "R1").Title.Text+"\n\nBoth.", "Lantern", "R1")

	// Two edits by the command itself, each made from the board as it was.
	for _, verb := range []string{"edit", "scope"} {
		if got := besideAtOnce(t, f, folder, verb); len(got) != 1 {
			t.Errorf("%s at once keeps beside it: %+v", verb, got)
		}
		hasAll(t, f.say(t, Project, ProjectOptions{Beside: true}, "", "show", "Lantern"), "brigade project "+verb+" Lantern --settle ")
	}

	// Two demands and one text: the text is printed too, because the last line
	// names its version.
	stale = readBoard(t, folder)
	for _, title := range []string{"Dana's demand", "Sam's demand"} {
		if err := store.ChangeRequirement(stale.Labelled(p, "R1"), &workitem.RequirementFields{Title: &title}, "", who); err != nil {
			t.Fatal(err)
		}
	}
	hasAll(t, f.say(t, Requirement, ProjectOptions{Beside: true}, "", "show", "Lantern", "R1"), "Dana's demand", "Sam's demand", "the text that is shown:\n    Both.\n")
	// The opening's line names no version of what is out of scope.
	got = f.say(t, Project, ProjectOptions{Beside: true}, "", "show", "Lantern")
	opening, _, _ := strings.Cut(got, "brigade project scope")
	if scope := readBoard(t, folder).Project(p).OutOfScope.Versions(); strings.Contains(opening, scope[0]) || strings.Contains(opening, scope[1]) {
		t.Errorf("the opening's line names what it did not print:\n%s", got)
	}

	// A second project of the name is named by its id in what is to be run.
	second, err := store.AddProject(readBoard(t, folder), workitem.ProjectFields{Name: ptrTo("lantern")}, who)
	if err != nil {
		t.Fatal(err)
	}
	hasAll(t, f.say(t, Project, none, "", "show", second), "brigade requirement add "+second+" adds one")
	f.say(t, Project, none, "", "drop", second)
	hasAll(t, f.say(t, Requirement, none, "Late", "add", second), "added: lantern (dropped) R1 ")
}

// besideAtOnce has the command write one text while another machine writes
// another over the same version, and gives what then stands beside.
func besideAtOnce(t *testing.T, f *fixture, folder, verb string) []workitem.TextVersion {
	t.Helper()
	text := func(p *workitem.Project) *workitem.Text {
		if verb == "scope" {
			return &p.OutOfScope
		}
		return &p.Text
	}
	stale := readBoard(t, folder).ProjectsNamed("Lantern")[0]
	f.say(t, Project, ProjectOptions{}, "Ours, by "+verb+".", verb, "Lantern")
	theirs := "Theirs, by " + verb + "."
	set := workitem.ProjectFields{Text: &theirs}
	if verb == "scope" {
		set = workitem.ProjectFields{OutOfScope: &theirs}
	}
	if err := (workitem.Store{Folder: folder}).ChangeProject(stale, &set, "", workitem.Author{Member: "sam@example.com"}); err != nil {
		t.Fatal(err)
	}
	return text(readBoard(t, folder).Project(stale.ID)).Beside
}

func TestProjectJSON(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	f.withBoard(t)
	f.say(t, Project, ProjectOptions{}, "", "add", "Lantern")
	f.say(t, Requirement, ProjectOptions{}, "One", "add", "Lantern")
	f.workItem(t, WorkItemOptions{}, "An item", "add")
	f.workItem(t, WorkItemOptions{Projects: true}, "", "serves", "1", "Lantern", "R1")
	inv := f.inv(f.sessionEnv(), "", "show", "Lantern")
	inv.JSON = true
	f.out.Reset()
	if err := Project(inv, ProjectOptions{}); err != nil {
		t.Fatal(err)
	}
	var got struct {
		Result struct {
			Project struct {
				ID           string `json:"id"`
				Name         string `json:"name"`
				Requirements []struct {
					ID    string `json:"id"`
					Title struct {
						Text string `json:"text"`
					} `json:"title"`
					ServedBy []struct {
						Number int `json:"number"`
					} `json:"served_by"`
				} `json:"requirements"`
			} `json:"project"`
		} `json:"result"`
	}
	if err := json.Unmarshal(f.out.Bytes(), &got); err != nil {
		t.Fatal(err)
	}
	p := got.Result.Project
	if p.Name != "Lantern" || !workitem.ValidID(p.ID) || len(p.Requirements) != 1 || p.Requirements[0].Title.Text != "One" || p.Requirements[0].ID == p.ID || p.Requirements[0].ServedBy[0].Number != 1 {
		t.Errorf("--json: %s", f.out.String())
	}
}
