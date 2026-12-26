//go:build darwin || linux

package adapterkit_test

import (
	"context"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit"
)

// TestRunQuiet pins the quiet spawn seam (card 35): a child that exits 0
// is a nil error, one that exits non-zero or is missing is an error, an
// empty argv is refused before anything runs, and a child that outlives
// its context is ended rather than waited for. The last wait is a hang
// catcher, never a performance bound.
func TestRunQuiet(t *testing.T) {
	t.Parallel()
	truePath, err := exec.LookPath("true")
	if err != nil {
		t.Skip("no `true` on PATH")
	}
	falsePath, err := exec.LookPath("false")
	if err != nil {
		t.Skip("no `false` on PATH")
	}
	sleepPath, err := exec.LookPath("sleep")
	if err != nil {
		t.Skip("no `sleep` on PATH")
	}
	ctx := context.Background()
	if err := adapterkit.RunQuiet(ctx, adapterkit.QuietSpec{Argv: []string{truePath}}); err != nil {
		t.Errorf("true: %v, want nil", err)
	}
	if err := adapterkit.RunQuiet(ctx, adapterkit.QuietSpec{Argv: []string{falsePath}}); err == nil {
		t.Error("false: nil error, want the exit status")
	}
	if err := adapterkit.RunQuiet(ctx, adapterkit.QuietSpec{Argv: []string{"/nonexistent/brigade-quiet-test"}}); err == nil {
		t.Error("a missing executable: nil error")
	}
	if err := adapterkit.RunQuiet(ctx, adapterkit.QuietSpec{}); err == nil {
		t.Error("an empty argv: nil error")
	}
	tctx, cancel := context.WithTimeout(ctx, 100*time.Millisecond)
	defer cancel()
	done := make(chan error, 1)
	go func() {
		done <- adapterkit.RunQuiet(tctx, adapterkit.QuietSpec{Argv: []string{sleepPath, "30"}, WaitDelay: time.Second})
	}()
	select {
	case err := <-done:
		if err == nil {
			t.Error("a child past its deadline: nil error")
		}
	case <-time.After(20 * time.Second):
		t.Fatal("RunQuiet did not return after its context ended")
	}
}

// TestRunOutput holds the form that answers: the whole of stdout with an
// exit of 0, and nothing of it with another exit, or when it is longer than
// the caller takes.
func TestRunOutput(t *testing.T) {
	t.Parallel()
	echoPath, err := exec.LookPath("echo")
	if err != nil {
		t.Skip("no `echo` on PATH")
	}
	lsPath, err := exec.LookPath("ls")
	if err != nil {
		t.Skip("no `ls` on PATH")
	}
	yesPath, err := exec.LookPath("yes")
	if err != nil {
		t.Skip("no `yes` on PATH")
	}
	// The deadline is a hang catcher: a program that writes for ever has to
	// be ended by its first byte too many.
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	run := func(limit int, argv ...string) (string, error) {
		out, err := adapterkit.RunOutput(ctx, adapterkit.QuietSpec{Argv: argv}, limit)
		return string(out), err
	}
	if out, err := run(6, echoPath, "hello"); err != nil || out != "hello\n" {
		t.Errorf("echo: %q, %v", out, err)
	}
	if out, err := run(5, echoPath, "hello"); err == nil || out != "" {
		t.Errorf("one byte too many: %q, %v, want an error alone", out, err)
	}
	if out, err := run(4096, yesPath); err == nil || out != "" || ctx.Err() != nil {
		t.Errorf("a program with no end: %d bytes, %v, the deadline %v; want an error alone, at once", len(out), err, ctx.Err())
	}
	if out, err := run(4096, lsPath, "/", "/nonexistent/brigade-output-test"); err == nil || out != "" {
		t.Errorf("an exit that is not 0: %q, %v, want an error alone", out, err)
	}
	if _, err := run(1); err == nil {
		t.Error("an empty argv: nil error")
	}
}

// TestStartDetached holds the detached start (work item 548): a program
// that starts is a nil error and it runs with no wait from the caller, a
// missing program is an error, and an empty argv is refused before
// anything runs. The last wait is a hang catcher, never a performance
// bound.
func TestStartDetached(t *testing.T) {
	t.Parallel()
	touchPath, err := exec.LookPath("touch")
	if err != nil {
		t.Skip("no `touch` on PATH")
	}
	made := filepath.Join(t.TempDir(), "made")
	if err := adapterkit.StartDetached(adapterkit.QuietSpec{Argv: []string{touchPath, made}}); err != nil {
		t.Fatalf("touch: %v, want nil", err)
	}
	deadline := time.Now().Add(20 * time.Second)
	for {
		if _, err := os.Stat(made); err == nil {
			break
		}
		if time.Now().After(deadline) {
			t.Fatal("the detached child did not run")
		}
		time.Sleep(10 * time.Millisecond)
	}
	if err := adapterkit.StartDetached(adapterkit.QuietSpec{Argv: []string{"/nonexistent/brigade-detached-test"}}); err == nil {
		t.Error("a missing executable: nil error")
	}
	if err := adapterkit.StartDetached(adapterkit.QuietSpec{}); err == nil {
		t.Error("an empty argv: nil error")
	}
}

// TestStartDetachedEnvironment holds what the detached child gets from
// its caller (work item 548): the entries of spec.Env and nothing of this
// process's environment, also when spec.Env is nil. The child is a shell
// script started as an argument array (`/bin/sh <script> <file>`), which
// writes its environment to a file. The waits are hang catchers.
func TestStartDetachedEnvironment(t *testing.T) {
	t.Setenv("BRIGADE_DETACHED_PARENT", "from-the-parent")
	dir := t.TempDir()
	script := filepath.Join(dir, "env.sh")
	if err := os.WriteFile(script, []byte("#!/bin/sh\n/usr/bin/env > \"$1.tmp\" && /bin/mv \"$1.tmp\" \"$1\"\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	read := func(name string, env []string) string {
		t.Helper()
		out := filepath.Join(dir, name)
		if err := adapterkit.StartDetached(adapterkit.QuietSpec{Argv: []string{"/bin/sh", script, out}, Env: env}); err != nil {
			t.Fatalf("%s: %v, want nil", name, err)
		}
		deadline := time.Now().Add(20 * time.Second)
		for {
			if raw, err := os.ReadFile(out); err == nil {
				return string(raw)
			}
			if time.Now().After(deadline) {
				t.Fatalf("%s: the detached child did not write its environment", name)
			}
			time.Sleep(10 * time.Millisecond)
		}
	}
	if got := read("nil", nil); strings.Contains(got, "BRIGADE_DETACHED_PARENT") {
		t.Errorf("a nil Env: the child has the parent's variable:\n%s", got)
	}
	got := read("one", []string{"BRIGADE_DETACHED_CHILD=from-the-spec"})
	if !strings.Contains(got, "BRIGADE_DETACHED_CHILD=from-the-spec\n") || strings.Contains(got, "BRIGADE_DETACHED_PARENT") {
		t.Errorf("an Env of one entry: the child has\n%s\nwant that entry and not the parent's variable", got)
	}
}
