package inbound

import (
	"encoding/json/v2"
	"maps"
	"os"
	"path/filepath"
	"runtime"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/harness/frame"
)

func sinkAt(t *testing.T, dir string, second int64, ids ...string) string {
	t.Helper()
	path := NewSinkPath(dir, "s", time.Unix(second, 0))
	addToSink(t, path, ids...)
	return path
}

func addToSink(t *testing.T, path string, ids ...string) {
	t.Helper()
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		t.Fatal(err)
	}
	var lines []byte
	for _, id := range ids {
		line, err := json.Marshal(SinkRecord{MessageID: id, Frame: "text of " + id})
		if err != nil {
			t.Fatal(err)
		}
		lines = append(append(lines, line...), '\n')
	}
	if err := appendToSink(path, lines); err != nil {
		t.Fatal(err)
	}
}

func idsIn(t *testing.T, path string) string {
	t.Helper()
	data, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	var ids []string
	for line := range strings.Lines(string(data)) {
		var rec SinkRecord
		if err := json.Unmarshal([]byte(line), &rec); err != nil {
			t.Fatal(err)
		}
		ids = append(ids, rec.MessageID)
	}
	return strings.Join(ids, " ")
}

// fakeJournals has a journal of every conversation but "gone".
type fakeJournals struct {
	given map[string]bool
	// queue is what waits in the host's queue of each conversation.
	queue map[string][]string
	asked []string
	all   bool
	ask   func()
}

func givenTo(ids ...string) *fakeJournals {
	j := &fakeJournals{given: map[string]bool{}}
	for _, id := range ids {
		j.given[frame.WrittenID(id)] = true
	}
	return j
}

func (j *fakeJournals) Found(conversations []string) map[string]bool {
	found := map[string]bool{}
	for _, one := range conversations {
		found[one] = j.all || one != "gone"
	}
	return found
}

func (j *fakeJournals) Given(conversations []string, resumed string) (given, waiting map[string]bool, err error) {
	j.asked = conversations
	if j.ask != nil {
		j.ask()
	}
	waiting = map[string]bool{}
	for _, id := range j.queue[resumed] {
		waiting[frame.WrittenID(id)] = true
	}
	return maps.Clone(j.given), waiting, nil
}

// TestWhatWaitsInTheHostsQueueIsKeptUntilItWasRead: the host gives its own queue
// after a resume, so nothing is carried. Until it did, the message is not let go of.
func TestWhatWaitsInTheHostsQueueIsKeptUntilItWasRead(t *testing.T) {
	t.Parallel()
	in := func(conversation string) *fakeJournals {
		j := givenTo()
		j.queue = map[string][]string{conversation: {"m1"}}
		return j
	}
	// after is what the session went through before the resume in question.
	run := func(first, resumed string, journals *fakeJournals, after ...string) (string, bool) {
		t.Helper()
		dir := t.TempDir()
		old := sinkAt(t, dir, 1, "m1")
		if err := NoteConversation(old, first); err != nil {
			t.Fatal(err)
		}
		second := NewSinkPath(dir, "s", time.Unix(2, 0))
		if n, _, err := CarryOver(second, first, in(first)); err != nil || n != 0 {
			t.Fatalf("carried %d of what the host gives by itself (%v)", n, err)
		}
		for _, one := range after {
			if err := NoteConversation(second, one); err != nil {
				t.Fatal(err)
			}
		}
		own := NewSinkPath(dir, "s", time.Unix(3, 0))
		if _, _, err := CarryOver(own, resumed, journals); err != nil {
			t.Fatal(err)
		}
		return idsIn(t, own), readConversations(filepath.Dir(old)).Sinks[filepath.Base(old)] != nil
	}
	if got, named := run("a", "a", in("a")); got != "" || !named {
		t.Errorf("resumed again before it was read: carried %q, named %v", got, named)
	}
	if got, named := run("a", "a", givenTo("m1")); got != "" || named {
		t.Errorf("read meanwhile: carried %q, named %v", got, named)
	}
	if got, named := run("a", "b", in("a"), "b"); got != "m1" || named {
		t.Errorf("cleared before it was read: carried %q, named %v", got, named)
	}
	if got, named := run("a", "a", in("a"), "b"); got != "m1" || named {
		t.Errorf("cleared, and the first conversation resumed: carried %q, named %v", got, named)
	}
	if got, named := run("a", "b", in("b"), "b"); got != "" || !named {
		t.Errorf("queued in the conversation after the clearing: carried %q, named %v", got, named)
	}
	if got, named := run("a", "a", in("a"), "b", "a"); got != "m1" || named {
		t.Errorf("left and come back to: carried %q, named %v", got, named)
	}
}

func TestCarryOverTakesWhatWasNotReadOnce(t *testing.T) {
	t.Parallel()
	dir := t.TempDir()
	// Written by an older Brigade: nothing says what of it was read.
	sinkAt(t, dir, 1, "before")
	one := sinkAt(t, dir, 2, "m1", "", "m2")
	two := sinkAt(t, dir, 3, "m2", "m3", "m4")
	for sink, conversation := range map[string]string{one: "a", two: "b"} {
		if err := NoteConversation(sink, conversation); err != nil {
			t.Fatal(err)
		}
	}
	if err := NoteConversation(two, "c"); err != nil {
		t.Fatal(err)
	}
	// A record that the killed watcher did not finish was never acknowledged.
	f, err := os.OpenFile(two, os.O_APPEND|os.O_WRONLY, 0o600)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := f.WriteString(`{"message_id":"torn"`); err != nil {
		t.Fatal(err)
	}
	if err := f.Close(); err != nil {
		t.Fatal(err)
	}
	own := NewSinkPath(dir, "s", time.Unix(4, 0))
	journals := givenTo("m1", "m3")
	journals.ask = func() {
		// A follower that begins now is not shown the old one again.
		if NewestSink(dir, "s") != own {
			t.Errorf("newest while the journals are read: %q", NewestSink(dir, "s"))
		}
	}
	n, _, err := CarryOver(own, "d", journals)
	if err != nil || n != 2 || idsIn(t, own) != "m2 m4" {
		t.Fatalf("carried %d (%v): %q", n, err, idsIn(t, own))
	}
	if !slices.Equal(journals.asked, []string{"a", "b", "c"}) {
		t.Errorf("asked of the conversations %q", journals.asked)
	}
	// Again, as after a run that ended before it could write that down.
	if n, _, err := CarryOver(own, "d", givenTo()); err != nil || n != 0 || idsIn(t, own) != "m2 m4" {
		t.Errorf("a second time carried %d (%v): %q", n, err, idsIn(t, own))
	}
	// The next watcher looks at this sink alone.
	next := NewSinkPath(dir, "s", time.Unix(5, 0))
	if n, _, err := CarryOver(next, "d", givenTo("m2")); err != nil || n != 1 || idsIn(t, next) != "m4" {
		t.Errorf("the next carried %d (%v): %q", n, err, idsIn(t, next))
	}
}

func TestASinkThatCannotBeReadKeepsNoOtherBack(t *testing.T) {
	t.Parallel()
	if runtime.GOOS == "windows" || os.Geteuid() == 0 {
		t.Skip("no file is closed to this user by its mode")
	}
	dir := t.TempDir()
	bad := sinkAt(t, dir, 1, "m1")
	if err := os.Chmod(bad, 0); err != nil {
		t.Fatal(err)
	}
	good := sinkAt(t, dir, 2, "m2")
	for _, sink := range []string{bad, good} {
		if err := NoteConversation(sink, "a"); err != nil {
			t.Fatal(err)
		}
	}
	own := NewSinkPath(dir, "s", time.Unix(3, 0))
	if n, left, err := CarryOver(own, "a", givenTo()); err != nil || n != 1 || left != 1 || idsIn(t, own) != "m2" {
		t.Errorf("carried %d, left %d (%v): %q", n, left, err, idsIn(t, own))
	}
	if c := readConversations(filepath.Dir(bad)); c.Sinks[filepath.Base(bad)] == nil || c.Sinks[filepath.Base(good)] != nil {
		t.Errorf("named still: %v", c.Sinks)
	}
}

func TestCarryOverHalfDoneIsFinished(t *testing.T) {
	t.Parallel()
	dir := t.TempDir()
	old := sinkAt(t, dir, 1, "m1", "m2")
	if err := NoteConversation(old, "a"); err != nil {
		t.Fatal(err)
	}
	own := sinkAt(t, dir, 2, "m1")
	if n, _, err := CarryOver(own, "a", givenTo()); err != nil || n != 1 || idsIn(t, own) != "m1 m2" {
		t.Errorf("carried %d (%v): %q", n, err, idsIn(t, own))
	}
}

// With nothing to carry the new sink is there all the same, or a follower would
// read the old one from its beginning.
func TestAnOldSinkIsNotShownAgain(t *testing.T) {
	t.Parallel()
	dir := t.TempDir()
	own := NewSinkPath(dir, "s", time.Unix(2, 0))
	if err := HideOldSinks(own); err != nil {
		t.Fatal(err)
	}
	if NewestSink(dir, "s") != "" {
		t.Fatal("a sink was made with none before it")
	}
	old := sinkAt(t, dir, 1, "m1")
	if err := NoteConversation(old, "a"); err != nil {
		t.Fatal(err)
	}
	if err := HideOldSinks(own); err != nil || NewestSink(dir, "s") != own || idsIn(t, own) != "" {
		t.Errorf("newest %q (%v)", NewestSink(dir, "s"), err)
	}
	third := NewSinkPath(dir, "s", time.Unix(3, 0))
	if n, _, err := CarryOver(third, "a", givenTo("m1")); err != nil || n != 0 || NewestSink(dir, "s") != third {
		t.Errorf("carried %d (%v), newest %q", n, err, NewestSink(dir, "s"))
	}
}

// Where the journal is not found nothing says what was read. Taking that for
// "nothing" would give the model everything again at each resume.
func TestWhatNoJournalTellsIsLeftAlone(t *testing.T) {
	t.Parallel()
	dir := t.TempDir()
	old := sinkAt(t, dir, 1, "m1")
	if err := NoteConversation(old, "gone"); err != nil {
		t.Fatal(err)
	}
	own := NewSinkPath(dir, "s", time.Unix(3, 0))
	if n, left, err := CarryOver(own, "d", givenTo()); err != nil || n != 0 || left != 1 || NewestSink(dir, "s") != old {
		t.Fatalf("carried %d, left %d (%v), newest %q", n, left, err, NewestSink(dir, "s"))
	}
	// Beside one that is told of, and again when its journal is there.
	other := sinkAt(t, dir, 2, "m2")
	if err := NoteConversation(other, "a"); err != nil {
		t.Fatal(err)
	}
	if n, left, err := CarryOver(own, "d", givenTo()); err != nil || n != 1 || left != 1 || idsIn(t, own) != "m2" {
		t.Errorf("carried %d, left %d (%v): %q", n, left, err, idsIn(t, own))
	}
	next := NewSinkPath(dir, "s", time.Unix(4, 0))
	found := givenTo("m2")
	found.all = true
	n, left, err := CarryOver(next, "d", found)
	if err != nil || n != 1 || left != 0 || idsIn(t, next) != "m1" {
		t.Errorf("carried %d, left %d (%v): %q", n, left, err, idsIn(t, next))
	}
}

// A write that stopped in the middle of a line takes no message with it.
func TestCarryOverAfterATornWrite(t *testing.T) {
	t.Parallel()
	dir := t.TempDir()
	old := sinkAt(t, dir, 1, "m1", "m2")
	if err := NoteConversation(old, "a"); err != nil {
		t.Fatal(err)
	}
	own := NewSinkPath(dir, "s", time.Unix(2, 0))
	if err := os.WriteFile(own, []byte(`{"message_id":"m1","fra`), 0o600); err != nil {
		t.Fatal(err)
	}
	if n, _, err := CarryOver(own, "a", givenTo()); err != nil || n != 2 {
		t.Fatalf("carried %d (%v)", n, err)
	}
	data, err := os.ReadFile(own)
	if err != nil {
		t.Fatal(err)
	}
	if lines := strings.Split(strings.TrimSpace(string(data)), "\n"); len(lines) != 3 || !strings.Contains(lines[1], `"m1"`) || !strings.Contains(lines[2], `"m2"`) {
		t.Errorf("holds %q", data)
	}
}

func TestTakeOverGrokSinks(t *testing.T) {
	t.Parallel()
	dir := t.TempDir()
	inc := func(c string) string { return strings.Repeat(c, 32) }
	put := func(c string, second int64, ids ...string) string {
		path := GrokSinkPath(dir, "s", inc(c), time.Unix(second, 0))
		addToSink(t, path, ids...)
		return filepath.Base(path)
	}
	held := func(c string) string {
		return strings.Join(slices.Sorted(maps.Keys(grokSinkSizes(GrokSinkDir(dir, "s", inc(c))))), " ")
	}
	take := func(c string) {
		t.Helper()
		if err := TakeOverGrokSinks(dir, "s", inc(c)); err != nil {
			t.Fatal(err)
		}
	}
	// The first start that writes it down: what an older Brigade left stays.
	legacy := put("a", 1, "m0")
	if take("b"); held("a") != legacy || held("b") != "" {
		t.Fatalf("legacy %q, own %q", held("a"), held("b"))
	}
	read, half, late := put("b", 3, "m1"), put("b", 4, "m2", "m3"), put("c", 5, "m4")
	reads, known := ReadGrokReads(dir, "s")
	if !known || reads.Files[legacy] == 0 {
		t.Fatalf("reads %+v %v", reads, known)
	}
	reads.Files[read], reads.Files[half] = grokSinkSizes(GrokSinkDir(dir, "s", inc("b")))[read], 1
	if err := reads.Write(dir, "s"); err != nil {
		t.Fatal(err)
	}
	// Two processes ended, one after the other, and one more begins. Something
	// else in a folder is in nobody's way.
	if err := os.WriteFile(filepath.Join(GrokSinkDir(dir, "s", inc("c")), ".DS_Store"), nil, 0o600); err != nil {
		t.Fatal(err)
	}
	if take("d"); held("d") != half+" "+late || held("a") != legacy || held("b") != read || held("c") != "" {
		t.Errorf("holds %q; the others %q %q %q", held("d"), held("a"), held("b"), held("c"))
	}
	// What could not be moved then is still not read, though later ones are.
	stuck := put("e", 2, "m5")
	reads, _ = ReadGrokReads(dir, "s")
	reads.Files[late] = 1 << 20
	if err := reads.Write(dir, "s"); err != nil {
		t.Fatal(err)
	}
	if take("d"); held("d") != stuck+" "+half+" "+late {
		t.Errorf("holds %q, want %q too", held("d"), stuck)
	}
	// What cannot be understood says that nothing is read.
	if err := os.WriteFile(filepath.Join(SinkDir(dir, "s"), grokReadsName), []byte("{"), 0o600); err != nil {
		t.Fatal(err)
	}
	if take("f"); held("f") != strings.Join([]string{legacy, stuck, read, half, late}, " ") {
		t.Errorf("holds %q", held("f"))
	}
}
