package protocol

import (
	"errors"
	"testing"
	"time"
)

// TestValidatePeople: every id the harness prints, cuts or puts into a
// file has its one form, and a line is one of the three things it can be.
func TestValidatePeople(t *testing.T) {
	t.Parallel()
	const id = "0123456789abcdef"
	at := time.Date(2026, 12, 24, 9, 0, 0, 0, time.UTC)
	line := func(change func(*BoardLine)) *BoardPeopleResult {
		l := BoardLine{Line: "0a0b0c0d", PersonID: id, PrincipalRef: "p", JoinedAt: &at}
		change(&l)
		return &BoardPeopleResult{TeamRef: "t", Waiting: []BoardLine{l}}
	}
	person := func(p BoardPerson) *BoardPeopleResult {
		return &BoardPeopleResult{TeamRef: "t", People: []BoardPerson{p}}
	}
	for name, c := range map[string]struct {
		field string
		v     Validator
	}{
		"nobody":                            {"", &BoardPeopleResult{TeamRef: "t"}},
		"no team":                           {"team_ref", &BoardPeopleResult{}},
		"a person":                          {"", person(BoardPerson{PersonID: id, Installations: []BoardInstallation{{PrincipalRef: "p"}}})},
		"a person's id that is none":        {"people", person(BoardPerson{PersonID: "../x"})},
		"a person's id in capitals":         {"people", person(BoardPerson{PersonID: "0123456789ABCDEF"})},
		"a name that is not UTF-8":          {"people", person(BoardPerson{PersonID: id, Name: "\xff"})},
		"an installation without a member":  {"people", person(BoardPerson{PersonID: id, Installations: []BoardInstallation{{}}})},
		"an installation that waits":        {"", line(func(*BoardLine) {})},
		"a label's past":                    {"", line(func(l *BoardLine) { l.PrincipalRef, l.JoinedAt, l.Before = "", nil, &at })},
		"a person that is another":          {"", line(func(l *BoardLine) { l.PrincipalRef, l.JoinedAt, l.Into = "", nil, id })},
		"a person that is another's past":   {"waiting", line(func(l *BoardLine) { l.PrincipalRef, l.JoinedAt, l.Before, l.Into = "", nil, &at, id })},
		"a person that is nobody's id":      {"waiting", line(func(l *BoardLine) { l.PrincipalRef, l.JoinedAt, l.Into = "", nil, "x" })},
		"a line that is both":               {"waiting", line(func(l *BoardLine) { l.Before = &at })},
		"a line that is neither":            {"waiting", line(func(l *BoardLine) { l.PrincipalRef, l.JoinedAt = "", nil })},
		"an installation that never joined": {"waiting", line(func(l *BoardLine) { l.JoinedAt = nil })},
		"a line's key that is none":         {"waiting", line(func(l *BoardLine) { l.Line = "0a0b" })},
		"a line of nobody":                  {"waiting", line(func(l *BoardLine) { l.PersonID = "" })},
		"nothing to confirm":                {"lines", &BoardConfirm{}},
		"the whole list":                    {"", &BoardConfirm{All: true}},
		"the move alone":                    {"", &BoardConfirm{MoveDone: true}},
		"a line to confirm that is none":    {"lines", &BoardConfirm{Lines: []string{"0a0b0c0d", "all"}}},
		"a confirmation":                    {"", &BoardConfirmResult{TeamRef: "t"}},
		"a confirmation of no line":         {"confirmed", &BoardConfirmResult{TeamRef: "t", Confirmed: []BoardLine{{}}}},
		"a confirmation of no team":         {"team_ref", &BoardConfirmResult{}},
		"a join into nobody":                {"into", &BoardJoin{PersonID: id}},
		"a join of nobody":                  {"person_id", &BoardJoin{Into: id, PersonID: "x"}},
		"a join":                            {"", &BoardJoin{Into: id, PersonID: id}},
		"joined":                            {"", &BoardJoinResult{TeamRef: "t", PersonID: id}},
		"joined in no team":                 {"team_ref", &BoardJoinResult{PersonID: id}},
		"joined to nobody":                  {"person_id", &BoardJoinResult{TeamRef: "t"}},
		"a part of nobody":                  {"principal_ref", &BoardPart{}},
		"a part":                            {"", &BoardPart{PrincipalRef: "p"}},
		"parted":                            {"", &BoardPartResult{TeamRef: "t", PrincipalRef: "p", PersonID: id}},
		"parted in no team":                 {"team_ref", &BoardPartResult{PrincipalRef: "p", PersonID: id}},
		"parted from nobody":                {"principal_ref", &BoardPartResult{TeamRef: "t", PersonID: id}},
		"parted into nobody":                {"person_id", &BoardPartResult{TeamRef: "t", PrincipalRef: "p", PersonID: "x"}},
	} {
		err := c.v.Validate()
		var perr *Error
		switch {
		case c.field == "" && err != nil:
			t.Errorf("%s: %v", name, err)
		case c.field != "" && (!errors.As(err, &perr) || perr.Code != CodeInvalidInput || perr.Details["field"] != c.field):
			t.Errorf("%s: %v, want invalid_input with the field %s", name, err, c.field)
		}
	}
}
