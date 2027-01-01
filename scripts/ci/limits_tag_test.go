//go:build !windows

package ci_test

import (
	"io/fs"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/testutil"
)

// TestNoBuildOfWhatShipsNamesTheLimitsTag: the build tag `longlimits` makes the
// limits of internal/limits twenty times as long and the flush a plain one
// (work item 827, ADR 0149). It is for the tests alone, so the files that say how
// something is built name it in the lines that run or lint tests, and nowhere else.
func TestNoBuildOfWhatShipsNamesTheLimitsTag(t *testing.T) {
	t.Parallel()
	root := testutil.RepoRoot(t)
	names := regexp.MustCompile(`longlimits|go_limits_tag|go_test_flags`)
	allowed := regexp.MustCompile(`^go_limits_tag +:= ?(longlimits)?$` +
		`|^go_test_flags += ` +
		`|^\t(set -a; \S+ \S+ set \+a; )?([A-Z_0-9]+=\S+ )*go test ` +
		`|^\t  (echo "GOOS=\$\$os |GOOS=\$\$os )\$\(golangci_lint\) run --build-tags longlimits `)
	for _, line := range strings.Split(read(t, filepath.Join(root, "Makefile")), "\n") {
		if strings.HasPrefix(line, "#") {
			continue
		}
		if !names.MatchString(line) {
			if strings.HasPrefix(line, "\t") && strings.Contains(line, "go test ") && !strings.Contains(line, "cargo test ") {
				t.Errorf("the Makefile runs Go tests on the shipped limits: %.160s", line)
			}
			continue
		}
		if strings.Contains(line, "go build") || !allowed.MatchString(line) {
			t.Errorf("the Makefile names the tests' limits in a line that is not known to be a test's: %.160s", line)
		}
	}
	for _, in := range []string{".goreleaser.yaml", ".github", "scripts", "server/Dockerfile", "server/development", "plugin", "muse", "codex", "grok", "antigravity"} {
		err := filepath.WalkDir(filepath.Join(root, filepath.FromSlash(in)), func(path string, entry fs.DirEntry, err error) error {
			if err != nil || !entry.Type().IsRegular() || strings.HasSuffix(path, "_test.go") {
				return err
			}
			text := read(t, path)
			if strings.HasSuffix(filepath.ToSlash(path), "/.github/workflows/go-under-load.yml") {
				// It runs the tests with the tag and without it, and hands out nothing but what they printed.
				if strings.Contains(text, "go build") || strings.Count(text, "          path: ") != 1 || !strings.Contains(text, "          path: round-*.txt\n") {
					t.Errorf("%s builds or hands out something else than the tests' output", path)
				}
				return nil
			}
			if strings.Contains(text, "longlimits") {
				t.Errorf("%s names the build tag of the tests' limits", path)
			}
			return nil
		})
		if err != nil {
			t.Error(err)
		}
	}
}

// TestCIRunsOneTestOnTheShippedLimits: `go test -run` is green when its name matches no test, so the name that ci.yml gives is held here.
func TestCIRunsOneTestOnTheShippedLimits(t *testing.T) {
	t.Parallel()
	root := testutil.RepoRoot(t)
	const name = "TestSessionLifecycleThroughTheRealBinary"
	step := "\n      - run: go test -count=1 -timeout 5m -run '^" + name + "$' ./internal/harness/e2e/\n"
	if strings.Count(read(t, filepath.Join(root, ".github", "workflows", "ci.yml")), step) != 1 {
		t.Errorf("ci.yml has to have this step once: %s", step)
	}
	if !strings.Contains(read(t, filepath.Join(root, "internal", "harness", "e2e", "e2e_test.go")), "\nfunc "+name+"(t *testing.T) {\n") {
		t.Errorf("internal/harness/e2e has no %s, and ci.yml runs it", name)
	}
}

// TestVersionsApartGivesEachTreeItsOwnLimitsTag: the script reads the tag from
// the Makefile of the tree whose tests it runs, and a release from before the
// tag has none.
func TestVersionsApartGivesEachTreeItsOwnLimitsTag(t *testing.T) {
	t.Parallel()
	root := testutil.RepoRoot(t)
	fn := regexp.MustCompile(`(?ms)^limits_of\(\) \{\n.*?^\}\n`).FindString(read(t, filepath.Join(root, "scripts", "ci", "versions-apart.sh")))
	if fn == "" {
		t.Fatal("versions-apart.sh has no limits_of")
	}
	for made, want := range map[string]string{
		"go_limits_tag      := longlimits\n": "longlimits",
		"go_limits_tag      :=\n":            "",
		"go_test_p          := 2\n":          "",
	} {
		dir := t.TempDir()
		if err := os.WriteFile(filepath.Join(dir, "Makefile"), []byte(made), 0o600); err != nil {
			t.Fatal(err)
		}
		//nolint:gosec // G204: the function is this repository's own, read from its script
		out, err := exec.CommandContext(t.Context(), "/bin/sh", "-c", fn+`limits_of "$1"`, "limits_of", dir).Output()
		if err != nil {
			t.Fatal(err)
		}
		if got := strings.TrimSpace(string(out)); got != want {
			t.Errorf("%q: the tag is %q, want %q", made, got, want)
		}
	}
}

func read(t *testing.T, path string) string {
	t.Helper()
	text, err := os.ReadFile(path) //nolint:gosec // G304: a file of this repository
	if err != nil {
		t.Fatal(err)
	}
	return string(text)
}
