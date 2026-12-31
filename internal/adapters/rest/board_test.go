//go:build !windows

package rest

import (
	"encoding/json/v2"
	"net/http"
	"reflect"
	"slices"
	"strconv"
	"strings"
	"sync/atomic"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/adapters/rest/stub"
	"github.com/appshapes/brigade/internal/protocol"
)

// boardPathOf is the n-th change file of a work item.
func boardPathOf(n int) string {
	return "items/00000000000000aa/" + strconv.Itoa(1_000_000_000 + n)[1:] + "-1767225600000-00000001.json"
}

// pushDoc is a `board push` of the given contents, numbered from first.
func pushDoc(t *testing.T, first int, contents ...string) string {
	t.Helper()
	push := protocol.BoardPush{}
	for i, content := range contents {
		push.Changes = append(push.Changes, protocol.BoardChange{Path: boardPathOf(first + i), Content: content})
	}
	raw, err := json.Marshal(&push)
	if err != nil {
		t.Fatal(err)
	}
	return string(raw)
}

// boardEvent consumes a `board` event.
func (w *watching) boardEvent() *protocol.WatchBoard {
	w.t.Helper()
	raw, err := json.Marshal(w.expect(protocol.EventBoard))
	if err != nil {
		w.t.Fatal(err)
	}
	event := &protocol.WatchBoard{}
	if err := json.Unmarshal(raw, event); err != nil {
		w.t.Fatal(err)
	}
	if err := event.Validate(); err != nil {
		w.t.Fatalf("a board event that is none: %v (%s)", err, raw)
	}
	return event
}

// TestTheBoardsCommandsAreOneRequestEach: `board push` and `board changes`
// send the contract's body and print the server's answer; a change of 1 MiB
// that is twice as long as a JSON string goes there and back; an input that
// is none costs no request.
func TestTheBoardsCommandsAreOneRequestEach(t *testing.T) {
	t.Parallel()
	b := newBackend(t)
	p := newPair(t, b)
	teamRef := str(t, p.alice.ok("", "session", "list"), "team_ref")
	big := `"` + strings.Repeat(`\"`, (protocol.MaxBoardChangeBytes-2)/2) + `"`

	b.forget()
	got := p.alice.ok(pushDoc(t, 1, `{"v":1}`), "board", "push")
	if seen := b.seen(""); len(seen) != 1 || seen[0].Path != pathBoardPush || len(seen[0].Body) != 2 || seen[0].Body["team_ref"] != teamRef {
		t.Fatalf("board push made %d requests: %+v", len(seen), seen)
	}
	if accepted, _ := got["accepted"].([]any); len(accepted) != 1 || accepted[0] != boardPathOf(1) || len(got) != 4 {
		t.Fatalf("board push: %v", got)
	}
	p.alice.ok(pushDoc(t, 2, big), "board", "push")

	b.forget()
	got = p.bob.ok(`{"limit":1}`, "board", "changes")
	if seen := b.seen(""); len(seen) != 1 || seen[0].Path != pathBoardChanges || len(seen[0].Body) != 2 || seen[0].Body["limit"] != float64(1) {
		t.Fatalf("board changes made %d requests: %+v", len(seen), seen)
	}
	if got["more"] != true || got["reset"] != false {
		t.Fatalf("the first change of two: %v", got)
	}
	got = p.bob.ok(`{"after":"`+str(t, got, "cursor")+`"}`, "board", "changes")
	changes, _ := got["changes"].([]any)
	if len(changes) != 1 || got["more"] != false {
		t.Fatalf("the second: %d changes, more %v", len(changes), got["more"])
	}
	if change, _ := changes[0].(map[string]any); change["content"] != big {
		t.Fatal("the change of quotes came back as another")
	}

	b.forget()
	p.alice.fails(protocol.CodeInvalidInput, `{"changes":[]}`, "board", "push")
	p.alice.fails(protocol.CodeInvalidInput, `{"limit":501}`, "board", "changes")
	if seen := b.seen(""); len(seen) != 0 {
		t.Errorf("an input that is refused cost %d requests", len(seen))
	}
}

// TestThePeopleOfABoard: each of the four commands of 4.4.12 is one request
// of the contract's section 3e with the profile's team in its body, and
// prints the server's answer; an input that is none costs no request, and at
// a server without the section they fail with the reason the harness knows.
// The stand-in leaves the section out, so the answers here are canned; case
// C-58 runs against the server itself.
func TestThePeopleOfABoard(t *testing.T) {
	t.Parallel()
	const (
		id   = "0123456789abcdef"
		list = `"team_ref":"t","move_done":true,"people":[],"waiting":[]`
	)
	oneBoardRequestEach(t, protocol.ReasonServerLacksPeople, []boardRequest{
		{"people", pathBoardPeople, "", `{` + list + `}`, ""},
		{"confirm", pathBoardConfirm, `{"all":true,"move_done":true}`, `{` + list + `,"confirmed":[]}`, `{}`},
		{"join", pathBoardJoin, `{"into":"` + id + `","person_id":"fedcba9876543210"}`, `{"team_ref":"t","person_id":"` + id + `"}`, `{"into":"` + id + `","person_id":"x"}`},
		{"part", pathBoardPart, `{"principal_ref":"p"}`, `{"team_ref":"t","principal_ref":"p","person_id":"` + id + `"}`, `{}`},
		{"part", pathBoardPart, `{"person_id":"` + id + `"}`, `{"team_ref":"t","person_id":"` + id + `"}`, `{"principal_ref":"p","person_id":"` + id + `"}`},
	})
	oneBoardRequestEach(t, protocol.ReasonServerLacksOwners, []boardRequest{
		{"owner", pathBoardOwner, `{"person_id":"` + id + `","owner":true}`, `{"team_ref":"t","person_id":"` + id + `","name":"Dana","owner":true,"changed":true}`, `{"person_id":"` + id + `"}`},
		{"owner", pathBoardOwner, `{"principal_ref":"p","owner":false}`, `{"team_ref":"t","principal_ref":"p","name":"dana","owner":false,"changed":true}`, `{"owner":false}`},
	})
	oneBoardRequestEach(t, protocol.ReasonServerLacksDescribe, []boardRequest{
		{"describe", pathBoardDescribe, `{"person_id":"` + id + `","says":"The app"}`, `{"team_ref":"t","person_id":"` + id + `","says":"The app","changed":true}`, `{"person_id":"` + id + `"}`},
		{"describe", pathBoardDescribe, `{"says":""}`, `{"team_ref":"t","person_id":"` + id + `","says":"","changed":false}`, `{"says":"` + strings.Repeat("x", 81) + `"}`},
	})
	// A server can have the four and not this one, so its refusal says which.
	oneBoardRequestEach(t, protocol.ReasonServerLacksNames, []boardRequest{
		{"name", pathBoardName, `{"person_id":"` + id + `","name":"Dana"}`, `{"team_ref":"t","person_id":"` + id + `","name":"Dana","changed":true}`, `{"person_id":"x","name":"Dana"}`},
		{"name", pathBoardName, `{}`, `{"team_ref":"t","person_id":"` + id + `","name":"dana@example.com","changed":true}`, ""},
	})
}

// TestWhoOpensABoard: the same of the four commands of 4.4.13 and the
// contract's section 3f. A server that has the app and nobody to sign in
// with says so, and the commands give its reason on; an answer whose link is
// no address a browser may be sent to is no answer.
func TestWhoOpensABoard(t *testing.T) {
	t.Parallel()
	const (
		id   = "0123456789abcdef"
		link = `"link":"https://b.example/app/join#s","ends_at":"2026-12-24T09:05:00Z"`
	)
	oneBoardRequestEach(t, protocol.ReasonServerLacksApp, []boardRequest{
		{"open", pathBoardOpen, "", `{"team_ref":"t","app_url":"https://b.example/app/",` + link + `}`, ""},
		{"invite", pathBoardInvite, `{"name":"Dana Li"}`, `{"team_ref":"t","invitation_id":"9c41d07e","name":"Dana Li",` + link + `}`, `{"name":"Dana Li","person_id":"` + id + `"}`},
		{"invite", pathBoardInvite, `{"name":"Dana"}`, `{"team_ref":"t","invitation_id":"9c41d07e","name":"Dana",` + link + `,"waits":true}`, ""},
		{"withdraw", pathBoardWithdraw, `{"invitation_id":"9c41d07e"}`, `{"team_ref":"t","invitation_id":"9c41d07e","name":"Dana Li"}`, `{"invitation_id":"9C41D07E"}`},
		{"remove", pathBoardRemove, `{"person_id":"` + id + `"}`, `{"team_ref":"t","person_id":"` + id + `","name":"dana","changed":true,"installations":[]}`, `{}`},
	})

	b := newBackend(t)
	p := newPair(t, b)
	answer := func(status int, body string) {
		b.answerWith(func(r *seenRequest) *canned {
			if r.Path != pathBoardOpen {
				return nil
			}
			return &canned{status: status, body: body}
		})
	}
	answer(http.StatusConflict, `{"ok":false,"protocol_version":"`+protocol.ProtocolVersion+`","error":{"code":"conflict","message":"m","retryable":false,"details":{"reason":"app_not_set_up"}}}`)
	if got := p.alice.fails(protocol.CodeConfig, "", "board", "open"); details(t, got.stdout)["reason"] != protocol.ReasonAppNotSetUp {
		t.Errorf("board open where nobody can sign in: %s", got.stdout)
	}
	for _, address := range []string{"http://b.example/app/", "javascript:alert(1)", "https://b.example/ app/", "file:///etc/passwd"} {
		answer(http.StatusOK, `{"ok":true,"protocol_version":"`+protocol.ProtocolVersion+`","result":{"team_ref":"t","app_url":"`+address+`"}}`)
		p.alice.fails(protocol.CodeInternal, "", "board", "open")
	}
}

// A boardRequest is one command of the board, the request it is, and an
// input that is none.
type boardRequest struct{ verb, path, input, result, broken string }

// oneBoardRequestEach runs each command against the stand-in, which does
// not know its path and so is a server without the section, and against a
// canned answer.
func oneBoardRequestEach(t *testing.T, lacks string, requests []boardRequest) {
	t.Helper()
	b := newBackend(t)
	p := newPair(t, b)
	teamRef := str(t, p.alice.ok("", "session", "list"), "team_ref")
	for _, c := range requests {
		if c.broken != "" {
			b.forget()
			p.alice.fails(protocol.CodeInvalidInput, c.broken, "board", c.verb)
			if n := len(b.seen("")); n != 0 {
				t.Errorf("board %s: an input that is refused cost %d requests", c.verb, n)
			}
		}
		// The stand-in, which does not know the path.
		if got := p.alice.fails(protocol.CodeConfig, c.input, "board", c.verb); details(t, got.stdout)["reason"] != lacks {
			t.Errorf("board %s at a server without the section: %s", c.verb, got.stdout)
		}
		b.answerWith(func(r *seenRequest) *canned {
			if r.Path != c.path {
				return nil
			}
			return &canned{status: http.StatusOK, body: `{"ok":true,"protocol_version":"` + protocol.ProtocolVersion + `","result":` + c.result + `}`}
		})
		b.forget()
		got := p.alice.ok(c.input, "board", c.verb)
		var result, body map[string]any
		if err := json.Unmarshal([]byte(c.result), &result); err != nil {
			t.Fatal(err)
		}
		if !reflect.DeepEqual(got, result) {
			t.Errorf("board %s printed %v, want %v", c.verb, got, result)
		}
		if c.input != "" {
			if err := json.Unmarshal([]byte(c.input), &body); err != nil {
				t.Fatal(err)
			}
		} else {
			body = map[string]any{}
		}
		body["team_ref"] = teamRef
		if seen := b.seen(""); len(seen) != 1 || seen[0].Path != c.path || !reflect.DeepEqual(seen[0].Body, body) {
			t.Errorf("board %s made %d requests: %+v, want one with %v", c.verb, len(seen), seen, body)
		}
		b.answerWith(nil)
	}
}

// TestAServerWithoutBoards: at a server that leaves the contract's section
// 3d out, the two commands fail with `config` and the reason the harness
// knows, and a watch told to follow the board says that it does not and
// goes on with the messages. The registration names no board.exchange, which is why
// no harness asks.
func TestAServerWithoutBoards(t *testing.T) {
	t.Parallel()
	b := newBackendWith(t, stub.Options{Poll: 20 * time.Millisecond, WithoutBoard: true})
	p := newPair(t, b)
	for _, c := range []struct{ verb, input string }{{"push", pushDoc(t, 1, "{}")}, {"changes", "{}"}} {
		got := p.alice.fails(protocol.CodeConfig, c.input, "board", c.verb)
		if details(t, got.stdout)["reason"] != protocol.ReasonServerLacksBoard {
			t.Errorf("board %s: %s", c.verb, got.stdout)
		}
	}
	registered := p.alice.ok(registration("another"), "session", "register")
	if capabilities, _ := registered["server_capabilities"].([]any); slices.Contains(capabilities, any(protocol.CapabilityBoardExchange)) {
		t.Errorf("the registration says the server keeps boards: %v", capabilities)
	}

	w := p.alice.watch(fastTiming(), "--session", p.aliceSes)
	w.ready()
	w.command(`{"type":"board_follow"}`)
	if e := w.boardEvent(); len(e.Changes) != 0 || !e.More {
		t.Errorf("a server without boards: %+v", e)
	}
	sent := p.bob.send(p.bobSes, p.aliceSes, "still here")
	if got := w.message(); got != sent {
		t.Errorf("the watch emitted %s, want %s", got, sent)
	}
	w.quiet(150 * time.Millisecond)
	if n := len(b.seen(pathBoardChanges)); n != 2 {
		t.Errorf("the board was asked for %d times, want the command's and the watch's one", n)
	}
	for _, body := range receives(b, p.aliceSes) {
		if _, has := body["board_after"]; has {
			t.Errorf("a receive names the board: %v", body)
		}
	}
}

// TestWatchFollowsTheBoard: no request of a watch names the board until
// `board_follow`; then the long poll in flight is asked again with the
// board's cursor, a push comes as an event at once, and messages come as
// they did.
func TestWatchFollowsTheBoard(t *testing.T) {
	t.Parallel()
	b := newBackend(t)
	p := newPair(t, b)
	p.bob.ok(pushDoc(t, 1, `{"v":1}`), "board", "push")
	b.forget()
	tm := fastTiming()
	tm.wait = 30 * time.Second // a poll that nothing answers outlasts the test's patience
	w := p.alice.watch(tm, "--session", p.aliceSes)
	w.ready()
	eventually(t, "the first long poll", func() bool { return len(receives(b, p.aliceSes)) >= 2 })
	for _, body := range receives(b, p.aliceSes) {
		if _, has := body["board_after"]; has {
			t.Fatalf("a receive names the board before anyone asked: %v", body)
		}
	}

	w.command(`{"type":"board_follow"}`)
	first := w.boardEvent()
	if len(first.Changes) != 1 || first.Changes[0].Path != boardPathOf(1) || first.More || first.Reset || first.Cursor == "" {
		t.Fatalf("the board from its beginning: %+v", first)
	}
	eventually(t, "a long poll with the board's cursor", func() bool {
		all := receives(b, p.aliceSes)
		return all[len(all)-1]["board_after"] == first.Cursor
	})
	p.bob.ok(pushDoc(t, 2, `{"v":2}`), "board", "push")
	second := w.boardEvent()
	if len(second.Changes) != 1 || second.Changes[0].Content != `{"v":2}` {
		t.Fatalf("a push while following: %+v", second)
	}
	sent := p.bob.send(p.bobSes, p.aliceSes, "beside the board")
	if got := w.message(); got != sent {
		t.Fatalf("the watch emitted %s, want %s", got, sent)
	}

	// Followed again from an older cursor, it says again what came after;
	// from one the server does not know, everything, and says so.
	w.command(`{"type":"board_follow","after":"` + first.Cursor + `"}`)
	if again := w.boardEvent(); len(again.Changes) != 1 || again.Changes[0].Path != boardPathOf(2) || again.Cursor != second.Cursor {
		t.Fatalf("followed from the first cursor: %+v", again)
	}
	w.command(`{"type":"board_follow","after":"no-cursor-of-this-server"}`)
	if reset := w.boardEvent(); !reset.Reset || len(reset.Changes) != 2 {
		t.Fatalf("followed from an unknown cursor: %+v", reset)
	}
	w.quiet(150 * time.Millisecond)
	_ = w.stdin.Close()
	if code := w.exit(); code != 0 {
		t.Errorf("the watch exited %d, want 0", code)
	}
}

// TestWatchLeavesALongBoardToItsReader: changes that do not fit in an
// event's line come as none, with the cursor as it was and `more`; the watch
// then follows no longer until it is told from where.
func TestWatchLeavesALongBoardToItsReader(t *testing.T) {
	t.Parallel()
	b := newBackend(t)
	p := newPair(t, b)
	p.bob.ok(pushDoc(t, 1, `"`+strings.Repeat("x", protocol.MaxBoardEventBytes)+`"`), "board", "push")
	w := p.alice.watch(fastTiming(), "--session", p.aliceSes)
	w.ready()
	w.command(`{"type":"board_follow"}`)
	if e := w.boardEvent(); len(e.Changes) != 0 || !e.More || e.Cursor != "" {
		t.Fatalf("a board that does not fit: %d changes, more %v, cursor %q", len(e.Changes), e.More, e.Cursor)
	}
	p.bob.ok(pushDoc(t, 2, "{}"), "board", "push")
	w.quiet(200 * time.Millisecond)
	cursor := str(t, p.alice.ok("{}", "board", "changes"), "cursor")
	w.command(`{"type":"board_follow","after":"` + cursor + `"}`)
	w.quiet(200 * time.Millisecond)
	p.bob.ok(pushDoc(t, 3, "{}"), "board", "push")
	if e := w.boardEvent(); len(e.Changes) != 1 || e.Changes[0].Path != boardPathOf(3) || e.More {
		t.Fatalf("after the rest was read: %+v", e)
	}
}

// TestWatchABoardThatCannotBeReadHoldsUpNoMessage: while the board's
// request fails, messages come and nothing is reported; once it answers, the
// board comes.
func TestWatchABoardThatCannotBeReadHoldsUpNoMessage(t *testing.T) {
	t.Parallel()
	b := newBackend(t)
	p := newPair(t, b)
	var failing atomic.Bool
	failing.Store(true)
	b.answerWith(func(r *seenRequest) *canned {
		if r.Path != pathBoardChanges || !failing.Load() {
			return nil
		}
		return &canned{status: http.StatusBadGateway, body: "gateway"}
	})
	tm := fastTiming()
	tm.backoff = []time.Duration{50 * time.Millisecond, 400 * time.Millisecond}
	w := p.alice.watch(tm, "--session", p.aliceSes)
	w.ready()
	w.command(`{"type":"board_follow"}`)
	eventually(t, "the board's request", func() bool { return len(b.seen(pathBoardChanges)) >= 2 })
	for range 3 {
		sent := p.bob.send(p.bobSes, p.aliceSes, "during it")
		if got := w.message(); got != sent {
			t.Fatalf("the watch emitted %s, want %s", got, sent)
		}
	}
	eventually(t, "the board's next requests", func() bool { return len(b.seen(pathBoardChanges)) >= 4 })
	asked := len(b.seen(pathBoardChanges))
	failing.Store(false)
	p.bob.ok(pushDoc(t, 1, "{}"), "board", "push")
	e := w.boardEvent()
	if len(e.Changes) == 0 { // read before the push
		e = w.boardEvent()
	}
	if len(e.Changes) != 1 || e.Changes[0].Path != boardPathOf(1) {
		t.Fatalf("the board once it can be read: %+v", e)
	}
	if asked > 20 {
		t.Errorf("a board that cannot be read was asked for %d times", asked)
	}
}

// TestWatchABoardThatMovesWithoutAnythingNewIsPaced: a server that says the
// board moved at every receive, and has nothing after the cursor, does not
// make the watch ask without a pause.
func TestWatchABoardThatMovesWithoutAnythingNewIsPaced(t *testing.T) {
	t.Parallel()
	b := newBackend(t)
	p := newPair(t, b)
	b.answerWith(func(r *seenRequest) *canned {
		if r.Path != pathMessageReceive || r.Body["board_after"] == nil {
			return nil
		}
		return &canned{status: http.StatusOK, body: okEnvelope(`{"messages":[],"cursor":"c","board_moved":true}`)}
	})
	tm := fastTiming()
	tm.pace = 100 * time.Millisecond
	w := p.alice.watch(tm, "--session", p.aliceSes)
	w.ready()
	w.command(`{"type":"board_follow"}`)
	w.boardEvent()
	begun, before := time.Now(), len(b.seen(""))
	w.quiet(time.Second)
	if n := len(b.seen("")) - before; time.Since(begun) < 2*time.Second && n > 30 {
		t.Errorf("%d requests in a second, with nothing new in any", n)
	}
}

// TestWatchABoardThatHangsHoldsUpNoMessage: a message is emitted while a
// request for the board that nobody answers still runs, and not only once
// that request is given up.
func TestWatchABoardThatHangsHoldsUpNoMessage(t *testing.T) {
	t.Parallel()
	b := newBackend(t)
	p := newPair(t, b)
	release := make(chan struct{})
	t.Cleanup(func() { close(release) })
	var gone atomic.Bool
	b.answerWith(func(r *seenRequest) *canned {
		if r.Path != pathBoardChanges {
			return nil
		}
		select {
		case <-r.Gone:
			gone.Store(true)
		case <-release:
		}
		return &canned{status: http.StatusBadGateway, body: "gateway"}
	})
	tm := defaultTiming()
	if tm.beside > 2*time.Second {
		t.Errorf("a message waits %s for the board's answer", tm.beside)
	}
	w := p.alice.watch(tm, "--session", p.aliceSes)
	w.ready()
	w.command(`{"type":"board_follow"}`)
	eventually(t, "the board's request", func() bool { return len(b.seen(pathBoardChanges)) == 1 })
	for nth := range 3 {
		sent := p.bob.send(p.bobSes, p.aliceSes, "during it")
		if got := w.message(); got != sent {
			t.Fatalf("the watch emitted %s, want %s", got, sent)
		}
		if nth == 0 && gone.Load() {
			t.Error("the first message waited until the request for the board was given up")
		}
	}
}

// TestWatchAFollowingThatEndsSaysSo: an answer that asking again cannot
// help ends the following with a `board` event that leaves the rest to its
// reader; told where to go on, the watch follows again.
func TestWatchAFollowingThatEndsSaysSo(t *testing.T) {
	t.Parallel()
	b := newBackend(t)
	p := newPair(t, b)
	var failed atomic.Bool
	b.answerWith(func(r *seenRequest) *canned {
		if r.Path != pathBoardChanges || failed.Swap(true) {
			return nil
		}
		return &canned{status: http.StatusRequestTimeout, body: "<html>a proxy's page</html>"}
	})
	w := p.alice.watch(fastTiming(), "--session", p.aliceSes)
	w.ready()
	w.command(`{"type":"board_follow"}`)
	if e := w.boardEvent(); len(e.Changes) != 0 || !e.More || e.Cursor != "" {
		t.Fatalf("a following that ended: %+v", e)
	}
	p.bob.ok(pushDoc(t, 1, "{}"), "board", "push")
	w.quiet(150 * time.Millisecond)
	w.command(`{"type":"board_follow"}`)
	if e := w.boardEvent(); len(e.Changes) != 1 || e.More {
		t.Fatalf("followed again: %+v", e)
	}
}

// TestWatchAfterAnEventWithMoreSaysNothing: an event that carries changes and
// says there is more ends the following too, until its reader says from
// where to go on.
func TestWatchAfterAnEventWithMoreSaysNothing(t *testing.T) {
	t.Parallel()
	b := newBackend(t)
	p := newPair(t, b)
	p.bob.ok(pushDoc(t, 1, "{}"), "board", "push")
	cursor := str(t, p.alice.ok("{}", "board", "changes"), "cursor")
	var asked atomic.Bool
	b.answerWith(func(r *seenRequest) *canned {
		if r.Path != pathBoardChanges || asked.Swap(true) {
			return nil
		}
		return &canned{status: http.StatusOK, body: okEnvelope(`{"changes":[{"path":"` + boardPathOf(1) + `","content":"{}"}],"cursor":"` + cursor + `","more":true}`)}
	})
	w := p.alice.watch(fastTiming(), "--session", p.aliceSes)
	w.ready()
	w.command(`{"type":"board_follow"}`)
	if e := w.boardEvent(); len(e.Changes) != 1 || !e.More || e.Cursor != cursor {
		t.Fatalf("a part of the board: %+v", e)
	}
	p.bob.ok(pushDoc(t, 2, "{}"), "board", "push")
	w.quiet(200 * time.Millisecond)
	w.command(`{"type":"board_follow","after":"` + cursor + `"}`)
	if e := w.boardEvent(); len(e.Changes) != 1 || e.Changes[0].Path != boardPathOf(2) || e.More {
		t.Fatalf("followed from there: %+v", e)
	}
}

// TestWatchAFollowingThatEndsAtOnceIsPaced: a server that fails for good at
// once, with a reader that has the board followed again at once, is not
// asked without a pause.
func TestWatchAFollowingThatEndsAtOnceIsPaced(t *testing.T) {
	t.Parallel()
	b := newBackend(t)
	p := newPair(t, b)
	b.answerWith(func(r *seenRequest) *canned {
		if r.Path != pathBoardChanges {
			return nil
		}
		return &canned{status: http.StatusRequestTimeout, body: "<html>a proxy's page</html>"}
	})
	tm := fastTiming()
	tm.pace = 200 * time.Millisecond
	w := p.alice.watch(tm, "--session", p.aliceSes)
	w.ready()
	begun := time.Now()
	for range 6 {
		w.command(`{"type":"board_follow"}`)
		if e := w.boardEvent(); !e.More {
			t.Fatalf("a following that ended: %+v", e)
		}
	}
	// Five pauses lie between six requests, however fast the machine is.
	if took := time.Since(begun); took < 5*tm.pace {
		t.Errorf("six requests in %s", took)
	}
}

// TestWatchAServerThatNeverKnowsItsCursorIsPaced: two servers behind one
// name answer each other's cursors with a reset, for as long as they are.
func TestWatchAServerThatNeverKnowsItsCursorIsPaced(t *testing.T) {
	t.Parallel()
	for name, changes := range map[string]string{
		"nothing on it": `[]`, "a change on it": `[{"path":"` + boardPathOf(1) + `","content":"{}"}]`,
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			b := newBackend(t)
			p := newPair(t, b)
			b.answerWith(func(r *seenRequest) *canned {
				switch {
				case r.Path == pathBoardChanges:
					return &canned{status: http.StatusOK, body: okEnvelope(`{"changes":` + changes + `,"cursor":"x","more":false,"reset":true}`)}
				case r.Path == pathMessageReceive && r.Body["board_after"] != nil:
					return &canned{status: http.StatusOK, body: okEnvelope(`{"messages":[],"cursor":"c","board_moved":true}`)}
				}
				return nil
			})
			tm := fastTiming()
			tm.pace = 200 * time.Millisecond
			w := p.alice.watch(tm, "--session", p.aliceSes)
			w.ready()
			begun, before := time.Now(), len(b.seen(""))
			w.command(`{"type":"board_follow","after":"y"}`)
			events := 0
			for time.Since(begun) < time.Second {
				w.boardEvent()
				events++
			}
			// Each 200 ms has one of the board's requests and at most two receives.
			if n := len(b.seen("")) - before; time.Since(begun) < 2*time.Second && (events > 12 || n > 40) {
				t.Errorf("%d events and %d requests in a second", events, n)
			}
		})
	}
}
