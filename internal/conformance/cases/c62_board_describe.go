package cases

import (
	"strings"

	"github.com/appshapes/brigade/internal/conformance"
	"github.com/appshapes/brigade/internal/protocol"
)

// c62BoardDescribe (cap board.describe): on a team of the case's own, O its
// owner and M a member. M says what they do, the owner reads it in `board
// people` and says something else, and an empty text takes it away; the name
// M was given stays through all of it. A member describes nobody else, and a
// text that is too long or not there is refused (4.4.12).
func c62BoardDescribe() conformance.Case {
	return conformance.Case{
		ID:    "C-62",
		Rule:  "4.4.12 what is said of a person",
		Title: "a member says what they do, and an owner of anybody; it leaves their name, and nobody else says it",
		Tags:  []string{conformance.TagCore, conformance.TagCap(protocol.CapabilityBoardDescribe)},
		Run:   runC62,
	}
}

func runC62(t *conformance.T) {
	o, m, _ := scratchTeam(t, "c62")
	boardPush(t, o, boardFile("0123456789abcdef", 1, `{}`))
	personOf := func(p *conformance.Principal, who string) string {
		record, _ := t.Register(p, nameFor(t, "C-62", who), nil)
		id, _ := record["person_id"].(string)
		return id
	}
	owner, member := personOf(o, "owner"), personOf(m, "member")
	if owner == "" || member == "" {
		t.Fatalf("session register once the team has a board: a person_id is missing (4.4.12)")
	}
	t.OK(t.Exec(m, mustMarshal(t, &protocol.BoardName{Name: "Dana"}), "board", "name"), &protocol.BoardNameResult{})
	// holds is what the owner is told of the member, whose name is as it was.
	holds := func(want string) {
		var list protocol.BoardPeopleResult
		t.OK(t.Exec(o, nil, "board", "people"), &list)
		for _, p := range list.People {
			if is := p.PersonID == member; is && (p.Says != want || p.Name != "Dana") || !is && p.Says != "" {
				t.Errorf("board people: the member %v, says %q, name %q; want %q of the member alone, and their name (4.4.12)", is, p.Says, p.Name, want)
			}
		}
	}
	for _, c := range []struct {
		by      *conformance.Principal
		person  string
		says    string
		changed bool
	}{
		{m, "", "Design, and the app", true},
		{o, member, "Design, and the app", false},
		{o, member, "The app", true},
		{m, member, "", true},
	} {
		var res protocol.BoardDescribeResult
		t.OK(t.Exec(c.by, mustMarshal(t, &protocol.BoardDescribe{PersonID: c.person, Says: &c.says}), "board", "describe"), &res)
		if res.PersonID != member || res.Says != c.says || res.Changed != c.changed {
			t.Errorf("board describe with %q: the member %v, says %q, changed %v; want them, that and %v (4.4.12)", c.says, res.PersonID == member, res.Says, res.Changed, c.changed)
		}
		holds(c.says)
	}
	says := "The owner"
	if e := t.Fail(t.Exec(m, mustMarshal(t, &protocol.BoardDescribe{PersonID: owner, Says: &says}), "board", "describe"), protocol.CodeUnauthorized); e.Details["reason"] != "not_yours" {
		t.Errorf("board describe of somebody else by a member: details.reason %q, want not_yours (4.4.12)", e.Details["reason"])
	}
	for _, body := range []string{`{}`, `{"says":"` + strings.Repeat("x", protocol.MaxPersonSaysRunes+1) + `"}`} {
		if e := t.Fail(t.Exec(m, []byte(body), "board", "describe"), protocol.CodeInvalidInput); e.Details["field"] != "says" {
			t.Errorf("board describe with no text, or one too long: details.field %q, want says (4.4.12)", e.Details["field"])
		}
	}
}
