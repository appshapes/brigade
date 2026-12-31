package rest

import (
	"context"
	"encoding/json/v2"
	"errors"
	"log/slog"
	"time"

	adapterlog "github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/protocol"
)

// The board of 4.4.11: `board push` and `board changes`, one request each
// of the contract's section 3d, and what `message watch` does once it is
// told to follow the board. And its people (4.4.12): `board people`,
// `board confirm`, `board join`, `board part`, `board owner` and `board name`, one
// request each of section 3e, which the server answers a team's owners alone. And who
// opens it in a browser (4.4.13): `board open`, `board invite`, `board
// withdraw` and `board remove`, one request each of section 3f.

// boardCommand dispatches the `board *` convention group.
func (c *command) boardCommand() (any, error) {
	switch c.verb {
	case "push":
		in := &protocol.BoardPush{}
		if err := c.readBoardInput(in); err != nil {
			return nil, err
		}
		out := &protocol.BoardPushResult{}
		if err := boardRefusal(protocol.CapabilityBoardExchange, c.call(pathBoardPush, &boardPushBody{TeamRef: c.profile.TeamRef, Changes: in.Changes}, out)); err != nil {
			return nil, err
		}
		return out, nil
	case "changes":
		in := &protocol.BoardChangesRequest{}
		if err := c.readBoardInput(in); err != nil {
			return nil, err
		}
		ctx, cancel := context.WithTimeout(c.ctx, requestTimeout)
		defer cancel()
		return c.boardChanges(ctx, in)
	case "people":
		if err := c.parse(newFlags()); err != nil {
			return nil, err
		}
		if err := c.authenticate(true); err != nil {
			return nil, err
		}
		return c.boardAsk(protocol.CapabilityBoardPeople, pathBoardPeople, &teamRequest{TeamRef: c.profile.TeamRef}, &protocol.BoardPeopleResult{})
	case "confirm":
		in := &protocol.BoardConfirm{}
		if err := c.readBoardInput(in); err != nil {
			return nil, err
		}
		return c.boardAsk(protocol.CapabilityBoardPeople, pathBoardConfirm, &boardConfirmBody{TeamRef: c.profile.TeamRef, BoardConfirm: *in}, &protocol.BoardConfirmResult{})
	case "join":
		in := &protocol.BoardJoin{}
		if err := c.readBoardInput(in); err != nil {
			return nil, err
		}
		return c.boardAsk(protocol.CapabilityBoardPeople, pathBoardJoin, &boardJoinBody{TeamRef: c.profile.TeamRef, BoardJoin: *in}, &protocol.BoardJoinResult{})
	case "part":
		in := &protocol.BoardPart{}
		if err := c.readBoardInput(in); err != nil {
			return nil, err
		}
		return c.boardAsk(protocol.CapabilityBoardPeople, pathBoardPart, &boardPartBody{TeamRef: c.profile.TeamRef, BoardPart: *in}, &protocol.BoardPartResult{})
	case "owner":
		in := &protocol.BoardOwner{}
		if err := c.readBoardInput(in); err != nil {
			return nil, err
		}
		return c.boardAsk(protocol.CapabilityBoardOwners, pathBoardOwner, &boardOwnerBody{TeamRef: c.profile.TeamRef, BoardOwner: *in}, &protocol.BoardOwnerResult{})
	case "name":
		in := &protocol.BoardName{}
		if err := c.readBoardInput(in); err != nil {
			return nil, err
		}
		out := &protocol.BoardNameResult{}
		err := boardRefusal(protocol.CapabilityBoardPeople, c.call(pathBoardName, &boardNameBody{TeamRef: c.profile.TeamRef, BoardName: *in}, out))
		if err != nil {
			return nil, lacksNames(err)
		}
		return out, nil
	case "describe":
		in := &protocol.BoardDescribe{}
		if err := c.readBoardInput(in); err != nil {
			return nil, err
		}
		return c.boardAsk(protocol.CapabilityBoardDescribe, pathBoardDescribe, &boardDescribeBody{TeamRef: c.profile.TeamRef, BoardDescribe: *in}, &protocol.BoardDescribeResult{})
	case "open":
		if err := c.parse(newFlags()); err != nil {
			return nil, err
		}
		if err := c.authenticate(true); err != nil {
			return nil, err
		}
		return c.boardAsk(protocol.CapabilityBoardApp, pathBoardOpen, &teamRequest{TeamRef: c.profile.TeamRef}, &protocol.BoardOpenResult{})
	case "invite":
		in := &protocol.BoardInvite{}
		if err := c.readBoardInput(in); err != nil {
			return nil, err
		}
		return c.boardAsk(protocol.CapabilityBoardApp, pathBoardInvite, &boardInviteBody{TeamRef: c.profile.TeamRef, BoardInvite: *in}, &protocol.BoardInviteResult{})
	case "withdraw":
		in := &protocol.BoardWithdraw{}
		if err := c.readBoardInput(in); err != nil {
			return nil, err
		}
		return c.boardAsk(protocol.CapabilityBoardApp, pathBoardWithdraw, &boardWithdrawBody{TeamRef: c.profile.TeamRef, BoardWithdraw: *in}, &protocol.BoardWithdrawResult{})
	case "remove":
		in := &protocol.BoardRemove{}
		if err := c.readBoardInput(in); err != nil {
			return nil, err
		}
		return c.boardAsk(protocol.CapabilityBoardApp, pathBoardRemove, &boardRemoveBody{TeamRef: c.profile.TeamRef, BoardRemove: *in}, &protocol.BoardRemoveResult{})
	default:
		return nil, errUsage("unknown board verb")
	}
}

// boardAsk is one request of section 3e or 3f, by the capability it is of.
func (c *command) boardAsk(capability, path string, body any, out protocol.Validator) (any, error) {
	if err := boardRefusal(capability, c.call(path, body, out)); err != nil {
		return nil, err
	}
	return out, nil
}

// lacksNames reads the refusal of a server that leaves `/v1/board/name` out.
// It may well know the people of the board: the request is younger than the
// four beside it.
func lacksNames(err error) error {
	var perr *protocol.Error
	if errors.As(err, &perr) && perr.Details["reason"] == protocol.ReasonServerLacksPeople {
		return errConfig("the team's server gives nobody a name to be shown with; it needs brigade-server 0.15.0 or later", protocol.ReasonServerLacksNames)
	}
	return err
}

// readBoardInput is the order every command that takes a document keeps:
// argv, the ladder, stdin. The document is bounded at 8 MiB and not at 1.
func (c *command) readBoardInput(v protocol.Validator) error {
	if err := c.parse(newFlags()); err != nil {
		return err
	}
	if err := c.authenticate(true); err != nil {
		return err
	}
	return c.readInputWithin(protocol.MaxBoardDocumentBytes, v)
}

// boardChanges is one `/v1/board/changes`: the command's, and the watch's.
func (c *command) boardChanges(ctx context.Context, in *protocol.BoardChangesRequest) (*protocol.BoardChangesResult, error) {
	out := &protocol.BoardChangesResult{}
	body := &boardChangesBody{TeamRef: c.profile.TeamRef, BoardChangesRequest: *in}
	if err := boardRefusal(protocol.CapabilityBoardExchange, c.do(ctx, &request{path: pathBoardChanges, in: body, out: out})); err != nil {
		return nil, err
	}
	return out, nil
}

// boardRefusal reads the `not_found` of a server that leaves section 3d, 3e
// or 3f out, whose paths are unknown to it: no answer of their requests is
// `not_found` otherwise. A harness exchanges the board only with a server
// that names the capability, so nothing is asked beforehand. A server with
// section 3f and nobody to sign in with says that itself.
func boardRefusal(capability string, err error) error {
	var perr *protocol.Error
	if !errors.As(err, &perr) {
		return err
	}
	if perr.Details["reason"] == protocol.ReasonAppNotSetUp {
		return errConfig("nobody can sign in to the app of the team's server: whoever runs the server sets that up", protocol.ReasonAppNotSetUp)
	}
	if perr.Code == protocol.CodeNotFound {
		switch capability {
		case protocol.CapabilityBoardApp:
			return errConfig("the team's server has no app for the board; it needs brigade-server 0.11.0 or later", protocol.ReasonServerLacksApp)
		case protocol.CapabilityBoardOwners:
			return errConfig("a team has one owner on the team's server; several need brigade-server 0.76.0 or later", protocol.ReasonServerLacksOwners)
		case protocol.CapabilityBoardDescribe:
			return errConfig("the team's server keeps no description of a person; it needs brigade-server 0.78.0 or later", protocol.ReasonServerLacksDescribe)
		case protocol.CapabilityBoardPeople:
			return errConfig("the team's server does not know the people of a board; it needs brigade-server 0.11.0 or later", protocol.ReasonServerLacksPeople)
		}
		return errConfig("the team's server does not keep boards; it needs brigade-server 0.11.0 or later", reasonServerLacksBoard)
	}
	return err
}

// A following is the watch's board once `board_follow` asked for it.
type following struct {
	// after is the cursor of the last changes handed on, and "" for the
	// beginning.
	after string
	// fetch says that there is something after it, or that it is not known
	// yet what there is; asking, that the request for it is in flight.
	fetch, asking bool
	// failures counts the requests in a row that failed, and until is when
	// the next one may start: after a failure's backoff, or after a pace
	// where the last answer brought nothing. The messages are asked for
	// meanwhile, and the board is not.
	failures int
	until    time.Time
}

// due reports whether the board's changes are to be asked for now.
func (f *following) due(now time.Time) bool {
	return f != nil && f.fetch && !f.asking && !now.Before(f.until)
}

// A boardAnswer is the outcome of one request for the board's changes, and
// the following that asked.
type boardAnswer struct {
	of      *following
	changes *protocol.BoardChangesResult
	err     error
}

// follow takes a `board_follow`. A long poll in flight was asked without
// this cursor: it is given up and asked again with it. Nothing is lost by
// that, because a message is emitted until it is acknowledged.
func (w *watcher) follow(after string) {
	w.dropBoard()
	w.board = &following{after: after, fetch: after == "", until: w.boardRest}
	w.goOn()
}

// dropBoard ends the following, and its request in flight.
func (w *watcher) dropBoard() {
	if w.boardCancel != nil {
		w.boardCancel()
		w.boardCancel = nil
	}
	w.board = nil
}

// goOn has the loop's next request know what the board is now: a receive
// in flight is asked again, and one that waited for the board's answer is
// asked. One that waits for another reason goes on waiting.
func (w *watcher) goOn() {
	switch {
	case w.cancel != nil:
		w.interrupted = true
		w.cancel()
	case w.forBoard:
		w.retry.Stop()
		w.next()
	}
}

// fetchBoard asks for what the board has after the cursor. It is a request
// beside the receives: the loop gives it timing.beside to answer, and then
// asks for messages while it runs on, so a board that hangs or is slow
// holds up no message for longer.
func (w *watcher) fetchBoard(now time.Time) {
	f := w.board
	f.asking = true
	ctx, cancel := context.WithCancel(w.ctx)
	w.boardCancel, w.boardStarted = cancel, now
	in := &protocol.BoardChangesRequest{After: f.after}
	go func() {
		within, done := context.WithTimeout(ctx, requestTimeout)
		defer done()
		answer, err := w.c.boardChanges(within, in)
		select {
		case w.boards <- boardAnswer{of: f, changes: answer, err: err}:
		case <-ctx.Done(): // nobody follows for it any more
		}
	}()
}

// handleBoard takes the answer of fetchBoard. A board that cannot be read
// never ends the watch: it is asked for again after the backoff. Where
// asking again cannot help, the following ends as it does when an answer is
// too long for an event: with one that says there is more, so that its
// reader never waits for a board nobody follows.
func (w *watcher) handleBoard(a boardAnswer) (int, bool) {
	f := w.board
	if f == nil || a.of != f {
		return protocol.ExitOK, false
	}
	w.boardCancel()
	w.boardCancel = nil
	f.asking = false
	if a.err != nil {
		if w.ctx.Err() != nil {
			return protocol.ExitOK, true
		}
		perr := asProtocolError(a.err)
		if perr.Code.Retryable() {
			f.failures++
			f.until = time.Now().Add(w.c.timing.step(f.failures, perr))
			w.c.log.Debug("the board could not be read", slog.String("code", string(perr.Code)))
			w.goOn()
			return protocol.ExitOK, false
		}
		w.c.log.Warn("the board is followed no longer", adapterlog.Err(a.err))
		return w.leaveBoard(f)
	}
	f.failures, f.until, f.fetch = 0, time.Time{}, false
	res := a.changes
	if len(res.Changes) == 0 || res.Reset || res.Cursor == f.after {
		// A server that never comes further is not asked without a pause.
		f.until = w.boardStarted.Add(w.c.timing.pace)
	}
	if len(res.Changes) > 0 || res.Reset || f.after == "" {
		event := &protocol.WatchBoard{
			Event: protocol.EventBoard, Changes: res.Changes, Cursor: res.Cursor, More: res.More, Reset: res.Reset,
		}
		if !fitsAnEvent(event) {
			return w.leaveBoard(f)
		}
		if !w.emit(event) {
			return protocol.CodeInternal.Exit(), true
		}
		if event.More {
			// Its reader asks for the rest and then says from where to go
			// on: nothing here runs ahead of what it has written.
			w.board = nil
		}
	}
	f.after = res.Cursor
	w.goOn()
	return protocol.ExitOK, false
}

// leaveBoard ends the following and leaves the board to its reader, with
// the cursor as it was. A reader that has the board followed again at once
// does not make a server that fails at once be asked without a pause.
func (w *watcher) leaveBoard(f *following) (int, bool) {
	w.board = nil
	w.boardRest = w.boardStarted.Add(w.c.timing.pace)
	if !w.emit(&protocol.WatchBoard{Event: protocol.EventBoard, Changes: []protocol.BoardChange{}, Cursor: f.after, More: true}) {
		return protocol.CodeInternal.Exit(), true
	}
	w.goOn()
	return protocol.ExitOK, false
}

// fitsAnEvent reports whether an event's line is within the 512 KiB of
// 4.4.9.
func fitsAnEvent(event *protocol.WatchBoard) bool {
	line, err := json.Marshal(event)
	return err == nil && len(line) <= protocol.MaxBoardEventBytes
}
