// decision.go is the decision file of the digest (card 162, plan §5.1
// and §5.2; card 167 gives it an addressee): the question a session puts
// to a teammate, written by `brigade decision`, sent at once to that
// person, listed by every digest while it is open, and closed — by the
// asking session or another of its member's — with the outcome. Like an entry it has a canonical
// copy under the private state directory and a projection in the folder,
// and a folder copy is a teammate's text to the readers here.

package state

import (
	"crypto/rand"
	"encoding/hex"
	"errors"
	"io/fs"
	"os"
	"path/filepath"
	"strings"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/protocol"
)

// The caps of a decision.
const (
	// MaxOptions caps the options offered; MaxOptionChars each one;
	// MaxQuestionChars the question and MaxOutcomeChars the outcome
	// (the note's cap, in code points).
	MaxOptions       = 8
	MaxOptionChars   = 200
	MaxQuestionChars = MaxNoteChars
	MaxOutcomeChars  = MaxNoteChars
	// DecisionRetention is how long a closed decision stays in the
	// folder; an open one stays for good (ruling 2).
	DecisionRetention = 30 * 24 * time.Hour
	// decisionsDir is the canonical copies' directory under `state/`.
	decisionsDir = "decisions"
	// dateLayout is the `by` member's shape.
	dateLayout = "2006-01-02"
)

// The ways a decision's ask went out, Decision.Sent: through the Slack,
// the mail or the Microsoft Teams gateway, to the addressee's own session when no gateway was on
// the roster, or not at all.
const (
	SentSlack   = "slack"
	SentEmail   = "email"
	SentMSTeams = "msteams"
	SentSession = "session"
)

// A Decision is one question put to a teammate.
type Decision struct {
	Version  int    `json:"version"`
	ID       string `json:"id"`
	Question string `json:"question"`
	// To is the roster label of the person the question is for (card
	// 167; absent in a 0.43 decision, which was the manager's).
	To string `json:"to,omitzero"`
	// Options are the answers offered, Default the one taken when the
	// addressee says nothing, By the date an answer is needed by
	// (YYYY-MM-DD), Card the card the question belongs to; each optional.
	Options []string `json:"options"`
	Default string   `json:"default,omitzero"`
	By      string   `json:"by,omitzero"`
	Card    int      `json:"card,omitzero"`
	// Member, SessionName, SessionID and Repository say who asked.
	Member      string `json:"member,omitzero"`
	SessionName string `json:"session_name"`
	SessionID   string `json:"session_id"`
	Repository  string `json:"repository,omitzero"`
	// Sent is how the ask reached the addressee (SentSlack, SentEmail,
	// SentMSTeams, SentSession), "" when it did not and the next digest carries it;
	// SentTo the recipient it went to (a Slack handle or channel, an
	// address, a session id).
	Sent   string `json:"sent,omitzero"`
	SentTo string `json:"sent_to,omitzero"`
	// HeldUntil is set on an ask for the asking session's own user (card
	// 236, hold.go): they are asked in the conversation first, and the ask
	// goes out at this time only when no prompt arrived there and the
	// decision is still open. HoldEnded says how the hold ended without a
	// send (HoldPrompt, HoldMissed, HoldUnsent), "" while it holds and once
	// the ask went out, which Sent then records.
	HeldUntil time.Time `json:"held_until,omitzero"`
	HoldEnded string    `json:"hold_ended,omitzero"`
	// CreatedAt is the ask; ClosedAt, Outcome and ClosedBy the close, zero
	// and absent while open.
	CreatedAt time.Time `json:"created_at"`
	ClosedAt  time.Time `json:"closed_at,omitzero"`
	Outcome   string    `json:"outcome,omitzero"`
	ClosedBy  *Closer   `json:"closed_by,omitzero"`
	UpdatedAt time.Time `json:"updated_at"`
	// BoardTold is the versions of what the board has to the question that the
	// asking session knows of already (work item 610).
	BoardTold []string `json:"board_told,omitempty"`
	// ClosedOn is the version of what the board had to the question when the
	// ask was closed: the ask is open again once that stands no more.
	ClosedOn string `json:"closed_on,omitzero"`
}

// maxBoardTold bounds BoardTold: the last ones are kept.
const maxBoardTold = 64

// Tell marks a version of the board as known to the asking session, and
// reports whether it was not before.
func (d *Decision) Tell(version string) bool {
	if containsString(d.BoardTold, version) {
		return false
	}
	d.BoardTold = append(d.BoardTold, version)
	return true
}

// Told reports whether the asking session knows of that version.
func (d *Decision) Told(version string) bool { return containsString(d.BoardTold, version) }

// A Closer is who closed a decision.
type Closer struct {
	Member      string `json:"member,omitzero"`
	SessionName string `json:"session_name"`
	SessionID   string `json:"session_id"`
}

// NewDecisionID is a fresh id, `d-<YYYYMMDD>-<6 hex>`: readable in a
// message, unique enough for a team's folder, and a path component
// CheckID accepts.
func NewDecisionID(now time.Time) (string, error) {
	var b [3]byte
	if _, err := rand.Read(b[:]); err != nil {
		return "", err
	}
	return "d-" + now.UTC().Format("20060102") + "-" + hex.EncodeToString(b[:]), nil
}

// ValidDate reports whether s is a `by` date, YYYY-MM-DD.
func ValidDate(s string) bool {
	_, err := time.Parse(dateLayout, s)
	return err == nil
}

// Open reports whether the decision awaits its answer.
func (d *Decision) Open() bool { return d.ClosedAt.IsZero() }

// Expired reports whether the decision is past its term: closed more than
// DecisionRetention ago. An open one never is.
func (d *Decision) Expired(now time.Time) bool {
	return !d.ClosedAt.IsZero() && now.Sub(d.ClosedAt) > DecisionRetention
}

// Validate checks what every decision written must carry.
func (d *Decision) Validate() error {
	if d.Version != Version {
		return errors.New("state: the decision's version is not this package's")
	}
	if err := CheckID(d.ID); err != nil {
		return err
	}
	if d.Question == "" {
		return errors.New("state: a decision needs a question")
	}
	return nil
}

// Sanitize brings a decision read from the folder within the caps and
// character rules: the question, the options and the outcome folded and
// cut, the default dropped when it is none of the options, the date
// dropped when it is not one, the card bounded, the sent way one of the
// three words or "".
func (d *Decision) Sanitize() {
	d.Question = protocol.TruncateRunes(line(d.Question), MaxQuestionChars)
	options := make([]string, 0, len(d.Options))
	for _, o := range d.Options {
		if o = protocol.TruncateRunes(line(o), MaxOptionChars); o != "" && len(options) < MaxOptions {
			options = append(options, o)
		}
	}
	d.Options = options
	d.Default = protocol.TruncateRunes(line(d.Default), MaxOptionChars)
	if d.Default != "" && !containsString(d.Options, d.Default) {
		d.Default = ""
	}
	if d.By != "" && !ValidDate(d.By) {
		d.By = ""
	}
	if d.Card < 0 || d.Card > 999999 {
		d.Card = 0
	}
	d.To = protocol.SanitizeLabel(line(d.To))
	d.Member = protocol.SanitizeLabel(line(d.Member))
	d.SessionName = protocol.SanitizeName(line(d.SessionName))
	d.Repository = protocol.SanitizeLabel(line(d.Repository))
	switch d.Sent {
	case SentSlack, SentEmail, SentMSTeams, SentSession:
	default:
		d.Sent = ""
	}
	d.SentTo = protocol.TruncateRunes(line(d.SentTo), protocol.MaxSyncPeerChars)
	switch d.HoldEnded {
	case HoldPrompt, HoldMissed, HoldUnsent:
	default:
		d.HoldEnded = ""
	}
	// A hold is never longer than the longest wait: a folder copy that
	// says otherwise would keep its decision out of every digest.
	if latest := d.CreatedAt.Add(MaxWait); d.HeldUntil.After(latest) {
		d.HeldUntil = latest
	}
	d.Outcome = protocol.TruncateRunes(line(d.Outcome), MaxOutcomeChars)
	if d.ClosedBy != nil {
		d.ClosedBy.Member = protocol.SanitizeLabel(line(d.ClosedBy.Member))
		d.ClosedBy.SessionName = protocol.SanitizeName(line(d.ClosedBy.SessionName))
		if CheckID(d.ClosedBy.SessionID) != nil {
			d.ClosedBy.SessionID = ""
		}
	}
	if CheckID(d.SessionID) != nil {
		d.SessionID = ""
	}
	if len(d.ClosedOn) > 16 || CheckID(d.ClosedOn) != nil {
		d.ClosedOn = ""
	}
	told := d.BoardTold[max(0, len(d.BoardTold)-maxBoardTold):]
	d.BoardTold = nil
	for _, v := range told {
		if len(v) <= 16 && CheckID(v) == nil {
			d.BoardTold = append(d.BoardTold, v)
		}
	}
}

func containsString(list []string, s string) bool {
	for _, x := range list {
		if x == s {
			return true
		}
	}
	return false
}

// OptionLines is a decision's options as a person reads them, one to a
// line, the default marked (owner ruling 2026-11-09, card 193). A default
// that is none of the options is listed last, marked: the command refuses
// one, and a teammate's folder copy is still read.
func (d *Decision) OptionLines() []string {
	lines := make([]string, 0, len(d.Options)+1)
	marked := false
	for _, o := range d.Options {
		mark := ""
		if o == d.Default && !marked {
			mark, marked = "[default] ", true
		}
		lines = append(lines, "- "+mark+o)
	}
	if d.Default != "" && !marked {
		lines = append(lines, "- [default] "+d.Default)
	}
	return lines
}

// Ask is a decision as the person it is for reads it, the same text on
// Slack, by mail and as a session message (owner rulings 2026-11-09, card
// 193): the question, the options, then the date an answer is needed by,
// a blank line between them. The id, the addressee, the asker, the
// repository and the card are in the decision's file and the digest, and
// not here: the message's own sender line says who asks.
func (d *Decision) Ask() string {
	parts := []string{d.Question}
	if options := d.OptionLines(); len(options) > 0 {
		parts = append(parts, strings.Join(options, "\n"))
	}
	if d.By != "" {
		parts = append(parts, "Answer by "+d.By+".")
	}
	return strings.Join(parts, "\n\n")
}

// DecisionsDir is ${stateDir}/state/decisions, the canonical copies.
func (s Store) DecisionsDir() string { return filepath.Join(s.StateDir, "state", decisionsDir) }

// CanonicalDecisionPath is the canonical copy of the decision id.
func (s Store) CanonicalDecisionPath(id string) (string, error) {
	if !filepath.IsAbs(s.StateDir) {
		return "", errors.New("state: the state directory must be absolute")
	}
	if err := CheckID(id); err != nil {
		return "", err
	}
	return filepath.Join(s.DecisionsDir(), id+".json"), nil
}

// DecisionPath is <folder>/decisions/<id>.json, for an id CheckID accepts.
func DecisionPath(folder, id string) string {
	return filepath.Join(folder, DecisionsDir, id+".json")
}

// LoadDecision reads the canonical copy of the decision id; a missing one
// satisfies errors.Is(err, fs.ErrNotExist).
func (s Store) LoadDecision(id string) (*Decision, error) {
	path, err := s.CanonicalDecisionPath(id)
	if err != nil {
		return nil, err
	}
	data, err := adapterkit.ReadStrict(path)
	if err != nil {
		return nil, err
	}
	d, err := decodeDecision(data)
	if err != nil {
		return nil, err
	}
	if d.ID != id {
		return nil, errors.New("state: the canonical decision names another id")
	}
	return d, nil
}

// SaveDecision sanitises and validates d, writes the canonical copy and
// projects it into the folder, as Save does for an entry.
func (s Store) SaveDecision(d *Decision) error {
	d.Sanitize()
	if err := d.Validate(); err != nil {
		return err
	}
	canonical, err := s.CanonicalDecisionPath(d.ID)
	if err != nil {
		return err
	}
	data, err := Marshal(d)
	if err != nil {
		return err
	}
	if err := adapterkit.MkdirPrivate(filepath.Dir(canonical)); err != nil {
		return err
	}
	if err := adapterkit.WriteAtomic(canonical, data); err != nil {
		return err
	}
	if s.Folder == "" {
		return nil
	}
	path := DecisionPath(s.Folder, d.ID)
	if err := os.MkdirAll(filepath.Dir(path), 0o750); err != nil { //nolint:gosec // G301: a checkout tree is an ordinary directory
		return err
	}
	return adapterkit.WriteAtomic(path, data)
}

// RemoveDecision deletes both copies; a missing copy is not an error.
func (s Store) RemoveDecision(id string) error {
	canonical, err := s.CanonicalDecisionPath(id)
	if err != nil {
		return err
	}
	paths := []string{canonical}
	if s.Folder != "" {
		paths = append(paths, DecisionPath(s.Folder, id))
	}
	for _, p := range paths {
		if err := os.Remove(p); err != nil && !errors.Is(err, fs.ErrNotExist) {
			return err
		}
	}
	return nil
}

// ReadDecision reads one decision from the folder, sanitised — the copy
// another session of the member reads to close it. A missing one
// satisfies errors.Is(err, fs.ErrNotExist).
func ReadDecision(folder, id string) (*Decision, error) {
	if err := CheckID(id); err != nil {
		return nil, err
	}
	d, err := readFolderDecision(DecisionPath(folder, id))
	if err != nil {
		return nil, err
	}
	if d.ID != id {
		return nil, errors.New("state: the decision names another id than its file")
	}
	d.Sanitize()
	return d, nil
}

// ReadDecisions reads every decision in the folder, each sanitised, with
// the strictness of ReadFolder; the order is the directory's.
func ReadDecisions(folder string) []*Decision {
	dir := filepath.Join(folder, DecisionsDir)
	list, err := os.ReadDir(dir)
	if err != nil {
		return nil
	}
	var out []*Decision
	for _, e := range list {
		id, ok := strings.CutSuffix(e.Name(), ".json")
		if !ok || e.IsDir() || CheckID(id) != nil {
			continue
		}
		d, err := readFolderDecision(filepath.Join(dir, e.Name()))
		if err != nil || d.ID != id {
			continue
		}
		d.Sanitize()
		out = append(out, d)
	}
	return out
}

// readFolderDecision reads one folder file within the entry rules.
func readFolderDecision(path string) (*Decision, error) {
	data, err := ReadFolderFile(path)
	if err != nil {
		return nil, err
	}
	return decodeDecision(data)
}

// decodeDecision parses a decision and refuses another version; the
// options are never nil afterwards.
func decodeDecision(data []byte) (*Decision, error) {
	if len(data) > MaxEntryBytes {
		return nil, errors.New("state: the decision is larger than one can be")
	}
	var d Decision
	if err := Unmarshal(data, &d); err != nil {
		return nil, errors.New("state: the decision is not a JSON document of the expected shape")
	}
	if d.Version != Version {
		return nil, errors.New("state: the decision's version is not this package's")
	}
	if d.Options == nil {
		d.Options = []string{}
	}
	return &d, nil
}
