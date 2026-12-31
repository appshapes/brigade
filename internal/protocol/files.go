package protocol

import (
	"path/filepath"
	"regexp"
	"strings"
)

// The files of a team's work items (4.4.14, capability board.files). What a
// file is called and which work item has it is a change of the board; its
// bytes are with the backend. An adapter reads them from a path that it is
// given and writes them to one, so that none pass over its stdout.

// CapabilityBoardFiles is what an adapter with `file push` and `file read`
// advertises (4.7), and what a registration's server_capabilities names when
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
)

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
}

// Validate implements Validator.
func (p *FilePush) Validate() error { return absolutePath("path", p.Path) }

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
