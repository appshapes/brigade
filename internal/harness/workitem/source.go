package workitem

import (
	"errors"
	"io/fs"
	"os"
	"path/filepath"

	"github.com/appshapes/brigade/internal/adapterkit"
)

// A source is what a board's files are read from.
type source interface {
	// list lists a directory of the board, which must be a real
	// directory. One that does not exist yet has no entries. A symlink, or
	// anything else that is not a directory, is a teammate's file like any
	// other in a synced folder: it is not followed, and counts as one thing
	// skipped. Any other failure is the caller's to report.
	list(dir string) (entries []fs.DirEntry, skipped int, err error)
	// open opens a file, and no symlink.
	open(path string) (fs.File, error)
}

// disk is a folder of this machine: where every command reads a board.
type disk struct{}

func (disk) list(dir string) ([]fs.DirEntry, int, error) {
	return entriesOf(os.Lstat, os.ReadDir, dir)
}

func (disk) open(path string) (fs.File, error) {
	return adapterkit.OpenNoFollow(path, os.O_RDONLY, 0)
}

// ReadFS folds a board that is in no folder, by the rules of Read. It is for
// the rules' cases (package boardcases), which hold boards at the caps: a
// busy machine takes minutes to write and to delete their thousands of files
// (work item 607). Nothing in the shipped binary calls it.
func ReadFS(fsys fs.FS) (*Board, error) {
	return readFrom(files{fsys}, ".")
}

type files struct{ fsys fs.FS }

func (f files) list(dir string) ([]fs.DirEntry, int, error) {
	return entriesOf(
		func(dir string) (fs.FileInfo, error) { return fs.Stat(f.fsys, dir) },
		func(dir string) ([]fs.DirEntry, error) { return fs.ReadDir(f.fsys, dir) },
		filepath.ToSlash(dir))
}

func (f files) open(path string) (fs.File, error) {
	return f.fsys.Open(filepath.ToSlash(path))
}

func entriesOf(stat func(string) (fs.FileInfo, error), read func(string) ([]fs.DirEntry, error), dir string) ([]fs.DirEntry, int, error) {
	fi, err := stat(dir)
	switch {
	case errors.Is(err, fs.ErrNotExist):
		return nil, 0, nil
	case err != nil:
		return nil, 0, err
	case !fi.IsDir():
		return nil, 1, nil
	}
	entries, err := read(dir)
	if errors.Is(err, fs.ErrNotExist) {
		return nil, 0, nil
	}
	return entries, 0, err
}
