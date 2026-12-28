package protocol

import (
	"strings"
	"time"
	"unicode/utf8"
)

// Who opens a team's board in a browser (4.4.13, capability board.app): a
// member asks for a link of their own or invites somebody, and the owner
// removes a person.

// CapabilityBoardApp is what an adapter with the four commands advertises
// (4.7), and what a backend names in a registration's server_capabilities
// (4.4.2) when people can sign in to its app.
const CapabilityBoardApp = "board.app"

// The details.reason of the `config` failure of one of the four commands
// (4.4.13): at a server that has no app, and at one whose operator has not
// set up who signs in to it.
const (
	ReasonServerLacksApp = "server_lacks_board_app"
	ReasonAppNotSetUp    = "app_not_set_up"
)

// A BoardAccount is an account at a provider that a person signs in with.
type BoardAccount struct {
	Provider string    `json:"provider"`
	Name     string    `json:"name"`
	Address  string    `json:"address"`
	Since    time.Time `json:"since"`
	// InvitedBy is who made the invitation it came by, absent for one that
	// came by an installation's own link.
	InvitedBy *BoardInviter `json:"invited_by,omitzero"`
}

// A BoardInviter is whoever made an invitation. PersonID is absent for an
// installation that waits for the owner's word.
type BoardInviter struct {
	PersonID string `json:"person_id,omitzero"`
	Name     string `json:"name"`
}

// A BoardInvitation is a link that nobody has opened yet. PersonID is
// absent for a new person.
type BoardInvitation struct {
	InvitationID string       `json:"invitation_id"`
	Name         string       `json:"name"`
	PersonID     string       `json:"person_id,omitzero"`
	By           BoardInviter `json:"by"`
	EndsAt       time.Time    `json:"ends_at"`
}

// A BoardLetOut is a person whom an act of the owner's let out of the app
// (4.4.10), with who had invited them.
type BoardLetOut struct {
	PersonID  string        `json:"person_id"`
	Name      string        `json:"name"`
	InvitedBy *BoardInviter `json:"invited_by,omitzero"`
}

// BoardOpenResult is the result of `board open`. Link lets whoever opens it
// in as the caller, once; it is absent when the caller needs none.
type BoardOpenResult struct {
	TeamRef string     `json:"team_ref"`
	AppURL  string     `json:"app_url"`
	Link    string     `json:"link,omitzero"`
	EndsAt  *time.Time `json:"ends_at,omitzero"`
}

// Validate implements Validator.
func (r *BoardOpenResult) Validate() error {
	if err := requireString("team_ref", r.TeamRef); err != nil {
		return err
	}
	if err := requireAppURL("app_url", r.AppURL); err != nil {
		return err
	}
	if (r.Link == "") != (r.EndsAt == nil) {
		return errInvalidValue("link", "a link and when it ends, or neither")
	}
	if r.Link == "" {
		return nil
	}
	return requireAppURL("link", r.Link)
}

// BoardInvite is the stdin of `board invite`: the name of a new person, or
// a person of the team, whom the owner alone names.
type BoardInvite struct {
	Name     string `json:"name,omitzero"`
	PersonID string `json:"person_id,omitzero"`
}

// Validate implements Validator.
func (i *BoardInvite) Validate() error {
	switch {
	case (i.Name == "") == (i.PersonID == ""):
		return errInvalidValue("name", "the name of a new person, or person_id, and not both")
	case !utf8.ValidString(i.Name):
		return errNotUTF8("name")
	case i.PersonID != "" && !ValidPersonID(i.PersonID):
		return errInvalidValue("person_id", personForm)
	}
	return nil
}

// BoardInviteResult is the result of `board invite`: the one answer that
// has the link.
type BoardInviteResult struct {
	TeamRef      string    `json:"team_ref"`
	InvitationID string    `json:"invitation_id"`
	Name         string    `json:"name"`
	PersonID     string    `json:"person_id,omitzero"`
	Link         string    `json:"link"`
	EndsAt       time.Time `json:"ends_at"`
	// Waits is that somebody on the board goes by the name: whoever opens the
	// link waits for the owner's word on who they are.
	Waits bool `json:"waits,omitzero"`
}

// Validate implements Validator.
func (r *BoardInviteResult) Validate() error {
	if err := requireString("team_ref", r.TeamRef); err != nil {
		return err
	}
	if err := requireInvitationID(r.InvitationID); err != nil {
		return err
	}
	if err := requireString("name", r.Name); err != nil {
		return err
	}
	if r.PersonID != "" && !ValidPersonID(r.PersonID) {
		return errInvalidValue("person_id", personForm)
	}
	if r.EndsAt.IsZero() {
		return errRequired("ends_at")
	}
	return requireAppURL("link", r.Link)
}

// BoardWithdraw is the stdin of `board withdraw`.
type BoardWithdraw struct {
	InvitationID string `json:"invitation_id"`
}

// Validate implements Validator.
func (w *BoardWithdraw) Validate() error { return requireInvitationID(w.InvitationID) }

// BoardWithdrawResult is the result of `board withdraw`.
type BoardWithdrawResult struct {
	TeamRef      string `json:"team_ref"`
	InvitationID string `json:"invitation_id"`
	Name         string `json:"name"`
}

// Validate implements Validator.
func (r *BoardWithdrawResult) Validate() error {
	if err := requireString("team_ref", r.TeamRef); err != nil {
		return err
	}
	if err := requireInvitationID(r.InvitationID); err != nil {
		return err
	}
	return requireString("name", r.Name)
}

// BoardRemove is the stdin of `board remove`.
type BoardRemove struct {
	PersonID string `json:"person_id"`
}

// Validate implements Validator.
func (r *BoardRemove) Validate() error { return requirePersonID("person_id", r.PersonID) }

// BoardRemoveResult is the result of `board remove`: Installations are the
// person's that are members still.
type BoardRemoveResult struct {
	TeamRef       string         `json:"team_ref"`
	PersonID      string         `json:"person_id"`
	Name          string         `json:"name"`
	Changed       bool           `json:"changed"`
	Installations []BoardRemains `json:"installations"`
}

// A BoardRemains is an installation that a removal did not end.
type BoardRemains struct {
	PrincipalRef string `json:"principal_ref"`
	HumanLabel   string `json:"human_label,omitzero"`
}

// Validate implements Validator.
func (r *BoardRemoveResult) Validate() error {
	if err := requireString("team_ref", r.TeamRef); err != nil {
		return err
	}
	for i := range r.Installations {
		if err := requireString("installations", r.Installations[i].PrincipalRef); err != nil {
			return err
		}
	}
	if err := requirePersonID("person_id", r.PersonID); err != nil {
		return err
	}
	return requireString("name", r.Name)
}

func requireInvitationID(id string) error {
	if err := requireString("invitation_id", id); err != nil {
		return err
	}
	if !boardLine.MatchString(id) {
		return errInvalidValue("invitation_id", "8 characters of 0-9a-f")
	}
	return nil
}

// requireAppURL takes an address that a browser may be sent to: HTTPS, or
// HTTP on this machine, with no character that ends one.
func requireAppURL(field, url string) error {
	if err := requireString(field, url); err != nil {
		return err
	}
	rest, secure := strings.CutPrefix(url, "https://")
	if !secure {
		rest, _ = strings.CutPrefix(url, "http://")
	}
	// A name before an "@" is no host, and a browser goes to what follows it.
	authority := rest
	if i := strings.IndexAny(rest, "/?#\\"); i >= 0 {
		authority = rest[:i]
	}
	host, _, _ := strings.Cut(authority, ":")
	if host == "" || strings.Contains(authority, "@") || !secure && (rest == url || host != "127.0.0.1" && host != "localhost") {
		return errInvalidValue(field, "an https address")
	}
	for _, r := range rest {
		if r <= ' ' || r > '~' || strings.ContainsRune(`"'<>\`+"`", r) {
			return errInvalidValue(field, "an https address")
		}
	}
	return nil
}
