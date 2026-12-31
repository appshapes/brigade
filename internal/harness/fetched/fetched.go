// Package fetched is the folder on this machine where a session's fetched
// files are (work item 785): the files of work items, which are teammates'
// and of whatever kind. They are outside every checkout, readable by their
// owner alone, and deleted once nobody fetched them again for a while.
package fetched

import (
	"os"
	"path/filepath"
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
// file goes, under the name it has on the board, cleaned.
func Place(stateDir, id, name string) (string, error) {
	dir := filepath.Join(Dir(stateDir), id)
	if err := adapterkit.MkdirPrivate(dir); err != nil {
		return "", err
	}
	return filepath.Join(dir, Clean(name)), nil
}

// Clean is a teammate's name of a file as a name on this machine: letters,
// digits, "." , "-" and "_", so that a shell reads it as one word whatever it
// was, no file system refuses it, and it begins with none of what makes it a
// flag or hides it.
func Clean(name string) string {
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
	device, _, _ := strings.Cut(strings.ToUpper(name), ".")
	if name == "" || strings.ContainsRune(".-", rune(name[0])) || isDevice(device) {
		return "_" + name
	}
	return name
}

// isDevice reports whether Windows takes the name for a device's.
func isDevice(name string) bool {
	switch name {
	case "CON", "PRN", "AUX", "NUL":
		return true
	}
	return len(name) == 4 && (strings.HasPrefix(name, "COM") || strings.HasPrefix(name, "LPT")) && name[3] >= '0' && name[3] <= '9'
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
