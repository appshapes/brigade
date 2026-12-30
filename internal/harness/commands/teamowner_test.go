package commands

import (
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/protocol"
	"github.com/appshapes/brigade/internal/testutil/fakeadapter"
)

// ownersFixture is the fixture's people on a server with several owners:
// alice made the team, and carol's computer owns it with nobody's name.
func ownersFixture(t *testing.T) *fixture {
	t.Helper()
	f := boardFixture(t)
	list := strings.Replace(people, `"name":"alice",`, `"name":"alice","owner":true,"owner_since":{"at":"2026-03-01T09:00:00Z","made":true},`, 1)
	f.rec.on("describe", okAnswer(string(fakeadapter.DescribeJSON(protocol.ProtocolVersion, protocol.CapabilityBoardPeople, protocol.CapabilityBoardOwners)))).
		on("board people", okAnswer(`{`+list+`,"waiting":[`+bobLine+`,`+strings.Replace(bobLine, bobID, aliceID, 1)+`],
			"owner_waits":{"principal_ref":"c-carol-1","human_label":"carol","since":{"at":"2026-12-30T09:00:00Z","by":{"person_id":"`+aliceID+`","name":"alice"}}}}`))
	return f
}

// owner runs `brigade team owner` in a terminal.
func (f *fixture) owner(args ...string) (string, error) {
	f.out.Reset()
	err := Team(f.inv(f.terminalEnv(), "y\n", append([]string{"owner", "--team", fixtureTeamRef}, args...)...))
	return f.out.String(), err
}

// TestTeamOwner: a person is named as the board's list names them, the
// computer that owns with nobody's name by its label, and what is printed
// says what the word gave.
func TestTeamOwner(t *testing.T) {
	t.Parallel()
	f := ownersFixture(t)
	answer := func(who, name, owner, changed string) {
		f.rec.on("board owner", okAnswer(`{"team_ref":"t",`+who+`,"name":"`+name+`","owner":`+owner+`,"changed":`+changed+`}`))
	}
	alices, bobs, carols := `"person_id":"`+aliceID+`"`, `"person_id":"`+bobID+`"`, `"principal_ref":"c-carol-1"`
	for _, c := range []struct {
		args    []string
		who     string
		changed string
		doc     map[string]any
		want    string
	}{
		{[]string{"add", "bob"}, bobs, "true", map[string]any{"person_id": bobID, "owner": true}, "is an owner of the team from now on, and can do everything that you can"},
		{[]string{"add", "b0b00000"}, bobs, "false", map[string]any{"person_id": bobID, "owner": true}, "is an owner of the team already: nothing changed"},
		{[]string{"remove", "alice"}, alices, "true", map[string]any{"person_id": aliceID, "owner": false}, "is no owner of the team any more, and stays in the team"},
		{[]string{"remove", "alice"}, alices, "false", map[string]any{"person_id": aliceID, "owner": false}, "is no owner of the team: nothing changed"},
		{[]string{"remove", "carol"}, carols, "true", map[string]any{"principal_ref": "c-carol-1", "owner": false}, "carol [c-carol-] is no owner of the team any more"},
	} {
		is := "false"
		if c.args[0] == "add" {
			is = "true"
		}
		answer(c.who, "x", is, c.changed)
		before := len(f.rec.specsOf("board owner"))
		got, err := f.owner(c.args...)
		if err != nil || !strings.Contains(got, c.want) {
			t.Errorf("team owner %v: %v\n%s", c.args, err, got)
			continue
		}
		wantDoc(t, f.rec.specsOf("board owner")[before].Stdin, c.doc)
	}
	sent := len(f.rec.specsOf("board owner"))
	for _, args := range [][]string{nil, {"add"}, {"make", "bob"}, {"add", "bob", "alice"}, {"add", "--all"}} {
		_, err := f.owner(args...)
		wantBoardError(t, err, protocol.CodeUsage, TeamOwnerUsage)
	}
	// Nobody has said whose that computer is, so nobody can be made an owner by its label.
	_, err := f.owner("add", "carol")
	wantBoardError(t, err, protocol.CodeInvalidInput, "no one person")
	if n := len(f.rec.specsOf("board owner")); n != sent {
		t.Errorf("%d were sent of those that are refused here", n-sent)
	}
	f.rec.on("board owner", failAnswer(protocol.CodeConflict, "a team keeps at least one owner: make somebody else one first"))
	_, err = f.owner("remove", "alice")
	wantBoardError(t, err, protocol.CodeConflict, "a team keeps at least one owner")
	f.rec.on("board people", failAnswer(protocol.CodeUnauthorized, notAMemberWords))
	_, err = f.owner("add", "bob")
	wantBoardError(t, err, protocol.CodeUnauthorized, "or an owner of it on a Brigade server")
}

// TestTeamOwnerAsksFirst: it names what somebody signs in with, or else
// their computers, and sends nothing without a yes, nor where there is
// nothing to change.
func TestTeamOwnerAsksFirst(t *testing.T) {
	t.Parallel()
	f := boardFixture(t)
	list := strings.Replace(people, `"name":"alice",`, `"name":"alice","owner":true,`, 1)
	list = strings.Replace(list, `"name":"bob",`, `"name":"bob","accounts":[{"provider":"google","name":"Bob","address":"bob@example.com","since":"2026-12-30T09:00:00Z"}],`, 1)
	f.rec.on("describe", okAnswer(string(fakeadapter.DescribeJSON(protocol.ProtocolVersion, protocol.CapabilityBoardPeople, protocol.CapabilityBoardOwners)))).
		on("board people", okAnswer(`{`+list+`,"waiting":[],"owner_waits":{"principal_ref":"c-carol-1","human_label":"carol"}}`))
	for _, c := range []struct {
		args   []string
		answer string
		want   string
	}{
		{[]string{"add", "bob"}, "n\n", "make bob (b0b00000), who signs in as bob@example.com, an owner of the team? They can then do everything that you can"},
		{[]string{"add", "bob"}, "\n", "[y/N] "},
		{[]string{"add", "bob"}, "", "[y/N] "},
		{[]string{"remove", "alice"}, "n\n", "take the ownership away from alice (a11ce000), who has not signed in to the board's app and is in the team with alice [p-alice-]? They are not asked first"},
		{[]string{"remove", "carol"}, "no\n", "take the ownership away from carol [c-carol-]? They are not asked first"},
	} {
		f.errb.Reset()
		err := Team(f.inv(f.terminalEnv(), c.answer, append([]string{"owner", "--team", fixtureTeamRef}, c.args...)...))
		wantBoardError(t, err, protocol.CodeUsage, ownerDeclined)
		if got := f.errb.String(); !strings.Contains(got, c.want) {
			t.Errorf("team owner %v asks %q, without %q", c.args, got, c.want)
		}
	}
	f.errb.Reset()
	for _, c := range []struct{ word, name, want string }{
		{"add", "alice", "is an owner of the team already: nothing changed"},
		{"remove", "bob", "is no owner of the team: nothing changed"},
	} {
		if got, err := f.owner(c.word, c.name); err != nil || !strings.Contains(got, c.want) {
			t.Errorf("team owner %s %s: %v\n%s", c.word, c.name, err, got)
		}
	}
	if asked, sent := f.errb.String(), len(f.rec.specsOf("board owner")); asked != "" || sent != 0 {
		t.Errorf("asked %q, and %d were sent", asked, sent)
	}
}

// TestTeamOwnerElsewhere: a backend that is no Brigade server has one owner.
func TestTeamOwnerElsewhere(t *testing.T) {
	t.Parallel()
	f := boardFixture(t)
	_, err := f.owner("add", "bob")
	wantBoardError(t, err, protocol.CodeConfig, "where a team has one owner")
}

// TestBoardPeopleSaysWhoOwnsTheTeam: the owners, and in a line that waits,
// whom a yes to it would make one.
func TestBoardPeopleSaysWhoOwnsTheTeam(t *testing.T) {
	t.Parallel()
	got, err := ownersFixture(t).board(BoardOptions{}, "people")
	if err != nil {
		t.Fatal(err)
	}
	for _, want := range []string{
		"alice (a11ce000) owns the team, and made it, 2026-03-01 09:00 UTC\n",
		"carol [c-carol-], which nobody has said whose it is, owns the team, since 2026-12-30 09:00 UTC, by the word of alice\n",
		"is alice (a11ce000), who also goes by alice@old; that person owns the team, so the sessions on it can then do what an owner can\n",
		"is bob (b0b00000)\n",
	} {
		if !strings.Contains(got, want) {
			t.Errorf("board people lacks %q:\n%s", want, got)
		}
	}
}

// TestOwnersLeft: what a move prints of those who owned the team beside
// whoever moved it.
func TestOwnersLeft(t *testing.T) {
	t.Parallel()
	if got := ownersLeft(nil, true, "a.example", "b.example"); got != nil {
		t.Errorf("a team with one owner: %q", got)
	}
	got := strings.Join(ownersLeft([]formerOwner{{PersonID: bobID, Name: "bob"}}, true, "a.example", "b.example"), "\n")
	if !strings.Contains(got, "only owner on b.example") || !strings.Contains(got, "bob: `brigade team owner add b0b00000`") {
		t.Errorf("one beside them: %s", got)
	}
	got = strings.Join(ownersLeft([]formerOwner{{Name: "carol"}}, true, "a.example", "b.example"), "\n")
	if !strings.Contains(got, "carol, an installation that nobody had said whose it was: `brigade team owner add <person>`") {
		t.Errorf("a computer beside them: %s", got)
	}
	if got := ownersLeft(nil, false, "a.example", "b.example"); len(got) != 1 || !strings.Contains(got[0], "could not be read") {
		t.Errorf("a list that could not be read: %q", got)
	}
}

// TestTeamOwnerOfTwoThatHaveOneName: a computer that waits often has a label
// that is somebody's already. When that one owns the team too, the word is
// neither's.
func TestTeamOwnerOfTwoThatHaveOneName(t *testing.T) {
	t.Parallel()
	f := boardFixture(t)
	list := strings.Replace(people, `"name":"alice",`, `"name":"alice","owner":true,`, 1)
	f.rec.on("describe", okAnswer(string(fakeadapter.DescribeJSON(protocol.ProtocolVersion, protocol.CapabilityBoardPeople, protocol.CapabilityBoardOwners)))).
		on("board people", okAnswer(`{`+list+`,"waiting":[`+strings.Replace(bobLine, `"principal_ref":"`, `"principal_ref":"c-a", "was":"`, 1)+`],"owner_waits":{"principal_ref":"c-alices-old","human_label":"Alice"}}`)).
		on("board owner", okAnswer(`{"team_ref":"t","principal_ref":"c-alices-old","name":"Alice","owner":false,"changed":true}`))
	_, err := f.owner("remove", "alice")
	wantBoardError(t, err, protocol.CodeInvalidInput, "a computer that owns it as well")
	if got, err := f.owner("remove", "c-alices"); err != nil || !strings.Contains(got, "is no owner of the team any more") {
		t.Errorf("by its reference: %v\n%s", err, got)
	}
}

// TestALineOfTheComputerThatOwnsTheTeam says what a yes to it gives.
func TestALineOfTheComputerThatOwnsTheTeam(t *testing.T) {
	t.Parallel()
	list := &protocol.BoardPeopleResult{
		People:     []protocol.BoardPerson{{PersonID: aliceID, Name: "alice", Owner: true}, {PersonID: bobID, Name: "bob"}},
		OwnerWaits: &protocol.BoardOwnerWaits{PrincipalRef: "c-carol-1", HumanLabel: "carol"},
	}
	for who, want := range map[string]string{bobID: "; that installation owns the team, so that person is an owner then too", aliceID: ""} {
		if got := ownerByLine(list, &protocol.BoardLine{PrincipalRef: "c-carol-1", PersonID: who}); got != want {
			t.Errorf("a line that it is %s: %q", who, got)
		}
	}
}
