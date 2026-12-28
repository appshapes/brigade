package cases

import (
	"bytes"
	"slices"
	"strings"

	"github.com/appshapes/brigade/internal/conformance"
	"github.com/appshapes/brigade/internal/protocol"
)

// c59BoardApp (cap board.app): on a team of the case's own, O its owner and
// M a member, up to the page where a person signs in, which is no part of
// the protocol. A team with no board has no link to give. With one, `board
// open` gives each member an address and a link of their own, another one each
// time. An invitation for a new person waits in what the owner reads, with
// who made it, and never with its link. A person of the team is invited by
// the owner alone. M cannot withdraw the owner's invitation, and the owner
// can withdraw M's. A person the owner removes makes no link any more, and
// the invitations they made and those for them are gone, but they are a
// member still, and the owner can invite them again. A revocation ends what the member invited too (4.4.13).
func c59BoardApp() conformance.Case {
	return conformance.Case{
		ID:    "C-59",
		Rule:  "4.4.13 who opens a board in a browser",
		Title: "a link is given once and to its maker; an invitation ends with its maker's access, and the owner alone removes",
		Tags:  []string{conformance.TagCore, conformance.TagCap(protocol.CapabilityBoardApp)},
		Run:   runC59,
	}
}

func runC59(t *conformance.T) {
	o, m, created := scratchTeam(t, "c59")
	personOf := func(p *conformance.Principal, who string) string {
		record, _ := t.Register(p, nameFor(t, "C-59", who), nil)
		if listed, _ := record["server_capabilities"].([]any); !slices.Contains(listed, any(protocol.CapabilityBoardApp)) {
			t.Errorf("session register: server_capabilities does not name %s (4.4.2)", protocol.CapabilityBoardApp)
		}
		id, _ := record["person_id"].(string)
		return id
	}
	people := func() *protocol.BoardPeopleResult {
		var res protocol.BoardPeopleResult
		t.OK(t.Exec(o, nil, "board", "people"), &res)
		return &res
	}
	// links is the secret part of every link given, which no other answer
	// may have.
	var links [][]byte
	secret := func(r *conformance.Result, link string) {
		_, after, _ := strings.Cut(link, "#")
		if after == "" {
			after = link
		}
		if bytes.Contains(r.Stderr, []byte(after)) {
			t.Errorf("a link is on stderr (4.4.13)")
		}
		links = append(links, []byte(after))
	}
	open := func(p *conformance.Principal) string {
		r := t.Exec(p, nil, "board", "open")
		var res protocol.BoardOpenResult
		t.OK(r, &res)
		if res.TeamRef != created.TeamRef || res.Link == "" {
			t.Fatalf("board open of a member who never signed in: the team match %v, a link %v; want both (4.4.13)", res.TeamRef == created.TeamRef, res.Link != "")
		}
		secret(r, res.Link)
		return res.Link
	}
	invite := func(p *conformance.Principal, req *protocol.BoardInvite) *protocol.BoardInviteResult {
		r := t.Exec(p, mustMarshal(t, req), "board", "invite")
		var res protocol.BoardInviteResult
		t.OK(r, &res)
		secret(r, res.Link)
		return &res
	}
	conflict := func(what, reason string, r *conformance.Result) {
		if e := t.Fail(r, protocol.CodeConflict); e.Details["reason"] != reason {
			t.Errorf("%s: details.reason %q, want %s (4.4.13)", what, e.Details["reason"], reason)
		}
	}
	refused := func(what, field string, r *conformance.Result) {
		if e := t.Fail(r, protocol.CodeInvalidInput); e.Details["field"] != field {
			t.Errorf("%s: details.field %q, want %s (4.4.13)", what, e.Details["field"], field)
		}
	}
	withdraw := func(id string) []byte { return mustMarshal(t, &protocol.BoardWithdraw{InvitationID: id}) }

	// ---- nothing before the board ----
	conflict("board open before the team has a board", "no_board", t.Exec(o, nil, "board", "open"))
	boardPush(t, o, boardFile("0123456789abcdef", 1, `{}`))
	owner, member := personOf(o, "owner"), personOf(m, "member")
	if owner == "" || member == "" {
		t.Fatalf("session register once the team has a board: a person_id is missing (4.4.12)")
	}

	// ---- a link of one's own ----
	if one, another := open(o), open(o); one == another {
		t.Errorf("board open twice: one link; want another each time (4.4.13)")
	}
	open(m)

	// ---- invitations ----
	first := invite(o, &protocol.BoardInvite{Name: "Dana Li"})
	if first.Waits {
		t.Errorf("board invite under a name that nobody has: waits, want nothing of it (4.4.13)")
	}
	theirs := invite(m, &protocol.BoardInvite{Name: "Kim"})
	named := invite(o, &protocol.BoardInvite{PersonID: member})
	if named.PersonID != member || first.PersonID != "" {
		t.Errorf("board invite: the person of the team match %v, a new person has an id %v; want the first alone (4.4.13)", named.PersonID == member, first.PersonID != "")
	}
	list := people().Invitations
	for _, want := range []struct {
		made *protocol.BoardInviteResult
		by   string
	}{{first, owner}, {theirs, member}, {named, owner}} {
		if !slices.ContainsFunc(list, func(i protocol.BoardInvitation) bool {
			return i.InvitationID == want.made.InvitationID && i.Name == want.made.Name && i.By.PersonID == want.by && i.EndsAt.Equal(want.made.EndsAt)
		}) {
			t.Errorf("board people: an invitation is not there as it was made, with who made it (4.4.13)")
		}
	}
	if len(list) != 3 {
		t.Errorf("board people: %d invitations, want 3 (4.4.13)", len(list))
	}
	// A name that somebody has is refused to nobody, and is no invitation for them.
	second := invite(m, &protocol.BoardInvite{Name: named.Name})
	if second.PersonID != "" || second.Name != named.Name {
		t.Errorf("board invite under the name of somebody of the team: it has an id %v, the name match %v; want a new person of that name (4.4.13)", second.PersonID != "", second.Name == named.Name)
	}
	t.OK(t.Exec(m, withdraw(second.InvitationID), "board", "withdraw"), &protocol.BoardWithdrawResult{})
	refused("board invite of nobody", "person_id", t.Exec(o, mustMarshal(t, &protocol.BoardInvite{PersonID: "0000000000000000"}), "board", "invite"))

	// ---- nobody but the owner ----
	for _, c := range []struct {
		verb string
		doc  []byte
	}{
		{"invite", mustMarshal(t, &protocol.BoardInvite{PersonID: owner})},
		{"remove", mustMarshal(t, &protocol.BoardRemove{PersonID: owner})},
	} {
		foreign := t.Exec(m, c.doc, "board", c.verb)
		t.Fail(foreign, protocol.CodeUnauthorized)
		stranger := t.C()
		t.Rebind(stranger, strangerLike(created.TeamRef))
		unknown := t.Exec(stranger, c.doc, "board", c.verb)
		t.Fail(unknown, protocol.CodeUnauthorized)
		t.Restore(stranger)
		t.SameBytes("board "+c.verb+" by a member vs for a team that does not exist (4.5.7)", foreign, unknown)
	}
	refused("board withdraw of somebody else's", "invitation_id", t.Exec(m, withdraw(first.InvitationID), "board", "withdraw"))

	// ---- withdrawn ----
	var gone protocol.BoardWithdrawResult
	t.OK(t.Exec(o, withdraw(first.InvitationID), "board", "withdraw"), &gone)
	if gone.InvitationID != first.InvitationID || gone.Name != first.Name {
		t.Errorf("board withdraw: another invitation than the one named (4.4.13)")
	}
	refused("board withdraw of one that is gone", "invitation_id", t.Exec(o, withdraw(first.InvitationID), "board", "withdraw"))

	// ---- removed ----
	refused("board remove of the owner", "person_id", t.Exec(o, mustMarshal(t, &protocol.BoardRemove{PersonID: owner}), "board", "remove"))
	for _, changed := range []bool{true, false} {
		var res protocol.BoardRemoveResult
		t.OK(t.Exec(o, mustMarshal(t, &protocol.BoardRemove{PersonID: member}), "board", "remove"), &res)
		if res.Changed != changed || res.PersonID != member || len(res.Installations) != 1 || res.Installations[0].PrincipalRef != m.PrincipalRef {
			t.Errorf("board remove: changed %v, the person match %v, %d installations; want changed %v, the person, and the one that is a member still (4.4.13)", res.Changed, res.PersonID == member, len(res.Installations), changed)
		}
	}
	conflict("board open by a person who was removed", "person_removed", t.Exec(m, nil, "board", "open"))
	conflict("board invite by a person who was removed", "person_removed", t.Exec(m, mustMarshal(t, &protocol.BoardInvite{Name: "Kim"}), "board", "invite"))
	if got := len(people().Invitations); got != 0 {
		t.Errorf("board people after the removal: %d invitations; want none, of what the person made and what was made for them (4.4.13)", got)
	}
	again := invite(o, &protocol.BoardInvite{PersonID: member})
	if list = people().Invitations; len(list) != 1 || list[0].InvitationID != again.InvitationID {
		t.Errorf("board people: %d invitations; want the owner's new one alone, which lets the person in again (4.4.13)", len(list))
	}
	if !slices.ContainsFunc(people().People, func(p protocol.BoardPerson) bool { return p.PersonID == member && p.Removed }) {
		t.Errorf("board people: the person removed is not said to be (4.4.13)")
	}
	personOf(m, "still a member")

	// ---- revoked ----
	n := t.Scratch("n")
	joinTeam(t, n, created.JoinSecret, "c59-second@example.com")
	invite(n, &protocol.BoardInvite{Name: "Lou"})
	if got := len(people().Invitations); got != 2 {
		t.Errorf("board people: %d invitations, want 2 (4.4.13)", got)
	}
	t.OK(t.Exec(o, nil, "team", "revoke-member", "--principal", n.PrincipalRef), &protocol.TeamRevokeMemberResult{})
	if got := len(people().Invitations); got != 1 {
		t.Errorf("board people after the maker of one was revoked: %d invitations, want 1 (4.4.13)", got)
	}

	// ---- and no link anywhere else ----
	for _, args := range [][]string{{"board", "people"}, {"describe"}, {"board", "changes"}} {
		var in []byte
		if args[len(args)-1] == "changes" {
			in = []byte("{}")
		}
		r := t.Exec(o, in, args...)
		t.OKRaw(r)
		for _, link := range links {
			if bytes.Contains(r.Stdout, link) || bytes.Contains(r.Stderr, link) {
				t.Errorf("%s: a link is in it (4.4.13)", strings.Join(args, " "))
			}
		}
	}
}
