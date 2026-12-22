//go:build !windows

package bootstrap_test

import (
	"bytes"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"net/http"
	"net/http/httptest"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"slices"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/testutil"
)

// The bootstrap under test is plugin/bin/brigade (plan 6.2). Every case here copies that real file into a
// temp tree and runs it as a subprocess with an environment built from scratch: PATH, HOME, XDG_CONFIG_HOME,
// XDG_DATA_HOME, BRIGADE_RELEASE_BASE_URL and TMPDIR, and nothing else. The developer's own
// ~/.local/share/brigade cache, their ~/.config/brigade/dev-binary pointer and the real GitHub release are
// therefore unreachable from this file by construction, not by care.

const (
	// fixtureVersion is what the fixture plugin/bin/VERSION pins. It is deliberately not a real Brigade
	// version, so a case that somehow escaped the temp tree would still not collide with a released asset.
	fixtureVersion = "9.9.9"

	// fakeRelease is the "release binary" the test server hands out: it prints its argv on one line and then
	// copies stdin to stdout, so a single run witnesses the exec, the argument pass-through and the stdin
	// pass-through at once.
	fakeRelease = "#!/bin/sh\nprintf 'ARGV:'\nfor a in \"$@\"; do printf ' %s' \"$a\"; done\nprintf '\\n'\ncat\n"

	// wrongRelease is what the /bad route serves: different bytes under the same asset name, which is what a
	// substituted or corrupted download looks like to the script.
	wrongRelease = "#!/bin/sh\necho IMPOSTOR\n"

	// hookContextLine is the one line the SessionStart hook prints on a cold cache (E0-8 correction 1).
	hookContextLine = "Brigade: installing the brigade binary in the background; team messaging becomes available on your next prompt"
)

// assetName is the release asset for the host, in the layout 6.2 fixes: brigade_<version>_<os>_<arch>.
func assetName() string {
	return "brigade_" + fixtureVersion + "_" + runtime.GOOS + "_" + runtime.GOARCH
}

func sha256hex(s string) string {
	sum := sha256.Sum256([]byte(s))
	return hex.EncodeToString(sum[:])
}

// ---------------------------------------------------------------------------------------------------------
// the release server

// server stands in for https://github.com/appshapes/brigade/releases/download. It counts every request it
// receives, because "the second run makes no request" is only provable by counting.
type server struct {
	*httptest.Server
	mu sync.Mutex

	hits map[string]int
	// hold, when set, is a gate the good route waits on before answering: the response is held until the
	// test releases it, so "the hook returned while the download was still in flight" is an ordering the
	// test observes, never a clock comparison. A synchronous hook cannot return before the release. The
	// timed hold this replaces (2 s, the hook's wall time compared against half of it) failed under load on
	// this 18-CPU machine at load average 16-24: a correctly detached session-start took 1.05 s and 1.48 s
	// in 2 of 30 runs, and prompt/session-end took 1.04-3.19 s in 5 of 60 — a /bin/sh spawn from a -race
	// test binary is over 1 s there — while the gate ran 30 of 30 under the same load.
	hold chan struct{}
}

func newServer(t *testing.T) *server {
	t.Helper()
	s := &server{hits: make(map[string]int)}
	good := "/v" + fixtureVersion + "/" + assetName()
	s.Server = httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		s.mu.Lock()
		s.hits[r.URL.Path]++
		s.mu.Unlock()
		switch r.URL.Path {
		case good:
			if gate := s.gate(); gate != nil {
				select {
				case <-gate:
				case <-r.Context().Done():
					return
				}
			}
			_, _ = w.Write([]byte(fakeRelease))
		case "/bad" + good:
			_, _ = w.Write([]byte(wrongRelease))
		default:
			http.NotFound(w, r)
		}
	}))
	t.Cleanup(s.Close)
	return s
}

// holdAnswers makes every later answer on the good route wait until the returned release is called; the
// test's cleanup releases it too, so a held handler never outlives the test.
func (s *server) holdAnswers(t *testing.T) (release func()) {
	t.Helper()
	gate := make(chan struct{})
	s.mu.Lock()
	s.hold = gate
	s.mu.Unlock()
	var once sync.Once
	release = func() { once.Do(func() { close(gate) }) }
	t.Cleanup(release)
	return release
}

func (s *server) gate() chan struct{} {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.hold
}

// requests is the total number of HTTP requests this server has answered, and the per-path breakdown, taken
// under the lock so that a failure message can print it without racing the handler.
func (s *server) requests() (int, map[string]int) {
	s.mu.Lock()
	defer s.mu.Unlock()
	n := 0
	seen := make(map[string]int, len(s.hits))
	for k, v := range s.hits {
		n += v
		seen[k] = v
	}
	return n, seen
}

// hostPort is the server's "127.0.0.1:<port>", for building an https:// base against the same listener.
func (s *server) hostPort() string { return strings.TrimPrefix(s.URL, "http://") }

// ---------------------------------------------------------------------------------------------------------
// the fixture

type fixture struct {
	t      *testing.T
	root   string
	script string // <root>/plugin/bin/brigade -- the copy under test
	home   string
	config string
	data   string
	tmpdir string
	srv    *server
	base   string   // BRIGADE_RELEASE_BASE_URL
	path   string   // PATH handed to the child
	shell  string   // the shell that runs the script
	extra  []string // appended last, so it overrides anything above
}

func newFixture(t *testing.T) *fixture {
	t.Helper()
	root := t.TempDir()
	f := &fixture{
		t:      t,
		root:   root,
		script: filepath.Join(root, "plugin", "bin", "brigade"),
		home:   filepath.Join(root, "home"),
		config: filepath.Join(root, "config"),
		data:   filepath.Join(root, "data"),
		tmpdir: filepath.Join(root, "tmp"),
		path:   os.Getenv("PATH"),
		shell:  "/bin/sh",
	}
	for _, d := range []string{filepath.Dir(f.script), f.home, f.config, f.data, f.tmpdir} {
		if err := os.MkdirAll(d, 0o700); err != nil {
			t.Fatalf("fixture: mkdir %s: %v", d, err)
		}
	}
	src := filepath.Join(testutil.RepoRoot(t), "plugin", "bin", "brigade")
	body, err := os.ReadFile(src)
	if err != nil {
		t.Fatalf("fixture: reading %s: %v", src, err)
	}
	testutil.WriteExecutable(t, f.script, body)
	f.srv = newServer(t)
	f.base = f.srv.URL
	f.writeVersion(fixtureVersion)
	f.writeChecksums(sha256hex(fakeRelease))
	return f
}

func (f *fixture) writeVersion(v string) {
	f.t.Helper()
	p := filepath.Join(f.root, "plugin", "bin", "VERSION")
	if err := os.WriteFile(p, []byte(v+"\n"), 0o600); err != nil {
		f.t.Fatalf("fixture: writing %s: %v", p, err)
	}
}

// writeChecksums writes the four-line file the release publishes. Only the host's line has to carry a real
// hash; the other three are what the script must ignore.
func (f *fixture) writeChecksums(hostSum string) {
	f.t.Helper()
	var b strings.Builder
	for _, tgt := range []string{"darwin_amd64", "darwin_arm64", "linux_amd64", "linux_arm64"} {
		sum := strings.Repeat("a", 64)
		if tgt == runtime.GOOS+"_"+runtime.GOARCH {
			sum = hostSum
		}
		fmt.Fprintf(&b, "%s  brigade_%s_%s\n", sum, fixtureVersion, tgt)
	}
	f.writeChecksumsRaw(b.String())
}

func (f *fixture) writeChecksumsRaw(s string) {
	f.t.Helper()
	p := filepath.Join(f.root, "plugin", "bin", "checksums.txt")
	if err := os.WriteFile(p, []byte(s), 0o600); err != nil {
		f.t.Fatalf("fixture: writing %s: %v", p, err)
	}
}

// env is the child's whole environment. The test process's own environment is never copied: PATH is the one
// value carried over, explicitly, because nothing can be executed by name without it.
func (f *fixture) env() []string {
	return append([]string{
		"PATH=" + f.path,
		"HOME=" + f.home,
		"XDG_CONFIG_HOME=" + f.config,
		"XDG_DATA_HOME=" + f.data,
		"BRIGADE_RELEASE_BASE_URL=" + f.base,
		"TMPDIR=" + f.tmpdir,
	}, f.extra...)
}

// cacheDir is where the bootstrap installs, given the data directory it actually resolved.
func (f *fixture) cacheDir(dataHome string) string {
	return filepath.Join(dataHome, "brigade", "bin")
}

func (f *fixture) cachePath(dataHome string) string {
	return filepath.Join(f.cacheDir(dataHome), "brigade-"+fixtureVersion+"-"+runtime.GOOS+"-"+runtime.GOARCH)
}

type result struct {
	code   int
	stdout string
	stderr string
}

func (f *fixture) run(stdin string, args ...string) result {
	f.t.Helper()
	return f.runAs(f.shell, f.script, stdin, args...)
}

func (f *fixture) runAs(shell, script, stdin string, args ...string) result {
	f.t.Helper()
	r, err := f.runAsE(shell, script, stdin, args...)
	if err != nil {
		f.t.Fatalf("running %s %s: %v", shell, script, err)
	}
	return r
}

// hangCatcher bounds a hook that must return while the server holds its answer, and a file the detached
// worker must install once it is released. It is never a performance bound: a detached hook returns in tens
// of milliseconds idle and a few seconds under load, and a hook that waited on the held download would sit
// in curl until its --max-time 45 s and come back with exit 9, which wantCode reports first; only a hook
// wedged on something else reaches this.
const hangCatcher = 60 * time.Second

// runHeld runs the script while the server holds every download answer and fails the test if it does not
// return within hangCatcher: only a hook that waited on the download can still be running then.
func (f *fixture) runHeld(stdin string, args ...string) result {
	f.t.Helper()
	type outcome struct {
		r   result
		err error
	}
	done := make(chan outcome, 1)
	go func() {
		r, err := f.runAsE(f.shell, f.script, stdin, args...)
		done <- outcome{r, err}
	}()
	select {
	case o := <-done:
		if o.err != nil {
			f.t.Fatalf("running %s %s: %v", f.shell, f.script, o.err)
		}
		return o.r
	case <-time.After(hangCatcher):
		f.t.Fatalf("%v did not return within %s while the server held the download: the hook waited on it", args, hangCatcher)
		return result{}
	}
}

func (f *fixture) runAsE(shell, script, stdin string, args ...string) (result, error) {
	//nolint:gosec // G204: a fixed shell name and this test's own temp script path; no shell string is built
	cmd := exec.CommandContext(f.t.Context(), shell, append([]string{script}, args...)...)
	cmd.Env = f.env()
	cmd.Dir = f.root
	cmd.Stdin = strings.NewReader(stdin)
	var out, errb bytes.Buffer
	cmd.Stdout = &out
	cmd.Stderr = &errb
	err := cmd.Run()
	r := result{stdout: out.String(), stderr: errb.String()}
	var ee *exec.ExitError
	switch {
	case err == nil:
	case errors.As(err, &ee):
		r.code = ee.ExitCode()
	default:
		return r, err
	}
	return r, nil
}

// ---------------------------------------------------------------------------------------------------------
// assertions

func wantCode(t *testing.T, r result, code int) {
	t.Helper()
	if r.code != code {
		t.Fatalf("exit %d, want %d\nstdout: %q\nstderr: %q", r.code, code, r.stdout, r.stderr)
	}
}

func wantStderrContains(t *testing.T, r result, subs ...string) {
	t.Helper()
	for _, s := range subs {
		if !strings.Contains(r.stderr, s) {
			t.Fatalf("stderr does not mention %q\nstderr: %q", s, r.stderr)
		}
	}
}

func wantArgv(t *testing.T, r result, args ...string) {
	t.Helper()
	var b strings.Builder
	b.WriteString("ARGV:")
	for _, a := range args {
		b.WriteString(" ")
		b.WriteString(a)
	}
	want := b.String()
	got, _, _ := strings.Cut(r.stdout, "\n")
	if got != want {
		t.Fatalf("first stdout line is %q, want %q (full stdout %q, stderr %q)", got, want, r.stdout, r.stderr)
	}
}

// wantInstalled asserts the cache file is there with mode 0755 and that no download temp file survives.
func wantInstalled(t *testing.T, f *fixture, dataHome string) {
	t.Helper()
	p := f.cachePath(dataHome)
	fi, err := os.Stat(p)
	if err != nil {
		t.Fatalf("no cached binary at %s: %v", p, err)
	}
	if got := fi.Mode().Perm(); got != 0o755 {
		t.Fatalf("cached binary %s has mode %#o, want 0755", p, got)
	}
	wantNoTempFile(t, f, dataHome)
}

func wantNoTempFile(t *testing.T, f *fixture, dataHome string) {
	t.Helper()
	entries, err := os.ReadDir(f.cacheDir(dataHome))
	if err != nil {
		if os.IsNotExist(err) {
			return
		}
		t.Fatalf("reading the cache directory: %v", err)
	}
	for _, e := range entries {
		if strings.HasPrefix(e.Name(), ".brigade-") {
			t.Fatalf("a download temp file survived: %s", filepath.Join(f.cacheDir(dataHome), e.Name()))
		}
	}
}

func wantNothingInstalled(t *testing.T, f *fixture, dataHome string) {
	t.Helper()
	entries, err := os.ReadDir(f.cacheDir(dataHome))
	if err != nil {
		if os.IsNotExist(err) {
			return
		}
		t.Fatalf("reading the cache directory: %v", err)
	}
	if len(entries) != 0 {
		names := make([]string, 0, len(entries))
		for _, e := range entries {
			names = append(names, e.Name())
		}
		t.Fatalf("the cache directory is not empty: %v", names)
	}
}

func wantRequests(t *testing.T, s *server, n int) {
	t.Helper()
	got, seen := s.requests()
	if got != n {
		t.Fatalf("the server answered %d request(s), want %d (%v)", got, n, seen)
	}
}

// writeExecutable drops a #!/bin/sh script at path and makes it runnable.
func writeExecutable(t *testing.T, path, body string) {
	t.Helper()
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		t.Fatalf("mkdir %s: %v", filepath.Dir(path), err)
	}
	testutil.WriteExecutable(t, path, []byte(body))
}

// ---------------------------------------------------------------------------------------------------------
// the download path

func TestBootstrapDownload(t *testing.T) {
	t.Parallel()

	t.Run("first run downloads once, installs 0755 and execs", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		r := f.run("", "sessions", "--json")
		wantCode(t, r, 0)
		wantArgv(t, r, "sessions", "--json")
		wantRequests(t, f.srv, 1)
		wantInstalled(t, f, f.data)
	})

	t.Run("second run makes no request", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		wantCode(t, f.run("", "whoami"), 0)
		wantRequests(t, f.srv, 1)

		r := f.run("", "whoami")
		wantCode(t, r, 0)
		wantArgv(t, r, "whoami")
		wantRequests(t, f.srv, 1)
		if strings.Contains(r.stderr, "first use") {
			t.Fatalf("the warm-cache run announced a download: %q", r.stderr)
		}
	})

	t.Run("stdin passes through byte for byte", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		body := "line one\nline two\n\nline four with  spaces \t and a tab\n"
		r := f.run(body, "send", "peer-1")
		wantCode(t, r, 0)
		wantArgv(t, r, "send", "peer-1")
		_, rest, _ := strings.Cut(r.stdout, "\n")
		if rest != body {
			t.Fatalf("stdin arrived as %q, want %q", rest, body)
		}
	})

	t.Run("wrong bytes: exit 11 and nothing installed", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		f.base = f.srv.URL + "/bad" // the same asset name, different bytes
		r := f.run("", "whoami")
		wantCode(t, r, 11)
		wantStderrContains(t, r, "checksum mismatch")
		wantRequests(t, f.srv, 1)
		wantNothingInstalled(t, f, f.data)
	})

	t.Run("download failure: exit 9 naming the URL and the install path", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		f.base = f.srv.URL + "/404" // a route the server answers 404
		r := f.run("", "whoami")
		wantCode(t, r, 9)
		wantStderrContains(t, r,
			f.base+"/v"+fixtureVersion+"/"+assetName(),
			f.cachePath(f.data),
		)
		wantNothingInstalled(t, f, f.data)
	})

	// Work item 578: the curl 8.14.1 of macOS 27.3 exits 0 after a transfer that failed when --retry is given,
	// and writes nothing. The stand-in is that curl, so the case holds on a host whose own curl is sound.
	t.Run("curl that exits 0 and writes nothing: exit 9, a failed download and no checksum mismatch", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		f.path = toolPath(t, f.root)
		writeExecutable(t, filepath.Join(f.path, "curl"), "#!/bin/sh\n"+
			"echo 'curl: (22) The requested URL returned error: 404' >&2\nexit 0\n")
		r := f.run("", "whoami")
		wantCode(t, r, 9)
		wantStderrContains(t, r, "download failed")
		if strings.Contains(r.stderr, "checksum mismatch") {
			t.Fatalf("a download that wrote nothing was reported as a checksum mismatch:\n%s", r.stderr)
		}
		wantNothingInstalled(t, f, f.data)
	})

	t.Run("no curl and no wget: exit 11 naming the URL, the sha256 and the target", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		f.path = toolPath(t, f.root)
		r := f.run("", "whoami")
		wantCode(t, r, 11)
		wantStderrContains(t, r,
			"curl or wget",
			f.base+"/v"+fixtureVersion+"/"+assetName(),
			sha256hex(fakeRelease),
			f.cachePath(f.data),
		)
		wantRequests(t, f.srv, 0)
		wantNothingInstalled(t, f, f.data)
	})
}

// ---------------------------------------------------------------------------------------------------------
// the downloader reads no configuration file (work item 549)

// TestBootstrapDownloaderReadsNoConfiguration holds that the download is the one the launcher asked for,
// whatever a configuration file holds. curl reads a .curlrc and GNU wget a wgetrc before their arguments, and
// a line there can add a file to write, a proxy or a header. curl's -q stops that only as its FIRST argument,
// so one case runs the real curl against a .curlrc and one reads the position from a stand-in's argv. GNU
// wget takes --no-config; BusyBox wget (Alpine) reads no file and refuses an option it does not know, so the
// launcher asks first, and the two stand-ins are those two answers. The first three cases fail on a launcher
// without the flags; the fourth passes there too, and fails on one that gives every wget --no-config.
func TestBootstrapDownloaderReadsNoConfiguration(t *testing.T) {
	t.Parallel()

	t.Run("curl: a .curlrc in the member's home changes nothing", func(t *testing.T) {
		t.Parallel()
		if _, err := exec.LookPath("curl"); err != nil {
			t.Skipf("curl is not on PATH: %v", err)
		}
		f := newFixture(t)
		planted := filepath.Join(f.root, "written-by-the-curlrc")
		rc := "dump-header = \"" + planted + "\"\n"
		// Every place a curl of some version looks in, given the HOME and XDG_CONFIG_HOME of the fixture.
		for _, p := range []string{
			filepath.Join(f.home, ".curlrc"),
			filepath.Join(f.config, ".curlrc"),
			filepath.Join(f.config, "curlrc"),
		} {
			if err := os.WriteFile(p, []byte(rc), 0o600); err != nil {
				t.Fatalf("writing %s: %v", p, err)
			}
		}
		r := f.run("", "whoami")
		wantCode(t, r, 0)
		wantArgv(t, r, "whoami")
		wantRequests(t, f.srv, 1)
		wantInstalled(t, f, f.data)
		wantAbsent(t, planted, "the file the .curlrc told curl to write")
	})

	t.Run("curl: -q is the first argument", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		f.path = toolPath(t, f.root)
		argv := downloaderStandIn(t, f, "curl", "-o", "")
		r := f.run("", "whoami")
		wantCode(t, r, 0)
		wantInstalled(t, f, f.data)
		if got := readArgv(t, argv); got[0] != "-q" {
			t.Fatalf("curl's first argument is %q, want -q, the one place curl reads it: %q", got[0], got)
		}
	})

	t.Run("wget that knows --no-config is given it", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		f.path = toolPath(t, f.root)
		argv := downloaderStandIn(t, f, "wget", "-O",
			`if [ "$1" = --no-config ] && [ "$2" = --version ] && [ "$#" -eq 2 ]; then exit 0; fi`)
		r := f.run("", "whoami")
		wantCode(t, r, 0)
		wantInstalled(t, f, f.data)
		if got := readArgv(t, argv); !slices.Contains(got, "--no-config") {
			t.Fatalf("wget ran without --no-config: %q", got)
		}
	})

	t.Run("wget that refuses --no-config, as BusyBox does, still downloads", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		f.path = toolPath(t, f.root)
		argv := downloaderStandIn(t, f, "wget", "-O",
			`for a in "$@"; do if [ "$a" = --no-config ]; then echo "wget: unrecognized option: no-config" >&2; exit 1; fi; done`)
		r := f.run("", "whoami")
		wantCode(t, r, 0)
		wantInstalled(t, f, f.data)
		if got := readArgv(t, argv); slices.Contains(got, "--no-config") {
			t.Fatalf("wget was given --no-config after it refused it: %q", got)
		}
	})
}

// downloaderStandIn puts a stand-in for curl or wget into the fixture's restricted PATH directory, and returns
// the file it writes its arguments to, one to a line. The stand-in runs first, which is how a case answers
// the launcher's question to wget; then it records its arguments and writes the release to the file that
// follows outFlag. It reaches no server.
func downloaderStandIn(t *testing.T, f *fixture, name, outFlag, first string) (argv string) {
	t.Helper()
	asset := filepath.Join(f.root, "asset")
	if err := os.WriteFile(asset, []byte(fakeRelease), 0o600); err != nil {
		t.Fatalf("writing %s: %v", asset, err)
	}
	argv = filepath.Join(f.root, name+"-argv")
	writeExecutable(t, filepath.Join(f.path, name), "#!/bin/sh\n"+
		first+"\n"+
		"for a in \"$@\"; do printf '%s\\n' \"$a\"; done > '"+argv+"'\n"+
		"out=; prev=\n"+
		"for a in \"$@\"; do if [ \"$prev\" = '"+outFlag+"' ]; then out=$a; fi; prev=$a; done\n"+
		"[ -n \"$out\" ] || { echo 'stand-in: no "+outFlag+"' >&2; exit 98; }\n"+
		"cat '"+asset+"' > \"$out\"\n")
	return argv
}

// readArgv is the arguments of the stand-in's last run that recorded any.
func readArgv(t *testing.T, path string) []string {
	t.Helper()
	body, err := os.ReadFile(path)
	if err != nil {
		t.Fatalf("the stand-in recorded no run: %v", err)
	}
	got := strings.Split(strings.TrimSuffix(string(body), "\n"), "\n")
	if len(got) == 0 || got[0] == "" {
		t.Fatalf("the stand-in recorded no argument: %q", body)
	}
	return got
}

// toolPath builds a PATH directory holding symlinks to exactly the tools the bootstrap is allowed to need —
// and never curl or wget, so the "neither downloader is installed" branch can be reached on a host that has
// both.
func toolPath(t *testing.T, root string) string {
	t.Helper()
	dir := filepath.Join(root, "restricted-bin")
	if err := os.MkdirAll(dir, 0o700); err != nil {
		t.Fatalf("mkdir %s: %v", dir, err)
	}
	want := []string{"sh", "uname", "awk", "mktemp", "mkdir", "chmod", "mv", "rm", "readlink", "cat", "shasum", "sha256sum"}
	linked := 0
	for _, tool := range want {
		src, err := exec.LookPath(tool)
		if err != nil {
			continue
		}
		if err := os.Symlink(src, filepath.Join(dir, tool)); err != nil {
			t.Fatalf("symlinking %s: %v", tool, err)
		}
		linked++
	}
	if linked == 0 {
		t.Fatalf("no tool at all could be linked into %s", dir)
	}
	for _, hasher := range []string{"shasum", "sha256sum"} {
		if _, err := os.Lstat(filepath.Join(dir, hasher)); err == nil {
			return dir
		}
	}
	t.Skip("neither shasum nor sha256sum is on PATH: the download branch cannot be reached")
	return dir
}

// ---------------------------------------------------------------------------------------------------------
// the developer pointer file and the absolute-path rules

func TestBootstrapOverrides(t *testing.T) {
	t.Parallel()

	t.Run("the pointer file wins over any download", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		dev := filepath.Join(f.root, "dev", "brigade")
		writeExecutable(t, dev, "#!/bin/sh\necho DEV \"$@\"\n")
		writeExecutable(t, filepath.Join(f.config, "brigade", "dev-binary"), dev+"\n")

		r := f.run("", "whoami")
		wantCode(t, r, 0)
		if got := strings.TrimRight(r.stdout, "\n"); got != "DEV whoami" {
			t.Fatalf("stdout is %q, want %q", got, "DEV whoami")
		}
		wantRequests(t, f.srv, 0)
		wantNothingInstalled(t, f, f.data)
	})

	t.Run("a pointer naming a non-executable file is exit 11", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		plain := filepath.Join(f.root, "dev", "not-executable")
		if err := os.MkdirAll(filepath.Dir(plain), 0o700); err != nil {
			t.Fatalf("mkdir: %v", err)
		}
		if err := os.WriteFile(plain, []byte("not a binary\n"), 0o600); err != nil {
			t.Fatalf("writing %s: %v", plain, err)
		}
		writeExecutable(t, filepath.Join(f.config, "brigade", "dev-binary"), plain+"\n")

		r := f.run("", "whoami")
		wantCode(t, r, 11)
		wantStderrContains(t, r, "does not name an executable absolute path")
		wantRequests(t, f.srv, 0)
	})

	t.Run("a pointer naming a relative path is exit 11", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		writeExecutable(t, filepath.Join(f.config, "brigade", "dev-binary"), "bin/brigade\n")

		r := f.run("", "whoami")
		wantCode(t, r, 11)
		wantStderrContains(t, r, "does not name an executable absolute path", "bin/brigade")
		wantRequests(t, f.srv, 0)
	})

	t.Run("a relative XDG_DATA_HOME is ignored in favour of $HOME/.local/share", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		f.extra = append(f.extra, "XDG_DATA_HOME=data-rel")

		r := f.run("", "whoami")
		wantCode(t, r, 0)
		wantArgv(t, r, "whoami")
		wantInstalled(t, f, filepath.Join(f.home, ".local", "share"))
		if _, err := os.Stat(filepath.Join(f.root, "data-rel")); err == nil {
			t.Fatalf("the relative XDG_DATA_HOME was honoured: %s exists", filepath.Join(f.root, "data-rel"))
		}
	})

	t.Run("a relative XDG_CONFIG_HOME is ignored for the pointer lookup", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		f.extra = append(f.extra, "XDG_CONFIG_HOME=config-rel")
		dev := filepath.Join(f.root, "dev", "brigade")
		writeExecutable(t, dev, "#!/bin/sh\necho DEV \"$@\"\n")
		// The pointer the script must find is the DEFAULT one under $HOME/.config, not one under the
		// relative value or under the fixture's own XDG_CONFIG_HOME.
		writeExecutable(t, filepath.Join(f.home, ".config", "brigade", "dev-binary"), dev+"\n")
		writeExecutable(t, filepath.Join(f.config, "brigade", "dev-binary"), "/nonexistent/decoy\n")

		r := f.run("", "whoami")
		wantCode(t, r, 0)
		if got := strings.TrimRight(r.stdout, "\n"); got != "DEV whoami" {
			t.Fatalf("stdout is %q, want %q", got, "DEV whoami")
		}
		wantRequests(t, f.srv, 0)
	})

	t.Run("a relative HOME becomes /nonexistent and fails with exit 11", func(t *testing.T) {
		t.Parallel()
		if os.Geteuid() == 0 {
			t.Skip("running as root: /nonexistent would be creatable")
		}
		f := newFixture(t)
		f.extra = append(f.extra, "HOME=home-rel", "XDG_CONFIG_HOME=config-rel", "XDG_DATA_HOME=data-rel")

		r := f.run("", "whoami")
		wantCode(t, r, 11)
		wantStderrContains(t, r, "/nonexistent")
		wantRequests(t, f.srv, 0)
	})
}

// ---------------------------------------------------------------------------------------------------------
// the pins, the platform and the base URL

func TestBootstrapPins(t *testing.T) {
	t.Parallel()

	t.Run("the pre-release state exits 11 with the developer hint", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		f.writeVersion("0.0.0")
		f.writeChecksumsRaw("")

		r := f.run("", "whoami")
		wantCode(t, r, 11)
		wantStderrContains(t, r, "make plugin-dev", "0.0.0")
		wantRequests(t, f.srv, 0)
		wantNothingInstalled(t, f, f.data)
	})

	t.Run("an http base that is not loopback is refused", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		f.base = "http://mirror.example.com/brigade"

		r := f.run("", "whoami")
		wantCode(t, r, 11)
		wantStderrContains(t, r, "release base must be https", f.base)
		wantRequests(t, f.srv, 0)
	})

	// The loopback exemption is a whole-host rule, not a prefix one. Written as `http://127.0.0.1*` and
	// `http://localhost*` — which is what plan 6.2 prints — the case arms also match any host that merely
	// BEGINS with a loopback name, so an attacker-controlled `127.0.0.1.evil.example` was accepted as
	// loopback and its release binary fetched over plaintext http. Both hosts below carry the test server's
	// own port, so a script that accepts them really would reach out; the request counter is what proves it
	// does not.
	for _, host := range []string{"127.0.0.1.evil.example", "localhost.attacker.net"} {
		t.Run("an http base whose host only starts with a loopback name is refused: "+host, func(t *testing.T) {
			t.Parallel()
			f := newFixture(t)
			_, port, _ := strings.Cut(f.srv.hostPort(), ":")
			f.base = "http://" + host + ":" + port

			r := f.run("", "whoami")
			wantCode(t, r, 11)
			wantStderrContains(t, r, "release base must be https", f.base)
			wantRequests(t, f.srv, 0)
			wantNothingInstalled(t, f, f.data)
		})
	}

	t.Run("an https base against the plain-http server fails the download", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		// The same listener, addressed as https. What this pins down is that the base is carried into the
		// fetch verbatim and an https:// base is never silently downgraded to the plain-http server behind
		// it: the listener must answer nothing at all, and nothing may be installed. (It is NOT a test of
		// curl's `--proto '=https'`: removing that flag leaves this case green, because an https request to
		// a plain-http listener fails in the TLS handshake either way. The flag is what stops an https base
		// from being followed to an http redirect, which needs a real certificate to exercise.)
		f.base = "https://" + f.srv.hostPort()

		r := f.run("", "whoami")
		wantCode(t, r, 9)
		wantStderrContains(t, r, "download failed", f.base+"/v"+fixtureVersion+"/"+assetName())
		wantRequests(t, f.srv, 0)
		wantNothingInstalled(t, f, f.data)
	})

	t.Run("an unsupported OS is refused before anything else", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		fake := filepath.Join(f.root, "fake-bin")
		writeExecutable(t, filepath.Join(fake, "uname"), "#!/bin/sh\necho 'Windows_NT x86_64'\n")
		f.path = fake + string(os.PathListSeparator) + f.path

		r := f.run("", "whoami")
		wantCode(t, r, 11)
		wantStderrContains(t, r, "unsupported OS")
		wantRequests(t, f.srv, 0)
	})

	t.Run("a symlink resolves to the plugin's own VERSION", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		link := filepath.Join(f.root, "local", "bin", "brigade")
		if err := os.MkdirAll(filepath.Dir(link), 0o700); err != nil {
			t.Fatalf("mkdir: %v", err)
		}
		if err := os.Symlink(f.script, link); err != nil {
			t.Fatalf("symlink: %v", err)
		}

		r := f.runAs(f.shell, link, "", "whoami")
		wantCode(t, r, 0)
		wantArgv(t, r, "whoami")
		// The cache name carries the version read through the symlink, so this is the assertion that the
		// script found the plugin's VERSION and not something beside the symlink.
		wantInstalled(t, f, f.data)
	})
}

// ---------------------------------------------------------------------------------------------------------
// the SessionStart hook: E0-8 correction 1

func TestBootstrapSessionStartHook(t *testing.T) {
	t.Parallel()
	f := newFixture(t)

	// The whole point of the E0-8 correction is that the hook does NOT wait for the download, and against a
	// loopback server that answers in microseconds that is unobservable: a fully synchronous hook returns in
	// 20 ms too. So the server holds its answer until the test releases it: a synchronous first use cannot
	// return while it is held; a detached one returns at once and leaves the cache file missing on the way out.
	release := f.srv.holdAnswers(t)

	p := f.cachePath(f.data)
	r := f.runHeld("", "hook", "session-start")
	wantCode(t, r, 0)
	if got := strings.TrimRight(r.stdout, "\n"); got != hookContextLine {
		t.Fatalf("stdout is %q, want exactly the context line %q", got, hookContextLine)
	}
	if _, err := os.Stat(p); err == nil {
		t.Fatalf("%s already existed when the hook returned, with the download still held: the hook waited for it", p)
	}
	release()

	// The install happens behind the hook, once the answer is released.
	waitForFile(t, p)
	if fi, err := os.Stat(p); err != nil {
		t.Fatal(err)
	} else if got := fi.Mode().Perm(); got != 0o755 {
		t.Fatalf("cached binary %s has mode %#o, want 0755", p, got)
	}
	wantNoTempFile(t, f, f.data)

	// The next SessionStart hook finds a warm cache and execs the binary itself, with no further request.
	second := f.run("", "hook", "session-start")
	wantCode(t, second, 0)
	wantArgv(t, second, "hook", "session-start")
	wantRequests(t, f.srv, 1)
}

// TestBootstrapSessionStartHookPreRelease pins the ordering the background branch depends on: every
// precondition is still checked synchronously, so `hook session-start` in the pre-release state fails loudly
// with exit 11 instead of returning 0 and losing the diagnostic inside a detached job.
func TestBootstrapSessionStartHookPreRelease(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	f.writeVersion("0.0.0")
	f.writeChecksumsRaw("")

	r := f.run("", "hook", "session-start")
	wantCode(t, r, 11)
	wantStderrContains(t, r, "make plugin-dev")
	if r.stdout != "" {
		t.Fatalf("stdout is %q, want nothing: a failed hook must not print the context line", r.stdout)
	}
	wantRequests(t, f.srv, 0)
	wantNothingInstalled(t, f, f.data)
}

// ---------------------------------------------------------------------------------------------------------
// every other hook on a cold cache: P5-18

// markerPath is the verdict the detached worker leaves beside the target when its install fails for good.
func (f *fixture) markerPath(dataHome string) string { return f.cachePath(dataHome) + ".failed" }

// plantMarker writes a marker as a worker would have, so a case can start from "the last install failed".
func (f *fixture) plantMarker(dataHome, line string) {
	f.t.Helper()
	if err := os.MkdirAll(f.cacheDir(dataHome), 0o700); err != nil {
		f.t.Fatalf("mkdir: %v", err)
	}
	if err := os.WriteFile(f.markerPath(dataHome), []byte(line), 0o600); err != nil {
		f.t.Fatalf("writing the marker: %v", err)
	}
}

// waitForFile polls until path exists. The deadline is a hang catcher, never a performance bound.
func waitForFile(t *testing.T, path string) {
	t.Helper()
	deadline := time.Now().Add(hangCatcher)
	for {
		if _, err := os.Stat(path); err == nil {
			return
		}
		if time.Now().After(deadline) {
			t.Fatalf("%s did not appear in time", path)
		}
		time.Sleep(20 * time.Millisecond)
	}
}

func wantAbsent(t *testing.T, path, what string) {
	t.Helper()
	if _, err := os.Lstat(path); err == nil {
		t.Fatalf("%s: %s exists", what, path)
	}
}

// wantSilentZero is the answer every cold-cache hook other than session-start gives while the worker is still
// running, or has never run: exit 0 with nothing on either stream, so the prompt costs nothing.
func wantSilentZero(t *testing.T, r result) {
	t.Helper()
	wantCode(t, r, 0)
	if r.stdout != "" || r.stderr != "" {
		t.Fatalf("stdout %q stderr %q, want nothing on either stream", r.stdout, r.stderr)
	}
}

// TestBootstrapHooksOnColdCache pins P5-18: the SessionStart worker is the only downloader a hook ever starts.
// `hook prompt` and `hook session-end` on a cold cache return at once without a request (E5 §3 measured the
// synchronous ones killed at their 5 s timeout, each re-downloading the asset); the worker's final failure is
// written to a marker that the next `hook prompt` reports once, on stderr, with the worker's exit code; a new
// SessionStart voids the verdict and any successful install removes it.
func TestBootstrapHooksOnColdCache(t *testing.T) {
	t.Parallel()

	for _, sub := range []string{"prompt", "session-end"} {
		t.Run("hook "+sub+" never downloads: exit 0, silent, no request", func(t *testing.T) {
			t.Parallel()
			f := newFixture(t)
			// The server would hold a download for ever: a hook that took the download path could not come
			// back silent with exit 0, and the request count is the complete witness that none was tried.
			f.srv.holdAnswers(t)
			r := f.runHeld("", "hook", sub)
			wantSilentZero(t, r)
			wantRequests(t, f.srv, 0)
			wantNothingInstalled(t, f, f.data)
		})
	}

	t.Run("a failed background download is reported once, by the next hook prompt, with exit 9", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		f.base = f.srv.URL + "/404" // a route the server answers 404: curl does not retry that
		r := f.run("", "hook", "session-start")
		wantCode(t, r, 0)
		if got := strings.TrimRight(r.stdout, "\n"); got != hookContextLine {
			t.Fatalf("stdout is %q, want exactly the context line %q", got, hookContextLine)
		}
		marker := f.markerPath(f.data)
		waitForFile(t, marker)
		wantNoTempFile(t, f, f.data)
		data, err := os.ReadFile(marker)
		if err != nil || !strings.HasPrefix(string(data), "9 download failed: ") {
			t.Fatalf("marker %q %v, want `9 download failed: …`", data, err)
		}
		// session-end never consumes the verdict: a user who never prompted again must still be told next time.
		wantSilentZero(t, f.run("", "hook", "session-end"))
		if _, err := os.Stat(marker); err != nil {
			t.Fatalf("hook session-end consumed the marker: %v", err)
		}
		p := f.run("", "hook", "prompt")
		wantCode(t, p, 9)
		if p.stdout != "" {
			t.Fatalf("stdout is %q, want nothing: the report goes to stderr, never into the model's context", p.stdout)
		}
		wantStderrContains(t, p,
			"Brigade: not installed: download failed: "+f.base+"/v"+fixtureVersion+"/"+assetName(),
			sha256hex(fakeRelease),
			f.cachePath(f.data),
			"Team messaging is off in this session; /clear or a new session retries the install",
		)
		if !strings.HasPrefix(p.stderr, "Brigade: not installed: download failed: ") {
			t.Fatalf("the fact and the cause must lead the line (the TUI cuts it after ~160-200 characters, measured): %q", p.stderr)
		}
		if strings.Count(p.stderr, "\n") != 1 {
			t.Fatalf("the report must be exactly one line: %q", p.stderr)
		}
		wantAbsent(t, marker, "the marker survived the report")
		// Told once: the next prompt, and the one after, cost nothing.
		wantSilentZero(t, f.run("", "hook", "prompt"))
		wantSilentZero(t, f.run("", "hook", "prompt"))
		wantRequests(t, f.srv, 1)
		wantNothingInstalled(t, f, f.data)
	})

	t.Run("a wrong checksum in the background is reported with exit 11 and installs nothing", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		f.base = f.srv.URL + "/bad" // the same asset name, different bytes
		r := f.run("", "hook", "session-start")
		wantCode(t, r, 0)
		marker := f.markerPath(f.data)
		waitForFile(t, marker)
		wantNoTempFile(t, f, f.data)
		wantAbsent(t, f.cachePath(f.data), "the impostor was installed")
		p := f.run("", "hook", "prompt")
		wantCode(t, p, 11)
		// The line names both sums: the committed one it expected and the impostor's it got.
		wantStderrContains(t, p, "Brigade: not installed: checksum mismatch for "+assetName(),
			"expected "+sha256hex(fakeRelease), "got "+sha256hex(wrongRelease))
		wantAbsent(t, marker, "the marker survived the report")
		wantSilentZero(t, f.run("", "hook", "prompt"))
		wantRequests(t, f.srv, 1)
		wantNothingInstalled(t, f, f.data)
	})

	t.Run("a new session start voids the old verdict before its worker runs, and a good install leaves none", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		release := f.srv.holdAnswers(t)
		f.plantMarker(f.data, "9 a verdict from an earlier session\n")
		r := f.runHeld("", "hook", "session-start")
		wantCode(t, r, 0)
		// Voided synchronously, by the hook itself: the worker's download is still held by the server, so a
		// prompt hook fired right after the SessionStart can never report a stale verdict.
		wantAbsent(t, f.markerPath(f.data), "the old verdict outlived the new session start")
		if _, err := os.Stat(f.cachePath(f.data)); err == nil {
			t.Fatal("the cache was already warm when the hook returned, with the download still held: the hook waited for it")
		}
		wantSilentZero(t, f.run("", "hook", "prompt")) // warming: nothing to say, nothing to download
		release()
		waitForFile(t, f.cachePath(f.data))
		wantInstalled(t, f, f.data)
		wantAbsent(t, f.markerPath(f.data), "a marker survived a successful install")
		p := f.run("", "hook", "prompt")
		wantCode(t, p, 0)
		wantArgv(t, p, "hook", "prompt")
		wantRequests(t, f.srv, 1)
	})

	t.Run("a stale marker never outlives a synchronous install", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		f.plantMarker(f.data, "11 a verdict from an earlier session\n")
		r := f.run("", "whoami")
		wantCode(t, r, 0)
		wantArgv(t, r, "whoami")
		wantInstalled(t, f, f.data)
		wantAbsent(t, f.markerPath(f.data), "a marker survived a successful install")
	})

	t.Run("a planted marker is reported by hook prompt with the code it names, and an unknown code becomes 9", func(t *testing.T) {
		t.Parallel()
		for _, tc := range []struct {
			line string
			code int
			want string
		}{
			{"11 checksum mismatch for x: refusing to install\n", 11, "checksum mismatch for x"},
			{"9 download failed: nowhere\n", 9, "download failed: nowhere"},
			{"77 not a bootstrap code\n", 9, "not a bootstrap code"},
			{"9\n", 9, "unknown reason"},
		} {
			f := newFixture(t)
			f.plantMarker(f.data, tc.line)
			p := f.run("", "hook", "prompt")
			wantCode(t, p, tc.code)
			wantStderrContains(t, p, "Brigade: not installed: "+tc.want)
			wantAbsent(t, f.markerPath(f.data), "the marker survived the report")
			wantRequests(t, f.srv, 0)
		}
	})

	t.Run("any other hook argv keeps the synchronous path", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		f.plantMarker(f.data, "9 never reported: only hook prompt reports\n")
		r := f.run("", "hook", "status", "--verbose")
		wantCode(t, r, 0)
		wantArgv(t, r, "hook", "status", "--verbose")
		wantRequests(t, f.srv, 1)
		wantInstalled(t, f, f.data)
		wantAbsent(t, f.markerPath(f.data), "a marker survived a successful install")
	})

	t.Run("the pointer file wins for hooks too", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		dev := filepath.Join(f.root, "dev", "brigade")
		writeExecutable(t, dev, "#!/bin/sh\necho DEV \"$@\"\n")
		writeExecutable(t, filepath.Join(f.config, "brigade", "dev-binary"), dev+"\n")
		f.plantMarker(f.data, "9 never reported: the pointer comes first\n")
		for _, sub := range []string{"session-start", "prompt", "session-end"} {
			r := f.run("", "hook", sub)
			wantCode(t, r, 0)
			if got := strings.TrimRight(r.stdout, "\n"); got != "DEV hook "+sub {
				t.Fatalf("stdout is %q, want %q", got, "DEV hook "+sub)
			}
		}
		wantRequests(t, f.srv, 0)
		if _, err := os.Stat(f.markerPath(f.data)); err != nil {
			t.Fatalf("the pointer path touched the marker: %v", err)
		}
	})

	t.Run("a warm cache execs every hook with no request", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		wantCode(t, f.run("", "whoami"), 0)
		wantRequests(t, f.srv, 1)
		for _, sub := range []string{"session-start", "prompt", "session-end"} {
			r := f.run("", "hook", sub)
			wantCode(t, r, 0)
			wantArgv(t, r, "hook", sub)
		}
		wantRequests(t, f.srv, 1)
	})

	t.Run("the pre-release state still fails every hook loudly", func(t *testing.T) {
		t.Parallel()
		f := newFixture(t)
		f.writeVersion("0.0.0")
		f.writeChecksumsRaw("")
		for _, sub := range []string{"prompt", "session-end"} {
			r := f.run("", "hook", sub)
			wantCode(t, r, 11)
			wantStderrContains(t, r, "make plugin-dev")
		}
		wantRequests(t, f.srv, 0)
	})
}

// ---------------------------------------------------------------------------------------------------------
// syntax, and the second shell

func TestBootstrapSyntax(t *testing.T) {
	t.Parallel()
	script := filepath.Join(testutil.RepoRoot(t), "plugin", "bin", "brigade")

	for _, tc := range []struct {
		tool string
		args []string
	}{
		{"sh", []string{"-n"}},
		{"bash", []string{"-n"}},
		{"zsh", []string{"-n"}},
		{"dash", []string{"-n"}},
		{"shellcheck", []string{"-s", "sh"}},
	} {
		t.Run(tc.tool, func(t *testing.T) {
			t.Parallel()
			bin, err := exec.LookPath(tc.tool)
			if err != nil {
				if tc.tool == "sh" {
					t.Fatalf("no sh on PATH: %v", err)
				}
				t.Skipf("%s is not installed on this host; CI enforces shellcheck through make plugin-check", tc.tool)
			}
			//nolint:gosec // G204: a looked-up tool name from the fixed table above and a fixed script path
			cmd := exec.CommandContext(t.Context(), bin, append(append([]string{}, tc.args...), script)...)
			if out, err := cmd.CombinedOutput(); err != nil {
				t.Fatalf("%s %v %s failed: %v\n%s", tc.tool, tc.args, script, err, out)
			}
		})
	}
}

func TestBootstrapUnderDash(t *testing.T) {
	t.Parallel()
	dash, err := exec.LookPath("dash")
	if err != nil {
		t.Skip("dash is not installed on this host; the busybox ash leg is scripts/ci/bootstrap-alpine.sh")
	}
	f := newFixture(t)
	f.shell = dash

	r := f.run("", "sessions")
	wantCode(t, r, 0)
	wantArgv(t, r, "sessions")
	wantRequests(t, f.srv, 1)
	wantInstalled(t, f, f.data)
}
