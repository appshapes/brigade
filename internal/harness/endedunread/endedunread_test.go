package endedunread_test

import (
	"os"
	"path/filepath"
	"strconv"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/harness/endedunread"
	"github.com/appshapes/brigade/internal/protocol"
)

func messages(n int) []protocol.EndedUnread {
	out := make([]protocol.EndedUnread, 0, n)
	for i := range n {
		out = append(out, protocol.EndedUnread{
			MessageID: "m-" + strconv.Itoa(i), SenderSessionID: "s", RecipientSessionID: "r", CreatedAt: time.Unix(int64(i+1), 0).UTC(),
		})
	}
	return out
}

// take is the ids Take gives.
func take(t *testing.T, stateDir string, pid int) []string {
	t.Helper()
	taken, err := endedunread.Take(stateDir, pid, "own")
	if err != nil {
		t.Fatal(err)
	}
	ids := make([]string, 0, len(taken))
	for i := range taken {
		ids = append(ids, taken[i].MessageID)
	}
	return ids
}

func TestAMessageIsTakenOnceOnAMachineAndCanBePutBack(t *testing.T) {
	t.Parallel()
	dir := t.TempDir()
	if got := take(t, dir, 7); len(got) != 0 {
		t.Fatalf("no list: %v", got)
	}
	for _, pid := range []int{7, 8} {
		if err := endedunread.Write(dir, pid, "own", messages(2)); err != nil {
			t.Fatal(err)
		}
	}
	if got := take(t, dir, 7); len(got) != 2 || got[0] != "m-0" {
		t.Fatalf("the first prompt: %v", got)
	}
	if got := take(t, dir, 8); len(got) != 0 {
		t.Fatalf("another session's prompt says them again: %v", got)
	}
	endedunread.PutBack(dir, messages(2)[1:])
	if got := take(t, dir, 8); len(got) != 1 || got[0] != "m-1" {
		t.Fatalf("one was put back: %v", got)
	}
	// A process id is used again: the list of the session before is nobody's.
	endedunread.PutBack(dir, messages(2))
	if taken, err := endedunread.Take(dir, 7, "another"); err != nil || len(taken) != 0 {
		t.Fatalf("another session's list: %v %v", taken, err)
	}
	// An empty list takes the file away, twice over.
	for range 2 {
		if err := endedunread.Write(dir, 7, "own", nil); err != nil {
			t.Fatal(err)
		}
	}
	if _, err := os.Lstat(endedunread.Path(dir, 7)); !os.IsNotExist(err) {
		t.Fatalf("the list is still there: %v", err)
	}
}

func TestAListHasABoundAndAForeignOneIsRefused(t *testing.T) {
	t.Parallel()
	dir := t.TempDir()
	if err := endedunread.Write(dir, 7, "own", messages(protocol.MaxEndedUnread+3)); err != nil {
		t.Fatal(err)
	}
	if got := take(t, dir, 7); len(got) != protocol.MaxEndedUnread || got[0] != "m-3" {
		t.Fatalf("%d messages, the first %v", len(got), got[:1])
	}
	for _, text := range []string{"no JSON", `{"version":2,"messages":[]}`} {
		if err := os.WriteFile(endedunread.Path(dir, 7), []byte(text), 0o600); err != nil {
			t.Fatal(err)
		}
		if _, err := endedunread.Take(dir, 7, "own"); err == nil {
			t.Errorf("%s was read", text)
		}
	}
}

func TestAMarkIsKeptLongerThanABackendNamesTheMessage(t *testing.T) {
	t.Parallel()
	dir := t.TempDir()
	endedunread.Prune(dir, time.Now())
	if err := endedunread.Write(dir, 7, "own", messages(1)); err != nil {
		t.Fatal(err)
	}
	_ = take(t, dir, 7)
	endedunread.Prune(dir, time.Now().Add(7*24*time.Hour))
	if !endedunread.Shown(dir, "m-0") {
		t.Fatal("the mark went while a backend can still name the message")
	}
	endedunread.Prune(dir, time.Now().Add(endedunread.ShownFor+time.Hour))
	if endedunread.Shown(dir, "m-0") {
		t.Fatal("the mark is kept for ever")
	}
	if entries, err := os.ReadDir(filepath.Join(dir, "state", "ended-unread")); err != nil || len(entries) != 0 {
		t.Fatalf("%v %v", entries, err)
	}
}
