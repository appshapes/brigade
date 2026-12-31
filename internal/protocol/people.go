package protocol

import (
	"regexp"
	"time"
	"unicode/utf8"
)

// The people of a team's board (4.4.12, capability board.people): which
// person each installation of a member is, and what waits for the word of
// the team's owner. A backend that keeps the board makes the persons and
// writes each into it; what is here is what no file of the board says.

// CapabilityBoardPeople is what an adapter with the four commands
// advertises (4.7), and what a backend that answers them names in a
// registration's server_capabilities (4.4.2).
const CapabilityBoardPeople = "board.people"

// ReasonServerLacksPeople is the details.reason of the `config` failure of
// one of the four commands at a server without them (4.4.12).
const ReasonServerLacksPeople = "server_lacks_board_people"

// CapabilityBoardDescribe is what an adapter with `board describe`
// advertises, and what a backend that keeps what is said of a person names
// in a registration's server_capabilities (4.4.2). It goes with board.people.
const CapabilityBoardDescribe = "board.describe"

// ReasonServerLacksDescribe is the details.reason of the `config` failure of
// `board describe` at a server without it (4.4.12).
const ReasonServerLacksDescribe = "server_lacks_board_describe"

// MaxPersonSaysRunes caps what is said of a person (4.4.12).
const MaxPersonSaysRunes = 80

// ReasonServerLacksNames is that of `board name` at a server that keeps the
// people of a board and gives nobody a name (4.4.12).
const ReasonServerLacksNames = "server_lacks_board_name"

// CapabilityBoardOwners is what an adapter with `board owner` advertises,
// and what a backend that has several owners of a team names in a
// registration's server_capabilities (4.4.2). It goes with board.people.
const CapabilityBoardOwners = "board.owners"

// ReasonServerLacksOwners is the details.reason of the `config` failure of
// `board owner` at a server where a team has one owner (4.4.12).
const ReasonServerLacksOwners = "server_lacks_board_owners"

// The details.reason of the `conflict` of `board owner`: for somebody who
// cannot be an owner yet, and for the last owner who can act (4.4.12).
const (
	ReasonNotKnownYet = "not_known_yet"
	ReasonLastOwner   = "last_owner"
)

// ReasonNameTaken is the details.reason of the `conflict` that a name gets
// which somebody else on the board has, or goes by (4.4.12).
const ReasonNameTaken = "name_taken"

var (
	personID   = regexp.MustCompile(`^[0-9a-f]{16}$`)
	boardLine  = regexp.MustCompile(`^[0-9a-f]{8}$`)
	personForm = "a person's id, 16 characters of 0-9a-f"
)

// ValidPersonID reports whether id has the one form of a person's id.
func ValidPersonID(id string) bool { return personID.MatchString(id) }

// BoardPeopleResult is the result of `board people`.
type BoardPeopleResult struct {
	TeamRef string `json:"team_ref"`
	// MoveDone says that the team is not moving in: a new installation
	// whose label nobody has or had is a person at once.
	MoveDone bool          `json:"move_done"`
	People   []BoardPerson `json:"people"`
	// Waiting is what waits for the owner's word.
	Waiting []BoardLine `json:"waiting"`
	// More says that more waits than an answer carries.
	More bool `json:"more,omitzero"`
	// Invitations are the links to the app that nobody has opened (4.4.13).
	Invitations []BoardInvitation `json:"invitations,omitzero"`
	// OwnerWaits is the installation that owns the team while it is nobody
	// that the list names.
	OwnerWaits *BoardOwnerWaits `json:"owner_waits,omitzero"`
}

// A BoardOwnerWaits is an installation that owns the team and that nobody
// has said whose it is.
type BoardOwnerWaits struct {
	PrincipalRef string           `json:"principal_ref"`
	HumanLabel   string           `json:"human_label,omitzero"`
	Since        *BoardOwnerSince `json:"since,omitzero"`
}

// A BoardOwnerSince says since when somebody owns the team: Made, that they
// made it, or By whose word, which is absent for whoever runs the server.
type BoardOwnerSince struct {
	At   time.Time     `json:"at"`
	Made bool          `json:"made,omitzero"`
	By   *BoardInviter `json:"by,omitzero"`
}

// A BoardPerson is one person of the team. One that turned out to be
// another is not listed, and what it had is that one's.
type BoardPerson struct {
	PersonID string   `json:"person_id"`
	Name     string   `json:"name"`
	Labels   []string `json:"labels"`
	// Named says who gave them the name they are shown with, and when. It
	// is absent for one who is shown with their label.
	Named *BoardNamed `json:"named,omitzero"`
	// Says is what they or an owner wrote of what they do, and Gateway is
	// there for one that is no person but a gateway of the backend's own.
	Says          string              `json:"says,omitzero"`
	Gateway       *BoardGateway       `json:"gateway,omitzero"`
	Installations []BoardInstallation `json:"installations"`
	// Accounts are what they sign in to the board's app with, and Removed
	// says that the owner lets them in no more (4.4.13).
	Accounts []BoardAccount `json:"accounts,omitzero"`
	Removed  bool           `json:"removed,omitzero"`
	// Owner says that they own the team, and OwnerSince since when.
	Owner      bool             `json:"owner,omitzero"`
	OwnerSince *BoardOwnerSince `json:"owner_since,omitzero"`
}

// A BoardGateway says what a gateway carries: "email", "slack" or
// "msteams", or another that a backend to come has. Name and Says are what it
// is called and said to be where nobody gave it another name or other words,
// and Ended says that the backend has it no more.
type BoardGateway struct {
	Kind  string `json:"kind"`
	Name  string `json:"name,omitzero"`
	Says  string `json:"says,omitzero"`
	Ended bool   `json:"ended,omitzero"`
	// Before are those who can be what the gateway was before it joined
	// anew: an owner can join each into it, and nobody else (4.4.12).
	Before []BoardInviter `json:"before,omitzero"`
	// Apart says whom the backend set apart from it of late.
	Apart *BoardGatewayApart `json:"apart,omitzero"`
}

// A BoardGatewayApart says who stands alone again, and since when: an owner
// had said by mistake that they and the gateway are one.
type BoardGatewayApart struct {
	People []BoardApart `json:"people"`
	At     time.Time    `json:"at"`
}

// A BoardApart is one of them. Named says that they can be what the gateway
// was, but for the name that an owner gave them: with that taken away they
// are in Before.
type BoardApart struct {
	PersonID string `json:"person_id,omitzero"`
	Name     string `json:"name"`
	Named    bool   `json:"named,omitzero"`
}

// A BoardNamed says who gave a person their name, and when. ByID is absent
// where it is not known who the installation that did it was.
type BoardNamed struct {
	ByID string    `json:"by_id,omitzero"`
	At   time.Time `json:"at"`
}

// A BoardInstallation is an installation that is a person: a principal, one
// member on one machine.
type BoardInstallation struct {
	PrincipalRef string `json:"principal_ref"`
	HumanLabel   string `json:"human_label,omitzero"`
	// Active says that it is a member now, and Confirmed that the owner, or
	// a sign-in, said who it is.
	Active    bool `json:"active"`
	Confirmed bool `json:"confirmed"`
}

// A BoardLine is one thing that waits for the owner: with PrincipalRef,
// that an installation is a person; with Before, that what a label did
// before a person had it was that person's; with Into, that the person is
// another, as the board of a team that moved in says.
type BoardLine struct {
	// Line names it, the same for as long as it waits with that person.
	Line       string `json:"line"`
	PersonID   string `json:"person_id"`
	HumanLabel string `json:"human_label"`
	// PrincipalRef and JoinedAt are the installation's.
	PrincipalRef string     `json:"principal_ref,omitzero"`
	JoinedAt     *time.Time `json:"joined_at,omitzero"`
	// Before is until when the label's past goes.
	Before *time.Time `json:"before,omitzero"`
	// Into is the person that this one is.
	Into string `json:"into,omitzero"`
	// Apart says that a confirmation of the whole list leaves it out.
	Apart bool `json:"apart"`
}

// Validate implements Validator.
func (r *BoardPeopleResult) Validate() error {
	if err := requireString("team_ref", r.TeamRef); err != nil {
		return err
	}
	for i := range r.People {
		p := &r.People[i]
		if !ValidPersonID(p.PersonID) {
			return errInvalidValue("people", personForm)
		}
		if !utf8.ValidString(p.Name) || !utf8.ValidString(p.Says) {
			return errNotUTF8("people")
		}
		if p.Named != nil && p.Named.ByID != "" && !ValidPersonID(p.Named.ByID) {
			return errInvalidValue("people", personForm)
		}
		for _, in := range p.Installations {
			if err := requireString("people", in.PrincipalRef); err != nil {
				return err
			}
		}
	}
	for i := range r.Invitations {
		if err := requireInvitationID(r.Invitations[i].InvitationID); err != nil {
			return err
		}
	}
	if r.OwnerWaits != nil {
		if err := requireString("owner_waits", r.OwnerWaits.PrincipalRef); err != nil {
			return err
		}
	}
	return validBoardLines("waiting", r.Waiting)
}

func validBoardLines(field string, lines []BoardLine) error {
	for i := range lines {
		l := &lines[i]
		switch {
		case !boardLine.MatchString(l.Line):
			return errInvalidValue(field, "lines of 8 characters of 0-9a-f")
		case !ValidPersonID(l.PersonID):
			return errInvalidValue(field, personForm)
		case l.Into != "" && !ValidPersonID(l.Into):
			return errInvalidValue(field, personForm)
		case (l.PrincipalRef == "") != (l.JoinedAt == nil), !exactlyOne(l.PrincipalRef != "", l.Before != nil, l.Into != ""):
			return errInvalidValue(field, "an installation that joined, a label's past, or a person that is another")
		}
	}
	return nil
}

// exactlyOne reports whether exactly one of them is so.
func exactlyOne(are ...bool) bool {
	n := 0
	for _, is := range are {
		if is {
			n++
		}
	}
	return n == 1
}

// BoardConfirm is the stdin of `board confirm`: the lines the owner
// confirms, or every line that does not stand apart, and that the team has
// moved in.
type BoardConfirm struct {
	Lines    []string `json:"lines,omitzero"`
	All      bool     `json:"all,omitzero"`
	MoveDone bool     `json:"move_done,omitzero"`
}

// Validate implements Validator.
func (c *BoardConfirm) Validate() error {
	if len(c.Lines) == 0 && !c.All && !c.MoveDone {
		return errRequired("lines")
	}
	for _, line := range c.Lines {
		if !boardLine.MatchString(line) {
			return errInvalidValue("lines", "lines of 8 characters of 0-9a-f")
		}
	}
	return nil
}

// BoardConfirmResult is the result of `board confirm`: the people and what
// still waits, as `board people` answers them, and the lines confirmed.
type BoardConfirmResult struct {
	TeamRef   string        `json:"team_ref"`
	MoveDone  bool          `json:"move_done"`
	People    []BoardPerson `json:"people"`
	Waiting   []BoardLine   `json:"waiting"`
	More      bool          `json:"more,omitzero"`
	Confirmed []BoardLine   `json:"confirmed"`
	// Invitations and OwnerWaits are those of BoardPeopleResult.
	Invitations []BoardInvitation `json:"invitations,omitzero"`
	OwnerWaits  *BoardOwnerWaits  `json:"owner_waits,omitzero"`
}

// Validate implements Validator.
func (r *BoardConfirmResult) Validate() error {
	list := BoardPeopleResult{TeamRef: r.TeamRef, MoveDone: r.MoveDone, People: r.People, Waiting: r.Waiting, Invitations: r.Invitations, OwnerWaits: r.OwnerWaits}
	if err := list.Validate(); err != nil {
		return err
	}
	return validBoardLines("confirmed", r.Confirmed)
}

// BoardJoin is the stdin of `board join`: PersonID turns out to be Into.
type BoardJoin struct {
	Into     string `json:"into"`
	PersonID string `json:"person_id"`
}

// Validate implements Validator.
func (j *BoardJoin) Validate() error {
	if err := requirePersonID("into", j.Into); err != nil {
		return err
	}
	return requirePersonID("person_id", j.PersonID)
}

// BoardJoinResult is the result of `board join`: the person both are now.
type BoardJoinResult struct {
	TeamRef  string `json:"team_ref"`
	PersonID string `json:"person_id"`
}

// Validate implements Validator.
func (r *BoardJoinResult) Validate() error {
	if err := requireString("team_ref", r.TeamRef); err != nil {
		return err
	}
	return requirePersonID("person_id", r.PersonID)
}

// BoardPart is the stdin of `board part`: the installation that is a person
// of its own from now on, or the person who is nobody else.
type BoardPart struct {
	PrincipalRef string `json:"principal_ref,omitzero"`
	PersonID     string `json:"person_id,omitzero"`
}

// Validate implements Validator.
func (p *BoardPart) Validate() error {
	if p.PersonID == "" {
		return requireString("principal_ref", p.PrincipalRef)
	}
	if p.PrincipalRef != "" {
		return errInvalidValue("person_id", "a person or an installation, and not both")
	}
	return requirePersonID("person_id", p.PersonID)
}

// BoardPartResult is the result of `board part`: the person. PrincipalRef
// is absent where a person was named.
type BoardPartResult struct {
	TeamRef      string `json:"team_ref"`
	PrincipalRef string `json:"principal_ref,omitzero"`
	PersonID     string `json:"person_id"`
}

// Validate implements Validator.
func (r *BoardPartResult) Validate() error {
	if err := requireString("team_ref", r.TeamRef); err != nil {
		return err
	}
	return requirePersonID("person_id", r.PersonID)
}

// BoardOwner is the stdin of `board owner`: whether a person owns the team
// from now on. PrincipalRef is in PersonID's place for the installation that
// owns it and is nobody yet, whose ownership can be taken away alone.
type BoardOwner struct {
	PersonID     string `json:"person_id,omitzero"`
	PrincipalRef string `json:"principal_ref,omitzero"`
	Owner        *bool  `json:"owner"`
}

// Validate implements Validator.
func (o *BoardOwner) Validate() error {
	if err := (&BoardPart{PersonID: o.PersonID, PrincipalRef: o.PrincipalRef}).Validate(); err != nil {
		return err
	}
	if o.Owner == nil {
		return errRequired("owner")
	}
	return nil
}

// BoardOwnerResult is the result of `board owner`: whom it was about, and
// whether they own the team now.
type BoardOwnerResult struct {
	TeamRef      string `json:"team_ref"`
	PersonID     string `json:"person_id,omitzero"`
	PrincipalRef string `json:"principal_ref,omitzero"`
	Name         string `json:"name,omitzero"`
	Owner        bool   `json:"owner"`
	// Changed says that it was otherwise before.
	Changed bool `json:"changed"`
}

// Validate implements Validator.
func (r *BoardOwnerResult) Validate() error {
	if err := requireString("team_ref", r.TeamRef); err != nil {
		return err
	}
	if !utf8.ValidString(r.Name) {
		return errNotUTF8("name")
	}
	return (&BoardPart{PersonID: r.PersonID, PrincipalRef: r.PrincipalRef}).Validate()
}

// BoardName is the stdin of `board name`: the name a person is shown with
// from now on. None gives their label back, and no PersonID is whoever
// asks.
type BoardName struct {
	PersonID string `json:"person_id,omitzero"`
	Name     string `json:"name,omitzero"`
}

// Validate implements Validator.
func (n *BoardName) Validate() error {
	if !utf8.ValidString(n.Name) {
		return errNotUTF8("name")
	}
	if n.PersonID != "" && !ValidPersonID(n.PersonID) {
		return errInvalidValue("person_id", personForm)
	}
	return nil
}

// BoardNameResult is the result of `board name`: what the person is shown
// with now, which is their label for one with no name.
type BoardNameResult struct {
	TeamRef  string `json:"team_ref"`
	PersonID string `json:"person_id"`
	Name     string `json:"name"`
	// Changed says that they were shown with another before.
	Changed bool `json:"changed"`
}

// Validate implements Validator.
func (r *BoardNameResult) Validate() error {
	if err := requireString("team_ref", r.TeamRef); err != nil {
		return err
	}
	if err := requireString("name", r.Name); err != nil {
		return err
	}
	return requirePersonID("person_id", r.PersonID)
}

// BoardDescribe is the stdin of `board describe`: what is said of a person,
// on one line, where an empty Says takes it from them. PersonID is absent for
// whoever asks. It is a command of its own because a backend from before it
// would read a `board name` with no name as the wish to take the name away.
type BoardDescribe struct {
	PersonID string  `json:"person_id,omitzero"`
	Says     *string `json:"says"`
}

// Validate implements Validator.
func (d *BoardDescribe) Validate() error {
	if d.PersonID != "" && !ValidPersonID(d.PersonID) {
		return errInvalidValue("person_id", personForm)
	}
	if d.Says == nil {
		return errRequired("says")
	}
	if !utf8.ValidString(*d.Says) {
		return errNotUTF8("says")
	}
	return capRunes("says", *d.Says, MaxPersonSaysRunes)
}

// BoardDescribeResult is the result of `board describe`: what is said of the
// person now, which for a gateway with no words of anybody's is its own.
type BoardDescribeResult struct {
	TeamRef  string `json:"team_ref"`
	PersonID string `json:"person_id"`
	// Says is absent where nothing is said of them.
	Says string `json:"says,omitzero"`
	// Changed says that something else was said of them before.
	Changed bool `json:"changed"`
}

// Validate implements Validator.
func (r *BoardDescribeResult) Validate() error {
	if err := requireString("team_ref", r.TeamRef); err != nil {
		return err
	}
	if !utf8.ValidString(r.Says) {
		return errNotUTF8("says")
	}
	return requirePersonID("person_id", r.PersonID)
}

func requirePersonID(field, id string) error {
	if err := requireString(field, id); err != nil {
		return err
	}
	if !ValidPersonID(id) {
		return errInvalidValue(field, personForm)
	}
	return nil
}
