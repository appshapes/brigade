package cases

import (
	"slices"
	"strings"
	"time"

	"github.com/appshapes/brigade/internal/conformance"
	"github.com/appshapes/brigade/internal/protocol"
)

// c57BoardEvents (caps board.exchange and message.watch.stdin_commands): a
// watch says nothing of the board until `board_follow`. Without `after` it
// answers one `board` event at once, for an empty board too; a change
// pushed then comes as an event, within the push deadline, and nothing
// comes twice. A message still arrives while the board is followed. Changes
// that do not fit in 512 KiB come as an event with none, more true and the
// cursor as it was, and nothing more comes until the next `board_follow`,
// which goes on from the cursor it names (4.4.9).
func c57BoardEvents() conformance.Case {
	return conformance.Case{
		ID:    "C-57",
		Rule:  "4.4.9 board events",
		Title: "a watch told to follow the board hands on each change as it comes, within its line's bound, beside the messages",
		Tags: []string{
			conformance.TagCore, conformance.TagCap(protocol.CapabilityBoardExchange), conformance.TagCap("message.watch.stdin_commands"),
		},
		Run: runC57,
	}
}

func runC57(t *conformance.T) {
	o, m, _ := scratchTeam(t, "c57")
	_, watched := t.Register(o, nameFor(t, "C-57", "watched"), nil)
	_, sender := t.Register(m, nameFor(t, "C-57", "sender"), nil)
	w := t.Watch(o, watched)
	w.Expect(protocol.EventReady, t.PushDeadline())

	next := func(what string) *protocol.WatchBoard {
		ev := w.Expect(protocol.EventBoard, t.PushDeadline())
		if ev.Board == nil {
			t.Fatalf("%s: the board event did not validate (4.4.9)", what)
		}
		return ev.Board
	}

	// ---- nothing before board_follow, and an answer to it ----
	first := boardFile("0123456789abcdef", 1, `{"schema":1}`)
	w.ExpectNone(time.Second)
	w.Command(protocol.WatchCommand{Type: protocol.CommandBoardFollow})
	empty := next("board_follow without after")
	if len(empty.Changes) != 0 || empty.More || empty.Cursor == "" {
		t.Errorf("the event of an empty board: %d changes, more %v, cursor %q; want none, false and a cursor (4.4.9)", len(empty.Changes), empty.More, empty.Cursor)
	}

	// ---- a change, and a message beside it ----
	boardPush(t, m, first)
	ev := next("a change pushed while the board is followed")
	if !slices.Equal(givenChanges(ev.Changes), []protocol.BoardChange{first}) || ev.More || ev.Reset {
		t.Errorf("the event of one change: %d changes, more %v, reset %v; want that change, and nothing but people beside it (4.4.9)", len(ev.Changes), ev.More, ev.Reset)
	}
	id := t.Send(m, sender, watched, "beside the board", nil).MessageID
	expectMessageID(t, w, id, t.PushDeadline())
	t.Ack(o, watched, id)
	w.ExpectNone(2 * time.Second)

	// ---- what does not fit in a line ----
	big := boardFile("fedcba9876543210", 1, `"`+strings.Repeat("x", protocol.MaxBoardEventBytes)+`"`)
	boardPush(t, m, big)
	over := next("a change over 512 KiB")
	if len(over.Changes) != 0 || !over.More || over.Cursor != ev.Cursor {
		t.Errorf("the event of a change over 512 KiB: %d changes, more %v, cursor moved %v; want none, true and the cursor as it was (4.4.9)",
			len(over.Changes), over.More, over.Cursor != ev.Cursor)
	}
	second := boardFile("0123456789abcdef", 2, `{"schema":1}`)
	boardPush(t, m, second)
	w.ExpectNone(2 * time.Second)
	rest := boardChanges(t, o, over.Cursor, 1)
	if !slices.Equal(rest.Changes, []protocol.BoardChange{big}) {
		t.Errorf("board changes after the event's cursor: not the change that did not fit (4.4.11)")
	}
	w.Command(protocol.WatchCommand{Type: protocol.CommandBoardFollow, After: rest.Cursor})
	if ev = next("board_follow with after"); !slices.Equal(ev.Changes, []protocol.BoardChange{second}) {
		t.Errorf("the event after the second board_follow: %d changes, want the one after its cursor (4.4.9)", len(ev.Changes))
	}
	w.CloseStdin()
	limit := t.Limit(watchExitDeadline)
	if exit, exited := w.Wait(limit); !exited || exit != 0 {
		t.Errorf("message watch after stdin EOF with the board followed: exit %d (exited %v), want 0 within %s (4.4.9)", exit, exited, limit)
	}
}
