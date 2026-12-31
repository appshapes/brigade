package workitem

import "slices"

// filing.go is what a command does with a work item's files: the rules of
// the app's act (server/crates/brigade-board, act/filing.rs).

// MaxFiles is how many files a work item can have.
const MaxFiles = 100

// FileName is the name a file goes by: on one line, and nothing of a path.
func FileName(name string) string { return fileName(name) }

// FilesNamed is the files of all with that id, or with that name when none
// has the id.
func FilesNamed(all []File, name string) []File {
	var out []File
	for _, f := range all {
		if f.ID == name {
			return []File{f}
		}
		if f.Name == name {
			out = append(out, f)
		}
	}
	return out
}

// CanAddFile reports whether the item takes one more file.
func (it *Item) CanAddFile() bool {
	return len(it.Files) < MaxFiles && len(it.Files)+len(it.FilesGone) < maxFilesRead
}

// ChangeFile writes one change of the item's files: f as the server says it
// is, or that the one with its id is gone, or no longer.
func (s Store) ChangeFile(it *Item, f FileFields, who Author) error {
	if it.seq >= MaxSeq || it.changes >= MaxChanges {
		return ErrFull
	}
	if f.Gone == nil {
		cleaned := cleanFiles([]FileFields{f})
		if len(cleaned) == 0 || !it.CanAddFile() {
			return ErrFull
		}
		f = cleaned[0]
	}
	return s.write(&Change{
		Item: it.ID, Seq: it.seq + 1, By: who.Member, ByID: who.ID, WaitingID: who.WaitingID, Session: who.Session, Files: []FileFields{f},
	}, ItemsDir, it.ID)
}

// HasFile is the file that the item has of these bytes under this name.
func (it *Item) HasFile(name, sum string) *File {
	if i := slices.IndexFunc(it.Files, func(f File) bool { return f.Name == name && f.Print == sum }); i >= 0 {
		return &it.Files[i]
	}
	return nil
}
