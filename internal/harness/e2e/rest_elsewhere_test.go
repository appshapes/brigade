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
//  4. Work and a release of a tool with whole keys (work item 832) come the
//     same way, through a server that knows nothing of either.
//  5. That work is moved to another space there (work item 839): it is the
//     same work item, and the plugin of the last release reads it too.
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

	// --- 4 ---
	const project, epic, work = "00000000000000d9", "00000000000000f9", "00000000000000b9"
	head := func(id string) string {
		return `{"v":1,"item":"` + id + `","seq":1,"at":"2026-12-20T09:00:00Z","by":"Mira Lund, on Jira","theirs":{"tool":"jira","by":"m1"},`
	}
	const name = "000000001-1797757200000-0000000a.json"
	late := map[string]string{
		"projects/" + project + "/" + name: head(project) + `"project":{"name":"Ferry app"}}`,
		"releases/" + epic + "/" + name:    head(epic) + `"release":{"project":"` + project + `","name":"The winter timetable","elsewhere":{"tool":"jira","id":"10015","is":"epic","key":"FERRY-15","link":"https://ferry.example.com/browse/FERRY-15"}}}`,
		"items/" + work + "/" + name:       head(work) + `"set":{"number":941,"title":"Tell the crew how many cars are coming","list":"todo","project":"` + project + `","releases":{"add":["` + epic + `"]},"elsewhere":{"tool":"jira","id":"10941","number":941,"key":"FERRY-941","board":"Ferry app","list":"To Do","stands":"open","added":{"lines":[{"name":"Priority","text":"High"}]}}}}`,
	}
	for at, text := range late {
		path := filepath.Join(from, filepath.FromSlash(at))
		if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(path, []byte(text), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	testutil.Await(t, waitLong, pollEvery, "the work and the release of the other tool on bob's machine", func() bool {
		for at := range late {
			if _, err := os.Stat(filepath.Join(to, filepath.FromSlash(at))); err != nil {
				return false
			}
		}
		return true
	}, b.boardState)
	shown = said(b.bob, "", "show", "941").stdout
	if !strings.Contains(shown, "from Jira: FERRY-941 of Ferry app") || !strings.Contains(shown, "Priority: High") {
		t.Errorf("bob reads of work with a key:\n%s", shown)
	}
	if res := b.run(b.restEnv(b.bob), "", "release", "show", "Ferry app", "The winter timetable"); !strings.Contains(res.stdout, "from Jira: the epic FERRY-15") {
		t.Errorf("bob reads of the epic: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
	}

	// --- 5 ---
	moved := "items/" + work + "/000000002-1797760800000-0000000b.json"
	text := strings.Replace(head(work), `"seq":1`, `"seq":2`, 1) + `"set":{"elsewhere":{"tool":"jira","id":"10941","number":7,"key":"PIER-7","board":"Pier desk","list":"To Do","stands":"open","board_id":"10002"}}}`
	if err := os.WriteFile(filepath.Join(from, filepath.FromSlash(moved)), []byte(text), 0o600); err != nil {
		t.Fatal(err)
	}
	testutil.Await(t, waitLong, pollEvery, "the move on bob's machine", func() bool {
		_, err := os.Stat(filepath.Join(to, filepath.FromSlash(moved)))
		return err == nil
	}, b.boardState)
	shown = said(b.bob, "", "show", "941").stdout
	if !strings.Contains(shown, "from Jira: PIER-7 of Pier desk") || !strings.Contains(shown, "Pier desk in Jira") || strings.Contains(shown, "FERRY-941 of") {
		t.Errorf("bob reads of work that was moved to another space:\n%s", shown)
	}
}
