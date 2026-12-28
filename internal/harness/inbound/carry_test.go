package inbound

import (
	"encoding/json/v2"
	"os"
	"path/filepath"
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

// givenTo answers as a host whose journals show these messages, and records
// what it was asked of.
func givenTo(asked *[]string, ids ...string) func([]string) map[string]bool {
	return func(conversations []string) map[string]bool {
		*asked = conversations
		out := map[string]bool{}
		for _, id := range ids {
			out[frame.WrittenID(id)] = true
		}
		return out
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
	var asked []string
	n, err := CarryOver(own, "d", givenTo(&asked, "m1", "m3"))
	if err != nil || n != 2 || idsIn(t, own) != "m2 m4" {
		t.Fatalf("carried %d (%v): %q", n, err, idsIn(t, own))
	}
	if !slices.Equal(asked, []string{"a", "b", "c", "d"}) {
		t.Errorf("asked of the conversations %q", asked)
	}
	// Again, as after a run that ended before it could write that down.
	if n, err := CarryOver(own, "d", givenTo(&asked)); err != nil || n != 0 || idsIn(t, own) != "m2 m4" {
		t.Errorf("a second time carried %d (%v): %q", n, err, idsIn(t, own))
	}
	// The next watcher looks at this sink alone.
	next := NewSinkPath(dir, "s", time.Unix(5, 0))
	if n, err := CarryOver(next, "d", givenTo(&asked, "m2")); err != nil || n != 1 || idsIn(t, next) != "m4" {
		t.Errorf("the next carried %d (%v): %q", n, err, idsIn(t, next))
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
	var asked []string
	if n, err := CarryOver(own, "a", givenTo(&asked)); err != nil || n != 1 || idsIn(t, own) != "m1 m2" {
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
	var asked []string
	third := NewSinkPath(dir, "s", time.Unix(3, 0))
	if n, err := CarryOver(third, "a", givenTo(&asked, "m1")); err != nil || n != 0 || NewestSink(dir, "s") != third {
		t.Errorf("carried %d (%v), newest %q", n, err, NewestSink(dir, "s"))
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
		return strings.Join(grokSinkNames(GrokSinkDir(dir, "s", inc(c))), " ")
	}
	// The first start with a place: what an older Brigade left stays.
	legacy := put("a", 1, "m0")
	if err := TakeOverGrokSinks(dir, "s", inc("b"), time.Unix(2, 0)); err != nil || held("a") != legacy || held("b") != "" {
		t.Fatalf("legacy %q, own %q (%v)", held("a"), held("b"), err)
	}
	read, half, late := put("b", 3, "m1"), put("b", 4, "m2", "m3"), put("c", 5, "m4")
	if err := WriteGrokPlace(dir, "s", GrokPlace{File: half, End: 1}); err != nil {
		t.Fatal(err)
	}
	// Two processes ended, one after the other, and one more begins.
	if err := TakeOverGrokSinks(dir, "s", inc("d"), time.Unix(6, 0)); err != nil {
		t.Fatal(err)
	}
	if want := strings.Join([]string{read, half, late}, " "); held("d") != want || held("a") != legacy || held("b") != "" || held("c") != "" {
		t.Errorf("holds %q, want %q; the others %q %q %q", held("d"), want, held("a"), held("b"), held("c"))
	}
	if p, ok := ReadGrokPlace(dir, "s"); !ok || p != (GrokPlace{File: half, End: 1}) {
		t.Errorf("place %+v %v", p, ok)
	}
	// A session that an older Brigade began in this same process: the place is
	// before what its folder holds.
	other := GrokSinkPath(dir, "t", inc("e"), time.Unix(1, 0))
	addToSink(t, other, "m1")
	if err := TakeOverGrokSinks(dir, "t", inc("e"), time.Unix(9, 0)); err != nil {
		t.Fatal(err)
	}
	if p, _ := ReadGrokPlace(dir, "t"); p.File != filepath.Base(other) || p.End != 0 {
		t.Errorf("place %+v", p)
	}
}
