package protocol

import (
	"errors"
	"strings"
	"testing"
	"time"
)

// TestValidatePeople: every id the harness prints, cuts or puts into a
// file has its one form, and a line is one of the three things it can be.
func TestValidatePeople(t *testing.T) {
	t.Parallel()
	const id = "0123456789abcdef"
	at := time.Date(2026, 12, 24, 9, 0, 0, 0, time.UTC)
	says, noText := "Design, and the app", "\xff"
	longest := strings.Repeat("ä", MaxPersonSaysRunes)
	tooLong := longest + "ä"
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
		"nobody":                                 {"", &BoardPeopleResult{TeamRef: "t"}},
		"no team":                                {"team_ref", &BoardPeopleResult{}},
		"a person":                               {"", person(BoardPerson{PersonID: id, Installations: []BoardInstallation{{PrincipalRef: "p"}}})},
		"a person's id that is none":             {"people", person(BoardPerson{PersonID: "../x"})},
		"a person's id in capitals":              {"people", person(BoardPerson{PersonID: "0123456789ABCDEF"})},
		"a name that is not UTF-8":               {"people", person(BoardPerson{PersonID: id, Name: "\xff"})},
		"an installation without a member":       {"people", person(BoardPerson{PersonID: id, Installations: []BoardInstallation{{}}})},
		"an installation that waits":             {"", line(func(*BoardLine) {})},
		"a label's past":                         {"", line(func(l *BoardLine) { l.PrincipalRef, l.JoinedAt, l.Before = "", nil, &at })},
		"a person that is another":               {"", line(func(l *BoardLine) { l.PrincipalRef, l.JoinedAt, l.Into = "", nil, id })},
		"a person that is another's past":        {"waiting", line(func(l *BoardLine) { l.PrincipalRef, l.JoinedAt, l.Before, l.Into = "", nil, &at, id })},
		"a person that is nobody's id":           {"waiting", line(func(l *BoardLine) { l.PrincipalRef, l.JoinedAt, l.Into = "", nil, "x" })},
		"a line that is both":                    {"waiting", line(func(l *BoardLine) { l.Before = &at })},
		"a line that is neither":                 {"waiting", line(func(l *BoardLine) { l.PrincipalRef, l.JoinedAt = "", nil })},
		"an installation that never joined":      {"waiting", line(func(l *BoardLine) { l.JoinedAt = nil })},
		"a line's key that is none":              {"waiting", line(func(l *BoardLine) { l.Line = "0a0b" })},
		"a line of nobody":                       {"waiting", line(func(l *BoardLine) { l.PersonID = "" })},
		"nothing to confirm":                     {"lines", &BoardConfirm{}},
		"the whole list":                         {"", &BoardConfirm{All: true}},
		"the move alone":                         {"", &BoardConfirm{MoveDone: true}},
		"a line to confirm that is none":         {"lines", &BoardConfirm{Lines: []string{"0a0b0c0d", "all"}}},
		"a confirmation":                         {"", &BoardConfirmResult{TeamRef: "t"}},
		"a confirmation of no line":              {"confirmed", &BoardConfirmResult{TeamRef: "t", Confirmed: []BoardLine{{}}}},
		"a confirmation of no team":              {"team_ref", &BoardConfirmResult{}},
		"a join into nobody":                     {"into", &BoardJoin{PersonID: id}},
		"a join of nobody":                       {"person_id", &BoardJoin{Into: id, PersonID: "x"}},
		"a join":                                 {"", &BoardJoin{Into: id, PersonID: id}},
		"joined":                                 {"", &BoardJoinResult{TeamRef: "t", PersonID: id}},
		"joined in no team":                      {"team_ref", &BoardJoinResult{PersonID: id}},
		"joined to nobody":                       {"person_id", &BoardJoinResult{TeamRef: "t"}},
		"an owner":                               {"", &BoardOwner{PersonID: id, Owner: new(bool)}},
		"an owner who is nobody":                 {"principal_ref", &BoardOwner{Owner: new(bool)}},
		"an owner who is or is not":              {"owner", &BoardOwner{PersonID: id}},
		"an owner of no team":                    {"team_ref", &BoardOwnerResult{PersonID: id}},
		"an owner with no text for a name":       {"name", &BoardOwnerResult{TeamRef: "t", PersonID: id, Name: "\xff"}},
		"an owner of a team":                     {"", &BoardOwnerResult{TeamRef: "t", PrincipalRef: "p"}},
		"an owner that waits and is none":        {"owner_waits", &BoardPeopleResult{TeamRef: "t", OwnerWaits: &BoardOwnerWaits{}}},
		"a description for nobody":               {"person_id", &BoardDescribe{PersonID: "x", Says: &says}},
		"a description that is not there":        {"says", &BoardDescribe{PersonID: id}},
		"a description that is no text":          {"says", &BoardDescribe{PersonID: id, Says: &noText}},
		"a description too long":                 {"says", &BoardDescribe{PersonID: id, Says: &tooLong}},
		"a description as long as it may be":     {"", &BoardDescribe{PersonID: id, Says: &longest}},
		"a description of oneself":               {"", &BoardDescribe{Says: &says}},
		"a description taken away":               {"", &BoardDescribe{PersonID: id, Says: new(string)}},
		"described":                              {"", &BoardDescribeResult{TeamRef: "t", PersonID: id, Says: says, Changed: true}},
		"described as nothing":                   {"", &BoardDescribeResult{TeamRef: "t", PersonID: id}},
		"described in no team":                   {"team_ref", &BoardDescribeResult{PersonID: id}},
		"described nobody":                       {"person_id", &BoardDescribeResult{TeamRef: "t"}},
		"described with no text":                 {"says", &BoardDescribeResult{TeamRef: "t", PersonID: id, Says: noText}},
		"a person described with no text":        {"people", &BoardPeopleResult{TeamRef: "t", People: []BoardPerson{{PersonID: id, Says: noText}}}},
		"a name for nobody":                      {"person_id", &BoardName{PersonID: "x", Name: "Dana"}},
		"a name that is no text":                 {"name", &BoardName{PersonID: id, Name: "\xff"}},
		"a name":                                 {"", &BoardName{PersonID: id, Name: "Dana"}},
		"a name of one's own":                    {"", &BoardName{Name: "Dana"}},
		"a name taken away":                      {"", &BoardName{PersonID: id}},
		"named":                                  {"", &BoardNameResult{TeamRef: "t", PersonID: id, Name: "Dana", Changed: true}},
		"named in no team":                       {"team_ref", &BoardNameResult{PersonID: id, Name: "Dana"}},
		"named nothing":                          {"name", &BoardNameResult{TeamRef: "t", PersonID: id}},
		"named nobody":                           {"person_id", &BoardNameResult{TeamRef: "t", Name: "Dana"}},
		"named with no text":                     {"name", &BoardNameResult{TeamRef: "t", PersonID: id, Name: "\xff"}},
		"a person named by nobody's id":          {"people", &BoardPeopleResult{TeamRef: "t", People: []BoardPerson{{PersonID: id, Named: &BoardNamed{ByID: "x"}}}}},
		"a part of nobody":                       {"principal_ref", &BoardPart{}},
		"a part":                                 {"", &BoardPart{PrincipalRef: "p"}},
		"a part of a person":                     {"", &BoardPart{PersonID: "0123456789abcdef"}},
		"a part of a person and an installation": {"person_id", &BoardPart{PrincipalRef: "p", PersonID: "0123456789abcdef"}},
		"a part of a word":                       {"person_id", &BoardPart{PersonID: "dana"}},
		"parted":                                 {"", &BoardPartResult{TeamRef: "t", PrincipalRef: "p", PersonID: id}},
		"parted in no team":                      {"team_ref", &BoardPartResult{PrincipalRef: "p", PersonID: id}},
		"a person parted":                        {"", &BoardPartResult{TeamRef: "t", PersonID: id}},
		"parted into nobody":                     {"person_id", &BoardPartResult{TeamRef: "t", PrincipalRef: "p", PersonID: "x"}},
		"an invitation that waits":               {"", &BoardPeopleResult{TeamRef: "t", Invitations: []BoardInvitation{{InvitationID: "0a0b0c0d"}}}},
		"an invitation that is none":             {"invitation_id", &BoardPeopleResult{TeamRef: "t", Invitations: []BoardInvitation{{InvitationID: "0a0b"}}}},
		"an app":                                 {"", &BoardOpenResult{TeamRef: "t", AppURL: "https://b.example/app/"}},
		"an app on this machine":                 {"", &BoardOpenResult{TeamRef: "t", AppURL: "http://127.0.0.1:8080/app/"}},
		"an app and a link":                      {"", &BoardOpenResult{TeamRef: "t", AppURL: "https://b/", Link: "https://b/#s", EndsAt: &at}},
		"an app of no team":                      {"team_ref", &BoardOpenResult{AppURL: "https://b/"}},
		"an app nowhere":                         {"app_url", &BoardOpenResult{TeamRef: "t"}},
		"an app in the open":                     {"app_url", &BoardOpenResult{TeamRef: "t", AppURL: "http://b.example/"}},
		"an app at a name like this machine":     {"app_url", &BoardOpenResult{TeamRef: "t", AppURL: "http://localhost.example/"}},
		"an app behind a name of ours":           {"app_url", &BoardOpenResult{TeamRef: "t", AppURL: "http://localhost@evil.example/app/"}},
		"an app behind a name":                   {"app_url", &BoardOpenResult{TeamRef: "t", AppURL: "https://b.example@evil.example/app/"}},
		"an app with no host":                    {"app_url", &BoardOpenResult{TeamRef: "t", AppURL: "https:///app/"}},
		"an app that is a program":               {"app_url", &BoardOpenResult{TeamRef: "t", AppURL: "javascript:alert(1)"}},
		"an app with a quote in it":              {"app_url", &BoardOpenResult{TeamRef: "t", AppURL: `https://b/"`}},
		"an app with a line break in it":         {"app_url", &BoardOpenResult{TeamRef: "t", AppURL: "https://b/\n"}},
		"a link that never ends":                 {"link", &BoardOpenResult{TeamRef: "t", AppURL: "https://b/", Link: "https://b/#s"}},
		"an end of no link":                      {"link", &BoardOpenResult{TeamRef: "t", AppURL: "https://b/", EndsAt: &at}},
		"an invitation of nobody":                {"name", &BoardInvite{}},
		"an invitation of two":                   {"name", &BoardInvite{Name: "a", PersonID: id}},
		"an invitation of a name not UTF-8":      {"name", &BoardInvite{Name: "\xff"}},
		"an invitation of a new person":          {"", &BoardInvite{Name: "a"}},
		"an invitation of no person's id":        {"person_id", &BoardInvite{PersonID: "x"}},
		"invited":                                {"", &BoardInviteResult{TeamRef: "t", InvitationID: "0a0b0c0d", Name: "a", Link: "https://b/#s", EndsAt: at}},
		"invited in no team":                     {"team_ref", &BoardInviteResult{InvitationID: "0a0b0c0d", Name: "a", Link: "https://b/#s", EndsAt: at}},
		"invited without a link":                 {"link", &BoardInviteResult{TeamRef: "t", InvitationID: "0a0b0c0d", Name: "a", EndsAt: at}},
		"invited by a name that is none":         {"invitation_id", &BoardInviteResult{TeamRef: "t", InvitationID: "0A0B0C0D", Name: "a", Link: "https://b/#s", EndsAt: at}},
		"invited as nobody's id":                 {"person_id", &BoardInviteResult{TeamRef: "t", InvitationID: "0a0b0c0d", Name: "a", PersonID: "x", Link: "https://b/#s", EndsAt: at}},
		"nothing to withdraw":                    {"invitation_id", &BoardWithdraw{}},
		"withdrawn":                              {"", &BoardWithdrawResult{TeamRef: "t", InvitationID: "0a0b0c0d", Name: "a"}},
		"withdrawn in no team":                   {"team_ref", &BoardWithdrawResult{InvitationID: "0a0b0c0d", Name: "a"}},
		"a file to give":                         {"", &FilePush{Path: "/a"}},
		"a file nowhere":                         {"path", &FilePush{}},
		"a file that is named":                   {"", &FilePush{Path: "/a", FileID: id}},
		"a file by another name":                 {"file_id", &FilePush{Path: "/a", FileID: "a.txt"}},
		"what is missing":                        {"", &FileMissing{}},
		"what is missing after a name":           {"after", &FileMissing{After: "a.txt"}},
		"what cannot come":                       {"", &FileMissing{CannotCome: []string{id}}},
		"a name that cannot come":                {"cannot_come", &FileMissing{CannotCome: []string{id, "a.txt"}}},
		"nothing is missing":                     {"", &FileMissingResult{}},
		"one is missing twice":                   {"file_ids", &FileMissingResult{FileIDs: []string{id, id}}},
		"nothing is missing, and more":           {"more", &FileMissingResult{More: true}},
		"none is exempt any more":                {"", &FileMissingResult{Exempt: new(int)}},
		"fewer than none are exempt":             {"exempt", &FileMissingResult{Exempt: func() *int { n := -1; return &n }()}},
		"a file somewhere":                       {"path", &FilePush{Path: "a"}},
		"a file to have":                         {"", &FileRead{FileID: id, Path: "/a"}},
		"no file to have":                        {"file_id", &FileRead{Path: "/a"}},
		"a file by its name":                     {"file_id", &FileRead{FileID: "a.txt", Path: "/a"}},
		"a file to nowhere":                      {"path", &FileRead{FileID: id, Path: "../a"}},
		"a file that is there":                   {"", &FilePushResult{File: BoardFile{ID: id, Print: "sha256:" + strings.Repeat("0", 64)}}},
		"a file of no id":                        {"file.id", &FilePushResult{File: BoardFile{Print: "sha256:" + strings.Repeat("0", 64)}}},
		"a file of no print":                     {"file.print", &FileReadResult{File: BoardFile{ID: id}}},
		"a file of less than nothing":            {"file", &FileReadResult{File: BoardFile{ID: id, Size: -1, Print: "sha256:" + strings.Repeat("0", 64)}}},
		"nobody to remove":                       {"person_id", &BoardRemove{}},
		"removed":                                {"", &BoardRemoveResult{TeamRef: "t", PersonID: id, Name: "a", Installations: []BoardRemains{{PrincipalRef: "p"}}}},
		"removed in no team":                     {"team_ref", &BoardRemoveResult{PersonID: id, Name: "a"}},
		"removed and nobody's still there":       {"installations", &BoardRemoveResult{TeamRef: "t", PersonID: id, Name: "a", Installations: []BoardRemains{{}}}},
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
