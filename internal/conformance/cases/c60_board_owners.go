package cases

import (
	"slices"

	"github.com/appshapes/brigade/internal/conformance"
	"github.com/appshapes/brigade/internal/protocol"
)

// c60BoardOwners (cap board.owners): on a team of the case's own, O made it,
// M is a member, and N joined with M's label. M's person is known by the
// label alone, so nobody can make them an owner. When the owner confirms
// that N is that person, they can be one: N is answered as the owner is from
// then on, and M, whom only the label ties to them, is not. No owner puts
// the other out of the team, and a revocation by version leaves both. Either
// takes the place of the other, the last one keeps it, and a transfer gives
// the place of whoever asks (4.4.10, 4.4.12).
func c60BoardOwners() conformance.Case {
	return conformance.Case{
		ID:    "C-60",
		Rule:  "4.4.12 several owners of a team",
		Title: "an owner makes another, who is answered as the first is; a label makes nobody one, and the last owner stays",
		Tags:  []string{conformance.TagCore, conformance.TagCap(protocol.CapabilityBoardOwners)},
		Run:   runC60,
	}
}

func runC60(t *conformance.T) {
	o, m, created := scratchTeam(t, "c60")
	boardPush(t, o, boardFile("0123456789abcdef", 1, `{}`))
	personOf := func(p *conformance.Principal, who string) string {
		record, _ := t.Register(p, nameFor(t, "C-60", who), nil)
		id, _ := record["person_id"].(string)
		return id
	}
	owner, member := personOf(o, "owner"), personOf(m, "member")
	if owner == "" || member == "" {
		t.Fatalf("session register once the team has a board: a person_id is missing (4.4.12)")
	}
	ask := func(person string, is bool) []byte {
		return mustMarshal(t, &protocol.BoardOwner{PersonID: person, Owner: &is})
	}
	say := func(p *conformance.Principal, person string, is, changed bool) {
		var res protocol.BoardOwnerResult
		t.OK(t.Exec(p, ask(person, is), "board", "owner"), &res)
		if res.TeamRef != created.TeamRef || res.PersonID != person || res.Name == "" || res.Owner != is || res.Changed != changed {
			t.Errorf("board owner: the team match %v, the person match %v, a name %v, owner %v, changed %v; want the person, owner %v, changed %v (4.4.12)",
				res.TeamRef == created.TeamRef, res.PersonID == person, res.Name != "", res.Owner, res.Changed, is, changed)
		}
	}
	conflict := func(what, reason string, r *conformance.Result) {
		if e := t.Fail(r, protocol.CodeConflict); e.Details["reason"] != reason {
			t.Errorf("%s: details.reason %q, want %s (4.4.12)", what, e.Details["reason"], reason)
		}
	}
	refused := func(what, field string, r *conformance.Result) {
		if e := t.Fail(r, protocol.CodeInvalidInput); e.Details["field"] != field {
			t.Errorf("%s: details.field %q, want %s (4.4.12)", what, e.Details["field"], field)
		}
	}
	// owners are the persons that the list p reads says own the team.
	owners := func(p *conformance.Principal) []string {
		var res protocol.BoardPeopleResult
		t.OK(t.Exec(p, nil, "board", "people"), &res)
		var ids []string
		for i := range res.People {
			if res.People[i].Owner {
				ids = append(ids, res.People[i].PersonID)
			}
		}
		slices.Sort(ids)
		return ids
	}
	both := []string{owner, member}
	slices.Sort(both)

	// ---- whom only a label says ----
	conflict("board owner of a person whom only a label says", protocol.ReasonNotKnownYet, t.Exec(o, ask(member, true), "board", "owner"))
	refused("board owner of nobody", "person_id", t.Exec(o, ask("0000000000000000", true), "board", "owner"))
	if got := owners(o); !slices.Equal(got, []string{owner}) {
		t.Errorf("board people: %d owners, want whoever made the team alone (4.4.12)", len(got))
	}

	// ---- another owner ----
	n := t.Scratch("n")
	joinTeam(t, n, created.JoinSecret, "C60-MEMBER@example.com")
	var list protocol.BoardPeopleResult
	t.OK(t.Exec(o, nil, "board", "people"), &list)
	i := slices.IndexFunc(list.Waiting, func(l protocol.BoardLine) bool { return l.PrincipalRef == n.PrincipalRef })
	if i < 0 {
		t.Fatalf("board people: no line waits for an installation whose label another has (4.4.12)")
	}
	t.OK(t.Exec(o, mustMarshal(t, &protocol.BoardConfirm{Lines: []string{list.Waiting[i].Line}}), "board", "confirm"), &protocol.BoardConfirmResult{})
	foreign := t.Exec(n, ask(member, true), "board", "owner")
	t.Fail(foreign, protocol.CodeUnauthorized)
	stranger := t.C()
	t.Rebind(stranger, strangerLike(created.TeamRef))
	unknown := t.Exec(stranger, ask(member, true), "board", "owner")
	t.Fail(unknown, protocol.CodeUnauthorized)
	t.Restore(stranger)
	t.SameBytes("board owner by a member vs for a team that does not exist (4.5.7)", foreign, unknown)
	say(o, member, true, true)
	say(o, member, true, false)
	for _, p := range []*conformance.Principal{o, n} {
		if got := owners(p); !slices.Equal(got, both) {
			t.Errorf("board people for each of the two: %d owners, want both (4.4.12)", len(got))
		}
	}
	t.Fail(t.Exec(m, nil, "board", "people"), protocol.CodeUnauthorized)

	// ---- neither puts the other out ----
	refused("team revoke-member of another owner", "principal_ref", t.Exec(o, nil, "team", "revoke-member", "--principal", n.PrincipalRef))
	refused("team revoke-member of whoever made the team, by another owner", "principal_ref", t.Exec(n, nil, "team", "revoke-member", "--principal", o.PrincipalRef))
	var swept protocol.TeamRevokeByVersionResult
	t.OK(t.Exec(n, nil, "team", "revoke-member", "--max-version", "1"), &swept)
	if swept.Revoked != 1 {
		t.Errorf("team revoke-member by version: %d revoked, want the one member who is no owner (4.4.10)", swept.Revoked)
	}
	if got := owners(o); !slices.Equal(got, both) {
		t.Errorf("board people after a revocation by version: %d owners, want both (4.4.10)", len(got))
	}

	// ---- and one always stays ----
	say(n, owner, false, true)
	t.Fail(t.Exec(o, nil, "board", "people"), protocol.CodeUnauthorized)
	conflict("board owner that takes it from the last one", protocol.ReasonLastOwner, t.Exec(n, ask(member, false), "board", "owner"))
	t.OK(t.Exec(n, nil, "team", "transfer", "--principal", o.PrincipalRef), &protocol.TeamTransferResult{})
	t.Fail(t.Exec(n, nil, "board", "people"), protocol.CodeUnauthorized)
	if got := owners(o); !slices.Equal(got, []string{owner}) {
		t.Errorf("board people after a transfer: %d owners, want the one it names alone (4.4.10)", len(got))
	}
}
