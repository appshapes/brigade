//go:build !windows

package e2e

import (
	"bytes"
	"crypto/rand"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/testutil"
)

// The files of a work item between two sessions (work item 785), through the
// real binaries: alice's and bob's machines each have a state directory of
// their own.

// filesGoBetween has alice add a text and a file of more than one piece, and
// bob read them; then he removes one, which nobody has from then on, and puts
// it back. What a session may not add is refused, and the board says nothing
// of it.
func filesGoBetween(t *testing.T, b *boardTeam, number string) {
	t.Helper()
	b.workItem(b.alice, "One\n", "add", "--mine")
	const words = "First line.\n\x1b[31m# Not a heading of ours\n"
	bytesOf := make([]byte, 1_200_000)
	if _, err := rand.Read(bytesOf); err != nil {
		t.Fatal(err)
	}
	write := func(path string, content []byte) string {
		t.Helper()
		if err := os.WriteFile(path, content, 0o600); err != nil {
			t.Fatal(err)
		}
		return path
	}
	write(filepath.Join(b.checkout, "notes.md"), []byte(words))
	write(filepath.Join(b.checkout, "-a $(b).bin"), bytesOf)
	file := func(s session, args ...string) result {
		t.Helper()
		return b.runIn(b.checkout, b.restEnv(s), "", append([]string{"work-item", "file"}, args...)...)
	}
	good := func(s session, args ...string) result {
		t.Helper()
		res := file(s, args...)
		if res.exit != 0 {
			t.Fatalf("file %v: exit %d\nstdout: %s\nstderr: %s", args, res.exit, res.stdout, res.stderr)
		}
		return res
	}
	t.Logf("%s", good(b.alice, "add", number, "notes.md").stdout)
	good(b.alice, "add", number, filepath.Join(b.checkout, "-a $(b).bin"))
	if res := good(b.alice, "add", number, "notes.md"); !strings.HasPrefix(res.stdout, "unchanged: ") {
		t.Errorf("the same file again: %s", res.stdout)
	}

	// ---- what a session does not add ----
	outside := write(filepath.Join(b.dirs.Root, "outside.txt"), []byte("mine\n"))
	link := filepath.Join(b.checkout, "link.txt")
	if err := os.Symlink(outside, link); err != nil {
		t.Fatal(err)
	}
	key := write(filepath.Join(b.checkout, "key.txt"), []byte("the key is ghp_"+strings.Repeat("a1B2", 9)+"\n"))
	for path, reason := range map[string]string{
		outside: "not_in_checkout", link: "not_in_checkout", key: "secret_shaped", b.checkout: "not_in_checkout",
		filepath.Join(b.checkout, "none"): "not_a_file", filepath.Dir(filepath.Join(b.checkout, ".git", "x")): "not_a_file",
	} {
		if res := file(b.alice, "add", number, path, "--json"); res.exit != 3 || !strings.Contains(res.stdout+res.stderr, reason) {
			t.Errorf("file add %s: exit %d, want a refusal for %s\n%s\n%s", path, res.exit, reason, res.stdout, res.stderr)
		}
	}

	// ---- bob ----
	shown := b.reads(b.bob, "show", number)
	if len(shown.Item.Files) != 2 || shown.Item.Files[0].Name != "notes.md" || shown.Item.Files[1].Size != len(bytesOf) {
		t.Fatalf("bob's board has the files %+v", shown.Item.Files)
	}
	res := good(b.bob, "show", number, "notes.md")
	t.Logf("%s", res.stdout)
	if !strings.Contains(res.stdout, "\n    First line.\n") || strings.Contains(res.stdout, "\x1b") || !strings.Contains(res.stdout, "# Not a heading") {
		t.Errorf("the text as bob reads it:\n%q", res.stdout)
	}
	if res := file(b.bob, "show", number, "-a $(b).bin"); res.exit != 2 && res.exit != 3 {
		t.Errorf("file show of what is no text: exit %d\n%s", res.exit, res.stdout)
	}
	id := shown.Item.Files[1].ID
	res = good(b.bob, "get", number, id)
	path, _, _ := strings.Cut(res.stdout, "\n")
	info, err := os.Stat(path)
	if err != nil || info.Mode().Perm() != 0o600 || filepath.Base(path) != number+"--a___b_.bin" || strings.HasPrefix(path, b.checkout) {
		t.Errorf("file get wrote %q: %v\n%s", path, err, res.stdout)
	}
	if came, err := os.ReadFile(path); err != nil || !bytes.Equal(came, bytesOf) {
		t.Errorf("file get wrote %d bytes, and there are %d: %v", len(came), len(bytesOf), err)
	}

	// ---- removed, and put back ----
	b.changes(b.bob, "", "file", "remove", number, id)
	testutil.Await(t, waitLong, pollEvery, "the removal on alice's machine", func() bool {
		return len(b.workItem(b.alice, "", "show", number).Item.Files) == 1
	}, b.boardState)
	if res := file(b.alice, "get", number, id); res.exit == 0 || !strings.Contains(res.stdout+res.stderr, "restore") {
		t.Errorf("a file that was removed: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
	}
	b.changes(b.bob, "", "file", "restore", number, id)
	good(b.bob, "get", number, id)
}

func TestAFileGoesFromASessionToAnother(t *testing.T) {
	t.Parallel()
	if os.Getenv(serverBinVar) != "" {
		t.Skip("a team of the built server has files once its owner turns them on: TestFilesOfTheBuiltServer")
	}
	b := newBoardTeam(t, startRestBackend(t), map[string]any{"board": true}, false)
	b.startAlice()
	b.startBob()
	filesGoBetween(t, b, "1")
}

// TestFilesOfTheBuiltServer is the same with the built server, where files
// are in trial: a session is refused until the team's owner turns them on.
func TestFilesOfTheBuiltServer(t *testing.T) {
	t.Parallel()
	bin := os.Getenv(serverBinVar)
	if bin == "" {
		t.Skip("the trials are the built server's: make server-test runs this")
	}
	needsServer(t, "0.77.0")
	provider, code := startProvider(t)
	backend := startServerWithApp(t, bin, provider, "a-secret")
	b := newBoardTeam(t, backend, map[string]any{"board": true}, false)
	b.startAlice()
	b.startBob()
	b.workItem(b.alice, "Zero\n", "add")
	b.settled(b.alice)
	note := filepath.Join(b.checkout, "note.txt")
	if err := os.WriteFile(note, []byte("early\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	if res := b.boardCommand(b.alice, "", "file", "add", "1", note); res.exit == 0 || !strings.Contains(res.stdout, "files_not_on") {
		t.Errorf("file add before the owner turned files on: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
	}
	open := b.runIn(b.checkout, b.terminalEnv(b.configDir), "", "board", "open", "--no-open", "--json")
	link := jsonResult[struct {
		Link string `json:"link"`
	}](t, open.stdout).Link
	owner := newAppBrowser(t, backend.url, code)
	if why := owner.signIn("alice", link, true); why != "" {
		t.Fatalf("alice was not signed in: %s", why)
	}
	var on struct{}
	if why := owner.ask("trial", map[string]any{"team_ref": b.teamRef, "name": "files", "is": "everybody"}, &on); why != "" {
		t.Fatalf("files were not turned on: %s", why)
	}
	filesGoBetween(t, b, "2")
}
