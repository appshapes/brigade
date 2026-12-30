//go:build !windows

package e2e

import (
	"encoding/json"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/testutil"
)

// examples are the change files that the board's app is built against.
const examples = "../../../server/app/examples/files.json"

// TestWorkFromAnotherToolReachesBothMachines is work item 757 with the real
// binaries, on a server: nothing brings a card in yet, so its files are put
// into alice's folder as the server is going to write them.
//
//  1. bob's machine has them through the server, and his `show` says where
//     the work item is from, what its card says beside the description and
//     who wrote there; the comment that was changed there once, and nothing
//     of the one that was deleted.
//  2. bob writes the description anew: what the card says is still there.
//  3. Mira, who is known from the card alone, is given work and written to,
//     and is not waited for.
func TestWorkFromAnotherToolReachesBothMachines(t *testing.T) {
	t.Parallel()
	b := newBoardTeam(t, startRestBackend(t), map[string]any{"board": true}, true)
	b.startAlice()
	b.startBob()
	b.liveWatcher(b.bob)
	b.arrives(b.alice)
	b.arrives(b.bob)
	said := func(s session, stdin string, args ...string) result {
		t.Helper()
		return b.run(b.restEnv(s), stdin, slices.Concat([]string{"work-item"}, args)...)
	}

	// --- 1 ---
	raw, err := os.ReadFile(examples)
	if err != nil {
		t.Fatal(err)
	}
	var made struct {
		Elsewhere []struct{ Path, Text string }
	}
	if err := json.Unmarshal(raw, &made); err != nil || len(made.Elsewhere) == 0 {
		t.Fatalf("%s: %v, %d files", examples, err, len(made.Elsewhere))
	}
	from, to := b.mustMap(b.alice).BoardFolder, b.mustMap(b.bob).BoardFolder
	for _, one := range made.Elsewhere {
		path := filepath.Join(from, filepath.FromSlash(one.Path))
		if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(path, []byte(one.Text), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	testutil.Await(t, waitLong, pollEvery, "the card's files on bob's machine", func() bool {
		return !slices.ContainsFunc(made.Elsewhere, func(one struct{ Path, Text string }) bool {
			_, err := os.Stat(filepath.Join(to, filepath.FromSlash(one.Path)))
			return err != nil
		})
	}, b.boardState)
	shown := said(b.bob, "", "show", "9").stdout
	t.Logf("bob reads:\n%s", shown)
	for _, want := range []string{
		"assigned: Mira Lund (from Trello, not on this board yet)", "from Trello: card 41 of the board Ferry app, in In progress there",
		"[x] An old Android", "Due on Trello: 2027-01-05", "Mira Lund, on Trello", "They were off by four.",
	} {
		if !strings.Contains(shown, want) {
			t.Errorf("bob's machine does not say %q", want)
		}
	}
	for _, never := range []string{"They were of by four.", "Is that the 7:40?", "(name not confirmed)"} {
		if strings.Contains(shown, never) {
			t.Errorf("bob's machine says %q", never)
		}
	}

	// --- 2 ---
	b.workItem(b.bob, "The boarding pass opens with no signal\n\nIt has to open at the north quay.\n", "edit", "9")
	if shown = said(b.bob, "", "show", "9").stdout; !strings.Contains(shown, "It has to open at the north quay.") || !strings.Contains(shown, "[x] An old Android") {
		t.Errorf("after bob wrote the description anew:\n%s", shown)
	}

	// --- 3 ---
	b.workItem(b.bob, "Write to the crew", "add")
	added := b.workItem(b.bob, "", "list").Items
	number := itoa(added[len(added)-1].Number)
	b.workItem(b.bob, "", "assign", number, "--to", "Mira Lund")
	b.workItem(b.bob, "Which quay was it?\n", "comment", "9", "--for", "Mira Lund")
	if res := b.boardCommand(b.bob, "a yes\n", "waits", "9", "--to", "Mira Lund"); res.exit == 0 || !strings.Contains(res.stdout, "not_here_yet") {
		t.Errorf("a wait on somebody who reads nothing here: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
	}
}
