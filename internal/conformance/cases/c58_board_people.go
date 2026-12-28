package cases

import (
	"slices"
	"strings"

	"github.com/appshapes/brigade/internal/conformance"
	"github.com/appshapes/brigade/internal/protocol"
)

// c58BoardPeople (cap board.people): on a team of the case's own, O its
// owner and M a member. A team with no board has nobody. The first push
// makes a person for each label: O's and M's next registrations answer two
// ids, and the board has a file of each. N joins with M's label in capitals:
// its registration answers no id, and a line waits that says N is M's
// person, apart. The four commands are unauthorized to M, byte for byte as
// for a team that does not exist. Confirming the whole list confirms
// nothing, and a line that is none confirms nothing either. A part makes N
// a person of its own, a join makes it M's person, and a confirmation of the
// line a third installation waits with does the same; each is what that
// installation's next registration answers (4.4.12).
func c58BoardPeople() conformance.Case {
	return conformance.Case{
		ID:    "C-58",
		Rule:  "4.4.12 the people of a board",
		Title: "a label two installations share gives the second no person; the team's owner alone says who it is",
		Tags:  []string{conformance.TagCore, conformance.TagCap(protocol.CapabilityBoardPeople)},
		Run:   runC58,
	}
}

func runC58(t *conformance.T) {
	o, m, created := scratchTeam(t, "c58")
	waitsWith := ""
	personOf := func(p *conformance.Principal, who string) string {
		record, _ := t.Register(p, nameFor(t, "C-58", who), nil)
		id, _ := record["person_id"].(string)
		if _, there := record["person_id"]; there && !protocol.ValidPersonID(id) {
			t.Errorf("session register of %s: person_id %q is none (4.4.12)", who, id)
		}
		// A backend may say what somebody who waits writes meanwhile.
		waitsWith, _ = record["waiting_id"].(string)
		if _, there := record["waiting_id"]; there && (!protocol.ValidPersonID(waitsWith) || id != "") {
			t.Errorf("session register of %s: waiting_id %q with a person_id %v; want an id, and never both (4.4.12)", who, waitsWith, id != "")
		}
		return id
	}
	people := func() *protocol.BoardPeopleResult {
		var res protocol.BoardPeopleResult
		t.OK(t.Exec(o, nil, "board", "people"), &res)
		if res.TeamRef != created.TeamRef || !res.MoveDone {
			t.Errorf("board people: team_ref match %v, move_done %v; want the team, and true for one that was made here (4.4.12)", res.TeamRef == created.TeamRef, res.MoveDone)
		}
		return &res
	}
	// waits is the line N, or another, waits with.
	waits := func(p *conformance.Principal, person string) *protocol.BoardLine {
		list := people()
		i := slices.IndexFunc(list.Waiting, func(l protocol.BoardLine) bool { return l.PrincipalRef == p.PrincipalRef })
		if i < 0 {
			t.Fatalf("board people: no line waits for an installation whose label another has (4.4.12)")
		}
		if l := &list.Waiting[i]; l.PersonID != person || !l.Apart || len(list.Waiting) != 1 {
			t.Errorf("board people: %d lines wait, the person match %v, apart %v; want one, the label's person, apart (4.4.12)", len(list.Waiting), l.PersonID == person, l.Apart)
		}
		return &list.Waiting[i]
	}

	// ---- nobody before the board, and everybody with it ----
	if id := personOf(o, "before"); id != "" {
		t.Errorf("session register before the team has a board: person_id is there; want none (4.4.12)")
	}
	if list := people(); len(list.People)+len(list.Waiting) != 0 {
		t.Errorf("board people of a team with no board: %d people, %d waiting; want none (4.4.12)", len(list.People), len(list.Waiting))
	}
	boardPush(t, o, boardFile("0123456789abcdef", 1, `{}`))
	owner, member := personOf(o, "owner"), personOf(m, "member")
	if owner == "" || member == "" || owner == member {
		t.Fatalf("session register once the team has a board: the owner's person %v, the member's %v, the same %v; want two (4.4.12)", owner != "", member != "", owner == member)
	}
	files := boardChanges(t, m, "", 0).Changes
	for _, id := range []string{owner, member} {
		if !slices.ContainsFunc(files, func(c protocol.BoardChange) bool { return strings.HasPrefix(c.Path, "people/"+id+"/") }) {
			t.Errorf("board changes: no file of a person (4.4.12)")
		}
	}

	// ---- a label that is somebody's ----
	n := t.Scratch("n")
	joinTeam(t, n, created.JoinSecret, "C58-MEMBER@example.com")
	if id := personOf(n, "second"); id != "" {
		t.Errorf("session register of an installation whose label another has: person_id is there; want none (4.4.12)")
	}
	line := waits(n, member)
	waited := waitsWith
	if personOf(n, "waits-still"); waitsWith != waited {
		t.Errorf("session register of one who waits, again: another waiting_id; want the same (4.4.12)")
	}

	// ---- nobody but the owner ----
	commands := []struct {
		verb string
		doc  []byte
	}{
		{"people", nil},
		{"confirm", mustMarshal(t, &protocol.BoardConfirm{Lines: []string{line.Line}})},
		{"join", mustMarshal(t, &protocol.BoardJoin{Into: owner, PersonID: member})},
		{"part", mustMarshal(t, &protocol.BoardPart{PrincipalRef: n.PrincipalRef})},
	}
	for _, c := range commands {
		foreign := t.Exec(m, c.doc, "board", c.verb)
		t.Fail(foreign, protocol.CodeUnauthorized)
		stranger := t.C()
		t.Rebind(stranger, strangerLike(created.TeamRef))
		unknown := t.Exec(stranger, c.doc, "board", c.verb)
		t.Fail(unknown, protocol.CodeUnauthorized)
		t.Restore(stranger)
		t.SameBytes("board "+c.verb+" by a member vs for a team that does not exist (4.5.7)", foreign, unknown)
	}

	// ---- what confirms nothing ----
	confirm := func(req *protocol.BoardConfirm) *protocol.BoardConfirmResult {
		var res protocol.BoardConfirmResult
		t.OK(t.Exec(o, mustMarshal(t, req), "board", "confirm"), &res)
		return &res
	}
	if res := confirm(&protocol.BoardConfirm{All: true}); len(res.Confirmed) != 0 || len(res.Waiting) != 1 {
		t.Errorf("board confirm of the whole list: %d confirmed, %d wait; want the line that stands apart left out (4.4.12)", len(res.Confirmed), len(res.Waiting))
	}
	refused := func(what, field string, doc []byte, verb string) {
		if e := t.Fail(t.Exec(o, doc, "board", verb), protocol.CodeInvalidInput); e.Details["field"] != field {
			t.Errorf("%s: details.field %q, want %s (4.4.12)", what, e.Details["field"], field)
		}
	}
	none := strings.Map(func(r rune) rune { return rune("123456789abcdef0"[strings.IndexRune("0123456789abcdef", r)]) }, line.Line)
	refused("board confirm of a line that is none", "lines", mustMarshal(t, &protocol.BoardConfirm{Lines: []string{line.Line, none}}), "confirm")
	refused("board join of nobody", "person_id", mustMarshal(t, &protocol.BoardJoin{Into: owner, PersonID: "0000000000000000"}), "join")
	refused("board join of one with itself", "person_id", mustMarshal(t, &protocol.BoardJoin{Into: owner, PersonID: owner}), "join")
	refused("board part of no installation", "principal_ref", mustMarshal(t, &protocol.BoardPart{PrincipalRef: strangerLike(o.PrincipalRef)}), "part")

	// ---- the owner's word ----
	var parted protocol.BoardPartResult
	t.OK(t.Exec(o, commands[3].doc, "board", "part"), &parted)
	if parted.PrincipalRef != n.PrincipalRef || parted.PersonID == member || parted.PersonID == owner {
		t.Errorf("board part: the installation match %v, a person there was %v; want a new one (4.4.12)", parted.PrincipalRef == n.PrincipalRef, parted.PersonID == member || parted.PersonID == owner)
	}
	if waited != "" && parted.PersonID != waited {
		t.Errorf("board part of one who waited: the new person has not the id they waited with (4.4.12)")
	}
	if id := personOf(n, "parted"); id != parted.PersonID {
		t.Errorf("session register after board part: person_id is not the new person's (4.4.12)")
	}
	if list := people(); len(list.People) != 3 || len(list.Waiting) != 0 {
		t.Errorf("board people after board part: %d people, %d waiting; want 3 and none (4.4.12)", len(list.People), len(list.Waiting))
	}
	// A person is said to be nobody else by their id, on a backend that takes one.
	alone := t.Exec(o, mustMarshal(t, &protocol.BoardPart{PersonID: parted.PersonID}), "board", "part")
	if env := alone.Envelope; env == nil || env.OK || env.Error.Details["field"] != "principal_ref" {
		var still protocol.BoardPartResult
		if t.OK(alone, &still); still.PersonID != parted.PersonID || still.PrincipalRef != "" {
			t.Errorf("board part of a person: another person %v, an installation %v; want the person and no installation (4.4.12)", still.PersonID != parted.PersonID, still.PrincipalRef != "")
		}
		refused("board part of nobody", "person_id", mustMarshal(t, &protocol.BoardPart{PersonID: "0000000000000000"}), "part")
	}
	var joined protocol.BoardJoinResult
	t.OK(t.Exec(o, mustMarshal(t, &protocol.BoardJoin{Into: member, PersonID: parted.PersonID}), "board", "join"), &joined)
	if id := personOf(n, "joined"); joined.PersonID != member || id != member {
		t.Errorf("board join: answers the person joined into %v, and the registration after it %v; want both (4.4.12)", joined.PersonID == member, id == member)
	}
	// ---- the name a person is shown with ----
	name := func(who *conformance.Principal, req *protocol.BoardName) *protocol.BoardNameResult {
		var res protocol.BoardNameResult
		t.OK(t.Exec(who, mustMarshal(t, req), "board", "name"), &res)
		return &res
	}
	if res := name(m, &protocol.BoardName{Name: "Dana"}); res.PersonID != member || res.Name != "Dana" || !res.Changed {
		t.Errorf("board name by a member for themselves: their person %v, name %q, changed %v (4.4.12)", res.PersonID == member, res.Name, res.Changed)
	}
	if res := name(o, &protocol.BoardName{PersonID: member, Name: "Dana"}); res.Changed {
		t.Errorf("board name with the name they have: changed (4.4.12)")
	}
	for _, p := range people().People {
		if is := p.PersonID == member; is != (p.Named != nil) || is && (p.Name != "Dana" || p.Named.ByID != member) {
			t.Errorf("board people after board name: the member %v, name %q, named %v (4.4.12)", is, p.Name, p.Named != nil)
		}
	}
	if e := t.Fail(t.Exec(m, mustMarshal(t, &protocol.BoardName{PersonID: owner, Name: "Kim"}), "board", "name"), protocol.CodeUnauthorized); e.Details["reason"] != "not_yours" {
		t.Errorf("board name of somebody else by a member: details.reason %q, want not_yours (4.4.12)", e.Details["reason"])
	}
	if e := t.Fail(t.Exec(o, mustMarshal(t, &protocol.BoardName{Name: "DANA"}), "board", "name"), protocol.CodeConflict); e.Details["reason"] != protocol.ReasonNameTaken {
		t.Errorf("board name with a name somebody has: details.reason %q, want %s (4.4.12)", e.Details["reason"], protocol.ReasonNameTaken)
	}
	if res := name(m, &protocol.BoardName{}); res.Name == "Dana" || !res.Changed {
		t.Errorf("board name with none: name %q, changed %v; want the label (4.4.12)", res.Name, res.Changed)
	}
	// A backend may have an installation wait under a name that somebody had before. It is somebody new by the owner's word.
	before := t.Scratch("before")
	joinTeam(t, before, created.JoinSecret, "DANA")
	if personOf(before, "name-from-before") == "" {
		waits(before, member)
		t.OK(t.Exec(o, mustMarshal(t, &protocol.BoardPart{PrincipalRef: before.PrincipalRef}), "board", "part"), &parted)
		if id := personOf(before, "name-from-before-parted"); id != parted.PersonID || id == member {
			t.Errorf("session register after board part of one who waited under a name from before: the new person %v, the one who had it %v; want the new one (4.4.12)", id == parted.PersonID, id == member)
		}
	}
	last := t.Scratch("last")
	joinTeam(t, last, created.JoinSecret, "c58-member@example.com")
	personOf(last, "last")
	line = waits(last, member)
	if res := confirm(&protocol.BoardConfirm{Lines: []string{line.Line}}); len(res.Confirmed) != 1 || res.Confirmed[0].Line != line.Line || len(res.Waiting) != 0 {
		t.Errorf("board confirm: %d confirmed, %d wait; want the line named, and none (4.4.12)", len(res.Confirmed), len(res.Waiting))
	}
	if id := personOf(last, "confirmed"); id != member {
		t.Errorf("session register after board confirm: person_id is not the person confirmed (4.4.12)")
	}
}
