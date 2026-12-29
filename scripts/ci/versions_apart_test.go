//go:build !windows

package ci_test

import (
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/testutil"
)

// TestVersionsApartFindsTheTestsOfServerTest: scripts/ci/versions-apart.sh
// reads the tests it runs out of a Makefile's server-test, this tree's and,
// from its tag, the last release's (work item 741). A line written another
// way would leave its tests out of both pairs with nothing said, so every
// line that hands a server to the end-to-end tests is held to the form.
func TestVersionsApartFindsTheTestsOfServerTest(t *testing.T) {
	t.Parallel()
	root := testutil.RepoRoot(t)
	script, err := os.ReadFile(filepath.Join(root, "scripts", "ci", "versions-apart.sh"))
	if err != nil {
		t.Fatal(err)
	}
	fn := regexp.MustCompile(`(?ms)^tests_of\(\) \{\n.*?^\}\n`).Find(script)
	if fn == nil {
		t.Fatal("versions-apart.sh has no tests_of")
	}
	//nolint:gosec // G204: the function is this repository's own, read from its script
	out, err := exec.CommandContext(t.Context(), "/bin/sh", "-c", string(fn)+`tests_of "$1"`, "tests_of", root).Output()
	if err != nil {
		t.Fatal(err)
	}
	found := map[string]bool{}
	for name := range strings.SplitSeq(strings.TrimSpace(string(out)), "|") {
		found[name] = true
	}
	makefile, err := os.ReadFile(filepath.Join(root, "Makefile"))
	if err != nil {
		t.Fatal(err)
	}
	_, recipe, _ := strings.Cut(string(makefile), "\nserver-test:")
	recipe, _, _ = strings.Cut(recipe, "\n\n")
	want := 0
	for line := range strings.Lines(recipe) {
		if !strings.Contains(line, "./internal/harness/e2e/") {
			continue
		}
		for _, name := range regexp.MustCompile(`\bTest\w+`).FindAllString(line, -1) {
			want++
			if !found[name] {
				t.Errorf("versions-apart.sh does not run %s, which make server-test runs", name)
			}
		}
	}
	if !regexp.MustCompile(`(?m)^oldest_server := 0\.11\.\d+$`).Match(makefile) {
		t.Error("the Makefile's oldest_server is no 0.11 release: which one is promised is the owner's word (ADR 0112), and the operator's page names it")
	}
	if want < 50 || len(found) != want {
		t.Errorf("versions-apart.sh finds %d tests and make server-test names %d", len(found), want)
	}
}
