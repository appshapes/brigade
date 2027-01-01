package protocol

import (
	"regexp"
	"unicode/utf8"
)

// The board of 4.4.11: a team's change files, exchanged with a backend that
// keeps them (capability board.exchange). A file is a path and a content,
// and neither ever changes. What the files add up to is the harness's
// affair: an adapter and a backend hand on a file they cannot read.

// CapabilityBoardExchange is what an adapter with the two board commands
// advertises (4.7), and what a registration's server_capabilities names
// when the backend it registered with keeps the team's board (4.4.2).
const CapabilityBoardExchange = "board.exchange"

// The bounds of 4.4.11.
const (
	// MaxBoardDocumentBytes caps the stdin and the stdout of the two board
	// commands, where every other command's stdin is at most 1 MiB (4.1):
	// one change of 1 MiB is longer as a JSON string.
	MaxBoardDocumentBytes = 8 << 20
	// MaxBoardChangeBytes caps one content, and all the contents of a push
	// of two or more.
	MaxBoardChangeBytes = 1 << 20
	// MaxBoardChanges caps the changes of one push and of one answer.
	MaxBoardChanges = 500
	// MaxBoardCursorChars caps a cursor, which is opaque.
	MaxBoardCursorChars = 256
	// MaxBoardEventBytes caps the line of a `board` event, under the 1 MiB
	// at which a reader drops a line (4.4.9).
	MaxBoardEventBytes = 512 << 10
)

// ReasonServerLacksBoard is the details.reason of the `config` failure of a
// board command at a server that keeps no boards (4.4.11).
const ReasonServerLacksBoard = "server_lacks_board_exchange"

// The reasons a change is refused for in a push's result. A reader takes one
// it does not know as refused all the same.
const (
	BoardRefusedPath     = "path"
	BoardRefusedTooLong  = "too_long"
	BoardRefusedNotJSON  = "not_json"
	BoardRefusedNotYours = "not_yours" // says of a file what the server alone says
)

// boardPath is the one form of a change file's path, and boardDevice the
// directories Windows keeps for its devices, which are refused beside it.
var (
	boardPath   = regexp.MustCompile(`^(?:[a-z0-9-]{1,32}/){1,2}[0-9]{9}-[0-9]{13}-[0-9a-f]{8}\.json$`)
	boardDir    = regexp.MustCompile(`^[a-z0-9-]{1,32}$`)
	boardDevice = regexp.MustCompile(`(?:^|/)(?:con|prn|aux|nul|com[0-9]|lpt[0-9])/`)
)

// ValidBoardPath reports whether path is one a change file can have: one or
// two directories of `a-z`, `0-9` and `-`, and a change's file name. No such
// path leaves the folder it is joined to, on any system.
func ValidBoardPath(path string) bool {
	return boardPath.MatchString(path) && !boardDevice.MatchString(path)
}

// ValidBoardDir reports whether name is one a directory of such a path can
// have.
func ValidBoardDir(name string) bool {
	return boardDir.MatchString(name) && !boardDevice.MatchString(name+"/")
}

// A BoardChange is one change file.
type BoardChange struct {
	Path    string `json:"path"`
	Content string `json:"content"`
}

// BoardPush is the stdin of `board push`.
type BoardPush struct {
	Changes []BoardChange `json:"changes"`
}

// Validate implements Validator. It checks the push and not its changes: a
// change with a path of another form, or a content that is not one, is
// answered under `refused`.
func (p *BoardPush) Validate() error {
	if len(p.Changes) == 0 {
		return errRequired("changes")
	}
	if n := len(p.Changes); n > MaxBoardChanges {
		return errTooLong("changes", MaxBoardChanges, n, "changes")
	}
	total := 0
	for i := range p.Changes {
		total += len(p.Changes[i].Content)
	}
	if len(p.Changes) > 1 && total > MaxBoardChangeBytes {
		return errTooLong("changes", MaxBoardChangeBytes, total, "bytes")
	}
	return nil
}

// A BoardRefused is one change of a push that the backend does not take.
type BoardRefused struct {
	Path   string `json:"path"`
	Reason string `json:"reason"`
}

// BoardPushResult is the result of `board push`. Every list is always
// there. A path in none of them did not fit in the answer, or the backend
// cannot tell yet whether it takes the change: it is pushed again.
type BoardPushResult struct {
	Accepted []string       `json:"accepted"`
	Known    []string       `json:"known"`
	Differs  []BoardChange  `json:"differs"`
	Refused  []BoardRefused `json:"refused"`
}

// Validate implements Validator.
func (r *BoardPushResult) Validate() error {
	return validBoardChanges("differs", r.Differs)
}

// BoardChangesRequest is the stdin of `board changes`. An absent `after` is
// the beginning.
type BoardChangesRequest struct {
	After string `json:"after,omitzero"`
	Limit *int   `json:"limit,omitzero"`
}

// Validate implements Validator.
func (r *BoardChangesRequest) Validate() error {
	if r.Limit != nil && (*r.Limit < 1 || *r.Limit > MaxBoardChanges) {
		return errOutOfRange("limit", 1, MaxBoardChanges)
	}
	return optionalText("after", r.After, MaxBoardCursorChars)
}

// BoardChangesResult is the result of `board changes`: what the backend has
// after the cursor given, in the order it got it.
type BoardChangesResult struct {
	Changes []BoardChange `json:"changes"`
	// Cursor stands for everything up to the last of Changes.
	Cursor string `json:"cursor"`
	// More says that there is more after Cursor already.
	More bool `json:"more"`
	// Reset says that the backend does not know the cursor given, and that
	// Changes begin at the beginning.
	Reset bool `json:"reset"`
}

// Validate implements Validator.
func (r *BoardChangesResult) Validate() error {
	if err := requireString("cursor", r.Cursor); err != nil {
		return err
	}
	if err := capRunes("cursor", r.Cursor, MaxBoardCursorChars); err != nil {
		return err
	}
	return validBoardChanges("changes", r.Changes)
}

// WatchBoard is the `board` event of `message watch` (4.4.9): the answer a
// `board changes` would have given, for the cursor the watch follows from.
// Changes that do not fit in the line come as none, with More, and with the
// cursor as it was: absent, then, for the beginning.
type WatchBoard struct {
	Event   string        `json:"event"`
	Changes []BoardChange `json:"changes"`
	Cursor  string        `json:"cursor,omitzero"`
	More    bool          `json:"more"`
	Reset   bool          `json:"reset"`
}

// Validate implements Validator.
func (w *WatchBoard) Validate() error {
	if err := oneOf("event", w.Event, EventBoard); err != nil {
		return err
	}
	if w.Cursor == "" && !w.More {
		return errRequired("cursor")
	}
	if err := optionalText("cursor", w.Cursor, MaxBoardCursorChars); err != nil {
		return err
	}
	return validBoardChanges("changes", w.Changes)
}

// validBoardChanges holds every change a backend hands on to the one form a
// path has, because its reader writes a file there.
func validBoardChanges(field string, changes []BoardChange) error {
	for i := range changes {
		switch c := &changes[i]; {
		case !ValidBoardPath(c.Path):
			return errInvalidValue(field, "the paths of change files")
		case !utf8.ValidString(c.Content):
			return errNotUTF8(field)
		case len(c.Content) > MaxBoardChangeBytes:
			return errTooLong(field, MaxBoardChangeBytes, len(c.Content), "bytes")
		}
	}
	return nil
}
