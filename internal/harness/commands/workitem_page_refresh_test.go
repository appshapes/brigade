package commands

import (
	"crypto/sha256"
	"encoding/hex"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/harness/workitem"
)

// The tests of the page's rewrite at the watcher's heartbeat (work item
// 501, ADR 0047): RefreshBoardPage writes the page under the state
// directory again when the board changed since it was written, and only
// then; a page of another format is written again for its format only
// when its number is lower; two writers never both write; and a failure
// leaves the old page whole.

// refreshBoard makes a state directory and a board folder with one work
// item, and returns them with the board's store.
func refreshBoard(t *testing.T) (stateDir, folder string, store workitem.Store) {
	t.Helper()
	root := t.TempDir()
	stateDir = filepath.Join(root, "state")
	folder = filepath.Join(stateDir, "boards", "f16807ecfeba6161")
	store = workitem.Store{Folder: folder, Now: func() time.Time { return fixtureNow }}
	addItem(t, store, "first")
	return stateDir, folder, store
}

func addItem(t *testing.T, store workitem.Store, title string) {
	t.Helper()
	b, err := workitem.Read(store.Folder)
	if err != nil {
		t.Fatal(err)
	}
	list := "wanting"
	if _, err := store.Add(b, workitem.Fields{Title: &title, List: &list}, workitem.Author{}); err != nil {
		t.Fatal(err)
	}
}

// writePage writes the page as the command does, from the board's state
// now, with the given format and reload flag.
func writePage(t *testing.T, stateDir, folder string, format int) string {
	t.Helper()
	state, err := workitem.State(folder)
	if err != nil {
		t.Fatal(err)
	}
	b, err := workitem.Read(folder)
	if err != nil {
		t.Fatal(err)
	}
	data := boardPageFrom(b, "the team", fixtureNow)
	data.Reload = true
	raw, err := renderBoardPage(data, pageState(state, "the team"))
	if err != nil {
		t.Fatal(err)
	}
	page := strings.Replace(string(raw), pageFormatMeta+itoa(pageFormat)+`"`, pageFormatMeta+itoa(format)+`"`, 1)
	path := BoardPagePath(stateDir, folder)
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := adapterkit.WriteAtomic(path, []byte(page)); err != nil {
		t.Fatal(err)
	}
	return path
}

func refresh(t *testing.T, stateDir, folder string) bool {
	t.Helper()
	wrote, err := RefreshBoardPage(stateDir, folder, "the team", fixtureNow.Add(time.Hour))
	if err != nil {
		t.Fatalf("RefreshBoardPage: %v", err)
	}
	return wrote
}

func TestRefreshBoardPageWritesOnlyWhatChanged(t *testing.T) {
	t.Parallel()

	t.Run("no page: nothing written, nothing made", func(t *testing.T) {
		t.Parallel()
		root := t.TempDir()
		// That the board is not read is TestRefreshBoardPageWithNoPageReadsNothing's:
		// a missing folder reads as the empty board.
		if refresh(t, filepath.Join(root, "state"), filepath.Join(root, "no", "such", "board")) {
			t.Fatal("wrote a page nobody made")
		}
		if _, err := os.Stat(filepath.Join(root, "state", PagesDir)); !os.IsNotExist(err) {
			t.Fatalf("the pages directory was made: %v", err)
		}
	})

	t.Run("a quiet board: no write", func(t *testing.T) {
		t.Parallel()
		stateDir, folder, _ := refreshBoard(t)
		path := writePage(t, stateDir, folder, pageFormat)
		before, _ := os.ReadFile(path)
		for range 3 {
			if refresh(t, stateDir, folder) {
				t.Fatal("wrote the page of a board that did not change")
			}
		}
		after, _ := os.ReadFile(path)
		if string(after) != string(before) {
			t.Fatal("the page changed")
		}
	})

	t.Run("a change: written once, with the new work item and the reload on", func(t *testing.T) {
		t.Parallel()
		stateDir, folder, store := refreshBoard(t)
		path := writePage(t, stateDir, folder, pageFormat)
		addItem(t, store, "second, from a teammate")
		if !refresh(t, stateDir, folder) {
			t.Fatal("the page of a changed board was not written")
		}
		if refresh(t, stateDir, folder) {
			t.Fatal("written twice for one change")
		}
		raw, err := os.ReadFile(path)
		if err != nil {
			t.Fatal(err)
		}
		data, _, script := pageParts(t, string(raw))
		if len(data.Items) != 2 || data.Items[1].Title != "second, from a teammate" {
			t.Fatalf("the page shows %d work items: %+v", len(data.Items), data.Items)
		}
		if !data.Reload || script != pageScript {
			t.Fatalf("the rewritten page has reload %v", data.Reload)
		}
		if data.Generated != fixtureNow.Add(time.Hour).UTC().Format(pageStamp) {
			t.Fatalf("written at %q", data.Generated)
		}
	})

	t.Run("deleted: nothing written again", func(t *testing.T) {
		t.Parallel()
		stateDir, folder, store := refreshBoard(t)
		path := writePage(t, stateDir, folder, pageFormat)
		if err := os.Remove(path); err != nil {
			t.Fatal(err)
		}
		addItem(t, store, "second")
		if refresh(t, stateDir, folder) {
			t.Fatal("a deleted page was written again")
		}
		if _, err := os.Stat(path); !os.IsNotExist(err) {
			t.Fatalf("the page is back: %v", err)
		}
	})

	t.Run("the command's page and the watcher's at once: the stale one is healed", func(t *testing.T) {
		t.Parallel()
		// The command read the board, a change landed, the watcher wrote the
		// new board, and the command's rename landed last with the old one.
		stateDir, folder, store := refreshBoard(t)
		stale := filepath.Join(t.TempDir(), "stale.html")
		path := writePage(t, stateDir, folder, pageFormat)
		if err := os.Rename(path, stale); err != nil {
			t.Fatal(err)
		}
		addItem(t, store, "second")
		writePage(t, stateDir, folder, pageFormat)
		if err := os.Rename(stale, path); err != nil {
			t.Fatal(err)
		}
		if !refresh(t, stateDir, folder) {
			t.Fatal("the page that shows the board before the change was not written again")
		}
		raw, _ := os.ReadFile(path)
		if data, _, _ := pageParts(t, string(raw)); len(data.Items) != 2 {
			t.Fatalf("the page shows %d work items, want 2", len(data.Items))
		}
	})
}

// Two binaries of different versions on one machine, a quiet board: each
// leaves the other's page alone, except that an older format is written
// once in the newer one.
func TestRefreshBoardPageFormats(t *testing.T) {
	t.Parallel()

	t.Run("a newer format on a quiet board: never written over", func(t *testing.T) {
		t.Parallel()
		stateDir, folder, _ := refreshBoard(t)
		writePage(t, stateDir, folder, pageFormat+1)
		for range 3 {
			if refresh(t, stateDir, folder) {
				t.Fatal("an older binary wrote over a newer page for its format alone")
			}
		}
	})

	t.Run("an older format on a quiet board: written once", func(t *testing.T) {
		t.Parallel()
		stateDir, folder, _ := refreshBoard(t)
		writePage(t, stateDir, folder, pageFormat-1)
		if !refresh(t, stateDir, folder) {
			t.Fatal("a page of an older format was not written again")
		}
		if refresh(t, stateDir, folder) {
			t.Fatal("written twice")
		}
	})

	t.Run("a page with no mark at all, as before this work item: written once", func(t *testing.T) {
		t.Parallel()
		stateDir, folder, _ := refreshBoard(t)
		path := BoardPagePath(stateDir, folder)
		if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(path, []byte("<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n"), 0o600); err != nil {
			t.Fatal(err)
		}
		if !refresh(t, stateDir, folder) {
			t.Fatal("an unmarked page was not written again")
		}
		if refresh(t, stateDir, folder) {
			t.Fatal("written twice")
		}
	})

	t.Run("a newer format and a change: written, once", func(t *testing.T) {
		t.Parallel()
		stateDir, folder, store := refreshBoard(t)
		writePage(t, stateDir, folder, pageFormat+1)
		addItem(t, store, "second")
		if !refresh(t, stateDir, folder) {
			t.Fatal("a changed board's page was not written")
		}
		if refresh(t, stateDir, folder) {
			t.Fatal("written twice")
		}
	})
}

// One writer at a time: a writer that finds the lock held writes
// nothing, and of writers that run at once, one writes.
func TestRefreshBoardPageOneWriter(t *testing.T) {
	t.Parallel()
	stateDir, folder, store := refreshBoard(t)
	path := writePage(t, stateDir, folder, pageFormat)
	addItem(t, store, "second")

	lock, err := os.OpenFile(filepath.Join(filepath.Dir(path), "."+filepath.Base(path)+".lock"), os.O_RDWR|os.O_CREATE, 0o600)
	if err != nil {
		t.Fatal(err)
	}
	if err := adapterkit.TryLockFile(lock); err != nil {
		t.Fatal(err)
	}
	if refresh(t, stateDir, folder) {
		t.Fatal("wrote while another writer held the lock")
	}
	_ = lock.Close()

	var wrote sync.WaitGroup
	results := make(chan bool, 8)
	for range 8 {
		wrote.Go(func() {
			w, err := RefreshBoardPage(stateDir, folder, "the team", fixtureNow)
			if err != nil {
				t.Error(err)
			}
			results <- w
		})
	}
	wrote.Wait()
	close(results)
	n := 0
	for w := range results {
		if w {
			n++
		}
	}
	if n != 1 {
		t.Fatalf("%d of eight writers at once wrote the page, want one", n)
	}
}

// A board the watcher cannot read leaves the old page whole.
func TestRefreshBoardPageFailureLeavesThePage(t *testing.T) {
	t.Parallel()
	if runtime.GOOS == "windows" || os.Geteuid() == 0 {
		t.Skip("needs a directory its owner cannot list")
	}
	stateDir, folder, store := refreshBoard(t)
	path := writePage(t, stateDir, folder, pageFormat)
	addItem(t, store, "second")
	before, _ := os.ReadFile(path)
	items := filepath.Join(folder, workitem.ItemsDir)
	if err := os.Chmod(items, 0o000); err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = os.Chmod(items, 0o700) }) //nolint:gosec // G302: a directory, given back the mode the store made it with
	if wrote, err := RefreshBoardPage(stateDir, folder, "the team", fixtureNow); err == nil || wrote {
		t.Fatalf("RefreshBoardPage on a board it cannot read = %v, %v; want an error", wrote, err)
	}
	after, _ := os.ReadFile(path)
	if string(after) != string(before) {
		t.Fatal("the old page did not stay whole")
	}
}

// The page's format rises with its script, its style and its markup:
// this test pins their hashes at the current format, so a change to any
// of them fails here until pageFormat rises and the hashes are taken
// again.
func TestPageFormatRisesWithThePage(t *testing.T) {
	t.Parallel()
	sum := func(s string) string {
		h := sha256.Sum256([]byte(s))
		return hex.EncodeToString(h[:])[:16]
	}
	markup := pageHead + pageStateMeta + pageFormatMeta + pageAfterState + pageAfterPolicy + pageBody
	got := map[string]string{"script": sum(pageScript), "style": sum(pageStyle), "markup": sum(markup)}
	want := map[int]map[string]string{
		1:  {"script": "c0a70d3b544e35d3", "style": "d5aa9ef2f7ba8405", "markup": "50626b7d86a255bc"},
		2:  {"script": "9d7d414882cc1609", "style": "d5aa9ef2f7ba8405", "markup": "50626b7d86a255bc"},
		3:  {"script": "c8c886a7d8d66431", "style": "d5aa9ef2f7ba8405", "markup": "50626b7d86a255bc"},
		4:  {"script": "3694c9272958ff48", "style": "8d4bf89b420256fd", "markup": "d5eba1d71d9a020f"},
		5:  {"script": "2b5642d18b61a276", "style": "8d4bf89b420256fd", "markup": "d5eba1d71d9a020f"},
		6:  {"script": "fdc0ac0566698573", "style": "8d4bf89b420256fd", "markup": "d5eba1d71d9a020f"},
		7:  {"script": "239c80e0c9c37287", "style": "8d4bf89b420256fd", "markup": "d5eba1d71d9a020f"},
		8:  {"script": "6031fd83c03f2076", "style": "3f2ea7e835588b91", "markup": "d5eba1d71d9a020f"},
		9:  {"script": "6031fd83c03f2076", "style": "3f2ea7e835588b91", "markup": "d5eba1d71d9a020f"},
		10: {"script": "6b13936a2d590378", "style": "3f2ea7e835588b91", "markup": "d5eba1d71d9a020f"},
	}
	w, ok := want[pageFormat]
	if !ok {
		t.Fatalf("pageFormat %d has no pinned hashes: add %v", pageFormat, got)
	}
	for k, v := range got {
		if w[k] != v {
			t.Errorf("the page's %s changed (%s, pinned %s): raise pageFormat to %d and pin %v", k, v, w[k], pageFormat+1, got)
		}
	}
}

// No page means nothing read (the owner's rule: a feature someone did not
// ask for costs them nothing). The board's items directory cannot be
// listed, so any read of the board would fail: with no page the call
// returns before it.
func TestRefreshBoardPageWithNoPageReadsNothing(t *testing.T) {
	t.Parallel()
	if runtime.GOOS == "windows" || os.Geteuid() == 0 {
		t.Skip("needs a directory its owner cannot list")
	}
	stateDir, folder, _ := refreshBoard(t)
	items := filepath.Join(folder, workitem.ItemsDir)
	if err := os.Chmod(items, 0o000); err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = os.Chmod(items, 0o700) }) //nolint:gosec // G302: a directory, given back the mode the store made it with
	if _, err := workitem.State(folder); err == nil {
		t.Fatal("the board can still be read: the test would prove nothing")
	}
	if wrote, err := RefreshBoardPage(stateDir, folder, "the team", fixtureNow); err != nil || wrote {
		t.Fatalf("with no page: wrote %v, %v; want false and no read of the board", wrote, err)
	}
}

// setRefreshStep sets the step hook for one test, which is not parallel.
func setRefreshStep(t *testing.T, step func(string)) {
	t.Helper()
	refreshStep = step
	t.Cleanup(func() { refreshStep = func(string) {} })
}

// The second look under the lock: another writer that wrote the page
// between this one's first look and its lock leaves it nothing to write.
//
//nolint:paralleltest // it sets refreshStep, which every refresh reads
func TestRefreshBoardPageLooksAgainUnderTheLock(t *testing.T) {
	stateDir, folder, store := refreshBoard(t)
	writePage(t, stateDir, folder, pageFormat)
	addItem(t, store, "second")
	setRefreshStep(t, func(at string) {
		if at == "lock" {
			writePage(t, stateDir, folder, pageFormat) // the other writer, done first
		}
	})
	if refresh(t, stateDir, folder) {
		t.Fatal("wrote a page another writer had just made current")
	}
}

// A page the member deletes while it is being written stays deleted.
//
//nolint:paralleltest // it sets refreshStep, which every refresh reads
func TestRefreshBoardPageDeletedWhileWrittenStaysDeleted(t *testing.T) {
	stateDir, folder, store := refreshBoard(t)
	path := writePage(t, stateDir, folder, pageFormat)
	addItem(t, store, "second")
	setRefreshStep(t, func(at string) {
		if at == "write" {
			if err := os.Remove(path); err != nil {
				t.Fatal(err)
			}
		}
	})
	if refresh(t, stateDir, folder) {
		t.Fatal("wrote a page the member deleted")
	}
	if _, err := os.Stat(path); !os.IsNotExist(err) {
		t.Fatalf("the deleted page is back: %v", err)
	}
}
