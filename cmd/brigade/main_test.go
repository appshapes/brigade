//go:build !windows

// The testscript suite's fixtures are #!/bin/sh programs (17 of the 21
// scripts), so it stays off Windows until a Windows subset exists
// (card 133 follow-up); the Windows CI job runs the Go tests that do
// not need a POSIX shell.

package main

import (
	"bytes"
	"flag"
	"io/fs"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/rogpeppe/go-internal/testscript"

	"github.com/appshapes/brigade/internal/app"
	"github.com/appshapes/brigade/internal/buildinfo"
	"github.com/appshapes/brigade/internal/harness/hook"
	"github.com/appshapes/brigade/internal/testutil"
	"github.com/appshapes/brigade/internal/testutil/fakeadapter"
	"github.com/appshapes/brigade/internal/testutil/tscmd"
)

// scriptVersion is what `brigade version` prints inside a testscript.
//
// TestMain assigns it to buildinfo.Version, which is the same variable the
// release stamps with
//
//	-ldflags "-X github.com/appshapes/brigade/internal/buildinfo.Version=…"
//
// and the only way to reach it in a binary `go test` linked. Without it the
// scripts would have to assert whatever debug.ReadBuildInfo happens to say
// about a test binary, which is a fact about the toolchain and not about
// Brigade. The stamp is deliberately not a plausible release number, so
// that a value read out of a script can never be mistaken for one.
//
// TestBuiltBinaryReportsTheStampedVersion covers the other half: a real
// `go build` of ./cmd/brigade, stamped by real ldflags, printing the real
// version. Between them the ldflags target is asserted end to end.
const scriptVersion = "0.0.0-testscript"

// TestMain installs `brigade` and `fake-adapter` on the scripts' PATH as
// copies of this test binary (plan 9.1). `exec brigade …` in a script is
// then a genuine fork and exec: argv, stdin, stdout, stderr and the exit
// status all cross a real process boundary, which is the only place the
// stdout discipline and the 4.6 exit codes can actually be observed.
//
// `fake-adapter` is the scripted BAP/1 adapter of P3-2
// (internal/testutil/fakeadapter): the P1-1 measuring instrument that used
// to answer here is gone. The third name the scripts need,
// `brigade-adapter-fs`, cannot be installed this way: it lives in its own
// main package and its entrypoint is unexported, so there is nothing for
// this package to reference. TestScript builds it and puts it on PATH
// instead — which is closer to the truth anyway, since that is the
// executable `make build` produces.
func TestMain(m *testing.M) {
	buildinfo.Version = scriptVersion
	testscript.Main(m, map[string]func(){
		"brigade":      brigadeMain,
		"fake-adapter": fakeAdapterMain,
	})
}

// brigadeMain is the shipped binary's entrypoint. It repeats the one line
// of main() rather than calling it, because main() is not callable; the
// built-binary test below is what keeps the real main() honest. Only the
// hooks have longer for what they ask of git and of an adapter: one that has
// no time left says nothing, and a busy machine must not decide that.
func brigadeMain() {
	deps := hook.RealDeps()
	deps.PromptBudget, deps.StopBudget, deps.EndBudget = hangs, hangs, hangs
	deps.GrokStartBudget, deps.GitBudget, deps.CallBudget = hangs, hangs, hangs
	//nolint:forbidigo // this is a main(); naming the process streams is the point (7.3)
	os.Exit(app.RunWith(os.Args[1:], os.Stdin, os.Stdout, os.Stderr, os.Environ(), deps))
}

// hangs is a budget that ends a hook which hangs, and no other.
const hangs = time.Minute

// TestScript runs every scenario in testdata/script.
// updateScripts rewrites the committed txtar goldens. Plan 7.3 specifies goldens
// "with -update", and the distinction matters: an environment variable read here
// would let an ambient UPDATE_SCRIPTS=1 disarm every byte-for-byte assertion in
// the suite -- a broken `brigade version` would PASS and silently rewrite the
// golden in the repository to match its own wrong output. A test flag cannot be
// set by inheritance, so the escape hatch stays deliberate.
var updateScripts = flag.Bool("update", false, "rewrite the testdata/script golden files")

func TestScript(t *testing.T) {
	t.Parallel()

	// The dev-only adapter binary, built exactly as `make build` builds it,
	// on a PATH entry of its own.
	adapterDir := filepath.Dir(testutil.Build(t, "./cmd/brigade-adapter-fs"))

	testscript.Run(t, testscript.Params{
		Dir:                 filepath.Join("testdata", "script"),
		Cmds:                tscmd.Commands(),
		RequireExplicitExec: true,
		RequireUniqueNames:  true,
		UpdateScripts:       *updateScripts,
		Setup: func(env *testscript.Env) error {
			// Every shell script testscript extracted is rewritten as a NEW
			// inode under syscall.ForkLock (testutil.WriteExecutable has the
			// mechanism and the numbers). testscript wrote it with an
			// unguarded os.OpenFile before this hook ran, every script runs
			// in parallel, and each `exec` is a fork, so a sibling script's
			// child can be holding the write fd of THIS script's fake.sh
			// when `exec $WORK/fake.sh` runs — ETXTBSY on Linux (run
			// 34232764450 at inbox.txtar:19; 364 of 18,000 in the measuring
			// harness with the extract-chmod-exec shape, 0 of 54,000 once
			// rewritten). The scripts' `chmod 755` lines stay: they say what
			// the fixture is, and are harmless on a file already 0700.
			if err := rematerialiseScripts(env.WorkDir); err != nil {
				return err
			}

			// Every directory Brigade or Claude Code would otherwise take
			// from the developer's account is redirected under $WORK. HOME
			// is left at testscript's own /no-home so that a stray ~ fails
			// loudly instead of resolving somewhere real.
			dirs := testutil.NewDirs(filepath.Join(env.WorkDir, ".brigade"))
			if err := dirs.Mkdir(); err != nil {
				return err
			}
			env.Vars = append(env.Vars, dirs.Vars()...)
			env.Vars = append(env.Vars,
				"PATH="+adapterDir+string(os.PathListSeparator)+env.Getenv("PATH"))

			// Coverage: a GOCOVERDIR per script, never the shared one.
			//
			// Every `exec brigade` is this instrumented test binary
			// re-executed (plan 9.1), and testscript copies the ambient
			// GOCOVERDIR into every script child, so under `go test -cover`
			// the children of all sixteen parallel scripts (plan 9.5) emit
			// into one directory. Each rewrites the meta-data file — the
			// runtime's reuse test measures it against a length that omits
			// the per-package offsets and lengths and the string table,
			// 257 bytes against 239 here, so it never matches — through
			// tmp.covmeta.<hash><time.Now().UnixNano()>, renamed into place,
			// and UnixNano advances a microsecond at a time on macOS: two
			// children exiting inside one of them build the same temp name,
			// the loser's rename fails ENOENT onto its stderr, and whichever
			// script's `! stderr .` drew it fails (three runs in twelve when
			// it was found, one in twenty-four on a re-measure; none in
			// sixty-five after this). Unsetting it instead only swaps that
			// for "warning: GOCOVERDIR not set, no coverage data emitted" on
			// the same stderr, and cover.out is unchanged either way: the one
			// instrumented statement here is in main(), which no child runs.
			// Rewritten in place because env.Setenv appends, which would
			// leave the script two GOCOVERDIR lines.
			if env.Getenv("GOCOVERDIR") != "" {
				coverDir := filepath.Join(env.WorkDir, ".gocoverdir")
				if err := os.MkdirAll(coverDir, 0o700); err != nil {
					return err
				}
				for i, kv := range env.Vars {
					if strings.HasPrefix(kv, "GOCOVERDIR=") {
						env.Vars[i] = "GOCOVERDIR=" + coverDir
					}
				}
			}
			return nil
		},
	})
}

// rematerialiseScripts rewrites every regular file under dir that begins
// with "#!" through testutil.WriteExecutableFile. When Setup runs, dir
// holds only the txtar's extracted files and testscript's empty .tmp.
func rematerialiseScripts(dir string) error {
	return filepath.WalkDir(dir, func(p string, d fs.DirEntry, err error) error {
		if err != nil || d.IsDir() {
			return err
		}
		body, err := os.ReadFile(p) //nolint:gosec // G122: walking the script's own $WORK, which testscript just created
		if err != nil {
			return err
		}
		if !bytes.HasPrefix(body, []byte("#!")) {
			return nil
		}
		return testutil.WriteExecutableFile(p, body)
	})
}

// TestBuiltBinaryReportsTheStampedVersion builds ./cmd/brigade the way the
// release does and runs it as a child process.
//
// It is the test that pins the shared build contract: the ldflags target is
// internal/buildinfo.Version, `brigade version` prints exactly that string
// and nothing else, and it prints it on stdout with stderr silent. The
// version is freshly generated on every run, so the check cannot pass on a
// stale binary or on a value compiled in somewhere else.
func TestBuiltBinaryReportsTheStampedVersion(t *testing.T) {
	t.Parallel()

	want := "0.0.0-" + testutil.RunID()
	binary := testutil.BuildStamped(t, "./cmd/brigade", want)

	//nolint:gosec // G204: the argv is a binary this test just built; no shell is involved
	cmd := exec.CommandContext(t.Context(), binary, "version")
	cmd.Env = testutil.Env(t)
	var stdout, stderr bytes.Buffer
	cmd.Stdout, cmd.Stderr = &stdout, &stderr
	if err := cmd.Run(); err != nil {
		t.Fatalf("%s version: %v (stderr %q)", binary, err, stderr.String())
	}
	if got := stdout.String(); got != want+"\n" {
		t.Errorf("stdout = %q, want %q", got, want+"\n")
	}
	if stderr.Len() != 0 {
		t.Errorf("stderr = %q, want empty", stderr.String())
	}
}

// fakeAdapterMain is the `fake-adapter` command on the scripts' PATH: the
// scripted BAP/1 adapter of P3-2. It speaks the protocol on argv/stdin/
// stdout, scripted by the JSON file named with a leading `--script`, and
// can dump the argv, stdin size and environment a child received so a
// script can prove what crossed the fork. The scripting format and the
// behaviour live in internal/testutil/fakeadapter.
func fakeAdapterMain() {
	//nolint:forbidigo // this is a main(); naming the process streams is the point (7.3)
	os.Exit(fakeadapter.Main(os.Args[1:], os.Stdin, os.Stdout, os.Stderr, os.Environ()))
}
