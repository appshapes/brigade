//go:build !windows

// scripts/release-stored.sh, the step of a cut that keeps the directory which the released server leaves (work items
// 385 and 746). The script runs for real in the release fixture (release_prep_test.go), with a `gh` that hands out the
// release's files and a `cargo` that writes a directory in the released server's place: what a real one writes is held
// by the server's own tests, crates/brigade-server/tests/stored.rs.
package ci_test

import (
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"os/exec"
	"path/filepath"
	"runtime"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/testutil"
)

const (
	storedServer = "#!/bin/sh\necho the released server\n"
	storedAt     = "server/testdata/stored/0.1.0"
	storedReadme = "server/testdata/stored/README.md"
	storedKinds  = "server/crates/brigade-core/tests/stored.rs"
	storedOwner  = "- **Project Owner:** nothing.\n"
)

// storedFixture is a released and published 0.1.0, whose changelog has the line for the Project Owner that is given.
// The log that its server writes has the kinds of record `team.created` and `team.set`.
func storedFixture(t *testing.T, owner string) (r *repo, origin string) {
	t.Helper()
	machines := map[string]string{"darwin/arm64": "darwin_arm64", "linux/amd64": "linux_amd64", "linux/arm64": "linux_arm64"}
	machine, ok := machines[runtime.GOOS+"/"+runtime.GOARCH]
	if !ok {
		t.Skip("no release has a server for this machine")
	}
	r = newRepo(t)
	r.write("CHANGELOG.md", "# Changelog\n\n## [0.1.0] - 2026-01-01\n\n**Who must act**\n\n- **Team Member:** nothing.\n"+owner+"\n### Added\n\n- The server did not change its mind.\n", 0o600)
	r.write(storedReadme, "# What released servers left\n\n- `0.0.9`: an older one.\n", 0o600)
	r.write(storedKinds, "const HELD_BY_NO_RELEASE: [&str; 1] = [\"team.move_recorded\"];\nconst OTHER: &str = \"team.other\";\n", 0o600)
	r.write("server/crates/brigade-core/src/record.rs", "rename = \"team.set\"\n", 0o600)
	r.git("add", "-A")
	r.git("commit", "-qm", "the server")
	origin = r.withOrigin()
	r.stubMakeThatPushes()
	r.released()
	sum := sha256.Sum256([]byte(storedServer))
	r.write(".home/server", storedServer, 0o600)
	r.write(".home/checksums.txt", hex.EncodeToString(sum[:])+"  brigade-server_0.1.0_"+machine+"\n", 0o600)
	r.writeAbs(filepath.Join(r.stubBin, "gh"), `#!/bin/sh
[ "$1 $2 $3 $4 $6 $8" = "release download v0.1.0 --pattern --pattern --dir" ] || exit 9
cp "$HOME/server" "$9/$5" && cp "$HOME/checksums.txt" "$9/$7"
`, 0o700)
	r.writeAbs(filepath.Join(r.stubBin, "cargo"), `#!/bin/sh
printf '%s\n' "$*" >> "$HOME/cargo.log"
case "$*" in
  *write_the_directory*)
    [ "$("$BRIGADE_RELEASED_SERVER")" = "the released server" ] || exit 1
    [ ! -f "$HOME/no-directory" ] || exit 1
    mkdir -p "$BRIGADE_STORED_OUT/data/snapshots" "$BRIGADE_STORED_OUT/feed-data/feed"
    printf '%s\n' '{"kind":"team.created"}' '{"kind":"team.set"}' > "$BRIGADE_STORED_OUT/entries.jsonl"
    printf '%s\n' '{"format":5,"position":10}' > "$BRIGADE_STORED_OUT/data/snapshots/snapshot-10.json"
    printf '%s\n' '{"format":5,"position":20416}' > "$BRIGADE_STORED_OUT/feed-end.json"
    touch "$BRIGADE_STORED_OUT/feed-data/feed/9.idx" "$BRIGADE_STORED_OUT/feed-data/feed/10.idx" ;;
  *) [ ! -f "$HOME/unread" ] ;;
esac
`, 0o700)
	return r, origin
}

func (r *repo) runStored(args ...string) result {
	r.t.Helper()
	script := filepath.Join(testutil.RepoRoot(r.t), "scripts", "release-stored.sh")
	//nolint:gosec // G204: a fixed script path under the repository and this test's own fixture arguments
	cmd := exec.CommandContext(r.t.Context(), "sh", append([]string{script}, args...)...)
	cmd.Dir = r.root
	cmd.Env = r.env("work_item=20")
	var out, errb strings.Builder
	cmd.Stdout, cmd.Stderr = &out, &errb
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

// wantNothingPushed holds that origin is still at the release commit.
func wantNothingPushed(t *testing.T, origin string) {
	t.Helper()
	if _, message := originHead(t, origin); message != "20: Release 0.1.0" {
		t.Fatalf("something was pushed: %q", message)
	}
}

func TestReleaseStoredKeepsTheDirectoryOfTheReleasedServer(t *testing.T) {
	t.Parallel()
	r, origin := storedFixture(t, storedOwner)
	if res := r.runStored("0.1.0"); res.code != 0 {
		t.Fatalf("exit %d\n%s%s", res.code, res.stdout, res.stderr)
	}
	if _, message := originHead(t, origin); message != "20: Keep the directory that the released server 0.1.0 leaves" {
		t.Fatalf("origin's head is %q", message)
	}
	if got := originFile(t, origin, storedAt+"/entries.jsonl"); !strings.Contains(got, "team.set") {
		t.Fatalf("the directory is not on origin: %q", got)
	}
	readme := originFile(t, origin, storedReadme)
	for _, want := range []string{"- `0.0.9`: an older one.\n- `0.1.0`: written on ", "of the release `v0.1.0`", "2 entries and 1 snapshots of format 5", "recordings 9 to 10,", "position 20416"} {
		if !strings.Contains(readme, want) {
			t.Fatalf("the README does not say %q:\n%s", want, readme)
		}
	}
	// Again: it is there.
	if res := r.runStored("0.1.0"); res.code != 0 || !strings.Contains(res.stdout, "nothing to do") {
		t.Fatalf("exit %d\n%s%s", res.code, res.stdout, res.stderr)
	}
}

func TestReleaseStoredDoesNothingWhereThereIsNoNewServer(t *testing.T) {
	t.Parallel()
	r, origin := storedFixture(t, "- **Project Owner:** nothing; the server\n  did not change, so no update is needed.\n")
	res := r.runStored("0.1.0")
	if res.code != 0 || !strings.Contains(res.stdout, "leaves no directory of its own") {
		t.Fatalf("exit %d\n%s%s", res.code, res.stdout, res.stderr)
	}
	if res := r.runStored("0.2.0-rc.1"); res.code != 0 || !strings.Contains(res.stdout, "pre-release") {
		t.Fatalf("exit %d\n%s%s", res.code, res.stdout, res.stderr)
	}
	wantNothingPushed(t, origin)
	if r.exists(".home/cargo.log") {
		t.Fatal("something was written all the same")
	}
}

func TestReleaseStoredStopsAndKeepsNothingThatIsNotWhole(t *testing.T) {
	t.Parallel()
	for name, c := range map[string]struct {
		spoil func(*repo)
		want  string
	}{
		"another file than the release's": {func(r *repo) { r.write(".home/server", "#!/bin/sh\necho another\n", 0o600) }, "is not the file of the release"},
		"no directory":                    {func(r *repo) { r.write(".home/no-directory", "", 0o600) }, "did not write its directory"},
		"another change in the tree":      {func(r *repo) { r.write("stray.txt", "x\n", 0o600) }, "the tree has other changes"},
		"no such tag":                     {func(r *repo) { r.git("push", "-q", "origin", ":v0.1.0"); r.git("tag", "-d", "v0.1.0") }, "there is no tag v0.1.0"},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			r, origin := storedFixture(t, storedOwner)
			c.spoil(r)
			wantFail(t, r.runStored("0.1.0"), c.want)
			wantNothingPushed(t, origin)
			if r.exists(storedAt) || strings.Contains(r.read(storedReadme), "`0.1.0`") {
				t.Fatal("something of a directory was left")
			}
		})
	}
}

// A kind of record that is new in the release has to be in the log that is kept, and off the list of those no release
// holds. Neither is a script's to write, and each time it goes on from where it stopped.
func TestReleaseStoredHoldsTheNewKindsOfRecord(t *testing.T) {
	t.Parallel()
	list := func(kinds string) string {
		return "const HELD_BY_NO_RELEASE: [&str; 2] = [\n    \"team.move_recorded\",\n    " + kinds + "\n];\n"
	}
	r, origin := storedFixture(t, storedOwner)
	r.write(storedKinds, list(`"team.set",`), 0o600)
	wantFail(t, r.runStored("0.1.0"), "holds `team.set`, the first that does: take it off HELD_BY_NO_RELEASE")
	wantNothingPushed(t, origin)

	// Taken off, and a test that reads the directories is red: still nothing is pushed.
	r.write(storedKinds, list(""), 0o600)
	r.write(".home/unread", "", 0o600)
	wantFail(t, r.runStored("0.1.0"), "a test that reads the kept directories fails")
	wantNothingPushed(t, origin)
	r.remove(".home/unread")
	if res := r.runStored("0.1.0"); res.code != 0 || !strings.Contains(res.stdout, "it goes on from there") {
		t.Fatalf("exit %d\n%s%s", res.code, res.stdout, res.stderr)
	}
	if got := strings.Count(originFile(t, origin, storedReadme), "- `0.1.0`"); got != 1 {
		t.Fatalf("the README names it %d times", got)
	}
}

// A run that was stopped in the middle of the copy leaves a directory with no line, which is no whole one.
func TestReleaseStoredTakesNoDirectoryThatAStopLeft(t *testing.T) {
	t.Parallel()
	r, origin := storedFixture(t, storedOwner)
	r.write(storedAt+"/entries.jsonl", "{\"kind\":\"team.set\"}\n", 0o600)
	wantFail(t, r.runStored("0.1.0"), "without its line")
	r.remove(storedAt + "/entries.jsonl")
	r.remove(storedAt)
	r.write(storedReadme, r.read(storedReadme)+"- `0.1.0`: a line alone.\n", 0o600)
	wantFail(t, r.runStored("0.1.0"), "has a line for 0.1.0")
	wantNothingPushed(t, origin)
}

func TestReleaseStoredStopsWhenTheScenarioMakesNoneOfANewKind(t *testing.T) {
	t.Parallel()
	r, _ := storedFixture(t, storedOwner)
	// One that the release brought, and one that came after it, which is the next release's.
	r.write("server/crates/brigade-core/src/record.rs", "rename = \"team.set\"\nrename = \"team.later\"\n", 0o600)
	r.write(storedKinds, "const HELD_BY_NO_RELEASE: [&str; 1] = [\"team.later\"];\n", 0o600)
	r.git("add", "-A")
	r.git("commit", "-qm", "later")
	r.git("push", "-q", "origin", "master")
	if res := r.runStored("0.1.0"); res.code != 0 {
		t.Fatalf("exit %d\n%s%s", res.code, res.stdout, res.stderr)
	}

	r, origin := storedFixture(t, storedOwner)
	r.write(storedKinds, "const HELD_BY_NO_RELEASE: [&str; 1] = [\"team.set\"];\n", 0o600)
	cargo := r.read(".stub-bin/cargo")
	r.writeAbs(filepath.Join(r.stubBin, "cargo"), strings.Replace(cargo, `'{"kind":"team.set"}'`, "", 1), 0o700)
	wantFail(t, r.runStored("0.1.0"), "brought the record `team.set`, and nothing in the scenario makes one")
	wantNothingPushed(t, origin)
}
