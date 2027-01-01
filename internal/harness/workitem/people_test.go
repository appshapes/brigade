package workitem

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

const (
	aliceID  = "a11ce00000000001"
	mergedID = "3e46ed0000000002"
	otherID  = "0111e40000000003"
)

// person puts a person into the folder, as the team's server does.
func person(t *testing.T, folder, id, doc string) {
	t.Helper()
	dir := filepath.Join(folder, PeopleDir, id)
	if err := os.MkdirAll(dir, 0o700); err != nil {
		t.Fatal(err)
	}
	raw := `{"v":1,"item":"` + id + `","seq":1,"at":"2026-01-01T00:00:00Z","person":` + doc + `}`
	if err := os.WriteFile(filepath.Join(dir, "000000001-1767225600000-00000001.json"), []byte(raw), 0o600); err != nil {
		t.Fatal(err)
	}
}

// TestEveryChangeOfTheListsCarriesItsWritersID: a rename and a hide are
// changes like every other. The committed cases have no act for either.
func TestEveryChangeOfTheListsCarriesItsWritersID(t *testing.T) {
	c := newClock()
	s := Store{Folder: t.TempDir(), Now: c.now}
	who := Author{Member: "alice@example.com", ID: aliceID}
	if err := s.RenameList(read(t, s.Folder), List{Key: "doing", Name: "Busy"}, who); err != nil {
		t.Fatal(err)
	}
	hide(t, s, who, "Done", true)
	hide(t, s, who, "Done", false)
	files, err := os.ReadDir(filepath.Join(s.Folder, ListsDir))
	if err != nil || len(files) != 3 {
		t.Fatalf("change files = %v, %v", files, err)
	}
	for _, f := range files {
		raw, err := os.ReadFile(filepath.Join(s.Folder, ListsDir, f.Name()))
		if err != nil || !strings.Contains(string(raw), `"by_id":"`+aliceID+`"`) {
			t.Errorf("%v: no id of the writer in %s", err, raw)
		}
	}
}

// TestAssignedToFollowsThePerson: a person who turned out to be another is
// that one to a filter, by either id and by the label both have; a name that
// is two people's finds by the id alone what has one; and a label that the
// board has nobody for is found by that label.
func TestAssignedToFollowsThePerson(t *testing.T) {
	folder := t.TempDir()
	person(t, folder, aliceID, `{"name":"alice","labels":[{"label":"alice"}]}`)
	person(t, folder, mergedID, `{"name":"alice","labels":[{"label":"alice"}],"into":"`+aliceID+`"}`)
	person(t, folder, otherID, `{"name":"alice","labels":[{"label":"sam"}]}`)
	b := read(t, folder)

	if got := b.Called("sam"); len(got) != 1 || got[0] != otherID {
		t.Errorf("sam is %v", got)
	}
	if got := strings.Join(b.Called("alice"), " "); got != otherID+" "+aliceID {
		t.Errorf("alice is %s; want the two people of that name, and not the one who is another by now", got)
	}
	hers := &Item{Assignee: "alice", AssigneeID: aliceID}
	nobodys := &Item{Assignee: "carol"}
	for _, c := range []struct {
		name string
		it   *Item
		who  Member
		want bool
	}{
		{"her id", hers, Member{ID: aliceID, Label: "alice"}, true},
		{"the id she had before", hers, Member{ID: mergedID, Label: "alice"}, true},
		{"somebody else of her name", hers, Member{ID: otherID, Label: "alice"}, false},
		{"a label the board has nobody for", nobodys, Member{Label: "Carol"}, true},
		{"and the session that has it", nobodys, Member{ID: "ca401000000000ff", Label: "carol"}, true},
		{"and another", nobodys, Member{ID: aliceID, Label: "alice"}, false},
	} {
		if got := b.AssignedTo(c.it, c.who); got != c.want {
			t.Errorf("%s: %v, want %v", c.name, got, c.want)
		}
	}
}

// TestWhatAGatewayIsCalledIsNobodysLabel: a session with that label is somebody
// else, whether the name is the gateway's own or one that it was given.
func TestWhatAGatewayIsCalledIsNobodysLabel(t *testing.T) {
	folder := t.TempDir()
	const gateway = `"gateway":{"kind":"slack","name":"Slack"}}`
	person(t, folder, aliceID, `{"name":"Slack",`+gateway)
	person(t, folder, mergedID, `{"name":"Harbour chat","named":{"by_id":"`+otherID+`"},"gateway":{"kind":"msteams","name":"Microsoft Teams"}}`)
	b := read(t, folder)
	if got := b.Called("slack"); len(got) != 1 || got[0] != aliceID {
		t.Errorf("Slack is %v, want the gateway", got)
	}
	if got := b.GoBy("slack"); len(got) != 0 {
		t.Errorf("%v go by Slack, want nobody", got)
	}
	if got := b.LabelFor("Slack"); got != "Slack" {
		t.Errorf("the label for Slack is %q", got)
	}
	if got := b.Called("harbour chat"); len(got) != 1 || got[0] != mergedID {
		t.Errorf("Harbour chat is %v, want the other gateway", got)
	}
	if got := b.GoBy("harbour chat"); len(got) != 0 {
		t.Errorf("%v go by Harbour chat, want nobody", got)
	}
	// Somebody who has that name is who it means, and nobody has to say which of two.
	person(t, folder, otherID, `{"name":"Slack","named":{"label":"lee"},"labels":[{"label":"lee"}]}`)
	b = read(t, folder)
	if got := b.Called("Slack"); len(got) != 1 || got[0] != otherID {
		t.Errorf("Slack is %v, want the person", got)
	}
	if got := b.LabelFor("Slack"); got != "lee" {
		t.Errorf("the label for Slack is %q, want the person's", got)
	}
}
