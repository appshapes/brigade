package skillgen_test

import (
	"encoding/json"
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/packagecheck"
	"github.com/appshapes/brigade/internal/skillgen"
	"github.com/appshapes/brigade/internal/testutil"
)

// TestSourcesRender: every source renders for every harness, and its
// frontmatter carries the keys that harness takes and no other.
func TestSourcesRender(t *testing.T) {
	t.Parallel()
	root := testutil.RepoRoot(t)
	names, err := skillgen.Sources(root)
	if err != nil || len(names) == 0 {
		t.Fatalf("sources: %v, %v", names, err)
	}
	for _, skill := range names {
		for _, h := range skillgen.Harnesses {
			out, err := skillgen.Render(root, skill, h)
			if err != nil {
				t.Fatalf("%s for %s: %v", skill, h.ID, err)
			}
			text := string(out)
			if strings.Contains(text, "{{") || strings.Contains(text, "}}") || strings.Contains(text, "<no value>") {
				t.Errorf("%s for %s: a mark was left in the copy", skill, h.ID)
			}
			front, _, _ := strings.Cut(strings.TrimPrefix(text, "---\n"), "\n---\n")
			if !strings.Contains(front, "name: "+skill+"\n") || !strings.Contains(front, "description:") {
				t.Errorf("%s for %s: the frontmatter has no name or no description:\n%s", skill, h.ID, front)
			}
			for _, key := range []string{"user-invocable", "argument-hint", "allowed-tools"} {
				if has := strings.Contains(front, "\n"+key+":"); has && !slices.Contains(h.Frontmatter, key) {
					t.Errorf("%s for %s: the frontmatter carries %s, which that harness does not take", skill, h.ID, key)
				}
			}
		}
	}
}

// TestSkillsThatOnlyLookAllowNoWrite holds ADR 0076: what such a skill
// lets the model run unasked reads the board, and no word after it makes
// it a write.
func TestSkillsThatOnlyLookAllowNoWrite(t *testing.T) {
	t.Parallel()
	reads := []string{
		"brigade work-item list:*", "brigade work-item lists", "brigade work-item show:*", "brigade work-item page",
		"brigade roadmap", "brigade sessions:*", "brigade whoami:*",
	}
	root := testutil.RepoRoot(t)
	for _, skill := range []string{"work-items", "work-item-next", "sessions", "whoami"} {
		out, err := os.ReadFile(filepath.Join(root, "plugin", "skills", skill, "SKILL.md"))
		if err != nil {
			t.Fatal(err)
		}
		_, line, _ := strings.Cut(string(out), "\nallowed-tools: ")
		line, _, _ = strings.Cut(line, "\n")
		if line == "" {
			t.Errorf("%s allows nothing beforehand", skill)
		}
		for rule := range strings.SplitSeq(line, ", ") {
			command := strings.TrimSuffix(strings.TrimPrefix(rule, "Bash("), ")")
			if !slices.Contains(reads, command) {
				t.Errorf("%s allows %q beforehand, which is not known to read only", skill, rule)
			}
		}
	}
}

// TestCopiesAreCurrent is the gate inside `make test`: every package's
// copy of every skill is what its source renders, byte for byte. A copy
// that was edited by hand, or a source changed without `make
// skills-generate`, fails here and in `make skills-check`.
func TestCopiesAreCurrent(t *testing.T) {
	t.Parallel()
	root := testutil.RepoRoot(t)
	stale, err := skillgen.Check(root)
	if err != nil {
		t.Fatal(err)
	}
	for _, s := range stale {
		t.Error(s)
	}
	names, err := skillgen.Sources(root)
	if err != nil || len(names) != 19 {
		t.Fatalf("%d sources, %v; the five packages ship nineteen skills", len(names), err)
	}
}

// TestCheckFindsAStaleAndAMissingCopy: a tree with one source, whose
// copies are written, checks clean; one copy changed and one removed are
// each reported, and a write puts both back.
func TestCheckFindsAStaleAndAMissingCopy(t *testing.T) {
	t.Parallel()
	root := t.TempDir()
	src := "---\nname: hello\ndescription: Says hello.\nuser-invocable: true\nallowed-tools: Bash(brigade:*)\n---\n\n" +
		"Type `{{invoke \"hello\"}}`{{if in \"grok\"}} in a direct TUI{{end}}, in one {{say \"claude\" \"Bash\" \"*\" \"shell\"}} call.\n"
	if err := os.MkdirAll(filepath.Join(root, skillgen.SourceDir), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(root, skillgen.SourceDir, "hello.md"), []byte(src), 0o600); err != nil {
		t.Fatal(err)
	}
	changed, err := skillgen.Write(root, "")
	if err != nil || len(changed) != len(skillgen.Harnesses) {
		t.Fatalf("write: %v, %v", changed, err)
	}
	if stale, err := skillgen.Check(root); err != nil || len(stale) != 0 {
		t.Fatalf("a tree just written: %v, %v", stale, err)
	}
	want := map[string]string{
		"claude":      "---\nname: hello\ndescription: Says hello.\nuser-invocable: true\nallowed-tools: Bash(brigade:*)\n---\n\nType `/brigade:hello`, in one Bash call.\n",
		"muse":        "---\nname: hello\ndescription: Says hello.\nuser-invocable: true\n---\n\nType `brigade:hello`, in one shell call.\n",
		"codex":       "---\nname: hello\ndescription: Says hello.\n---\n\nType `$brigade:hello`, in one shell call.\n",
		"grok":        "---\nname: hello\ndescription: Says hello.\n---\n\nType `/brigade:hello` in a direct TUI, in one shell call.\n",
		"antigravity": "---\nname: hello\ndescription: Says hello.\n---\n\nType `/brigade:hello`, in one shell call.\n",
	}
	for _, h := range skillgen.Harnesses {
		got, err := os.ReadFile(filepath.Join(root, skillgen.Copy(h, "hello")))
		if err != nil || string(got) != want[h.ID] {
			t.Errorf("%s:\n%q\nwant\n%q (%v)", h.ID, got, want[h.ID], err)
		}
	}
	codex, _ := skillgen.ByID("codex")
	grok, _ := skillgen.ByID("grok")
	if err := os.WriteFile(filepath.Join(root, skillgen.Copy(codex, "hello")), []byte("edited by hand\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := os.Remove(filepath.Join(root, skillgen.Copy(grok, "hello"))); err != nil {
		t.Fatal(err)
	}
	stale, err := skillgen.Check(root)
	if err != nil || len(stale) != 2 || stale[0].Path != skillgen.Copy(codex, "hello") || stale[0].Why != "differs" ||
		stale[1].Path != skillgen.Copy(grok, "hello") || stale[1].Why != "missing" {
		t.Fatalf("a changed copy and a missing one: %+v, %v", stale, err)
	}
	if changed, err := skillgen.Write(root, ""); err != nil || len(changed) != 2 {
		t.Fatalf("the write that puts them back: %v, %v", changed, err)
	}
	if stale, err := skillgen.Check(root); err != nil || len(stale) != 0 {
		t.Fatalf("after the write: %v, %v", stale, err)
	}
	// A skill written by hand into one package has no source: the check
	// names it, and a write leaves it for a person to remove or to source.
	orphan := filepath.Join(root, skillgen.Copy(codex, "byhand"))
	if err := os.MkdirAll(filepath.Dir(orphan), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(orphan, []byte("---\nname: byhand\n---\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	if _, err := skillgen.Write(root, ""); err != nil {
		t.Fatal(err)
	}
	stale, err = skillgen.Check(root)
	if err != nil || len(stale) != 1 || stale[0].Path != skillgen.Copy(codex, "byhand") || stale[0].Why != "has no source" {
		t.Fatalf("a skill with no source: %+v, %v", stale, err)
	}
}

// TestADescriptionOverTheLimitIsNotWritten (work item 306): a source whose
// description is at the limit for the harness with the longest invocation
// rendering renders for all four; one character more and the generator
// refuses it, naming the source, the harness and the length, and writes no
// copy, not even those of the harnesses it fits.
func TestADescriptionOverTheLimitIsNotWritten(t *testing.T) {
	t.Parallel()
	source := func(t *testing.T, filler int) string {
		t.Helper()
		root := t.TempDir()
		// The description is longest in Codex CLI's rendering alone, which
		// carries two characters the others do not.
		src := "---\nname: hello\ndescription: >-\n  `{{invoke \"hello\"}}`{{if in \"codex\"}} x{{end}}\n  " + strings.Repeat("a", filler) + "\n---\nbody\n"
		if err := os.MkdirAll(filepath.Join(root, skillgen.SourceDir), 0o700); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(filepath.Join(root, skillgen.SourceDir, "hello.md"), []byte(src), 0o600); err != nil {
			t.Fatal(err)
		}
		return root
	}
	// Codex CLI's value is the invocation in backticks, " x", one space and
	// the filler.
	atLimit := packagecheck.DescriptionLimit - len("`$brigade:hello` x ")
	root := source(t, atLimit)
	if changed, err := skillgen.Write(root, ""); err != nil || len(changed) != len(skillgen.Harnesses) {
		t.Fatalf("at the limit: %v, %v", changed, err)
	}
	root = source(t, atLimit+1)
	changed, err := skillgen.Write(root, "")
	if err == nil || !strings.Contains(err.Error(), "hello.md for codex") || !strings.Contains(err.Error(), "1025 characters") {
		t.Fatalf("one character over: %v, %v", changed, err)
	}
	// Claude Code's and Muse Code's renderings fit and come first in the
	// table: nothing of them was written either.
	for _, h := range skillgen.Harnesses {
		if _, err := os.Stat(filepath.Join(root, skillgen.Copy(h, "hello"))); err == nil {
			t.Errorf("%s's copy was written though the source fails for Codex CLI", h.ID)
		}
	}
	if len(changed) != 0 {
		t.Errorf("the failed write reports %v", changed)
	}
	if _, err := skillgen.Check(root); err == nil {
		t.Error("the check passed a source whose description is over the limit")
	}
	claude, _ := skillgen.ByID("claude")
	if _, err := skillgen.Render(root, "hello", claude); err != nil {
		t.Errorf("Claude Code's rendering is under the limit, and each rendering is counted on its own: %v", err)
	}
}

// TestTheTableIsTheRegistrys: every harness of docs/harnesses.json has a
// row of the table that writes into its package's skills directory, in the
// registry's order, and the table has no other row. A harness added to the
// registry without one fails here, before its skills are four hand-written
// copies again.
func TestTheTableIsTheRegistrys(t *testing.T) {
	t.Parallel()
	raw, err := os.ReadFile(filepath.Join(testutil.RepoRoot(t), "docs", "harnesses.json"))
	if err != nil {
		t.Fatal(err)
	}
	var registry struct {
		Harnesses []struct {
			ID     string `json:"id"`
			Skills string `json:"skills"`
		} `json:"harnesses"`
	}
	if err := json.Unmarshal(raw, &registry); err != nil {
		t.Fatal(err)
	}
	var want, got []string
	for _, h := range registry.Harnesses {
		want = append(want, h.Skills)
	}
	for _, h := range skillgen.Harnesses {
		got = append(got, h.Skills)
	}
	if !slices.Equal(got, want) {
		t.Errorf("the table writes into %v; the registry's harnesses keep their skills in %v", got, want)
	}
}

// TestASourceMustSpeakForEveryHarness: a mark that names a harness the
// table does not have, or a `say` with no words for one, is an error and
// not a copy with a hole in it.
func TestASourceMustSpeakForEveryHarness(t *testing.T) {
	t.Parallel()
	for name, body := range map[string]string{
		"an unknown harness in a block": "{{if in \"cursor\"}}x{{end}}",
		"an unknown harness in say":     "{{say \"cursor\" \"x\" \"*\" \"y\"}}",
		"say with no words for one":     "{{say \"claude\" \"x\" \"muse\" \"y\"}}",
		"say with an odd count":         "{{say \"claude\"}}",
		"commandAt outside its block":   "{{commandAt}}",
		"commandAt with two indents":    "{{if notin \"claude\"}}{{commandAt \" \" \" \"}}{{end}}",
		"no frontmatter":                "",
	} {
		root := t.TempDir()
		src := "---\nname: hello\ndescription: d\n---\n" + body + "\n"
		if name == "no frontmatter" {
			src = "hello\n"
		}
		if err := os.MkdirAll(filepath.Join(root, skillgen.SourceDir), 0o700); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(filepath.Join(root, skillgen.SourceDir, "hello.md"), []byte(src), 0o600); err != nil {
			t.Fatal(err)
		}
		if _, err := skillgen.Check(root); err == nil {
			t.Errorf("%s: the check passed", name)
		}
	}
}

// TestASkillThatRunsBrigadeSaysWhereItIs (work item 425): in a package
// whose host does not put `brigade` on PATH, every skill that has the
// model run a `brigade` command says where the command is, in one of the
// ways below, and Claude Code's copies, where the plugin puts the command
// on PATH, never carry the sentence. Whether a copy runs a command is
// read from the copy: a `brigade <verb>` in backticks or at the start of
// a line of a code block.
func TestASkillThatRunsBrigadeSaysWhereItIs(t *testing.T) {
	t.Parallel()
	root := testutil.RepoRoot(t)
	const sentence = "Here `brigade` is this package's own command, run by its absolute path."
	runs := regexp.MustCompile("(?m)(`|^\\s*)brigade [a-z]")
	// The other ways a copy says it, each a whole clause of its own text.
	ways := []string{
		"the bootstrap's path that line gave",                      // join and move, Muse Code and Codex CLI
		"`brigade` is the bootstrap the session-start line named",  // team-messaging, Muse Code and Codex CLI
		"and the command is its absolute `bin/brigade`",            // team-messaging, Grok Build
		"plugin cache for `brigade` (the session-start line names", // setup, Muse Code and Codex CLI
		"installed package's absolute `bin/brigade` for `brigade`", // setup, Grok Build
	}
	skills, err := skillgen.Sources(root)
	if err != nil {
		t.Fatal(err)
	}
	said := 0
	for _, h := range skillgen.Harnesses {
		for _, skill := range skills {
			text, err := skillgen.Render(root, skill, h)
			if err != nil {
				t.Fatalf("%s for %s: %v", skill, h.ID, err)
			}
			_, body, _ := strings.Cut(strings.TrimPrefix(string(text), "---\n"), "\n---\n")
			n := strings.Count(body, sentence)
			if h.ID == "claude" {
				if n != 0 {
					t.Errorf("Claude Code's %s says where brigade is, and its plugin puts it on PATH", skill)
				}
				continue
			}
			if n > 1 {
				t.Errorf("%s for %s says it %d times", skill, h.ID, n)
			}
			if n == 1 {
				said++
				if !strings.Contains(body, "`<package>/skills/"+skill+"/SKILL.md`") {
					t.Errorf("%s for %s names another skill's file", skill, h.ID)
				}
				continue
			}
			if !runs.MatchString(body) {
				continue
			}
			if !slices.ContainsFunc(ways, func(w string) bool { return strings.Contains(body, w) }) {
				t.Errorf("%s for %s has the model run a brigade command and does not say where the command is", skill, h.ID)
			}
		}
	}
	// The skills of the work item, project, decision, board-people and msteams in four packages, and
	// join, move and update in Grok Build.
	if said != 59 {
		t.Errorf("%d copies carry the sentence, want 59", said)
	}
}
