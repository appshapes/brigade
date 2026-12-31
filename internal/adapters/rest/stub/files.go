package stub

import (
	"crypto/sha256"
	"encoding/base64"
	"encoding/hex"
	"net/http"
	"strings"

	"github.com/appshapes/brigade/internal/protocol"
)

// The files of the contract's section 3g, kept in memory: what a file is, its
// bytes say. The stub knows a picture by its first bytes and never its sides.

// capBoardFiles is what /v1/info and the answer to a registration list when
// the server keeps files.
const capBoardFiles = "board.files"

// The bounds of section 3g. The most a file has is the server's own.
const (
	maxPieceBytes = 512 << 10
	maxFileBytes  = 25_000_000
)

// A kept is one file, whole or on its way, as it was announced.
type kept struct {
	size  int64
	print string
	bytes []byte
}

func (k *kept) isWhole() bool { return int64(len(k.bytes)) == k.size }

func (k *kept) file(id string) *protocol.BoardFile {
	kind, _, _ := strings.Cut(http.DetectContentType(k.bytes), ";")
	return &protocol.BoardFile{ID: id, Size: k.size, Kind: kind, Print: k.print}
}

type pushedFile struct {
	Here int64               `json:"here"`
	File *protocol.BoardFile `json:"file,omitzero"`
}

type readFile struct {
	File  *protocol.BoardFile `json:"file"`
	At    int64               `json:"at"`
	Bytes string              `json:"bytes"`
}

func printOf(bytes []byte) string {
	sum := sha256.Sum256(bytes)
	return "sha256:" + hex.EncodeToString(sum[:])
}

// filePush answers one piece of a file that is given.
func (s *Server) filePush(c *call) (any, *protocol.Error) {
	if perr := s.inTeam(c); perr != nil {
		return nil, perr
	}
	var in struct {
		TeamRef string `json:"team_ref"`
		Upload  string `json:"upload"`
		Size    int64  `json:"size"`
		Print   string `json:"print"`
		At      int64  `json:"at"`
		Bytes   string `json:"bytes"`
	}
	if protocol.Unmarshal(c.body, &in) != nil {
		return nil, invalid("body", "wrong_type", "a member has another type than the contract's")
	}
	bytes, err := base64.StdEncoding.DecodeString(in.Bytes)
	switch {
	case in.Upload == "":
		return nil, invalid("upload", "required", "required member upload is missing or empty")
	case len(in.Upload) != 36:
		return nil, invalid("upload", "invalid_value", "upload is a UUID")
	case err != nil:
		return nil, invalid("bytes", "invalid_value", "bytes is base64")
	case len(bytes) > maxPieceBytes:
		return nil, invalid("bytes", "too_long", "a piece has 512 KiB at most")
	case in.Size < 0 || in.Size > maxFileBytes:
		return nil, invalid("size", "too_large", "The largest file this server takes is 25 MB.")
	case len(in.Print) != 71 || !strings.HasPrefix(in.Print, "sha256:"):
		return nil, invalid("print", "invalid_value", "print is sha256: and 64 hexadecimal digits")
	case in.At < 0 || in.At+int64(len(bytes)) > in.Size:
		return nil, invalid("piece", "invalid_value", "a piece is within the size of the file")
	}
	id := printOf([]byte(in.TeamRef + "\n" + c.who.ref + "\n" + strings.ToLower(in.Upload)))[7:23]
	s.mu.Lock()
	defer s.mu.Unlock()
	files := s.files[in.TeamRef]
	if files == nil {
		files = map[string]*kept{}
		s.files[in.TeamRef] = files
	}
	one := files[id]
	if one == nil {
		one = &kept{size: in.Size, print: in.Print}
		files[id] = one
	}
	if one.size != in.Size || one.print != in.Print {
		return nil, &protocol.Error{Code: protocol.CodeConflict, Message: "another file was sent under this name", Details: map[string]string{"reason": "another_file"}}
	}
	if known := int64(len(one.bytes)) - in.At; known >= 0 && known < int64(len(bytes)) {
		one.bytes = append(one.bytes, bytes[known:]...)
	}
	if !one.isWhole() {
		return &pushedFile{Here: int64(len(one.bytes))}, nil
	}
	if printOf(one.bytes) != one.print {
		delete(files, id)
		return nil, &protocol.Error{Code: protocol.CodeConflict, Message: "the file did not come as it was sent", Details: map[string]string{"reason": "not_as_sent"}}
	}
	return &pushedFile{Here: one.size, File: one.file(id)}, nil
}

// fileRead answers one piece of a file that a work item has.
func (s *Server) fileRead(c *call) (any, *protocol.Error) {
	if perr := s.inTeam(c); perr != nil {
		return nil, perr
	}
	var in struct {
		TeamRef string `json:"team_ref"`
		FileID  string `json:"file_id"`
		At      int64  `json:"at"`
	}
	if protocol.Unmarshal(c.body, &in) != nil {
		return nil, invalid("body", "wrong_type", "a member has another type than the contract's")
	}
	switch {
	case in.FileID == "":
		return nil, invalid("file_id", "required", "required member file_id is missing or empty")
	case !fileID.MatchString(in.FileID):
		return nil, invalid("file_id", "invalid_value", "file_id is sixteen hexadecimal digits")
	case in.At < 0:
		return nil, invalid("at", "out_of_range", "at is 0 or more")
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	one := s.files[in.TeamRef][in.FileID]
	if one == nil || !one.isWhole() || !s.boardOf(in.TeamRef).has(in.FileID) {
		return nil, &protocol.Error{Code: protocol.CodeNotFound, Message: "no work item of the board has such a file", Details: map[string]string{"reason": protocol.ReasonNoSuchFile}}
	}
	at := min(in.At, one.size)
	piece := one.bytes[at:min(at+maxPieceBytes, one.size)]
	return &readFile{File: one.file(in.FileID), At: in.At, Bytes: base64.StdEncoding.EncodeToString(piece)}, nil
}

// has reports whether a work item has the file by the board's changes. This
// is the one thing the stub reads a change for, and it reads no more of it:
// in each work item, whatever its last change of the file said.
func (b *board) has(id string) bool {
	last := map[string]change{}
	has := map[string]bool{}
	for _, one := range b.changes {
		folder := one.Path[:strings.LastIndexByte(one.Path, '/')]
		var said struct {
			Files []struct {
				ID   string `json:"id"`
				Gone bool   `json:"gone"`
			} `json:"files"`
		}
		if !strings.HasPrefix(folder, "items/") || protocol.Unmarshal([]byte(one.Content), &said) != nil {
			continue
		}
		for _, file := range said.Files {
			if file.ID == id && one.Path > last[folder].Path {
				last[folder], has[folder] = one, !file.Gone
			}
		}
	}
	for _, is := range has {
		if is {
			return true
		}
	}
	return false
}
