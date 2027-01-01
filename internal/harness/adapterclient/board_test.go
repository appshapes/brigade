package adapterclient

import (
	"context"
	"errors"
	"slices"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/protocol"
	"github.com/appshapes/brigade/internal/testutil/fakeadapter"
)

const aBoardPath = "items/00000000000000aa/000000001-1767225600000-00000001.json"

// envelopeOf is a spawn seam that records the spec and answers result.
func envelopeOf(spec *adapterkit.SpawnSpec, result string) func(context.Context, adapterkit.SpawnSpec) (*adapterkit.SpawnResult, error) {
	return func(_ context.Context, s adapterkit.SpawnSpec) (*adapterkit.SpawnResult, error) {
		*spec = s
		return &adapterkit.SpawnResult{Envelope: &protocol.Envelope{OK: true, ProtocolVersion: protocol.ProtocolVersion, Result: []byte(result)}}, nil
	}
}

// TestTheBoardsCommands: each is one child with the document on stdin and
// room for 8 MiB, and a result that would lead a file out of the board's
// folder is no result.
func TestTheBoardsCommands(t *testing.T) {
	t.Parallel()
	c := fakeClient(t, "unused")
	var spec adapterkit.SpawnSpec

	c.Spawn = envelopeOf(&spec, `{"accepted":["`+aBoardPath+`"],"known":[],"differs":[],"refused":[]}`)
	pushed, err := c.BoardPush(t.Context(), &protocol.BoardPush{Changes: []protocol.BoardChange{{Path: aBoardPath, Content: "{}"}}})
	if err != nil || !slices.Equal(pushed.Accepted, []string{aBoardPath}) {
		t.Fatalf("board push: %+v, %v", pushed, err)
	}
	if n := len(spec.Argv); spec.Argv[n-2] != "board" || spec.Argv[n-1] != "push" || spec.MaxStdout != protocol.MaxBoardDocumentBytes || !strings.Contains(string(spec.Stdin), aBoardPath) {
		t.Errorf("board push: argv %v, room for %d, stdin %s", spec.Argv, spec.MaxStdout, spec.Stdin)
	}

	c.Spawn = envelopeOf(&spec, `{"changes":[],"cursor":"c","more":false,"reset":true}`)
	read, err := c.BoardChanges(t.Context(), &protocol.BoardChangesRequest{After: "b"})
	if err != nil || !read.Reset || read.Cursor != "c" {
		t.Fatalf("board changes: %+v, %v", read, err)
	}
	if n := len(spec.Argv); spec.Argv[n-1] != "changes" || spec.MaxStdout != protocol.MaxBoardDocumentBytes || string(spec.Stdin) != `{"after":"b"}` {
		t.Errorf("board changes: argv %v, room for %d, stdin %s", spec.Argv, spec.MaxStdout, spec.Stdin)
	}

	outside := `{"path":"../../x","content":"{}"}`
	c.Spawn = envelopeOf(&spec, `{"changes":[`+outside+`],"cursor":"c","more":false,"reset":false}`)
	_, readErr := c.BoardChanges(t.Context(), &protocol.BoardChangesRequest{})
	c.Spawn = envelopeOf(&spec, `{"accepted":[],"known":[],"differs":[`+outside+`],"refused":[]}`)
	_, pushErr := c.BoardPush(t.Context(), &protocol.BoardPush{})
	for _, err := range []error{readErr, pushErr} {
		var perr *protocol.Error
		if !errors.As(err, &perr) || perr.Code != protocol.CodeInternal {
			t.Errorf("a path outside the folder: %v, want internal", err)
		}
	}
	// Every other command keeps the 4 MiB.
	c.Spawn = envelopeOf(&spec, `{"session_id":"s","state":"offline"}`)
	if _, err := c.Close(t.Context(), "s"); err != nil || spec.MaxStdout != 0 {
		t.Errorf("session close: %v, room for %d", err, spec.MaxStdout)
	}
}

// TestThePeoplesCommands: each is one child, with its document on stdin
// where it has one, and an id that is none makes the result none.
func TestThePeoplesCommands(t *testing.T) {
	t.Parallel()
	const id = "0123456789abcdef"
	c := fakeClient(t, "unused")
	list := `"team_ref":"t","move_done":true,"people":[{"person_id":"` + id + `","name":"a","labels":["a"],"installations":[]}],"waiting":[]`
	for verb, tc := range map[string]struct {
		stdin, result string
		call          func() (string, error)
	}{
		"people": {"", `{` + list + `}`, func() (string, error) {
			r, err := c.BoardPeople(t.Context())
			if err != nil {
				return "", err
			}
			return r.People[0].PersonID, nil
		}},
		"confirm": {`{"lines":["0a0b0c0d"]}`, `{` + list + `,"confirmed":[]}`, func() (string, error) {
			r, err := c.BoardConfirm(t.Context(), &protocol.BoardConfirm{Lines: []string{"0a0b0c0d"}})
			if err != nil {
				return "", err
			}
			return r.People[0].PersonID, nil
		}},
		"join": {`{"into":"` + id + `","person_id":"b"}`, `{"team_ref":"t","person_id":"` + id + `"}`, func() (string, error) {
			r, err := c.BoardJoin(t.Context(), &protocol.BoardJoin{Into: id, PersonID: "b"})
			if err != nil {
				return "", err
			}
			return r.PersonID, nil
		}},
		"part": {`{"principal_ref":"p"}`, `{"team_ref":"t","principal_ref":"p","person_id":"` + id + `"}`, func() (string, error) {
			r, err := c.BoardPart(t.Context(), &protocol.BoardPart{PrincipalRef: "p"})
			if err != nil {
				return "", err
			}
			return r.PersonID, nil
		}},
		"owner": {`{"person_id":"` + id + `","owner":true}`, `{"team_ref":"t","person_id":"` + id + `","name":"n","owner":true,"changed":true}`, func() (string, error) {
			owner := true
			r, err := c.BoardOwner(t.Context(), &protocol.BoardOwner{PersonID: id, Owner: &owner})
			if err != nil {
				return "", err
			}
			return r.PersonID, nil
		}},
		"name": {`{"person_id":"` + id + `","name":"n"}`, `{"team_ref":"t","person_id":"` + id + `","name":"n","changed":true}`, func() (string, error) {
			r, err := c.BoardName(t.Context(), &protocol.BoardName{PersonID: id, Name: "n"})
			if err != nil {
				return "", err
			}
			return r.PersonID, nil
		}},
		"describe": {`{"person_id":"` + id + `","says":"s"}`, `{"team_ref":"t","person_id":"` + id + `","says":"s","changed":true}`, func() (string, error) {
			says := "s"
			r, err := c.BoardDescribe(t.Context(), &protocol.BoardDescribe{PersonID: id, Says: &says})
			if err != nil {
				return "", err
			}
			return r.PersonID, nil
		}},
		"invite": {`{"person_id":"` + id + `"}`, `{"team_ref":"t","invitation_id":"9c41d07e","name":"n","person_id":"` + id + `","link":"https://b.example/#s","ends_at":"2026-12-31T09:00:00Z"}`, func() (string, error) {
			r, err := c.BoardInvite(t.Context(), &protocol.BoardInvite{PersonID: id})
			if err != nil {
				return "", err
			}
			return r.PersonID, nil
		}},
		"remove": {`{"person_id":"` + id + `"}`, `{"team_ref":"t","person_id":"` + id + `","name":"n","changed":true,"installations":[]}`, func() (string, error) {
			r, err := c.BoardRemove(t.Context(), &protocol.BoardRemove{PersonID: id})
			if err != nil {
				return "", err
			}
			return r.PersonID, nil
		}},
		// These two answer no person: the id is the team here, and what is none
		// is the address and the invitation.
		"open": {"", `{"team_ref":"` + id + `","app_url":"https://b.example/"}`, func() (string, error) {
			r, err := c.BoardOpen(t.Context())
			if err != nil {
				return "", err
			}
			return r.TeamRef, nil
		}},
		"withdraw": {`{"invitation_id":"9c41d07e"}`, `{"team_ref":"` + id + `","invitation_id":"9c41d07e","name":"n"}`, func() (string, error) {
			r, err := c.BoardWithdraw(t.Context(), &protocol.BoardWithdraw{InvitationID: "9c41d07e"})
			if err != nil {
				return "", err
			}
			return r.TeamRef, nil
		}},
	} {
		var spec adapterkit.SpawnSpec
		c.Spawn = envelopeOf(&spec, tc.result)
		got, err := tc.call()
		if err != nil || got != id {
			t.Errorf("board %s: %q, %v", verb, got, err)
		}
		if n := len(spec.Argv); spec.Argv[n-2] != "board" || spec.Argv[n-1] != verb || string(spec.Stdin) != tc.stdin {
			t.Errorf("board %s: argv %v, stdin %q", verb, spec.Argv, spec.Stdin)
		}
		none := map[string][2]string{"open": {"https:", "javascript:"}, "withdraw": {"9c41d07e", "x"}}[verb]
		if none[0] == "" {
			none = [2]string{id, "../../etc/passwd"}
		}
		c.Spawn = envelopeOf(&spec, strings.ReplaceAll(tc.result, none[0], none[1]))
		var perr *protocol.Error
		if _, err := tc.call(); !errors.As(err, &perr) || perr.Code != protocol.CodeInternal {
			t.Errorf("board %s with an id that is none: %v, want internal", verb, err)
		}
	}
}

// TestKeepsBoards: only a registration whose backend names board.exchange
// has its board exchanged.
func TestKeepsBoards(t *testing.T) {
	t.Parallel()
	for _, capabilities := range [][]string{nil, {}, {"team.admin"}, {"board"}} {
		if (&RegisterResult{ServerCapabilities: capabilities}).KeepsBoards() {
			t.Errorf("%v keeps boards", capabilities)
		}
	}
	if !(&RegisterResult{ServerCapabilities: []string{"team.admin", "board.exchange"}}).KeepsBoards() {
		t.Error("board.exchange keeps none")
	}
}

// TestWatchHandsOnTheBoard: a `board` event reaches the reader, one that
// leads outside the folder does not.
func TestWatchHandsOnTheBoard(t *testing.T) {
	t.Parallel()
	event := func(path string) fakeadapter.WatchLine {
		return fakeadapter.WatchLine{Raw: rawLine(t, &protocol.WatchBoard{
			Event: protocol.EventBoard, Changes: []protocol.BoardChange{{Path: path, Content: "{}"}}, Cursor: "c",
		})}
	}
	c := fakeClient(t, writeFakeScript(t, fakeadapter.Script{Watch: &fakeadapter.WatchScript{
		Lines: []fakeadapter.WatchLine{event("../outside"), event(aBoardPath)},
	}}))
	w, err := c.StartWatch(t.Context(), "s1")
	if err != nil {
		t.Fatal(err)
	}
	if err := w.BoardFollow("b"); err != nil {
		t.Fatal(err)
	}
	if err := w.Close(); err != nil {
		t.Fatal(err)
	}
	var got []Event
	for e := range w.Events() {
		got = append(got, e)
	}
	if _, err := w.Wait(); err != nil {
		t.Fatal(err)
	}
	if len(got) != 1 || got[0].Kind != KindBoard || got[0].Board.Changes[0].Path != aBoardPath {
		t.Fatalf("events: %+v", got)
	}
}
