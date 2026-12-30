package commands

import (
	"encoding/json/v2"
	"errors"
	"os"
	"path/filepath"
	"reflect"
	"runtime"
	"slices"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/protocol"
)

// The tests of the page's opener (work item 548, ADR 0042). No test
// starts a browser: TestMain puts testPageOpens in place of the package's
// opener, and a test that counts the calls sets Deps.OpenPage.

// pageOpenRecorder stands in for the package's opener in every test.
type pageOpenRecorder struct {
	mu    sync.Mutex
	paths []string
}

// testPageOpens is the opener TestMain sets for the whole package.
var testPageOpens pageOpenRecorder

func (r *pageOpenRecorder) open(path string, _ []string) error {
	r.mu.Lock()
	defer r.mu.Unlock()
	r.paths = append(r.paths, path)
	return nil
}

func (r *pageOpenRecorder) opened(path string) int {
	r.mu.Lock()
	defer r.mu.Unlock()
	n := 0
	for _, p := range r.paths {
		if p == path {
			n++
		}
	}
	return n
}

// TestNoTestOpensABrowser holds the package's guard: the opener of an
// invocation that sets no Deps.OpenPage is the recorder of TestMain, not
// the function that starts the platform's program.
func TestNoTestOpensABrowser(t *testing.T) {
	t.Parallel()
	if reflect.ValueOf(openPage).Pointer() == reflect.ValueOf(startPageOpener).Pointer() {
		t.Fatal("the package's opener is the real one: TestMain must replace it, or a test starts a browser")
	}
	f := newFixture(t)
	folder := f.withBoard(t)
	f.workItem(t, WorkItemOptions{}, "One", "add")
	got := f.workItem(t, WorkItemOptions{}, "", "page")
	want := filepath.Join(f.stateDir, PagesDir, "board-"+filepath.Base(folder)+".html")
	if n := testPageOpens.opened(want); n != 1 {
		t.Fatalf("the recorder of TestMain saw %d calls for %s, want 1", n, want)
	}
	if !strings.HasSuffix(got, "; "+WorkItemPageOpened+"\n") {
		t.Fatalf("page = %q, want the line of an opened page", got)
	}
}

// pageRun runs `work-item page` with an opener that records its calls
// and answers with fail, and returns stdout, stderr, the calls and the
// page's default path.
func pageRun(t *testing.T, opts WorkItemOptions, jsonForm bool, fail error) (out, errOut string, calls []string, path string) {
	t.Helper()
	f := newFixture(t)
	folder := f.withBoard(t)
	f.workItem(t, WorkItemOptions{}, "One", "add")
	if opts.Out != "" {
		opts.Out = filepath.Join(f.dirs.Root, opts.Out)
	}
	inv := f.inv(f.sessionEnv(), "", "page")
	inv.JSON = jsonForm
	inv.Deps.OpenPage = func(p string) error {
		calls = append(calls, p)
		return fail
	}
	f.out.Reset()
	f.errb.Reset()
	if err := WorkItem(inv, opts); err != nil {
		t.Fatalf("work-item page: %v", err)
	}
	return f.out.String(), f.errb.String(), calls, filepath.Join(f.stateDir, PagesDir, "board-"+filepath.Base(folder)+".html")
}

// pageOpened is the `opened` member of a --json result.
func pageOpened(t *testing.T, out string) bool {
	t.Helper()
	var env struct {
		Result workItemPageResult `json:"result"`
	}
	if err := json.Unmarshal([]byte(out), &env); err != nil {
		t.Fatalf("--json: %v: %s", err, out)
	}
	return env.Result.Opened
}

// TestWorkItemPageOpensThePage: the command gives the page it wrote to
// the opener one time, by its path, and its line of counts says so;
// --json says it in `opened`. Nothing goes to stderr.
func TestWorkItemPageOpensThePage(t *testing.T) {
	t.Parallel()
	out, errOut, calls, path := pageRun(t, WorkItemOptions{}, false, nil)
	if !slices.Equal(calls, []string{path}) {
		t.Fatalf("the opener's calls = %q, want one with %s", calls, path)
	}
	want := "wrote: " + fileURL(path) + "\n" +
		"the Brigade Board as one read-only page: 1 open and 0 closed work items in 3 lists; the command asked your default browser to open it, and where no tab shows, copy the address above into the browser you use; a session of this team on this machine writes it again at its heartbeat when the board changes, and it reloads itself\n"
	if out != want || errOut != "" {
		t.Fatalf("page =\n%s\nwant\n%s\nstderr %q, want none", out, want, errOut)
	}
	out, _, calls, _ = pageRun(t, WorkItemOptions{}, true, nil)
	if len(calls) != 1 || !pageOpened(t, out) || !strings.Contains(out, PageOpenedNote) {
		t.Fatalf("--json: %d calls and %s, want one call, opened true and what that says", len(calls), out)
	}
}

// TestWorkItemPageDoesNotOpen: --no-open writes the page and opens
// nothing, and so does --out, with or without --no-open: a member who
// names a file wants the file. The line of counts keeps its words, and
// --json says `opened` false.
func TestWorkItemPageDoesNotOpen(t *testing.T) {
	t.Parallel()
	for _, c := range []struct {
		name string
		opts WorkItemOptions
	}{
		{"--no-open", WorkItemOptions{NoOpen: true}},
		{"--out", WorkItemOptions{Out: "board.html"}},
		{"--out and --no-open", WorkItemOptions{Out: "board.html", NoOpen: true}},
	} {
		// The page under the state directory is written again by a session's
		// watcher (ADR 0047); a page --out named only by the command.
		next := WorkItemPageOutIt
		if c.opts.Out == "" {
			next = WorkItemPageOpenIt
		}
		out, errOut, calls, _ := pageRun(t, c.opts, false, nil)
		if len(calls) != 0 {
			t.Errorf("%s: the opener's calls = %q, want none", c.name, calls)
		}
		if !strings.HasPrefix(out, "wrote: file:") || !strings.HasSuffix(out, "; "+next+"\n") || errOut != "" {
			t.Errorf("%s: page = %q, stderr %q", c.name, out, errOut)
		}
		out, _, calls, _ = pageRun(t, c.opts, true, nil)
		if len(calls) != 0 || pageOpened(t, out) || strings.Contains(out, PageOpenedNote) {
			t.Errorf("%s --json: %d calls and %s, want no call and opened false", c.name, len(calls), out)
		}
	}
}

// TestWorkItemPageOpenerFails: an opener that cannot be started is one
// line on stderr with the reason, on one line whatever the error holds.
// The page is written, stdout has its two lines with the words of a page
// that was not opened, and the command succeeds.
func TestWorkItemPageOpenerFails(t *testing.T) {
	t.Parallel()
	out, errOut, calls, path := pageRun(t, WorkItemOptions{}, false, errors.New("xdg-open is not on PATH\nsecond line"))
	if len(calls) != 1 {
		t.Fatalf("the opener's calls = %q, want one", calls)
	}
	if want := WorkItemPageNotOpened + "xdg-open is not on PATH second line\n"; errOut != want {
		t.Fatalf("stderr = %q, want %q", errOut, want)
	}
	want := "wrote: " + fileURL(path) + "\n" +
		"the Brigade Board as one read-only page: 1 open and 0 closed work items in 3 lists; open it in a browser; a session of this team on this machine writes it again at its heartbeat when the board changes, and it reloads itself\n"
	if out != want {
		t.Fatalf("page =\n%s\nwant\n%s", out, want)
	}
	out, errOut, _, _ = pageRun(t, WorkItemOptions{}, true, errors.New("no"))
	if pageOpened(t, out) || errOut != WorkItemPageNotOpened+"no\n" {
		t.Fatalf("--json: %s and stderr %q, want opened false and the one line", out, errOut)
	}
}

// TestWorkItemNoOpenIsOfPage: --no-open belongs to page alone.
func TestWorkItemNoOpenIsOfPage(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	f.withBoard(t)
	err := WorkItem(f.inv(f.sessionEnv(), "", "list"), WorkItemOptions{NoOpen: true})
	var perr *protocol.Error
	if !errors.As(err, &perr) || perr.Code != protocol.CodeUsage || !strings.Contains(perr.Message, "takes no --no-open") {
		t.Fatalf("list --no-open: %v, want a usage refusal that names the flag", err)
	}
}

// TestWorkItemPageOpenerOfEachPlatform holds the argument array of each
// platform on every platform: macOS's own program on the path, or on the
// browser itself where that is Chrome or Edge, xdg-open
// from PATH on the address, and rundll32 under SystemRoot on the address,
// with no shell in any of them; and the reason of a machine that has no
// program.
func TestWorkItemPageOpenerOfEachPlatform(t *testing.T) {
	t.Parallel()
	const path, address = "/home/a/b c.html", "file:///home/a/b%20c.html"
	env := func(vars map[string]string) func(string) string {
		return func(name string) string { return vars[name] }
	}
	found := func(name string) (string, bool) { return "/usr/bin/" + name, true }
	missing := func(string) (string, bool) { return "", false }
	const chrome = "/Applications/Google Chrome.app"
	for _, c := range []struct {
		name     string
		goos     string
		getenv   func(string) string
		lookPath func(string) (string, bool)
		browser  darwinBrowser
		want     []string
		why      string
	}{
		{name: "macOS, a browser nobody could name", goos: "darwin", lookPath: missing, want: []string{"/usr/bin/open", path}},
		{name: "macOS, Safari", goos: "darwin", lookPath: missing, browser: darwinBrowser{"com.apple.Safari", "/Applications/Safari.app"}, want: []string{"/usr/bin/open", path}},
		{name: "macOS, Chrome", goos: "darwin", lookPath: missing, browser: darwinBrowser{"com.google.Chrome", chrome},
			want: []string{"/usr/bin/open", "-n", "-a", chrome, "--args", address}},
		{name: "macOS, Edge", goos: "darwin", lookPath: missing, browser: darwinBrowser{"com.microsoft.edgemac", "/Applications/Microsoft Edge.app"},
			want: []string{"/usr/bin/open", "-n", "-a", "/Applications/Microsoft Edge.app", "--args", address}},
		{name: "macOS, Chrome's beta", goos: "darwin", lookPath: missing, browser: darwinBrowser{"com.google.Chrome.beta", chrome},
			want: []string{"/usr/bin/open", "-n", "-a", chrome, "--args", address}},
		{name: "macOS, Chrome's dev", goos: "darwin", lookPath: missing, browser: darwinBrowser{"com.google.Chrome.dev", chrome},
			want: []string{"/usr/bin/open", "-n", "-a", chrome, "--args", address}},
		{name: "macOS, Chrome's canary", goos: "darwin", lookPath: missing, browser: darwinBrowser{"com.google.Chrome.canary", chrome},
			want: []string{"/usr/bin/open", "-n", "-a", chrome, "--args", address}},
		{name: "macOS, Edge's beta", goos: "darwin", lookPath: missing, browser: darwinBrowser{"com.microsoft.edgemac.Beta", chrome},
			want: []string{"/usr/bin/open", "-n", "-a", chrome, "--args", address}},
		{name: "macOS, Edge's dev", goos: "darwin", lookPath: missing, browser: darwinBrowser{"com.microsoft.edgemac.Dev", chrome},
			want: []string{"/usr/bin/open", "-n", "-a", chrome, "--args", address}},
		{name: "macOS, Edge's canary", goos: "darwin", lookPath: missing, browser: darwinBrowser{"com.microsoft.edgemac.Canary", chrome},
			want: []string{"/usr/bin/open", "-n", "-a", chrome, "--args", address}},
		{name: "macOS, Chrome at no full path", goos: "darwin", lookPath: missing, browser: darwinBrowser{"com.google.Chrome", "Google Chrome.app"}, want: []string{"/usr/bin/open", path}},
		{name: "Linux", goos: "linux", lookPath: found, want: []string{"/usr/bin/xdg-open", address}},
		{name: "Linux with no xdg-open", goos: "linux", lookPath: missing, why: WhyNoOpenerLinux},
		{name: "Windows", goos: "windows", getenv: env(map[string]string{"SystemRoot": `C:\Windows`}), lookPath: missing,
			want: []string{`C:\Windows\System32\rundll32.exe`, "url.dll,FileProtocolHandler", address}},
		{name: "Windows, a SystemRoot that ends in a separator", goos: "windows", getenv: env(map[string]string{"SystemRoot": `D:\WINNT\`}), lookPath: missing,
			want: []string{`D:\WINNT\System32\rundll32.exe`, "url.dll,FileProtocolHandler", address}},
		{name: "Windows with no SystemRoot", goos: "windows", lookPath: missing, why: WhyNoOpenerWindows},
		{name: "Windows, a relative SystemRoot", goos: "windows", getenv: env(map[string]string{"SystemRoot": `.`}), lookPath: missing, why: WhyNoOpenerWindows},
		{name: "Windows, a SystemRoot with no drive", goos: "windows", getenv: env(map[string]string{"SystemRoot": `win\dir`}), lookPath: missing, why: WhyNoOpenerWindows},
		{name: "Windows, a SystemRoot relative to a drive's directory", goos: "windows", getenv: env(map[string]string{"SystemRoot": `C:win`}), lookPath: missing, why: WhyNoOpenerWindows},
		{name: "Windows, a SystemRoot that is a drive", goos: "windows", getenv: env(map[string]string{"SystemRoot": `C:\`}), lookPath: missing,
			want: []string{`C:\System32\rundll32.exe`, "url.dll,FileProtocolHandler", address}},
		{name: "another system", goos: "plan9", lookPath: found, why: WhyNoOpenerOS},
	} {
		getenv := c.getenv
		if getenv == nil {
			getenv = env(nil)
		}
		browser := func() darwinBrowser {
			if c.goos != "darwin" {
				t.Errorf("%s: macOS's question about the browser was asked", c.name)
			}
			return c.browser
		}
		argv, why := pageOpener(c.goos, path, address, getenv, c.lookPath, browser)
		if !slices.Equal(argv, c.want) || why != c.why {
			t.Errorf("%s: %q %q, want %q %q", c.name, argv, why, c.want, c.why)
		}
		for _, a := range argv {
			if base := strings.ToLower(filepath.Base(strings.ReplaceAll(a, `\`, "/"))); base == "sh" || base == "cmd.exe" || base == "cmd" || base == "powershell.exe" {
				t.Errorf("%s: the argument array names a shell: %q", c.name, argv)
			}
		}
	}
}

// TestDarwinBrowser reads the answer of macOS, and on a Mac asks for it:
// the question opens nothing.
func TestDarwinBrowser(t *testing.T) {
	t.Parallel()
	chrome := darwinBrowser{"com.google.Chrome", "/Applications/Google Chrome.app"}
	for answer, want := range map[string]darwinBrowser{
		"com.google.Chrome\n/Applications/Google Chrome.app\n": chrome,
		"com.google.Chrome\n/Applications/Google Chrome.app":   chrome,
		"":                              {},
		"\n":                            {},
		"com.google.Chrome\n":           {},
		"com.google.Chrome\n/a\n/b\n":   {},
		"execution error: no such file": {},
	} {
		if got := darwinBrowserFrom(answer); got != want {
			t.Errorf("%q: %+v, want %+v", answer, got, want)
		}
	}
	if runtime.GOOS != "darwin" {
		return
	}
	page := filepath.Join(t.TempDir(), "a page's name.html")
	if err := os.WriteFile(page, []byte("<title>a page</title>"), 0o600); err != nil {
		t.Fatal(err)
	}
	// A busy machine can take longer than somebody who waits for a page is
	// to wait, so the limit here is only for a program that hangs.
	const within = 2 * time.Minute
	got := darwinBrowserOf(page, os.Environ(), within)
	if got.id == "" || !filepath.IsAbs(got.path) {
		t.Errorf("macOS says that %+v opens a page, want an application", got)
	}
	// The command goes by that answer.
	want := []string{"/usr/bin/open", page}
	if slices.Contains(darwinOwnWindow, got.id) {
		want = []string{"/usr/bin/open", "-n", "-a", got.path, "--args", fileURL(page)}
	}
	if argv, _ := pageOpenerHere(page, os.Environ(), within); !slices.Equal(argv, want) {
		t.Errorf("on this Mac: %q, want %q", argv, want)
	}
}

// TestWorkItemPageOpenerEnv: the opener's environment is built from
// scratch. It has what a browser on a desktop needs, and it has neither
// the session's messaging token, nor a BRIGADE_* variable, nor another
// tool's key.
func TestWorkItemPageOpenerEnv(t *testing.T) {
	t.Parallel()
	keep := []string{
		"PATH=/usr/bin", "HOME=/home/a", "LANG=en_US.UTF-8", "XDG_RUNTIME_DIR=/run/user/1000", "XDG_CURRENT_DESKTOP=GNOME",
		"DISPLAY=:0", "WAYLAND_DISPLAY=wayland-0", "XAUTHORITY=/home/a/.Xauthority", "DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus",
		"ProgramFiles=C:\\Program Files", "USERNAME=a",
	}
	drop := []string{
		envMessagingToken + "=" + msgTok, "BRIGADE_PROFILE=alpha", "BRIGADE_STATE_DIR=/x", "ANTHROPIC_API_KEY=k", "GITHUB_TOKEN=t",
		"BROWSER=/tmp/any-program", "LD_PRELOAD=/tmp/x.so", "CLAUDE_PID=1",
	}
	got := pageOpenerEnv(append(slices.Clone(keep), drop...))
	for _, entry := range keep {
		name, value, _ := strings.Cut(entry, "=")
		if adapterkit.Getenv(got, name) != value {
			t.Errorf("the opener's environment has no %s", entry)
		}
	}
	for _, entry := range drop {
		if name, _, _ := strings.Cut(entry, "="); adapterkit.Getenv(got, name) != "" {
			t.Errorf("the opener's environment has %s", name)
		}
	}
	if len(got) != len(keep) {
		t.Errorf("the opener's environment = %q, want the %d entries kept and no other", got, len(keep))
	}
}

// TestWorkItemPageOpenerEnvKeepsOnlyASocketBus: the opener gets the
// session bus's address only when every address in it is a Unix socket.
// D-Bus's `unixexec:` transport starts the program its address names, so
// a value with any other transport stays out, whole.
func TestWorkItemPageOpenerEnvKeepsOnlyASocketBus(t *testing.T) {
	t.Parallel()
	for _, tc := range []struct {
		value string
		kept  bool
	}{
		{"unix:path=/run/user/1000/bus", true},
		{"unix:abstract=/tmp/dbus-a,guid=1;unix:path=/run/user/1000/bus", true},
		{"unixexec:path=/tmp/any-program", false},
		{"unix:path=/run/user/1000/bus;unixexec:path=/tmp/any-program", false},
		{"unixexec:path=/tmp/any-program;unix:path=/run/user/1000/bus", false},
		{"tcp:host=127.0.0.1,port=1", false},
		{"autolaunch:", false},
		{"unix:path=/run/user/1000/bus;", false},
		{" unix:path=/run/user/1000/bus", false},
	} {
		got := adapterkit.Getenv(pageOpenerEnv([]string{"PATH=/usr/bin", "DBUS_SESSION_BUS_ADDRESS=" + tc.value}), "DBUS_SESSION_BUS_ADDRESS")
		if tc.kept && got != tc.value {
			t.Errorf("%q: the opener's environment has %q, want the value", tc.value, got)
		}
		if !tc.kept && got != "" {
			t.Errorf("%q: the opener's environment has %q, want none", tc.value, got)
		}
	}
}
