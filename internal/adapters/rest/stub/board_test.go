//go:build !windows

package stub

import (
	"bytes"
	"encoding/json/v2"
	"fmt"
	"io"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"reflect"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/protocol"
	"github.com/appshapes/brigade/internal/testutil"
)

// serverVar names a built brigade-server to hold to the contract's section
// 3d beside the stand-in; `make server-test` sets it.
const serverVar = "BRIGADE_E2E_SERVER"

// A caller asks one server, the stand-in or the real one.
type caller struct {
	t   *testing.T
	url string
}

type envelope struct {
	OK     bool           `json:"ok"`
	Result map[string]any `json:"result"`
	Error  struct {
		Code    string         `json:"code"`
		Details map[string]any `json:"details"`
	} `json:"error"`
}

func (c caller) ask(credential, path string, body any) envelope {
	c.t.Helper()
	raw, err := json.Marshal(body)
	if err != nil {
		c.t.Fatal(err)
	}
	req, err := http.NewRequestWithContext(c.t.Context(), http.MethodPost, c.url+path, bytes.NewReader(raw))
	if err != nil {
		c.t.Fatal(err)
	}
	req.Header.Set("Content-Type", "application/json")
	if credential != "" {
		req.Header.Set("Authorization", "Bearer "+credential)
	}
	res, err := (&http.Client{Timeout: 2 * hangCatcher}).Do(req)
	if err != nil {
		c.t.Fatalf("%s: %v", path, err)
	}
	defer func() { _ = res.Body.Close() }()
	text, err := io.ReadAll(res.Body)
	if err != nil {
		c.t.Fatalf("%s: %v", path, err)
	}
	var env envelope
	if err := json.Unmarshal(text, &env); err != nil {
		c.t.Fatalf("%s: %v: %.200s", path, err, text)
	}
	return env
}

func (c caller) ok(credential, path string, body any) map[string]any {
	c.t.Helper()
	env := c.ask(credential, path, body)
	if !env.OK {
		c.t.Fatalf("%s: %+v", path, env.Error)
	}
	return env.Result
}

type object = map[string]any

func file(directory string, n int, content string) change {
	return change{Path: fmt.Sprintf("%s/%09d-1767225600000-0000000a.json", directory, n), Content: content}
}

func paths(changes ...change) []any {
	out := []any{}
	for _, one := range changes {
		out = append(out, one.Path)
	}
	return out
}

// as reads a list of changes out of an answer.
func as(t *testing.T, list any) []change {
	t.Helper()
	raw, err := json.Marshal(list)
	if err != nil {
		t.Fatal(err)
	}
	var out []change
	if err := json.Unmarshal(raw, &out); err != nil {
		t.Fatal(err)
	}
	return out
}

// startServer starts the server binary at bin on a directory of its own.
func startServer(t *testing.T, bin string) string {
	t.Helper()
	dir := t.TempDir()
	address := filepath.Join(dir, "address")
	cmd := exec.CommandContext(t.Context(), bin, //nolint:gosec // G204: the server binary the caller named; no shell is involved
		"--data", filepath.Join(dir, "data"), "--listen", "127.0.0.1:0", "--log", "file", "--address-file", address)
	if err := cmd.Start(); err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = cmd.Process.Kill(); _ = cmd.Wait() })
	var url string
	testutil.Eventually(t, hangCatcher, 20*time.Millisecond, func() bool {
		text, err := os.ReadFile(address) //nolint:gosec // G304: a file of the test's own directory
		url = strings.TrimSpace(string(text))
		return err == nil && url != ""
	})
	return url
}

// TestTheBoardsRequests holds the contract's section 3d on the stand-in,
// and on the real server where one is named: one list of checks, so that
// the two cannot come apart.
func TestTheBoardsRequests(t *testing.T) {
	t.Run("the stand-in", func(t *testing.T) { boardsRequests(t, newHarness(t, Options{}).srv.URL) })
	t.Run("the server", func(t *testing.T) {
		bin := os.Getenv(serverVar)
		if bin == "" {
			t.Skip("no server is named: make server-test runs this")
		}
		boardsRequests(t, startServer(t, bin))
	})
}

func boardsRequests(t *testing.T, url string) {
	t.Helper()
	c := caller{t: t, url: url}
	team := func() (credential, ref, secret string) {
		made := c.ok("", "/v1/team/create", object{"team_name": "ops", "human_label": "alice"})
		return made["credential"].(string), made["team_ref"].(string), made["join_secret"].(string)
	}
	alice, ref, secret := team()
	stranger, _, _ := team()
	bob := c.ok("", "/v1/team/join", object{"join_secret": secret, "human_label": "bob"})["credential"].(string)
	push := func(credential string, changes ...change) object {
		t.Helper()
		return c.ok(credential, "/v1/board/push", object{"team_ref": ref, "changes": changes})
	}
	read := func(credential string, more object) object {
		t.Helper()
		body := object{"team_ref": ref}
		for name, value := range more {
			body[name] = value
		}
		return c.ok(credential, "/v1/board/changes", body)
	}
	wants := func(what string, got, want any) {
		t.Helper()
		if !reflect.DeepEqual(got, want) {
			t.Errorf("%s: %.400v, want %.400v", what, got, want)
		}
	}

	// Both places say that the server keeps boards.
	registered := c.ok(alice, "/v1/session/register", object{"team_ref": ref, "harness": "test", "harness_version": "1",
		"session_name": "a", "activity": "busy", "inbound": "accept"})
	for _, listed := range []any{c.ok("", "/v1/info", object{})["capabilities"], registered["server_capabilities"]} {
		if !strings.Contains(fmt.Sprint(listed), "board.exchange") {
			t.Errorf("the capabilities are %v, without board.exchange", listed)
		}
	}
	session := registered["session_id"].(string)

	// Each wait below is for the 30 s a request may have. One that ends long before was ended by what it waited for.
	early := func(what string, from time.Time) {
		t.Helper()
		if took := time.Since(from); took > 20*time.Second {
			t.Errorf("%s was answered after %v, at the end of its wait", what, took)
		}
	}
	// A cursor the server does not know ends a wait on a board that holds nothing.
	from := time.Now()
	wants("a foreign cursor's reset on an empty board", read(alice, object{"after": "no-cursor", "wait_seconds": 30})["reset"], true)
	early("a foreign cursor", from)

	// A board that holds nothing.
	none := read(alice, nil)
	wants("the changes of an empty board", none["changes"], []any{})
	wants("more", none["more"], false)
	wants("reset", none["reset"], false)
	beginning := none["cursor"].(string)
	// given is a list of changes without the files the server itself writes, who the people are (section 3e).
	given := func(list any) []change {
		t.Helper()
		return slices.DeleteFunc(as(t, list), func(c change) bool { return strings.HasPrefix(c.Path, "people/") })
	}
	wants("an after that says nothing", read(bob, object{"after": ""})["reset"], false)
	wants("the beginning, asked for again", read(bob, object{"after": beginning})["reset"], false)

	// A server that knows the people makes them with the first push. The pages below begin after it.
	zeroth := file("lists", 0, "{}")
	wants("the first change", push(alice, zeroth)["accepted"], paths(zeroth))
	start := read(alice, nil)["cursor"]

	// A push, and each thing it can come to.
	first, second := file("items/00000000000000aa", 1, `{"schema":1}`), file("lists", 1, " {\"schema\": 99,\n\t\"é\": [\"\\u0001\", null]} ")
	pushed := push(alice, first, second)
	wants("accepted", pushed["accepted"], paths(first, second))
	wants("known", pushed["known"], []any{})
	wants("differs", pushed["differs"], []any{})
	wants("refused", pushed["refused"], []any{})
	other := file("lists", 1, `{"schema":2}`)
	broken := file("lists", 3, `{"schema":1,"ti`)
	outside := change{Path: "../lists/000000001-1767225600000-0000000a.json", Content: "{}"}
	long := file("lists", 4, `"`+strings.Repeat("x", maxChangeBytes)+`"`)
	third := file("roadmap/x-1", 2, "7")
	pushed = push(bob, first, other, broken, outside, third)
	wants("accepted", pushed["accepted"], paths(third))
	wants("known", pushed["known"], paths(first))
	wants("differs", as(t, pushed["differs"]), []change{second})
	wants("refused", pushed["refused"], []any{
		object{"path": broken.Path, "reason": "not_json"}, object{"path": outside.Path, "reason": "path"},
	})
	wants("a change that is too long", push(bob, long)["refused"], []any{object{"path": long.Path, "reason": "too_long"}})
	for _, content := range []string{"", "\x00\x00\x00", "{}{}", "{} x"} {
		if n := len(push(bob, file("lists", 5, content))["refused"].([]any)); n != 1 {
			t.Errorf("the content %q is not refused", content)
		}
	}
	twice := file("lists", 6, "1")
	pushed = push(bob, twice, file("lists", 6, "2"), twice)
	wants("the first of two contents in one push", pushed["accepted"], paths(twice))
	wants("the second", as(t, pushed["differs"]), []change{twice})

	// What was pushed comes back as it went in, in the order it came.
	board := []change{first, second, third, twice}
	whole := read(bob, nil)
	wants("the board", given(whole["changes"]), append([]change{zeroth}, board...))
	end := whole["cursor"].(string)
	page := read(bob, object{"after": start, "limit": 3})
	wants("a page", as(t, page["changes"]), board[:3])
	wants("a page's more", page["more"], true)
	page = read(bob, object{"after": page["cursor"], "limit": 3})
	wants("the last page", as(t, page["changes"]), board[3:])
	wants("the last page's more", page["more"], false)
	wants("the last page's cursor", page["cursor"], end)
	wants("nothing new", read(bob, object{"after": end})["changes"], []any{})
	for _, foreign := range []string{"no-cursor", end + "0", end[:len(end)-1]} {
		again := read(bob, object{"after": foreign})
		wants("a foreign cursor's reset", again["reset"], true)
		wants("a foreign cursor's changes", given(again["changes"]), append([]change{zeroth}, board...))
	}

	// A receive says when the board has moved, and does not wait then.
	receive := func(more object) object {
		t.Helper()
		body := object{"session_id": session}
		for name, value := range more {
			body[name] = value
		}
		return c.ok(alice, "/v1/message/receive", body)
	}
	if _, says := receive(nil)["board_moved"]; says {
		t.Error("a receive that did not ask of the board is told of it")
	}
	wants("a board that has not moved", receive(object{"board_after": end})["board_moved"], false)
	from = time.Now()
	for _, behind := range []string{beginning, "no-cursor", ""} {
		wants("a board that has moved", receive(object{"board_after": behind, "wait_seconds": 30})["board_moved"], true)
	}
	early("a receive of a board that has moved", from)
	// With nothing new, a read is held for as long as it asked.
	from = time.Now()
	wants("nothing to wait for", read(bob, object{"after": end, "wait_seconds": 2})["changes"], []any{})
	if took := time.Since(from); took < time.Second {
		t.Errorf("a read that waits 2 s was answered after %v", took)
	}
	// Both kinds of wait end with a push. The second is for the two requests to be held by then; where they are not, the
	// test holds less and does not fail.
	from = time.Now()
	moved, news := make(chan object, 1), make(chan object, 1)
	go func() { moved <- receive(object{"board_after": end, "wait_seconds": 30}) }()
	go func() { news <- read(bob, object{"after": end, "wait_seconds": 30}) }()
	time.Sleep(time.Second)
	fourth := file("lists", 7, "{}")
	push(alice, fourth)
	wants("a receive that waited", (<-moved)["board_moved"], true)
	wants("a read that waited", as(t, (<-news)["changes"]), []change{fourth})
	early("a wait that a push ends", from)

	// Who is answered, and what is refused.
	for _, path := range []string{"/v1/board/push", "/v1/board/changes"} {
		body := object{"team_ref": ref, "changes": []change{first}}
		wants("no credential", c.ask("", path, body).Error.Code, "unauthenticated")
		wants("another team's member", c.ask(stranger, path, body).Error.Code, "unauthorized")
		wants("no team", c.ask(alice, path, object{}).Error.Details["field"], "team_ref")
	}
	many := make([]change, maxBoardChanges+1)
	for n := range many {
		many[n] = file("many", n, "{}")
	}
	half := `"` + strings.Repeat("x", maxChangeBytes/2) + `"`
	for what, changes := range map[string]any{"none": []change{}, "too many": many, "too much": []change{file("lists", 8, half), file("lists", 9, half)}} {
		env := c.ask(alice, "/v1/board/push", object{"team_ref": ref, "changes": changes})
		if env.Error.Code != "invalid_input" || env.Error.Details["field"] != "changes" {
			t.Errorf("%s: %+v, want changes to be refused", what, env)
		}
	}
	for _, bad := range []object{{"limit": 0}, {"limit": 501}, {"wait_seconds": 31}} {
		bad["team_ref"] = ref
		wants("a bound", c.ask(alice, "/v1/board/changes", bad).Error.Code, "invalid_input")
	}

	// The longest change there is, of the characters JSON writes longest: its
	// push is over 6 MiB. It comes back whole and alone.
	longest := file("lists", 10, `"`+strings.Repeat("\x7f", maxChangeBytes-2-6)+`\u0001"`)
	quotes := file("lists", 11, "["+strings.Repeat(`"",`, (maxChangeBytes-4)/3)+`""]`)
	last := read(alice, object{"after": beginning, "limit": 500})["cursor"]
	push(alice, longest)
	push(alice, quotes)
	page = read(alice, object{"after": last})
	if got := as(t, page["changes"]); len(got) != 1 || got[0] != longest || page["more"] != true {
		t.Errorf("%d changes, more %v: want the longest one alone", len(got), page["more"])
	}
	if got := as(t, read(alice, object{"after": page["cursor"]})["changes"]); len(got) != 1 || got[0] != quotes {
		t.Error("the change of quotes did not come back as it went in")
	}
	// An answer has no room for both, so one is in no list, and pushing the
	// rest again comes to an end.
	left, rounds := []change{file("lists", 10, "0"), file("lists", 11, "0")}, 0
	for ; len(left) > 0; rounds++ {
		differs := as(t, push(bob, left...)["differs"])
		if len(differs) != 1 || differs[0].Path != left[0].Path {
			t.Fatalf("%d differ, want the first one of %d", len(differs), len(left))
		}
		left = left[1:]
	}
	wants("the rounds", rounds, 2)
	if env := c.ask(alice, "/v1/board/push", object{"team_ref": ref, "pad": strings.Repeat("x", maxPushBytes)}); env.Error.Details["reason"] != "too_long" {
		t.Errorf("a body over 8 MiB: %+v", env)
	}
	if env := c.ask(alice, "/v1/board/changes", object{"team_ref": ref, "pad": strings.Repeat("x", maxBodyBytes)}); env.Error.Details["reason"] != "too_long" {
		t.Errorf("a body over 1 MiB on another path: %+v", env)
	}

	// A member that left is answered no more, whatever it was waiting for.
	c.ok(bob, "/v1/team/leave", object{"team_ref": ref})
	wants("a member that left", c.ask(bob, "/v1/board/changes", object{"team_ref": ref}).Error.Code, "unauthorized")
}

// TestOnlyTheServerSaysThatAFileIsGoneForGood: a pushed change that says so of
// a file that is here is refused, and the rest of the push is taken. Of one
// that is not here it is taken: another server said it, before a move.
func TestOnlyTheServerSaysThatAFileIsGoneForGood(t *testing.T) {
	t.Parallel()
	c := caller{t: t, url: newHarness(t, Options{}).srv.URL}
	made := c.ok("", "/v1/team/create", object{"team_name": "ops", "human_label": "alice"})
	alice, ref := made["credential"].(string), made["team_ref"]
	here := c.ok(alice, "/v1/file/push", object{"team_ref": ref, "upload": "6f1d2c3b-4a59-4687-9786-aaaaaaaaaaaa",
		"size": 2, "print": printOf([]byte("hi")), "at": 0, "bytes": "aGk="})["file"].(map[string]any)["id"].(string)
	marks := func(n int, id string) change {
		return file("items/00000000000000a1", n, `{"files":[{"id":"`+id+`","gone":true,"for_good":true}]}`)
	}
	removes := file("items/00000000000000a1", 2, `{"files":[{"id":"`+here+`","gone":true}]}`)
	first, other := marks(1, here), marks(3, "00000000000000bb")
	got := c.ok(alice, "/v1/board/push", object{"team_ref": ref, "changes": []change{first, removes, other}})
	if want := paths(removes, other); !reflect.DeepEqual(got["accepted"], want) {
		t.Errorf("accepted %v, want %v", got["accepted"], want)
	}
	if want := []any{map[string]any{"path": first.Path, "reason": protocol.BoardRefusedNotYours}}; !reflect.DeepEqual(got["refused"], want) {
		t.Errorf("refused %v, want %v", got["refused"], want)
	}
}

// TestAServerWithoutBoards holds what a server that leaves section 3d out
// is: the paths are unknown, no capability is listed, and board_after is a
// member it does not know.
func TestAServerWithoutBoards(t *testing.T) {
	c := caller{t: t, url: newHarness(t, Options{WithoutBoard: true}).srv.URL}
	made := c.ok("", "/v1/team/create", object{"team_name": "ops"})
	credential, ref := made["credential"].(string), made["team_ref"]
	registered := c.ok(credential, "/v1/session/register", object{"team_ref": ref, "harness": "test", "harness_version": "1",
		"session_name": "a", "activity": "busy", "inbound": "accept"})
	for _, listed := range []any{c.ok("", "/v1/info", object{})["capabilities"], registered["server_capabilities"]} {
		if strings.Contains(fmt.Sprint(listed), "board") {
			t.Errorf("the capabilities are %v", listed)
		}
	}
	for _, path := range []string{"/v1/board/push", "/v1/board/changes"} {
		if code := c.ask(credential, path, object{"team_ref": ref}).Error.Code; code != "not_found" {
			t.Errorf("%s: %q, want not_found", path, code)
		}
	}
	got := c.ok(credential, "/v1/message/receive", object{"session_id": registered["session_id"], "board_after": "x"})
	if _, says := got["board_moved"]; says {
		t.Errorf("a receive is told of a board: %v", got)
	}
}
