package rest

import (
	"context"
	"crypto/rand"
	"crypto/sha256"
	"encoding/base64"
	"encoding/hex"
	"errors"
	"fmt"
	"hash"
	"io"
	"os"
	"path/filepath"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit"
	adapterlog "github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/limits"
	"github.com/appshapes/brigade/internal/protocol"
)

// The files of work items (4.4.14): `file push` and `file read`, each as
// many requests of the contract's section 3g as the file has pieces, and
// `file missing`.

// A piece is made smaller when it did not get through, because a server
// waits only so long for a request's body, and larger again after that.
const (
	mostPiece  = 512 << 10
	leastPiece = 64 << 10
	// pieceTries is how often one place in a file is tried.
	pieceTries = 4
)

// pieceWait is the pause before a piece is tried again, times the tries so
// far.
const pieceWait = 500 * time.Millisecond

type filePushBody struct {
	TeamRef string `json:"team_ref"`
	Upload  string `json:"upload"`
	FileID  string `json:"file_id,omitzero"`
	Size    int64  `json:"size"`
	Print   string `json:"print"`
	At      int64  `json:"at"`
	Bytes   string `json:"bytes"`
}

// filePushAnswer is how much of the file the server has, and what it is once
// that is all of it.
type filePushAnswer struct {
	Here int64               `json:"here"`
	File *protocol.BoardFile `json:"file,omitzero"`
}

func (a *filePushAnswer) Validate() error {
	if a.File == nil {
		return nil
	}
	return (&protocol.FilePushResult{File: *a.File}).Validate()
}

type fileReadBody struct {
	TeamRef string `json:"team_ref"`
	FileID  string `json:"file_id"`
	At      int64  `json:"at"`
}

type fileMissingBody struct {
	TeamRef    string   `json:"team_ref"`
	After      string   `json:"after,omitzero"`
	CannotCome []string `json:"cannot_come,omitempty"`
}

type fileReadAnswer struct {
	File  protocol.BoardFile `json:"file"`
	At    int64              `json:"at"`
	Bytes string             `json:"bytes"`
}

func (a *fileReadAnswer) Validate() error {
	return (&protocol.FileReadResult{File: a.File}).Validate()
}

// fileCommand dispatches the `file *` convention group.
func (c *command) fileCommand() (any, error) {
	switch c.verb {
	case "push":
		in := &protocol.FilePush{}
		if err := c.readBoardInput(in); err != nil {
			return nil, err
		}
		return c.filePush(in)
	case "read":
		in := &protocol.FileRead{}
		if err := c.readBoardInput(in); err != nil {
			return nil, err
		}
		return c.fileRead(in)
	case "missing":
		in := &protocol.FileMissing{}
		if err := c.readBoardInput(in); err != nil {
			return nil, err
		}
		answer := &protocol.FileMissingResult{}
		if err := fileRefusal(c.call(pathFileMissing, &fileMissingBody{TeamRef: c.profile.TeamRef, After: in.After, CannotCome: in.CannotCome}, answer)); err != nil {
			return nil, err
		}
		return answer, nil
	default:
		return nil, errUsage("unknown file verb")
	}
}

// filePush gives the server a file. Its first request has none of the bytes:
// a server that does not know the path answers it before a long body is on
// its way, and one that refuses the file says so at once.
func (c *command) filePush(in *protocol.FilePush) (any, error) {
	unread := errInvalidField("path", "unreadable", "the file could not be read")
	file, err := adapterkit.OpenNoFollow(in.Path, os.O_RDONLY, 0)
	if err != nil {
		c.log.Debug("the file could not be opened", adapterlog.Err(err))
		return nil, unread
	}
	defer func() { _ = file.Close() }()
	if info, err := file.Stat(); err != nil || !info.Mode().IsRegular() {
		return nil, errInvalidField("path", "not_a_file", "path does not name a regular file")
	}
	sum := sha256.New()
	size, err := io.Copy(sum, file)
	if err != nil {
		return nil, unread
	}
	upload, err := newUpload()
	if err != nil {
		return nil, errInternal("the upload could not be named")
	}
	if in.FileID != "" {
		// The same at every try, so that one that broke off goes on.
		upload = uploadOf(in.FileID)
	}
	body := &filePushBody{TeamRef: c.profile.TeamRef, Upload: upload, FileID: in.FileID, Size: size, Print: printOf(sum)}
	piece, tries, bytes := 0, 0, make([]byte, mostPiece)
	for {
		n, err := file.ReadAt(bytes[:min(int64(piece), size-body.At)], body.At)
		if err != nil && !errors.Is(err, io.EOF) {
			return nil, unread
		}
		body.Bytes = base64.StdEncoding.EncodeToString(bytes[:n])
		answer := &filePushAnswer{}
		err = fileRefusal(c.call(pathFilePush, body, answer))
		switch {
		case err == nil && answer.File != nil:
			return &protocol.FilePushResult{File: *answer.File}, nil
		case err == nil && (answer.Here < 0 || answer.Here > size):
			return nil, errUnexpectedResponse("the backend has more of the file than there is")
		case err == nil && (answer.Here > body.At || piece == 0):
			body.At, tries = answer.Here, 0
			piece = min(max(piece*2, leastPiece*2), mostPiece)
			continue
		case err == nil:
			err = errUnexpectedResponse("the backend takes no more of the file")
		case piece == 0 && !isUnavailable(err):
			return nil, err
		}
		if tries++; tries >= pieceTries || !c.again(err, tries) {
			return nil, err
		}
		piece = max(piece/2, min(piece, leastPiece))
	}
}

// fileRead writes a file of the server's to a path: whole and as the server
// says it is, or not at all.
func (c *command) fileRead(in *protocol.FileRead) (any, error) {
	unwritten := errInvalidField("path", "unwritable", "the file could not be written")
	file, err := os.CreateTemp(filepath.Dir(in.Path), ".brigade-file-")
	if err != nil {
		c.log.Debug("the file could not be made", adapterlog.Err(err))
		return nil, unwritten
	}
	defer func() {
		_ = file.Close()
		// It has the name it was read for by now, if it is whole.
		_ = os.Remove(file.Name())
	}()
	sum := sha256.New()
	body := &fileReadBody{TeamRef: c.profile.TeamRef, FileID: in.FileID}
	var is *protocol.BoardFile
	for tries := 0; is == nil || body.At < is.Size; {
		answer := &fileReadAnswer{}
		if err := fileRefusal(c.call(pathFileRead, body, answer)); err != nil {
			if tries++; tries >= pieceTries || !c.again(err, tries) {
				return nil, err
			}
			continue
		}
		tries = 0
		bytes, err := base64.StdEncoding.DecodeString(answer.Bytes)
		end := body.At + int64(len(bytes))
		if err != nil || answer.At != body.At || answer.File.ID != in.FileID || end > answer.File.Size ||
			is != nil && *is != answer.File || len(bytes) == 0 && end < answer.File.Size {
			return nil, errUnexpectedResponse("the backend answered with another piece than the one that was asked for")
		}
		if _, err := io.MultiWriter(file, sum).Write(bytes); err != nil {
			return nil, unwritten
		}
		is, body.At = &answer.File, end
	}
	if printOf(sum) != is.Print {
		return nil, errUnexpectedResponse("the backend's file is not the one it says it is")
	}
	if err := errors.Join(limits.Flush(file), file.Close()); err != nil {
		return nil, unwritten
	}
	if err := adapterkit.RenameInto(file.Name(), in.Path); err != nil {
		c.log.Debug("the file could not be put in its place", adapterlog.Err(err))
		return nil, unwritten
	}
	return &protocol.FileReadResult{File: *is}, nil
}

// again waits before a piece is tried once more, and says whether it is to
// be: only what failed on its way is.
func (c *command) again(err error, tries int) bool {
	if !isUnavailable(err) {
		return false
	}
	select {
	case <-time.After(time.Duration(tries) * pieceWait):
		return true
	case <-c.ctx.Done():
		return false
	}
}

func isUnavailable(err error) bool {
	var perr *protocol.Error
	return errors.As(err, &perr) && perr.Code == protocol.CodeUnavailable && !errors.Is(err, context.Canceled)
}

// fileRefusal reads the `not_found` of a server that leaves section 3g out,
// and the answer of one whose team has the files not on.
func fileRefusal(err error) error {
	var perr *protocol.Error
	if !errors.As(err, &perr) {
		return err
	}
	switch reason := perr.Details["reason"]; {
	case reason == protocol.ReasonFilesNotOn:
		return errConfig("files are in trial on the team's server, and not on for this team: an owner of the team turns them on in the board's app", protocol.ReasonFilesNotOn)
	case perr.Code == protocol.CodeNotFound && reason != protocol.ReasonNoSuchFile:
		return errConfig("the team's server keeps no files; it needs brigade-server 0.77.0 or later, with people signing in to its app and --files not off", protocol.ReasonServerLacksFiles)
	}
	return err
}

func printOf(sum hash.Hash) string { return "sha256:" + hex.EncodeToString(sum.Sum(nil)) }

// newUpload is a new name for an upload, a random UUID: the server knows by
// it which file a piece is of.
func newUpload() (string, error) {
	var b [16]byte
	if _, err := rand.Read(b[:]); err != nil {
		return "", err
	}
	return uuidOf(b), nil
}

// uploadOf is the name of the upload of a file that the board names already.
func uploadOf(id string) string {
	sum := sha256.Sum256([]byte("brigade file\n" + id))
	return uuidOf([16]byte(sum[:16]))
}

func uuidOf(b [16]byte) string {
	b[6], b[8] = b[6]&0x0f|0x40, b[8]&0x3f|0x80
	return fmt.Sprintf("%x-%x-%x-%x-%x", b[:4], b[4:6], b[6:8], b[8:10], b[10:])
}
