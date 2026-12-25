package commands

import (
	"bytes"
	"encoding/json/v2"
	"log/slog"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/harness/boardexchange"
	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/foldersync"
	"github.com/appshapes/brigade/internal/harness/teamfile"
	"github.com/appshapes/brigade/internal/harness/teamstore"
	"github.com/appshapes/brigade/internal/protocol"
)

// What the board's commands do for a team whose Brigade server keeps its
// board (work item 584): what they ask, what they send, and what they leave
// alone when the server does not answer. The server is the spawn seam.

// withServedBoard is a session whose board a server exchanges, with sync
// off, and where this machine keeps the exchange.
func (f *fixture) withServedBoard(t *testing.T) boardexchange.Place {
	t.Helper()
	m := f.byPID()
	m.BoardFolder, m.BoardExchange = foldersync.BoardPath(f.stateDir, fixtureTeamRef), true
	m.LabelOption = "alice@example.com"
	f.writeMap(t, m)
	return boardexchange.Place{Folder: m.BoardFolder, StateDir: f.stateDir, TeamKey: m.TeamKey}
}

// changesDoc is a `board changes` result.
func changesDoc(t *testing.T, cursor string, more bool, changes ...protocol.BoardChange) answer {
	t.Helper()
	raw, err := json.Marshal(&protocol.BoardChangesResult{Changes: changes, Cursor: cursor, More: more})
	if err != nil {
		t.Fatal(err)
	}
	return answer{result: string(raw)}
}

// boardItem is a work item's first change, on the server. Each has the
// number 1.
func boardItem(id, seconds, title string) protocol.BoardChange {
	return protocol.BoardChange{
		Path:    "items/" + id + "/000000001-17672256" + seconds + "000-00000001.json",
		Content: `{"v":1,"item":"` + id + `","seq":1,"at":"2026-01-01T00:00:` + seconds + `Z","set":{"number":1,"title":"` + title + `","list":"todo"}}`,
	}
}

// awayAnswer is a server that cannot be reached.
func awayAnswer() answer {
	return answer{errObj: &protocol.ErrorObject{Code: protocol.CodeUnavailable, Message: "away", Retryable: true}}
}

// knownAnswer is a push whose changes the server has already.
func knownAnswer(t *testing.T, paths ...string) answer {
	t.Helper()
	raw, err := json.Marshal(&protocol.BoardPushResult{Known: paths})
	if err != nil {
		t.Fatal(err)
	}
	return answer{result: string(raw)}
}

// verbs is the board's children so far, by their verb.
func (f *fixture) verbs() string {
	f.rec.mu.Lock()
	defer f.rec.mu.Unlock()
	var out []string
	for _, s := range f.rec.specs {
		out = append(out, verbKey(s.Argv))
	}
	return strings.Join(out, ",")
}

// TestWorkItemAsksTheTeamsServerFirst: with no watcher that exchanges the
// board, a command reads what is new and then does its work; one that wrote
// pushes the file it wrote, and one that did not pushes nothing.
func TestWorkItemAsksTheTeamsServerFirst(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	place := f.withServedBoard(t)
	f.rec.on("board changes", changesDoc(t, "1", false, boardItem("00000000000000aa", "01", "From another machine")))
	if got := f.workItem(t, WorkItemOptions{}, "", "list"); !strings.Contains(got, "From another machine") {
		t.Fatalf("list = %q", got)
	}
	if got := f.verbs(); got != "board changes" {
		t.Fatalf("a listing ran %q", got)
	}
	f.rec.on("board changes", changesDoc(t, "1", false))
	f.rec.on("board push", awayAnswer())
	if got := f.workItem(t, WorkItemOptions{}, "", "close", "1", "done"); got != "done: 1 \"From another machine\"\n" {
		t.Fatalf("close = %q", got)
	}
	if got := f.verbs(); got != "board changes,board changes,board push" {
		t.Fatalf("a change ran %q", got)
	}
	var pushed protocol.BoardPush
	if err := json.Unmarshal(f.rec.spec(t, 2).Stdin, &pushed); err != nil || len(pushed.Changes) != 1 || !strings.Contains(pushed.Changes[0].Content, `"state":"done"`) {
		t.Fatalf("pushed %+v, %v", pushed, err)
	}
	// The push did not get through: the change is made all the same, word
	// is left for the watcher, and the next command sends it.
	if place.Woken().IsZero() {
		t.Error("a push that failed left no word")
	}
	f.rec.on("board push", knownAnswer(t, pushed.Changes[0].Path))
	f.workItem(t, WorkItemOptions{}, "", "show", "1")
	if got := f.verbs(); got != "board changes,board changes,board push,board changes,board push" {
		t.Fatalf("the next command ran %q", got)
	}
}

// TestWorkItemLeavesTheReadingToTheWatcher: while a watcher of this machine
// exchanges the board, a command reads nothing from the server and pushes
// its own change alone.
func TestWorkItemLeavesTheReadingToTheWatcher(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	place := f.withServedBoard(t)
	f.rec.on("board changes", changesDoc(t, "0", false))
	f.workItem(t, WorkItemOptions{}, "", "list")
	x, err := boardexchange.Take(place, nil, nil)
	if err != nil {
		t.Fatal(err)
	}
	defer x.Release()
	f.rec.on("board push", awayAnswer())
	f.workItem(t, WorkItemOptions{}, "Mine", "add")
	if got := f.verbs(); got != "board changes,board push" {
		t.Fatalf("ran %q", got)
	}
}

// TestWorkItemOnAPartOfTheBoard: a machine that has a part of the board
// only does what it is asked, and gives no work item another number: the
// clash it sees may be mended in the part it lacks.
func TestWorkItemOnAPartOfTheBoard(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	f.withServedBoard(t)
	f.rec.on("board changes",
		changesDoc(t, "2", true, boardItem("00000000000000aa", "01", "First"), boardItem("00000000000000bb", "02", "Second")),
		awayAnswer())
	got := f.workItem(t, WorkItemOptions{}, "", "list")
	if strings.Contains(got, "renumbered") || !strings.Contains(got, "First") || !strings.Contains(got, "Second") {
		t.Fatalf("list on a part = %q", got)
	}
	if strings.Contains(f.verbs(), "push") {
		t.Fatalf("a listing on a part pushed: %q", f.verbs())
	}
	// With the whole of it the clash is mended, and that is a change too.
	f.rec.on("board changes", changesDoc(t, "2", false))
	f.rec.on("board push", awayAnswer())
	if got := f.workItem(t, WorkItemOptions{}, "", "list"); !strings.Contains(got, `renumbered: "Second" is now 2`) {
		t.Fatalf("list on the whole = %q", got)
	}
	if !strings.HasSuffix(f.verbs(), "board push") {
		t.Fatalf("the mended number was not pushed: %q", f.verbs())
	}
}

// TestWorkItemWithNothingOfTheBoardYet: a machine with none of the board
// that cannot have it changes nothing and says which it is, the server not
// answering or the board still on its way; a server that keeps no boards
// after all leaves the board what it is on this machine.
func TestWorkItemWithNothingOfTheBoardYet(t *testing.T) {
	t.Parallel()
	add := func(t *testing.T, f *fixture) error {
		t.Helper()
		return WorkItem(f.inv(f.sessionEnv(), "Mine", "add"), WorkItemOptions{})
	}
	t.Run("the server does not answer", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		place := f.withServedBoard(t)
		f.rec.on("board changes", awayAnswer())
		begun := time.Now()
		err := add(t, f)
		if reasonOf(err) != ReasonBoardArriving || err.Error() != WorkItemNotReached {
			t.Fatalf("add: %v", err)
		}
		if took := time.Since(begun); took > boardBudget {
			t.Errorf("waited %s for a server that said it is away", took)
		}
		if entries, err := os.ReadDir(place.Folder); err == nil && len(entries) != 0 {
			t.Errorf("the refused command wrote %v", entries)
		}
	})
	t.Run("a watcher is reading it", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		place := f.withServedBoard(t)
		x, err := boardexchange.Take(place, nil, nil)
		if err != nil {
			t.Fatal(err)
		}
		defer x.Release()
		if err := add(t, f); reasonOf(err) != ReasonBoardArriving || err.Error() != WorkItemArriving {
			t.Fatalf("add: %v", err)
		}
		if f.rec.count() != 0 {
			t.Errorf("ran %q", f.verbs())
		}
	})
	t.Run("a server that keeps none", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		f.withServedBoard(t)
		f.rec.on("board changes", answer{errObj: &protocol.ErrorObject{
			Code: protocol.CodeConfig, Message: "none", Details: map[string]string{"reason": protocol.ReasonServerLacksBoard},
		}})
		if err := add(t, f); err != nil {
			t.Fatalf("add: %v", err)
		}
		if got := f.verbs(); got != "board changes" {
			t.Errorf("ran %q", got)
		}
	})
}

// TestTheBoardsNoteSaysWhoHasIt: --json says that the server keeps the
// board, and that whoever runs it can read it, where that is so.
func TestTheBoardsNoteSaysWhoHasIt(t *testing.T) {
	t.Parallel()
	for _, served := range []bool{false, true} {
		f := newFixture(t)
		want := WorkItemNote
		if served {
			f.withServedBoard(t)
			f.rec.on("board changes", changesDoc(t, "0", false))
			want = WorkItemServedNote
		} else {
			f.withBoard(t)
		}
		f.out.Reset()
		inv := f.inv(f.sessionEnv(), "", "list")
		inv.JSON = true
		if err := WorkItem(inv, WorkItemOptions{}); err != nil {
			t.Fatal(err)
		}
		if !strings.Contains(f.out.String(), want) {
			t.Errorf("served %v: %s", served, f.out.String())
		}
		if !served && f.rec.count() != 0 {
			t.Errorf("a board no server keeps ran %q", f.verbs())
		}
	}
}

// TestThePageInATerminalAsksOnlyAKnownExchange: a terminal has no
// registration to say whether the server keeps boards, so a team whose
// board no session here has exchanged costs no child, though this machine
// has joined it. Nor does one that another of this machine's stores joined
// at another address: its credential is not sent there.
func TestThePageInATerminalAsksOnlyAKnownExchange(t *testing.T) {
	t.Parallel()
	for name, c := range map[string]struct {
		known, elsewhere bool
		want             string
	}{
		"nothing exchanged":    {},
		"exchanged":            {known: true, want: "board changes"},
		"exchanged, elsewhere": {known: true, elsewhere: true},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			f := newFixture(t)
			top, folder := terminalBoard(t, f, `,"sync":{"board":true}`)
			if err := os.MkdirAll(folder, 0o700); err != nil {
				t.Fatal(err)
			}
			const url = "https://abc.supabase.co"
			if err := config.RegisterAdapter(f.dirs.BrigadeConfig, "pagefake", []string{f.adapterPath}); err != nil {
				t.Fatal(err)
			}
			file, err := os.ReadFile(filepath.Join(top, teamfile.FileName))
			if err != nil {
				t.Fatal(err)
			}
			key := teamstore.Key("pagefake", url, pageTeamRef)
			//nolint:gosec // G306: a committed team file IS 0644
			if err := os.WriteFile(filepath.Join(top, teamfile.FileName), bytes.Replace(file, []byte(`"supabase"`), []byte(`"pagefake"`), 1), 0o644); err != nil {
				t.Fatal(err)
			}
			binding := &adapterkit.Profile{
				Version: adapterkit.ProfileVersion, Adapter: "pagefake", URL: url, PublishableKey: "sb_publishable_x", TeamRef: pageTeamRef,
			}
			if c.elsewhere {
				binding.URL = "https://xyz.supabase.co"
			}
			if err := adapterkit.SaveProfile(f.dirs.BrigadeConfig, key, binding); err != nil {
				t.Fatal(err)
			}
			place := boardexchange.Place{Folder: folder, StateDir: f.dirs.BrigadeState, TeamKey: key}
			if c.known {
				x, err := boardexchange.Take(place, nil, slog.New(slog.DiscardHandler))
				if err != nil {
					t.Fatal(err)
				}
				if err := x.Apply(nil, "0", false, false); err != nil {
					t.Fatal(err)
				}
				x.Release()
			}
			f.rec.on("board changes", changesDoc(t, "0", false))
			if err := f.pageInTerminal(top); err != nil {
				t.Fatal(err)
			}
			if got := f.verbs(); got != c.want {
				t.Fatalf("ran %q, want %q", got, c.want)
			}
			if place.Known() != c.known {
				t.Error("the page began an exchange")
			}
		})
	}
}

// TestASlowServerDoesNotKeepAChangeBack: a reading gets less time than the
// command has, by the part that the push of the command's own change needs,
// and one that takes all of it leaves the change made. How much of that part
// a loaded machine then uses up is not held here.
func TestASlowServerDoesNotKeepAChangeBack(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	f.withServedBoard(t)
	f.rec.on("board changes", changesDoc(t, "1", false, boardItem("00000000000000aa", "01", "First")), answer{hangs: true})
	f.workItem(t, WorkItemOptions{}, "", "list")
	f.rec.on("board push", awayAnswer())
	if got := f.workItem(t, WorkItemOptions{}, "", "close", "1", "done"); !strings.HasPrefix(got, "done: ") {
		t.Errorf("close = %q", got)
	}
	if got := f.verbs(); !strings.HasPrefix(got, "board changes,board changes") {
		t.Fatalf("ran %q", got)
	}
	f.rec.mu.Lock()
	defer f.rec.mu.Unlock()
	if had := f.rec.budgets[1]; had > boardBudget-boardReserve {
		t.Errorf("the reading had %s of the command's %s", had, boardBudget)
	}
}

// TestNoNumberIsMendedInTheMiddleOfAnAnswer: while the watcher writes the
// files of one answer, a clash of two numbers may be mended in a file that
// is not there yet.
func TestNoNumberIsMendedInTheMiddleOfAnAnswer(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	place := f.withServedBoard(t)
	first, second := boardItem("00000000000000aa", "01", "First"), boardItem("00000000000000bb", "02", "Second")
	f.rec.on("board changes", changesDoc(t, "1", false, first))
	f.rec.on("board push", awayAnswer())
	f.workItem(t, WorkItemOptions{}, "", "list")
	x, err := boardexchange.Take(place, nil, slog.New(slog.DiscardHandler))
	if err != nil {
		t.Fatal(err)
	}
	defer x.Release()
	// The last of the three cannot be written: this is how the folder and
	// the list stand in the middle.
	outside := protocol.BoardChange{Path: "../outside", Content: "{}"}
	if err := x.Apply([]protocol.BoardChange{second, outside}, "3", false, false); err == nil {
		t.Fatal("written outside the folder")
	}
	if got := f.workItem(t, WorkItemOptions{}, "", "list"); strings.Contains(got, "renumbered") || !strings.Contains(got, "Second") {
		t.Fatalf("list in the middle of an answer = %q", got)
	}
	if err := x.Apply(nil, "3", false, false); err != nil {
		t.Fatal(err)
	}
	if got := f.workItem(t, WorkItemOptions{}, "", "list"); !strings.Contains(got, `renumbered: "Second" is now 2`) {
		t.Fatalf("list after it = %q", got)
	}
}

// TestAFolderThatIsGoneIsNoEmptyBoard: with the server away, a command on a
// machine whose board folder was deleted adds nothing: the number it would
// give is another's.
func TestAFolderThatIsGoneIsNoEmptyBoard(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	place := f.withServedBoard(t)
	f.rec.on("board changes", changesDoc(t, "1", false, boardItem("00000000000000aa", "01", "First")), awayAnswer())
	f.workItem(t, WorkItemOptions{}, "", "list")
	if err := os.RemoveAll(place.Folder); err != nil {
		t.Fatal(err)
	}
	err := WorkItem(f.inv(f.sessionEnv(), "Mine", "add"), WorkItemOptions{})
	if reasonOf(err) != ReasonBoardArriving || err.Error() != WorkItemNotReached {
		t.Fatalf("add: %v", err)
	}
}

// TestAnEmptiedFileComesBackWithoutAWatcher: a command reads every file
// where no check of this machine did for an hour.
func TestAnEmptiedFileComesBackWithoutAWatcher(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	place := f.withServedBoard(t)
	first := boardItem("00000000000000aa", "01", "First")
	f.rec.on("board changes", changesDoc(t, "1", false, first))
	f.workItem(t, WorkItemOptions{}, "", "list")
	path := filepath.Join(place.Folder, filepath.FromSlash(first.Path))
	if err := os.WriteFile(path, nil, 0o600); err != nil {
		t.Fatal(err)
	}
	long := time.Now().Add(-2 * boardDeepEvery)
	deep, err := filepath.Glob(filepath.Join(f.stateDir, boardexchange.Dir, "*", "read-whole"))
	if err != nil || len(deep) != 1 {
		t.Fatalf("no word of the first check: %v %v", deep, err)
	}
	if err := os.Chtimes(deep[0], long, long); err != nil {
		t.Fatal(err)
	}
	if got := f.workItem(t, WorkItemOptions{}, "", "list"); !strings.Contains(got, "First") {
		t.Fatalf("list = %q", got)
	}
}

// TestSetListsOnAPartOfTheBoard: a machine that lacks some of the board
// cannot say that a list holds no open work, so it leaves out none that is
// not named with --drop, and can still order them and add one.
func TestSetListsOnAPartOfTheBoard(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	place := f.withServedBoard(t)
	f.rec.on("board changes", changesDoc(t, "1", true, boardItem("00000000000000aa", "01", "First")), awayAnswer())
	f.rec.on("board push", awayAnswer())
	before := changeFiles(t, place.Folder)
	err := WorkItem(f.inv(f.sessionEnv(), "", "set-lists", "Todo", "Done"), WorkItemOptions{})
	if reasonOf(err) != ReasonBoardArriving || !strings.Contains(err.Error(), "would be without Doing, and this machine does not have all of the board") {
		t.Fatalf("set-lists on a part: %v", err)
	}
	after := changeFiles(t, place.Folder)
	for path := range after {
		if _, had := before[path]; !had && !strings.Contains(path, "00000000000000aa") {
			t.Errorf("the refusal wrote %s", path)
		}
	}
	f.rec.on("board changes", awayAnswer())
	if got := f.workItem(t, WorkItemOptions{}, "", "set-lists", "Doing", "Todo", "Done", "Parked"); !strings.Contains(got, "parked  Parked") {
		t.Fatalf("an order and a new list on a part = %q", got)
	}
	f.rec.on("board changes", awayAnswer())
	if got := f.workItem(t, WorkItemOptions{Drops: []string{"doing"}}, "", "set-lists", "Todo", "Done", "Parked"); strings.Contains(got, "doing ") {
		t.Fatalf("a list named with --drop on a part = %q", got)
	}
}
