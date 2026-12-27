package procutil

import (
	"os"
	"os/exec"
	"runtime"
	"slices"
	"testing"
)

func TestArgs(t *testing.T) {
	t.Parallel()
	got, err := Args(os.Getpid())
	if runtime.GOOS == "windows" {
		if err == nil {
			t.Fatalf("Args on Windows = %q, want an error", got)
		}
		return
	}
	if err != nil || !slices.Equal(got, os.Args) {
		t.Fatalf("Args(self) = %q, %v; want %q", got, err, os.Args)
	}
	child := exec.CommandContext(t.Context(), "/bin/sleep", "60")
	child.Args = []string{"a name", "60", ""}
	if err := child.Start(); err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = child.Process.Kill(); _ = child.Wait() })
	if got, err := Args(child.Process.Pid); err != nil || !slices.Equal(got, child.Args) {
		t.Errorf("Args(child) = %q, %v; want %q", got, err, child.Args)
	}
	for _, pid := range []int{0, -1, 1 << 30} {
		if got, err := Args(pid); err == nil {
			t.Errorf("Args(%d) = %q, want an error", pid, got)
		}
	}
}
