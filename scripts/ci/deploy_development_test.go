//go:build !windows

// The development server follows master (work item 737, ADR 0111): scripts/ci/deploy-development.sh, which the
// workflow deploy-development.yml runs, and server/development/brigade-follow, which the server's machine runs.
// Both are run for real, against stand-ins for the programs that reach GitHub, the registry and systemd.
package ci_test

import (
	"archive/tar"
	"bytes"
	"compress/gzip"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"strconv"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/testutil"
)

const (
	deployScriptRel   = "scripts/ci/deploy-development.sh"
	deployWorkflowRel = ".github/workflows/deploy-development.yml"
	followScriptRel   = "server/development/brigade-follow"
)

// deployStub is a directory of stand-ins that goes first on PATH, and the variables a script is run with.
type deployStub struct {
	t   *testing.T
	dir string
}

func newDeployStub(t *testing.T, programs map[string]string) *deployStub {
	t.Helper()
	s := &deployStub{t: t, dir: t.TempDir()}
	if err := os.MkdirAll(filepath.Join(s.dir, "bin"), 0o700); err != nil {
		t.Fatal(err)
	}
	programs["sleep"] = "exit 0\n"
	for name, body := range programs {
		testutil.WriteExecutable(t, filepath.Join(s.dir, "bin", name), []byte("#!/bin/sh\nd="+shellQuote(s.dir)+"\n"+body))
	}
	return s
}

func (s *deployStub) path(name string) string { return filepath.Join(s.dir, name) }

func (s *deployStub) write(name, text string) {
	s.t.Helper()
	if err := os.MkdirAll(filepath.Dir(s.path(name)), 0o700); err != nil {
		s.t.Fatal(err)
	}
	if err := os.WriteFile(s.path(name), []byte(text), 0o600); err != nil {
		s.t.Fatal(err)
	}
}

// read is a file's text, or nothing when it is not there.
func (s *deployStub) read(name string) string {
	s.t.Helper()
	//nolint:gosec // G304: under t.TempDir().
	data, err := os.ReadFile(s.path(name))
	if err != nil && !os.IsNotExist(err) {
		s.t.Fatal(err)
	}
	return string(data)
}

func (s *deployStub) run(script, workdir string, env []string, args ...string) result {
	s.t.Helper()
	full := baseEnv(s.t, s.dir)
	for i, kv := range full {
		if strings.HasPrefix(kv, "PATH=") {
			full[i] = "PATH=" + s.path("bin") + string(os.PathListSeparator) + strings.TrimPrefix(kv, "PATH=")
		}
	}
	return runScriptAt(s.t, script, workdir, append(full, env...), args...)
}

func needPrograms(t *testing.T, names ...string) {
	t.Helper()
	for _, name := range names {
		if _, err := exec.LookPath(name); err != nil {
			t.Skipf("%s is not on PATH", name)
		}
	}
}

func TestTheDevelopmentBuildIsTheNewestGreenCommitOfMaster(t *testing.T) {
	t.Parallel()
	needPrograms(t, "git", "jq")
	script := filepath.Join(testutil.RepoRoot(t), deployScriptRel)
	repo := t.TempDir()
	git := func(args ...string) string {
		t.Helper()
		//nolint:gosec // G204: git with this test's own arguments.
		cmd := exec.CommandContext(t.Context(), "git", append([]string{"-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"}, args...)...)
		cmd.Dir = repo
		out, err := cmd.CombinedOutput()
		if err != nil {
			t.Fatalf("git %v: %v\n%s", args, err, out)
		}
		return strings.TrimSpace(string(out))
	}
	git("init", "-q", "-b", "master")
	if err := os.MkdirAll(filepath.Join(repo, "server"), 0o700); err != nil {
		t.Fatal(err)
	}
	var commits []string
	for i := range 3 {
		if err := os.WriteFile(filepath.Join(repo, "server", "VERSION"), fmt.Appendf(nil, "1.2.%d\n", i), 0o600); err != nil {
			t.Fatal(err)
		}
		git("add", ".")
		git("commit", "-q", "-m", strconv.Itoa(i))
		commits = append(commits, git("rev-parse", "HEAD"))
	}
	version := func(i int) string { return fmt.Sprintf("1.2.%d-dev+%s", i, commits[i][:12]) }
	for _, tc := range []struct {
		name  string
		green []int
		there string
		want  string
		code  int
	}{
		{"the newest green one, whichever run ended last", []int{0, 1}, version(0), "commit=" + commits[1] + "\nversion=" + version(1) + "\n", 0},
		{"master's head", []int{0, 2, 1}, version(1), "commit=" + commits[2] + "\nversion=" + version(2) + "\n", 0},
		{"the registry has it", []int{2, 1}, version(2), "commit=\nversion=" + version(2) + "\n", 0},
		{"the registry has none", []int{0}, "", "commit=" + commits[0] + "\nversion=" + version(0) + "\n", 0},
		{"nothing is green", nil, "", "", 1},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			s := newDeployStub(t, map[string]string{
				"gh": "cat \"$d/green\"\n",
				"docker": "[ -s \"$d/there\" ] || exit 1\n" +
					"printf '{\"config\":{\"Labels\":{\"org.opencontainers.image.version\":\"%s\"}}}' \"$(cat \"$d/there\")\"\n",
			})
			var green strings.Builder
			for _, i := range tc.green {
				green.WriteString(commits[i] + "\n")
			}
			s.write("green", green.String())
			s.write("there", tc.there)
			r := s.run(script, repo, []string{"GITHUB_REPOSITORY=example/brigade", "GITHUB_OUTPUT=" + s.path("out")}, "pick")
			if r.code != tc.code || s.read("out") != tc.want {
				t.Errorf("code %d, output %q, want %d and %q\n%s", r.code, s.read("out"), tc.code, tc.want, r.all())
			}
		})
	}
}

func TestTheDevelopmentDeployIsRedOnlyForWhatThePushDid(t *testing.T) {
	t.Parallel()
	needPrograms(t, "jq")
	script := filepath.Join(testutil.RepoRoot(t), deployScriptRel)
	const mine = "1.2.3-dev+0123456789ab"
	const since, later, earlier = "2026-12-29T12:00:00Z", `","at":"2026-12-29T12:01:00Z"}`, `","at":"2026-12-29T11:59:00Z"}`
	for _, tc := range []struct {
		name, page string
		code       int
		prints     string
	}{
		{"the server runs it", `{"running":"` + mine + `","tried":"` + mine + `","result":"running` + later, 0, "the development server runs " + mine},
		{"the server went back", `{"running":"1.2.2-dev+fedcba987654","tried":"` + mine + `","result":"went back` + later, 1, "did not answer (went back)"},
		{"the server is down", `{"running":"","tried":"` + mine + `","result":"down` + later, 1, "did not answer (down)"},
		{"the server is still at the one before", `{"running":"a","tried":"a","result":"running` + later, 0, "::warning"},
		{"the answer is an earlier try's", `{"running":"a","tried":"` + mine + `","result":"went back` + earlier, 0, "::warning"},
		{"another site answers at the name", "<html>", 0, "::warning"},
		{"nothing answers", "", 0, "::warning"},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			s := newDeployStub(t, map[string]string{"curl": "[ -s \"$d/page\" ] || exit 7\ncat \"$d/page\"\n"})
			s.write("page", tc.page)
			r := s.run(script, s.dir, []string{"DEPLOY_WAIT_SECONDS=0"}, "wait", mine, since)
			if r.code != tc.code || !strings.Contains(r.all(), tc.prints) {
				t.Errorf("code %d, want %d and %q\n%s", r.code, tc.code, tc.prints, r.all())
			}
		})
	}
	for _, tc := range []struct {
		name, docker string
		code         int
		out, calls   string
	}{
		{"the registry takes it", "exit 0", 0, "yes", "build login push "},
		{"the registry does not answer the push", `[ "$1" != push ] || { echo "i/o timeout"; exit 1; }`, 0, "no", "build login push push push "},
		{"the registry does not answer the sign-in", `[ "$1" != login ]`, 0, "no", "build login login login "},
		{"the registry refuses", `[ "$1" != push ] || { echo "denied: permission_denied: write_package"; exit 1; }`, 1, "", "build login push "},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			s := newDeployStub(t, map[string]string{"docker": "printf '%s ' \"$1\" >>\"$d/calls\"\n" + tc.docker + "\n"})
			s.write("built", "x")
			r := s.run(script, s.dir, []string{
				"GITHUB_REPOSITORY=example/brigade", "GITHUB_ACTOR=example", "GH_TOKEN=t",
				"GITHUB_OUTPUT=" + s.path("out"), "TMPDIR=" + s.dir,
			}, "push", s.path("built"), strings.Repeat("a", 40), mine)
			_, pushed, _ := strings.Cut(strings.TrimSpace(s.read("out")), "pushed=")
			if r.code != tc.code || pushed != tc.out || s.read("calls") != tc.calls || !strings.HasPrefix(s.read("out"), "since=20") {
				t.Errorf("code %d, output %q, calls %q\n%s", r.code, s.read("out"), s.read("calls"), r.all())
			}
		})
	}
}

// followed is the machine of the development server: its files under root, and what the registry holds.
type followed struct{ *deployStub }

func newFollowed(t *testing.T) followed {
	t.Helper()
	s := newDeployStub(t, map[string]string{
		// Whether the server is up is a file; a build whose text has `broken` never answers.
		"systemctl": "echo \"$*\" >>\"$d/calls\"\n[ \"$1\" != is-active ] || cat \"$d/active\"\n",
		"runuser":   "while [ \"$1\" != -- ]; do shift; done\nshift\nexec \"$@\"\n",
		"timeout":   "shift\nexec /bin/sh \"$@\"\n",
		"curl": `out=
for a; do
  [ "$before" != -o ] || out=$a
  before=$a url=$a
done
case $* in *127.0.0.1:8750*)
  grep -q broken "$d/usr/local/bin/brigade-server" && exit 7
  printf '{"result":{"server":{"version":"%s"}}}' "$(/bin/sh "$d/usr/local/bin/brigade-server" | sed 's/brigade-server //')"
  exit 0 ;;
esac
case $url in
  *ghcr.io/token*) [ ! -e "$d/registry-down" ] || exit 6; echo '{"token":"t"}' ;;
  */manifests/development) cp "$d/manifest" "$out" ;;
  */blobs/sha256:*) cp "$d/layer" "$out" ;;
  *) exit 22 ;;
esac
`,
	})
	f := followed{s}
	for _, dir := range []string{"usr/local/bin", "usr/local/lib/brigade", "srv/brigade/site", "var/lib"} {
		if err := os.MkdirAll(s.path(dir), 0o700); err != nil {
			t.Fatal(err)
		}
	}
	s.write("active", "active\n")
	s.write("usr/local/bin/brigade-server", serverSaying("1.2.2-dev+fedcba987654"))
	return f
}

func serverSaying(version string) string { return "echo 'brigade-server " + version + "'\n" }

// publish puts a build into the stand-in registry.
func (f followed) publish(name, binary string) {
	f.t.Helper()
	var layer bytes.Buffer
	zipped := gzip.NewWriter(&layer)
	files := tar.NewWriter(zipped)
	if err := files.WriteHeader(&tar.Header{Name: name, Mode: 0o755, Size: int64(len(binary))}); err != nil {
		f.t.Fatal(err)
	}
	if _, err := files.Write([]byte(binary)); err != nil {
		f.t.Fatal(err)
	}
	if err := files.Close(); err != nil {
		f.t.Fatal(err)
	}
	if err := zipped.Close(); err != nil {
		f.t.Fatal(err)
	}
	sum := sha256.Sum256(layer.Bytes())
	f.write("layer", layer.String())
	f.write("manifest", `{"layers":[{"digest":"sha256:`+hex.EncodeToString(sum[:])+`"}]}`)
}

func (f followed) follow() result {
	f.t.Helper()
	script := filepath.Join(testutil.RepoRoot(f.t), followScriptRel)
	return f.run(script, f.dir, []string{"BRIGADE_FOLLOW_ROOT=" + f.dir})
}

func (f followed) page() (running, tried, result string) {
	f.t.Helper()
	var page struct{ Running, Tried, Result string }
	if text := f.read("srv/brigade/site/build.json"); text != "" {
		if err := json.Unmarshal([]byte(text), &page); err != nil {
			f.t.Fatal(err)
		}
	}
	return page.Running, page.Tried, page.Result
}

func TestTheDevelopmentServerTakesABuildAndGoesBackFromOneThatDoesNotAnswer(t *testing.T) {
	t.Parallel()
	needPrograms(t, "jq", "sha256sum")
	const (
		old = "1.2.2-dev+fedcba987654"
		mid = "1.2.3-dev+0123456789ab"
		bad = "1.2.4-dev+ba9876543210"
	)
	expect := func(t *testing.T, f followed, r result, code int, binary, running, tried, how string) {
		t.Helper()
		gotRunning, gotTried, gotHow := f.page()
		if r.code != code || f.read("usr/local/bin/brigade-server") != binary || gotRunning != running || gotTried != tried || gotHow != how {
			t.Fatalf("code %d, binary %q, page %q %q %q; want %d, %q, %q %q %q\n%s", r.code, f.read("usr/local/bin/brigade-server"),
				gotRunning, gotTried, gotHow, code, binary, running, tried, how, r.all())
		}
	}
	restarts := func(f followed) int { return strings.Count(f.read("calls"), "restart brigade-server") }

	t.Run("a build, the same again, a broken one, and the next good one", func(t *testing.T) {
		t.Parallel()
		f := newFollowed(t)
		f.publish("brigade-server", serverSaying(mid))
		expect(t, f, f.follow(), 0, serverSaying(mid), mid, mid, "running")
		if r := f.follow(); r.code != 0 || restarts(f) != 1 {
			t.Fatalf("a build that runs already: code %d, %d restarts\n%s", r.code, restarts(f), r.all())
		}
		f.publish("brigade-server", serverSaying(bad)+"# broken\n")
		expect(t, f, f.follow(), 1, serverSaying(mid), mid, bad, "went back")
		if r := f.follow(); r.code != 0 || restarts(f) != 3 {
			t.Fatalf("a build it went back from is not tried again: code %d, %d restarts\n%s", r.code, restarts(f), r.all())
		}
		f.publish("brigade-server", serverSaying(old))
		expect(t, f, f.follow(), 0, serverSaying(old), old, old, "running")
		// Now and then the registry names a build of days ago under the tag.
		f.publish("brigade-server", serverSaying(mid))
		if r := f.follow(); r.code != 0 || restarts(f) != 4 {
			t.Fatalf("a build of before is not taken again: code %d, %d restarts\n%s", r.code, restarts(f), r.all())
		}
		expect(t, f, f.follow(), 0, serverSaying(old), old, old, "running")
	})
	t.Run("a run cut off after the swap still has the build before", func(t *testing.T) {
		t.Parallel()
		f := newFollowed(t)
		broken := serverSaying(bad) + "# broken\n"
		f.publish("brigade-server", broken)
		f.write("usr/local/bin/brigade-server.before", serverSaying(old))
		f.write("usr/local/bin/brigade-server", broken)
		f.write("var/lib/brigade-follow/work.killed/layer", "x")
		expect(t, f, f.follow(), 1, serverSaying(old), old, bad, "went back")
		if left, _ := filepath.Glob(f.path("var/lib/brigade-follow/work.*")); len(left) != 0 {
			t.Fatalf("a killed run's folder is left: %q", left)
		}
	})
	t.Run("neither answers", func(t *testing.T) {
		t.Parallel()
		f := newFollowed(t)
		before := serverSaying(old) + "# broken\n"
		f.write("usr/local/bin/brigade-server", before)
		f.publish("brigade-server", serverSaying(bad)+"# broken\n")
		expect(t, f, f.follow(), 1, before, "", bad, "down")
	})
	t.Run("the build before says no version", func(t *testing.T) {
		t.Parallel()
		f := newFollowed(t)
		const before = "exit 3 # broken\n"
		f.write("usr/local/bin/brigade-server", before)
		f.publish("brigade-server", serverSaying(bad)+"# broken\n")
		expect(t, f, f.follow(), 1, before, "", bad, "down")
	})
	t.Run("a server that is stopped on purpose is left alone", func(t *testing.T) {
		t.Parallel()
		f := newFollowed(t)
		f.write("active", "inactive\n")
		f.publish("brigade-server", serverSaying(mid))
		expect(t, f, f.follow(), 0, serverSaying(old), "", "", "")
	})
	t.Run("a registry that does not answer changes nothing and is asked again", func(t *testing.T) {
		t.Parallel()
		f := newFollowed(t)
		f.write("registry-down", "x")
		f.publish("brigade-server", serverSaying(mid))
		expect(t, f, f.follow(), 0, serverSaying(old), "", "", "")
		if err := os.Remove(f.path("registry-down")); err != nil {
			t.Fatal(err)
		}
		expect(t, f, f.follow(), 0, serverSaying(mid), mid, mid, "running")
	})
	for name, build := range map[string][2]string{
		"a release is not taken":                {"brigade-server", serverSaying("1.2.3")},
		"a build that says something else":      {"brigade-server", "echo hello\n"},
		"an image without the server in it":     {"other", serverSaying(mid)},
		"a version with something after it":     {"brigade-server", serverSaying(mid + " x")},
		"a commit that is not twelve long":      {"brigade-server", serverSaying("1.2.3-dev+0123")},
		"a version that is given on two lines":  {"brigade-server", "echo; " + serverSaying(mid)},
		"a build that ends with an error first": {"brigade-server", "exit 3\n"},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			f := newFollowed(t)
			f.publish(build[0], build[1])
			expect(t, f, f.follow(), 1, serverSaying(old), "", "", "")
			if r := f.follow(); r.code != 0 || restarts(f) != 0 {
				t.Fatalf("it is not fetched each minute: code %d, %d restarts\n%s", r.code, restarts(f), r.all())
			}
			// brigade-start-empty starts what lies there.
			if left, _ := filepath.Glob(f.path("usr/local/lib/brigade/*")); len(left) != 0 {
				t.Fatalf("a build that was not taken is left at %q", left)
			}
		})
	}
	t.Run("a file that came broken", func(t *testing.T) {
		t.Parallel()
		f := newFollowed(t)
		f.publish("brigade-server", serverSaying(mid))
		f.write("layer", "cut")
		expect(t, f, f.follow(), 0, serverSaying(old), "", "", "")
	})
}

// The tag, the image and the page are written in the script and on the server's machine: they are the same ones. And
// the workflow holds nothing that reaches the server.
func TestTheDevelopmentDeployIsOnePathWithNoKey(t *testing.T) {
	t.Parallel()
	root := testutil.RepoRoot(t)
	text := func(rel string) string {
		t.Helper()
		//nolint:gosec // G304: a file of the repository.
		data, err := os.ReadFile(filepath.Join(root, filepath.FromSlash(rel)))
		if err != nil {
			t.Fatal(err)
		}
		return string(data)
	}
	script, follow, caddy := text(deployScriptRel), text(followScriptRel), text("server/development/Caddyfile")
	one := func(name, in, pattern string) string {
		t.Helper()
		m := regexp.MustCompile(pattern).FindStringSubmatch(in)
		if m == nil {
			t.Fatalf("%s: nothing matches %s", name, pattern)
		}
		return m[1]
	}
	pushed := one("the script's image", script, `(?m)^image=ghcr\.io/(.+)$`)
	taken := one("the server's image", follow, `(?m)^image=(.+)$`) + ":" + one("the server's tag", follow, `(?m)^tag=(.+)$`)
	if pushed != taken {
		t.Errorf("the workflow pushes %s and the server takes %s", pushed, taken)
	}
	host := one("the page", script, `(?m)^page=https://([^/]+)/build$`)
	if !strings.Contains(caddy, "\n"+host+" {\n") || !strings.Contains(caddy, "handle /build {") {
		t.Errorf("the Caddyfile serves no /build at %s", host)
	}
	workflow := text(deployWorkflowRel)
	// A run that will not deploy may not wait in the group of those that will: it would take the place of one.
	words := strings.Join(strings.Fields(workflow), " ")
	asks := one("the condition of `pick`", words, `pick: # .*? if: >- (.+?) runs-on:`)
	if !strings.Contains(words, "group: >- ${{ ("+asks+") && 'deploy-development' || github.run_id }}") {
		t.Errorf("%s: the concurrency group is not on the condition of `pick`:\n%s", deployWorkflowRel, asks)
	}
	for _, never := range []string{"secrets.", "id-token:", "contents: write", "pull_request"} {
		if strings.Contains(workflow, never) {
			t.Errorf("%s has %q", deployWorkflowRel, never)
		}
	}
}
