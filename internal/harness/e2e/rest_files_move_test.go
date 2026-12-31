//go:build !windows

package e2e

import (
	"bytes"
	"crypto/rand"
	"encoding/json"
	"net/http"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"sync/atomic"
	"testing"

	"github.com/appshapes/brigade/internal/protocol"
	"github.com/appshapes/brigade/internal/testutil"
	"github.com/appshapes/brigade/internal/testutil/fakesock"
)

// TestAMovedTeamsFilesComeWithIt is work item 787: a team with files on its
// work items moves from one server to another. The copy breaks off in the
// middle, the same command goes on with what is left, and then a member who
// followed opens every file on the new server.
func TestAMovedTeamsFilesComeWithIt(t *testing.T) {
	t.Parallel()
	bin := os.Getenv(serverBinVar)
	start := func() restBackend { return startRestBackend(t) }
	var provider string
	var code func(address, account string) string
	if bin != "" {
		needsServer(t, "0.77.0")
		p, c := startProvider(t)
		provider, code = p, c
		start = func() restBackend { return startServerWithApp(t, bin, provider, "a-secret") }
	}
	old, next := start(), start()
	b := newBoardTeam(t, old, map[string]any{"board": true}, false)
	// turnOn has the owner turn files on at the server her checkout is on,
	// in the browser, which goes past the front.
	turnOn := func(at restBackend) {
		t.Helper()
		if bin == "" {
			return
		}
		open := b.runIn(b.checkout, b.terminalEnv(b.configDir), "", "board", "open", "--no-open", "--json")
		if open.exit != 0 {
			t.Fatalf("board open: exit %d\n%s\n%s", open.exit, open.stdout, open.stderr)
		}
		owner := newAppBrowser(t, at.url, code)
		if why := owner.signIn("alice", jsonResult[struct {
			Link string `json:"link"`
		}](t, open.stdout).Link, true); why != "" {
			t.Fatalf("alice was not signed in: %s", why)
		}
		var on struct{}
		if why := owner.ask("trial", map[string]any{"team_ref": b.teamRef, "name": "files", "is": "everybody"}, &on); why != "" {
			t.Fatalf("files were not turned on: %s", why)
		}
	}
	b.startAlice()
	b.startBob()
	b.workItem(b.alice, "The page\n", "add")
	b.settled(b.alice)
	turnOn(old)

	large := make([]byte, 1_200_000)
	if _, err := rand.Read(large); err != nil {
		t.Fatal(err)
	}
	contents := map[string][]byte{"plan.md": []byte("The plan.\n"), "picture.bin": large, "last.txt": []byte("The last.\n")}
	for name, content := range contents {
		if err := os.WriteFile(filepath.Join(b.checkout, name), content, 0o600); err != nil {
			t.Fatal(err)
		}
		b.changes(b.alice, "", "file", "add", "1", filepath.Join(b.checkout, name))
	}
	if err := os.WriteFile(filepath.Join(b.checkout, "gone.txt"), []byte("not any more\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	b.changes(b.alice, "", "file", "add", "1", filepath.Join(b.checkout, "gone.txt"))
	b.changes(b.alice, "", "file", "remove", "1", "gone.txt")
	b.settled(b.alice)
	for _, s := range []session{b.alice, b.bob} {
		b.restHook(s, "session-end", s.hookDoc("SessionEnd", map[string]any{"reason": "exit"}))
	}

	// The new server takes one file and then fails, until it is mended.
	var broken atomic.Bool
	broken.Store(true)
	var mu sync.Mutex
	taken := ""
	_, to := startFront(t, next, func(req *http.Request, body []byte) (int, string) {
		if req.URL.Path != "/v1/file/push" || !broken.Load() {
			return 0, ""
		}
		var piece struct {
			FileID string `json:"file_id"`
		}
		if err := json.Unmarshal(body, &piece); err != nil {
			t.Errorf("a piece of a file that is no JSON: %v", err)
		}
		mu.Lock()
		defer mu.Unlock()
		if taken == "" {
			taken = piece.FileID
		}
		if piece.FileID != taken {
			return http.StatusServiceUnavailable, unreachable
		}
		return 0, ""
	}, nil)

	m := newMovingTeam(t, b.rig, b.restAdapterAs(b.configDir))
	move := func() result {
		t.Helper()
		res := m.move(m.terminal, "y\n", moveArgs(to, b.secretFile)...)
		if res.exit != 0 {
			t.Fatalf("team move: exit %d\nstdout: %s\nstderr: %s", res.exit, res.stdout, res.stderr)
		}
		t.Logf("%s%s", res.stderr, res.stdout)
		return res
	}
	res := move()
	const removed = "1 file that was removed from its work item in the last 30 days stays on "
	if !strings.Contains(res.stderr, "The 3 files on its work items are then copied to "+hostOf(to)) || !strings.Contains(res.stderr, removed) || !strings.Contains(res.stdout, removed) {
		t.Errorf("the question or the lines say nothing of the files:\n%s\n%s", res.stderr, res.stdout)
	}
	m.movedFile(to)
	if bin != "" {
		if !strings.Contains(res.stdout, "3 files are still on "+m.oldHost+": files are in trial on "+hostOf(to)) {
			t.Errorf("a server on which files are not on: %s", res.stdout)
		}
		turnOn(next)
		res = move()
	}
	if !strings.Contains(res.stdout, "copied 1 file, ") || !strings.Contains(res.stdout, "2 files are still on "+m.oldHost+". At "+hostOf(to)+": ") || !strings.Contains(res.stdout, "run the same command again") {
		t.Errorf("a copy that broke off: %s", res.stdout)
	}
	bob := b.newSession("bob", bobName, "", fakesock.New(t).Path(), "cc-messaging-secret-MUST-NOT-LEAK-"+testutil.RunID())
	b.ownStateHome(&bob)
	m.start(bob)
	b.liveWatcher(bob)
	// A work item shows as soon as it is there, and what was done to it
	// since may still be on its way.
	b.arrives(bob)
	b.settled(bob)
	get := func(name string) result {
		return b.runIn(b.checkout, b.restEnv(bob), "", "work-item", "file", "get", "1", name)
	}
	late, said := 0, map[string]string{}
	for name := range contents {
		got := get(name)
		said[name] = got.stdout + got.stderr
		if strings.Contains(said[name], "this server does not have that file, or does not have it yet") {
			late++
		}
	}
	if late != 2 {
		t.Errorf("%d files are said not to be there yet, want 2: %q", late, said)
	}
	broken.Store(false)
	if res = move(); !strings.Contains(res.stdout, "copied 2 files, ") || strings.Contains(res.stdout, "still on "+m.oldHost) {
		t.Errorf("the same command run again: %s", res.stdout)
	}
	if res = move(); !strings.Contains(res.stdout, "every file on the team's work items is on "+hostOf(to)) {
		t.Errorf("run once more: %s", res.stdout)
	}
	if left, err := filepath.Glob(filepath.Join(b.stateDirOf(b.alice), "files", "moving-*")); err != nil || len(left) != 0 {
		t.Errorf("the copies on their way are still there: %v %v", left, err)
	}

	for name, content := range contents {
		got := get(name)
		path, _, _ := strings.Cut(got.stdout, "\n")
		if came, err := os.ReadFile(path); got.exit != 0 || err != nil || !bytes.Equal(came, content) {
			t.Errorf("%s on the new server: exit %d, %d bytes, %v\n%s\n%s", name, got.exit, len(came), err, got.stdout, got.stderr)
		}
	}
}

// TestWhatAMoveReadsOfTheServerItLeaves: the same command run again after a
// move reads the board of the server that the team left, and gives it nothing
// that was written since. When that server does not answer for its board or
// its files, the command says so, and never that every file is there.
func TestWhatAMoveReadsOfTheServerItLeaves(t *testing.T) {
	t.Parallel()
	if os.Getenv(serverBinVar) != "" {
		t.Skip("the built server is TestAMovedTeamsFilesComeWithIt's")
	}
	var filesOff, boardDown, leaked atomic.Bool
	_, old := startFront(t, startRestBackend(t), func(req *http.Request, body []byte) (int, string) {
		switch {
		case req.URL.Path == "/v1/board/push" && bytes.Contains(body, []byte("Said after the move")):
			leaked.Store(true)
		case req.URL.Path == "/v1/file/read" && filesOff.Load():
			return http.StatusConflict, `{"ok":false,"protocol_version":"` + protocol.ProtocolVersion + `","error":{"code":"conflict","message":"files are not on","retryable":false,"details":{"reason":"files_not_on"}}}`
		case req.URL.Path == "/v1/board/changes" && boardDown.Load():
			return http.StatusServiceUnavailable, unreachable
		}
		return 0, ""
	}, nil)
	next := startRestBackend(t)
	b := newBoardTeam(t, old, map[string]any{"board": true}, false)
	b.startAlice()
	b.startBob()
	b.workItem(b.alice, "The page\n", "add")
	b.settled(b.alice)
	add := func(s session, name string) {
		t.Helper()
		path := filepath.Join(b.checkout, name)
		if err := os.WriteFile(path, []byte(name), 0o600); err != nil {
			t.Fatal(err)
		}
		b.changes(s, "", "file", "add", "1", path)
	}
	add(b.alice, "plan.md")
	b.settled(b.alice)
	b.restHook(b.alice, "session-end", b.alice.hookDoc("SessionEnd", map[string]any{"reason": "exit"}))

	m := newMovingTeam(t, b.rig, b.restAdapterAs(b.configDir))
	every := "every file on the team's work items is on " + hostOf(next)
	move := func(says string, isEvery bool) {
		t.Helper()
		res := m.move(m.terminal, "y\n", moveArgs(next, b.secretFile)...)
		if res.exit != 0 || !strings.Contains(res.stdout, says) || strings.Contains(res.stdout, every) != isEvery {
			t.Errorf("exit %d; %q is to be said, and that all is there: %v\n%s\n%s", res.exit, says, isEvery, res.stdout, res.stderr)
		}
	}
	filesOff.Store(true)
	move("1 file is still on "+m.oldHost+": files are in trial on "+m.oldHost, false)
	filesOff.Store(false)
	move("copied 1 file, ", true)

	// bob has not followed, and adds a file on the server that the team left.
	add(b.bob, "late.md")
	boardDown.Store(true)
	move("the board on "+m.oldHost+" could not be read to its end, so no file was copied", false)
	boardDown.Store(false)
	move("copied 1 file, ", true)

	alice := b.newSession("alice", "", "alice-web", fakesock.New(t).Path(), "cc-messaging-secret-alice2-MUST-NOT-LEAK-"+testutil.RunID())
	m.start(alice)
	b.liveWatcher(alice)
	b.arrives(alice)
	b.workItem(alice, "Said after the move\n", "add")
	move("", true)
	if leaked.Load() {
		t.Error("what was written on the new server went to the one that the team left")
	}
}
