//go:build !longlimits

package limits

import "os"

const (
	// Times is what a limit is multiplied with.
	Times = 1
	// Tag is the build tag this program was built with, for a test that builds another one: none.
	Tag = ""
)

// Flush writes a file through to the drive. On macOS that is the full flush (F_FULLFSYNC), which empties the
// drive's own cache and which everybody on the machine waits for.
func Flush(f *os.File) error { return f.Sync() }
