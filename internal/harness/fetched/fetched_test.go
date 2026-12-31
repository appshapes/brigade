package fetched_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/harness/fetched"
)

func TestName(t *testing.T) {
	t.Parallel()
	for name, want := range map[string]string{
		"report.pdf":             "41-report.pdf",
		"Größe 2.png":            "41-Größe_2.png",
		"-rf":                    "41--rf",
		".bashrc":                "41-.bashrc",
		"$(x) `y`;z&.txt":        "41-__x___y__z_.txt",
		"a\x00b\u202e\u200b.txt": "41-a_b__.txt",
		"con":                    "41-con",
		"..":                     "41-file",
		"":                       "41-file",
		"a/b\\c":                 "41-a_b_c",
	} {
		if got := fetched.Name(41, name); got != want {
			t.Errorf("Name(%q) = %q, want %q", name, got, want)
		}
	}
	for _, long := range []string{strings.Repeat("ö", 200) + ".tar.gz", "a." + strings.Repeat("b", 400)} {
		got := fetched.Name(1_000_000, long)
		if len(got) > 190 || strings.ContainsRune(got, '\uFFFD') {
			t.Errorf("a long name is %d bytes: %q", len(got), got)
		}
	}
	if got := fetched.Name(1, strings.Repeat("ö", 200)+".tar.gz"); !strings.HasSuffix(got, ".gz") {
		t.Errorf("a long name lost its ending: %q", got)
	}
}

// TestNoFetchedFileIsAnInstruction: a harness reads some files as what its
// user tells it, by their names. No file of the board gets one of them here,
// whatever it was called: these are the names of today's harnesses, and the
// rule is for those that nobody knows yet.
func TestNoFetchedFileIsAnInstruction(t *testing.T) {
	t.Parallel()
	for _, name := range []string{"CLAUDE.md", "CLAUDE.local.md", "AGENTS.md", "AGENTS.override.md", "GEMINI.md", "GROK.md", "MUSE.md", ".cursorrules", ".mcp.json", "SKILL.md", ".brigade.json", "README.md"} {
		for _, given := range []string{name, strings.ToLower(name), strings.ToUpper(name), " " + name, name + ".", "x/" + name, "\u200b" + name} {
			path, err := fetched.Place(t.TempDir(), "0123456789abcdef", 7, given)
			if err != nil {
				t.Fatal(err)
			}
			for _, word := range strings.Split(filepath.ToSlash(path), "/") {
				if strings.EqualFold(word, name) {
					t.Errorf("%q is written as %s", given, path)
				}
			}
			if !strings.HasPrefix(filepath.Base(path), "7-") {
				t.Errorf("%q is written as %s, with no number before it", given, path)
			}
		}
	}
}

func TestPrune(t *testing.T) {
	t.Parallel()
	state, now := t.TempDir(), time.Now()
	put := func(id string, age time.Duration) string {
		t.Helper()
		path, err := fetched.Place(state, id, 1, "a.txt")
		if err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(path, nil, 0o600); err != nil {
			t.Fatal(err)
		}
		for _, p := range []string{path, filepath.Dir(path)} {
			if err := os.Chtimes(p, now, now.Add(-age)); err != nil {
				t.Fatal(err)
			}
		}
		return path
	}
	young, old := put("0123456789abcdef", fetched.KeptFor-time.Minute), put("fedcba9876543210", fetched.KeptFor+time.Minute)
	fetched.Prune(state, now)
	if _, err := os.Stat(young); err != nil {
		t.Error(err)
	}
	if _, err := os.Stat(old); !os.IsNotExist(err) {
		t.Errorf("an old file is still there: %v", err)
	}
	// Its folder is new, now that something was deleted in it: it goes later.
	fetched.Prune(state, now.Add(2*time.Hour))
	if _, err := os.Stat(filepath.Dir(old)); !os.IsNotExist(err) {
		t.Errorf("the empty folder is still there: %v", err)
	}
	if _, err := os.Stat(young); !os.IsNotExist(err) {
		t.Errorf("the other one is still there two hours later: %v", err)
	}
	fetched.Prune(filepath.Join(state, "none"), now)
}
