//go:build !windows

// One release for the plugin, the server and its app (work item 740, ADR 0110): what is built before the tag, what the
// changelog has to say of a side that did not change, that the tree names one version, that the files are all there,
// and that nothing is published before the last job of release.yml.
package ci_test

import (
	"crypto/sha256"
	"fmt"
	"os"
	"path/filepath"
	"regexp"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/testutil"
)

const (
	buildURL     = "https://github.test/runs/"
	buildRunning = "11 in_progress - " + buildURL + "11"
	buildGreen   = "11 completed success " + buildURL + "11"
	buildRed     = "11 completed failure " + buildURL + "11"
	buildRedOnce = "8 completed failure " + buildURL + "8"
)

func TestReleaseBuildCheck(t *testing.T) {
	t.Parallel()
	sha := strings.Repeat("a", 40)
	for _, c := range []struct {
		name    string
		builds  []string
		code    int
		started bool
		prints  []string
	}{
		{"built already", []string{buildGreen}, 0, false, []string{"was built already: success (run 11, "}},
		{"started and waited for", []string{"-", "-", buildRunning, buildGreen}, 0, true, []string{"nothing is published", "run 11 is in_progress; waiting for it to end", ": success (run 11, "}},
		{"one that is going is waited for and not started again", []string{buildRunning, buildRunning, buildGreen}, 0, false, []string{": success (run 11, "}},
		{"one that ended red is built again", []string{buildRedOnce, buildRedOnce, buildRunning, buildGreen}, 0, true, []string{": success (run 11, "}},
		{"red", []string{"-", buildRed}, 1, true, []string{": failure (run 11, ", "cannot be built from " + sha}},
		{"red and red again", []string{buildRedOnce, buildRed}, 1, true, []string{": failure (run 11, "}},
		{"it does not end", []string{"-", buildRunning}, 1, true, []string{"has not ended after 2s"}},
		{"it never shows", []string{"-"}, 1, true, []string{"has not ended after 2s"}},
		{"GitHub does not answer", []string{"!fail"}, 1, false, []string{"not tagging blind"}},
		{"GitHub does not answer once", []string{"-", "!fail", buildGreen}, 0, true, []string{": success (run 11, "}},
	} {
		t.Run(c.name, func(t *testing.T) {
			t.Parallel()
			g := newGhStub(t)
			if err := os.WriteFile(filepath.Join(g.dir, "builds"), []byte(strings.Join(c.builds, "\n")+"\n"), 0o600); err != nil {
				t.Fatal(err)
			}
			res := g.run(filepath.Join(testutil.RepoRoot(t), "scripts", "release-build-check.sh"), []string{"RELEASE_BUILD_POLL_SECONDS=1", "RELEASE_BUILD_WAIT_SECONDS=2"}, sha)
			if res.code != c.code {
				t.Errorf("exit %d, want %d\n%s", res.code, c.code, res.all())
			}
			for _, want := range c.prints {
				if !strings.Contains(res.all(), want) {
					t.Errorf("the output does not carry %q\n%s", want, res.all())
				}
			}
			if got := strings.Count(g.log(), "gh workflow run release-build.yml --ref master -f commit="+sha); got != map[bool]int{true: 1}[c.started] {
				t.Errorf("the build was started %d times\n%s", got, g.log())
			}
			// A run started on another branch ran that branch's workflow file, and says nothing of what master's builds.
			if asked, onMaster := strings.Count(g.log(), "gh run list "), strings.Count(g.log(), "gh run list --workflow release-build.yml --branch master "); asked == 0 || asked != onMaster {
				t.Errorf("%d of %d listings are of the runs on master\n%s", onMaster, asked, g.log())
			}
		})
	}
	g := newGhStub(t)
	for _, arg := range []string{"", "abc", strings.Repeat("a", 39) + ";"} {
		if res := g.run(filepath.Join(testutil.RepoRoot(t), "scripts", "release-build-check.sh"), nil, arg); res.code != 1 {
			t.Errorf("%q: exit %d, want 1\n%s", arg, res.code, res.all())
		}
	}
}

// What cannot be built is not tagged, and the same command goes on from the release commit once it can.
func TestReleasePrepTagsOnlyWhatWasBuilt(t *testing.T) {
	t.Parallel()
	r := newRepo(t)
	origin := r.withOrigin()
	r.stubMakeThatPushes()
	r.write(".home/builds", "-\n"+buildRed+"\n", 0o600)
	res := r.run(ciEnv, "0.1.0")
	release := r.gitOut("rev-parse", "HEAD")
	wantFail(t, res, "4b. read ci.yml's run on the release commit "+release, "release-build.yml on "+release+": failure", "v0.1.0 is NOT tagged, and its release commit "+release+" is pushed")
	if got := originTags(t, origin); got != "" {
		t.Fatalf("a tag reached origin for what cannot be built: %q", got)
	}
	r.write(".home/builds", buildRed+"\n12 completed success "+buildURL+"12\n", 0o600)
	wantPass(t, r.run(ciEnv, "0.1.0"), "4. nothing to commit", "4c. built everything v0.1.0 carries from "+release, "5. pushed v0.1.0")
	if got := originTags(t, origin); got != "v0.1.0" {
		t.Fatalf("origin's tags = %q, want v0.1.0", got)
	}
}

// ---------------------------------------------------------------------------------------------------------
// who must act

const (
	pluginSame = "- **Team Member:** nothing; the plugin did not\n  change, so no update is needed."
	serverSame = "- **Project Owner:** nothing; the server did not change, so no update is needed."
	pluginNew  = "- **Team Member:** nothing."
	serverNew  = "- **Project Owner:** update the server first."
)

// sidesRepo is the fixture as 0.1.0 released it, with a section for 0.2.0 in the given words.
func sidesRepo(t *testing.T, member, owner string) *repo {
	t.Helper()
	r := newRepo(t)
	r.write("server/crates/brigade-server/src/main.rs", "fn main() {}\n", 0o600)
	r.write("server/crates/brigade-server/tests/server.rs", "// a test\n", 0o600)
	r.write("plugin/bin/VERSION", "0.1.0\n", 0o600)
	var sums strings.Builder
	for i, at := range []string{"darwin_amd64", "darwin_arm64", "linux_amd64", "linux_arm64"} {
		sums.WriteString(hashes[i] + "  brigade_0.1.0_" + at + "\n")
	}
	r.write("plugin/bin/checksums.txt", sums.String(), 0o600)
	r.git("add", "-A")
	r.git("commit", "-qm", "0.1.0")
	r.git("tag", "v0.1.0")
	// It came out: scripts/release-pin.sh wrote its commit into the marketplace files.
	r.write(fixtureCodexMarket, "{\n  \"source\": {\n    \"sha\": \""+r.gitOut("rev-parse", "HEAD")+"\"\n  }\n}\n", 0o600)
	r.git("add", "-A")
	r.write("CHANGELOG.md", "# Changelog\n\n## [0.2.0] — 2026-02-02\n\n**Who must act**\n\n"+member+"\n- **Team Admin:** nothing.\n"+owner+
		"\n\n### Plugin\n\n- **Project Owner:** the server did not change: a line further down that is no opening.\n\n## [0.1.0] — 2026-01-01\n\n- The fixture.\n", 0o600)
	r.git("commit", "-qam", "the section")
	return r
}

func TestReleaseSides(t *testing.T) {
	t.Parallel()
	touch := func(path string) func(*repo) {
		return func(r *repo) {
			r.write(path, "changed\n", 0o600)
			r.git("add", "-A")
			r.git("commit", "-qm", "a change")
		}
	}
	// A number that was given to the tree and never came out: tagged with a failed workflow, stopped before its tag, or a
	// pre-release. The tree pins it, and the readers have the release before it.
	neverOut := func(number string, tagged bool, changed string) func(*repo) {
		return func(r *repo) {
			if changed != "" {
				r.write(changed, "changed\n", 0o600)
			}
			r.write("plugin/bin/VERSION", number+"\n", 0o600)
			r.write("plugin/bin/checksums.txt", strings.ReplaceAll(r.read("plugin/bin/checksums.txt"), "0.1.0", number), 0o600)
			r.write("server/VERSION", number+"\n", 0o600)
			r.write("server/Cargo.toml", strings.Replace(r.read("server/Cargo.toml"), `version = "0.0.0"`, `version = "`+number+`"`, 1), 0o600)
			r.write("server/Cargo.lock", serverLock(number), 0o600)
			r.git("add", "-A")
			r.git("commit", "-qm", number)
			if tagged {
				r.git("tag", "v"+number)
			}
		}
	}
	otherBytes := func(r *repo) { // the packages are the same, and the binary built from the source is not
		r.writeAbs(filepath.Join(r.stubBin, "make"), "#!/bin/sh\nmkdir -p dist-cross && echo other > dist-cross/checksums.txt\n", 0o700)
	}
	for _, c := range []struct {
		name          string
		member, owner string
		change        []func(*repo)
		want          string // what a refusal says; empty where the lines and the code agree
	}{
		{"neither changed, and both lines say so", pluginSame, serverSame, nil, ""},
		{"the plugin did not change, and its line is silent", pluginNew, serverSame, nil, "the plugin is as it was in 0.1.0, and the Team Member's line of 0.2.0 does not say so"},
		{"the server did not change, and its line is silent", pluginSame, serverNew, nil, "the server is as it was in 0.1.0, and the Project Owner's line of 0.2.0 does not say so"},
		{"both changed", pluginNew, serverNew, []func(*repo){touch("plugin/skills/x.md"), touch("server/crates/brigade-server/src/main.rs")}, ""},
		{"the binary changed and no package did", pluginNew, serverSame, []func(*repo){otherBytes}, ""},
		{"the binary changed, and the line says it did not", pluginSame, serverSame, []func(*repo){otherBytes}, "says that the plugin did not change, and it did since 0.1.0"},
		{"the server changed, and the line says it did not", pluginSame, serverSame, []func(*repo){touch("server/crates/brigade-server/src/main.rs")}, "says that the server did not change, and it did since 0.1.0"},
		{"the app changed", pluginSame, serverNew, []func(*repo){touch("server/app/built/app.js")}, ""},
		{"a crate was updated", pluginSame, serverNew, []func(*repo){touch("server/Cargo.lock")}, ""},
		{"a number that never came out changed the plugin", pluginNew, serverSame, []func(*repo){neverOut("0.1.1", true, "plugin/skills/x.md")}, ""},
		{"and no member has it, whatever the line says", pluginSame, serverSame, []func(*repo){neverOut("0.1.1", true, "plugin/skills/x.md")}, "says that the plugin did not change, and it did since 0.1.0"},
		{"one that was never tagged", pluginSame, serverSame, []func(*repo){neverOut("0.1.1", false, "plugin/skills/x.md")}, "says that the plugin did not change, and it did since 0.1.0"},
		{"a pre-release", pluginSame, serverSame, []func(*repo){neverOut("0.2.0-rc.1", true, "server/crates/brigade-server/src/main.rs")}, "says that the server did not change, and it did since 0.1.0"},
		{"a release that stopped after its commit, and a change after it", pluginSame, serverSame, []func(*repo){neverOut("0.2.0", false, ""), touch("server/app/built/app.js")}, "says that the server did not change, and it did since 0.1.0"},
		{"a number that never came out changed neither", pluginSame, serverSame, []func(*repo){neverOut("0.1.1", true, "")}, ""},
		{"a source folder that is called tests", pluginSame, serverSame, []func(*repo){touch("server/crates/brigade-server/src/tests/x.rs")}, "says that the server did not change, and it did since 0.1.0"},
		{"only the server's tests and pages changed", pluginSame, serverSame, []func(*repo){touch("server/crates/brigade-server/tests/server.rs"), touch("server/CHANGELOG.md"), touch("server/testdata/stored/x")}, ""},
	} {
		t.Run(c.name, func(t *testing.T) {
			t.Parallel()
			r := sidesRepo(t, c.member, c.owner)
			for _, change := range c.change {
				change(r)
			}
			res := runScriptAt(t, filepath.Join(testutil.RepoRoot(t), "scripts", "release-sides.sh"), r.root, r.env(), "0.2.0")
			if c.want == "" {
				wantPass(t, res, "release-sides: the plugin ", "release-sides: the server ")
			} else {
				wantFail(t, res, c.want)
			}
		})
	}
	t.Run("a section with no such line", func(t *testing.T) {
		t.Parallel()
		r := sidesRepo(t, "- **Somebody:** nothing.", serverSame)
		wantFail(t, runScriptAt(t, filepath.Join(testutil.RepoRoot(t), "scripts", "release-sides.sh"), r.root, r.env(), "0.2.0"), "has no line for the Team Member")
	})
}

// The release itself stops there, before anything is changed.
func TestReleasePrepHoldsWhoMustActToTheCode(t *testing.T) {
	t.Parallel()
	r := sidesRepo(t, pluginSame, serverNew)
	r.write("plugin/.claude-plugin/plugin.json", strings.Replace(manifest, "0.0.0", "0.1.0", 1), 0o600)
	r.git("commit", "-qam", "the manifest")
	r.git("tag", "-f", "v0.1.0")
	wantFail(t, r.run([]string{"DRY_RUN=1", "work_item=20"}, "0.2.0"), "does not say so", "nothing was changed")
	if got := r.read("plugin/bin/VERSION"); got != "0.1.0\n" {
		t.Fatalf("the pins were bumped: %q", got)
	}
}

// ---------------------------------------------------------------------------------------------------------
// one version, and every file

func versionTree(t *testing.T) string {
	t.Helper()
	root := t.TempDir()
	for name, text := range map[string]string{
		"plugin/.claude-plugin/plugin.json": "", "muse/brigade/.muse-plugin/plugin.json": "", "codex/brigade/.codex-plugin/plugin.json": "",
		"grok/brigade/.grok-plugin/plugin.json": "", "antigravity/brigade/plugin.json": "", "marketplace.json": "",
		"plugin/bin/VERSION": "1.2.3\n", "muse/brigade/bin/VERSION": "1.2.3\n", "codex/brigade/bin/VERSION": "1.2.3\n", "grok/brigade/bin/VERSION": "1.2.3\n",
		"antigravity/brigade/bin/VERSION": "1.2.3\n", "server/VERSION": "1.2.3\n",
		"server/Cargo.toml": "[workspace.package]\n# a word\nversion = \"1.2.3\"\n\n[workspace.dependencies]\nserde = \"1\"\n",
		"server/Cargo.lock": serverLock("1.2.3"),
		"CHANGELOG.md":      "# Changelog\n\n## [1.2.3] — 2026-01-01\n\n- The fixture.\n",
	} {
		if text == "" {
			text = strings.Replace(manifest, "0.0.0", "1.2.3", 1)
		}
		path := filepath.Join(root, name)
		if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(path, []byte(text), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	return root
}

func TestReleaseVersion(t *testing.T) {
	t.Parallel()
	script := filepath.Join(testutil.RepoRoot(t), "scripts", "ci", "release-version.sh")
	run := func(root string, args ...string) result {
		return runScriptAt(t, script, root, baseEnv(t, t.TempDir()), args...)
	}
	root := versionTree(t)
	wantPass(t, run(root), "say 1.2.3")
	wantPass(t, run(root, "v1.2.3"), "say 1.2.3")
	for _, tag := range []string{"v1.2.4", "server-v1.2.3", "1.2.3"} {
		wantFail(t, run(root, tag), "the tag is "+tag+" and plugin/bin/VERSION says 1.2.3")
	}
	for _, name := range []string{
		"plugin/.claude-plugin/plugin.json", "muse/brigade/.muse-plugin/plugin.json", "codex/brigade/.codex-plugin/plugin.json", "grok/brigade/.grok-plugin/plugin.json",
		"antigravity/brigade/plugin.json", "marketplace.json", "muse/brigade/bin/VERSION", "codex/brigade/bin/VERSION", "grok/brigade/bin/VERSION", "antigravity/brigade/bin/VERSION",
		"server/VERSION", "server/Cargo.toml", "server/Cargo.lock",
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			root := versionTree(t)
			body, err := os.ReadFile(filepath.Join(root, name)) //nolint:gosec // G304: under t.TempDir().
			if err != nil {
				t.Fatal(err)
			}
			//nolint:gosec // G703: under t.TempDir().
			if err := os.WriteFile(filepath.Join(root, name), []byte(strings.Replace(string(body), "1.2.3", "1.2.2", 1)), 0o600); err != nil {
				t.Fatal(err)
			}
			wantFail(t, run(root, "v1.2.3"), name+" says ", "nothing is released from it")
		})
	}
	for text, want := range map[string]string{"# Changelog\n\n## [1.2.2]\n": "has no '## [1.2.3]' section", "## [Unreleased]\n\n## [1.2.3]\n": "still has a '## [Unreleased]' section"} {
		if err := os.WriteFile(filepath.Join(root, "CHANGELOG.md"), []byte(text), 0o600); err != nil {
			t.Fatal(err)
		}
		wantFail(t, run(root), want)
	}
}

func TestReleaseFiles(t *testing.T) {
	t.Parallel()
	script := filepath.Join(testutil.RepoRoot(t), "scripts", "ci", "release-files.sh")
	plugin := []string{"brigade_1.2.3_darwin_amd64", "brigade_1.2.3_darwin_arm64", "brigade_1.2.3_linux_amd64", "brigade_1.2.3_linux_arm64", "brigade_1.2.3_windows_amd64.exe", "brigade_1.2.3_windows_arm64.exe"}
	server := []string{"brigade-server_1.2.3_darwin_arm64", "brigade-server_1.2.3_linux_amd64", "brigade-server_1.2.3_linux_arm64"}
	for _, c := range []struct {
		name  string
		spoil func(dir string) error
		want  string
	}{
		{"all nine", func(string) error { return nil }, ""},
		{"the server's half is not whole", func(dir string) error { return os.Remove(filepath.Join(dir, server[0])) }, "are not the nine of 1.2.3"},
		{"the plugin's half is not whole", func(dir string) error { return os.Remove(filepath.Join(dir, plugin[4])) }, "are not the nine of 1.2.3"},
		{"one too many", func(dir string) error {
			return os.WriteFile(filepath.Join(dir, "brigade-server_1.2.2_linux_amd64"), []byte("x"), 0o600)
		}, "are not the nine of 1.2.3"},
		{"an empty one", func(dir string) error { return os.WriteFile(filepath.Join(dir, server[1]), []byte(""), 0o600) }, server[1] + " is empty"},
		{"one that its committed checksum does not name", func(dir string) error { return os.WriteFile(filepath.Join(dir, plugin[0]), []byte("other"), 0o600) }, "is not the one its checksum names"},
	} {
		t.Run(c.name, func(t *testing.T) {
			t.Parallel()
			root := t.TempDir()
			dir := filepath.Join(root, "dist")
			if err := os.Mkdir(dir, 0o700); err != nil {
				t.Fatal(err)
			}
			var lines strings.Builder
			for _, name := range plugin {
				put(t, dir, name, name)
				fmt.Fprintf(&lines, "%x  %s\n", sha256.Sum256([]byte(name)), name)
			}
			for _, name := range server {
				put(t, dir, name, name)
			}
			pinned := lines.String()
			put(t, root, "pinned.txt", pinned)
			if err := c.spoil(dir); err != nil {
				t.Fatal(err)
			}
			res := runScriptAt(t, script, root, baseEnv(t, t.TempDir()), "1.2.3", "dist", "pinned.txt")
			if c.want != "" {
				wantFail(t, res, c.want)
				return
			}
			wantPass(t, res, "the nine files of 1.2.3")
			got, err := os.ReadFile(filepath.Join(dir, "checksums.txt")) //nolint:gosec // G304: under t.TempDir().
			if err != nil {
				t.Fatal(err)
			}
			if !strings.HasPrefix(string(got), pinned) || strings.Count(string(got), "\n") != 9 {
				t.Errorf("checksums.txt does not begin with the committed file's lines, or is not nine:\n%s", got)
			}
		})
	}
}

func put(t *testing.T, dir, name, text string) {
	t.Helper()
	if err := os.WriteFile(filepath.Join(dir, name), []byte(text), 0o600); err != nil {
		t.Fatal(err)
	}
}

// ---------------------------------------------------------------------------------------------------------
// nothing is published before all of it is built

var workflowJob = regexp.MustCompile(`(?m)^  ([a-z]+):\n`)

// jobsOf cuts a workflow into its jobs, comment lines left out.
func jobsOf(t *testing.T, file string) (head string, jobs map[string]string) {
	t.Helper()
	text, ok := readText(t, testutil.RepoRoot(t), ".github/workflows/"+file)
	if !ok {
		t.FailNow()
	}
	lines := []string{}
	for line := range strings.Lines(text) {
		if !strings.HasPrefix(strings.TrimSpace(line), "#") {
			lines = append(lines, line)
		}
	}
	head, body, found := strings.Cut(strings.Join(lines, ""), "\njobs:\n")
	if !found {
		t.Fatalf("%s has no jobs", file)
	}
	jobs = map[string]string{}
	starts := workflowJob.FindAllStringSubmatchIndex(body, -1)
	for i, at := range starts {
		end := len(body)
		if i+1 < len(starts) {
			end = starts[i+1][0]
		}
		jobs[body[at[2]:at[3]]] = body[at[0]:end]
	}
	return head, jobs
}

func TestNothingIsPublishedBeforeEverythingIsBuilt(t *testing.T) {
	t.Parallel()
	head, build := jobsOf(t, "release-build.yml")
	if !strings.Contains(head, "\npermissions:\n  contents: read\n") {
		t.Errorf("release-build.yml's token can do more than read:\n%s", head)
	}
	if got := len(build); got != 4 {
		t.Errorf("release-build.yml has %d jobs, want the plugin, linux, macos and the image", got)
	}
	for name, job := range build {
		for _, never := range []string{": write", "docker push", "docker login", "gh release", "secrets.", "continue-on-error"} {
			if strings.Contains(job, never) {
				t.Errorf("release-build.yml: the job %s carries %q, and it publishes nothing", name, never)
			}
		}
		if !strings.Contains(job, "ref: ${{ inputs.commit }}") && !strings.Contains(job, `ref: "${{ inputs.commit }}"`) {
			t.Errorf("release-build.yml: the job %s does not check out the commit it was asked for", name)
		}
	}

	head, release := jobsOf(t, "release.yml")
	if !strings.Contains(head, "\n    tags: [\"v*\"]\n") || strings.Contains(head, "server-v") || strings.Contains(head, "workflow_dispatch") {
		t.Errorf("release.yml listens to more than a v* tag, or to something else:\n%s", head)
	}
	if !strings.Contains(head, "\npermissions:\n  contents: read\n") || !strings.Contains(head, "cancel-in-progress: false") {
		t.Errorf("release.yml's own token can do more than read, or a second delivery cancels the first:\n%s", head)
	}
	if len(release) != 3 {
		t.Fatalf("release.yml has %d jobs, want guard, build and publish", len(release))
	}
	if !strings.Contains(release["build"], "needs: guard\n") || !strings.Contains(release["build"], "uses: ./.github/workflows/release-build.yml\n") {
		t.Errorf("release.yml's build does not wait for the guard, or does not build everything:\n%s", release["build"])
	}
	if !strings.Contains(release["publish"], "needs: [guard, build]\n") || strings.Contains(release["publish"], "always()") {
		t.Errorf("release.yml's publish does not wait for the whole build")
	}
	for name, job := range release {
		if name != "publish" && strings.Contains(job, ": write") {
			t.Errorf("release.yml: the job %s can write, and only publish may", name)
		}
		if !strings.Contains(job, "needs.guard.outputs.published != 'true'") && name != "guard" {
			t.Errorf("release.yml: the job %s runs again for a tag that is published", name)
		}
	}
	// The order that keeps what a stop in between leaves small.
	at := -1
	for _, step := range []string{"scripts/ci/release-files.sh", "gh release create", `imagetools create --tag "$IMAGE:$VERSION"`, "--draft=false", `imagetools create --tag "$IMAGE:latest"`, "gh workflow run release-notes.yml"} {
		next := strings.Index(release["publish"], step)
		if next <= at {
			t.Errorf("release.yml's publish: %q is missing or out of its place", step)
		}
		at = next
	}
}
