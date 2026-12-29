//go:build !windows

// A server is updated by one script, which every operator can use and which leaves a server running whatever happens
// (work item 746, ADR 0113): scripts/server-update.sh and the part of it that runs on the machine. Both are run for
// real, against stand-ins for systemd, the server and the release's page.
package ci_test

import (
	"crypto/sha256"
	"encoding/hex"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/testutil"
)

const serverUpdateRel = "scripts/server-update.sh"

// operated is a machine with a server of 1.0.0 on it, and a page with releases. A server is a program whose second
// line says how it behaves: `good` answers on a directory that is not spoiled, `bad` never answers, and `spoiler`
// never answers and leaves the directory so that no other does.
type operated struct {
	*deployStub
	root string
}

func newOperated(t *testing.T, more ...string) operated {
	t.Helper()
	needPrograms(t, "gzip", "tar", "shasum", "awk")
	o := operated{deployStub: newDeployStub(t, map[string]string{
		"systemctl": `for a in "$@"; do case $a in
start) echo start >>"$d/calls"; rm -f "$d/up"
  if grep -q '^# spoiler' "$d/m/server"; then echo spoiled >"$d/m/data/log"; fi
  if grep -q '^# good' "$d/m/server" && ! grep -q spoiled "$d/m/data/log"; then sh "$d/m/server" | sed 's/.* //' >"$d/up"; fi ;;
stop) echo stop >>"$d/calls"; rm -f "$d/up" ;;
esac; done
`,
		"systemd-run": `while [ "$1" != sh ]; do shift; done; "$@" || exit 0` + "\n",
		"uname":       "echo x86_64\n",
		"sha256sum":   `exec shasum -a 256 "$@"` + "\n",
		"dd":          `for a in "$@"; do case $a in of=*) exec cat >"${a#of=}" ;; esac; done` + "\n",
		"tar": `[ "$1" != --sparse ] || shift
if [ -e "$d/no-tar" ]; then exit 1; fi
exec /usr/bin/tar "$@"
`,
		"curl": `out=/dev/stdout; url=
while [ $# -gt 0 ]; do case $1 in -o) out=$2; shift ;; http*) url=$1 ;; esac; shift; done
case $url in
*/v1/info) [ -s "$d/up" ] || exit 7; printf '{"ok":true,"result":{"server":{"name":"brigade-server","version":"%s"}}}' "$(cat "$d/up")" ;;
*) cp "$d/page/${url#https://releases.test/}" "$out" 2>/dev/null || exit 22 ;;
esac
`,
		"brigade": `cat "$d/decisions/$3-$4" 2>/dev/null || exit 1` + "\n",
	})}
	o.root = o.path("m")
	o.write("m/data/log", "a team's messages\n")
	o.write("m/other.json", "{}\n")
	if err := os.MkdirAll(o.path("m/backups"), 0o700); err != nil {
		t.Fatal(err)
	}
	testutil.WriteExecutable(t, o.path("m/server"), []byte(serverThat("1.0.0", "good")))
	o.write("target", strings.Join(append([]string{
		"reach=here", "units=user", "public=https://brigade.test", "binary=" + o.path("m/server"),
		"data=" + o.path("m/data"), "backups=" + o.path("m/backups"), "also=" + o.path("m/other.json"), "wait=2",
	}, more...), "\n")+"\n")
	if r := o.run("systemctl", "", nil, "start"); r.code != 0 {
		t.Fatal(r.stderr)
	}
	return o
}

func serverThat(version, how string) string {
	return "#!/bin/sh\n# " + how + "\necho 'brigade-server " + version + "'\n"
}

// release puts a version on the releases' page.
func (o operated) release(version, how string) {
	file := "brigade-server_" + version + "_linux_amd64"
	sum := sha256.Sum256([]byte(serverThat(version, how)))
	o.write("page/v"+version+"/"+file, serverThat(version, how))
	o.write("page/v"+version+"/checksums.txt", hex.EncodeToString(sum[:])+"  "+file+"\n")
}

func (o operated) update(args ...string) result {
	o.t.Helper()
	return o.run(filepath.Join(testutil.RepoRoot(o.t), serverUpdateRel), "", []string{
		"BRIGADE_SERVER_TARGET=" + o.path("target"), "BRIGADE_RELEASES=https://releases.test",
	}, args...)
}

// holds fails unless the server answers as version, on data that says want.
func (o operated) holds(r result, version, want string) {
	o.t.Helper()
	if got := strings.TrimSpace(o.read("up")); got != version {
		o.t.Errorf("the server answers as %q, want %q\n%s%s", got, version, r.stdout, r.stderr)
	}
	if got := strings.TrimSpace(o.read("m/data/log")); got != want {
		o.t.Errorf("the data directory says %q, want %q", got, want)
	}
}

func TestAServerIsUpdatedAndGoesBackByItself(t *testing.T) {
	for _, c := range []struct{ name, how, runs, says string }{
		{"the new version answers", "good", "2.0.0", "result: done 2.0.0"},
		{"it does not answer", "bad", "1.0.0", "result: kept 1.0.0"},
		{"it does not answer and spoils the directory", "spoiler", "1.0.0", "starting 1.0.0 on the copy"},
	} {
		t.Run(c.name, func(t *testing.T) {
			t.Parallel()
			o := newOperated(t)
			o.release("2.0.0", c.how)
			r := o.update("update", "2.0.0")
			if (r.code == 0) != (c.runs == "2.0.0") || !strings.Contains(r.stdout, c.says) {
				t.Errorf("exit %d, want the line %q\n%s%s", r.code, c.says, r.stdout, r.stderr)
			}
			o.holds(r, c.runs, "a team's messages")
		})
	}
}

func TestAnUpdateThatEndsEarlyLeavesTheServerRunning(t *testing.T) {
	t.Parallel()
	o := newOperated(t)
	o.release("2.0.0", "good")
	o.write("no-tar", "")
	r := o.update("update", "2.0.0")
	if r.code == 0 || !strings.Contains(r.stdout, "ended early") {
		t.Errorf("exit %d\n%s%s", r.code, r.stdout, r.stderr)
	}
	o.holds(r, "1.0.0", "a team's messages")
}

func TestAServerGoesBackToTheVersionBefore(t *testing.T) {
	t.Parallel()
	o := newOperated(t)
	o.release("2.0.0", "good")
	if r := o.update("update", "2.0.0"); r.code != 0 {
		t.Fatal(r.stdout, r.stderr)
	}
	o.write("m/data/log", "written since\n")
	r := o.update("back", "1.0.0")
	o.holds(r, "1.0.0", "written since")

	if r := o.update("update", "2.0.0"); r.code != 0 {
		t.Fatal(r.stdout, r.stderr)
	}
	o.write("m/data/log", "written later\n")
	r = o.update("back", "1.0.0", "with-copy")
	o.holds(r, "1.0.0", "written since")
	if set, _ := filepath.Glob(o.path("m/data.written-by-2.0.0-*")); len(set) != 1 {
		t.Errorf("what 2.0.0 wrote is not beside the directory: %v", set)
	}
}

func TestNothingIsStoppedForAnUpdateThatCannotBe(t *testing.T) {
	word := func(chosen string) string { return "    question: Update to 2.0.0?\n" + chosen + "\n" }
	for _, c := range []struct {
		name, target string
		args         []string
		says         string
	}{
		{"a release that is not out", "", []string{"update", "3.0.0"}, "is not out"},
		{"a file that is not the release's", "", []string{"update", "2.1.0"}, "checksums name"},
		{"the version that runs", "", []string{"update", "1.0.0"}, "already"},
		{"a version that was never here", "", []string{"back", "0.9.0"}, "nothing was changed"},
		{"a value for the machine's shell", "unit=x;reboot", []string{"update", "2.0.0"}, "not allowed"},
		{"no word of the owner", "owner_word=yes", []string{"update", "2.0.0"}, "on its owner's word"},
		{"a decision that is not there", "owner_word=yes", []string{"update", "2.0.0", "7", "none"}, "no decision none on 7"},
		{"a decision that is open", "owner_word=yes", []string{"update", "2.0.0", "7", "open"}, "no answer yet"},
		{"a no", "owner_word=yes", []string{"update", "2.0.0", "7", "no"}, "says: No, not now"},
		{"a word for another version", "owner_word=yes", []string{"update", "2.0.0", "7", "other"}, "does not name 2.0.0"},
	} {
		t.Run(c.name, func(t *testing.T) {
			t.Parallel()
			o := newOperated(t, c.target)
			o.release("2.0.0", "good")
			o.release("2.1.0", "good")
			o.write("page/v2.1.0/brigade-server_2.1.0_linux_amd64", "another file\n")
			o.write("decisions/7-open", word(""))
			o.write("decisions/7-no", word("    chosen: No, not now"))
			o.write("decisions/7-other", "    chosen: Yes, 1.9.0\n")
			o.write("calls", "")
			r := o.update(c.args...)
			if r.code == 0 || !strings.Contains(r.stdout+r.stderr, c.says) {
				t.Errorf("exit %d, want %q\n%s%s", r.code, c.says, r.stdout, r.stderr)
			}
			if calls := o.read("calls"); calls != "" {
				t.Errorf("the server was touched: %q", calls)
			}
			o.holds(r, "1.0.0", "a team's messages")
		})
	}
	t.Run("a yes that names it", func(t *testing.T) {
		o := newOperated(t, "owner_word=yes")
		o.release("2.0.0", "good")
		o.write("decisions/7-yes", word("    chosen: Yes, tonight"))
		r := o.update("update", "2.0.0", "7", "yes")
		if r.code != 0 || !strings.Contains(r.stdout, "the owner's word, yes on 7: Yes, tonight") {
			t.Errorf("exit %d\n%s%s", r.code, r.stdout, r.stderr)
		}
		o.holds(r, "2.0.0", "a team's messages")
	})
}
