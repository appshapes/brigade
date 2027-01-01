package commands

import (
	"context"
	"errors"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/harness/adapterclient"
	"github.com/appshapes/brigade/internal/harness/boardexchange"
	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/harness/teamfile"
	"github.com/appshapes/brigade/internal/harness/teamstore"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/limits"
	"github.com/appshapes/brigade/internal/protocol"
)

// boardBudget is how long one command of the board waits for the team's
// server, its reading and its push together (work item 584). Past it the
// command ends as it does without a server: with its change made, which the
// watcher, or the next command, sends.
const boardBudget = 2 * limits.Times * time.Second

// boardReserve is the part of it that the reading leaves for the push of
// what the command writes, so that a slow line holds up neither for good.
const boardReserve = 700 * limits.Times * time.Millisecond

// boardDeepEvery is how often a command on a machine with no watcher reads
// every file of the board against what the server has: a file that a crash
// emptied is put back then.
const boardDeepEvery = time.Hour

// boardLookEvery is how often a command looks whether the watcher that is
// reading the team's board has come to its end.
const boardLookEvery = 25 * time.Millisecond

// WorkItemArriving is the `unavailable` message of a command on a machine
// that has none of the team's board yet and could not read it in time.
const WorkItemArriving = "the team's Brigade Board is still arriving on this machine from the team's Brigade server: nothing was read or changed; run the command again in a moment"

// WorkItemNotReached is that message where the server did not answer.
const WorkItemNotReached = "this machine has nothing of the team's Brigade Board yet, and the team's Brigade server could not be asked for it: nothing was read or changed; run the command again once the server can be reached"

// What a refusal says besides, that the board has no such thing, on a machine
// whose copy of the board may be behind (boardServer.behindWords), and what to
// do then. boardAskStands is for an ask that was made or closed all the same:
// the same command again would ask the person twice. boardNothingYet is for a
// machine that has none of the board.
const (
	boardBehind     = "The board on this machine may be behind the team's"
	boardLastCame   = ": its last change came at "
	boardMayBeThere = ". What was named may be there all the same"
	boardRunAgain   = ": run the command again in a moment, or once the team's Brigade server can be reached"
	boardAskStands  = "; what was asked or closed stands, so do not run the command again"
	boardNothingYet = "this machine has nothing of the team's board yet"
)

// ReasonBoardArriving is the details.reason of WorkItemArriving and WorkItemNotReached.
const ReasonBoardArriving = "board_arriving"

// A boardServer is the team's server for one command of the board: nil for
// a team whose board no server keeps, and then nothing below is asked,
// sent or waited for.
type boardServer struct {
	inv      Invocation
	place    boardexchange.Place
	client   boardexchange.Client
	deadline time.Time
	// part says that the command holds only a part of what the server has:
	// a clash of two numbers it sees may be mended already.
	part bool
	// behind says that the server may have more than was read. It is part, but
	// for a board without one work item, on which there is no clash to mend.
	behind bool
	// held says that a watcher does the exchange, and had what it had
	// written down when the board was read: enough to ask by itself, before a
	// refusal, whether the watcher's copy is behind.
	held bool
	had  boardexchange.State
	// lacks says that the server keeps no boards after all: an older build
	// runs there than when this session registered.
	lacks bool
	// reads says that the server is only read: it is one that the team left,
	// and what this machine has since is not for it.
	reads bool
	// wrote is the change files the command wrote.
	wrote []string
}

// boardServerOf is the server of the session's board.
func (inv Invocation) boardServerOf(m *sessionmap.ByPID) (*boardServer, error) {
	if !m.BoardExchange {
		return nil, nil
	}
	stateDir, err := config.BrigadeStateDir(inv.Environ)
	if err != nil {
		return nil, err
	}
	adapter, err := config.AdapterFromArgv(m.AdapterCommand)
	if err != nil {
		return nil, err
	}
	t := &target{profile: m.TeamKey, configDir: m.ConfigDir, stateDir: stateDir, adapter: adapter}
	return inv.newBoardServer(boardexchange.Place{Folder: m.BoardFolder, StateDir: stateDir, TeamKey: m.TeamKey}, inv.client(t)), nil
}

func (inv Invocation) newBoardServer(place boardexchange.Place, client *adapterclient.Client) *boardServer {
	budget := inv.Deps.BoardBudget
	if budget == 0 {
		budget = boardBudget
	}
	return &boardServer{inv: inv, place: place, client: client, deadline: time.Now().Add(budget)}
}

// budget is the context of what is left of the command's 2 seconds.
func (s *boardServer) budget() (context.Context, context.CancelFunc) {
	return context.WithDeadline(context.Background(), s.deadline)
}

// read is the board of the folder, brought up to date first. A machine that
// has nothing of a board the server has gets the refusal instead: an empty
// folder is not an empty board, and a work item added to one would take a
// number that is another's. A nil server is a team whose board no server
// keeps, and the folder is read as it is.
func (s *boardServer) read(folder string) (*workitem.Board, error) {
	if s == nil {
		return workitem.Read(folder)
	}
	ctx, cancel := context.WithDeadline(context.Background(), s.deadline.Add(-boardReserve))
	defer cancel()
	failed, wait := s.ask(ctx)
	for {
		before := s.place.State()
		board, err := workitem.Read(folder)
		if err != nil || s.lacks {
			return board, err
		}
		// Files that arrived while the folder was read may be half of an
		// answer, as they are while the holder says the board is not whole.
		whole := before.Whole && before == s.place.State()
		s.part = failed || !whole
		s.behind, s.had = s.part, before
		if len(board.Items) > 0 {
			return board, nil
		}
		if whole && !s.place.Lacks() {
			s.part = false
			return board, nil
		}
		message := WorkItemArriving
		if !wait {
			message = WorkItemNotReached
		}
		if !wait || ctx.Err() != nil {
			return nil, &protocol.Error{Code: protocol.CodeUnavailable, Message: message, Details: map[string]string{"reason": ReasonBoardArriving}}
		}
		select {
		case <-ctx.Done():
		case <-time.After(boardLookEvery):
		}
	}
}

// ask brings the folder up to date. A watcher of this machine that does the
// exchange has done so already; with none, the command does it itself, and
// pushes what an earlier one could not. failed says that the server was not
// read to its end, and wait that waiting may bring what an empty folder
// lacks.
func (s *boardServer) ask(ctx context.Context) (failed, wait bool) {
	x, err := boardexchange.Take(s.place, s.client, s.inv.logger())
	if errors.Is(err, boardexchange.ErrHeld) {
		s.held = true
		return false, true
	}
	if err != nil {
		s.inv.logger().Warn("work-item: the team's board could not be exchanged", log.Err(err))
		return true, false
	}
	defer x.Release()
	err = x.Read(ctx)
	failed = err != nil
	if err == nil && !s.reads {
		// A push that did not get through is the next command's to make,
		// and this one's board is whole without it.
		now := time.Now()
		err = x.Check(ctx, now, x.DeepDue(now, boardDeepEvery))
	}
	if err == nil {
		return false, true
	}
	s.inv.logger().Debug("work-item: the team's board was not exchanged to its end", log.Err(err))
	var perr *protocol.Error
	s.lacks = errors.As(err, &perr) && perr.Details["reason"] == protocol.ReasonServerLacksBoard
	return failed, ctx.Err() != nil
}

// boardServerOfTeam is the server of the board of the team whose file is in
// this checkout, for a terminal: nil unless a session on this machine has
// exchanged that board before, which is what says that the server keeps it.
func (inv Invocation) boardServerOfTeam(stateDir, folder string, f *teamfile.File) *boardServer {
	place := boardexchange.Place{Folder: folder, StateDir: stateDir, TeamKey: teamstore.Key(f.Adapter, f.URL, f.TeamRef)}
	if !place.Known() {
		return nil
	}
	configDir, err := config.BrigadeConfigDir(inv.Environ)
	if err != nil {
		return nil
	}
	binding, err := teamstore.LoadBinding(configDir, place.TeamKey)
	if err != nil || teamstore.VerifyBinding(binding, f) != nil {
		// Another of this machine's stores joined the team: the page is
		// written from the copy that is here.
		return nil
	}
	adapter, err := config.ResolveAdapter(config.Options{}, configDir, binding.Adapter)
	if err != nil {
		return nil
	}
	t := &target{profile: place.TeamKey, configDir: configDir, stateDir: stateDir, adapter: adapter}
	return inv.newBoardServer(place, inv.client(t))
}

// partial reports whether the command holds a part of the board only.
func (s *boardServer) partial() bool { return s != nil && s.part }

// missing is err, and for a refusal that the board has no such thing, on a
// machine that has not read all of the board, also that this may not be so:
// who takes it for certain makes the same thing a second time.
func (s *boardServer) missing(err error) error { return s.missingSo(err, boardRunAgain) }

// missingSo is missing with what to do then.
func (s *boardServer) missingSo(err error, then string) error {
	perr, ok := errors.AsType[*protocol.Error](err)
	if !ok || !isMissing(perr) || !s.isBehind() {
		return err
	}
	said := *perr
	said.Message += ". " + s.behindWords() + then
	return &said
}

// isBehind reports whether the server may have more of the board than the
// command read. Beside a watcher it asks the server, once and within what is
// left of the command's 2 seconds: only a refusal comes here.
func (s *boardServer) isBehind() bool {
	if s == nil || s.lacks || s.behind || !s.held {
		return s != nil && s.behind
	}
	s.held = false
	ctx, cancel := s.budget()
	defer cancel()
	behind, err := s.place.Behind(ctx, s.client)
	if err != nil {
		s.inv.logger().Debug("work-item: the team's server was not asked whether this machine's board is behind", log.Err(err))
		behind = !isReason(err, protocol.ReasonServerLacksBoard)
	}
	// What the watcher wrote meanwhile was not in what the command read.
	s.behind = behind || s.had != s.place.State()
	return s.behind
}

// behindWords says that the board here may be behind, and since when.
func (s *boardServer) behindWords() string {
	words := boardBehind
	if at := s.place.State().At; !at.IsZero() {
		words += boardLastCame + at.UTC().Format(workItemStamp)
	}
	return words + boardMayBeThere
}

// detailFound is the details of a refusal whose reason does not tell whether
// the board has what the caller named: how many it has.
const detailFound = "found"

// isMissing reports whether a refusal says that the board lacks what the
// caller named, and not that the server does, or that it is something else.
func isMissing(perr *protocol.Error) bool {
	if found := perr.Details[detailFound]; found != "" {
		return found == "0"
	}
	switch perr.Details["reason"] {
	case ReasonNoSuchList, ReasonNoSuchMember:
		return true
	case protocol.ReasonNoSuchFile:
		return perr.Details["field"] == "file"
	case ReasonNoSuchWorkItem, ReasonNoEarlierDescription, ReasonNoSuchBoard, ReasonNoSuchProject,
		ReasonNoSuchRequirement, ReasonNoSuchMark, ReasonNoSuchRelease, ReasonNoSuchDecision:
		return perr.Code == protocol.CodeNotFound
	}
	return false
}

// written is the store's word of a change file it wrote.
func (s *boardServer) written(rel string) {
	if s != nil {
		s.wrote = append(s.wrote, rel)
	}
}

// send pushes what the command wrote. The change is made whether or not it
// gets there: a push that did not leaves word for this machine's watcher.
func (s *boardServer) send() {
	if s == nil || s.lacks || len(s.wrote) == 0 {
		return
	}
	ctx, cancel := s.budget()
	defer cancel()
	err := ctx.Err()
	if err == nil {
		err = boardexchange.Push(ctx, s.client, s.place.Folder, s.wrote, s.inv.logger())
	}
	s.wrote = nil
	if err == nil {
		return
	}
	s.inv.logger().Info("work-item: the change is made on this machine and goes to the team's server later", log.Err(err))
	if err := s.place.Wake(); err != nil {
		s.inv.logger().Debug("work-item: no word left for the watcher", log.Err(err))
	}
}
