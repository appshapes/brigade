//go:build !windows

package commands

import (
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"syscall"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// What `brigade work-item file` refuses and does on the machine. That a file
// comes and goes is internal/harness/e2e's to show.

func TestOwnFile(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	base := t.TempDir()
	checkout, scratch := filepath.Join(base, "checkout"), filepath.Join(base, "claude-501", "s", "1", "scratchpad")
	for _, dir := range []string{filepath.Join(checkout, "sub"), scratch, filepath.Join(base, "claudia", "scratchpad"), filepath.Join(base, "claude-9", "scratchpad"), filepath.Join(checkout, "brigade", "p"), filepath.Join(base, "checkout-2")} {
		if err := os.MkdirAll(dir, 0o700); err != nil {
			t.Fatal(err)
		}
	}
	put := func(parts ...string) string {
		t.Helper()
		path := filepath.Join(append([]string{base}, parts...)...)
		if err := os.WriteFile(path, []byte(path), 0o600); err != nil {
			t.Fatal(err)
		}
		return path
	}
	link := func(to, at string) string {
		t.Helper()
		if err := os.Symlink(to, at); err != nil {
			t.Fatal(err)
		}
		return at
	}
	temporary := []string{"", base}
	open := put("claude-9", "scratchpad", "f.txt")
	if err := os.Chmod(filepath.Join(base, "claude-9"), 0o750); err != nil { // #nosec G302 -- a folder that others may enter is what the case is about
		t.Fatal(err)
	}
	inside, outside := put("checkout", "sub", "a.txt"), put("claude-501", "s", "1", "b.txt")
	fifo := filepath.Join(checkout, "fifo")
	if err := syscall.Mkfifo(fifo, 0o600); err != nil {
		t.Fatal(err)
	}
	link(base, filepath.Join(checkout, "up"))
	for path, reason := range map[string]string{
		inside:                        "",
		filepath.Join("sub", "a.txt"): "",
		filepath.Join("sub", "..", "sub", "a.txt"):         "",
		link(inside, filepath.Join(checkout, "in")):        "",
		put("claude-501", "s", "1", "scratchpad", "c.txt"): "",
		outside: ReasonNotInCheckout,
		link(outside, filepath.Join(checkout, "out")):                  ReasonNotInCheckout,
		link(outside, filepath.Join(scratch, "out")):                   ReasonNotInCheckout,
		filepath.Join(checkout, "up", "claude-501", "s", "1", "b.txt"): ReasonNotInCheckout,
		put("claudia", "scratchpad", "d.txt"):                          ReasonNotInCheckout,
		open:                                                           ReasonNotInCheckout,
		put("checkout-2", "e.txt"):                                     ReasonNotInCheckout,
		filepath.Join("..", "checkout-2", "e.txt"):                     ReasonNotInCheckout,
		checkout: ReasonNotInCheckout,
		put("checkout", "brigade", "p", "credential.json"):                                               ReasonBrigadesOwn,
		link(filepath.Join(checkout, "brigade", "p"), filepath.Join(checkout, "p")) + "/credential.json": ReasonBrigadesOwn,
		filepath.Join(checkout, "sub"):                                                                   ReasonNotAFile,
		filepath.Join(checkout, "none"):                                                                  ReasonNotAFile,
		checkout + "/sub/../brigade/p/../p/credential.json":                                              ReasonBrigadesOwn,
		fifo: ReasonNotAFile,
	} {
		inv := f.inv(f.sessionEnv(), "")
		inv.Deps.Getwd = func() (string, error) { return checkout, nil }
		content, err := inv.ownFile(path, checkout, temporary, []string{"", filepath.Join(checkout, "none"), filepath.Join(checkout, "brigade")})
		var refused *protocol.Error
		switch {
		case reason == "" && (err != nil || !strings.HasSuffix(string(content), ".txt")):
			t.Errorf("%s: %q, %v", path, content, err)
		case reason != "" && (!errors.As(err, &refused) || refused.Details["reason"] != reason):
			t.Errorf("%s: %q, %v, want it refused for %s", path, content, err, reason)
		}
	}
	// On a Mac and on Windows a name in other letters is the same file.
	for _, other := range []string{
		filepath.Join(checkout, "BRIGADE", "p", "credential.json"),
		filepath.Join("Sub", "..", "Brigade", "P", "credential.json"),
		link(filepath.Join(checkout, "Brigade", "p"), filepath.Join(checkout, "letters")) + "/Credential.json",
	} {
		if _, err := os.Stat(filepath.Join(checkout, "BRIGADE")); err != nil {
			break
		}
		inv := f.inv(f.sessionEnv(), "")
		inv.Deps.Getwd = func() (string, error) { return checkout, nil }
		if content, err := inv.ownFile(other, checkout, temporary, []string{filepath.Join(checkout, "brigade")}); err == nil || !strings.Contains(err.Error(), "Brigade's own") {
			t.Errorf("%s: %q, %v", other, content, err)
		}
	}
	// A session whose map names no checkout has its scratch folder alone.
	if _, err := f.inv(f.sessionEnv(), "").ownFile(inside, "", temporary, nil); err == nil {
		t.Error("a file was taken with no checkout to be in")
	}
}

func TestFileSize(t *testing.T) {
	t.Parallel()
	for size, want := range map[int]string{
		0: "0 bytes", 1: "1 byte", 999: "999 bytes", 1000: "1 KB", 1499: "1 KB", 999_499: "999 KB", 999_500: "1 MB",
		1_234_567: "1.2 MB", 9_960_000: "10 MB", 25_000_000: "25 MB", 999_500_000: "1 GB",
	} {
		if got := fileSize(size); got != want {
			t.Errorf("fileSize(%d) = %q, want %q", size, got, want)
		}
	}
}

// TestFilesOfAWorkItem names files by their names and their ids, and says of
// each verb what it did.
func TestFilesOfAWorkItem(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	f.workItem(t, WorkItemOptions{}, "One", "add")
	run := func(args ...string) (string, string) {
		t.Helper()
		f.out.Reset()
		err := WorkItem(f.inv(f.sessionEnv(), "", append([]string{"file"}, args...)...), WorkItemOptions{})
		var refused *protocol.Error
		if errors.As(err, &refused) {
			return refused.Message, refused.Details["reason"]
		}
		return f.out.String(), ""
	}
	if _, reason := run("show", "1", "a.txt"); reason != protocol.ReasonServerLacksFiles {
		t.Errorf("a board that no server keeps: %q", reason)
	}
	m := f.byPID()
	m.BoardFolder, m.BoardExchange = folder, true
	f.writeMap(t, m)
	f.rec.answers = nil

	store, sum := workitem.Store{Folder: folder, Now: f.inv(nil, "").Deps.Now}, "sha256:"+strings.Repeat("0", 64)
	for i, name := range []string{"a.txt", "a.txt", "b.png"} {
		board := readBoard(t, folder)
		is := workitem.FileFields{ID: strings.Repeat(string(rune('a'+i)), 16), Name: name, Size: 1200, Kind: "image/png", Print: sum, Wide: 3, High: 4}
		if err := store.ChangeFile(board.ByNumber(1)[0], is, workitem.Author{Member: "Bob"}); err != nil {
			t.Fatal(err)
		}
	}
	b := strings.Repeat("b", 16)
	for _, step := range []struct{ args, says, reason string }{
		{"get 1 a.txt", "has 2 files of that name: name one by its id, aaaaaaaaaaaaaaaa (1 KB, image/png, 3 by 4, ", ReasonSeveralFiles},
		{"get 1 c.txt", "has no file of that name or id", protocol.ReasonNoSuchFile},
		{"show 1 b.png", "that file is no text", ReasonNotAText},
		{"restore 1 b.png", "unchanged: \"b.png\" on 1 \"One\" is as asked already\n", ""},
		{"remove 1 " + b, "removed: \"a.txt\" on 1 \"One\"; ", ""},
		{"remove 1 " + b, "unchanged: ", ""},
		{"get 1 " + b, "that file was removed from work item 1", protocol.ReasonNoSuchFile},
		{"restore 1 " + b, "put back: \"a.txt\" on 1 \"One\"\n", ""},
	} {
		if says, reason := run(strings.Fields(step.args)...); !strings.Contains(says, step.says) || reason != step.reason {
			t.Errorf("file %s: %q for %q, want %q for %q", step.args, says, reason, step.says, step.reason)
		}
	}
	run("remove", "1", "b.png")
	late := f.inv(f.sessionEnv(), "", "file", "restore", "1", "b.png")
	late.Deps.Now = func() time.Time { return time.Now().Add(31 * 24 * time.Hour) }
	var refused *protocol.Error
	if err := WorkItem(late, WorkItemOptions{}); !errors.As(err, &refused) || refused.Details["reason"] != ReasonFileGone {
		t.Errorf("a file that is deleted by now is put back: %v", err)
	}
	shown := f.workItem(t, WorkItemOptions{}, "", "show", "1")
	for _, line := range []string{
		"\nfiles (brigade work-item file show | get 1 <name or id>):\n  \"a.txt\", 1 KB, image/png, 3 by 4, id aaaaaaaaaaaaaaaa, ",
		"\nremoved files: 1, the last \"b.png\", id cccccccccccccccc (",
	} {
		if !strings.Contains(shown, line) {
			t.Errorf("show has no %q:\n%s", line, shown)
		}
	}
	for _, args := range [][]string{{}, {"show"}, {"show", "1"}, {"open", "1", "a"}, {"add", "1", "a", "b"}} {
		err := WorkItem(f.inv(f.sessionEnv(), "", append([]string{"file"}, args...)...), WorkItemOptions{})
		var refused *protocol.Error
		if !errors.As(err, &refused) || refused.Code != protocol.CodeUsage {
			t.Errorf("file %v: %v, want usage", args, err)
		}
	}
}

// A file that was added here and went to the card is open to whoever reads the
// board there, and show says so.
func TestAFileThatWentToItsCardSaysSo(t *testing.T) {
	t.Parallel()
	it := &workitem.Item{Number: 41, Elsewhere: &workitem.Elsewhere{Tool: "trello"}, Files: []workitem.File{
		{ID: "aaaaaaaaaaaaaaaa", Name: "a.txt", Size: 12, By: "Bob", Went: "6b3614df70d01c90e1cabed0"},
		{ID: "bbbbbbbbbbbbbbbb", Name: "b.txt", Size: 12, By: "Bob"},
	}}
	lines := fileLines(&workitem.Board{}, it)
	if len(lines) != 4 || !strings.HasSuffix(lines[2], " by Bob, on its card on Trello too") || strings.Contains(lines[3], "Trello") {
		t.Errorf("%q", lines)
	}
}

func TestAFullHourSaysWhenItGoesOn(t *testing.T) {
	t.Parallel()
	for wait, want := range map[int]string{3_600_000: "full; it can go on in 60 minutes", 60_001: "full; it can go on in 2 minutes", 500: "full; it can go on in a minute", 0: "full"} {
		if got := whenItGoesOn(&protocol.Error{Code: protocol.CodeRateLimited, Message: "full", RetryAfterMS: wait}); got.(*protocol.Error).Message != want { //nolint:errorlint,forcetypeassert // it answers with the value itself
			t.Errorf("%d ms: %q, want %q", wait, got, want)
		}
	}
	if other := errors.New("other"); !errors.Is(whenItGoesOn(other), other) {
		t.Error("another error was changed")
	}
}

// What is gone in the tool that a file came from is not named any more, and
// nothing here puts it back.
func TestAFileThatIsGoneForGoodIsNotPutBack(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	f.workItem(t, WorkItemOptions{}, "One", "add")
	m := f.byPID()
	m.BoardFolder, m.BoardExchange = folder, true
	f.writeMap(t, m)
	f.rec.answers = nil
	id, file := readBoard(t, folder).ByNumber(1)[0].ID, strings.Repeat("a", 16)
	for n, files := range []string{
		`{"id":"` + file + `","name":"salaries.pdf","size":1200,"print":"sha256:` + strings.Repeat("0", 64) + `","there":"20001"}`,
		`{"id":"` + file + `","gone":true,"for_good":true}`,
	} {
		at := time.Now().Add(time.Duration(n+1) * time.Second).UTC()
		name := fmt.Sprintf("%09d-%013d-%08x.json", n+2, at.UnixMilli(), n+1)
		text := fmt.Sprintf(`{"v":1,"item":%q,"seq":%d,"at":%q,"by":"Somebody, on Jira","theirs":{"tool":"jira"},"files":[%s]}`, id, n+2, at.Format(time.RFC3339), files)
		if err := os.WriteFile(filepath.Join(folder, "items", id, name), []byte(text), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	shown := f.workItem(t, WorkItemOptions{}, "", "show", "1")
	if line := "\nfiles that are gone in Jira, or that only some may read there: 1 (nothing puts them back)"; !strings.Contains(shown, line) || strings.Contains(shown, "salaries") || strings.Contains(shown, "restore") {
		t.Errorf("show has no %q, or the file's name, or a way back:\n%s", line, shown)
	}
	if files, removed := filesOn(readBoard(t, folder), time.Now()); len(files) != 0 || removed != 0 {
		t.Errorf("a move is told of %d files and of %d that can be put back", len(files), removed)
	}
	for _, verb := range []string{"restore", "get", "show", "remove"} {
		err := WorkItem(f.inv(f.sessionEnv(), "", "file", verb, "1", file), WorkItemOptions{})
		var refused *protocol.Error
		if verb == "remove" {
			// It is so already.
			if err != nil {
				t.Errorf("file remove: %v", err)
			}
			continue
		}
		if !errors.As(err, &refused) || refused.Details["reason"] != ReasonFileGone || !strings.Contains(refused.Message, "gone in Jira") {
			t.Errorf("file %s: %v", verb, err)
		}
	}
	if now := readBoard(t, folder).ByNumber(1)[0]; len(now.Files) != 0 || len(now.History) != 3 {
		t.Errorf("something was written: %+v", now.History)
	}
}
