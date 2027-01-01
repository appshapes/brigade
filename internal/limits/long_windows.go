//go:build longlimits && windows

package limits

import "os"

// Flush writes a file through to the drive, as what ships does: Windows has one flush.
func Flush(f *os.File) error { return f.Sync() }
