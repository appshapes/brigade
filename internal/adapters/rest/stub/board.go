package stub

import (
	"crypto/sha256"
	"encoding/hex"
	"encoding/json/jsontext"
	"regexp"
	"strconv"
	"strings"
	"time"
	"unicode/utf8"

	"github.com/appshapes/brigade/internal/protocol"
)

// The board of the contract's section 3d: a team's change files, kept in
// memory in the order they came, each once.
//
// What the changes add up to is no concern of a server: the stub, like a
// server, keeps and hands on a file it cannot read, and judges only its
// path, its size and that it is one JSON document.

// capBoardExchange is what /v1/info and the answer to a registration list
// when the server keeps boards.
const capBoardExchange = "board.exchange"

// The bounds of section 3d.
const (
	maxPushBytes    = 8 << 20
	maxChangeBytes  = 1 << 20
	maxBoardChanges = 500
)

// boardPath is the one form of a change's path. The names Windows keeps for
// its devices are refused beside it.
var (
	boardPath   = regexp.MustCompile(`^(?:[a-z0-9-]{1,32}/){1,2}[0-9]{9}-[0-9]{13}-[0-9a-f]{8}\.json$`)
	fileID      = regexp.MustCompile(`^[0-9a-f]{16}$`)
	boardDevice = regexp.MustCompile(`(?:^|/)(?:con|prn|aux|nul|com[0-9]|lpt[0-9])/`)
)

// A change is one change file.
type change struct {
	Path    string `json:"path"`
	Content string `json:"content"`
}

// A board is one team's changes, and the running hash after each.
type board struct {
	changes []change
	hashes  []string
	at      map[string]int
}

type refusedChange struct {
	Path   string `json:"path"`
	Reason string `json:"reason"`
}

// pushResult is the result of /v1/board/push.
type pushResult struct {
	Accepted []string        `json:"accepted"`
	Known    []string        `json:"known"`
	Differs  []change        `json:"differs"`
	Refused  []refusedChange `json:"refused"`
}

// changesResult is the result of /v1/board/changes.
type changesResult struct {
	Changes []change `json:"changes"`
	Cursor  string   `json:"cursor"`
	More    bool     `json:"more"`
	Reset   bool     `json:"reset"`
}

// refusal says why a change is not taken; empty when it is.
func (c change) refusal() string {
	switch {
	case !boardPath.MatchString(c.Path), boardDevice.MatchString(c.Path):
		return "path"
	case len(c.Content) > maxChangeBytes:
		return "too_long"
	case !oneDocument(c.Content):
		return "not_json"
	}
	return ""
}

// oneDocument reports whether a text is one whole JSON document, whatever
// it says: a name given twice and half a surrogate pair are for its reader.
// Go reads 10,000 levels of nesting, the least that a server has to.
func oneDocument(content string) bool {
	return utf8.ValidString(content) &&
		jsontext.Value(content).IsValid(jsontext.AllowDuplicateNames(true), jsontext.AllowInvalidUTF8(true))
}

func (b *board) add(c change) {
	before := ""
	if n := len(b.hashes); n > 0 {
		before = b.hashes[n-1]
	}
	content := sha256.Sum256([]byte(c.Content))
	sum := sha256.Sum256([]byte(before + "\n" + c.Path + "\n" + hex.EncodeToString(content[:])))
	b.at[c.Path] = len(b.changes)
	b.changes = append(b.changes, c)
	b.hashes = append(b.hashes, hex.EncodeToString(sum[:16]))
}

// boardOf is the board of a team, made when a push first asks for it. The
// caller holds mu.
func (s *Server) boardOf(team string) *board {
	b := s.boards[team]
	if b == nil {
		b = &board{at: map[string]int{}}
		s.boards[team] = b
	}
	return b
}

// boardCursor renders "the first n changes". The beginning is the same for
// every server; any other names this one, and the hash of what is there.
func (s *Server) boardCursor(b *board, n int) string {
	if n == 0 {
		return "b.0"
	}
	return "b." + strconv.Itoa(n) + "." + s.nonce + b.hashes[n-1]
}

// boardFloor reads a cursor back: how many changes it stands for, and
// whether it is one of this board.
func (s *Server) boardFloor(b *board, cursor string) (int, bool) {
	number, _, _ := strings.Cut(strings.TrimPrefix(cursor, "b."), ".")
	n, err := strconv.Atoi(number)
	if err != nil || n < 0 || n > len(b.changes) || s.boardCursor(b, n) != cursor {
		return 0, false
	}
	return n, true
}

// boardPush answers one push.
func (s *Server) boardPush(c *call) (any, *protocol.Error) {
	if perr := s.inTeam(c); perr != nil {
		return nil, perr
	}
	team, perr := text(c.doc, "team_ref", true)
	if perr != nil {
		return nil, perr
	}
	var pushed []change
	raw := c.doc["changes"]
	if raw != nil && protocol.Unmarshal(raw, &pushed) != nil {
		return nil, invalid("body", "malformed_json", "changes is not a list of changes")
	}
	total := 0
	for _, one := range pushed {
		total += len(one.Content)
	}
	switch {
	case len(pushed) == 0:
		return nil, invalid("changes", "required", "required member changes is missing or empty")
	case len(pushed) > maxBoardChanges, len(pushed) > 1 && total > maxChangeBytes:
		return nil, invalid("changes", "too_long", "a push carries 500 changes and 1 MiB at most")
	}
	out := &pushResult{Accepted: []string{}, Known: []string{}, Differs: []change{}, Refused: []refusedChange{}}
	room := maxChangeBytes
	s.mu.Lock()
	defer s.mu.Unlock()
	b := s.boardOf(team)
	for _, one := range pushed {
		if reason := one.refusal(); reason != "" {
			out.Refused = append(out.Refused, refusedChange{Path: one.Path, Reason: reason})
			continue
		}
		at, has := b.at[one.Path]
		switch {
		case !has && s.marksOneThatIsHere(team, one):
			out.Refused = append(out.Refused, refusedChange{Path: one.Path, Reason: protocol.BoardRefusedNotYours})
		case !has:
			b.add(one)
			out.Accepted = append(out.Accepted, one.Path)
		case b.changes[at] == one:
			out.Known = append(out.Known, one.Path)
		default:
			// As much as an answer holds, and always one: a path in no
			// list is pushed again.
			ours := b.changes[at]
			if length := len(ours.Path) + len(ours.Content); len(out.Differs) == 0 || length <= room {
				room -= length
				out.Differs = append(out.Differs, ours)
			}
		}
	}
	return out, nil
}

// boardChanges answers what is new after a cursor, holding the request
// while that is nothing and it asked to wait.
func (s *Server) boardChanges(c *call) (any, *protocol.Error) {
	if perr := s.inTeam(c); perr != nil {
		return nil, perr
	}
	team, perr := text(c.doc, "team_ref", true)
	if perr != nil {
		return nil, perr
	}
	limit, perr := number(c.doc, "limit", maxBoardChanges, 1, maxBoardChanges)
	if perr != nil {
		return nil, perr
	}
	wait, perr := number(c.doc, "wait_seconds", 0, 0, maxWaitSeconds)
	if perr != nil {
		return nil, perr
	}
	after, perr := text(c.doc, "after", false)
	if perr != nil {
		return nil, perr
	}
	deadline := s.clock().Add(time.Duration(wait) * time.Second)
	for {
		if s.lookup(c.key) != c.who {
			return nil, unknownCredential()
		}
		if perr := s.inTeam(c); perr != nil {
			return nil, perr
		}
		out := s.changesAfter(team, after, limit)
		if len(out.Changes) > 0 || out.Reset || !s.clock().Before(deadline) {
			return out, nil
		}
		select {
		case <-c.r.Context().Done():
			return nil, &protocol.Error{Code: protocol.CodeUnavailable, Message: "the caller abandoned the request"}
		case <-s.pauseFor(s.poll):
		}
	}
}

func (s *Server) changesAfter(team, after string, limit int) *changesResult {
	s.mu.Lock()
	defer s.mu.Unlock()
	b := s.boardOf(team)
	from, known := s.boardFloor(b, after)
	to, room := from, maxChangeBytes
	for to < len(b.changes) && to-from < limit {
		length := len(b.changes[to].Path) + len(b.changes[to].Content)
		if to > from && length > room {
			break
		}
		room -= length
		to++
	}
	return &changesResult{
		Changes: append([]change{}, b.changes[from:to]...),
		Cursor:  s.boardCursor(b, to),
		More:    to < len(b.changes),
		Reset:   after != "" && !known,
	}
}

// boardMoved answers a receive's board_after: whether the board of the
// caller's team is anywhere but at that cursor.
func (s *Server) boardMoved(who *principal, after string) (bool, *protocol.Error) {
	status, perr := s.status(who)
	if perr != nil {
		return false, perr
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	b := s.boardOf(status.TeamRef)
	return after != s.boardCursor(b, len(b.changes)), nil
}
