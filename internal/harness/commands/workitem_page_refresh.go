// workitem_page_refresh.go writes the board's page again when the board
// has changed since it was written (work item 501, ADR 0047). The
// watcher calls it at its heartbeat; it opens nothing, sends nothing and
// prints nothing.

package commands

import (
	"bytes"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"io"
	"io/fs"
	"os"
	"path/filepath"
	"strconv"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/harness/workitem"
)

// BoardPagePath is the page `brigade work-item page` keeps for the board
// in folder when --out names none: under Brigade's state directory, so
// file sync never shares it. Only that page is ever written again.
func BoardPagePath(stateDir, folder string) string {
	return filepath.Join(stateDir, PagesDir, "board-"+filepath.Base(folder)+".html")
}

// pageStateHead is how many bytes of a page are read for its state: the
// meta element is in the page's first two hundred.
const pageStateHead = 1024

// pageState is the state of the board a page shows: the board's state
// (workitem.State) and the team's name. The page's format is apart from
// it (pageFormat), so that two binaries of different versions agree on it.
func pageState(boardState, team string) string {
	sum := sha256.Sum256([]byte(boardState + "\x00" + team))
	return hex.EncodeToString(sum[:])
}

// pageMark is what a page on disk says of itself: the state it was
// written from and its format, 0 for a page with none, such as one an
// older binary wrote.
type pageMark struct {
	state  string
	format int
}

// pageMarkOf reads the mark of the page at path from its first bytes.
func pageMarkOf(path string) (pageMark, error) {
	f, err := adapterkit.OpenNoFollow(path, os.O_RDONLY, 0)
	if err != nil {
		return pageMark{}, err
	}
	defer func() { _ = f.Close() }()
	head := make([]byte, pageStateHead)
	n, err := io.ReadFull(f, head)
	if err != nil && !errors.Is(err, io.ErrUnexpectedEOF) && !errors.Is(err, io.EOF) {
		return pageMark{}, err
	}
	head = head[:n]
	var m pageMark
	if v, ok := metaValue(head, pageStateMeta); ok {
		m.state = v
	}
	if v, ok := metaValue(head, `<meta name="brigade-page-format" content="`); ok {
		if n, err := strconv.Atoi(v); err == nil && n > 0 {
			m.format = n
		}
	}
	return m, nil
}

// metaValue is the value after open up to the next quote in head.
func metaValue(head []byte, open string) (string, bool) {
	at := bytes.Index(head, []byte(open))
	if at < 0 {
		return "", false
	}
	rest := head[at+len(open):]
	end := bytes.IndexByte(rest, '"')
	if end < 0 {
		return "", false
	}
	return string(rest[:end]), true
}

// stale says whether a page with mark m is to be written again by this
// binary for a board in state want: when the board changed, whatever the
// page's format; for the format alone only when the page's is lower than
// this binary's, never over a higher one.
func stale(m pageMark, want string) bool {
	return m.state != want || m.format < pageFormat
}

// refreshStep is called at two moments of RefreshBoardPage, "lock" before
// the lock is taken and "write" before the page is written, so that a test
// can put another writer or the member's delete there. It does nothing
// outside the tests that set it, which are not parallel.
var refreshStep = func(string) {}

// RefreshBoardPage writes the page of the board in folder again when it
// exists and is stale. It returns whether it wrote. With no page it does
// nothing at all: a member who never made the page pays one stat. With a
// page and no change it reads no change file, only directory listings and
// the page's first bytes. One writer at a time on the machine: a lock
// file beside the page, which a writer that finds it held leaves to the
// one that holds it, and the page's mark is read again under the lock, so
// the second of two watchers finds the page current. The page is replaced
// by a rename, so a failure leaves the old one whole. A page the command
// writes at the same moment carries the state it was written from, so
// whichever rename lands last, the next call finds it current or writes it
// once more.
func RefreshBoardPage(stateDir, folder, team string, now time.Time) (bool, error) {
	path := BoardPagePath(stateDir, folder)
	if _, err := os.Lstat(path); errors.Is(err, fs.ErrNotExist) {
		return false, nil
	} else if err != nil {
		return false, err
	}
	check := func() (string, bool, error) {
		board, err := workitem.State(folder)
		if err != nil {
			return "", false, err
		}
		m, err := pageMarkOf(path)
		if errors.Is(err, fs.ErrNotExist) {
			// Deleted meanwhile: the member stopped the rewrites.
			return "", false, nil
		}
		if err != nil {
			return "", false, err
		}
		return board, stale(m, pageState(board, team)), nil
	}
	if _, write, err := check(); err != nil || !write {
		return false, err
	}
	refreshStep("lock")
	//nolint:gosec // G304: the lock beside the page, under Brigade's own state directory
	lockFile, err := os.OpenFile(filepath.Join(filepath.Dir(path), "."+filepath.Base(path)+".lock"), os.O_RDWR|os.O_CREATE, 0o600)
	if err != nil {
		return false, err
	}
	defer func() { _ = lockFile.Close() }()
	if err := adapterkit.TryLockFile(lockFile); err != nil {
		if adapterkit.LockWouldBlock(err) {
			return false, nil
		}
		return false, err
	}
	board, write, err := check()
	if err != nil || !write {
		return false, err
	}
	read, err := workitem.Read(folder)
	if err != nil {
		return false, err
	}
	data := boardPageFrom(read, team, now)
	data.Reload = true
	page, err := renderBoardPage(data, pageState(board, team))
	if err != nil {
		return false, err
	}
	// The member may have deleted the page while the board was read, to
	// stop the rewrites: then it stays deleted.
	refreshStep("write")
	if _, err := os.Lstat(path); err != nil {
		return false, nil //nolint:nilerr // a page gone is no failure
	}
	if err := adapterkit.WriteAtomic(path, page); err != nil {
		return false, err
	}
	return true, nil
}
