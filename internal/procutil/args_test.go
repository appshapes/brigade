package procutil

import (
	"io"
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
	// cat waits on its standard input and never comes to the empty argument; Linux's sleep refuses one and ends at once.
	child := exec.CommandContext(t.Context(), "/bin/cat")
	child.Args = []string{"a name", "-", ""}
	stdin, err := child.StdinPipe()
	if err != nil {
		t.Fatal(err)
	}
	stdout, err := child.StdoutPipe()
	if err != nil {
		t.Fatal(err)
	}
	if err := child.Start(); err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = child.Process.Kill(); _ = child.Wait() })
	// Start returns while the exec is still under way, and until its end Linux shows no arguments: the byte that comes
	// back says that cat runs.
	if _, err := stdin.Write([]byte("x")); err != nil {
		t.Fatal(err)
	}
	if _, err := io.ReadFull(stdout, make([]byte, 1)); err != nil {
		t.Fatal(err)
	}
	if got, err := Args(child.Process.Pid); err != nil || !slices.Equal(got, child.Args) {
		t.Errorf("Args(child) = %q, %v; want %q", got, err, child.Args)
	}
	for _, pid := range []int{0, -1, 1 << 30} {
		if got, err := Args(pid); err == nil {
			t.Errorf("Args(%d) = %q, want an error", pid, got)
		}
	}
}
