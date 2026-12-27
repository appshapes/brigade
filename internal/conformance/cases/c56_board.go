package cases

import (
	"encoding/json/v2"
	"fmt"
	"slices"
	"strings"

	"github.com/appshapes/brigade/internal/conformance"
	"github.com/appshapes/brigade/internal/protocol"
)

// c56Board (cap board.exchange): on a team of the case's own, O its owner
// and M a member. O's registration names board.exchange in
// server_capabilities. An empty board answers no changes and a cursor. What
// O pushes is accepted, M reads it back as it went in and in the order it
// came, and a second push of it is known. Another content under a path is
// answered with the one that is there; a path of another form, a content
// that is no JSON document and one over 1 MiB are refused, each by its
// reason, beside a change that is taken. A page follows from the last one's
// cursor, a cursor nobody issued answers reset and the board from its
// beginning, and a change of 1 MiB made of quotes goes there and back. A
// push of nothing, of 501 changes or of two that are over 1 MiB together is
// invalid_input naming changes. A principal of another team whose profile
// names this one is unauthorized, byte-identical to its answer for a team
// that does not exist (4.4.11).
func c56Board() conformance.Case {
	return conformance.Case{
		ID:    "C-56",
		Rule:  "4.4.11 board push and board changes",
		Title: "a team's change files are kept once, handed on as they came to every member, and to nobody else",
		Tags:  []string{conformance.TagCore, conformance.TagCap(protocol.CapabilityBoardExchange)},
		Run:   runC56,
	}
}

// boardFile is one change file of a made-up work item.
func boardFile(item string, n int, content string) protocol.BoardChange {
	return protocol.BoardChange{Path: fmt.Sprintf("items/%s/%09d-1767225600000-0000000a.json", item, n), Content: content}
}

// boardPush runs `board push` for p and returns the validated result.
func boardPush(t *conformance.T, p *conformance.Principal, changes ...protocol.BoardChange) *protocol.BoardPushResult {
	var res protocol.BoardPushResult
	t.OK(t.Exec(p, mustMarshal(t, &protocol.BoardPush{Changes: changes}), "board", "push"), &res)
	return &res
}

// boardChanges runs `board changes` for p and returns the validated result.
func boardChanges(t *conformance.T, p *conformance.Principal, after string, limit int) *protocol.BoardChangesResult {
	req := protocol.BoardChangesRequest{After: after}
	if limit > 0 {
		req.Limit = &limit
	}
	var res protocol.BoardChangesResult
	t.OK(t.Exec(p, mustMarshal(t, &req), "board", "changes"), &res)
	return &res
}

// givenChanges is changes without the files a backend that knows the
// board's people writes into it (4.4.12).
func givenChanges(changes []protocol.BoardChange) []protocol.BoardChange {
	return slices.DeleteFunc(slices.Clone(changes), func(c protocol.BoardChange) bool { return strings.HasPrefix(c.Path, "people/") })
}

func boardPaths(changes []protocol.BoardChange) []string {
	out := make([]string, 0, len(changes))
	for i := range changes {
		out = append(out, changes[i].Path)
	}
	return out
}

func runC56(t *conformance.T) {
	o, m, created := scratchTeam(t, "c56")
	record, _ := t.Register(o, nameFor(t, "C-56", "owner"), nil)
	if listed, _ := record["server_capabilities"].([]any); !slices.Contains(listed, any(protocol.CapabilityBoardExchange)) {
		t.Errorf("session register: server_capabilities %v, want board.exchange among them (4.4.2)", record["server_capabilities"])
	}

	none := boardChanges(t, m, "", 0)
	if len(none.Changes) != 0 || none.More || none.Reset {
		t.Errorf("board changes of an empty board: %d changes, more %v, reset %v; want none, false, false (4.4.11)", len(none.Changes), none.More, none.Reset)
	}

	// The first push also makes the people, where the backend has them: what
	// follows is read from after it.
	first := boardFile("first", 1, `{}`)
	boardPush(t, o, first)
	start := boardChanges(t, m, "", 0).Cursor

	// ---- what is pushed is kept once, and handed on as it came ----
	board := []protocol.BoardChange{
		boardFile("0123456789abcdef", 1, " {\"schema\": 99,\n\t\"é\": [\"\\u0001\", null]} "),
		boardFile("0123456789abcdef", 2, `{"schema":1}`),
		boardFile("fedcba9876543210", 1, `7`),
	}
	if res := boardPush(t, o, board...); !slices.Equal(res.Accepted, boardPaths(board)) || len(res.Known)+len(res.Differs)+len(res.Refused) != 0 {
		t.Errorf("board push of three new changes: accepted %v, %d known, %d differ, %d refused; want all three accepted (4.4.11)",
			res.Accepted, len(res.Known), len(res.Differs), len(res.Refused))
	}
	if res := boardPush(t, m, board...); !slices.Equal(res.Known, boardPaths(board)) || len(res.Accepted) != 0 {
		t.Errorf("board push of the same three: known %v, accepted %v; want all three known (4.4.11)", res.Known, res.Accepted)
	}
	whole := boardChanges(t, m, "", 0)
	all := append([]protocol.BoardChange{first}, board...)
	if !slices.Equal(givenChanges(whole.Changes), all) || whole.More || whole.Reset {
		t.Errorf("board changes from the beginning: the changes are not those pushed, as they were and in order (4.4.11)")
	}

	// ---- pages, and a cursor nobody issued ----
	page := boardChanges(t, m, start, 2)
	if !slices.Equal(page.Changes, board[:2]) || !page.More {
		t.Errorf("board changes with limit 2: %d changes, more %v; want the first two and more (4.4.11)", len(page.Changes), page.More)
	}
	page = boardChanges(t, m, page.Cursor, 2)
	if !slices.Equal(page.Changes, board[2:]) || page.More || page.Reset {
		t.Errorf("board changes after the first page: %d changes, more %v, reset %v; want the last one alone (4.4.11)", len(page.Changes), page.More, page.Reset)
	}
	if again := boardChanges(t, m, "no-cursor", 0); !again.Reset || !slices.Equal(givenChanges(again.Changes), all) {
		t.Errorf("board changes after a cursor nobody issued: reset %v, %d changes; want reset and the board from its beginning (4.4.11)", again.Reset, len(again.Changes))
	}

	// ---- what a push does not take ----
	outside := protocol.BoardChange{Path: "../items/000000001-1767225600000-0000000a.json", Content: "{}"}
	broken := boardFile("0123456789abcdef", 3, `{"schema":1,"ti`)
	fourth := boardFile("0123456789abcdef", 4, `{}`)
	res := boardPush(t, m, boardFile("0123456789abcdef", 2, `{"schema":2}`), outside, broken, fourth)
	if !slices.Equal(res.Differs, board[1:2]) {
		t.Errorf("board push of another content under a path: differs is not the change that is there (4.4.11)")
	}
	if want := []protocol.BoardRefused{{Path: outside.Path, Reason: protocol.BoardRefusedPath}, {Path: broken.Path, Reason: protocol.BoardRefusedNotJSON}}; !slices.Equal(res.Refused, want) {
		t.Errorf("board push: refused %v, want %v (4.4.11)", res.Refused, want)
	}
	if !slices.Equal(res.Accepted, []string{fourth.Path}) {
		t.Errorf("board push: accepted %v, want the one good change (4.4.11)", res.Accepted)
	}

	// ---- the sizes ----
	quotes := boardFile("quotes", 1, "["+strings.Repeat(`"",`, (protocol.MaxBoardChangeBytes-4)/3)+`""]`)
	if res := boardPush(t, o, quotes); !slices.Equal(res.Accepted, []string{quotes.Path}) {
		t.Errorf("board push of a change of 1 MiB made of quotes: not accepted (4.4.11)")
	}
	last := boardChanges(t, m, whole.Cursor, 1)
	if last = boardChanges(t, m, last.Cursor, 0); len(last.Changes) != 1 || last.Changes[0] != quotes {
		t.Errorf("board changes: the change of 1 MiB made of quotes did not come back as it went in (4.4.11)")
	}
	long := boardFile("long", 1, `"`+strings.Repeat("x", protocol.MaxBoardChangeBytes)+`"`)
	if res := boardPush(t, o, long); len(res.Refused) != 1 || res.Refused[0].Reason != protocol.BoardRefusedTooLong {
		t.Errorf("board push of a change over 1 MiB: refused %v, want it with reason too_long (4.4.11)", res.Refused)
	}
	many := make([]protocol.BoardChange, protocol.MaxBoardChanges+1)
	for n := range many {
		many[n] = boardFile("many", n, "{}")
	}
	half := `"` + strings.Repeat("x", protocol.MaxBoardChangeBytes/2) + `"`
	for what, changes := range map[string][]protocol.BoardChange{
		"nothing": {}, "501 changes": many, "two changes over 1 MiB together": {boardFile("half", 1, half), boardFile("half", 2, half)},
	} {
		if e := t.Fail(t.Exec(o, mustMarshal(t, &protocol.BoardPush{Changes: changes}), "board", "push"), protocol.CodeInvalidInput); e.Details["field"] != "changes" {
			t.Errorf("board push of %s: details.field %q, want changes (4.3.1)", what, e.Details["field"])
		}
	}

	// ---- nobody but an active member ----
	c := t.C()
	defer t.Restore(c)
	for _, args := range [][]string{{"board", "push"}, {"board", "changes"}} {
		stdin, err := json.Marshal(&protocol.BoardPush{Changes: board[:1]})
		if err != nil {
			t.Fatalf("marshal: %v", err)
		}
		t.Rebind(c, created.TeamRef)
		foreign := t.Exec(c, stdin, args...)
		t.Fail(foreign, protocol.CodeUnauthorized)
		t.Rebind(c, strangerLike(created.TeamRef))
		unknown := t.Exec(c, stdin, args...)
		t.Fail(unknown, protocol.CodeUnauthorized)
		t.SameBytes(strings.Join(args, " ")+" for a team the caller is not a member of vs a team that does not exist (4.5.7)", foreign, unknown)
	}
}
