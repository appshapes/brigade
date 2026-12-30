//go:build !windows

// A server is updated by one script, which every operator can use and which leaves a server running whatever happens
// (work item 746, ADR 0114): scripts/server-update.sh and the part of it that runs on the machine. Both are run for
// real, against stand-ins for systemd, the server and the release's page.
package ci_test

import (
	"crypto/sha256"
	"encoding/hex"
	"os"
	"os/exec"
	"path/filepath"
	"slices"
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
is-active) [ -e "$d/on" ] || exit 3 ;;
start) echo start >>"$d/calls"; echo >"$d/on"; rm -f "$d/up"
  if grep -q '^# spoiler' "$d/m/server"; then echo spoiled >"$d/m/data/log"; fi
  if grep -q '^# good' "$d/m/server" && ! grep -q spoiled "$d/m/data/log"; then sh "$d/m/server" | sed 's/.* //' >"$d/up"; fi ;;
stop) echo stop >>"$d/calls"; rm -f "$d/up" "$d/on" ;;
esac; done
`,
		"systemd-run": `while [ "$1" != sh ]; do shift; done; "$@" || exit 0` + "\n",
		"uname":       "echo x86_64\n",
		"sha256sum":   `exec shasum -a 256 "$@"` + "\n",
		"dd":          `for a in "$@"; do case $a in of=*) exec cat >"${a#of=}" ;; esac; done` + "\n",
		"tar": `[ "$1" != --sparse ] || shift
if [ -e "$d/no-tar" ]; then exit 1; fi
/usr/bin/tar "$@" || exit 1
case $1 in -x*) [ ! -e "$d/no-unpack" ] || exit 1 ;; esac
`,
		"curl": `out=/dev/stdout; url=
while [ $# -gt 0 ]; do case $1 in -o) out=$2; shift ;; http*) url=$1 ;; esac; shift; done
case $url in
*/v1/info) [ -s "$d/up" ] || exit 7; printf '{"ok":true,"result":{"server":{"name":"brigade-server","version":"%s"}}}' "$(cat "$d/up")" ;;
*) cp "$d/page/${url#https://releases.test/}" "$out" 2>/dev/null || exit 22 ;;
esac
`,
		"brigade": `[ "$5" = --json ] && cat "$d/decisions/$3-$4" 2>/dev/null || exit 1` + "\n",
		// A lock that another update holds is a file here.
		"flock": `[ ! -e "$d/locked" ]` + "\n",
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
	if r := o.run(o.path("bin/systemctl"), "", nil, "start"); r.code != 0 {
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
	t.Parallel()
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

// Whoever is several releases behind is told what each of them asks, and nothing of what the plugin's versions asked.
func TestACheckTellsWhatEveryVersionBetweenAsks(t *testing.T) {
	t.Parallel()
	o := newOperated(t)
	testutil.WriteExecutable(t, o.path("m/server"), []byte(serverThat("0.10.0", "good")))
	r := o.update("check", "0.74.0")
	_, asks, _ := strings.Cut(r.stdout, "what the versions after 0.10.0 ask")
	asks, _, _ = strings.Cut(asks, "of going back")
	var versions []string
	for line := range strings.Lines(asks) {
		if version, _, ok := strings.Cut(strings.TrimPrefix(line, "  "), ": "); ok && strings.HasPrefix(line, "  0.") {
			versions = append(versions, version)
		}
	}
	if want := []string{"0.74.0", "0.18.0", "0.11.0", "0.10.1"}; r.code != 0 || !slices.Equal(versions, want) {
		t.Errorf("exit %d, told of %q, want %q\n%s%s", r.code, versions, want, r.stdout, r.stderr)
	}
	if !strings.Contains(asks, "let it take 8 MiB") {
		t.Errorf("a line that goes on is cut:\n%s", asks)
	}
	if r := o.update("check", "0.10.0"); !strings.Contains(r.stdout, "the newest first:\n  nothing\n") {
		t.Errorf("of no version between, want nothing\n%s%s", r.stdout, r.stderr)
	}
	// Where nothing is known, it does not say that nothing is asked.
	testutil.WriteExecutable(t, o.path("m/server"), []byte(serverThat("0.3.0", "good")))
	for to, want := range map[string]string{"0.5.0": "\n  0.5.0, 0.4.1, 0.4.0: from before", "0.10.1": "\n  0.10.1: "} {
		if r := o.update("check", to); !strings.Contains(r.stdout, want) || strings.Contains(r.stdout, "  nothing\n") {
			t.Errorf("up to %s, want %q and no \"nothing\"\n%s%s", to, want, r.stdout, r.stderr)
		}
	}
	testutil.WriteExecutable(t, o.path("m/server"), []byte(serverThat("999.0.0", "good")))
	if r := o.update("check", "999.1.0"); !strings.Contains(r.stdout, "does not know 999.1.0") || strings.Contains(r.stdout, "  nothing\n") {
		t.Errorf("of a release this checkout does not know, it says\n%s%s", r.stdout, r.stderr)
	}
}

func TestAnUpdateThatEndsEarlyLeavesTheServerRunning(t *testing.T) {
	t.Parallel()
	o := newOperated(t)
	o.release("2.0.0", "good")
	o.write("no-tar", "")
	r := o.update("update", "2.0.0")
	if r.code == 0 || !strings.Contains(r.stdout, "the copy could not be made") {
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

// The files on the work items are in no copy, and are where the server looks for them whichever directory it runs on.
func TestTheFilesStayWithTheServerThatRuns(t *testing.T) {
	t.Parallel()
	for how, runs := range map[string]string{"good": "2.0.0", "spoiler": "1.0.0"} {
		t.Run(how, func(t *testing.T) {
			t.Parallel()
			o := newOperated(t)
			o.write("m/data/files/team/one", "a picture\n")
			o.release("2.0.0", how)
			r := o.update("update", "2.0.0")
			o.holds(r, runs, "a team's messages")
			if how == "good" {
				if r := o.update("back", "1.0.0", "with-copy"); r.code != 0 {
					t.Fatal(r.stdout, r.stderr)
				}
			}
			if got := o.read("m/data/files/team/one"); got != "a picture\n" {
				t.Errorf("the server's file says %q", got)
			}
			copies, _ := filepath.Glob(o.path("m/backups/before-update-*.tar.gz"))
			if len(copies) != 1 {
				t.Fatalf("copies: %v", copies)
			}
			listed, err := exec.CommandContext(t.Context(), "tar", "-tzf", copies[0]).CombinedOutput() //nolint:gosec // G204: tar, over the one copy in this test's own folder.
			if err != nil || !strings.Contains(string(listed), "data/log") || strings.Contains(string(listed), "files") {
				t.Errorf("the copy holds (%v)\n%s", err, listed)
			}
		})
	}
}

// A copy from before the files were left out of it has older ones, and those never take the place of the live ones.
func TestTheFilesOfAnOlderCopyAreNotServed(t *testing.T) {
	t.Parallel()
	o := newOperated(t)
	o.write("m/data/files/team/one", "a picture\n")
	o.release("2.0.0", "good")
	if r := o.update("update", "2.0.0"); r.code != 0 {
		t.Fatal(r.stdout, r.stderr)
	}
	copies, _ := filepath.Glob(o.path("m/backups/before-update-*.tar.gz"))
	if len(copies) != 1 {
		t.Fatalf("copies: %v", copies)
	}
	whole := exec.CommandContext(t.Context(), "tar", "-czf", copies[0], "-C", o.path("m"), "data") //nolint:gosec // G204: tar, over the one copy in this test's own folder.
	if said, err := whole.CombinedOutput(); err != nil {
		t.Fatalf("%v\n%s", err, said)
	}
	o.write("m/data/files/team/two", "added since\n")
	if r := o.update("back", "1.0.0", "with-copy"); r.code != 0 {
		t.Fatal(r.stdout, r.stderr)
	}
	if got := o.read("m/data/files/team/two"); got != "added since\n" {
		t.Errorf("the server's file says %q", got)
	}
	if aside, _ := filepath.Glob(o.path("m/data.files-of-the-copy-*/team/one")); len(aside) != 1 {
		t.Errorf("the copy's own files are not beside the directory: %v", aside)
	}
}

func TestFilesOnADiskOfTheirOwnStopNoUpdateHalfway(t *testing.T) {
	t.Parallel()
	o := newOperated(t)
	o.write("m/data/files/team/one", "a picture\n")
	o.release("2.0.0", "good")
	testutil.WriteExecutable(t, o.path("bin/df"), []byte(`#!/bin/sh
echo "Filesystem 1024-blocks Used Available Capacity Mounted on"
case $2 in */files) echo "/dev/b 9 1 900000000 1% $2" ;; *) echo "/dev/a 9 1 900000000 1% /" ;; esac
`))
	r := o.update("update", "2.0.0")
	if r.code == 0 || !strings.Contains(r.stdout, "is on another disk than") || !strings.Contains(r.stdout, "nothing was stopped") {
		t.Errorf("exit %d\n%s%s", r.code, r.stdout, r.stderr)
	}
	o.holds(r, "1.0.0", "a team's messages")
}

// A link moves along whatever it leads to, also when that is not there now.
func TestALinkToTheFilesGoesAlong(t *testing.T) {
	t.Parallel()
	o := newOperated(t)
	if err := os.Symlink(o.path("not-mounted"), o.path("m/data/files")); err != nil {
		t.Fatal(err)
	}
	o.release("2.0.0", "good")
	if r := o.update("update", "2.0.0"); r.code != 0 {
		t.Fatal(r.stdout, r.stderr)
	}
	if r := o.update("back", "1.0.0", "with-copy"); r.code != 0 {
		t.Fatal(r.stdout, r.stderr)
	}
	if to, err := os.Readlink(o.path("m/data/files")); err != nil || to != o.path("not-mounted") {
		t.Errorf("the link leads to %q: %v", to, err)
	}
}

// When neither the files nor the directory can be moved any more, the old copy is not served as if it were the live directory.
func TestTheCopyIsNotServedWhenNothingMoves(t *testing.T) {
	t.Parallel()
	o := newOperated(t)
	o.write("m/data/files/team/one", "a picture\n")
	o.release("2.0.0", "good")
	if r := o.update("update", "2.0.0"); r.code != 0 {
		t.Fatal(r.stdout, r.stderr)
	}
	testutil.WriteExecutable(t, o.path("bin/mv"), []byte(`#!/bin/sh
case "$1 $2" in *.written-by-*/files\ *|*/m/data\ *unpacked*|*/m/data\ *fresh*) echo "mv: $1: Input/output error" >&2; exit 1 ;; esac
exec /bin/mv "$@"
`))
	r := o.update("back", "1.0.0", "with-copy")
	if r.code == 0 || !strings.Contains(r.stdout, "result: down") || !strings.Contains(r.stdout, "is not the directory that was live") {
		t.Errorf("exit %d\n%s%s", r.code, r.stdout, r.stderr)
	}
	if live, _ := filepath.Glob(o.path("m/data.written-by-*/files/team/one")); len(live) != 1 {
		t.Errorf("the live directory is not whole beside it: %v", live)
	}
}

// The copy that does not unpack never becomes the live directory, where a server would start as an empty one and answer.
func TestACopyThatDoesNotUnpackIsNotServed(t *testing.T) {
	t.Parallel()
	o := newOperated(t)
	o.release("2.0.0", "spoiler")
	o.write("no-unpack", "")
	r := o.update("update", "2.0.0")
	if r.code == 0 || !strings.Contains(r.stdout, "result: down") || !strings.Contains(r.stderr, "NO SERVER ANSWERS THERE") {
		t.Errorf("exit %d\n%s%s", r.code, r.stdout, r.stderr)
	}
	o.holds(r, "", "spoiled")
}

func TestAServerThatIsDownCanGoBack(t *testing.T) {
	t.Parallel()
	o := newOperated(t)
	o.release("2.0.0", "good")
	if r := o.update("update", "2.0.0"); r.code != 0 {
		t.Fatal(r.stdout, r.stderr)
	}
	// One that runs and does not answer where the target file says is healthy, for all the script can tell.
	if err := os.Remove(o.path("up")); err != nil {
		t.Fatal(err)
	}
	if r := o.update("back", "1.0.0"); r.code == 0 || !strings.Contains(r.stdout, "put listen= right") || !strings.HasSuffix(o.read("calls"), "start\n") {
		t.Errorf("exit %d, calls %q\n%s%s", r.code, o.read("calls"), r.stdout, r.stderr)
	}
	o.run(o.path("bin/systemctl"), "", nil, "stop")
	r := o.update("back", "1.0.0")
	if r.code != 0 {
		t.Errorf("exit %d\n%s%s", r.code, r.stdout, r.stderr)
	}
	o.holds(r, "1.0.0", "a team's messages")
}

// decided is what `brigade decision show --json` prints of decisions, each one the inside of a JSON object.
func decided(decisions ...string) string {
	return `{"ok":true,"result":{"decisions":[{"decision":{` + strings.Join(decisions, `}},{"decision":{`) + "}}]}}\n"
}

func TestNothingIsStoppedForAnUpdateThatCannotBe(t *testing.T) {
	t.Parallel()
	for _, c := range []struct {
		name, target string
		args         []string
		says         string
	}{
		{"a release that is not out", "", []string{"update", "3.0.0"}, "is not out"},
		{"a file that is not the release's", "", []string{"update", "2.1.0"}, "checksums name"},
		{"the version that runs", "", []string{"update", "1.0.0"}, "already"},
		{"a version that was never here", "", []string{"back", "0.9.0"}, "nothing was changed"},
		{"a copy that was never made", "", []string{"back", "0.9.0", "with-copy"}, "nothing was changed"},
		{"an owner's line that is mistyped", " owner_word=Dana", []string{"update", "2.0.0"}, `none of its own: " owner_word"`},
		{"one with a colon", "owner_word: Dana", []string{"update", "2.0.0"}, `none of its own: "owner_word: Dana"`},
		{"one with neither", "owner_word Dana", []string{"update", "2.0.0"}, `none of its own: "owner_word Dana"`},
		{"one with nothing before its sign", "=Dana", []string{"update", "2.0.0"}, "none of its own"},
		{"another line that is mistyped", "waits=90", []string{"update", "2.0.0"}, `none of its own: "waits"`},
		{"an owner who is not named", "owner_word=", []string{"update", "2.0.0"}, "names nobody"},
		{"a value for the machine's shell", "unit=x;reboot", []string{"update", "2.0.0"}, "not allowed"},
		{"a directory with a slash at its end", "data=/srv/data/", []string{"update", "2.0.0"}, "no / at its end"},
		{"a link to the directory", "data=LINK", []string{"update", "2.0.0"}, "not a directory itself"},
		{"a file for the copy that is not there", "also=/nowhere/a.json", []string{"update", "2.0.0"}, "is not a file there"},
	} {
		t.Run(c.name, func(t *testing.T) {
			t.Parallel()
			o := newOperated(t)
			if err := os.Symlink(o.path("m/data"), o.path("link")); err != nil {
				t.Fatal(err)
			}
			o.write("target", o.read("target")+strings.ReplaceAll(c.target, "LINK", o.path("link"))+"\n")
			o.release("2.0.0", "good")
			o.release("2.1.0", "good")
			o.write("page/v2.1.0/brigade-server_2.1.0_linux_amd64", "another file\n")
			o.untouched(o.update(c.args...), c.says)
		})
	}
	t.Run("another update under way", func(t *testing.T) {
		t.Parallel()
		o := newOperated(t)
		o.release("2.0.0", "good")
		o.write("locked", "")
		o.untouched(o.update("update", "2.0.0"), "another update is under way")
	})
}

// untouched fails unless the script refused with says and never stopped the server.
func (o operated) untouched(r result, says string) {
	o.t.Helper()
	if r.code == 0 || !strings.Contains(r.stdout+r.stderr, says) {
		o.t.Errorf("exit %d, want %q\n%s%s", r.code, says, r.stdout, r.stderr)
	}
	if calls := o.read("calls"); calls != "start\n" {
		o.t.Errorf("the server was touched: %q", calls)
	}
	o.holds(r, "1.0.0", "a team's messages")
}

func TestAnUpdateWaitsForTheWordOfTheOneWhoOwnsTheServer(t *testing.T) {
	t.Parallel()
	const (
		asked = `"kind":"question","reads":"answered","question":"Update production to 2.0.0?"`
		yes   = `"kind":"answer","reads":"stands","given_by":"Dana","options":[{"text":"Yes","chosen":true,"recommended":true},{"text":"No"}]`
	)
	made := func(question, answer string) string {
		return `"kind":"decision","reads":"stands","given_by":"Dana","question":"` + question + `","options":[{"text":"` + answer + `","chosen":true}]`
	}
	for _, c := range []struct{ name, thread, says string }{
		{"a yes", decided(asked, yes), ""},
		{"a yes written down at once", decided(made("Update production to 2.0.0?", "Yes")), ""},
		{"a yes with its reason, given long before", decided(asked, `"kind":"answer","reads":"stands","at":"2020-01-01T00:00:00Z","given_by":"Dana","options":[{"text":"Yes","chosen":true,"why":"as soon as it is out"}]`), ""},
		{"a yes in their own words", decided(asked, `"kind":"answer","reads":"stands","given_by":"Dana","answer":"yes."`), ""},
		{"a yes that another answer replaced", decided(asked, strings.Replace(yes, "stands", "replaced", 1),
			`"kind":"answer","reads":"stands","given_by":"Dana","answer":"No, not now"`), "it is: No, not now"},
		{"a yes that was taken back", decided(strings.Replace(asked, "answered", "open", 1), strings.Replace(yes, "stands", "taken_back", 1)), "no one answer"},
		{"two answers", decided(asked, yes, yes), "no one answer"},
		{"a session's own", decided(asked, strings.Replace(yes, `"given_by":"Dana"`, `"by_session":true`, 1)), "Dana did not say it"},
		{"somebody else's", decided(asked, strings.Replace(yes, "Dana", "Sam", 1)), "Dana did not say it"},
		{"wait", decided(made("Update production to 2.0.0?", "Wait until Monday")), "it is: Wait until Monday"},
		{"a yes with a condition", decided(made("Update production to 2.0.0?", "Yes, but not before Monday")), "it is: Yes, but not"},
		{"a yes chosen and taken back in words", decided(asked, yes+`,"answer":"Not this week"`), "it is: Yes / Not this week"},
		{"a yes that turns a yes down", decided(asked, `"kind":"answer","reads":"stands","given_by":"Dana","options":[{"text":"Yes"}],"answer":"Yes"`), "turns a yes down"},
		{"a yes to holding it", decided(made("Shall we hold the update to 2.0.0?", "Yes")), `its question is "`},
		{"a yes to going back from it", decided(made("Go back to 1.9.0, as the update to 2.0.0 broke the gateways?", "Yes")), `its question is "`},
		{"a yes for another server", decided(made("Update the test server to 2.0.0?", "Yes")), `its question is "`},
		{"a yes to a longer number", decided(made("Update production to 12.0.0?", "Yes")), `its question is "`},
		{"a yes to a number that begins like it", decided(made("Update production to 2.0.0.1?", "Yes")), `its question is "`},
		{"a yes to something else", decided(made("Send the email of the move to 2.0.0 today?", "Yes")), `its question is "`},
		{"no decision", "", "with the options Yes and No: Update production to 2.0.0?"},
	} {
		t.Run(c.name, func(t *testing.T) {
			t.Parallel()
			needPrograms(t, "jq")
			o := newOperated(t, "owner_word=Dana", "name=production")
			o.release("2.0.0", "good")
			if c.thread != "" {
				o.write("decisions/7-word", c.thread)
			}
			r := o.update("update", "2.0.0", "7", "word")
			if c.says != "" {
				o.untouched(r, c.says)
				return
			}
			if r.code != 0 || !strings.Contains(r.stdout, "server-update: Dana, word on 7: ") {
				t.Errorf("exit %d\n%s%s", r.code, r.stdout, r.stderr)
			}
			o.holds(r, "2.0.0", "a team's messages")
		})
	}
	t.Run("a yes for each act", func(t *testing.T) {
		t.Parallel()
		needPrograms(t, "jq")
		o := newOperated(t, "owner_word=Dana", "name=production")
		o.release("2.0.0", "good")
		o.write("decisions/7-word", decided(asked, `"version":"aaaa1111",`+yes))
		o.write("decisions/7-again", decided(asked, `"version":"bbbb2222",`+yes))
		o.write("decisions/7-back", decided(`"version":"cccc3333",`+made("Go back to 1.0.0 on production, with the copy?", "Yes")))
		for _, args := range [][]string{{"update", "2.0.0", "7", "word"}, {"back", "1.0.0", "with-copy", "7", "back"}} {
			if r := o.update(args...); r.code != 0 {
				t.Fatalf("%v: exit %d\n%s%s", args, r.code, r.stdout, r.stderr)
			}
		}
		calls := o.read("calls")
		if r := o.update("update", "2.0.0", "7", "word"); r.code == 0 || !strings.Contains(r.stdout, "aaaa1111 was used already") || o.read("calls") != calls {
			t.Errorf("exit %d\n%s%s", r.code, r.stdout, r.stderr)
		}
		r := o.update("update", "2.0.0", "7", "again")
		if r.code != 0 {
			t.Errorf("exit %d\n%s%s", r.code, r.stdout, r.stderr)
		}
		o.holds(r, "2.0.0", "a team's messages")
	})
	t.Run("a yes that a refused try left, and one that a try which went back used up", func(t *testing.T) {
		t.Parallel()
		needPrograms(t, "jq")
		o := newOperated(t, "owner_word=Dana", "name=production")
		o.release("2.0.0", "bad")
		o.write("decisions/7-word", decided(asked, `"version":"aaaa1111",`+yes))
		o.write("locked", "")
		o.untouched(o.update("update", "2.0.0", "7", "word"), "another update is under way")
		if err := os.Remove(o.path("locked")); err != nil {
			t.Fatal(err)
		}
		if r := o.update("update", "2.0.0", "7", "word"); !strings.Contains(r.stdout, "result: kept 1.0.0") {
			t.Errorf("exit %d\n%s%s", r.code, r.stdout, r.stderr)
		}
		if r := o.update("update", "2.0.0", "7", "word"); !strings.Contains(r.stdout, "aaaa1111 was used already") {
			t.Errorf("exit %d\n%s%s", r.code, r.stdout, r.stderr)
		}
	})
	t.Run("nothing named, and a yes to an update for a way back", func(t *testing.T) {
		t.Parallel()
		needPrograms(t, "jq")
		o := newOperated(t, "owner_word=Dana", "name=production")
		o.write("decisions/7-word", decided(asked, yes))
		o.untouched(o.update("update", "2.0.0"), "on Dana's word: name the decision that holds it, <place> <decision>. For a new one, ask Dana on the board, word for word, with the options Yes and No: Update production to 2.0.0?")
		o.untouched(o.update("back", "2.0.0", "7", "word"), "with the options Yes and No: Go back to 2.0.0 on production?")
		o.untouched(o.update("back", "2.0.0", "with-copy", "7", "word"), "with the options Yes and No: Go back to 2.0.0 on production, with the copy?")
	})
}
