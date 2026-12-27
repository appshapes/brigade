//go:build !windows

package boardexchange

import (
	"path/filepath"
	"syscall"
	"testing"
)

// TestReleaseFreesALockThatAChildHasToo: a child that is being started has
// this process's descriptors until it is another program, and the board is
// free for the next exchange all the same.
func TestReleaseFreesALockThatAChildHasToo(t *testing.T) {
	t.Parallel()
	root := t.TempDir()
	place := Place{Folder: filepath.Join(root, "board"), StateDir: filepath.Join(root, "state"), TeamKey: "key"}
	x, err := Take(place, nil, nil)
	if err != nil {
		t.Fatal(err)
	}
	child, err := syscall.Dup(int(x.lock.Fd()))
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = syscall.Close(child) }()
	x.Release()
	next, err := Take(place, nil, nil)
	if err != nil {
		t.Fatalf("after the release: %v", err)
	}
	next.Release()
}
