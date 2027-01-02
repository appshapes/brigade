package boardexchange

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/protocol"
)

// A server is a team's board as the contract's section 3d keeps it: one
// content for each path, in the order it got them, with a cursor that is
// the position and the server's own mark.
type server struct {
	mark    string
	files   []protocol.BoardChange
	page    int // how many changes one answer carries, 0 for all
	refuse  map[string]bool
	mute    map[string]bool // pushed paths the answer leaves out
	err     error           // what every request is answered, when set
	pushes  [][]string
	reads   []string // the cursor of each reading
	readErr int      // the reading that fails, counted from 1
	limits  []int    // the limit of each reading
	answer  func() *protocol.BoardChangesResult
}

func (s *server) has(path string) (string, bool) {
	for _, f := range s.files {
		if f.Path == path {
			return f.Content, true
		}
	}
	return "", false
}

func (s *server) BoardPush(_ context.Context, req *protocol.BoardPush) (*protocol.BoardPushResult, error) {
	if s.err != nil {
		return nil, s.err
	}
	if err := req.Validate(); err != nil {
		return nil, err
	}
	res := &protocol.BoardPushResult{}
	var paths []string
	for _, c := range req.Changes {
		paths = append(paths, c.Path)
		have, ok := s.has(c.Path)
		switch {
		case s.mute[c.Path]:
		case s.refuse[c.Path]:
			res.Refused = append(res.Refused, protocol.BoardRefused{Path: c.Path, Reason: protocol.BoardRefusedNotJSON})
		case !ok:
			s.files = append(s.files, c)
			res.Accepted = append(res.Accepted, c.Path)
		case have == c.Content:
			res.Known = append(res.Known, c.Path)
		default:
			res.Differs = append(res.Differs, protocol.BoardChange{Path: c.Path, Content: have})
		}
	}
	s.pushes = append(s.pushes, paths)
	return res, nil
}

func (s *server) BoardChanges(_ context.Context, req *protocol.BoardChangesRequest) (*protocol.BoardChangesResult, error) {
	s.reads = append(s.reads, req.After)
	if req.Limit != nil {
		s.limits = append(s.limits, *req.Limit)
	}
	if s.answer != nil {
		return s.answer(), nil
	}
	if s.err != nil {
		return nil, s.err
	}
	if s.readErr == len(s.reads) {
		return nil, &protocol.Error{Code: protocol.CodeUnavailable, Message: "gone"}
	}
	from, reset := 0, false
	if req.After != "" {
		text, ours := strings.CutPrefix(req.After, s.mark+"/")
		n, err := strconv.Atoi(text)
		if !ours || err != nil || n > len(s.files) {
			reset = true
		} else {
			from = n
		}
	}
	to := len(s.files)
	if s.page > 0 {
		to = min(to, from+s.page)
	}
	return &protocol.BoardChangesResult{
		Changes: slices.Clone(s.files[from:to]), Cursor: s.mark + "/" + strconv.Itoa(to), More: to < len(s.files), Reset: reset,
	}, nil
}

// rel is a change file's path: the n-th of a work item.
func rel(n int) string {
	return fmt.Sprintf("items/00000000000000aa/%09d-1767225600000-0000%04x.json", n, n)
}

func content(n int) string { return fmt.Sprintf("{\"v\":1,\"seq\":%d}\n", n) }

type fixture struct {
	t      *testing.T
	server *server
	place  Place
	now    time.Time
}

func newFixture(t *testing.T, onServer int) *fixture {
	t.Helper()
	dir := t.TempDir()
	f := &fixture{
		t: t, server: &server{mark: "a"}, now: time.Date(2026, 12, 23, 12, 0, 0, 0, time.UTC),
		place: Place{Folder: filepath.Join(dir, "boards", "b"), StateDir: dir, TeamKey: "0123456789abcdef0123456789abcdef"},
	}
	for n := 1; n <= onServer; n++ {
		f.server.files = append(f.server.files, protocol.BoardChange{Path: rel(n), Content: content(n)})
	}
	return f
}

func (f *fixture) take() *Exchange {
	f.t.Helper()
	x, err := Take(f.place, f.server, slog.New(slog.DiscardHandler))
	if err != nil {
		f.t.Fatal(err)
	}
	f.t.Cleanup(x.Release)
	return x
}

func (f *fixture) check(x *Exchange, deep bool) {
	f.t.Helper()
	if err := x.Check(f.t.Context(), f.now, deep); err != nil {
		f.t.Fatal(err)
	}
}

func (f *fixture) path(rel string) string {
	return filepath.Join(f.place.Folder, filepath.FromSlash(rel))
}

func (f *fixture) write(rel, content string) {
	f.t.Helper()
	if err := os.MkdirAll(filepath.Dir(f.path(rel)), 0o700); err != nil {
		f.t.Fatal(err)
	}
	if err := os.WriteFile(f.path(rel), []byte(content), 0o600); err != nil {
		f.t.Fatal(err)
	}
}

// holds fails the test unless the folder has the first n files.
func (f *fixture) holds(n int) {
	f.t.Helper()
	have, err := changeFiles(f.place.Folder)
	if err != nil || len(have) != n {
		f.t.Fatalf("the folder has %d files (%v), want %d: %v", len(have), err, n, have)
	}
	for i := 1; i <= n; i++ {
		if got, err := os.ReadFile(f.path(rel(i))); err != nil || string(got) != content(i) {
			f.t.Fatalf("file %d is %q, %v", i, got, err)
		}
	}
}

func TestAnEmptyFolderIsFilledAndTheNextReadingGoesOnFromThere(t *testing.T) {
	t.Parallel()
	for _, page := range []int{0, 7} {
		f := newFixture(t, 50)
		f.server.page = page
		if f.place.Known() || f.place.Arrived() {
			t.Fatal("a board that was never exchanged is known")
		}
		x := f.take()
		f.check(x, true)
		f.holds(50)
		if !x.Whole() || x.Cursor() != "a/50" || !f.place.Known() || !f.place.Arrived() {
			t.Fatalf("after the first reading: whole %v, cursor %q", x.Whole(), x.Cursor())
		}
		if len(f.server.pushes) != 0 {
			t.Fatalf("what the server has was pushed: %v", f.server.pushes)
		}
		x.Release()

		f.server.files = append(f.server.files, protocol.BoardChange{Path: rel(51), Content: content(51)})
		f.server.reads = nil
		x = f.take()
		if err := x.Read(t.Context()); err != nil {
			t.Fatal(err)
		}
		f.holds(51)
		if !slices.Equal(f.server.reads, []string{"a/50"}) {
			t.Fatalf("the second session read from %q", f.server.reads)
		}
	}
}

// A reading that stops half way goes on from the last page that was
// written, and a board that is not there whole does not say it is.
func TestAReadingThatStopsGoesOnWhereItWas(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 30)
	f.server.page, f.server.readErr = 10, 2
	x := f.take()
	if err := x.Read(t.Context()); err == nil {
		t.Fatal("the reading did not fail")
	}
	f.holds(10)
	if x.Whole() || f.place.Arrived() || !f.place.Known() {
		t.Fatal("ten files of thirty are called the board")
	}
	x.Release()
	x = f.take()
	if x.Whole() || x.Cursor() != "a/10" {
		t.Fatalf("taken again: whole %v, cursor %q", x.Whole(), x.Cursor())
	}
	f.check(x, false)
	f.holds(30)
	if !slices.Equal(f.server.reads, []string{"", "a/10", "a/10", "a/20"}) {
		t.Fatalf("the readings: %q", f.server.reads)
	}
}

func TestWhatTheServerLacksIsPushedOnce(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 2)
	x := f.take()
	for n := 1; n <= 4; n++ {
		f.write(rel(n), content(n))
	}
	bad := "lists/000000001-1767225600000-00000001.json"
	f.write(bad, "not a change")
	f.server.refuse = map[string]bool{bad: true}
	// Nothing of these is a change file.
	for _, name := range []string{".stfolder/x", "items/.x.tmp-1", "items/00000000000000aa/notes.txt", "items/a/b/c/000000001-1767225600000-00000001.json", "000000001-1767225600000-00000001.json"} {
		f.write(name, "{}")
	}
	f.write("roadmap/000000001-1767225600000-00000001.json", "\xff{}")
	f.check(x, true)
	if want := [][]string{{rel(3), rel(4), bad}}; !slices.EqualFunc(f.server.pushes, want, slices.Equal) {
		t.Fatalf("pushed %v, want %v", f.server.pushes, want)
	}
	f.check(x, false)
	f.check(x, false)
	if len(f.server.pushes) != 1 {
		t.Fatalf("pushed again: %v", f.server.pushes[1:])
	}
	// What was refused is pushed once it has another content.
	f.server.refuse = nil
	f.write(bad, "{}")
	f.check(x, false)
	if want := []string{bad}; len(f.server.pushes) != 2 || !slices.Equal(f.server.pushes[1], want) {
		t.Fatalf("a mended file: %v, want %v", f.server.pushes[1:], want)
	}
	f.server.pushes, f.server.files = f.server.pushes[:1], f.server.files[:len(f.server.files)-1]
	f.server.refuse = map[string]bool{bad: true}
	// A server that took a file and lost it before it was read back gets it
	// again after a deep check.
	f.server.files = f.server.files[:len(f.server.files)-1]
	f.check(x, true)
	if _, ok := f.server.has(rel(4)); !ok {
		t.Fatal("a file the server lost was not pushed again")
	}
	f.server.pushes = f.server.pushes[:1]
	// The next to hold the lock knows what was read, and not what was pushed.
	x.Release()
	x = f.take()
	if err := x.Read(t.Context()); err != nil {
		t.Fatal(err)
	}
	f.check(x, false)
	if want := []string{bad}; len(f.server.pushes) != 2 || !slices.Equal(f.server.pushes[1], want) {
		t.Fatalf("the next holder pushed %v, want %v", f.server.pushes[1:], want)
	}
}

// TestAReasonOfTomorrowIsARefusal: a server of a later version may refuse a
// change with a word that this build does not know. The rest of the push is
// taken, the change is not pushed again before the next deep check, and the
// log has the word.
func TestAReasonOfTomorrowIsARefusal(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	for n := 1; n <= 3; n++ {
		f.write(rel(n), content(n))
	}
	later := laterServer{f.server, rel(2)}
	var said strings.Builder
	x, err := Take(f.place, later, slog.New(slog.NewTextHandler(&said, nil)))
	if err != nil {
		t.Fatal(err)
	}
	defer x.Release()
	f.check(x, true)
	f.check(x, false)
	f.check(x, false)
	if want := [][]string{{rel(1), rel(3)}}; !slices.EqualFunc(f.server.pushes, want, slices.Equal) {
		t.Fatalf("taken %v, want %v once", f.server.pushes, want)
	}
	if got := strings.Count(said.String(), "a_word_of_tomorrow"); got != 1 || !strings.Contains(said.String(), rel(2)) {
		t.Fatalf("the word is in the log %d times, want once with its path:\n%s", got, said.String())
	}
}

// A laterServer refuses one path with a word that nobody knows yet.
type laterServer struct {
	*server
	path string
}

func (s laterServer) BoardPush(ctx context.Context, req *protocol.BoardPush) (*protocol.BoardPushResult, error) {
	rest := slices.DeleteFunc(slices.Clone(req.Changes), func(c protocol.BoardChange) bool { return c.Path == s.path })
	if len(rest) == len(req.Changes) {
		return s.server.BoardPush(ctx, req)
	}
	res, err := s.server.BoardPush(ctx, &protocol.BoardPush{Changes: rest})
	if err == nil {
		res.Refused = append(res.Refused, protocol.BoardRefused{Path: s.path, Reason: "a_word_of_tomorrow"})
	}
	return res, err
}

func TestAPushKeepsToItsBounds(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	x := f.take()
	const small = protocol.MaxBoardChanges + 3
	for n := 1; n <= small; n++ {
		f.write(rel(n), content(n))
	}
	big := `{"v":"` + strings.Repeat("x", protocol.MaxBoardChangeBytes-9) + `"}` + "\n"
	f.write(rel(small+1), big)
	f.write(rel(small+2), content(small+2))
	f.write(rel(small+3), big+" ") // longer than a change can be
	f.check(x, false)
	var sizes []int
	for _, p := range f.server.pushes {
		sizes = append(sizes, len(p))
	}
	if !slices.Equal(sizes, []int{protocol.MaxBoardChanges, 3, 1, 1}) || len(f.server.files) != small+2 {
		t.Fatalf("pushes of %v, and the server has %d files", sizes, len(f.server.files))
	}
}

// One name has one content, the first the server got.
func TestTheServersCopyIsWrittenOverAnother(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	x := f.take()
	f.check(x, false)
	f.write(rel(1), content(9))
	f.server.files = append(f.server.files, protocol.BoardChange{Path: rel(1), Content: content(1)})
	f.check(x, false)
	f.holds(1)
	if err := Push(t.Context(), f.server, f.place.Folder, []string{rel(1)}, slog.New(slog.DiscardHandler)); err != nil {
		t.Fatal(err)
	}
}

func TestAFileThatIsGoneOrChangedComesBack(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 3)
	x := f.take()
	f.check(x, true)
	if err := os.Remove(f.path(rel(2))); err != nil {
		t.Fatal(err)
	}
	f.check(x, false)
	f.holds(3)

	f.write(rel(3), content(9))
	reads := len(f.server.reads)
	f.now = f.now.Add(time.Hour)
	f.check(x, false)
	if len(f.server.reads) != reads {
		t.Fatal("a check of the names read the board again")
	}
	f.check(x, true)
	f.holds(3)
	if len(f.server.pushes) != 0 {
		t.Fatalf("pushed %v", f.server.pushes)
	}
}

// Something that deletes a file again and again does not have the board
// read again at every check.
func TestAFolderThatKeepsLosingAFileIsNotReadAgainAtEveryCheck(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 3)
	x := f.take()
	f.check(x, true)
	from := len(f.server.reads)
	for range 120 {
		if err := os.Remove(f.path(rel(2))); err != nil && !os.IsNotExist(err) {
			t.Fatal(err)
		}
		f.check(x, false)
		f.now = f.now.Add(30 * time.Second)
	}
	if n := len(f.server.reads) - from; n < 5 || n > 8 {
		t.Fatalf("an hour of checks read the board %d times from the start", n)
	}
	// Once a check finds the folder whole, the next file that goes comes
	// back at once.
	f.now = f.now.Add(2 * maxAgain)
	f.check(x, false)
	f.check(x, false)
	if err := os.Remove(f.path(rel(2))); err != nil {
		t.Fatal(err)
	}
	f.check(x, false)
	f.holds(3)
}

// A folder that has nothing of the board is filled by the next check,
// whatever the wait of a file that keeps going has grown to: the commands
// refuse until then. One that takes nothing waits as a file does.
func TestAnEmptyFolderWaitsForNothing(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 3)
	x := f.take()
	f.check(x, true)
	for range 40 {
		if err := os.Remove(f.path(rel(2))); err != nil && !os.IsNotExist(err) {
			t.Fatal(err)
		}
		f.check(x, false)
		f.now = f.now.Add(30 * time.Second)
	}
	empty := func() {
		t.Helper()
		if err := os.RemoveAll(f.place.Folder); err != nil {
			t.Fatal(err)
		}
	}
	for range 3 {
		empty()
		f.check(x, false)
		f.holds(3)
	}
	x.Release()
	empty()
	x = f.take() // a command, which begins anew
	f.check(x, false)
	f.holds(3)

	// Something in the way of every work item, and a list's file that goes:
	// the board is read again for the one, and not at every check.
	list := "lists/000000001-1767225600000-00000001.json"
	f.server.files = append(f.server.files, protocol.BoardChange{Path: list, Content: "{}"})
	if err := x.Read(t.Context()); err != nil {
		t.Fatal(err)
	}
	if err := os.RemoveAll(f.path("items")); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(f.path("items"), nil, 0o600); err != nil {
		t.Fatal(err)
	}
	from := len(f.server.reads)
	for range 120 {
		if err := os.Remove(f.path(list)); err != nil && !os.IsNotExist(err) {
			t.Fatal(err)
		}
		f.check(x, false)
		f.now = f.now.Add(30 * time.Second)
	}
	if n := len(f.server.reads) - from; n > 9 {
		t.Fatalf("an hour of checks of a folder that takes no work item read the board %d times", n)
	}
}

// A server that was restored from an older copy, or is another one, does
// not know the cursor: everything it lacks is pushed to it again.
func TestAServerThatLostChangesGetsThemAgain(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 5)
	x := f.take()
	f.check(x, true)
	f.write(rel(6), content(6))
	f.check(x, false)
	f.server.mark, f.server.files = "b", slices.Clone(f.server.files[:2])
	if err := x.Read(t.Context()); err != nil {
		t.Fatal(err)
	}
	f.check(x, false)
	if len(f.server.files) != 6 {
		t.Fatalf("the server has %d files, want 6", len(f.server.files))
	}
	f.holds(6)
}

func TestNothingIsWrittenThroughASymlink(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 1)
	f.server.files = append(f.server.files, protocol.BoardChange{Path: "lists/000000001-1767225600000-00000001.json", Content: "{}"})
	elsewhere := t.TempDir()
	if err := os.MkdirAll(f.place.Folder, 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.Symlink(elsewhere, filepath.Join(f.place.Folder, "lists")); err != nil {
		t.Skipf("no symlink here: %v", err)
	}
	x := f.take()
	f.check(x, true)
	f.holds(1)
	if left, err := os.ReadDir(elsewhere); err != nil || len(left) != 0 {
		t.Fatalf("written through the symlink: %v %v", left, err)
	}
	reads := len(f.server.reads)
	f.check(x, true)
	if len(f.server.reads) != reads {
		t.Fatal("a file that cannot be written has the board read again")
	}
}

func TestOneProcessAtATimeExchanges(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 1)
	x := f.take()
	if _, err := Take(f.place, f.server, slog.New(slog.DiscardHandler)); !errors.Is(err, ErrHeld) {
		t.Fatalf("a second Take: %v", err)
	}
	other := f.place
	other.TeamKey = "another"
	y, err := Take(other, f.server, slog.New(slog.DiscardHandler))
	if err != nil {
		t.Fatalf("another team's board: %v", err)
	}
	y.Release()
	x.Release()
	f.take()
}

// A list that a crash cut short, or that is no list, costs a reading and
// nothing else.
func TestAListIsReadUpToWhatACrashLeft(t *testing.T) {
	t.Parallel()
	for name, c := range map[string]struct {
		spoil  func(text string) string
		cursor string
	}{
		"half a line more": {func(s string) string { return s + "0123456789abcdef01234567" }, "a/3"},
		"half a cursor":    {func(s string) string { return s[:len(s)-4] }, ""},
		"another file":     {func(string) string { return "something else\n" }, ""},
		"nothing":          {func(string) string { return "" }, ""},
		"a whole line that is none": {func(s string) string {
			return s + "nonsense\ncursor \"a/9\"\n"
		}, "a/3"},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			f := newFixture(t, 3)
			x := f.take()
			f.check(x, true)
			x.Release()
			file := filepath.Join(f.place.dir(), listName)
			raw, err := os.ReadFile(file)
			if err != nil {
				t.Fatal(err)
			}
			if err := os.WriteFile(file, []byte(c.spoil(string(raw))), 0o600); err != nil {
				t.Fatal(err)
			}
			f.server.files = append(f.server.files, protocol.BoardChange{Path: rel(4), Content: content(4)})
			x = f.take()
			if x.Cursor() != c.cursor {
				t.Fatalf("the cursor is %q, want %q", x.Cursor(), c.cursor)
			}
			if err := x.Read(t.Context()); err != nil {
				t.Fatal(err)
			}
			f.check(x, true)
			f.holds(4)
			x.Release()
			if x = f.take(); x.Cursor() != "a/4" || !x.Whole() || len(x.list.has) != 4 {
				t.Fatalf("after it: cursor %q, whole %v, %d files", x.Cursor(), x.Whole(), len(x.list.has))
			}
		})
	}
}

// What could not be written is not taken for read.
func TestAFolderThatTakesNothingKeepsTheCursor(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 2)
	if err := os.MkdirAll(filepath.Dir(f.place.Folder), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(f.place.Folder, nil, 0o600); err != nil {
		t.Fatal(err)
	}
	x := f.take()
	if err := x.Read(t.Context()); err == nil || x.Cursor() != "" || x.Whole() {
		t.Fatalf("a reading into a file: %v, cursor %q", err, x.Cursor())
	}
	if err := os.Remove(f.place.Folder); err != nil {
		t.Fatal(err)
	}
	f.check(x, true)
	f.holds(2)
}

func TestAServerThatAsksToWaitIsNotPushedToMeanwhile(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 1)
	x := f.take()
	f.check(x, true)
	f.write(rel(2), content(2))
	f.server.err = &protocol.Error{Code: protocol.CodeRateLimited, Message: "later", RetryAfterMS: 60_000}
	if err := x.Check(t.Context(), f.now, false); err == nil {
		t.Fatal("the refusal was swallowed")
	}
	f.server.err = nil
	f.now = f.now.Add(59 * time.Second)
	f.check(x, false)
	if len(f.server.pushes) != 0 {
		t.Fatal("pushed before the time the server named")
	}
	f.now = f.now.Add(2 * time.Second)
	f.check(x, false)
	if len(f.server.files) != 2 {
		t.Fatal("not pushed after it")
	}
}

// A path the answer does not name did not fit in it, and is pushed again.
func TestAPathTheAnswerLeavesOutIsPushedAgain(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	f.write(rel(1), content(1))
	f.write(rel(2), content(2))
	f.server.mute = map[string]bool{rel(2): true}
	x := f.take()
	f.check(x, false)
	f.server.mute = nil
	f.check(x, false)
	if want := [][]string{{rel(1), rel(2)}, {rel(2)}}; !slices.EqualFunc(f.server.pushes, want, slices.Equal) {
		t.Fatalf("pushed %v, want %v", f.server.pushes, want)
	}
	f.server.mute = map[string]bool{rel(1): true}
	if err := Push(t.Context(), f.server, f.place.Folder, []string{rel(1)}, slog.New(slog.DiscardHandler)); err == nil {
		t.Fatal("a command's push that was not answered about passes for one that was")
	}
}

func TestAWordForTheHolderIsSeen(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	if !f.place.Woken().IsZero() {
		t.Fatal("woken before anyone left word")
	}
	if err := f.place.Wake(); err != nil {
		t.Fatal(err)
	}
	if f.place.Woken().IsZero() {
		t.Fatal("the word is not seen")
	}
}

// A slow line gets something done with each request: the first are small.
func TestTheFirstRequestsAreSmall(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	x := f.take()
	half := `{"v":"` + strings.Repeat("x", 60<<10) + `"}`
	for n := 1; n <= 40; n++ {
		f.write(rel(n), half)
	}
	f.check(x, false)
	var sizes []int
	for _, p := range f.server.pushes {
		sizes = append(sizes, len(p))
	}
	// 256 KiB after the first reading was answered, then twice as much each time.
	if !slices.Equal(sizes, []int{4, 8, 17, 11}) {
		t.Errorf("pushes of %v", sizes)
	}
	x.Release()
	f.server.limits = nil
	if err := os.RemoveAll(f.place.StateDir); err != nil {
		t.Fatal(err)
	}
	f.server.page = 10
	x = f.take()
	if err := x.Read(t.Context()); err != nil {
		t.Fatal(err)
	}
	if !slices.Equal(f.server.limits, []int{64, 128, 256, 500}) {
		t.Errorf("asked for %v", f.server.limits)
	}
}

// A server that says there is more and brings nothing new is left.
func TestAServerThatNeverComesToAnEndIsLeft(t *testing.T) {
	t.Parallel()
	for name, c := range map[string]struct{ changes, reset bool }{
		"the same changes": {changes: true}, "nothing": {}, "from the start again": {changes: true, reset: true},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			f := newFixture(t, 0)
			asked := 0
			f.server.answer = func() *protocol.BoardChangesResult {
				asked++
				res := &protocol.BoardChangesResult{Cursor: []string{"a", "b"}[asked%2], More: true, Reset: c.reset}
				if c.changes {
					res.Changes = []protocol.BoardChange{{Path: rel(1), Content: content(1)}}
				}
				return res
			}
			if err := f.take().Read(t.Context()); err == nil || asked > 3 {
				t.Errorf("asked %d times: %v", asked, err)
			}
		})
	}
}

// Something that stands at a change's place keeps nothing else away, and
// once it is gone the change comes.
func TestWhatStandsInTheWayKeepsNothingElseAway(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 3)
	if err := os.MkdirAll(f.path(rel(2)), 0o700); err != nil {
		t.Fatal(err)
	}
	f.write("lists", "a file where a directory belongs")
	list := "lists/000000001-1767225600000-00000001.json"
	f.server.files = append(f.server.files, protocol.BoardChange{Path: list, Content: "{}"})
	x := f.take()
	f.check(x, true)
	f.write(rel(4), content(4))
	f.check(x, true)
	if _, ok := f.server.has(rel(4)); !ok {
		t.Fatal("nothing is pushed beside it")
	}
	if got, err := os.ReadFile(f.path(rel(3))); err != nil || string(got) != content(3) {
		t.Fatalf("what came after it: %v", err)
	}
	reads := len(f.server.reads)
	f.check(x, true)
	if len(f.server.reads) != reads {
		t.Fatal("the board is read again although that cannot help")
	}
	if err := os.Remove(f.path(rel(2))); err != nil {
		t.Fatal(err)
	}
	if err := os.Remove(f.path("lists")); err != nil {
		t.Fatal(err)
	}
	f.check(x, false)
	if got, err := os.ReadFile(f.path(rel(2))); err != nil || string(got) != content(2) {
		t.Fatalf("it did not come once its place was free: %v", err)
	}
	if _, err := os.Stat(f.path(list)); err != nil {
		t.Fatal(err)
	}
}

// While several files of one answer are written the board is not whole to
// anybody who looks, and a folder that lost its work items is no empty one.
func TestWhatOthersSeeOfTheBoard(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 1)
	x := f.take()
	f.check(x, false)
	before := f.place.State()
	if !before.Whole || before != f.place.State() || f.place.Lacks() {
		t.Fatalf("a board at rest: %+v, lacks %v", before, f.place.Lacks())
	}
	// The second file cannot be written, as on a full disk: what is left is
	// the state in the middle of an answer.
	if err := x.Apply([]protocol.BoardChange{{Path: rel(2), Content: content(2)}, {Path: "../x", Content: "{}"}}, "a/3", false, false); err == nil {
		t.Fatal("a path that leads outside was taken")
	}
	if f.place.State().Whole {
		t.Fatal("half an answer passes for the board")
	}
	f.server.files = append(f.server.files, protocol.BoardChange{Path: rel(2), Content: content(2)})
	f.check(x, false)
	if after := f.place.State(); !after.Whole || after == before {
		t.Fatalf("after the answer: %+v, before it %+v", after, before)
	}
	if err := os.RemoveAll(f.place.Folder); err != nil {
		t.Fatal(err)
	}
	if !f.place.Lacks() {
		t.Fatal("a folder that is gone passes for an empty board")
	}
}

// A command finds out that no check has read every file for an hour.
func TestADeepCheckIsDueOnceAnHour(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 1)
	f.now = time.Now()
	x := f.take()
	if !x.DeepDue(f.now, time.Hour) {
		t.Fatal("none was made yet")
	}
	f.check(x, false)
	if !x.DeepDue(f.now, time.Hour) {
		t.Fatal("a check of the names passes for a deep one")
	}
	f.check(x, true)
	if x.DeepDue(f.now, time.Hour) || !x.DeepDue(f.now.Add(2*time.Hour), time.Hour) {
		t.Fatal("not due again after an hour, and only then")
	}
}

// A file that the folder refuses for good costs a reading from the start
// now and then, and not one for every holder: each command is a holder of
// its own, and one that never came to the end would call the board
// unfinished for ever.
func TestTheNextHolderKeepsTheWait(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 3)
	x := f.take()
	f.check(x, true)
	x.Release()
	from := len(f.server.reads)
	for range 120 {
		if err := os.Remove(f.path(rel(2))); err != nil && !os.IsNotExist(err) {
			t.Fatal(err)
		}
		x := f.take()
		f.check(x, false)
		if !x.Whole() {
			t.Fatal("the board is not whole")
		}
		x.Release()
		f.now = f.now.Add(30 * time.Second)
	}
	if n := len(f.server.reads) - from; n < 5 || n > 8 {
		t.Fatalf("an hour of commands read the board %d times from the start", n)
	}
	// A file nobody could have written, and a clock that was set back, hold
	// nothing up.
	next := filepath.Join(f.place.dir(), nextName)
	for _, said := range []string{"", "soon", f.now.UTC().Format(time.RFC3339), f.now.Add(100*maxAgain).UTC().Format(time.RFC3339) + " 1m0s"} {
		if err := os.WriteFile(next, []byte(said), 0o600); err != nil {
			t.Fatal(err)
		}
		if err := os.Remove(f.path(rel(2))); err != nil && !os.IsNotExist(err) {
			t.Fatal(err)
		}
		x := f.take()
		f.check(x, false)
		x.Release()
		f.holds(3)
	}
}

// The people of a board go to the server before the rest of it.
func TestThePeopleArePushedFirst(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	person := "people/00000000000000bb/000000001-1767225600000-00000001.json"
	list := "lists/000000001-1767225600000-00000001.json"
	for _, rel := range []string{rel(1), list, person} {
		f.write(rel, "{}")
	}
	f.check(f.take(), true)
	if len(f.server.files) != 3 || f.server.files[0].Path != person || f.server.files[1].Path != rel(1) {
		t.Fatalf("pushed %v", f.server.pushes)
	}
}
