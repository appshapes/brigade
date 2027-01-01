package commands

import (
	"cmp"
	"context"
	"errors"
	"os"
	"path/filepath"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/harness/boardexchange"
	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/fetched"
	"github.com/appshapes/brigade/internal/harness/foldersync"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// The files of a team's work items, at a move from one Brigade server to
// another (work item 787, ADR 0136). The board comes to the new server from
// the members' machines, and no machine has a file's bytes: they are copied
// here, from server to server through the administrator's machine, once the
// move itself is done. The new server says which it lacks, so a copy that
// broke off goes on where it was when the command is run again.

const (
	// boardMoveBudget is how long the board may take to one server.
	boardMoveBudget = 2 * time.Minute
	// movingSaidEvery is how often a long copy says how far it is.
	movingSaidEvery = 20 * time.Second
	// movingPrefix begins the name of the folder a file is in on its way.
	movingPrefix = "moving-"
	// leftShown is how many files that were not copied a report names.
	leftShown = 10
)

// The values of a leftFile's reason that no backend gives.
const (
	reasonFileNotThere = "not_at_source"
	reasonFileNotHeld  = "not_as_the_board_says"
)

// movedFiles is what became of the files: the `files` of the --json result.
type movedFiles struct {
	// Copied and Bytes are this run's.
	Copied int   `json:"copied"`
	Bytes  int64 `json:"bytes"`
	// Left are the files that this one run could not copy, each for a reason
	// of its own, and StillThere counts those it did not come to, because of
	// Stopped, the reason that held for all of them.
	Left       []leftFile `json:"left"`
	StillThere int        `json:"still_there"`
	Stopped    string     `json:"stopped,omitzero"`
	// Unread says that the board on the server the team leaves could not be
	// read to its end, and so nothing was copied.
	Unread bool `json:"board_not_read,omitzero"`
	// Unknown counts those that the new server lacks and that no work item
	// had on the server the team leaves.
	Unknown int `json:"unknown,omitzero"`
	// Removed counts the files that were removed from their work items and
	// could still be put back on the server the team leaves: they stay there.
	Removed int `json:"removed_not_copied"`
	// HourHolds says that nothing more can come of what the new server lacked at the move:
	// from now on its bound for an hour holds for this member too.
	HourHolds bool `json:"hour_holds_again,omitzero"`

	why error
	// at is the host of the server that why is about.
	at string
}

// A leftFile is one that was not copied.
type leftFile struct {
	Item   int    `json:"item"`
	Name   string `json:"name"`
	FileID string `json:"file_id"`
	Reason string `json:"reason"`
}

// A boardFile is a file of the board with the work item that has it.
type boardFile struct {
	workitem.File
	item int
}

// boardOfMove is the folder of the team's board on this machine.
func (m *serverMove) boardOfMove() string {
	return foldersync.BoardPath(m.from.stateDir, m.file.TeamRef)
}

// filesOn is the files of a board by their ids, and how many were removed
// and could be put back still.
func filesOn(board *workitem.Board, now time.Time) (files map[string]boardFile, removed int) {
	files = map[string]boardFile{}
	gone := map[string]bool{}
	for _, it := range board.Items {
		for _, f := range it.Files {
			files[f.ID] = boardFile{File: f, item: it.Number}
		}
		for _, f := range it.FilesGone {
			if !f.ForGood && now.Sub(f.GoneAt) <= keptGone {
				gone[f.ID] = true
			}
		}
	}
	for id := range gone {
		if _, has := files[id]; !has {
			removed++
		}
	}
	return files, removed
}

// filesConsequence is what the administrator is told of the files before
// anything is changed, from what this machine has of the board.
func (inv Invocation) filesConsequence(m *serverMove) string {
	if m.source.Adapter != config.BundledRestName {
		return ""
	}
	board, err := workitem.Read(m.boardOfMove())
	if err != nil {
		return ""
	}
	files, removed := filesOn(board, inv.Deps.now())
	out := ""
	if len(files) > 0 {
		out = " The " + countFiles(len(files)) + " on its work items " + isOrAre(len(files)) + " then copied to " + m.toHost() + " through this machine."
	}
	if removed > 0 {
		out += " " + removedStay(removed, m) + ", so put back first what is still wanted."
	}
	return out
}

func removedStay(n int, m *serverMove) string {
	stays := " that was removed from its work item in the last 30 days stays on "
	if n != 1 {
		stays = " that were removed from their work items in the last 30 days stay on "
	}
	return countFiles(n) + stays + m.fromHost() + " and cannot be opened on " + m.toHost()
}

func itOrThem(n int) string {
	if n == 1 {
		return "it"
	}
	return "them"
}

func countFiles(n int) string {
	if n == 1 {
		return "1 file"
	}
	return itoa(n) + " files"
}

func isOrAre(n int) string {
	if n == 1 {
		return "is"
	}
	return "are"
}

// moveFiles is step g: the files. The move is done, whatever becomes of
// them. nil is a team that has none. says hears how far it is.
func (inv Invocation) moveFiles(m *serverMove, says func(string)) *movedFiles {
	if m.source.Adapter != config.BundledRestName {
		return nil
	}
	folder := m.boardOfMove()
	budget := cmp.Or(inv.Deps.BoardBudget, boardMoveBudget)
	place := boardexchange.Place{Folder: folder, StateDir: m.from.stateDir, TeamKey: m.sourceKey}
	if !place.Known() && (m.file.Sync == nil || !m.file.Sync.Board) {
		// A team with no board, as far as anybody here can tell.
		return nil
	}
	old := inv.newBoardServer(place, m.from.client)
	old.deadline, old.reads = time.Now().Add(budget), true
	board, err := old.read(folder)
	unread := old.partial() || err != nil
	if err != nil {
		// What this machine has of it is all that there is to go by.
		inv.logger().Info("team move: the board could not be brought up to date from the backend the team leaves", log.Err(err))
		if board, err = workitem.Read(folder); err != nil {
			return &movedFiles{Left: []leftFile{}, Stopped: stoppedBy(err), why: err, at: "this machine"}
		}
	}
	files, removed := filesOn(board, inv.Deps.now())
	if len(files) == 0 && removed == 0 && !unread {
		return nil
	}
	res := &movedFiles{Left: []leftFile{}, Removed: removed, Unread: unread}
	if len(files) == 0 || unread {
		// The new server is given the whole board, or is not asked: what it
		// lacks is what the board that it has names.
		return res
	}
	stop := func(still int, at string, err error) *movedFiles {
		res.StillThere, res.Stopped, res.why, res.at = still, stoppedBy(err), err, at
		return res
	}
	ctx, cancel := context.WithTimeout(context.Background(), budget)
	defer cancel()
	if err := boardexchange.PushAll(ctx, m.to.client, folder, inv.logger()); err != nil {
		return stop(len(files), m.toHost(), err)
	}
	lacks, err := missingFiles(m, files)
	if err != nil {
		return stop(len(files), m.toHost(), err)
	}
	missing, cannot := lacks.known, lacks.unknown
	res.Unknown, res.HourHolds = len(lacks.unknown), lacks.hourHolds()
	if len(missing) == 0 {
		res.HourHolds = res.HourHolds || giveUp(m, lacks, cannot)
		return res
	}
	if err := adapterkit.MkdirPrivate(fetched.Dir(m.from.stateDir)); err != nil {
		return stop(len(missing), "this machine", fileUnwritten())
	}
	forgetMoving(m.from.stateDir, inv.Deps.now())
	dir, err := os.MkdirTemp(fetched.Dir(m.from.stateDir), movingPrefix)
	if err != nil {
		return stop(len(missing), "this machine", fileUnwritten())
	}
	defer func() { _ = os.RemoveAll(dir) }()
	path := filepath.Join(dir, "file")
	var bytes int64
	for _, id := range missing {
		bytes += int64(files[id].Size)
	}
	says("copying " + countFiles(len(missing)) + ", " + fileSize(int(bytes)) + ", from " + m.fromHost() + " to " + m.toHost() + ". The move is done: when this is stopped, the same command run again goes on with the files that are left")
	said := time.Now()
	for i, id := range missing {
		size, left, at, err := copyFile(m, id, path)
		switch {
		case err != nil:
			return stop(len(missing)-i, at, err)
		case left != "":
			cannot = append(cannot, id)
			res.Left = append(res.Left, leftFile{Item: files[id].item, Name: workItemText(files[id].Name), FileID: id, Reason: left})
		default:
			res.Copied++
			res.Bytes += size
		}
		if time.Since(said) >= movingSaidEvery && i+1 < len(missing) {
			said = time.Now()
			says("copied " + itoa(res.Copied) + " of " + countFiles(len(missing)))
		}
	}
	res.HourHolds = res.HourHolds || giveUp(m, lacks, cannot)
	return res
}

// lackedFiles is what the new server lacks: the ids of the files that the
// board which was read has too, those of others, and how many come without
// the server's bound for an hour, where it says so.
type lackedFiles struct {
	known   []string
	unknown []string
	exempt  *int
}

// hourHolds reports whether the server said that none does any more.
func (l lackedFiles) hourHolds() bool { return l.exempt != nil && *l.exempt == 0 }

// giveUp tells the new server, after a copy that nothing stopped, which files
// will never come, and reports whether its bound for an hour holds for this
// member again. A failure is not said: every file that could come is there.
func giveUp(m *serverMove, lacks lackedFiles, cannot []string) bool {
	if lacks.exempt == nil {
		return false
	}
	ctx, cancel := context.WithTimeout(context.Background(), boardMoveBudget)
	defer cancel()
	for {
		n := min(len(cannot), protocol.MaxMissingFiles)
		some, err := m.to.client.FileMissing(ctx, &protocol.FileMissing{CannotCome: cannot[:n]})
		if err != nil {
			return false
		}
		if cannot = cannot[n:]; len(cannot) == 0 {
			return some.Exempt != nil && *some.Exempt == 0
		}
	}
}

// missingFiles asks the new server which files it lacks.
func missingFiles(m *serverMove, files map[string]boardFile) (lacks lackedFiles, err error) {
	ctx, cancel := context.WithTimeout(context.Background(), boardMoveBudget)
	defer cancel()
	for after := ""; ; {
		some, err := m.to.client.FileMissing(ctx, &protocol.FileMissing{After: after})
		if err != nil {
			return lackedFiles{}, err
		}
		for _, id := range some.FileIDs {
			if _, has := files[id]; has {
				lacks.known = append(lacks.known, id)
			} else {
				lacks.unknown = append(lacks.unknown, id)
			}
		}
		if !some.More || len(some.FileIDs) == 0 {
			lacks.exempt = some.Exempt
			return lacks, nil
		}
		next := some.FileIDs[len(some.FileIDs)-1]
		if next <= after {
			return lackedFiles{}, errors.New("the server says there are more files and does not go on")
		}
		after = next
	}
}

// forgetMoving deletes the copies that a run left behind which was ended by
// force. One that is younger may be another run's.
func forgetMoving(stateDir string, now time.Time) {
	left, err := filepath.Glob(filepath.Join(fetched.Dir(stateDir), movingPrefix+"*"))
	if err != nil {
		return
	}
	for _, dir := range left {
		if info, err := os.Lstat(dir); err == nil && info.IsDir() && now.Sub(info.ModTime()) > 2*fileBudget {
			_ = os.RemoveAll(dir)
		}
	}
}

// copyFile brings one file from the one server to the other. left is why this
// file cannot come while others can, and err what holds for all of them, at
// the server whose host is at.
func copyFile(m *serverMove, id, path string) (size int64, left, at string, err error) {
	ctx, cancel := context.WithTimeout(context.Background(), 2*fileBudget)
	defer cancel()
	if _, err := m.from.client.FileRead(ctx, &protocol.FileRead{FileID: id, Path: path}); err != nil {
		if stoppedBy(err) == protocol.ReasonNoSuchFile {
			return 0, reasonFileNotThere, "", nil
		}
		return 0, "", m.fromHost(), err
	}
	defer func() { _ = os.Remove(path) }()
	pushed, err := m.to.client.FilePush(ctx, &protocol.FilePush{Path: path, FileID: id})
	switch reason := stoppedBy(err); {
	case err == nil:
		return pushed.File.Size, "", "", nil
	case reason == protocol.ReasonAnotherFile || reason == protocol.ReasonNoSuchFile:
		return 0, reasonFileNotHeld, "", nil
	case reason == protocol.ReasonFileTooLarge:
		return 0, reason, "", nil
	}
	return 0, "", m.toHost(), err
}

// stoppedBy is a refusal's reason, else its code.
func stoppedBy(err error) string {
	var perr *protocol.Error
	switch {
	case err == nil:
		return ""
	case !errors.As(err, &perr):
		return string(protocol.CodeInternal)
	}
	return cmp.Or(perr.Details["reason"], string(perr.Code))
}

// lines is what the report says of the files.
func (f *movedFiles) lines(m *serverMove) []string {
	if f == nil {
		return nil
	}
	var out []string
	if f.Copied > 0 {
		out = append(out, "copied "+countFiles(f.Copied)+", "+fileSize(int(f.Bytes))+", to "+m.toHost())
	}
	if f.Unread {
		out = append(out, "the board on "+m.fromHost()+" could not be read to its end, so no file was copied. Keep "+m.fromHost()+" up, and run the same command again")
	} else if f.Stopped == "" && len(f.Left) == 0 && f.StillThere == 0 && f.Unknown == 0 {
		out = append(out, "every file on the team's work items is on "+m.toHost())
	}
	if f.Unknown > 0 {
		out = append(out, m.toHost()+" lacks "+countFiles(f.Unknown)+" that no work item has on "+m.fromHost()+": nothing here can copy "+itOrThem(f.Unknown))
	}
	if len(f.Left) > 0 {
		out = append(out, countFiles(len(f.Left))+" did not come and cannot:")
		why := map[string]string{
			reasonFileNotThere:          m.fromHost() + " gives it to nobody any more: it was removed there, or its bytes are gone",
			reasonFileNotHeld:           "the board does not describe the file that " + m.fromHost() + " has, or its work items describe it differently",
			protocol.ReasonFileTooLarge: "it is larger than " + m.toHost() + " takes, which its operator can change",
		}
		for _, one := range f.Left[:min(len(f.Left), leftShown)] {
			out = append(out, "  "+one.Name+", on work item "+itoa(one.Item)+": "+why[one.Reason])
		}
		if more := len(f.Left) - leftShown; more > 0 {
			out = append(out, "  and "+itoa(more)+" more, which --json lists")
		}
	}
	if f.StillThere > 0 || f.Stopped != "" {
		out = append(out, f.stillThere(m))
	}
	if f.HourHolds {
		out = append(out, "the copy is over: from now on the limit for an hour on "+m.toHost()+" holds for you again")
	}
	if f.Removed > 0 {
		out = append(out, removedStay(f.Removed, m))
	}
	return out
}

// stillThere says what is left, why, and what brings it.
func (f *movedFiles) stillThere(m *serverMove) string {
	again := "run the same command again"
	what := "the team's files are still on " + m.fromHost()
	if f.StillThere > 0 {
		what = countFiles(f.StillThere) + " " + isOrAre(f.StillThere) + " still on " + m.fromHost()
	}
	switch f.Stopped {
	case protocol.ReasonFilesNotOn:
		return what + ": files are in trial on " + f.at + ". Turn Files on in the board's app there, as an owner of the team, and " + again
	case protocol.ReasonServerLacksFiles:
		return what + ": " + f.at + " keeps no files. Its operator updates it, sets its app up or takes --files off away; then " + again
	case protocol.ReasonFilesAnHour:
		return what + ": " + m.toHost() + " takes only so many bytes from one member in an hour. In an hour, " + again + ", or have its operator raise --hour-files-bytes for the move"
	case protocol.ReasonFilesFull:
		return what + ": the team's room on " + m.toHost() + " is full. Its operator raises --team-files-bytes; then " + again
	case protocol.ReasonFilesDiskFull:
		return what + ": the disk of " + m.toHost() + " is full. When its operator has made room, " + again
	}
	why := "the copy was stopped"
	var perr *protocol.Error
	if errors.As(f.why, &perr) {
		why = perr.Message
	}
	return what + ". At " + f.at + ": " + why + ". To go on, " + again
}
