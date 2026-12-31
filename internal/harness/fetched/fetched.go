// Package fetched is the folder on this machine where a session's fetched
// files are (work item 785): the files of work items, which are teammates'
// and of whatever kind. They are outside every checkout, readable by their
// owner alone, and deleted once nobody fetched them again for a while.
package fetched

import (
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"time"
	"unicode"
	"unicode/utf8"

	"github.com/appshapes/brigade/internal/adapterkit"
)

// KeptFor is how long a file is kept after it was last fetched.
const KeptFor = 7 * 24 * time.Hour

// dirName is the folder's name under Brigade's state directory.
const dirName = "files"

// maxNameBytes is the length of a file's name here: file systems take 255.
const maxNameBytes = 180

// Dir is the folder.
func Dir(stateDir string) string { return filepath.Join(stateDir, dirName) }

// Place makes the folder of the file with that id and says where in it the
// file goes, by the number of its work item and the name it has on the board.
func Place(stateDir, id string, number int, name string) (string, error) {
	dir := filepath.Join(Dir(stateDir), id)
	if err := adapterkit.MkdirPrivate(dir); err != nil {
		return "", err
	}
	return filepath.Join(dir, Name(number, name)), nil
}

// Name is a teammate's name of a file as a name on this machine: the work
// item's number, "-", and of the name its letters, digits, ".", "-" and "_".
//
// The number is not for looks. A harness takes some files for instructions
// by their name alone, in the folder it works in and in those below, and the
// next release of one can know another name. With the number before it no
// file has the name that somebody gave it, so none of them is one. It also
// begins with nothing that makes it a flag, hides it or names a device, and a
// shell reads it as one word.
func Name(number int, name string) string {
	name = strings.Map(func(r rune) rune {
		if r != utf8.RuneError && (unicode.IsLetter(r) || unicode.IsDigit(r) || strings.ContainsRune(".-_", r)) {
			return r
		}
		return '_'
	}, name)
	ending := filepath.Ext(name)
	if len(ending) > 20 {
		ending = ""
	}
	stem := strings.TrimSuffix(name, ending)
	for len(stem)+len(ending) > maxNameBytes {
		_, last := utf8.DecodeLastRuneInString(stem)
		stem = stem[:len(stem)-last]
	}
	name = strings.TrimRight(stem+ending, ".")
	if name == "" {
		name = "file"
	}
	return strconv.Itoa(number) + "-" + name
}

// Prune deletes the files that were last fetched longer than KeptFor ago.
// Best effort.
func Prune(stateDir string, now time.Time) {
	dirs, err := os.ReadDir(Dir(stateDir))
	if err != nil {
		return
	}
	for _, d := range dirs {
		if !d.IsDir() {
			continue
		}
		dir := filepath.Join(Dir(stateDir), d.Name())
		files, err := os.ReadDir(dir)
		if err != nil {
			continue
		}
		for _, f := range files {
			if info, err := f.Info(); err == nil && info.Mode().IsRegular() && now.Sub(info.ModTime()) > KeptFor {
				_ = os.Remove(filepath.Join(dir, f.Name()))
			}
		}
		// It goes when nothing is in it. A file on its way has the folder's
		// age, so an empty one that is new is left alone.
		if info, err := d.Info(); err == nil && now.Sub(info.ModTime()) > time.Hour {
			_ = os.Remove(dir)
		}
	}
}
