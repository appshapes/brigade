//go:build !windows

package e2e

import (
	"bytes"
	"encoding/json/v2"
	"io/fs"
	"net/http"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/foldersync"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/harness/teamfile"
	"github.com/appshapes/brigade/internal/harness/teamstore"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/testutil"
	"github.com/appshapes/brigade/internal/testutil/fakesock"
)

// The Brigade Board of a team on a Brigade server, exchanged with that
// server (work item 584, ADR 0058), with the real binaries: the hooks, the
// detached watchers and the bundled `rest` adapter as processes, two
// members on a machine each. No sync engine runs in any of these tests:
// there is none on the sessions' PATH.

// A boardFront is a front that says who asks for what, and that can take
// one member's machine off the network.
type boardFront struct {
	*front
	mu    sync.Mutex
	alice map[string]bool // alice's Authorization headers: all that were seen before bob's first
	bob   bool            // bob has begun
	down  map[string]bool // the members whose machine is offline
	paths []string
	// after is how many receives carried board_after.
	after int
}

func startBoardFront(t *testing.T, backend restBackend) (*boardFront, restBackend) {
	t.Helper()
	f := &boardFront{alice: map[string]bool{}, down: map[string]bool{}}
	var where restBackend
	f.front, where = startFront(t, backend, func(req *http.Request, body []byte) (int, string) {
		f.mu.Lock()
		defer f.mu.Unlock()
		f.paths = append(f.paths, req.URL.Path)
		if req.URL.Path == "/v1/message/receive" && bytes.Contains(body, []byte(`"board_after"`)) {
			f.after++
		}
		who, auth := "bob", req.Header.Get("Authorization")
		if !f.bob {
			f.alice[auth] = true
		}
		if f.alice[auth] {
			who = "alice"
		}
		if f.down[who] {
			return http.StatusServiceUnavailable, unreachable
		}
		return 0, ""
	}, nil)
	return f, where
}

func (f *boardFront) offline(who string, down bool) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.down[who] = down
}

// asksForBoards is the requests of the contract's section 3d so far.
func (f *boardFront) asksForBoards() (paths []string, after int) {
	f.mu.Lock()
	defer f.mu.Unlock()
	for _, p := range f.paths {
		if strings.HasPrefix(p, "/v1/board/") {
			paths = append(paths, p)
		}
	}
	return paths, f.after
}

// A boardTeam is alice and bob on the server at a front's address, each on
// a machine of their own, in a checkout whose team file turns the board on
// and lists no folder.
type boardTeam struct {
	*rig
	front      *boardFront
	backend    restBackend
	alice, bob session
}

// newBoardTeam creates the team. sync is the file's member. bob's session
// has the `sync` option off, and no inbox socket when watched is false: then
// no watcher of his runs.
func newBoardTeam(t *testing.T, backend restBackend, sync map[string]any, watched bool) *boardTeam {
	t.Helper()
	r := newRig(t)
	r.secretFile = filepath.Join(r.dirs.Root, "team.secret")
	b := &boardTeam{rig: r}
	b.front, b.backend = startBoardFront(t, backend)
	r.createTeamOnServer(b.backend)
	r.turnBoardOn(sync)
	r.warmExecutables()
	b.alice = r.newSession("alice", "", "alice-web", fakesock.New(t).Path(), "cc-messaging-secret-alice-MUST-NOT-LEAK-"+testutil.RunID())
	socket, token := "", ""
	if watched {
		socket, token = fakesock.New(t).Path(), "cc-messaging-secret-bob-MUST-NOT-LEAK-"+testutil.RunID()
	}
	b.bob = r.newSession("bob", "bob-api", "", socket, token)
	r.ownStateHome(&b.bob)
	b.bob.extraEnv = []string{config.OptionSync + "=off"}
	return b
}

// turnBoardOn puts the `sync` member and a short heartbeat into the
// checkout's team file.
func (r *rig) turnBoardOn(sync map[string]any) {
	r.t.Helper()
	path := filepath.Join(r.checkout, teamfile.FileName)
	raw, err := os.ReadFile(path)
	if err != nil {
		r.t.Fatal(err)
	}
	var doc map[string]any
	if err := json.Unmarshal(raw, &doc); err != nil {
		r.t.Fatal(err)
	}
	doc["sync"] = sync
	doc["polling"] = map[string]any{"heartbeat_seconds": 10}
	if raw, err = json.Marshal(doc); err != nil {
		r.t.Fatal(err)
	}
	r.writeCheckout(r.checkout, webOrigin, raw)
}

// startAlice and startBob start the sessions; bob joins first, as a member
// does.
func (b *boardTeam) startAlice() result {
	b.t.Helper()
	res := b.restHook(b.alice, "session-start", b.alice.hookDoc("SessionStart", map[string]any{"source": "startup"}))
	b.liveWatcher(b.alice)
	return res
}

func (b *boardTeam) startBob() result {
	b.t.Helper()
	b.front.mu.Lock()
	b.front.bob = true
	b.front.mu.Unlock()
	b.restHook(b.bob, "session-start", b.bob.hookDoc("SessionStart", map[string]any{"source": "startup"}))
	if res := b.restJoin(b.bob, bobLabel); res.exit != 0 {
		b.t.Fatalf("bob's join: exit %d\nstdout: %s\nstderr: %s", res.exit, res.stdout, res.stderr)
	}
	return b.restHook(b.bob, "session-start", b.bob.hookDoc("SessionStart", map[string]any{"source": "startup"}))
}

// workItem runs one `brigade work-item … --json`.
func (b *boardTeam) workItem(s session, stdin string, args ...string) boardResult {
	b.t.Helper()
	return jsonResult[boardResult](b.t, b.mustRun(b.restEnv(s), stdin, append(append([]string{"work-item"}, args...), "--json")...).stdout)
}

// titles is the board as s's command shows it: `<number> <title>` each.
func (b *boardTeam) titles(s session) []string {
	b.t.Helper()
	var out []string
	for _, it := range b.workItem(s, "", "list").Items {
		out = append(out, itoa(it.Number)+" "+it.Title)
	}
	return out
}

func itoa(n int) string { return string(jsonOf(n)) }

func jsonOf(v any) []byte {
	raw, err := json.Marshal(v)
	if err != nil {
		panic(err)
	}
	return raw
}

// boardFiles is the change files under a board's folder that sessions
// wrote, by path: the people are the server's own. What begins
// with a dot is none: Syncthing's marker is another file on each
// machine, with the second it was made in.
func boardFiles(t *testing.T, folder string) map[string]string {
	t.Helper()
	out := map[string]string{}
	root := os.DirFS(folder)
	err := fs.WalkDir(root, ".", func(path string, d fs.DirEntry, err error) error {
		hidden := path == workitem.PeopleDir || path != "." && strings.HasPrefix(d.Name(), ".")
		if err == nil && hidden && d.IsDir() {
			return fs.SkipDir
		}
		if err != nil || d.IsDir() || hidden {
			return err
		}
		raw, err := fs.ReadFile(root, path)
		out[path] = string(raw)
		return err
	})
	if err != nil && !os.IsNotExist(err) {
		t.Fatal(err)
	}
	return out
}

// sameBoards waits until two folders hold the same n files.
func sameBoards(t *testing.T, one, other string, n int) {
	t.Helper()
	sameBoardsWithin(t, waitLong, one, other, n)
}

func sameBoardsWithin(t *testing.T, limit time.Duration, one, other string, n int) {
	t.Helper()
	testutil.Eventually(t, limit, pollEvery, func() bool {
		a, b := boardFiles(t, one), boardFiles(t, other)
		if len(a) != n || len(b) != n {
			return false
		}
		for path, content := range a {
			if b[path] != content {
				return false
			}
		}
		return true
	})
}

const (
	boardWords      = "the team's Brigade Board of work items (`brigade work-item list`)"
	boardOnServed   = "Brigade: file sync on: " + boardWords + " through syncthing; the board comes through the team's Brigade server too."
	boardOffServed  = "Brigade: file sync off (the sync option is off); " + boardWords + " comes through the team's Brigade server."
	brokenSyncWords = "syncthing is not"
)

// TestABoardGoesThroughTheTeamsServer: alice's machine has no sync engine,
// though the option is on, and bob's member option says `sync: off`. Both
// have the board.
//
//  1. Each session's start says where the board comes from.
//  2. A work item alice adds is in bob's folder with no command of his run,
//     and his changes come back.
//  3. A change file of 1 MiB, made of quotes, goes there.
//  4. A file deleted by hand comes back, and one that was changed by hand
//     has the server's content again.
//  5. The missing engine earned no notice: nothing is missing.
func TestABoardGoesThroughTheTeamsServer(t *testing.T) {
	t.Parallel()
	b := newBoardTeam(t, startRestBackend(t), map[string]any{"board": true}, true)

	// --- 1 ---
	if res := b.startAlice(); !strings.Contains(res.stdout, boardOnServed) {
		t.Fatalf("alice's start:\n%s\n%s", res.stdout, res.stderr)
	}
	if res := b.startBob(); !strings.Contains(res.stdout, boardOffServed) {
		t.Fatalf("bob's start:\n%s\n%s", res.stdout, res.stderr)
	}
	b.liveWatcher(b.bob)
	am, bm := b.mustMap(b.alice), b.mustMap(b.bob)
	if !am.BoardExchange || !bm.BoardExchange || bm.SyncAdapter != "" || bm.BoardFolder != foldersync.BoardPath(b.stateDirOf(b.bob), b.teamRef) || am.BoardFolder == bm.BoardFolder {
		t.Fatalf("the maps: alice %+v\nbob %+v", am, bm)
	}
	for _, s := range []session{b.alice, b.bob} {
		testutil.Eventually(t, waitLong, pollEvery, func() bool { return b.logHas(s, "this session exchanges the team's board for this machine") })
	}

	// --- 2 ---
	added := b.workItem(b.alice, "Fix the login redirect\n\nSigning in from the invite link returns to the invite.\n", "add", "--mine")
	if added.Item == nil || added.Item.Number != 1 {
		t.Fatalf("alice's add: %+v", added.Item)
	}
	wrote := time.Now()
	sameBoards(t, am.BoardFolder, bm.BoardFolder, 1)
	t.Logf("alice's work item was in bob's folder %s after her command ended", time.Since(wrote).Round(time.Millisecond))
	b.workItem(b.bob, "Reproduced with a fresh invite.\n", "comment", "1")
	b.workItem(b.bob, "", "move", "1", "doing")
	sameBoards(t, am.BoardFolder, bm.BoardFolder, 3)
	if it := b.workItem(b.alice, "", "show", "1").Item; it.List != "doing" || len(it.Comments) != 1 {
		t.Fatalf("alice reads %+v", it)
	}

	// --- 3 ---
	item := filepath.Join("items", added.Item.ID)
	big := `{"v":1,"seq":9,"unread":"`
	big += strings.Repeat(`\"`, (1<<20-len(big)-3)/2) + "\"}\n"
	if err := os.WriteFile(filepath.Join(am.BoardFolder, item, "000000009-1700000000000-0123abcd.json"), []byte(big), 0o600); err != nil {
		t.Fatal(err)
	}
	sameBoards(t, am.BoardFolder, bm.BoardFolder, 4)
	if n := len(big); n < 1<<20-1 {
		t.Fatalf("the big change is %d bytes, which is not what this test is for", n)
	}

	// --- 4 ---
	files := boardFiles(t, bm.BoardFolder)
	gone := slices.Sorted(func(yield func(string) bool) {
		for path := range files {
			if !yield(path) {
				return
			}
		}
	})[0]
	if err := os.Remove(filepath.Join(bm.BoardFolder, filepath.FromSlash(gone))); err != nil {
		t.Fatal(err)
	}
	sameBoards(t, am.BoardFolder, bm.BoardFolder, 4)
	// In one step: the watcher may still be looking through the files of the
	// answer that brought the last one back, and would put others into a
	// folder that is being emptied.
	if err := os.Rename(bm.BoardFolder, filepath.Join(t.TempDir(), "gone")); err != nil {
		t.Fatal(err)
	}
	// The second reading from the start waits 30 s after the first, and then
	// for the next heartbeat.
	sameBoardsWithin(t, 2*waitLong, am.BoardFolder, bm.BoardFolder, 4)

	// --- 5 ---
	if !b.logHas(b.alice, "sync adapter unavailable; file sync is off for this session") {
		t.Fatal("alice's machine has a sync engine: this test says nothing")
	}
	prompt := b.restHook(b.alice, "prompt", b.alice.hookDoc("UserPromptSubmit", map[string]any{"prompt": "x"}))
	if strings.Contains(prompt.stdout, "Brigade sync:") {
		t.Errorf("alice is told of an engine she does not need: %s", prompt.stdout)
	}
}

// TestTwoMachinesWorkOnTheBoardOfflineAndMeetAgain: both machines lose the
// server, each adds a work item, both take the number 2, and once the server
// is back both folders hold everything and the next command gives one of the
// two another number.
func TestTwoMachinesWorkOnTheBoardOfflineAndMeetAgain(t *testing.T) {
	t.Parallel()
	b := newBoardTeam(t, startRestBackend(t), map[string]any{"board": true}, true)
	b.startAlice()
	b.startBob()
	b.liveWatcher(b.bob)
	am, bm := b.mustMap(b.alice), b.mustMap(b.bob)
	b.workItem(b.alice, "First\n", "add")
	sameBoards(t, am.BoardFolder, bm.BoardFolder, 1)

	b.front.offline("alice", true)
	b.front.offline("bob", true)
	begun := time.Now()
	one, two := b.workItem(b.alice, "Alice's second\n", "add"), b.workItem(b.bob, "Bob's second\n", "add")
	if one.Item.Number != 2 || two.Item.Number != 2 {
		t.Fatalf("offline, alice took %d and bob %d", one.Item.Number, two.Item.Number)
	}
	t.Logf("two commands offline took %s", time.Since(begun).Round(time.Millisecond))
	if a, o := len(boardFiles(t, am.BoardFolder)), len(boardFiles(t, bm.BoardFolder)); a != 2 || o != 2 {
		t.Fatalf("offline, alice has %d files and bob %d", a, o)
	}
	b.front.offline("alice", false)
	b.front.offline("bob", false)
	sameBoards(t, am.BoardFolder, bm.BoardFolder, 3)
	b.workItem(b.alice, "", "list")
	sameBoards(t, am.BoardFolder, bm.BoardFolder, 4)
	a, o := b.titles(b.alice), b.titles(b.bob)
	if !slices.Equal(a, o) || len(a) != 3 || a[0] != "1 First" || !strings.HasPrefix(a[1], "2 ") || !strings.HasPrefix(a[2], "3 ") {
		t.Fatalf("alice %v, bob %v", a, o)
	}
}

// TestASessionWithNoWatcherHasTheBoard: bob's host gives no inbox socket, so
// no watcher runs for him. His commands read what alice changed and push
// what he does; with the server away and nothing here yet, a command says
// that and changes nothing.
func TestASessionWithNoWatcherHasTheBoard(t *testing.T) {
	t.Parallel()
	b := newBoardTeam(t, startRestBackend(t), map[string]any{"board": true}, false)
	b.startAlice()
	am := b.mustMap(b.alice)
	b.workItem(b.alice, "First\n", "add")
	b.startBob()
	bm := b.mustMap(b.bob)
	if !bm.BoardExchange {
		t.Fatalf("bob's map: %+v", bm)
	}

	b.front.offline("bob", true)
	res := b.run(b.restEnv(b.bob), "Bob's\n", "work-item", "add", "--json")
	if res.exit != 9 || !strings.Contains(res.stdout, `"board_arriving"`) || len(boardFiles(t, bm.BoardFolder)) != 0 {
		t.Fatalf("bob's add with nothing here and no server: exit %d, %s", res.exit, res.stdout)
	}
	b.front.offline("bob", false)

	if got := b.titles(b.bob); !slices.Equal(got, []string{"1 First"}) {
		t.Fatalf("bob reads %v", got)
	}
	b.workItem(b.alice, "", "move", "1", "doing")
	if it := b.workItem(b.bob, "", "show", "1").Item; it.List != "doing" {
		t.Fatalf("bob reads %+v after alice's move", it)
	}
	if n := b.workItem(b.bob, "Bob's\n", "add").Item.Number; n != 2 {
		t.Fatalf("bob's add took %d", n)
	}
	sameBoards(t, am.BoardFolder, bm.BoardFolder, 3)

	// A change he made while the server was away goes with his next command.
	b.front.offline("bob", true)
	b.workItem(b.bob, "Made offline\n", "comment", "2")
	b.front.offline("bob", false)
	b.workItem(b.bob, "", "list")
	sameBoards(t, am.BoardFolder, bm.BoardFolder, 4)

	// And the page in his own terminal, with no session, asks first too.
	b.workItem(b.alice, "", "close", "1", "done")
	out := filepath.Join(b.dirs.Root, "board.html")
	env := append(b.terminalEnv(b.configDirB), "XDG_STATE_HOME="+b.bob.stateHome)
	if res := b.runIn(b.checkout, env, "", "work-item", "page", "--out", out); res.exit != 0 || !strings.Contains(res.stdout, "1 open and 1 closed") {
		t.Fatalf("the page from a terminal: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
	}
}

// TestNoServerIsAskedForABoardItDoesNotKeep: a team whose board is off on a
// server that keeps boards, and a team whose board is on on a server that
// keeps none, send no request of the board and no receive that names it.
func TestNoServerIsAskedForABoardItDoesNotKeep(t *testing.T) {
	t.Parallel()
	for name, c := range map[string]struct {
		flags []string
		sync  map[string]any
		line  string
	}{
		"a team with no board": {sync: map[string]any{"folders": []string{"docs"}}, line: "Brigade: file sync on: 1 folder(s) through syncthing."},
		"an older server":      {flags: []string{"--without-board"}, sync: map[string]any{"board": true}, line: "Brigade: file sync on: " + boardWords + " through syncthing."},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			b := newBoardTeam(t, startStub(t, c.flags...), c.sync, true)
			if res := b.startAlice(); !strings.Contains(res.stdout, c.line+"\n") {
				t.Fatalf("alice's start:\n%s", res.stdout)
			}
			if m := b.mustMap(b.alice); m.BoardExchange {
				t.Fatalf("the map: %+v", m)
			}
			testutil.Eventually(t, waitLong, pollEvery, func() bool { return b.logHas(b.alice, "watch ready") })
			if c.flags != nil {
				b.workItem(b.alice, "First\n", "add")
				b.workItem(b.alice, "", "list")
			}
			// Two heartbeats, the moments the exchange would check at.
			testutil.Eventually(t, waitLong, pollEvery, func() bool {
				b.front.mu.Lock()
				defer b.front.mu.Unlock()
				beats := 0
				for _, p := range b.front.paths {
					if p == "/v1/session/heartbeat" {
						beats++
					}
				}
				return beats >= 2
			})
			if paths, after := b.front.asksForBoards(); len(paths) != 0 || after != 0 {
				t.Errorf("the server was asked %v, and %d receives named the board", paths, after)
			}
			if _, err := os.Stat(filepath.Join(b.stateDir, "board-exchange")); !os.IsNotExist(err) {
				t.Errorf("the machine keeps something of an exchange: %v", err)
			}
		})
	}
}

// TestATeamThatMovesHasItsBoardOnTheServer: a team on another backend, with
// a board on this machine, moves to a Brigade server by the one command. The
// next session pushes the board there, and a member on another machine has
// it with no sync engine on either.
func TestATeamThatMovesHasItsBoardOnTheServer(t *testing.T) {
	t.Parallel()
	r := newRig(t)
	r.createTeam()
	r.turnBoardOn(map[string]any{"board": true})
	backend := startRestBackend(t)
	m := newMovingTeam(t, r, r.fsAdapterAs(r.configDir))

	before := r.newSession("alice", "", "alice-before", "", "")
	m.start(before)
	bm := r.mustMap(before)
	if bm.BoardExchange || bm.BoardFolder == "" {
		t.Fatalf("the map before the move: %+v", bm)
	}
	b := &boardTeam{rig: r}
	b.workItem(before, "First\n", "add")
	b.workItem(before, "Second\n", "add")
	argv, err := os.ReadFile(r.argvLog)
	if err != nil || len(argv) == 0 || slices.Contains(strings.Split(string(argv), "\n"), "board") {
		t.Fatalf("the other backend's adapter was run for the board, or not recorded: %v\n%s", err, argv)
	}
	r.restHook(before, "session-end", before.hookDoc("SessionEnd", map[string]any{"reason": "exit"}))

	if res := m.move(m.terminal, "yes\n", moveArgs(backend, r.secretFile)...); res.exit != 0 {
		t.Fatalf("team move: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
	}
	after := r.newSession("alice", "", "alice-after", fakesock.New(t).Path(), "cc-messaging-secret-MUST-NOT-LEAK-"+testutil.RunID())
	m.start(after)
	am := r.mustMap(after)
	if am.TeamKey != teamstore.Key("rest", backend.url, r.teamRef) || !am.BoardExchange || am.BoardFolder != bm.BoardFolder || !sessionmap.IsBundledRest(am.AdapterCommand) {
		t.Fatalf("the map after the move: %+v", am)
	}
	r.liveWatcher(after)

	bob := r.newSession("bob", bobName, "", fakesock.New(t).Path(), "cc-messaging-secret-MUST-NOT-LEAK-"+testutil.RunID())
	r.ownStateHome(&bob)
	m.start(bob)
	r.liveWatcher(bob)
	sameBoards(t, am.BoardFolder, r.mustMap(bob).BoardFolder, 2)
	if got := b.titles(bob); !slices.Equal(got, []string{"1 First", "2 Second"}) {
		t.Fatalf("bob reads %v", got)
	}
}
