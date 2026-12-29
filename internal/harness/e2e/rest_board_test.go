//go:build !windows

package e2e

import (
	"bytes"
	"context"
	"encoding/json/v2"
	"fmt"
	"io/fs"
	"maps"
	"net/http"
	"os"
	"path"
	"path/filepath"
	"slices"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/harness/boardexchange"
	"github.com/appshapes/brigade/internal/harness/commands"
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
	r.debug = true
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

// boardCommand runs one `brigade work-item … --json`, and has it log what it
// could not do.
func (b *boardTeam) boardCommand(s session, stdin string, args ...string) result {
	b.t.Helper()
	return b.run(b.restEnv(s), stdin, slices.Concat([]string{"work-item"}, args, []string{"--json", "--log-level", "debug"})...)
}

// workItem runs one `brigade work-item … --json`, which must end well.
func (b *boardTeam) workItem(s session, stdin string, args ...string) boardResult {
	b.t.Helper()
	res := b.boardCommand(s, stdin, args...)
	if res.exit != 0 {
		b.t.Fatalf("work-item %v: exit %d\nstdout: %s\nstderr: %s", args, res.exit, res.stdout, res.stderr)
	}
	return jsonResult[boardResult](b.t, res.stdout)
}

// cutShort reports whether a command says that the server did not answer it
// in time. A command gives the server two seconds, its reading and its push
// together (ADR 0058); past them it goes on with what this machine has, and
// its change goes with a later command. A busy machine may need longer, so a
// test allows another command after one that says so, and after no other:
// where a command says nothing its answer must be right and its change there.
func cutShort(res result) bool {
	return outOfTime(res, "the team's board was not exchanged to its end") || sendsLater(res)
}

// sendsLater reports whether a command says that it had no time left to send
// what it changed.
func sendsLater(res result) bool {
	return outOfTime(res, "goes to the team's server later")
}

// outOfTime reports whether a command says this, and says that the time was
// what failed: a server that answers with an error is another matter, and no
// other command is allowed for it.
func outOfTime(res result, says string) bool {
	for line := range strings.Lines(res.stderr) {
		if strings.Contains(line, says) &&
			(strings.Contains(line, "did not finish within its deadline") || strings.Contains(line, context.DeadlineExceeded.Error())) {
			return true
		}
	}
	return false
}

// reads is what a command of s reads, on a machine with no watcher: the first
// one that is not cut short.
func (b *boardTeam) reads(s session, args ...string) boardResult {
	b.t.Helper()
	var res result
	testutil.Await(b.t, waitLong, pollEvery, "a command that the server answers in time", func() bool {
		res = b.boardCommand(s, "", args...)
		return !cutShort(res)
	}, func() string { return res.stderr + b.boardState() })
	if res.exit != 0 {
		b.t.Fatalf("work-item %v: exit %d\nstdout: %s\nstderr: %s", args, res.exit, res.stdout, res.stderr)
	}
	return jsonResult[boardResult](b.t, res.stdout)
}

// changes is a command of s that changes the board, on a machine with no
// watcher. Where it had no time to send it, the ones after it do.
func (b *boardTeam) changes(s session, stdin string, args ...string) boardResult {
	b.t.Helper()
	res := b.boardCommand(s, stdin, args...)
	if res.exit != 0 {
		b.t.Fatalf("work-item %v: exit %d\nstdout: %s\nstderr: %s", args, res.exit, res.stdout, res.stderr)
	}
	if sendsLater(res) {
		b.reads(s, "list")
	}
	return jsonResult[boardResult](b.t, res.stdout)
}

// arrives waits until the watcher on s's machine has read the team's board,
// which may be empty: until then a command refuses, and says to run it again
// in a moment.
func (b *boardTeam) arrives(s session) {
	b.t.Helper()
	var last result
	testutil.Await(b.t, waitLong, pollEvery, "the board on the machine of "+s.profile, func() bool {
		last = b.boardCommand(s, "", "list")
		if last.exit != 0 && !strings.Contains(last.stdout, commands.ReasonBoardArriving) {
			b.t.Fatalf("work-item list while the board arrives: exit %d\nstdout: %s\nstderr: %s", last.exit, last.stdout, last.stderr)
		}
		return last.exit == 0
	}, func() string { return last.stdout + last.stderr + b.boardState() })
}

// settled waits until the watcher on s's machine has said that it has every
// change of the folder from the server, and the board whole. So the server
// has what a command of s changed, at once or through the watcher where the
// command was cut short. And a command after it mends a number that two work
// items carry: the files of an answer are there a moment before that word,
// and a clash that a command sees between the two may be mended in what is
// still to come.
func (b *boardTeam) settled(s session) {
	b.t.Helper()
	m := b.mustMap(s)
	place := boardexchange.Place{Folder: m.BoardFolder, StateDir: b.stateDirOf(s), TeamKey: m.TeamKey}
	testutil.Await(b.t, waitLong, pollEvery, "the watcher's word that it has the whole board", func() bool {
		said, err := os.ReadFile(filepath.Join(place.StateDir, boardexchange.Dir, place.TeamKey, "server-has"))
		if err != nil || !place.Arrived() {
			return false
		}
		for path := range boardFiles(b.t, m.BoardFolder) {
			if !strings.Contains(string(said), " "+path+"\n") {
				return false
			}
		}
		return true
	}, b.boardState)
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

// boardState says where a change that did not come may be: the changes each
// machine's folder has, what the server was asked of the board, and all that
// the watchers and their adapters said. A test that gives up on a change ends
// with it, so that its failure names the side (work item 607).
func (b *boardTeam) boardState() string {
	b.t.Helper()
	var out strings.Builder
	if b.front != nil {
		paths, after := b.front.asksForBoards()
		fmt.Fprintf(&out, "\nthe server was asked %s; %d receives waited for the board", strings.Join(paths, " "), after)
	}
	var boards, logs []string
	root := os.DirFS(b.dirs.Root)
	_ = fs.WalkDir(root, ".", func(name string, d fs.DirEntry, err error) error {
		switch parent := path.Base(path.Dir(name)); {
		case err != nil:
			// It went while this looked.
			return fs.SkipDir
		case d.IsDir() && parent == "boards":
			boards = append(boards, name)
		case !d.IsDir() && parent == "logs":
			logs = append(logs, name)
		}
		return nil
	})
	for _, name := range boards {
		fmt.Fprintf(&out, "\n%s:", name)
		for _, change := range slices.Sorted(maps.Keys(boardFiles(b.t, filepath.Join(b.dirs.Root, name)))) {
			fmt.Fprintf(&out, "\n  %s", change)
		}
	}
	for _, name := range logs {
		said, err := fs.ReadFile(root, name)
		fmt.Fprintf(&out, "\n%s (%v):\n%s", name, err, said)
	}
	return out.String()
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
func (b *boardTeam) sameBoards(one, other string, n int) {
	b.t.Helper()
	b.sameBoardsWithin(waitLong, one, other, n)
}

func (b *boardTeam) sameBoardsWithin(limit time.Duration, one, other string, n int) {
	b.t.Helper()
	testutil.Await(b.t, limit, pollEvery, fmt.Sprintf("the same %d changes in two folders", n), func() bool {
		here, there := boardFiles(b.t, one), boardFiles(b.t, other)
		return len(here) == n && maps.Equal(here, there)
	}, b.boardState)
}

const (
	boardWords      = "the team's Brigade Board of work items (`brigade work-item list`)"
	boardOnServed   = "Brigade: file sync off (syncthing is not on PATH); " + boardWords + " comes through the team's Brigade server."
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
	b.arrives(b.alice)
	added := b.workItem(b.alice, "Fix the login redirect\n\nSigning in from the invite link returns to the invite.\n", "add", "--mine")
	if added.Item == nil || added.Item.Number != 1 {
		t.Fatalf("alice's add: %+v", added.Item)
	}
	wrote := time.Now()
	b.sameBoards(am.BoardFolder, bm.BoardFolder, 1)
	t.Logf("alice's work item was in bob's folder %s after her command ended", time.Since(wrote).Round(time.Millisecond))
	b.workItem(b.bob, "Reproduced with a fresh invite.\n", "comment", "1")
	b.workItem(b.bob, "", "move", "1", "doing")
	b.sameBoards(am.BoardFolder, bm.BoardFolder, 3)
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
	b.sameBoards(am.BoardFolder, bm.BoardFolder, 4)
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
	b.sameBoards(am.BoardFolder, bm.BoardFolder, 4)
	// In one step: the watcher may still be looking through the files of the
	// answer that brought the last one back, and would put others into a
	// folder that is being emptied.
	if err := os.Rename(bm.BoardFolder, filepath.Join(t.TempDir(), "gone")); err != nil {
		t.Fatal(err)
	}
	// The second reading from the start waits 30 s after the first, and then
	// for the next heartbeat.
	b.sameBoardsWithin(2*waitLong, am.BoardFolder, bm.BoardFolder, 4)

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
	b.arrives(b.alice)
	b.workItem(b.alice, "First\n", "add")
	b.sameBoards(am.BoardFolder, bm.BoardFolder, 1)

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
	b.sameBoards(am.BoardFolder, bm.BoardFolder, 3)
	b.settled(b.alice)
	b.workItem(b.alice, "", "list")
	b.sameBoards(am.BoardFolder, bm.BoardFolder, 4)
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
	b.arrives(b.alice)
	b.workItem(b.alice, "First\n", "add")
	b.settled(b.alice)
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

	if got := b.reads(b.bob, "list").Items; len(got) != 1 || got[0].Title != "First" {
		t.Fatalf("bob reads %+v", got)
	}
	b.workItem(b.alice, "", "move", "1", "doing")
	b.settled(b.alice)
	if it := b.reads(b.bob, "show", "1").Item; it.List != "doing" {
		t.Fatalf("bob reads %+v after alice's move", it)
	}
	if n := b.changes(b.bob, "Bob's\n", "add").Item.Number; n != 2 {
		t.Fatalf("bob's add took %d", n)
	}
	b.sameBoards(am.BoardFolder, bm.BoardFolder, 3)

	// A change he made while the server was away goes with his next command.
	b.front.offline("bob", true)
	b.workItem(b.bob, "Made offline\n", "comment", "2")
	b.front.offline("bob", false)
	b.reads(b.bob, "list")
	b.sameBoards(am.BoardFolder, bm.BoardFolder, 4)

	// And the page in his own terminal, with no session, asks first too.
	b.workItem(b.alice, "", "close", "1", "done")
	b.settled(b.alice)
	out := filepath.Join(b.dirs.Root, "board.html")
	env := append(b.terminalEnv(b.configDirB), "XDG_STATE_HOME="+b.bob.stateHome)
	var page result
	testutil.Await(t, waitLong, pollEvery, "a page that the server answers in time", func() bool {
		page = b.runIn(b.checkout, env, "", "work-item", "page", "--out", out, "--log-level", "debug")
		return !cutShort(page)
	}, func() string { return page.stderr + b.boardState() })
	if page.exit != 0 || !strings.Contains(page.stdout, "1 open and 1 closed") {
		t.Fatalf("the page from a terminal: exit %d\n%s\n%s", page.exit, page.stdout, page.stderr)
	}
}

// TestNoServerIsAskedForABoardItDoesNotKeep: a team whose board is off on a
// server that keeps boards, and a team whose board is on on a server that
// keeps none, send no request of the board and no receive that names it.
func TestNoServerIsAskedForABoardItDoesNotKeep(t *testing.T) {
	t.Parallel()
	const unshared = "the team's server kept no board when this session started, and file sync cannot run here (syncthing is not on PATH). " +
		"Whoever runs the server updates it to 0.11.0 or later, and sessions that start after that share the board"
	for name, c := range map[string]struct {
		flags []string
		sync  map[string]any
		line  string
	}{
		"a team with no board": {sync: map[string]any{"folders": []string{"docs"}}, line: "Brigade: file sync off (syncthing is not on PATH)."},
		"an older server":      {flags: []string{"--without-board"}, sync: map[string]any{"board": true}, line: "Brigade: " + boardWords + " is on this machine alone, and no teammate sees it: " + unshared + "."},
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
				// Every command says it too, and does its work.
				b.workItem(b.alice, "First\n", "add")
				if out := b.boardCommand(b.alice, "", "list").stdout; !strings.Contains(out, `"note":"not shared: this board is on this machine alone, and no teammate sees it: `+unshared+";") || !strings.Contains(out, `"title":"First"`) {
					t.Errorf("work-item list --json says:\n%s", out)
				}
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
	b.sameBoards(am.BoardFolder, r.mustMap(bob).BoardFolder, 2)
	if got := b.titles(bob); !slices.Equal(got, []string{"1 First", "2 Second"}) {
		t.Fatalf("bob reads %v", got)
	}
}
