//go:build !windows

package hook

import (
	"path/filepath"
	"syscall"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/cli"
	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/procutil"
)

// TestGrokHookLocksAreLetGoByName: a process that this one is starting has
// every descriptor of it until it is another program. The locks are free all
// the same once they are released.
func TestGrokHookLocksAreLetGoByName(t *testing.T) {
	t.Parallel()
	f := grokFixture(t)
	deps := f.deps.withDefaults()
	deps.Getppid = func() int { return f.pid }
	deps.Lookup = func(int) (procutil.Info, error) {
		return procutil.Info{Exists: true, Command: "grok", StartToken: "synthetic-start"}, nil
	}
	hook := newRun(cli.Streams{}, []string{"HOME=" + f.dirs.Home, "GROK_SESSION_ID=" + f.nativeID}, deps, hookArgs{sub: SubPrompt, host: config.HostGrok})
	hook.grokDeadline = time.Now().Add(time.Second)
	release, err := hook.lockGrokHook()
	if err != nil {
		t.Fatal(err)
	}
	locks, err := filepath.Glob(filepath.Join(f.stateDir, "state", "grok-*.lock"))
	if err != nil || len(locks) != 2 {
		t.Fatalf("%d locks, %v", len(locks), err)
	}
	for _, path := range locks {
		child := duplicateOf(t, path)
		defer func() { _ = syscall.Close(child) }()
	}
	release()
	again, err := hook.lockGrokHook()
	if err != nil {
		t.Fatalf("a lock is kept by a copy of its descriptor: %v", err)
	}
	again()
}

// duplicateOf is a second descriptor of the open file that this process has
// at path, as a child has it.
func duplicateOf(t *testing.T, path string) int {
	t.Helper()
	var want, got syscall.Stat_t
	if err := syscall.Stat(path, &want); err != nil {
		t.Fatal(err)
	}
	for fd := range 4096 {
		if syscall.Fstat(fd, &got) == nil && got.Dev == want.Dev && got.Ino == want.Ino {
			child, err := syscall.Dup(fd)
			if err != nil {
				t.Fatal(err)
			}
			return child
		}
	}
	t.Fatalf("no descriptor of %s", filepath.Base(path))
	return -1
}
