package protocol

import (
	"path/filepath"
	"regexp"
	"slices"
	"strings"
)

// The files of a team's work items (4.4.14, capability board.files). What a
// file is called and which work item has it is a change of the board; its
// bytes are with the backend. An adapter reads them from a path that it is
// given and writes them to one, so that none pass over its stdout.

// CapabilityBoardFiles is what an adapter with `file push`, `file read` and
// `file missing` advertises (4.7), and what a registration's server_capabilities names when
// the backend it registered with keeps files (4.4.2).
const CapabilityBoardFiles = "board.files"

// The details.reason of the `config` failure of the two commands (4.4.14):
// at a server that keeps no files, and for a team that has them not on.
const (
	ReasonServerLacksFiles = "server_lacks_board_files"
	ReasonFilesNotOn       = "files_not_on"
)

// ReasonNoSuchFile is the details.reason of the `not_found` failure of a
// `file read`: no work item of the board has the file.
const ReasonNoSuchFile = "no_such_file"

// The details.reason of what a `file push` is refused with (4.4.14).
const (
	ReasonFileTooLarge  = "too_large"
	ReasonFilesFull     = "team_full"
	ReasonFilesDiskFull = "disk_full"
	ReasonFilesAnHour   = "files_an_hour"
	// ReasonAnotherFile: the bytes are not those of the file that the board
	// names by the push's file_id.
	ReasonAnotherFile = "another_file"
)

// MaxMissingFiles is how many ids one `file missing` answers with at most.
const MaxMissingFiles = 1000

var (
	fileID    = regexp.MustCompile(`^[0-9a-f]{16}$`)
	filePrint = regexp.MustCompile(`^sha256:[0-9a-f]{64}$`)
)

// A BoardFile is what a backend says a file is, read from its bytes: the
// members a change of the board has of it, beside its name (4.4.14).
type BoardFile struct {
	ID   string `json:"id"`
	Size int64  `json:"size,omitzero"`
	// Kind is a media type.
	Kind string `json:"kind,omitzero"`
	// Print is "sha256:" and the 64 hexadecimal digits of the bytes' SHA-256.
	Print string `json:"print"`
	// Wide and High are a picture's two sides, and Small says that the
	// backend has a small version of it beside it.
	Wide  int  `json:"wide,omitzero"`
	High  int  `json:"high,omitzero"`
	Small bool `json:"small,omitzero"`
}

func (f *BoardFile) validate(field string) error {
	switch {
	case !fileID.MatchString(f.ID):
		return errInvalidValue(field+".id", "sixteen hexadecimal digits")
	case !filePrint.MatchString(f.Print):
		return errInvalidValue(field+".print", "sha256: and 64 hexadecimal digits")
	case f.Size < 0 || f.Wide < 0 || f.High < 0:
		return errInvalidValue(field, "a file whose size and sides are none below 0")
	}
	return nil
}

// FilePush is the stdin of `file push`: the file at Path, which is absolute,
// is given to the backend.
type FilePush struct {
	Path string `json:"path"`
	// FileID is the id by which the team's board names the file already, for
	// one whose bytes the backend lacks because the team came from another.
	FileID string `json:"file_id,omitzero"`
}

// Validate implements Validator.
func (p *FilePush) Validate() error {
	if p.FileID != "" && !fileID.MatchString(p.FileID) {
		return errInvalidValue("file_id", "sixteen hexadecimal digits")
	}
	return absolutePath("path", p.Path)
}

// FilePushResult is the result of `file push`. The file is on no work item
// until a change of the board names it by File.ID.
type FilePushResult struct {
	File BoardFile `json:"file"`
}

// Validate implements Validator.
func (r *FilePushResult) Validate() error { return r.File.validate("file") }

// FileRead is the stdin of `file read`: the file is written to Path, which
// is absolute, in the place of what is there.
type FileRead struct {
	FileID string `json:"file_id"`
	Path   string `json:"path"`
}

// Validate implements Validator.
func (r *FileRead) Validate() error {
	if err := requireString("file_id", r.FileID); err != nil {
		return err
	}
	if !fileID.MatchString(r.FileID) {
		return errInvalidValue("file_id", "sixteen hexadecimal digits")
	}
	return absolutePath("path", r.Path)
}

// FileReadResult is the result of `file read`: what was written.
type FileReadResult struct {
	File BoardFile `json:"file"`
}

// Validate implements Validator.
func (r *FileReadResult) Validate() error { return r.File.validate("file") }

// FileMissing is the stdin of `file missing`: which files that the board
// names does the backend lack, of the ids after After. CannotCome is what an
// owner who brings the files of a team that moved could not bring and never
// will: none of these is exempt any more.
type FileMissing struct {
	After      string   `json:"after,omitzero"`
	CannotCome []string `json:"cannot_come,omitempty"`
}

// Validate implements Validator.
func (m *FileMissing) Validate() error {
	if m.After != "" && !fileID.MatchString(m.After) {
		return errInvalidValue("after", "sixteen hexadecimal digits")
	}
	if len(m.CannotCome) > MaxMissingFiles || slices.ContainsFunc(m.CannotCome, func(id string) bool { return !fileID.MatchString(id) }) {
		return errInvalidValue("cannot_come", "at most 1000 ids of sixteen hexadecimal digits")
	}
	return nil
}

// FileMissingResult is the result of `file missing`: ids in their order, and
// whether there are more after the last of them. Exempt is there for an owner
// of a team that moved here, where the backend has a bound for an hour: how
// many of the files that it lacked at the move still come without it.
type FileMissingResult struct {
	FileIDs []string `json:"file_ids"`
	More    bool     `json:"more"`
	Exempt  *int     `json:"exempt,omitempty"`
}

// Validate implements Validator.
func (r *FileMissingResult) Validate() error {
	last := ""
	for _, id := range r.FileIDs {
		if !fileID.MatchString(id) || id <= last {
			return errInvalidValue("file_ids", "ids of sixteen hexadecimal digits, each after the one before")
		}
		last = id
	}
	if r.More && last == "" {
		return errInvalidValue("more", "false where there are none")
	}
	if r.Exempt != nil && *r.Exempt < 0 {
		return errInvalidValue("exempt", "0 or more")
	}
	return nil
}

func absolutePath(field, path string) error {
	if err := requireString(field, path); err != nil {
		return err
	}
	// The one system's paths are read on the other too, in the examples.
	if !filepath.IsAbs(path) && !strings.HasPrefix(path, "/") || strings.ContainsRune(path, 0) {
		return errInvalidValue(field, "an absolute path")
	}
	return nil
}
