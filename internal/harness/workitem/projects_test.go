package workitem

import (
	"errors"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"
)

// projectStore is a store in a folder of the test's own, whose clock goes on
// a second with each change.
func projectStore(t *testing.T) (Store, func() *Board) {
	t.Helper()
	at := time.Date(2026, 12, 25, 0, 0, 0, 0, time.UTC)
	s := Store{Folder: t.TempDir(), Now: func() time.Time { at = at.Add(time.Second); return at }}
	return s, func() *Board {
		t.Helper()
		b, err := Read(s.Folder)
		if err != nil {
			t.Fatal(err)
		}
		return b
	}
}

func must[T any](t *testing.T) func(T, error) T {
	t.Helper()
	return func(v T, err error) T {
		t.Helper()
		if err != nil {
			t.Fatal(err)
		}
		return v
	}
}

func str(s string) *string { return &s }

var dana = Author{Member: "dana@example.com", Session: "web"}

func TestAProjectAndItsRequirements(t *testing.T) {
	t.Parallel()
	s, read := projectStore(t)
	id := must[string](t)
	brigade := id(s.AddProject(read(), ProjectFields{Name: str("Brigade"), Text: str("What it is.")}, dana))
	other := id(s.AddProject(read(), ProjectFields{Name: str("cavalry")}, dana))
	add := func(set RequirementFields) string {
		t.Helper()
		if set.Project == nil {
			set.Project = &brigade
		}
		return id(s.AddRequirement(read(), set, dana))
	}
	one := add(RequirementFields{Title: str("Messages reach a session"), Heading: str("Messaging")})
	kept := add(RequirementFields{Title: str("From a document"), Label: str("R17")})
	next := add(RequirementFields{Title: str("The next")})
	add(RequirementFields{Title: str("Elsewhere"), Project: &other})

	b := read()
	var names, labels []string
	for _, p := range b.Projects() {
		names = append(names, p.Name)
	}
	for _, r := range b.Requirements(brigade) {
		labels = append(labels, r.Label)
	}
	if !slices.Equal(names, []string{"Brigade", "cavalry"}) || !slices.Equal(labels, []string{"R1", "R17", "R18"}) {
		t.Errorf("projects %v, requirements %v", names, labels)
	}
	if r := b.Requirement(one); r.Heading != "Messaging" || r.Title.Text != "Messages reach a session" || r.CreatedBy != dana.Member || r.History[0].What != "created" {
		t.Errorf("the requirement: %+v", r)
	}
	if r := b.Labelled(brigade, "r17"); r == nil || r.ID != kept {
		t.Errorf("r17 = %+v", r)
	}

	// A place puts it elsewhere; its label stays.
	top, err := b.PlaceOf(b.Requirement(next), brigade, Spot{Top: true})
	if err != nil {
		t.Fatal(err)
	}
	if err := s.ChangeRequirement(b.Requirement(next), &RequirementFields{Place: &top}, "First of all.", dana); err != nil {
		t.Fatal(err)
	}
	b = read()
	if first := b.Requirements(brigade)[0]; first.ID != next || first.Label != "R18" || first.Comments[0].Text != "First of all." || first.History[1].What != "placed; commented" {
		t.Errorf("placed first: %+v", first)
	}

	// A project's comment is a change of its own.
	p := b.Project(brigade)
	if err := s.ChangeProject(p, &ProjectFields{OutOfScope: str("Mail.")}, "Why", dana); !errors.Is(err, ErrOneAtATime) {
		t.Errorf("fields and a comment: %v", err)
	}
	if err := s.ChangeProject(p, &ProjectFields{Name: str("Brigade 2"), OutOfScope: str("Mail.")}, "", dana); err != nil {
		t.Fatal(err)
	}
	p = read().Project(brigade)
	if p.Name != "Brigade 2" || p.Text.Text != "What it is." || p.OutOfScope.Text != "Mail." || p.History[1].What != "renamed; what is out of scope changed" {
		t.Errorf("the project: %+v", p)
	}
}

// Two people who write one text of a project or a requirement at once both
// keep it, as with a work item's.
func TestTheTextsOfAProjectKeepBoth(t *testing.T) {
	t.Parallel()
	s, read := projectStore(t)
	id := must[string](t)
	project := id(s.AddProject(read(), ProjectFields{Name: str("Brigade"), Text: str("A.")}, dana))
	requirement := id(s.AddRequirement(read(), RequirementFields{Project: &project, Title: str("A")}, dana))
	stale := read()
	for _, text := range []string{"Dana's.", "Sam's."} {
		if err := s.ChangeProject(stale.Project(project), &ProjectFields{Text: str(text)}, "", dana); err != nil {
			t.Fatal(err)
		}
		if err := s.ChangeRequirement(stale.Requirement(requirement), &RequirementFields{Title: str(text)}, "", dana); err != nil {
			t.Fatal(err)
		}
	}
	b := read()
	for what, text := range map[string]Text{"the project's text": b.Project(project).Text, "the demand": b.Requirement(requirement).Title} {
		if text.Text != "Sam's." || len(text.Beside) != 1 || text.Beside[0].Text != "Dana's." {
			t.Errorf("%s: %+v", what, text)
		}
	}
}

// Two machines that take one label or one name at once: the one made first
// keeps the label, and a name says that there are two.
func TestOneLabelAndOneNameTakenTwice(t *testing.T) {
	t.Parallel()
	s, read := projectStore(t)
	id := must[string](t)
	empty := read()
	a := id(s.AddProject(empty, ProjectFields{Name: str("Brigade")}, dana))
	b2 := id(s.AddProject(empty, ProjectFields{Name: str("brigade")}, dana))
	if two := read().ProjectsNamed("BRIGADE"); len(two) != 2 || two[0].ID != a || two[1].ID != b2 {
		t.Errorf("of one name: %+v", two)
	}
	stale := read()
	var ids []string
	for _, title := range []string{"One", "Two", "Three"} {
		ids = append(ids, id(s.AddRequirement(stale, RequirementFields{Project: &a, Title: &title}, dana)))
	}
	b := read()
	if r := b.Labelled(a, "R1"); r.ID != ids[0] {
		t.Errorf("R1 is %+v", r)
	}
	done, err := s.RepairLabels(b, dana)
	if err != nil || len(done) != 2 || done[0].To != "R2" || done[1].To != "R3" {
		t.Fatalf("repaired: %+v, %v", done, err)
	}
	b = read()
	if len(b.LabelClashes()) != 0 || b.NextLabel(a) != "R4" {
		t.Errorf("after it: %v, next %s", b.LabelClashes(), b.NextLabel(a))
	}
	if r := b.Labelled(a, "R3"); !slices.Equal(r.Former, []string{"R1"}) || r.History[1].What != "relabelled from R1 to R3" {
		t.Errorf("the relabelled: %+v", r)
	}
}

func TestAnItemIsInAProjectAndServesRequirements(t *testing.T) {
	t.Parallel()
	s, read := projectStore(t)
	id := must[string](t)
	project := id(s.AddProject(read(), ProjectFields{Name: str("Brigade")}, dana))
	requirement := id(s.AddRequirement(read(), RequirementFields{Project: &project, Title: str("One")}, dana))
	add := func(set Fields) string {
		t.Helper()
		set.Title, set.List = str("An item"), str("todo")
		return id(s.Add(read(), set, dana))
	}
	above := add(Fields{Kind: str(KindRoadmap), Project: &project, Serves: &Links{Add: []string{requirement, "no id", requirement}}})
	under := add(Fields{Roadmap: &above})
	alone := add(Fields{Breaks: &Links{Add: []string{requirement}}})

	b := read()
	if p := b.ProjectOf(b.ByID(under)); p == nil || p.ID != project {
		t.Errorf("a work item under a roadmap item of the project is in %+v", p)
	}
	if p := b.ProjectOf(b.ByID(alone)); p != nil {
		t.Errorf("one that says none is in %+v", p)
	}
	if got := b.Serving(requirement); len(got) != 1 || got[0].ID != above || !slices.Equal(got[0].Serves, []string{requirement}) {
		t.Errorf("serving: %+v", got)
	}
	if got := b.Breaking(requirement); len(got) != 1 || got[0].ID != alone {
		t.Errorf("breaking: %+v", got)
	}
	if err := s.Change(b.ByID(above), &Fields{Serves: &Links{Drop: []string{requirement}}, Project: str("")}, "", dana); err != nil {
		t.Fatal(err)
	}
	it := read().ByID(above)
	if last := it.History[len(it.History)-1].What; last != "taken out of its project; said that it serves nothing now" || it.Serves != nil || it.Project != "" {
		t.Errorf("%q: %+v", last, it)
	}
}

// What cannot be used of a file is left out, and a symlink is not followed.
func TestAProjectsFilesAreAnyonesText(t *testing.T) {
	t.Parallel()
	s, read := projectStore(t)
	put := func(path, text string) {
		t.Helper()
		full := filepath.Join(s.Folder, path)
		if err := os.MkdirAll(filepath.Dir(full), 0o700); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(full, []byte(text), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	const p, r = "00000000000000d1", "00000000000000e1"
	name := func(n string) string { return "00000000" + n + "-1767225600000-0000000" + n + ".json" }
	put("projects/"+p+"/"+name("1"), `{"v":1,"item":"`+p+`","seq":1,"at":"2026-12-25T00:00:00Z","project":{"name":" `+strings.Repeat("x", 60)+`\n","text":" "}}`)
	put("projects/"+p+"/"+name("2"), `{"v":1,"item":"`+p+`","seq":2,"at":"2026-12-25T00:00:01Z","project":{"name":" "}}`)
	put("projects/"+p+"/"+name("3"), `{"v":1,"item":"`+p+`","seq":3,"at":"2026-12-25T00:00:01Z","project":{"name":7}}`)
	put("requirements/"+r+"/"+name("1"), `{"v":1,"item":"`+r+`","seq":1,"at":"2026-12-25T00:00:00Z","requirement":{"project":"`+p+`","label":"R1","title":"One","place":"9"}}`)
	put("requirements/00000000000000e2/"+name("1"), `{"v":1,"item":"00000000000000e2","seq":1,"at":"2026-12-25T00:00:00Z","requirement":{"project":"`+p+`","title":"No label"}}`)
	put("projects/note.txt", "x")
	b := read()
	if len(b.Projects()) != 1 || b.Projects()[0].Name != strings.Repeat("x", MaxProjectNameChars-3)+"..." || b.Projects()[0].Text.Text != "" {
		t.Errorf("projects: %+v", b.Projects())
	}
	if rs := b.Requirements(p); len(rs) != 1 || rs[0].Place != "" {
		t.Errorf("requirements: %+v", rs)
	}
	if b.Skipped != 2 {
		t.Errorf("skipped %d, want the change of a wrong type and the note", b.Skipped)
	}
}

// Two people who each add a link, or a requirement at the same place, at
// one moment: nothing of either is lost.
func TestLinksAndPlacesTakenAtOnce(t *testing.T) {
	t.Parallel()
	s, read := projectStore(t)
	id := must[string](t)
	project := id(s.AddProject(read(), ProjectFields{Name: str("Brigade")}, dana))
	stale := read()
	var ids []string
	for _, title := range []string{"One", "Two"} {
		ids = append(ids, id(s.AddRequirement(stale, RequirementFields{Project: &project, Title: &title}, dana)))
	}
	item := id(s.Add(read(), Fields{Title: str("An item"), List: str("todo")}, dana))
	stale = read()
	for _, one := range ids {
		if err := s.Change(stale.ByID(item), &Fields{Breaks: &Links{Add: []string{one}}}, "", dana); err != nil {
			t.Fatal(err)
		}
	}
	b := read()
	if got := b.ByID(item).Breaks; !slices.Equal(got, ids) {
		t.Errorf("breaks %v, want both of %v", got, ids)
	}
	between := id(s.AddRequirement(b, RequirementFields{Project: &project, Title: str("Between"), Place: func() *string {
		at, err := b.PlaceOf(nil, project, Spot{Before: b.Requirements(project)[1].ID})
		if err != nil {
			t.Fatal(err)
		}
		return &at
	}()}, dana))
	if rs := read().Requirements(project); rs[1].ID != between {
		t.Errorf("not between the two that took one place: %v", rs[1])
	}
}

func TestADroppedProjectGivesItsNameFree(t *testing.T) {
	t.Parallel()
	s, read := projectStore(t)
	id := must[string](t)
	was := id(s.AddProject(read(), ProjectFields{Name: str("Brigade")}, dana))
	dropped := true
	if err := s.ChangeProject(read().Project(was), &ProjectFields{Dropped: &dropped}, "", dana); err != nil {
		t.Fatal(err)
	}
	now := id(s.AddProject(read(), ProjectFields{Name: str("Brigade")}, dana))
	b := read()
	if of := b.ProjectsNamed("brigade"); len(of) != 1 || of[0].ID != now {
		t.Errorf("of the name: %+v", of)
	}
	if p := b.Project(was); !p.Dropped || p.History[1].What != "dropped" {
		t.Errorf("the dropped one: %+v", p)
	}
}

// The largest changes of the two are changes a reader takes: what is over
// MaxChangeBytes is passed over on every machine with nothing said.
// projectFits and requirementFits hold it for another writer's JSON, which
// may escape every character.
func TestTheLargestChangesFit(t *testing.T) {
	t.Parallel()
	s, read := projectStore(t)
	id := must[string](t)
	long := func(n int) *string { return str(strings.Repeat("\U0001f600", n)) }
	project := id(s.AddProject(read(), ProjectFields{Name: long(MaxProjectNameChars), Text: long(MaxProjectTextChars), OutOfScope: long(MaxOutOfScopeChars)}, dana))
	requirement := id(s.AddRequirement(read(), RequirementFields{Project: &project, Title: str("One")}, dana))
	b := read()
	if b.Project(project) == nil {
		t.Fatal("the largest project is no change")
	}
	if err := s.ChangeRequirement(b.Requirement(requirement), &RequirementFields{Label: long(MaxLabelChars), Title: long(MaxTitleChars), Text: long(MaxRequirementTextChars), Heading: long(MaxHeadingChars)}, *long(MaxCommentChars), dana); err != nil {
		t.Fatal(err)
	}
	if r := read().Requirement(requirement); len(r.Comments) != 1 {
		t.Errorf("the largest change of a requirement is no change: %+v", r.History)
	}
}
