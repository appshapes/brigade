// Package boardexchange keeps a team's board on this machine equal to the
// one on the team's Brigade server (work item 584, ADR 0058): the union of
// two sets of change files, each written once and never changed. It reads
// what this machine lacks and writes it into the board's folder, and pushes
// what the folder has and the server lacks. It knows a change file by its
// path and its content and never reads one: what the files add up to is
// package workitem's.
//
// One process on a machine does the exchange for a team and server at a
// time, the one that holds the lock ([Take]): a session's watcher for as
// long as it runs, or, when no watcher does, a `brigade work-item` for the
// length of the call. What the server is known to have is kept beside the
// lock and outside the synced folder (list.go). It can be lost: reading
// from the start makes it again.
package boardexchange

import (
	"context"
	"errors"
	"fmt"
	"io/fs"
	"log/slog"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"time"
	"unicode/utf8"

	"github.com/appshapes/brigade/internal/adapterkit"
	adlog "github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/protocol"
)

// Dir is the directory under the state directory that holds one directory
// for each team and server this machine exchanges a board with.
const Dir = "board-exchange"

const (
	lockName = "lock"
	listName = "server-has"
	wakeName = "wake"
	deepName = "read-whole"
	nextName = "read-again"
)

// A Client is the two board commands of the team's adapter
// (adapterclient.Client).
type Client interface {
	BoardPush(ctx context.Context, req *protocol.BoardPush) (*protocol.BoardPushResult, error)
	BoardChanges(ctx context.Context, req *protocol.BoardChangesRequest) (*protocol.BoardChangesResult, error)
}

// A Place says which board is exchanged: this machine's folder for it, and
// the team key, which stands for the server and the team together
// (teamstore.Key). A team that moves to another server has another key, so
// it starts a new list and its board is pushed there whole.
type Place struct {
	Folder   string
	StateDir string
	TeamKey  string
}

// dir is where the lock, the list and the wake file are.
func (p Place) dir() string { return filepath.Join(p.StateDir, Dir, p.TeamKey) }

// Known reports whether this machine has exchanged this board before.
func (p Place) Known() bool {
	fi, err := os.Lstat(filepath.Join(p.dir(), listName))
	return err == nil && fi.Mode().IsRegular()
}

// Empty reports whether the folder has no file of a board. One that cannot
// be read is not said to be empty.
func (p Place) Empty() bool {
	rels, err := changeFiles(p.Folder)
	return err == nil && len(rels) == 0
}

// Arrived reports whether this machine has read the server's board to its
// end at least once.
func (p Place) Arrived() bool {
	l, err := readList(filepath.Join(p.dir(), listName))
	return err == nil && l.whole
}

// A State is what this machine knows of the server's board at one moment:
// two that are equal say that nothing was read in between.
type State struct {
	// Whole says that the server's board was read to its end.
	Whole bool
	size  int64
	// At is when something of the server's was written down last, the zero
	// time where nothing was.
	At time.Time
}

// State is that knowledge now. The holder says that the board is not whole
// before it writes the first file of several, so a folder read between two
// equal states that are whole held no half of an answer.
func (p Place) State() State {
	path := filepath.Join(p.dir(), listName)
	fi, err := os.Lstat(path)
	if err != nil {
		return State{}
	}
	return State{Whole: p.Arrived(), size: fi.Size(), At: fi.ModTime()}
}

// Behind asks the server, once and with nothing written, whether it has a
// change that the folder lacks. It is for a command beside the process that
// does the exchange: that one follows the server and learns nothing of a line
// that is lost. A server that does not answer is the error.
func (p Place) Behind(ctx context.Context, client Client) (bool, error) {
	l, err := readList(filepath.Join(p.dir(), listName))
	if err != nil {
		return false, err
	}
	limit := firstLimit
	res, err := client.BoardChanges(ctx, &protocol.BoardChangesRequest{After: l.cursor, Limit: &limit})
	if err != nil {
		return false, err
	}
	if res.More || res.Reset {
		return true, nil
	}
	// One that this machine pushed is there before it is read back.
	return slices.ContainsFunc(res.Changes, func(c protocol.BoardChange) bool {
		_, err := os.Lstat(filepath.Join(p.Folder, filepath.FromSlash(c.Path)))
		return err != nil
	}), nil
}

// Lacks reports whether the server has work items by the list and the
// folder has not one of their files: a folder that was deleted, and not an
// empty board.
func (p Place) Lacks() bool {
	l, err := readList(filepath.Join(p.dir(), listName))
	if err != nil {
		return false
	}
	lacks := false
	for rel := range l.has {
		if !strings.HasPrefix(rel, "items/") {
			continue
		}
		if _, err := os.Lstat(filepath.Join(p.Folder, filepath.FromSlash(rel))); err == nil {
			return false
		}
		lacks = true
	}
	return lacks
}

// Wake tells the process that does the exchange that the folder has a file
// it may not have pushed: one whose own push did not get through.
func (p Place) Wake() error {
	if err := adapterkit.MkdirPrivate(p.dir()); err != nil {
		return err
	}
	return adapterkit.WriteAtomic(filepath.Join(p.dir(), wakeName), []byte(time.Now().UTC().Format(time.RFC3339Nano)+"\n"))
}

// Woken is when Wake was last called, the zero time for never.
func (p Place) Woken() time.Time {
	fi, err := os.Lstat(filepath.Join(p.dir(), wakeName))
	if err != nil {
		return time.Time{}
	}
	return fi.ModTime()
}

// ErrHeld is Take while another process of this machine does the exchange.
var ErrHeld = errors.New("boardexchange: another process of this machine exchanges this board")

// An Exchange is the held lock and what goes with it. It is not safe for
// use by two goroutines.
type Exchange struct {
	place  Place
	client Client
	log    *slog.Logger
	lock   *os.File
	list   *list

	// settled is what a push was answered about since the last deep check,
	// by path: the hash of the content the answer was for. That content is
	// not pushed again, whether the server took it, had it or refused it.
	// What the server HAS is the list's alone, and a file that it took and
	// lost before it was read back goes there again after a deep check.
	settled map[string]hash
	// blocked says that a file the folder does not take was said already.
	blocked bool
	// limit and bytes bound the next request, to be read and to be pushed.
	// They begin small and double with each answer, so that a slow line,
	// or a command's short budget, gets something done with each request.
	limit, bytes int
	// again and wait hold up the next reading from the start, which a
	// folder that something keeps deleting from, or that refuses a file,
	// would ask for at every check. The file nextName keeps them for the
	// next holder: a command lives for one check.
	again time.Time
	wait  time.Duration
	// barren says that a reading from the start left the folder with no
	// work item: it takes none, and is held up as any other then.
	barren bool
	// pause holds up the next push, as the server asked.
	pause time.Time
}

// Take takes the lock, or answers ErrHeld. The lock is the system's: it
// ends with the process that holds it, whatever that process did.
func Take(place Place, client Client, log *slog.Logger) (*Exchange, error) {
	if !filepath.IsAbs(place.Folder) || !filepath.IsAbs(place.StateDir) || place.TeamKey == "" {
		return nil, errors.New("boardexchange: a board's folder and the state directory are absolute paths, and its team has a key")
	}
	if err := adapterkit.MkdirPrivate(place.dir()); err != nil {
		return nil, err
	}
	lock, err := adapterkit.OpenNoFollow(filepath.Join(place.dir(), lockName), os.O_RDWR|os.O_CREATE, 0o600)
	if err != nil {
		return nil, err
	}
	if err := adapterkit.TryLockFile(lock); err != nil {
		_ = lock.Close()
		if adapterkit.LockWouldBlock(err) {
			return nil, ErrHeld
		}
		return nil, err
	}
	l, err := openList(filepath.Join(place.dir(), listName))
	if err != nil {
		adapterkit.UnlockFile(lock)
		return nil, err
	}
	x := &Exchange{
		place: place, client: client, log: log, lock: lock, list: l,
		settled: map[string]hash{}, limit: firstLimit, bytes: firstBytes,
	}
	x.again, x.wait = readNext(filepath.Join(place.dir(), nextName))
	return x, nil
}

// readNext is the time before which the board is not read from the start
// again, and the wait that led to it; none when the file is absent or says
// nothing usable.
func readNext(path string) (time.Time, time.Duration) {
	data, err := os.ReadFile(path) // #nosec G304 -- a fixed name in Brigade's own state directory
	if err != nil {
		return time.Time{}, 0
	}
	at, wait, _ := strings.Cut(strings.TrimSpace(string(data)), " ")
	again, err := time.Parse(time.RFC3339, at)
	if err != nil {
		return time.Time{}, 0
	}
	d, err := time.ParseDuration(wait)
	if err != nil || d < 0 || d > maxAgain {
		return time.Time{}, 0
	}
	return again, d
}

// holdUp sets the wait after which the board may be read from the start
// again, for this holder and the next; none is no wait.
func (x *Exchange) holdUp(now time.Time, wait time.Duration) error {
	if wait == 0 && x.wait == 0 {
		return nil
	}
	x.wait, x.again = wait, now.Add(wait)
	return adapterkit.WriteAtomic(filepath.Join(x.place.dir(), nextName), []byte(x.again.UTC().Format(time.RFC3339)+" "+wait.String()+"\n"))
}

// firstLimit and firstBytes bound the first request.
const (
	firstLimit = 64
	firstBytes = 128 << 10
)

// answered takes the outcome of one request into the bounds of the next.
func (x *Exchange) answered(err error) {
	if err != nil {
		x.limit, x.bytes = firstLimit, firstBytes
		return
	}
	x.limit = min(2*x.limit, protocol.MaxBoardChanges)
	x.bytes = min(2*x.bytes, protocol.MaxBoardChangeBytes)
}

// DeepDue reports whether no check of this machine has read every file for
// as long as every. A watcher counts for itself; a command, which lives for
// a moment, asks here.
func (x *Exchange) DeepDue(now time.Time, every time.Duration) bool {
	fi, err := os.Lstat(filepath.Join(x.place.dir(), deepName))
	return err != nil || now.Sub(fi.ModTime()) >= every
}

// Release gives the lock up.
func (x *Exchange) Release() {
	x.list.close()
	adapterkit.UnlockFile(x.lock)
}

// Cursor is where the next reading goes on from, "" for the beginning.
func (x *Exchange) Cursor() string { return x.list.cursor }

// Whole reports whether the server's board was read to its end.
func (x *Exchange) Whole() bool { return x.list.whole }

// Apply takes one answer of the server's: its changes are written into the
// folder, then the list has them, then the cursor stands behind them. After
// a failure the list has the cursor it had, so nothing that was not written
// is ever taken for read.
func (x *Exchange) Apply(changes []protocol.BoardChange, cursor string, more, reset bool) error {
	if reset {
		if err := x.forget(); err != nil {
			return err
		}
	}
	// A few files are written as every file of Brigade's is. Many are
	// written without a sync of each, which takes twenty seconds for a
	// board that is written in half a second: a file the system then loses
	// in a crash is not the one the list says, and the next deep check
	// puts it back.
	write := adapterkit.WriteAtomic
	if len(changes) > bulkOver || !x.list.whole {
		write = adapterkit.WriteUnsynced
	}
	if (len(changes) > 1 || more) && x.list.whole {
		// A reader of the folder must not take half of this answer for the
		// board: a clash of two numbers may be mended in the other half.
		if err := x.list.save(x.list.cursor, false); err != nil {
			return err
		}
	}
	dirs := map[string]error{}
	for i := range changes {
		c := &changes[i]
		h := hashOf(c.Content)
		if err := x.put(c, h, write, dirs); err != nil {
			return err
		}
		x.list.add(c.Path, h)
	}
	return x.list.save(cursor, !more)
}

// bulkOver is how many files of one answer are still written with a sync of
// each.
const bulkOver = 20

// put writes one file of the server's, unless the folder has it as it is.
// Something else where the file or a directory of its path belongs is a
// teammate's machine's doing: nothing is written through it or over it, and
// the board goes on without the file, as its readers do. So it does where
// the folder refuses this one file. Anything else, a full disk above all,
// is the whole folder's and stops the reading.
func (x *Exchange) put(c *protocol.BoardChange, h hash, write func(string, []byte) error, dirs map[string]error) error {
	if !protocol.ValidBoardPath(c.Path) {
		return errors.New("boardexchange: a change of the server's has a path no change file has")
	}
	path := filepath.Join(x.place.Folder, filepath.FromSlash(c.Path))
	dir := filepath.Dir(path)
	err, seen := dirs[dir]
	if !seen {
		err = boardDir(x.place.Folder, c.Path)
		dirs[dir] = err
	}
	if err == nil {
		if have, err := readChange(path); err == nil && hashOf(have) == h {
			return nil
		}
		err = write(path, []byte(c.Content))
	}
	if err == nil || !errors.Is(err, errNotADirectory) && !errors.Is(err, fs.ErrPermission) && !obstructed(x.place.Folder, c.Path) {
		return err
	}
	if !x.blocked {
		x.blocked = true
		x.log.Warn("a change of the team's board could not be written, and the board goes on without it", slog.String("change", c.Path), adlog.Err(err))
	}
	return nil
}

var errNotADirectory = errors.New("boardexchange: a directory of the board is not a directory")

// obstructed reports whether something that is no file stands at a change's
// path, or something that is no directory where one of its directories
// belongs. Reading the board again does not help there.
func obstructed(folder, rel string) bool {
	for i := range len(rel) {
		if rel[i] != '/' {
			continue
		}
		if fi, err := os.Lstat(filepath.Join(folder, filepath.FromSlash(rel[:i]))); err == nil && !fi.IsDir() {
			return true
		}
	}
	fi, err := os.Lstat(filepath.Join(folder, filepath.FromSlash(rel)))
	return err == nil && fi.IsDir()
}

// boardDir makes the directories of a change's path, each of them a real
// one: no symlink a teammate's machine put there is followed.
func boardDir(folder, rel string) error {
	if err := os.MkdirAll(folder, 0o700); err != nil {
		return err
	}
	for i := range len(rel) {
		if rel[i] != '/' {
			continue
		}
		dir := filepath.Join(folder, filepath.FromSlash(rel[:i]))
		if err := os.Mkdir(dir, 0o700); err != nil && !errors.Is(err, fs.ErrExist) {
			return err
		}
		fi, err := os.Lstat(dir)
		if err != nil {
			return err
		}
		if !fi.IsDir() {
			return errNotADirectory
		}
	}
	return nil
}

// Read reads what the server has after the cursor, to its end. A server
// that says there is more and brings nothing it had not brought before, or
// begins again a second time, is not asked on.
func (x *Exchange) Read(ctx context.Context) error {
	read, resets := map[string]bool{}, 0
	for {
		limit := x.limit
		res, err := x.client.BoardChanges(ctx, &protocol.BoardChangesRequest{After: x.list.cursor, Limit: &limit})
		x.answered(err)
		if err != nil {
			return err
		}
		if err := x.Apply(res.Changes, res.Cursor, res.More, res.Reset); err != nil {
			return err
		}
		if !res.More {
			return nil
		}
		if res.Reset {
			clear(read)
			resets++
		}
		further := false
		for i := range res.Changes {
			if path := res.Changes[i].Path; !read[path] {
				read[path], further = true, true
			}
		}
		if !further || resets > 1 {
			return errors.New("boardexchange: the server says there is more and does not go on")
		}
	}
}

// forget empties the list: nothing is known of what the server has.
func (x *Exchange) forget() error {
	clear(x.settled)
	return x.list.reset()
}

// Check compares the folder with the list. It pushes what the server does
// not have, and reads the board again from the start when a file the server
// has is gone from the folder or, in a deep check, is not what the server
// has: Brigade never writes a change file twice and never removes one, so
// the folder's copy is wrong and the server's is written over it. A deep
// check reads every file, and pushes again what was pushed and never read
// back. Whatever Check could not do the next one does.
func (x *Exchange) Check(ctx context.Context, now time.Time, deep bool) error {
	if deep {
		clear(x.settled)
	}
	if !x.list.whole {
		if err := x.Read(ctx); err != nil {
			return err
		}
	}
	rels, err := changeFiles(x.place.Folder)
	if err != nil {
		return err
	}
	if err := x.pushMissing(ctx, now, rels); err != nil {
		return err
	}
	wrong := x.wrong(rels, deep)
	if deep {
		if err := adapterkit.WriteAtomic(filepath.Join(x.place.dir(), deepName), []byte(now.UTC().Format(time.RFC3339)+"\n")); err != nil {
			return err
		}
	}
	if wrong == 0 {
		return x.holdUp(now, 0)
	}
	// A folder with nothing of the board is read again at once, however long
	// the wait has grown: until then every command on this machine refuses,
	// and says to run it again in a moment.
	if empty := x.place.Lacks(); !empty || x.barren {
		if now.Before(x.again) && x.again.Sub(now) <= maxAgain {
			return nil
		}
		if err := x.holdUp(now, min(max(2*x.wait, minAgain), maxAgain)); err != nil {
			return err
		}
	}
	x.log.Info("files of the team's board are gone from this machine or were changed; reading the board again from the start", slog.Int("files", wrong))
	if err := x.forget(); err != nil {
		return err
	}
	if err := x.Read(ctx); err != nil {
		return err
	}
	x.barren = x.place.Lacks()
	return nil
}

// minAgain and maxAgain bound the wait between two readings from the start.
const (
	minAgain = 30 * time.Second
	maxAgain = time.Hour
)

// wrong counts the files the server has that the folder lacks and, in a
// deep check, the ones it has otherwise. One that something stands in the
// way of is left out for as long as it does.
func (x *Exchange) wrong(rels []string, deep bool) int {
	have := make(map[string]bool, len(rels))
	for _, rel := range rels {
		have[rel] = true
	}
	n := 0
	for rel, h := range x.list.has {
		switch {
		case !have[rel]:
			if !obstructed(x.place.Folder, rel) {
				n++
			}
		case deep:
			if content, err := readChange(filepath.Join(x.place.Folder, filepath.FromSlash(rel))); err != nil || hashOf(content) != h {
				n++
			}
		}
	}
	return n
}

// pushMissing pushes the files the list does not have, but for the ones a
// push was answered about already.
func (x *Exchange) pushMissing(ctx context.Context, now time.Time, rels []string) error {
	if now.Before(x.pause) {
		return nil
	}
	b := batch{most: x.bytes}
	send := func() error {
		if len(b.changes) == 0 {
			return nil
		}
		sent := b.changes
		answered, err := push(ctx, x.client, x.place.Folder, sent, x.log)
		x.answered(err)
		b = batch{most: x.bytes}
		var perr *protocol.Error
		if errors.As(err, &perr) && perr.RetryAfterMS > 0 {
			x.pause = now.Add(time.Duration(perr.RetryAfterMS) * time.Millisecond)
		}
		if err != nil {
			return err
		}
		for i := range sent {
			if answered[sent[i].Path] {
				x.settled[sent[i].Path] = hashOf(sent[i].Content)
			}
		}
		return nil
	}
	for _, rel := range rels {
		if _, ok := x.list.has[rel]; ok {
			continue
		}
		content, err := readChange(filepath.Join(x.place.Folder, filepath.FromSlash(rel)))
		if err != nil {
			// Gone meanwhile, or no change file for all its name: its
			// readers skip it too.
			continue
		}
		if h, ok := x.settled[rel]; ok && h == hashOf(content) {
			continue
		}
		if !b.fits(content) {
			if err := send(); err != nil {
				return err
			}
		}
		b.add(rel, content)
	}
	return send()
}

// A batch is the changes of one push, within its bounds (4.4.11).
type batch struct {
	changes     []protocol.BoardChange
	bytes, most int
}

func (b *batch) fits(content string) bool {
	return len(b.changes) == 0 || len(b.changes) < protocol.MaxBoardChanges && b.bytes+len(content) <= b.most
}

func (b *batch) add(rel, content string) {
	b.changes = append(b.changes, protocol.BoardChange{Path: rel, Content: content})
	b.bytes += len(content)
}

// push is one `board push`. Where the server has other content under a
// path, its copy is written over the folder's: one name has one content,
// the first the server got. answered is the paths the answer names; any
// other did not fit in it, or the server cannot tell of it yet, and is pushed
// again.
func push(ctx context.Context, client Client, folder string, changes []protocol.BoardChange, log *slog.Logger) (answered map[string]bool, err error) {
	res, err := client.BoardPush(ctx, &protocol.BoardPush{Changes: changes})
	if err != nil {
		return nil, err
	}
	answered = make(map[string]bool, len(changes))
	for _, rel := range slices.Concat(res.Accepted, res.Known) {
		answered[rel] = true
	}
	for _, r := range res.Refused {
		answered[r.Path] = true
		log.Warn("the team's server does not take a file of the board", slog.String("change", r.Path), slog.String("reason", r.Reason))
	}
	for i := range res.Differs {
		c := &res.Differs[i]
		// Only a path that was pushed: the answer names nothing else, and
		// nothing else is written for it.
		if !slices.ContainsFunc(changes, func(p protocol.BoardChange) bool { return p.Path == c.Path }) {
			continue
		}
		answered[c.Path] = true
		if err := boardDir(folder, c.Path); err != nil {
			log.Warn("the server's copy of a file of the board could not be written", slog.String("change", c.Path), adlog.Err(err))
			continue
		}
		if err := adapterkit.WriteAtomic(filepath.Join(folder, filepath.FromSlash(c.Path)), []byte(c.Content)); err != nil {
			return answered, err
		}
		log.Info("a file of the board differed from the server's and has its content now", slog.String("change", c.Path))
	}
	return answered, nil
}

// Push pushes the files just written into the folder, without the lock: it
// changes nothing of what is known of the server, which only its own
// answers to a reading do. An error means that some may not have got there;
// the next check pushes them.
func Push(ctx context.Context, client Client, folder string, rels []string, log *slog.Logger) error {
	b := batch{most: protocol.MaxBoardChangeBytes}
	send := func() error {
		sent := b.changes
		b = batch{most: protocol.MaxBoardChangeBytes}
		answered, err := push(ctx, client, folder, sent, log)
		if err == nil && len(answered) < len(sent) {
			err = fmt.Errorf("boardexchange: the server answered about %d of %d files", len(answered), len(sent))
		}
		return err
	}
	for _, rel := range rels {
		content, err := readChange(filepath.Join(folder, filepath.FromSlash(rel)))
		if err != nil {
			return err
		}
		if !b.fits(content) {
			if err := send(); err != nil {
				return err
			}
		}
		b.add(rel, content)
	}
	if len(b.changes) == 0 {
		return nil
	}
	return send()
}

// PushAll pushes every change file of the folder to a server that may have
// none of them, as Push does: one that is no change for all its name is
// passed over.
func PushAll(ctx context.Context, client Client, folder string, log *slog.Logger) error {
	rels, err := changeFiles(folder)
	if err != nil {
		return err
	}
	rels = slices.DeleteFunc(rels, func(rel string) bool {
		_, err := readChange(filepath.Join(folder, filepath.FromSlash(rel)))
		return err != nil
	})
	return Push(ctx, client, folder, rels, log)
}

// errNoChange is a file that no reader of a board takes, whatever its name.
var errNoChange = errors.New("boardexchange: not a change file")

// readChange is a change file's content, by the rules every read of a
// synced folder keeps: a regular file, no symlink followed, no longer than
// a change can be, and UTF-8.
func readChange(path string) (string, error) {
	f, err := adapterkit.OpenNoFollow(path, os.O_RDONLY, 0)
	if err != nil {
		return "", err
	}
	defer func() { _ = f.Close() }()
	fi, err := f.Stat()
	if err != nil {
		return "", err
	}
	if !fi.Mode().IsRegular() || fi.Size() > protocol.MaxBoardChangeBytes {
		return "", errNoChange
	}
	data := make([]byte, fi.Size())
	if _, err := readFull(f, data); err != nil {
		return "", err
	}
	if !utf8.Valid(data) {
		return "", errNoChange
	}
	return string(data), nil
}

// changeFiles is every file of the folder whose path is a change's, sorted.
// A folder that is not there yet has none.
func changeFiles(folder string) ([]string, error) {
	var out []string
	var walk func(rel string, depth int) error
	walk = func(rel string, depth int) error {
		entries, err := os.ReadDir(filepath.Join(folder, filepath.FromSlash(rel)))
		if errors.Is(err, fs.ErrNotExist) {
			return nil
		}
		if err != nil {
			return err
		}
		for _, e := range entries {
			child := e.Name()
			if rel != "" {
				child = rel + "/" + child
			}
			switch {
			case e.IsDir():
				if depth < 2 && protocol.ValidBoardDir(e.Name()) {
					if err := walk(child, depth+1); err != nil {
						return err
					}
				}
			case e.Type().IsRegular() && protocol.ValidBoardPath(child):
				out = append(out, child)
			}
		}
		return nil
	}
	fi, err := os.Lstat(folder)
	if errors.Is(err, fs.ErrNotExist) {
		return nil, nil
	}
	if err != nil {
		return nil, err
	}
	if !fi.IsDir() {
		return nil, errNotADirectory
	}
	if err := walk("", 0); err != nil {
		return nil, err
	}
	// The people first (4.4.12): a server that a board moves to has the
	// persons it names before it asks its owner who somebody is.
	slices.SortFunc(out, func(a, b string) int {
		if x, y := strings.HasPrefix(a, "people/"), strings.HasPrefix(b, "people/"); x != y {
			if x {
				return -1
			}
			return 1
		}
		return strings.Compare(a, b)
	})
	return out, nil
}
