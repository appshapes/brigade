//go:build !windows

package ci_test

// The curl calls of Brigade's own scripts start with -q (work item 550). Without it curl reads the .curlrc of
// whoever runs the script, and a line there (`verbose`, `trace-ascii`) prints a credential the script sends
// from a header file, or (a proxy) sends the request through another host. `dump-header` writes only the
// headers curl receives, so it printed none of them. curl takes -q
// only as its first argument. Three things hold it: every script under scripts/ and scripts/ci/ that calls
// curl puts -q first (read from the scripts), every call the curl stand-ins of the script tests record starts
// with -q (curlCallsStartWithQ, called by those tests), and the real curl, given a .curlrc with trace lines,
// prints the credential of one script's run nowhere.

import (
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"strconv"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/testutil"
)

// curlCommand finds curl in a command's place on a line: at its start, or after `$(`, `{`, `;`, `&&`, `||`
// or `|`. `command -v curl` and `for tool in curl` are not calls and do not match.
var curlCommand = regexp.MustCompile(`(?:^|\$\(|[{;|&])\s*curl\s+(\S+)`)

// The seven scripts work item 550 changed: each must still call curl, so that the scan below is not vacuous
// for any of them.
var curlScripts = []string{
	"scripts/gateway-install.sh",
	"scripts/slack-gateway-install.sh",
	"scripts/backend-settings.sh",
	"scripts/mail-connector-check.sh",
	"scripts/gateway-senders.sh",
	"scripts/ci/send-release-notes.sh",
	"scripts/ci/keepalive.sh",
}

// curlCalls returns, for each curl call of a script outside its comments, the line number and the first
// argument.
func curlCalls(text string) (calls [][2]string) {
	for i, line := range strings.Split(text, "\n") {
		if strings.HasPrefix(strings.TrimSpace(line), "#") {
			continue
		}
		for _, m := range curlCommand.FindAllStringSubmatch(line, -1) {
			calls = append(calls, [2]string{strconv.Itoa(i + 1), m[1]})
		}
	}
	return calls
}

func TestEveryCurlCallOfTheScriptsStartsWithQ(t *testing.T) {
	t.Parallel()
	root := testutil.RepoRoot(t)
	var scripts []string
	for _, dir := range []string{"scripts", filepath.Join("scripts", "ci")} {
		found, err := filepath.Glob(filepath.Join(root, dir, "*.sh"))
		if err != nil {
			t.Fatal(err)
		}
		scripts = append(scripts, found...)
	}
	calls := map[string]int{}
	for _, path := range scripts {
		raw, err := os.ReadFile(path) //nolint:gosec // G304: the repository's own scripts
		if err != nil {
			t.Fatal(err)
		}
		rel, _ := filepath.Rel(root, path)
		for _, c := range curlCalls(string(raw)) {
			calls[rel]++
			if c[1] != "-q" {
				t.Errorf("%s:%s: a curl call starts with %q; -q must be its first argument, or curl reads the "+
					"runner's .curlrc", rel, c[0], c[1])
			}
		}
	}
	for _, rel := range curlScripts {
		if calls[rel] == 0 {
			t.Errorf("%s calls curl nowhere this test can see: the scan is vacuous for it", rel)
		}
	}
	// The scan itself: a call it must find, in each place a script puts one.
	for _, line := range []string{
		`curl -sS x`, `  x=$(curl -sS x)`, `f() { curl -sS x; }`, `a || curl -sS x`, `a | curl -sS x`, `a; curl -sS x`,
	} {
		if c := curlCalls(line); len(c) != 1 || c[0][1] != "-sS" {
			t.Errorf("the scan does not see the call in %q: %v", line, c)
		}
	}
	for _, line := range []string{`command -v curl >/dev/null`, `for tool in curl jq; do`, `# curl -sS x`} {
		if c := curlCalls(line); len(c) != 0 {
			t.Errorf("the scan takes %q for a call: %v", line, c)
		}
	}
}

// curlCallsStartWithQ holds that every curl call a stand-in recorded (its ARGV lines, keepaliveShim's form and
// the gateway installer's) began with -q.
func curlCallsStartWithQ(r reporter, record string) {
	r.Helper()
	for _, line := range strings.Split(record, "\n") {
		if strings.HasPrefix(line, "ARGV") && !strings.HasPrefix(line, "ARGV\t-q\t") {
			r.Errorf("a curl call did not start with -q, so it read the runner's .curlrc:\n%s", line)
		}
	}
}

// TestACurlrcPrintsNoCredential runs keepalive.sh, which sends a bearer from a header file, with the real curl
// and a .curlrc that asks for a trace of every request, verbose output and a dump of the headers it receives.
// None of them is written, and the token is in no output. The same .curlrc read by a curl call without -q writes the header into the trace: the
// control that shows the .curlrc is read where it was put.
func TestACurlrcPrintsNoCredential(t *testing.T) {
	t.Parallel()
	realCurl, err := exec.LookPath("curl")
	if err != nil {
		t.Skipf("curl is not on PATH (%v)", err)
	}
	script := filepath.Join(testutil.RepoRoot(t), keepaliveScriptRel)
	root := t.TempDir()
	home := filepath.Join(root, ".home")
	if err := os.MkdirAll(home, 0o700); err != nil {
		t.Fatal(err)
	}
	trace, dump := filepath.Join(root, "trace.txt"), filepath.Join(root, "headers.txt")
	curlrc := "verbose\ntrace-ascii = \"" + trace + "\"\ndump-header = \"" + dump + "\"\n"
	if err := os.WriteFile(filepath.Join(home, ".curlrc"), []byte(curlrc), 0o600); err != nil {
		t.Fatal(err)
	}

	// The control: curl without -q, from this home, sends a made-up credential from a header file.
	ks := newKeepaliveServer(t)
	hdr := filepath.Join(root, "control.h")
	if err := os.WriteFile(hdr, []byte("Authorization: Bearer "+keepaliveFakeToken+"\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	//nolint:gosec // G204: the real curl, a header file and a local server's address
	control := exec.CommandContext(t.Context(), realCurl, "-sS", "-o", os.DevNull, "-H", "@"+hdr, ks.url+"/auth/v1/health")
	control.Env = []string{"HOME=" + home, "PATH=" + os.Getenv("PATH")}
	out, err := control.CombinedOutput()
	if err != nil {
		t.Fatalf("the control's curl: %v\n%s", err, out)
	}
	raw, err := os.ReadFile(trace) //nolint:gosec // G304: this test's own file
	if err != nil || !strings.Contains(string(raw), keepaliveFakeToken) {
		t.Fatalf("the control: a curl without -q did not write the credential into the .curlrc's trace (%v); "+
			"the test below would prove nothing", err)
	}
	if err := os.Remove(trace); err != nil {
		t.Fatal(err)
	}
	_ = os.Remove(dump)

	// The script, on the real curl through the recording stand-in, from the same home.
	dir, record := keepaliveShim(t, root)
	env := baseEnv(t, home, append([]string{"PATH=" + dir}, keepaliveVars(ks.url)...)...)
	res := runScriptAt(t, script, root, env)
	if res.code != 0 {
		t.Fatalf("keepalive.sh: exit %d\nstdout: %s\nstderr: %s", res.code, res.stdout, res.stderr)
	}
	if n := len(ks.seen()); n < 4 {
		t.Fatalf("the local server saw %d requests, want the script's four", n)
	}
	shim, err := os.ReadFile(record) //nolint:gosec // G304: this test's own file
	if err != nil {
		t.Fatal(err)
	}
	curlCallsStartWithQ(t, string(shim))
	keepaliveAbsent(t, "the script's output", res.all(), keepaliveFakeToken, keepaliveFakeKey)
	for _, f := range []string{trace, dump} {
		if _, err := os.Stat(f); !os.IsNotExist(err) {
			raw, _ := os.ReadFile(f) //nolint:gosec // G304: this test's own file
			t.Errorf("the .curlrc's %s was written during the script's run: %v\n%s", filepath.Base(f), err, raw)
		}
	}
}
