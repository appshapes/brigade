package stub

import (
	"crypto/sha256"
	"encoding/base64"
	"encoding/hex"
	"maps"
	"net/http"
	"slices"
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
		FileID  string `json:"file_id"`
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
	if in.FileID != "" {
		id = in.FileID
		prints, ok := s.boardOf(in.TeamRef).files()[id]
		switch {
		case !fileID.MatchString(id):
			return nil, invalid("file_id", "invalid_value", "file_id is sixteen hexadecimal digits")
		case !ok:
			return nil, noSuchFile("no work item of the board has such a file")
		case len(prints) != 1 || prints[0] != in.Print:
			return nil, &protocol.Error{Code: protocol.CodeConflict, Message: "the board has another file under this name", Details: map[string]string{"reason": protocol.ReasonAnotherFile}}
		}
	}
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
	if _, ok := s.boardOf(in.TeamRef).files()[in.FileID]; !ok {
		return nil, noSuchFile("no work item of the board has such a file")
	}
	if one == nil || !one.isWhole() {
		return nil, noSuchFile("this server does not have that file, or does not have it yet")
	}
	at := min(in.At, one.size)
	piece := one.bytes[at:min(at+maxPieceBytes, one.size)]
	return &readFile{File: one.file(in.FileID), At: in.At, Bytes: base64.StdEncoding.EncodeToString(piece)}, nil
}

func noSuchFile(says string) *protocol.Error {
	return &protocol.Error{Code: protocol.CodeNotFound, Message: says, Details: map[string]string{"reason": protocol.ReasonNoSuchFile}}
}

// fileMissing answers which files that the board names are not here.
func (s *Server) fileMissing(c *call) (any, *protocol.Error) {
	if perr := s.inTeam(c); perr != nil {
		return nil, perr
	}
	var in struct {
		TeamRef string `json:"team_ref"`
		After   string `json:"after"`
	}
	if protocol.Unmarshal(c.body, &in) != nil {
		return nil, invalid("body", "wrong_type", "a member has another type than the contract's")
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	res := &protocol.FileMissingResult{}
	for _, id := range slices.Sorted(maps.Keys(s.boardOf(in.TeamRef).files())) {
		if one := s.files[in.TeamRef][id]; id <= in.After || one != nil && one.isWhole() {
			continue
		}
		if len(res.FileIDs) == protocol.MaxMissingFiles {
			res.More = true
			break
		}
		res.FileIDs = append(res.FileIDs, id)
	}
	return res, nil
}

// marksOneThatIsHere says whether a pushed change marks a file as gone for
// good that the server has: that is the server's to say. s.mu is held.
func (s *Server) marksOneThatIsHere(team string, one change) bool {
	var says struct {
		Files []struct {
			ID      string `json:"id"`
			Gone    bool   `json:"gone"`
			ForGood bool   `json:"for_good"`
		} `json:"files"`
	}
	if !strings.HasPrefix(one.Path, "items/") || protocol.Unmarshal([]byte(one.Content), &says) != nil {
		return false
	}
	for _, file := range says.Files {
		if here := s.files[team][file.ID]; file.Gone && file.ForGood && here != nil && here.isWhole() {
			return true
		}
	}
	return false
}

// files is the fingerprints of each file that a work item has, by the board's
// changes: one, unless work items differ in it. For this and for
// the mark above the stub reads a change, and it reads no more of it: in each work item, a
// file is what its first change said, and there or not as the last one did.
func (b *board) files() map[string][]string {
	type said struct{ first, last, print, id string }
	of := map[string]*said{}
	gone := map[string]bool{}
	for _, one := range b.changes {
		folder := one.Path[:strings.LastIndexByte(one.Path, '/')]
		var says struct {
			Files []struct {
				ID    string `json:"id"`
				Print string `json:"print"`
				Gone  bool   `json:"gone"`
			} `json:"files"`
		}
		if !strings.HasPrefix(folder, "items/") || protocol.Unmarshal([]byte(one.Content), &says) != nil {
			continue
		}
		for _, file := range says.Files {
			key := folder + " " + file.ID
			if of[key] == nil {
				of[key] = &said{id: file.ID}
			}
			is := of[key]
			if !file.Gone && (is.first == "" || one.Path < is.first) {
				is.first, is.print = one.Path, file.Print
			}
			if one.Path > is.last {
				is.last, gone[key] = one.Path, file.Gone
			}
		}
	}
	files := map[string][]string{}
	for key, is := range of {
		if is.first != "" && !gone[key] && !slices.Contains(files[is.id], is.print) {
			files[is.id] = append(files[is.id], is.print)
		}
	}
	return files
}
