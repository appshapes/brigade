//go:build !windows

// This file is the test of scripts/release-prep.sh, the release sequence of plan 7.7. It lives beside
// checks_test.go and borrows its vocabulary (result, baseEnv, wantPass, wantFail): the script is shell, and the
// only property a release script really has is that each of its refusals FIRES.
//
// Every case builds a throwaway repository under t.TempDir() -- its own `git init`, its own go.mod, its own
// plugin/ pins -- and puts STUBS for `go`, `make` and `bin/goreleaser` in front of it on PATH. The stubs are what
// make the whole DRY_RUN=1 path testable offline in milliseconds: they record the environment and arguments the
// script hands them (so the GOTOOLCHAIN and GORELEASER_CURRENT_TAG contract is asserted, not assumed) and write
// the two checksums.txt files the script compares. The real four-target build is not this file's job -- the
// P2-12 rehearsal ran that end to end against the real toolchain and the real goreleaser.
package ci_test

import (
	"errors"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/testutil"
)

// ---------------------------------------------------------------------------------------------------------
// the fixture repository

// hashes are stand-in sha256 columns for the four assets, one repeated hex digit each, so a mismatch injected
// by the goreleaser stub is visible at a glance in a failure message.
var hashes = [4]string{
	strings.Repeat("1", 64),
	strings.Repeat("2", 64),
	strings.Repeat("3", 64),
	strings.Repeat("4", 64),
}

// goLine is the go.mod language version every fixture declares. It is deliberately NOT the repository's own:
// nothing here runs a real toolchain, and a fixed string keeps the toolchain assertions readable.
const goLine = "1.27.0"

const manifest = `{
  "name": "brigade",
  "version": "0.0.0"
}
`

func serverLock(ours string) string {
	return "version = 4\n\n[[package]]\nname = \"brigade-board\"\nversion = \"" + ours + "\"\ndependencies = [\n \"serde\",\n]\n\n" +
		"[[package]]\nname = \"brigade-server\"\nversion = \"" + ours + "\"\n\n" +
		"[[package]]\nname = \"brig\"\nversion = \"0.0.0\"\nsource = \"registry\"\n\n" +
		"[[package]]\nname = \"serde\"\nversion = \"0.0.0\"\nsource = \"registry\"\n"
}

type repo struct {
	t       *testing.T
	root    string
	home    string
	stubBin string
}

// newRepo lays out a releasable fixture on branch `master`: go.mod, the plugin pins, a manifest, an executable
// bin/goreleaser stub and PATH stubs for `go` and `make`, all committed so the tree starts clean.
func newRepo(t *testing.T) *repo {
	t.Helper()
	root := t.TempDir()
	r := &repo{t: t, root: root, home: filepath.Join(root, ".home"), stubBin: filepath.Join(root, ".stub-bin")}
	r.mkdir(r.home)
	r.mkdir(r.stubBin)

	r.write("go.mod", "module example.invalid/fixture\n\ngo "+goLine+"\n", 0o600)
	r.write("plugin/bin/VERSION", "0.0.0\n", 0o600)
	r.write("plugin/bin/checksums.txt", "", 0o600)
	r.write("plugin/.claude-plugin/plugin.json", manifest, 0o600)
	// The release's changelog section: the card-110 precondition refuses a version with none.
	r.write("CHANGELOG.md", "# Changelog\n\n## [0.1.0] — 2026-01-01\n\n### Added\n\n- The fixture.\n", 0o600)
	// The server's three files, whose numbers a release writes too (work item 740). The lock file has a crate of
	// the workspace, one of somebody else's with a version that looks the same, and one whose name only begins so.
	r.write("server/VERSION", "0.0.0\n", 0o600)
	r.write("server/Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n\n[workspace.package]\nversion = \"0.0.0\"\nrust-version = \"1.89\"\n\n[workspace.dependencies]\nserde = { version = \"1\" }\n", 0o600)
	r.write("server/Cargo.lock", serverLock("0.0.0"), 0o600)
	// The machinery is untracked, so swapping a stub mid-test does not itself make the tree dirty and trip the
	// clean-tree precondition the test is not looking at.
	r.write(".gitignore", "/.home/\n/.stub-bin/\n/bin/\n/dist/\n/dist-cross/\n/make.log\n/goreleaser.log\n", 0o600)
	r.stubGo("go" + goLine)
	r.stubMake()
	r.stubGoreleaser(false)
	// The linter step 4's `make push` runs (work item 423): the script only holds that it is there.
	r.write("bin/golangci-lint", "#!/bin/sh\nexit 0\n", 0o700)
	// The CI check of work item 399 asks `gh`: a stand-in that says the run is green, so that no test here
	// asks GitHub (release_prep_ci_test.go has the cases that give it other answers).
	r.stubGh(ciGreen)

	r.git("init", "-q", "-b", "master")
	r.git("add", "-A")
	r.git("commit", "-qm", "fixture")
	return r
}

func (r *repo) mkdir(abs string) {
	r.t.Helper()
	if err := os.MkdirAll(abs, 0o700); err != nil {
		r.t.Fatalf("mkdir %s: %v", abs, err)
	}
}

func (r *repo) write(rel, body string, mode os.FileMode) {
	r.t.Helper()
	r.writeAbs(filepath.Join(r.root, rel), body, mode)
}

func (r *repo) writeAbs(p, body string, mode os.FileMode) {
	r.t.Helper()
	r.mkdir(filepath.Dir(p))
	if mode&0o100 != 0 {
		// The go, make and goreleaser stubs the script under test execs:
		// always 0700, written under syscall.ForkLock
		// (testutil.WriteExecutable has the mechanism and the numbers).
		testutil.WriteExecutable(r.t, p, []byte(body))
		return
	}
	//nolint:gosec // G306: the mode is this test's own choice for a data file (0600 or 0644) and every path is
	// joined onto this test's t.TempDir().
	if err := os.WriteFile(p, []byte(body), mode); err != nil {
		r.t.Fatalf("writing %s: %v", p, err)
	}
}

func (r *repo) read(rel string) string {
	r.t.Helper()
	body, err := os.ReadFile(filepath.Join(r.root, rel))
	if err != nil {
		r.t.Fatalf("reading %s: %v", rel, err)
	}
	return string(body)
}

func (r *repo) remove(rel string) {
	r.t.Helper()
	if err := os.Remove(filepath.Join(r.root, rel)); err != nil {
		r.t.Fatalf("removing %s: %v", rel, err)
	}
}

func (r *repo) exists(rel string) bool {
	_, err := os.Stat(filepath.Join(r.root, rel))
	return err == nil
}

func (r *repo) git(args ...string) {
	r.t.Helper()
	//nolint:gosec // G204: git with a fixed argument list inside this test's own temp directory
	cmd := exec.CommandContext(r.t.Context(), "git", args...)
	cmd.Dir = r.root
	cmd.Env = r.env()
	if out, err := cmd.CombinedOutput(); err != nil {
		r.t.Fatalf("git %v: %v\n%s", args, err, out)
	}
}

func (r *repo) gitOut(args ...string) string {
	r.t.Helper()
	//nolint:gosec // G204: git with a fixed argument list inside this test's own temp directory
	cmd := exec.CommandContext(r.t.Context(), "git", args...)
	cmd.Dir = r.root
	cmd.Env = r.env()
	out, err := cmd.Output()
	if err != nil {
		r.t.Fatalf("git %v: %v", args, err)
	}
	return strings.TrimSpace(string(out))
}

// env is baseEnv plus the committer identity (baseEnv sets only the author, and these fixtures commit), the stub
// PATH in front of the real one, and no inherited GOTOOLCHAIN.
func (r *repo) env(extra ...string) []string {
	r.t.Helper()
	e := baseEnv(r.t, r.home,
		"GIT_COMMITTER_NAME=ci-test",
		"GIT_COMMITTER_EMAIL=ci-test@example.invalid",
	)
	for i, kv := range e {
		if strings.HasPrefix(kv, "PATH=") {
			e[i] = "PATH=" + r.stubBin + string(os.PathListSeparator) + os.Getenv("PATH")
		}
	}
	return append(e, extra...)
}

// stubGo answers `go env GOVERSION` with reports, whatever GOTOOLCHAIN says. Passing the fixture's own
// go<line> makes the toolchain precondition pass; passing anything else makes it fail without a download.
func (r *repo) stubGo(reports string) {
	r.t.Helper()
	r.writeAbs(filepath.Join(r.stubBin, "go"), "#!/bin/sh\nprintf '%s\\n' "+shellQuote(reports)+"\n", 0o700)
}

// stubMake stands in for `make cross version=<v>` (writing the four-line dist-cross/checksums.txt the script
// then compares) and for `make push`, recording every invocation in make.log so a test can prove that step 4
// was NOT reached.
func (r *repo) stubMake() {
	r.t.Helper()
	body := `#!/bin/sh
printf 'make %s\n' "$*" >> make.log
if [ "${1:-}" = cross ]; then
  v=${2#version=}
  mkdir -p dist-cross
  {
    printf '%s  brigade_%s_darwin_amd64\n' ` + hashes[0] + ` "$v"
    printf '%s  brigade_%s_darwin_arm64\n' ` + hashes[1] + ` "$v"
    printf '%s  brigade_%s_linux_amd64\n' ` + hashes[2] + ` "$v"
    printf '%s  brigade_%s_linux_arm64\n' ` + hashes[3] + ` "$v"
  } > dist-cross/checksums.txt
fi
`
	r.writeAbs(filepath.Join(r.stubBin, "make"), body, 0o700)
}

// stubGoreleaser records the arguments and the two environment variables the script must set, then produces
// dist/checksums.txt -- equal to make cross's, or (mismatch) with one hash column changed, which is exactly the
// Makefile/.goreleaser.yaml drift step 3 exists to catch.
func (r *repo) stubGoreleaser(mismatch bool) {
	r.t.Helper()
	transform := "cat dist-cross/checksums.txt > dist/checksums.txt"
	if mismatch {
		transform = "sed 's/^" + hashes[0][:8] + "/deadbeef/' dist-cross/checksums.txt > dist/checksums.txt"
	}
	body := `#!/bin/sh
{
  printf 'args: %s\n' "$*"
  printf 'GORELEASER_CURRENT_TAG=%s\n' "${GORELEASER_CURRENT_TAG:-}"
  printf 'GOTOOLCHAIN=%s\n' "${GOTOOLCHAIN:-}"
} > goreleaser.log
mkdir -p dist
` + transform + `
`
	r.write("bin/goreleaser", body, 0o700)
}

func shellQuote(s string) string { return "'" + strings.ReplaceAll(s, "'", `'\''`) + "'" }

// museFiles adds the Muse Code package's pins and the marketplace catalog (card 115) to the fixture, committed.
// With them present the script requires the catalog and step 4 rewrites its digest with cmd/brigade-muse-digest,
// which needs no Muse (card 114).
func (r *repo) museFiles() {
	r.t.Helper()
	r.write("plugin/bin/brigade", "#!/bin/sh\nexit 0\n", 0o700)
	r.write("muse/brigade/.muse-plugin/plugin.json", "{\n  \"name\": \"brigade\",\n  \"version\": \"0.0.0\"\n}\n", 0o600)
	r.write("muse/brigade/bin/VERSION", "0.0.0\n", 0o600)
	r.write("muse/brigade/bin/brigade", "#!/bin/sh\nexit 0\n", 0o700)
	r.write("muse/brigade/bin/checksums.txt", "", 0o600)
	r.write("marketplace.json", catalogJSON("0.0.0", digestZero), 0o600)
	r.git("add", "-A")
	r.git("commit", "-qm", "the Muse package and its catalog")
}

// run executes scripts/release-prep.sh -- the real one, from the repository -- inside the fixture.
func (r *repo) run(extraEnv []string, args ...string) result {
	r.t.Helper()
	script := filepath.Join(testutil.RepoRoot(r.t), "scripts", "release-prep.sh")
	//nolint:gosec // G204: a fixed script path under the repository and this test's own fixture arguments
	cmd := exec.CommandContext(r.t.Context(), "sh", append([]string{script}, args...)...)
	cmd.Dir = r.root
	cmd.Env = r.env(extraEnv...)
	cmd.Stdin = strings.NewReader("")
	var out, errb strings.Builder
	cmd.Stdout = &out
	cmd.Stderr = &errb
	err := cmd.Run()
	res := result{stdout: out.String(), stderr: errb.String()}
	if err != nil {
		var ee *exec.ExitError
		if !errors.As(err, &ee) {
			r.t.Fatalf("running %s: %v", script, err)
		}
		res.code = ee.ExitCode()
	}
	return res
}

// ---------------------------------------------------------------------------------------------------------
// the refusals

func TestReleasePrepRefusals(t *testing.T) {
	t.Parallel()

	t.Run("a version with a leading v is refused", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		wantFail(t, r.run(nil, "v0.1.0"), "without the leading 'v'")
	})

	t.Run("a version that is not MAJOR.MINOR.PATCH is refused", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		wantFail(t, r.run(nil, "0.1"), "not a MAJOR.MINOR.PATCH version")
	})

	t.Run("a version carrying shell metacharacters is refused", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		wantFail(t, r.run(nil, "0.1.0; touch pwned"), "not a version token")
		if r.exists("pwned") {
			t.Fatal("the version argument reached a shell")
		}
	})

	t.Run("no version at all is refused", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		wantFail(t, r.run(nil), "usage: scripts/release-prep.sh")
	})

	t.Run("the pre-release sentinel 0.0.0 is refused", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		// `make release` with no version= does not reach the Makefile's `test -n "$(version)"` guard --
		// `version ?= $(plugin_version)` has already defaulted it to the pinned 0.0.0 -- and checksums-check.sh
		// requires plugin/bin/checksums.txt to be EMPTY at 0.0.0, so a released 0.0.0 reddens every later commit.
		wantFail(t, r.run(nil, "0.0.0"), "pre-release sentinel", "version=X.Y.Z")
	})

	t.Run("no work item is refused: nothing pins the commit's number", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		res := r.run(nil, "0.1.0")
		wantFail(t, res, "work_item=<n>", "the work item on the team's Brigade Board that the release belongs to", "card=<n> is still accepted")
		if strings.Contains(res.all(), "Trello") {
			t.Fatalf("the usage still sends the reader to Trello:\n%s", res.all())
		}
	})

	t.Run("a work item that is not a number is refused", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		wantFail(t, r.run([]string{"work_item=15; touch pwned"}, "0.1.0"), "work_item must be a work item's number")
		if r.exists("pwned") {
			t.Fatal("the work item reached a shell")
		}
	})

	// card=<n> is the name the number had until work item 265. It is still accepted with the same meaning, so it
	// meets the same refusal, in the words of today.
	t.Run("a card that is not a number is refused as a work item", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		res := r.run([]string{"card=15; touch pwned"}, "0.1.0")
		wantFail(t, res, "work_item must be a work item's number", "15; touch pwned")
		if strings.Contains(res.all(), "Trello") {
			t.Fatalf("the refusal still names Trello:\n%s", res.all())
		}
		if r.exists("pwned") {
			t.Fatal("the card reached a shell")
		}
	})

	t.Run("a work item and a card that disagree are refused before anything is written", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		res := r.run([]string{"DRY_RUN=1", "work_item=20", "card=15"}, "0.1.0")
		wantFail(t, res, "work_item='20' and card='15' disagree", "pass one of them")
		if got := r.read("plugin/bin/VERSION"); got != "0.0.0\n" {
			t.Fatalf("VERSION was bumped although the two numbers disagree: %q", got)
		}
	})

	t.Run("a dirty tree is refused", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		r.write("plugin/bin/VERSION", "0.0.0\nstray\n", 0o600)
		res := r.run([]string{"work_item=15"}, "0.1.0")
		wantFail(t, res, "tree not clean")
		if got := r.read("plugin/bin/VERSION"); got != "0.0.0\nstray\n" {
			t.Fatalf("a refused run still wrote VERSION: %q", got)
		}
	})

	t.Run("a staged change is refused too", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		r.write("staged.txt", "x\n", 0o600)
		r.git("add", "staged.txt")
		wantFail(t, r.run([]string{"work_item=15"}, "0.1.0"), "tree not clean")
	})

	t.Run("the wrong branch is refused", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		r.git("switch", "-q", "-c", "feature/x")
		wantFail(t, r.run([]string{"work_item=15"}, "0.1.0"), "release from master, not 'feature/x'")
	})

	t.Run("a branch argument that does not match is refused", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		wantFail(t, r.run([]string{"work_item=15"}, "0.1.0", "rehearsal/other"), "release from rehearsal/other, not 'master'")
	})

	// release.yml publishes only a tag whose commit is on master (work item 416), and a release tag cannot be
	// removed: on another branch the script goes no further than a dry run.
	t.Run("a real release from another branch is refused before anything is changed", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		r.git("switch", "-q", "-c", "rehearsal/real")
		wantFail(t, r.run([]string{"work_item=15"}, "0.1.0", "rehearsal/real"), "a release is tagged from master", "DRY_RUN=1")
		if got := r.read("plugin/bin/VERSION"); got != "0.0.0\n" {
			t.Fatalf("VERSION was bumped despite the refusal: %q", got)
		}
	})

	t.Run("an absent plugin manifest is refused before anything is written", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		r.git("rm", "-q", "plugin/.claude-plugin/plugin.json")
		r.git("commit", "-qm", "drop the manifest")
		res := r.run([]string{"work_item=15"}, "0.1.0")
		wantFail(t, res, "plugin/.claude-plugin/plugin.json does not exist", "P3-1")
		if got := r.read("plugin/bin/VERSION"); got != "0.0.0\n" {
			t.Fatalf("VERSION was bumped despite the refusal: %q", got)
		}
	})

	t.Run("an absent goreleaser binary is refused", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		r.remove("bin/goreleaser")
		wantFail(t, r.run([]string{"work_item=15"}, "0.1.0"), "make setup-goreleaser")
	})

	// Step 4's `make push` lints (work item 423): without the linter the run must stop here, with nothing
	// changed, and not at step 4 with the pins written.
	t.Run("an absent linter is refused before anything is changed", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		r.remove("bin/golangci-lint")
		wantFail(t, r.run([]string{"work_item=15"}, "0.1.0"), "make setup-lint")
		if got := r.read("plugin/bin/VERSION"); got != "0.0.0\n" {
			t.Fatalf("VERSION was bumped despite the refusal: %q", got)
		}
		if _, err := os.Stat(filepath.Join(r.root, "make.log")); err == nil {
			t.Fatalf("make ran despite the refusal:\n%s", r.read("make.log"))
		}
	})

	t.Run("a version with no changelog section is refused", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		r.write("CHANGELOG.md", "# Changelog\n\n## [Unreleased]\n\n## [0.0.9] — 2026-01-01\n", 0o600)
		r.git("commit", "-qam", "drop the section")
		wantFail(t, r.run([]string{"work_item=15"}, "0.1.0"), "CHANGELOG.md has no '## [0.1.0]' section")
		if r.exists("dist-cross/checksums.txt") {
			t.Fatal("the build ran although the changelog section is missing")
		}
	})

	t.Run("an Unreleased section left in the changelog is refused", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		r.write("CHANGELOG.md", "# Changelog\n\n## [Unreleased]\n\n- Forgotten.\n\n## [0.1.0] — 2026-01-01\n\n- The fixture.\n", 0o600)
		r.git("commit", "-qam", "an entry nobody moved")
		wantFail(t, r.run([]string{"work_item=15"}, "0.1.0"), "still has a '## [Unreleased]' section")
	})

	t.Run("a tree without the server is refused before anything is mutated", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		r.git("rm", "-q", "server/Cargo.lock")
		r.git("commit", "-qm", "drop the lock file")
		wantFail(t, r.run([]string{"work_item=15"}, "0.1.0"), "server/Cargo.lock does not exist", "under the same number")
		if got := r.read("plugin/bin/VERSION"); got != "0.0.0\n" {
			t.Fatalf("VERSION was bumped despite the refusal: %q", got)
		}
	})

	t.Run("a failing documentation gate is refused before anything is mutated", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		r.writeAbs(filepath.Join(r.stubBin, "make"), "#!/bin/sh\nprintf 'make %s\\n' \"$*\" >> make.log\n[ \"${1:-}\" = docs-check ] && exit 1\nexit 0\n", 0o700)
		wantFail(t, r.run([]string{"work_item=15"}, "0.1.0"), "the documentation gate failed")
		if strings.Contains(r.read("plugin/bin/VERSION"), "0.1.0") {
			t.Fatal("the pins were bumped although the documentation gate failed")
		}
	})

	t.Run("a Muse package with no catalog is refused before anything is mutated", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		r.museFiles()
		r.git("rm", "-q", "marketplace.json")
		r.git("commit", "-qm", "the catalog is gone")
		res := r.run([]string{"DRY_RUN=1", "work_item=15"}, "0.1.0")
		wantFail(t, res, "marketplace.json is missing")
		if got := r.read("plugin/bin/VERSION"); got != "0.0.0\n" {
			t.Fatalf("the pins were bumped although the catalog is missing: %q", got)
		}
		if r.exists("dist-cross/checksums.txt") {
			t.Fatal("the build ran although the catalog is missing")
		}
	})

	t.Run("a Muse package holding a file git does not track is refused before anything is mutated", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		r.museFiles()
		// Ignored, so the clean-tree precondition does not see it; Muse and the digest would.
		r.write(".gitignore", r.read(".gitignore")+".DS_Store\n", 0o600)
		r.git("commit", "-qam", "ignore Finder's files")
		r.write("muse/brigade/skills/join/.DS_Store", "junk\n", 0o600)
		res := r.run([]string{"DRY_RUN=1", "work_item=15"}, "0.1.0")
		wantFail(t, res, "muse/brigade/ holds files git does not track", "muse/brigade/skills/join/.DS_Store")
		if got := r.read("plugin/bin/VERSION"); got != "0.0.0\n" {
			t.Fatalf("the pins were bumped although the package holds an untracked file: %q", got)
		}
	})

	t.Run("a catalog that is not current is refused before anything is mutated", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		r.museFiles()
		// The stub `go` still answers the toolchain question, and fails the one command the precondition runs.
		r.writeAbs(filepath.Join(r.stubBin, "go"), "#!/bin/sh\nif [ \"$*\" = 'run ./cmd/brigade-muse-digest check' ]; then echo 'muse-digest: the catalog'\\''s digest is stale' >&2; exit 1; fi\nprintf '%s\\n' "+shellQuote("go"+goLine)+"\n", 0o700)
		res := r.run([]string{"DRY_RUN=1", "work_item=15"}, "0.1.0")
		wantFail(t, res, "marketplace.json is not what 'make muse-digest' writes for this tree", "the catalog's digest is stale")
		if got := r.read("plugin/bin/VERSION"); got != "0.0.0\n" {
			t.Fatalf("the pins were bumped although the catalog is stale: %q", got)
		}
		if r.exists("dist-cross/checksums.txt") {
			t.Fatal("the build ran although the catalog is stale")
		}
	})

	// The dry run stops before step 4, so what it proves of the catalog is the precondition (the stub `go` is
	// asked to check it), the announcement and that nothing was written; that step 4 itself runs
	// `brigade-muse-digest write` and nothing of Muse is pinned by muse_digest_test.go's wiring test.
	t.Run("the dry run checks the catalog first, announces its write and leaves it alone", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		r.museFiles()
		r.writeAbs(filepath.Join(r.stubBin, "go"), "#!/bin/sh\nprintf 'go %s\\n' \"$*\" >> \"$HOME/go.log\"\nprintf '%s\\n' "+shellQuote("go"+goLine)+"\n", 0o700)
		res := r.run([]string{"DRY_RUN=1", "work_item=15"}, "0.1.0")
		wantPass(t, res, "4. go run ./cmd/brigade-muse-digest write", "stopping before the commit")
		if got := r.read("muse/brigade/bin/VERSION"); got != "0.1.0\n" {
			t.Fatalf("the Muse package's pin was not bumped: %q", got)
		}
		if got := r.read("marketplace.json"); got != catalogJSON("0.0.0", digestZero) {
			t.Fatalf("the dry run rewrote the catalog:\n%s", got)
		}
		asked, err := os.ReadFile(filepath.Join(r.home, "go.log"))
		if err != nil {
			t.Fatalf("the stub go recorded nothing: %v", err)
		}
		if !strings.Contains(string(asked), "go run ./cmd/brigade-muse-digest check\n") {
			t.Fatalf("the precondition did not check the catalog:\n%s", asked)
		}
		if strings.Contains(string(asked), "brigade-muse-digest write") {
			t.Fatalf("the dry run wrote the catalog:\n%s", asked)
		}
	})

	t.Run("a toolchain that cannot be selected is refused", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		r.stubGo("go1.0.0") // whatever GOTOOLCHAIN asked for, the toolchain that answers is a different one
		wantFail(t, r.run([]string{"work_item=15"}, "0.1.0"), "cannot select toolchain go"+goLine, "go1.0.0")
	})

	t.Run("running outside the repository root is refused", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		sub := filepath.Join(r.root, "sub")
		r.mkdir(sub)
		script := filepath.Join(testutil.RepoRoot(t), "scripts", "release-prep.sh")
		//nolint:gosec // G204: a fixed script path and a literal argument
		cmd := exec.CommandContext(t.Context(), "sh", script, "0.1.0")
		cmd.Dir = sub
		cmd.Env = r.env("work_item=15")
		out, err := cmd.CombinedOutput()
		if err == nil {
			t.Fatalf("exit 0, want non-zero\n%s", out)
		}
		if !strings.Contains(string(out), "run this from the repository root") {
			t.Fatalf("output does not name the repository root:\n%s", out)
		}
	})

	t.Run("a manifest whose version does not start its own line is refused", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		// release.yml and checksums-check.sh read the manifest with the same anchored sed (execution-log
		// correction 4): a single-line manifest reads as "declares no version", so the bump must not pass.
		r.write("plugin/.claude-plugin/plugin.json", `{"name": "brigade", "version": "0.0.0"}`+"\n", 0o600)
		r.git("commit", "-qam", "single-line manifest")
		wantFail(t, r.run([]string{"DRY_RUN=1", "work_item=15"}, "0.1.0"), "the bump did not take", "must start its own line")
		// The manifest is bumped and verified BEFORE VERSION is written, so the refusal must not strand a
		// bumped VERSION beside a stale manifest -- git must see the tree exactly as the run found it.
		if got := r.read("plugin/bin/VERSION"); got != "0.0.0\n" {
			t.Fatalf("the refused bump still wrote VERSION: %q", got)
		}
		if got := r.gitOut("status", "--porcelain"); got != "" {
			t.Fatalf("the refused bump left the tree dirty:\n%s", got)
		}
	})

	t.Run("an untracked file is refused too", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		// `git diff`/`git diff --cached` do not see untracked files, but step 4's `make push` runs
		// `git add --verbose :/ .`, which would sweep this into the release commit the tag points at.
		r.write("scratch-note.txt", "not reviewed\n", 0o600)
		res := r.run([]string{"DRY_RUN=1", "work_item=15"}, "0.1.0")
		wantFail(t, res, "tree not clean", "scratch-note.txt")
		if got := r.read("plugin/bin/VERSION"); got != "0.0.0\n" {
			t.Fatalf("a refused run still wrote VERSION: %q", got)
		}
	})

	t.Run("a misspelt DRY_RUN is a dry run, not a real release", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		// DRY_RUN is a switch: `DRY_RUN=true` must fail SAFE. If it fell through to the real path the script
		// would cp the checksums, run `make push` and `git tag -a`/`git push origin` for real.
		res := r.run([]string{"DRY_RUN=true", "work_item=15"}, "0.1.0")
		wantPass(t, res, "stopping before the commit")
		if strings.Contains(r.read("make.log"), "push") {
			t.Fatalf("DRY_RUN=true ran make push:\n%s", r.read("make.log"))
		}
		if got := r.read("plugin/bin/checksums.txt"); got != "" {
			t.Fatalf("DRY_RUN=true copied the checksums into the commit-bound file: %q", got)
		}
		if got := r.gitOut("tag", "--list"); got != "" {
			t.Fatalf("DRY_RUN=true created a tag: %q", got)
		}
		if got := r.gitOut("rev-list", "--count", "HEAD"); got != "1" {
			t.Fatalf("DRY_RUN=true created a commit: HEAD is %s commits deep, want 1", got)
		}
	})

	t.Run("goreleaser disagreeing with make cross fails before the commit", func(t *testing.T) {
		t.Parallel()
		r := newRepo(t)
		r.stubGoreleaser(true)
		res := r.run([]string{"DRY_RUN=1", "work_item=15"}, "0.1.0")
		wantFail(t, res, "drifted apart")
		if strings.Contains(r.read("make.log"), "push") {
			t.Fatalf("make push ran after the drift was detected:\n%s", r.read("make.log"))
		}
	})
}

// ---------------------------------------------------------------------------------------------------------
// the dry run

func TestReleasePrepDryRun(t *testing.T) {
	t.Parallel()

	r := newRepo(t)
	r.git("switch", "-q", "-c", "rehearsal/test")
	res := r.run([]string{"DRY_RUN=1", "work_item=20"}, "0.1.0", "rehearsal/test") // work item 20, not a pinned one
	wantPass(t, res,
		"preparing v0.1.0 on rehearsal/test with GOTOOLCHAIN=go"+goLine,
		"1. pinned plugin/bin/VERSION",
		"2. built dist-cross/",
		"3. goreleaser reproduces",
		"stopping before the commit",
	)

	// step 1 really happened
	if got := r.read("plugin/bin/VERSION"); got != "0.1.0\n" {
		t.Fatalf("VERSION = %q, want \"0.1.0\\n\"", got)
	}
	if got := r.read("plugin/.claude-plugin/plugin.json"); !strings.Contains(got, `"version": "0.1.0"`) {
		t.Fatalf("the manifest was not bumped:\n%s", got)
	}

	// ... and to the server's three files, where nothing but our own crates' versions changed
	if got := r.read("server/VERSION"); got != "0.1.0\n" {
		t.Fatalf("server/VERSION = %q, want \"0.1.0\\n\"", got)
	}
	if got := r.read("server/Cargo.toml"); !strings.Contains(got, "[workspace.package]\nversion = \"0.1.0\"\nrust-version = \"1.89\"") || !strings.Contains(got, `serde = { version = "1" }`) {
		t.Fatalf("server/Cargo.toml:\n%s", got)
	}
	if got := r.read("server/Cargo.lock"); got != serverLock("0.1.0") {
		t.Fatalf("server/Cargo.lock:\n%s", got)
	}

	// steps 2 and 3 were handed the contract they must be handed
	if got := r.read("make.log"); !strings.Contains(got, "make cross version=0.1.0") {
		t.Fatalf("make.log does not record the cross build:\n%s", got)
	}
	grl := r.read("goreleaser.log")
	for _, want := range []string{
		"args: release --clean --skip=publish,validate,announce",
		"GORELEASER_CURRENT_TAG=v0.1.0",
		"GOTOOLCHAIN=go" + goLine,
	} {
		if !strings.Contains(grl, want) {
			t.Fatalf("goreleaser.log does not contain %q:\n%s", want, grl)
		}
	}

	// steps 4 and 5 were PRINTED, not run
	for _, want := range []string{
		`4. cp dist/checksums.txt plugin/bin/checksums.txt`,
		`4. make push message="20: Release 0.1.0"`, // the work item passed in, not a pinned one
		`5. git tag -a v0.1.0 -m v0.1.0 && git push origin v0.1.0`,
	} {
		if !strings.Contains(res.all(), want) {
			t.Fatalf("the dry run did not announce %q:\n%s", want, res.all())
		}
	}
	if strings.Contains(r.read("make.log"), "push") {
		t.Fatalf("DRY_RUN=1 ran make push:\n%s", r.read("make.log"))
	}
	if got := r.read("plugin/bin/checksums.txt"); got != "" {
		t.Fatalf("DRY_RUN=1 copied the checksums into the commit-bound file: %q", got)
	}
	if got := r.gitOut("rev-list", "--count", "HEAD"); got != "1" {
		t.Fatalf("DRY_RUN=1 created a commit: HEAD is %s commits deep, want 1", got)
	}
	if got := r.gitOut("tag", "--list"); got != "" {
		t.Fatalf("DRY_RUN=1 created a tag: %q", got)
	}
}

// ---------------------------------------------------------------------------------------------------------
// the number's two names

// TestReleasePrepTakesAWorkItemOrACard pins the alias of work item 265: the number of the release commit is
// work_item=<n>, and card=<n>, its name until then, still means the same, so no command a person or a script
// typed before stops working. Each case runs the dry run to its end and reads the commit it announces.
func TestReleasePrepTakesAWorkItemOrACard(t *testing.T) {
	t.Parallel()

	for _, c := range []struct {
		name string
		env  []string
	}{
		{"work_item alone", []string{"work_item=20"}},
		{"card alone, the earlier name", []string{"card=20"}},
		{"both, saying the same number", []string{"work_item=20", "card=20"}},
		{"work_item with an empty card, as make release work_item=<n> passes them", []string{"work_item=20", "card="}},
		{"card with an empty work_item, as make release card=<n> passes them", []string{"work_item=", "card=20"}},
	} {
		t.Run(c.name, func(t *testing.T) {
			t.Parallel()
			r := newRepo(t)
			res := r.run(append([]string{"DRY_RUN=1"}, c.env...), "0.1.0")
			wantPass(t, res, `4. make push message="20: Release 0.1.0"`, "stopping before the commit")
		})
	}
}

// TestMakeReleasePassesBothNamesOfTheNumber holds the `release` target's side of the same alias by running it:
// it refuses when neither name is given, and it hands the script both names, each quoted, so that a value make
// was given reaches the script's own check whole and never the shell. Only the refusal runs for real; the recipe
// that would call the script is read from `make -n`.
func TestMakeReleasePassesBothNamesOfTheNumber(t *testing.T) {
	t.Parallel()
	root := testutil.RepoRoot(t)
	run := func(args ...string) (string, error) {
		//nolint:gosec // G204: make on the repository's own Makefile with this test's literal arguments
		cmd := exec.CommandContext(t.Context(), "make", append([]string{"-C", root}, args...)...)
		// make takes a variable from the environment too, and an outer `make test` exports its flags: neither
		// may reach this one.
		cmd.Env = []string{"PATH=" + os.Getenv("PATH"), "HOME=" + os.Getenv("HOME")}
		out, err := cmd.CombinedOutput()
		return string(out), err
	}
	out, err := run("release", "version=9.9.9")
	if err == nil || !strings.Contains(out, "usage: make release version=X.Y.Z work_item=<n> [branch=<name>]") {
		t.Fatalf("make release with neither work_item nor card: err %v, want the usage and a failure\n%s", err, out)
	}
	for _, c := range []struct{ name, arg, want string }{
		{"work_item", "work_item=20", "work_item='20' card='' scripts/release-prep.sh 9.9.9"},
		{"card", "card=20", "work_item='' card='20' scripts/release-prep.sh 9.9.9"},
		{"a value the shell would split", "work_item=20; touch pwned", "work_item='20; touch pwned' card='' scripts/release-prep.sh 9.9.9"},
	} {
		out, err := run("-n", "release", "version=9.9.9", c.arg)
		if err != nil || !strings.Contains(out, c.want) {
			t.Errorf("%s: make -n release %s: err %v, want the recipe %q in\n%s", c.name, c.arg, err, c.want, out)
		}
	}
}
