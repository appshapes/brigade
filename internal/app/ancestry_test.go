package app

import (
	"bytes"
	"fmt"
	"os"
	"runtime"
	"strings"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/harness/config"
)

// TestTheAncestryWalkReadsTheRealParents walks this test's own ancestry
// with processOf, as config.CommandEnviron does for a command that carries
// two hosts' markers (work item 539, C3), on every platform CI runs:
// the first parent read is the one the runtime reports, and the walk ends.
// What a full walk costs is the ruling's fourth measurement. The windows
// job runs this one test again with -v, so the line is in its log; where
// GITHUB_STEP_SUMMARY names a file (every job of a GitHub Actions run) it
// goes there too, which shows on the run's page to a signed-in reader. It
// is recorded, never bounded: a slow runner is no fault.
func TestTheAncestryWalkReadsTheRealParents(t *testing.T) {
	t.Parallel()
	self := os.Getpid()
	_, parent, ok := processOf(self)
	if !ok || parent != os.Getppid() {
		t.Fatalf("processOf(%d) = %d, %v; the runtime says %d", self, parent, ok, os.Getppid())
	}
	const rounds = 20
	hops := 0
	start := time.Now()
	for range rounds {
		hops = 0
		pid := self
		for range config.MaxAncestry {
			_, next, ok := processOf(pid)
			if !ok || next <= 1 || next == pid {
				break
			}
			hops++
			pid = next
		}
	}
	each := time.Since(start) / rounds
	if hops == 0 {
		t.Fatal("the walk read no parent")
	}
	line := fmt.Sprintf("work item 539, C3: the ancestry walk on %s/%s read %d parents in %v (the mean of %d walks)", runtime.GOOS, runtime.GOARCH, hops, each, rounds)
	t.Log(line)
	if path := os.Getenv("GITHUB_STEP_SUMMARY"); path != "" {
		//nolint:gosec // G703: the path is the one GitHub Actions names for this step's summary, appended to and never created
		f, err := os.OpenFile(path, os.O_APPEND|os.O_WRONLY, 0)
		if err != nil {
			t.Logf("the step summary could not be opened: %v", err)
			return
		}
		defer func() { _ = f.Close() }()
		if _, err := fmt.Fprintf(f, "%s\n", line); err != nil {
			t.Logf("the step summary could not be written: %v", err)
		}
	}
}

// TestACommandWithTwoMarkersAndNoHostAncestorIsRefused runs the binary's
// entry point the way a shell does: a command whose environment carries
// Claude Code's and Codex CLI's markers, neither of whose processes is
// among its ancestors, is refused with `config` before it runs, and
// `version` still answers. Run from a Codex CLI session, the real ancestry
// holds a `codex` process, and the refusal is that session's not being
// registered instead: either is the refusal this test is about.
func TestACommandWithTwoMarkersAndNoHostAncestorIsRefused(t *testing.T) {
	t.Parallel()
	environ := []string{
		"HOME=" + t.TempDir(),
		"USERPROFILE=" + t.TempDir(),
		"CLAUDE_PID=2147480000",
		"CODEX_THREAD_ID=019a2b3c-4d5e-7f80-9a1b-2c3d4e5f6071",
	}
	var out, errb bytes.Buffer
	exit := Run([]string{"whoami"}, strings.NewReader(""), &out, &errb, environ)
	refused := strings.Contains(errb.String(), "refusing to choose one") || strings.Contains(errb.String(), "is not registered with Brigade")
	if exit != 11 || !refused {
		t.Fatalf("whoami: exit %d, stderr %q; want the refusal, exit 11", exit, errb.String())
	}
	out.Reset()
	errb.Reset()
	if exit := Run([]string{"version"}, strings.NewReader(""), &out, &errb, environ); exit != 0 || out.Len() == 0 {
		t.Fatalf("version: exit %d, stderr %q", exit, errb.String())
	}
}
