//go:build !windows

// scripts/release-board-notes.sh: the notes of a release of ours, from its page on GitHub to the board (work item
// 745, ADR 0116). The script is run for real with a stand-in `gh`, whose filters a real `jq` runs over recorded
// answers, and a stand-in `brigade` that keeps what it is handed.
package ci_test

import (
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/testutil"
)

const (
	boardNotesPage = "Brigade 0.74.0 keeps a release's notes.\r\n\r\n**Who must act**\r\n\r\n- **Team Member:** nothing.\r\n\r\n## What changed\r\n\r\n- Notes. `$(touch gone)`\r\n\r\n" +
		"## Assets\r\n\r\n| Asset | SHA-256 |\r\n| --- | --- |\r\n| `checksums.txt` | each |\r\n"
	boardNotesKept = "Brigade 0.74.0 keeps a release's notes.\n\n**Who must act**\n\n- **Team Member:** nothing.\n\n## What changed\n\n- Notes. `$(touch gone)`\n"
	boardNotesRun  = `{"databaseId":7,"displayTitle":"release notes v0.74.0","status":"completed","conclusion":"success","url":"https://github.test/runs/7"}`
)

type boardNotes struct {
	t   *testing.T
	dir string
}

// newBoardNotes answers the listing with runs, one JSON list for each call and the last one again and again, and has
// the release published so long ago.
func newBoardNotes(t *testing.T, page string, ago time.Duration, runs ...string) *boardNotes {
	t.Helper()
	if _, err := exec.LookPath("jq"); err != nil {
		t.Skip("jq is not on PATH")
	}
	b := &boardNotes{t: t, dir: t.TempDir()}
	if err := os.MkdirAll(filepath.Join(b.dir, "bin"), 0o700); err != nil {
		t.Fatal(err)
	}
	b.write("runs", strings.Join(runs, "\n")+"\n")
	b.write("page.md", page)
	b.write("published", time.Now().Add(-ago).UTC().Format(time.RFC3339))
	d := "d=" + shellQuote(b.dir) + "\n"
	b.program("gh", `#!/bin/sh
`+d+`printf '%s\n' "$*" >> "$d/gh.log"
for last; do :; done
case "$*" in
  "run list "*)
    line=$(head -n 1 "$d/runs")
    [ "$(grep -c '' "$d/runs")" = 1 ] || { sed 1d "$d/runs" > "$d/left"; mv "$d/left" "$d/runs"; }
    [ "$line" != '!fail' ] || exit 1
    printf '%s\n' "$line" | jq -r "$last" ;;
  "release view "*publishedAt*)
    [ ! -f "$d/unpublished" ] || { echo "release not found" >&2; exit 1; }
    jq -n --arg at "$(cat "$d/published")" '{publishedAt: $at}' | jq -r "$last" ;;
  "release view "*) jq -n --rawfile body "$d/page.md" '{body: $body}' | jq -r "$last" ;;
  *) exit 9 ;;
esac
`)
	b.program("brigade", `#!/bin/sh
`+d+`printf '%s\n' "$*" >> "$d/brigade.log"
case "$1 $2" in
  "help release") [ -f "$d/older" ] || echo "notes <project> <release>" ;;
  "release show") [ ! -f "$d/unknown" ] || { echo "Brigade has no release of that name" >&2; exit 5; } ;;
  "release notes")
    cat > "$d/notes"
    [ ! -f "$d/refuses" ] || { echo "the text looks like it carries a credential" >&2; exit 4; }
    echo written ;;
  *) exit 9 ;;
esac
`)
	return b
}

func (b *boardNotes) write(name, text string) {
	b.t.Helper()
	if err := os.WriteFile(filepath.Join(b.dir, name), []byte(text), 0o600); err != nil {
		b.t.Fatal(err)
	}
}

func (b *boardNotes) program(name, body string) {
	b.t.Helper()
	testutil.WriteExecutable(b.t, filepath.Join(b.dir, "bin", name), []byte(body))
}

func (b *boardNotes) read(name string) string {
	b.t.Helper()
	//nolint:gosec // G304: under t.TempDir().
	raw, err := os.ReadFile(filepath.Join(b.dir, name))
	if err != nil && !os.IsNotExist(err) {
		b.t.Fatal(err)
	}
	return string(raw)
}

func (b *boardNotes) run(args ...string) result {
	b.t.Helper()
	env := append(baseEnv(b.t, b.dir), "RELEASE_NOTES_POLL_SECONDS=1", "RELEASE_NOTES_WAIT_SECONDS=4")
	for i, kv := range env {
		if rest, ok := strings.CutPrefix(kv, "PATH="); ok {
			env[i] = "PATH=" + filepath.Join(b.dir, "bin") + string(os.PathListSeparator) + rest
		}
	}
	return runScriptAt(b.t, filepath.Join(testutil.RepoRoot(b.t), "scripts", "release-board-notes.sh"), b.dir, env, args...)
}

func TestReleaseBoardNotes(t *testing.T) {
	t.Parallel()
	list := func(runs ...string) string { return "[" + strings.Join(runs, ",") + "]" }
	is := func(from, to string) string { return strings.Replace(boardNotesRun, from, to, 1) }
	going := is(`"completed","conclusion":"success"`, `"in_progress","conclusion":""`)
	red := is(`"success"`, `"failure"`)
	dry := is(`v0.74.0"`, `v0.74.0 (dry run)"`)
	other := is(`v0.74.0"`, `v0.74.01"`)
	for name, c := range map[string]struct {
		page   string
		ago    time.Duration
		runs   []string
		file   string
		args   []string
		exit   int
		says   string
		writes string // what `release notes` is called with, "" when it is not
	}{
		"written":             {runs: []string{list(boardNotesRun)}, says: "written", writes: "release notes Brigade 0.74.0"},
		"waited for":          {runs: []string{list(), list(dry, other), list(going), list(boardNotesRun)}, says: "waiting for it to end", writes: "release notes Brigade 0.74.0"},
		"asked again":         {runs: []string{"!fail", list(boardNotesRun)}, says: "written", writes: "release notes Brigade 0.74.0"},
		"never answered":      {runs: []string{"!fail"}, exit: 1, says: "five times in a row"},
		"the newest run":      {runs: []string{list(is(`:7,`, `:8,`), is(`:7,"displayTitle":"release notes v0.74.0","status":"completed","conclusion":"success"`, `:6,"displayTitle":"release notes v0.74.0","status":"completed","conclusion":"failure"`))}, says: "written", writes: "release notes Brigade 0.74.0"},
		"a red run":           {runs: []string{list(red)}, exit: 1, says: "ended as failure (https://github.test/runs/7): Brigade 0.74.0 has no notes on the board"},
		"never ends":          {runs: []string{list(going)}, exit: 1, says: "are not written after 4s"},
		"no run, just out":    {runs: []string{list(dry)}, exit: 1, says: "are not written after 4s"},
		"no run, long out":    {ago: 48 * time.Hour, runs: []string{list(dry)}, exit: 1, says: "Start it (gh workflow run release-notes.yml -f tag=v0.74.0)"},
		"of the plugin":       {ago: 48 * time.Hour, runs: []string{list()}, args: []string{"0.73.0", "plugin"}, says: "names v0.73.0", writes: "release notes Brigade plugin 0.73.0"},
		"of the server":       {ago: 48 * time.Hour, runs: []string{list()}, args: []string{"0.19.0", "server"}, says: "names server-v0.19.0", writes: "release notes Brigade server 0.19.0"},
		"not published":       {runs: []string{list()}, file: "unpublished", exit: 1, says: "GitHub shows no published release v0.74.0"},
		"not on the board":    {runs: []string{list(boardNotesRun)}, file: "unknown", exit: 1, says: "the board does not show the release Brigade 0.74.0"},
		"an older brigade":    {runs: []string{list(boardNotesRun)}, file: "older", exit: 1, says: "BRIGADE=bin/brigade"},
		"refused":             {runs: []string{list(boardNotesRun)}, file: "refuses", exit: 1, says: "looks like it carries a credential\nboard-notes: the board did not take the notes of v0.74.0", writes: "release notes Brigade 0.74.0"},
		"nothing but files":   {page: "## Assets\n\n- `checksums.txt`\n", runs: []string{list(boardNotesRun)}, exit: 1, says: "says nothing beside its files"},
		"without its line":    {args: []string{"0.73.0"}, runs: []string{list()}, exit: 1, says: "name its line too, plugin or server"},
		"no version":          {args: []string{"v0.74.0"}, runs: []string{list()}, exit: 1, says: "usage:"},
		"a version and more":  {args: []string{"0.74.0;x"}, runs: []string{list()}, exit: 1, says: "usage:"},
		"a line that is none": {args: []string{"0.74.0", "app"}, runs: []string{list()}, exit: 1, says: "got the line 'app'"},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			page, args := boardNotesPage, []string{"0.74.0"}
			if c.page != "" {
				page = c.page
			}
			if c.args != nil {
				args = c.args
			}
			b := newBoardNotes(t, page, c.ago, c.runs...)
			if c.file != "" {
				b.write(c.file, "")
			}
			res := b.run(args...)
			if said := res.all(); res.code != c.exit || !strings.Contains(said, c.says) {
				t.Errorf("exit %d, want %d, and %q in\n%s", res.code, c.exit, c.says, said)
			}
			var wrote string
			for _, call := range strings.Split(b.read("brigade.log"), "\n") {
				if strings.HasPrefix(call, "release notes ") {
					wrote = call
				}
			}
			if wrote != c.writes {
				t.Errorf("called %q, want %q", wrote, c.writes)
			}
			if got := b.read("notes"); c.writes != "" && got != boardNotesKept {
				t.Errorf("handed to the board:\n%s", got)
			}
		})
	}
}

// TestTheNotesWorkflowIsWhatTheScriptReads: the script finds a run by its name, and the files by their heading.
func TestTheNotesWorkflowIsWhatTheScriptReads(t *testing.T) {
	t.Parallel()
	raw, err := os.ReadFile(filepath.Join(testutil.RepoRoot(t), ".github", "workflows", "release-notes.yml"))
	if err != nil {
		t.Fatal(err)
	}
	for _, want := range []string{
		"\nrun-name: release notes ${{ inputs.tag }}${{ inputs.dry_run && ' (dry run)' || '' }}\n",
		"last and under the heading\n           `## Assets`: ",
	} {
		if !strings.Contains(string(raw), want) {
			t.Errorf("release-notes.yml has no %q, which scripts/release-board-notes.sh reads by", want)
		}
	}
}
