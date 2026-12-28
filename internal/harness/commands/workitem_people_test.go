package commands

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/harness/workitem"
)

// writePerson puts a person into the board, as the team's server does.
func writePerson(t *testing.T, folder, id, name string, labels ...string) {
	t.Helper()
	dir := filepath.Join(folder, workitem.PeopleDir, id)
	if err := os.MkdirAll(dir, 0o700); err != nil {
		t.Fatal(err)
	}
	var each []string
	for _, l := range labels {
		each = append(each, `{"label":"`+l+`"}`)
	}
	doc := `{"v":1,"item":"` + id + `","seq":1,"at":"2026-01-01T00:00:00Z","person":{"name":"` + name + `","labels":[` + strings.Join(each, ",") + `]}}`
	if err := os.WriteFile(filepath.Join(dir, "000000001-1767225600000-00000001.json"), []byte(doc), 0o600); err != nil {
		t.Fatal(err)
	}
}

// namePerson has the board show somebody by a name in place of their label.
func namePerson(t *testing.T, folder, id, name, label string) {
	t.Helper()
	doc := `{"v":1,"item":"` + id + `","seq":2,"at":"2026-01-02T00:00:00Z","person":{"name":"` + name + `","labels":[{"label":"` + label + `"}],"named":{"label":"` + label + `","by_id":"` + id + `"}}}`
	if err := os.WriteFile(filepath.Join(folder, workitem.PeopleDir, id, "000000002-1767312000000-00000002.json"), []byte(doc), 0o600); err != nil {
		t.Fatal(err)
	}
}

// TestWorkItemPeople (work item 585): alice and somebody else go by the
// same label. A session that knows its person writes and finds by the id;
// --to with the label writes it alone and says so in one more line; a label
// that is one person's gets that person's id; and a session with no id
// writes as before.
func TestWorkItemPeople(t *testing.T) {
	t.Parallel()
	const (
		alice = "a11ce00000000001"
		other = "0111e40000000002"
		bob   = "b0b0000000000003"
	)
	f := newFixture(t)
	folder := f.withBoard(t)
	writePerson(t, folder, alice, "Alice", "alice@example.com")
	writePerson(t, folder, other, "Alice Other", "alice@example.com")
	writePerson(t, folder, bob, "Bob", "bob@example.com")
	as := func(id string) {
		m := f.byPID()
		m.SyncAdapter, m.SyncRoot = "syncthing", filepath.Join(f.dirs.Root, "checkout")
		m.BoardFolder, m.LabelOption, m.PersonID = folder, "alice@example.com", id
		f.writeMap(t, m)
	}
	const shared = "note: 2 people go by alice@example.com: the work item carries the name alone, and each of them finds it as theirs\n"
	const nobody = "nobody was told: 2 people go by alice@example.com, and nobody was picked\n"

	as(alice)
	for _, step := range []struct {
		opts  WorkItemOptions
		stdin string
		args  []string
		want  string
	}{
		{WorkItemOptions{Mine: true}, "Hers", []string{"add"}, "added: 1 \"Hers\" in Todo, assigned to Alice\n"},
		{WorkItemOptions{To: "alice@example.com"}, "One of the two", []string{"add"}, "added: 2 \"One of the two\" in Todo, assigned to alice@example.com\n" + shared + nobody},
		{WorkItemOptions{To: "bob@example.com"}, "Bob's", []string{"add"}, "added: 3 \"Bob's\" in Todo, assigned to Bob\nnobody was told: the roster could not be read (internal)\n"},
		{WorkItemOptions{To: "alice@example.com"}, "", []string{"assign", "3"}, "assigned: 3 \"Bob's\" to alice@example.com\n" + shared + nobody},
		{WorkItemOptions{To: "alice@example.com"}, "", []string{"assign", "3"}, "unchanged: 3 \"Bob's\" is already assigned to alice@example.com\n" + shared},
		{WorkItemOptions{To: "Bob"}, "", []string{"assign", "3"}, "assigned: 3 \"Bob's\" to Bob\nnobody was told: the roster could not be read (internal)\n"},
		{WorkItemOptions{Mine: true}, "", []string{"assign", "2"}, "assigned: 2 \"One of the two\" to alice@example.com\n"},
		{WorkItemOptions{Mine: true}, "", []string{"assign", "2"}, "unchanged: 2 \"One of the two\" is already assigned to alice@example.com\n"},
	} {
		if got := f.workItem(t, step.opts, step.stdin, step.args...); got != step.want {
			t.Errorf("%v %+v = %q, want %q", step.args, step.opts, got, step.want)
		}
	}
	for number, want := range map[int]string{1: alice, 2: alice, 3: bob} {
		for _, it := range readBoard(t, folder).Items {
			if it.Number == number && it.AssigneeID != want {
				t.Errorf("work item %d is assigned to the person %q, want %q", number, it.AssigneeID, want)
			}
		}
	}
	mine := func(id string) string {
		as(id)
		return f.workItem(t, WorkItemOptions{Mine: true}, "", "list")
	}
	if got := mine(alice); !strings.Contains(got, "Hers") || !strings.Contains(got, "One of the two") || strings.Contains(got, "Bob's") {
		t.Errorf("alice's own:\n%s", got)
	}
	if got := mine(other); strings.Contains(got, "Hers") || strings.Contains(got, "One of the two") {
		t.Errorf("the other's own:\n%s", got)
	}

	// Bob's machine waits for the owner: no id, and the label alone.
	as("")
	if got := f.workItem(t, WorkItemOptions{Mine: true}, "Whose", "add"); got != "added: 4 \"Whose\" in Todo, assigned to alice@example.com\n" {
		t.Errorf("add with no id = %q", got)
	}
	for _, id := range []string{alice, other} {
		if got := mine(id); !strings.Contains(got, "Whose") {
			t.Errorf("%s does not find what the label may mean:\n%s", id, got)
		}
	}
}

// TestWorkItemAssignsWhatItSays: a name two people go by, on a work item
// that is one of theirs, is written alone, so what the note says is so; a
// session with no id can take it; a label somebody had before becomes the
// one they have; and a person who turned out to be another is that one in a
// running session too.
func TestWorkItemAssignsWhatItSays(t *testing.T) {
	t.Parallel()
	const (
		alice  = "a11ce00000000001"
		other  = "0111e40000000002"
		merged = "3e46ed0000000003"
	)
	f := newFixture(t)
	folder := f.withBoard(t)
	writePerson(t, folder, alice, "alice@example.com", "alice@example.com", "alice@old")
	writePerson(t, folder, other, "alice@example.com", "alice@example.com")
	as := func(id string) {
		m := f.byPID()
		m.SyncAdapter, m.SyncRoot = "syncthing", filepath.Join(f.dirs.Root, "checkout")
		m.BoardFolder, m.LabelOption, m.PersonID = folder, "alice@example.com", id
		f.writeMap(t, m)
	}
	item := func() *workitem.Item { return readBoard(t, folder).Items[0] }

	as(alice)
	f.workItem(t, WorkItemOptions{Mine: true}, "Hers", "add")
	if got := f.workItem(t, WorkItemOptions{To: "alice@example.com"}, "", "assign", "1"); !strings.HasPrefix(got, "assigned: ") || !strings.Contains(got, "\nnote: 2 people") || item().AssigneeID != "" {
		t.Errorf("assign to a name of two = %q, and the work item is %q's", got, item().AssigneeID)
	}
	f.workItem(t, WorkItemOptions{Mine: true}, "", "assign", "1")
	as("")
	if got := f.workItem(t, WorkItemOptions{Mine: true}, "", "assign", "1"); !strings.HasPrefix(got, "assigned: ") || item().AssigneeID != "" {
		t.Errorf("a session with no id takes it: %q, and the work item is %q's", got, item().AssigneeID)
	}
	if got := f.workItem(t, WorkItemOptions{Mine: true}, "", "assign", "1"); !strings.HasPrefix(got, "unchanged: ") {
		t.Errorf("and again: %q", got)
	}
	if got := f.workItem(t, WorkItemOptions{To: "alice@old"}, "", "assign", "1"); got != "assigned: 1 \"Hers\" to alice@example.com\n" || item().AssigneeID != alice {
		t.Errorf("assign to a label of before = %q, and the work item is %q's", got, item().AssigneeID)
	}

	writePerson(t, folder, merged, "alice@example.com", "alice@example.com")
	raw := `{"v":1,"item":"` + merged + `","seq":2,"at":"2026-01-02T00:00:00Z","person":{"name":"alice@example.com","labels":[],"into":"` + alice + `"}}`
	if err := os.WriteFile(filepath.Join(folder, workitem.PeopleDir, merged, "000000002-1767312000000-00000001.json"), []byte(raw), 0o600); err != nil {
		t.Fatal(err)
	}
	as(merged)
	if got := f.workItem(t, WorkItemOptions{Mine: true}, "", "assign", "1"); !strings.HasPrefix(got, "unchanged: ") {
		t.Errorf("a person who is alice by now, on what is alice's: %q", got)
	}
}

// TestWorkItemPageTellsNamesApartInAnyLetters: two choices of one name are
// told apart by the start of their keys, one of them a name with a letter
// of two bytes at the place it is cut.
func TestWorkItemPageTellsNamesApartInAnyLetters(t *testing.T) {
	t.Parallel()
	board := &workitem.Board{Items: []*workitem.Item{
		{ID: "00000000000000a1", Number: 1, Title: "a", List: "todo", Assignee: "José", AssigneeID: "0123456789abcdef"},
		{ID: "00000000000000a2", Number: 2, Title: "b", List: "todo", Assignee: "José"},
	}, Lists: workitem.DefaultLists()}
	data := boardPageFrom(board, "ops", fixtureNow)
	if len(data.Assignees) != 2 || data.Assignees[0].Name != "José (0123)" || data.Assignees[1].Name != "José (josé)" {
		t.Errorf("the choices are %+v", data.Assignees)
	}
}

// TestWorkItemMineGivesNobodysID: bob's machine waits for the owner under
// alice's label. The label is hers alone on the board, and his --mine still
// writes it with no id: who he is is not his label's to say.
func TestWorkItemMineGivesNobodysID(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	writePerson(t, folder, "a11ce00000000001", "alice@example.com", "alice@example.com")
	m := f.byPID()
	m.SyncAdapter, m.SyncRoot = "syncthing", filepath.Join(f.dirs.Root, "checkout")
	m.BoardFolder, m.LabelOption = folder, "alice@example.com"
	f.writeMap(t, m)
	f.workItem(t, WorkItemOptions{Mine: true}, "Whose", "add")
	if raw := boardText(t, folder); strings.Contains(raw, "assignee_id") || strings.Contains(raw, "by_id") {
		t.Errorf("a session with no id wrote one:\n%s", raw)
	}
}

// TestWorkItemAssignKeepsAnIDTheBoardHasNobodyFor: a change can come before
// the file of its person. The label it shows, asked for again, is no other
// assignee, and the id stays.
func TestWorkItemAssignKeepsAnIDTheBoardHasNobodyFor(t *testing.T) {
	t.Parallel()
	const carol = "ca401000000000ff"
	f := newFixture(t)
	folder := f.withBoard(t)
	m := f.byPID()
	m.SyncAdapter, m.SyncRoot = "syncthing", filepath.Join(f.dirs.Root, "checkout")
	m.BoardFolder, m.LabelOption, m.PersonID = folder, "carol@example.com", carol
	f.writeMap(t, m)
	f.workItem(t, WorkItemOptions{Mine: true}, "Hers", "add")
	got := f.workItem(t, WorkItemOptions{To: "carol@example.com"}, "", "assign", "1")
	if id := readBoard(t, folder).Items[0].AssigneeID; !strings.HasPrefix(got, "unchanged: ") || id != carol {
		t.Errorf("assign = %q, and the work item is %q's", got, id)
	}
}

// boardText is every change of a work item, one after another.
func boardText(t *testing.T, folder string) string {
	t.Helper()
	paths, err := filepath.Glob(filepath.Join(folder, workitem.ItemsDir, "*", "*.json"))
	if err != nil || len(paths) == 0 {
		t.Fatalf("no change under %s: %v", folder, err)
	}
	var out strings.Builder
	for _, path := range paths {
		raw, err := os.ReadFile(path)
		if err != nil {
			t.Fatal(err)
		}
		out.Write(raw)
	}
	return out.String()
}

// TestAGivenName (work item 674, ADR 0091): a person who was given a name is
// shown by it alone where they are named in passing, and with their label
// beside it where a line says whose word something is. Every change still
// says the label, by which an older plugin finds them.
func TestAGivenName(t *testing.T) {
	t.Parallel()
	const (
		alice = "a11ce00000000001"
		frank = "f4a2000000000002"
	)
	f := newFixture(t)
	folder := f.withBoard(t)
	writePerson(t, folder, alice, "alice@example.com", "alice@example.com")
	writePerson(t, folder, frank, "frank@example.com", "frank@example.com")
	namePerson(t, folder, alice, "Alice", "alice@example.com")
	namePerson(t, folder, frank, "Frank", "frank@example.com")
	m := f.byPID()
	m.SyncAdapter, m.SyncRoot = "syncthing", filepath.Join(f.dirs.Root, "checkout")
	m.BoardFolder, m.LabelOption, m.PersonID = folder, "alice@example.com", alice
	f.writeMap(t, m)

	if got := f.workItem(t, WorkItemOptions{To: "frank"}, "His", "add"); !strings.HasPrefix(got, "added: 1 \"His\" in Todo, assigned to Frank\n") {
		t.Errorf("add --to a name = %q", got)
	}
	if it := readBoard(t, folder).Items[0]; it.AssigneeID != frank {
		t.Errorf("the work item is %q's", it.AssigneeID)
	}
	wrote := false
	changes, err := filepath.Glob(filepath.Join(folder, workitem.ItemsDir, "*", "*.json"))
	if err != nil {
		t.Fatal(err)
	}
	for _, path := range changes {
		content, err := os.ReadFile(path)
		if err != nil {
			t.Fatal(err)
		}
		wrote = wrote || strings.Contains(string(content), `"assignee":"frank@example.com"`) && strings.Contains(string(content), `"by":"alice@example.com"`)
	}
	if !wrote {
		t.Error("the change does not say the labels")
	}
	if got := f.workItem(t, WorkItemOptions{To: "frank@example.com"}, "", "assign", "1"); !strings.HasPrefix(got, "unchanged: ") {
		t.Errorf("assign by the label = %q", got)
	}
	f.workItem(t, WorkItemOptions{Mine: true}, "Hers", "add")
	if got := f.workItem(t, WorkItemOptions{Mine: true}, "", "list"); !strings.Contains(got, "Hers") || strings.Contains(got, "His") {
		t.Errorf("her own:\n%s", got)
	}

	got := f.decision(t, DecisionOptions{GivenBy: "Frank"}, "question: Which licence?\nanswer: MIT\n", "record", "1")
	hasAll(t, got, "decided by Frank (frank@example.com), written by session", "of Alice (alice@example.com)")
	got = f.workItem(t, WorkItemOptions{}, "", "show", "1")
	hasAll(t, got, "decided by Frank (frank@example.com)", "Frank\n")
	if strings.Contains(got, "assigned to Frank (") {
		t.Errorf("a name in passing has the label beside it:\n%s", got)
	}
	hasAll(t, f.decision(t, DecisionOptions{By: "frank"}, "", "list"), "MIT [decided by Frank (frank@example.com)")
}

// TestNotConfirmed (work item 692, ADR 0096): somebody who waits for the owner's
// word is told apart wherever a line says who wrote, decided, marked or was
// asked, and nowhere else; what they wrote is their person's once the owner has
// spoken, and a board without people says nothing of it.
func TestNotConfirmed(t *testing.T) {
	t.Parallel()
	const (
		bob     = "b0b0000000000003"
		waiting = "3a17000000000009"
		mark    = "name not confirmed"
	)
	f := newFixture(t)
	folder := f.withBoard(t)
	m := f.byPID()
	m.SyncAdapter, m.SyncRoot = "syncthing", filepath.Join(f.dirs.Root, "checkout")
	m.BoardFolder, m.LabelOption = folder, "Rob (bob)"
	f.writeMap(t, m)
	write := func() {
		f.workItem(t, WorkItemOptions{Mine: true}, "Export", "add")
		f.workItem(t, WorkItemOptions{}, "The export is done.", "comment", "1")
		f.decision(t, DecisionOptions{GivenBy: "me"}, "question: Which licence?\nanswer: MIT\n", "record", "1")
		f.decision(t, DecisionOptions{GivenBy: "Dana"}, "question: Which colour?\nanswer: Blue\n", "record", "1")
		f.say(t, Project, ProjectOptions{}, "", "add", "Lantern")
		f.say(t, Requirement, ProjectOptions{}, "It exports", "add", "Lantern")
		f.say(t, Requirement, ProjectOptions{Since: ptrTo("before")}, "", "mark", "Lantern", "R1", "holds")
	}
	pages := func() []string {
		last := workitem.Decisions(readBoard(t, folder).ByNumber(1)[0].Comments)[0]
		return []string{
			f.workItem(t, WorkItemOptions{}, "", "show", "1"), f.decision(t, DecisionOptions{}, "", "list"),
			f.decision(t, DecisionOptions{}, "", "show", "1", last.Version), f.say(t, Requirement, ProjectOptions{}, "", "show", "Lantern", "R1"),
			f.say(t, Project, ProjectOptions{Since: ptrTo("2026-01-01")}, "", "show", "Lantern"),
		}
	}
	write()
	for i, page := range pages() {
		if strings.Contains(page, mark) {
			t.Errorf("page %d of a board without people has the mark:\n%s", i, page)
		}
	}

	// The board has people, and this session is none of them: neither what it
	// wrote with its label alone nor what it writes with the id it waits with.
	writePerson(t, folder, bob, "bob", "bob")
	namePerson(t, folder, bob, "Rob", "bob")
	m.WaitingID = waiting
	f.writeMap(t, m)
	f.workItem(t, WorkItemOptions{}, "And tested.", "comment", "1")
	f.decision(t, DecisionOptions{GivenBy: "me"}, "question: Which day?\nanswer: Friday\n", "record", "1")
	for i, page := range pages() {
		if !strings.Contains(page, "Rob (bob) ("+mark) {
			t.Errorf("page %d has no mark:\n%s", i, page)
		}
	}
	show := f.workItem(t, WorkItemOptions{}, "", "show", "1")
	hasAll(t, show, "by Rob (bob) ("+mark+", session "+m.SessionName+"):\n    And tested.", "decided by Rob (bob) ("+mark+")", "decided by Dana ("+mark+")", "assigned: Rob (bob)\n")

	// He signs in to the app meanwhile, and has a person whom nobody has said who it is.
	dir := filepath.Join(folder, workitem.PeopleDir, waiting)
	if err := os.MkdirAll(dir, 0o700); err != nil {
		t.Fatal(err)
	}
	signedIn := `{"v":1,"item":"` + waiting + `","seq":1,"at":"2026-01-02T00:00:00Z","person":{"name":"Rob (bob)","waits":true}}`
	if err := os.WriteFile(filepath.Join(dir, "000000001-1767312000000-00000002.json"), []byte(signedIn), 0o600); err != nil {
		t.Fatal(err)
	}
	show = f.workItem(t, WorkItemOptions{}, "", "show", "1")
	hasAll(t, show, "by Rob (bob) ("+mark+", session "+m.SessionName+"):\n    And tested.", "decided by Rob (bob) ("+mark+")")

	// The owner says that he is Bob, and what carries the id is Bob's.
	doc := `{"v":1,"item":"` + waiting + `","seq":2,"at":"2026-01-03T00:00:00Z","person":{"name":"Rob (bob)","into":"` + bob + `"}}`
	if err := os.WriteFile(filepath.Join(dir, "000000002-1767398400000-00000003.json"), []byte(doc), 0o600); err != nil {
		t.Fatal(err)
	}
	show = f.workItem(t, WorkItemOptions{}, "", "show", "1")
	hasAll(t, show, "by Rob (session "+m.SessionName+"):\n    And tested.", "Friday")
	for _, c := range readBoard(t, folder).ByNumber(1)[0].Comments {
		if c.Text == "And tested." && c.ByID != bob || c.Decision != nil && c.Decision.Answer == "Friday" && c.Decision.GivenByID != bob {
			t.Errorf("%+v is not Bob's", c)
		}
	}
}

// TestAGivenNameIsNoLabel: a newcomer whose label is a name that a colleague was
// given is not that colleague, to nothing that asks who somebody is.
func TestAGivenNameIsNoLabel(t *testing.T) {
	t.Parallel()
	f, folder := withGiver(t, false)
	writeReports(t, f.noteStateFolder(), `{"version":2,"subscribers":[{"label":"Bobby","recipients":["@stranger"]},{"label":"bob@example.com","recipients":["@bob"]}]}`)
	f.rec.on("session list", okAnswer(rosterWith(true, false)))
	namePerson(t, folder, noteBob, "Bobby", "bob@example.com")

	// Whoever is given work by that name is told as who they are.
	if got := f.workItem(t, WorkItemOptions{To: "bobby"}, "", "assign", "1"); !strings.HasPrefix(got, "assigned: 1 \"Export\" to Bobby\ntold: Bobby at @bob through") {
		t.Errorf("assign printed %q", got)
	}
	sendDoc(t, f)
	out := f.decision(t, DecisionOptions{To: "Bobby", Card: 1}, "Which colour?\n")
	hasAll(t, out, "sent: to bob@example.com at @bob through", "1 waits on Bobby")
	asked := workitem.Decisions(readBoard(t, folder).ByNumber(1)[0].Comments)[0].Ref()
	f.workItem(t, WorkItemOptions{For: new("Bobby")}, "Please look.", "comment", "2")

	f.asNoter(t, folder, "Bobby", "")
	if got := f.workItem(t, WorkItemOptions{Mine: true}, "", "list"); strings.Contains(got, "Export") {
		t.Errorf("the newcomer's own:\n%s", got)
	}
	if got := f.workItem(t, WorkItemOptions{To: "Bobby"}, "", "list"); !strings.Contains(got, "Export") {
		t.Errorf("asked for by the name:\n%s", got)
	}
	f.workItem(t, WorkItemOptions{}, "Done.", "comment", "2")
	board := readBoard(t, folder)
	bob := workitem.Member{ID: noteBob, Label: "bob@example.com"}
	stranger := workitem.Member{Label: "Bobby"}
	item := board.ByNumber(2)[0]
	if len(item.NotesFor(bob)) != 1 || len(item.NotesFor(stranger)) != 0 {
		t.Errorf("the note is for %d and %d", len(item.NotesFor(bob)), len(item.NotesFor(stranger)))
	}
	if q := board.Decision(asked); q == nil || !board.Asked(q, bob) || board.Asked(q, stranger) {
		t.Errorf("the question %+v is not Bob's alone", q)
	}
	// What the newcomer gives Bob is told to him: it is not his own doing.
	if got := f.workItem(t, WorkItemOptions{To: "bob@example.com"}, "", "assign", "3"); !strings.Contains(got, "told: Bobby at @bob through") {
		t.Errorf("the newcomer's assign printed %q", got)
	}
}
