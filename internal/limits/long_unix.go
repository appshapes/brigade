//go:build longlimits && (darwin || linux)

package limits

import (
	"errors"
	"os"
	"syscall"
)

// Flush hands a file to the drive with the plain fsync, which on macOS does not wait for the drive's own cache: a test
// has nothing to keep through a power cut, and everybody on the machine waits for a full flush.
func Flush(f *os.File) error {
	conn, err := f.SyscallConn()
	if err != nil {
		return err
	}
	var failed error
	err = conn.Control(func(fd uintptr) {
		for {
			if failed = syscall.Fsync(int(fd)); !errors.Is(failed, syscall.EINTR) {
				return
			}
		}
	})
	if err != nil {
		return err
	}
	if failed != nil {
		return &os.PathError{Op: "sync", Path: f.Name(), Err: failed}
	}
	return nil
}
