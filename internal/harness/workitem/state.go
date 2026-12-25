// state.go names the board's state without reading a change (work item
// 501, ADR 0047). The store never writes a change file twice and never
// removes one: every change is a new name through WriteAtomic, its
// sequence, its time and four random bytes (store.go's write). So the
// names of the change files say whether anything was added since a page
// was written, and TestStateMovesWithEveryChange holds that.

package workitem

import (
	"crypto/sha256"
	"encoding/hex"
	"path/filepath"
)

// State is a hash of the names the reader takes as changes (isChangeName)
// in the lists, the roadmap's order and the directory of each person, work
// item, project and requirement, by the reader's own walk
// (source.list; a symlink is followed nowhere, and a directory that is not one
// holds nothing). It reads directory listings only, never a file. File sync's marker and a file still arriving under
// a temporary name are no change and do not move it. A folder that does
// not exist yet is the empty board's state, as Read takes it; a directory
// that cannot be listed is an error.
func State(folder string) (string, error) {
	h := sha256.New()
	add := func(rel string) error {
		entries, _, err := disk{}.list(filepath.Join(folder, filepath.FromSlash(rel)))
		if err != nil {
			return err
		}
		for i, d := range entries {
			if i >= 2*MaxChanges {
				break
			}
			if isChangeName(d) {
				_, _ = h.Write([]byte(rel + "/" + d.Name() + "\x00"))
			}
		}
		return nil
	}
	if err := add(ListsDir); err != nil {
		return "", err
	}
	if err := add(RoadmapDir); err != nil {
		return "", err
	}
	for _, below := range []struct {
		dir string
		cap int
	}{{PeopleDir, MaxPeople}, {ItemsDir, MaxItems}, {ProjectsDir, MaxProjects}, {RequirementsDir, MaxRequirements}, {ReleasesDir, MaxReleases}} {
		entries, _, err := disk{}.list(filepath.Join(folder, below.dir))
		if err != nil {
			return "", err
		}
		for i, d := range entries {
			if i >= 2*below.cap {
				break
			}
			// A symlink is not a directory to DirEntry, so none is followed.
			if !d.IsDir() || !ValidID(d.Name()) {
				continue
			}
			if err := add(below.dir + "/" + d.Name()); err != nil {
				return "", err
			}
		}
	}
	return hex.EncodeToString(h.Sum(nil)), nil
}
