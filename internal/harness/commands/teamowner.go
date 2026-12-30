package commands

import (
	"cmp"
	"context"
	"errors"
	"io"
	"slices"
	"strings"

	"github.com/appshapes/brigade/internal/harness/adapterclient"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// `brigade team owner add|remove <person>` (work item 773, ADR 0129): a
// team on a Brigade server has several owners, all equal, and each is a
// person of its board. Whoever is made one does what every owner does, so
// the command is an act of administration like `team transfer`, and like it
// refuses in a session.

const (
	ownerAdd    = "add"
	ownerRemove = "remove"

	// TeamOwnerUsage is the whole `usage` message for words that are none.
	TeamOwnerUsage = "team owner takes add <person> or remove <person>; `brigade board people` prints the persons, and who of them owns the team, " +
		"and each is named by the first characters of the id, or by a name that is theirs alone"
	// RefusalOwnerInSession is the refusal in a session, with the place where
	// an owner does it with nothing but a browser.
	RefusalOwnerInSession = RefusalAdminInSession + "; an owner can also say it in the board's app, on the page People"
	// ownerHowKnown says how somebody comes to be known for certain.
	ownerHowKnown = "they are once they have signed in with the link that `brigade board open` gives them on their own computer"
	// ownerDeclined is what an answer that is no yes comes to.
	ownerDeclined = "nothing was changed: who owns the team is asked first, and only y or yes is a yes"
	// ownerOtherBackend is the refusal on a backend that is no Brigade server.
	ownerOtherBackend = "this team is on another backend than a Brigade server, where a team has one owner; `brigade team transfer` gives that place to somebody else"
)

// teamOwnerResult is the --json result.
type teamOwnerResult struct {
	protocol.BoardOwnerResult
	Note string `json:"note"`
}

// teamOwner implements `brigade team owner`.
func (inv Invocation) teamOwner(raw rawArgs) error {
	if inv.inSession() {
		return inSessionRefusal(RefusalOwnerInSession)
	}
	if len(raw.Rest) != 2 || raw.Rest[0] != ownerAdd && raw.Rest[0] != ownerRemove || strings.HasPrefix(raw.Rest[1], "-") {
		return usage(TeamOwnerUsage)
	}
	add, word := raw.Rest[0] == ownerAdd, raw.Rest[1]
	t, err := inv.resolveSession(raw.Team)
	if err != nil {
		return err
	}
	if !slices.Contains(t.describe.Capabilities, protocol.CapabilityBoardOwners) {
		return &protocol.Error{Code: protocol.CodeConfig, Message: ownerOtherBackend, Details: map[string]string{"reason": protocol.ReasonServerLacksOwners}}
	}
	list, err := boardPeopleOf(t.client)
	if err != nil {
		return adminRefused(err)
	}
	req := &protocol.BoardOwner{Owner: &add}
	who, known := "", ""
	if w := list.OwnerWaits; w != nil && !add && (named(w.PrincipalRef, word) || workitem.SameMember(labelLine(w.HumanLabel), labelLine(word))) {
		// A computer often waits because its label is somebody's already.
		if !named(w.PrincipalRef, word) && namesOwner(list, word) {
			return boardNotOne("person_id", "that names an owner of the team, and a computer that owns it as well; name the one you mean by the first characters of the id that `brigade board people` prints behind it")
		}
		req.PrincipalRef, who = w.PrincipalRef, installationLine(w.HumanLabel, w.PrincipalRef)
	} else {
		if req.PersonID, err = onePerson(list, word); err != nil {
			return err
		}
		who = knownLine(list.People, req.PersonID)
		person := personOf(list.People, req.PersonID)
		if person.Owner == add {
			// There is nothing to ask about, and nothing to send.
			return inv.ownerSaid(&protocol.BoardOwnerResult{TeamRef: list.TeamRef, PersonID: person.PersonID, Name: person.Name, Owner: add}, who)
		}
		known = knownBy(person)
	}
	if err := inv.asksOwner(who, known, add); err != nil {
		return err
	}
	res, err := call(func(ctx context.Context) (*protocol.BoardOwnerResult, error) { return t.client.BoardOwner(ctx, req) })
	var perr *protocol.Error
	if errors.As(err, &perr) && perr.Details["reason"] == protocol.ReasonNotKnownYet {
		out := *perr
		out.Message = perr.Message + "; " + ownerHowKnown
		return &out
	}
	if err != nil {
		return adminRefused(err)
	}
	res.TeamRef, res.PrincipalRef, res.Name = sanitizeID(res.TeamRef), sanitizeID(res.PrincipalRef), protocol.SanitizeLabel(res.Name)
	return inv.ownerSaid(res, who)
}

// knownBy is what somebody signs in with, or else what their computers are
// called: a name can be anybody's.
func knownBy(p *protocol.BoardPerson) string {
	var accounts, computers []string
	for _, a := range p.Accounts {
		accounts = append(accounts, boardWord(cmp.Or(a.Address, a.Name)))
	}
	for _, in := range p.Installations {
		if in.Active && in.Confirmed {
			computers = append(computers, installationLine(in.HumanLabel, in.PrincipalRef))
		}
	}
	switch {
	case len(accounts) > 0:
		return ", who signs in as " + strings.Join(accounts, " and ") + ","
	case len(computers) > 0:
		return ", who has not signed in to the board's app and is in the team with " + strings.Join(computers, " and ") + ","
	}
	return ", who has not signed in to the board's app and has no computer in the team that is theirs for certain,"
}

// asksOwner asks before anything is sent, and says whom it is about by what
// they sign in with (the owner's decision 773 2e0c66f2). The question goes
// to stderr, and a script answers it on stdin.
func (inv Invocation) asksOwner(who, known string, add bool) error {
	question := "make " + who + known + " an owner of the team? They can then do everything that you can: say who somebody is, remove people, " +
		"change the team's join secret, make other owners, and take the ownership away from you. Every owner can take it away from them again."
	if !add {
		question = "take the ownership away from " + who + strings.TrimSuffix(known, ",") + "? They are not asked first, and stay in the team. Only an owner can give it back."
	}
	yes, err := inv.confirm(question + " [y/N] ")
	if err != nil && !errors.Is(err, io.EOF) {
		return err
	}
	if !yes {
		return &protocol.Error{Code: protocol.CodeUsage, Message: ownerDeclined, Details: map[string]string{"reason": "declined"}}
	}
	return nil
}

// ownerSaid prints what became of it.
func (inv Invocation) ownerSaid(res *protocol.BoardOwnerResult, who string) error {
	add := res.Owner
	if inv.JSON {
		return writeJSON(inv.Out, teamOwnerResult{BoardOwnerResult: *res, Note: BoardPeopleNote})
	}
	switch {
	case !res.Changed && add:
		return writeLines(inv.Out, who+" is an owner of the team already: nothing changed")
	case !res.Changed:
		return writeLines(inv.Out, who+" is no owner of the team: nothing changed")
	case add:
		return writeLines(inv.Out, who+" is an owner of the team from now on, and can do everything that you can: say who somebody is, remove people, "+
			"change the team's join secret, and make other owners. They can also take the ownership away from you",
			"every owner can take it away again: `brigade team owner remove "+res.PersonID[:8]+"`")
	}
	return writeLines(inv.Out, who+" is no owner of the team any more, and stays in the team")
}

// namesOwner says whether a word names a person who owns the team.
func namesOwner(list *protocol.BoardPeopleResult, word string) bool {
	return slices.ContainsFunc(list.People, func(p protocol.BoardPerson) bool {
		_, err := onePerson(&protocol.BoardPeopleResult{People: []protocol.BoardPerson{p}}, word)
		return p.Owner && err == nil
	})
}

// boardPeopleOf is the list of a team's people, with every text of a
// member's cleaned.
func boardPeopleOf(c *adapterclient.Client) (*protocol.BoardPeopleResult, error) {
	list, err := call(func(ctx context.Context) (*protocol.BoardPeopleResult, error) { return c.BoardPeople(ctx) })
	if err != nil {
		return nil, err
	}
	list.TeamRef = sanitizeID(list.TeamRef)
	cleanBoardPeople(list.People, list.Waiting)
	cleanInvitations(list.Invitations)
	if w := list.OwnerWaits; w != nil {
		w.PrincipalRef, w.HumanLabel = sanitizeID(w.PrincipalRef), protocol.SanitizeLabel(w.HumanLabel)
		cleanSince(w.Since)
	}
	return list, nil
}

func cleanSince(since *protocol.BoardOwnerSince) {
	if since != nil && since.By != nil {
		since.By.PersonID, since.By.Name = sanitizeID(since.By.PersonID), protocol.SanitizeLabel(since.By.Name)
	}
}

// ownerLines says who owns the team, one line for each, and since when.
func ownerLines(list *protocol.BoardPeopleResult) []string {
	since := func(s *protocol.BoardOwnerSince) string {
		switch {
		case s == nil:
			return ""
		case s.Made:
			return ", and made it, " + boardDay(&s.At)
		case s.By == nil:
			return ", since " + boardDay(&s.At)
		}
		return ", since " + boardDay(&s.At) + ", by the word of " + boardWord(s.By.Name)
	}
	var out []string
	for i := range list.People {
		if p := &list.People[i]; p.Owner {
			out = append(out, personLine(list.People, p.PersonID)+" owns the team"+since(p.OwnerSince))
		}
	}
	if w := list.OwnerWaits; w != nil {
		out = append(out, installationLine(w.HumanLabel, w.PrincipalRef)+", which nobody has said whose it is, owns the team"+since(w.Since))
	}
	return out
}

// ownerByLine says what else a line decides: whoever it makes one with an
// owner is an owner then too. It is in the line, because a yes to a line
// that only names two people would not have been a yes to that.
func ownerByLine(list *protocol.BoardPeopleResult, l *protocol.BoardLine) string {
	owns := func(id string) bool {
		p := personOf(list.People, id)
		return p != nil && p.Owner
	}
	waits := list.OwnerWaits
	switch {
	case l.PrincipalRef != "" && waits != nil && waits.PrincipalRef == l.PrincipalRef:
		if owns(l.PersonID) {
			return ""
		}
		return "; that installation owns the team, so that person is an owner then too"
	case l.PrincipalRef != "" && owns(l.PersonID):
		return "; that person owns the team, so the sessions on it can then do what an owner can"
	case l.Into != "" && owns(l.PersonID) != owns(l.Into):
		return "; one of the two owns the team, so whoever is either is an owner then too"
	}
	return ""
}

// A formerOwner is somebody who owned the team, beside whoever moved it, on
// the backend that it left. An installation that was nobody's yet has no
// person's id.
type formerOwner struct {
	PersonID string `json:"person_id,omitempty"`
	Name     string `json:"name"`
}

// ownersBeside reads who owned the team beside this machine's member on the
// backend it leaves, which the move does not carry (ADR 0129). Best effort:
// asked is false where they could not be read, and a backend where a team
// has one owner has none beside them.
func ownersBeside(from *target, self string) (owners []formerOwner, asked bool) {
	desc, err := call(func(ctx context.Context) (*protocol.DescribeResult, error) { return from.client.Describe(ctx) })
	if err == nil && !slices.Contains(desc.Capabilities, protocol.CapabilityBoardOwners) {
		return nil, true
	}
	list, err := boardPeopleOf(from.client)
	if err != nil {
		// A server from before the people of a board has no second owner.
		var perr *protocol.Error
		return nil, errors.As(err, &perr) && perr.Code == protocol.CodeConfig
	}
	for i := range list.People {
		p := &list.People[i]
		mine := slices.ContainsFunc(p.Installations, func(in protocol.BoardInstallation) bool { return in.PrincipalRef == self })
		if p.Owner && !mine {
			owners = append(owners, formerOwner{PersonID: p.PersonID, Name: p.Name})
		}
	}
	if w := list.OwnerWaits; w != nil && w.PrincipalRef != self {
		owners = append(owners, formerOwner{Name: w.HumanLabel})
	}
	return owners, true
}

// ownersLeft says what is left to do for them on the server the team is on
// now.
func ownersLeft(owners []formerOwner, asked bool, from, to string) []string {
	if !asked {
		return []string{"who owned the team beside you on " + from + " could not be read; you are its only owner on " + to + " now, and " +
			"`brigade team owner add <person>` makes another one there"}
	}
	if len(owners) == 0 {
		return nil
	}
	out := []string{"you are the only owner on " + to + " now. These owned the team beside you on " + from + ", and each is an owner again by your word, " +
		"in a terminal, once they have joined there and `brigade board people` shows them as confirmed:"}
	for _, o := range owners {
		if o.PersonID == "" {
			out = append(out, "  "+boardWord(o.Name)+", an installation that nobody had said whose it was: `brigade team owner add <person>`, once `brigade board people` there says whose it is")
			continue
		}
		out = append(out, "  "+boardWord(o.Name)+": `brigade team owner add "+o.PersonID[:8]+"`")
	}
	return out
}
