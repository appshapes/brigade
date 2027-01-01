package adapterclient

import (
	"context"
	"slices"
	"strconv"
	"time"

	"github.com/appshapes/brigade/internal/protocol"
)

// This file holds the typed command helpers (brief 2.2): each builds the
// argv, calls the adapter, and decodes and validates the `result` into the
// protocol types P3-3/P3-4/P3-5 consume. A helper returns the *protocol.Error
// Call built (whether the adapter spoke or broke); on success it returns the
// decoded result.

// RegisterResult is the `session register` result (4.4.2): a SessionRecord
// with the registration-only members.
type RegisterResult struct {
	protocol.SessionRecord
	Resumed      bool      `json:"resumed"`
	LeaseSeconds int       `json:"lease_seconds"`
	ServerTime   time.Time `json:"server_time"`
	// ServerCapabilities is what the backend the session registered with
	// does beyond protocol v1, for an adapter whose backends differ
	// (4.4.2); absent from any other.
	ServerCapabilities []string `json:"server_capabilities,omitzero"`
	// PersonID is who the member is on the team's board (4.4.12), absent
	// until the backend knows it.
	PersonID string `json:"person_id,omitzero"`
	// WaitingID is there while the member waits for the word of the team's
	// owner: the id that leads to their person once that is given.
	WaitingID string `json:"waiting_id,omitzero"`
}

// KeepsBoards reports whether the backend keeps the board of its teams
// (4.4.11): only then is either board command run.
func (r *RegisterResult) KeepsBoards() bool {
	return slices.Contains(r.ServerCapabilities, protocol.CapabilityBoardExchange)
}

// ListResult is the `session list` result (4.4.3).
type ListResult struct {
	TeamRef    string                   `json:"team_ref"`
	TeamName   string                   `json:"team_name"`
	ServerTime time.Time                `json:"server_time"`
	Sessions   []protocol.SessionRecord `json:"sessions"`
	Truncated  bool                     `json:"truncated"`
}

// CloseResult is the `session close` result (4.4.3).
type CloseResult struct {
	SessionID string `json:"session_id"`
	State     string `json:"state"`
}

// ReceiveResult is the `message receive` result (4.4.5).
type ReceiveResult struct {
	Messages []protocol.MessageEnvelope `json:"messages"`
}

// Member is one roster entry of the `team members` result (4.4.10).
// JoinedSecretVersion is the version of the join secret the member last
// joined with, which an adapter with team.admin adds to the roster. It
// counts from 1, so zero is an adapter that does not answer it (the fs
// adapter, an older server) and the member is then left out, here and in
// what `brigade team members --json` prints.
type Member struct {
	PrincipalRef        string     `json:"principal_ref"`
	HumanLabel          string     `json:"human_label,omitzero"`
	Status              string     `json:"status"`
	JoinedAt            time.Time  `json:"joined_at"`
	JoinedSecretVersion int        `json:"joined_secret_version,omitzero"`
	LastSeenAt          *time.Time `json:"last_seen_at"`
	SessionCount        int        `json:"session_count"`
}

// MembersResult is the `team members` result (4.4.10, C-43).
type MembersResult struct {
	TeamRef    string    `json:"team_ref"`
	TeamName   string    `json:"team_name"`
	ServerTime time.Time `json:"server_time"`
	Members    []Member  `json:"members"`
}

// Register runs `session register` (SessionStart). The caller sets ctx's
// deadline (RegisterTimeout).
func (c *Client) Register(ctx context.Context, reg *protocol.SessionRegistration) (*RegisterResult, error) {
	env, err := c.Call(ctx, "session", "register", nil, reg)
	if err != nil {
		return nil, err
	}
	var out RegisterResult
	if derr := decodeResult(env, &out); derr != nil {
		return nil, derr
	}
	if verr := out.Validate(); verr != nil || out.PersonID != "" && !protocol.ValidPersonID(out.PersonID) || out.WaitingID != "" && !protocol.ValidPersonID(out.WaitingID) {
		return nil, resultInvalid("session register")
	}
	return &out, nil
}

// Heartbeat runs `session heartbeat --session <id>`.
func (c *Client) Heartbeat(ctx context.Context, sessionID string, hb *protocol.HeartbeatRequest) (*protocol.HeartbeatResult, error) {
	env, err := c.Call(ctx, "session", "heartbeat", sessionFlag(sessionID), hb)
	if err != nil {
		return nil, err
	}
	var out protocol.HeartbeatResult
	if derr := decodeResult(env, &out); derr != nil {
		return nil, derr
	}
	if verr := out.Validate(); verr != nil {
		return nil, resultInvalid("session heartbeat")
	}
	return &out, nil
}

// BoardPush runs `board push` (4.4.11). The stdin and the stdout of the
// board's commands may have 8 MiB. The caller sets ctx's deadline.
func (c *Client) BoardPush(ctx context.Context, req *protocol.BoardPush) (*protocol.BoardPushResult, error) {
	return boardCall(ctx, c, "push", req, &protocol.BoardPushResult{})
}

// BoardChanges runs `board changes` (4.4.11).
func (c *Client) BoardChanges(ctx context.Context, req *protocol.BoardChangesRequest) (*protocol.BoardChangesResult, error) {
	return boardCall(ctx, c, "changes", req, &protocol.BoardChangesResult{})
}

// BoardPeople runs `board people` (4.4.12), which answers a team's
// owners alone, as the three after it do.
func (c *Client) BoardPeople(ctx context.Context) (*protocol.BoardPeopleResult, error) {
	return boardCall(ctx, c, "people", nil, &protocol.BoardPeopleResult{})
}

// BoardConfirm runs `board confirm`.
func (c *Client) BoardConfirm(ctx context.Context, req *protocol.BoardConfirm) (*protocol.BoardConfirmResult, error) {
	return boardCall(ctx, c, "confirm", req, &protocol.BoardConfirmResult{})
}

// BoardJoin runs `board join`.
func (c *Client) BoardJoin(ctx context.Context, req *protocol.BoardJoin) (*protocol.BoardJoinResult, error) {
	return boardCall(ctx, c, "join", req, &protocol.BoardJoinResult{})
}

// BoardName runs `board name`.
func (c *Client) BoardName(ctx context.Context, req *protocol.BoardName) (*protocol.BoardNameResult, error) {
	return boardCall(ctx, c, "name", req, &protocol.BoardNameResult{})
}

// BoardDescribe runs `board describe`.
func (c *Client) BoardDescribe(ctx context.Context, req *protocol.BoardDescribe) (*protocol.BoardDescribeResult, error) {
	return boardCall(ctx, c, "describe", req, &protocol.BoardDescribeResult{})
}

// BoardPart runs `board part`.
func (c *Client) BoardPart(ctx context.Context, req *protocol.BoardPart) (*protocol.BoardPartResult, error) {
	return boardCall(ctx, c, "part", req, &protocol.BoardPartResult{})
}

// BoardOwner runs `board owner`.
func (c *Client) BoardOwner(ctx context.Context, req *protocol.BoardOwner) (*protocol.BoardOwnerResult, error) {
	return boardCall(ctx, c, "owner", req, &protocol.BoardOwnerResult{})
}

// BoardOpen runs `board open` (4.4.13).
func (c *Client) BoardOpen(ctx context.Context) (*protocol.BoardOpenResult, error) {
	return boardCall(ctx, c, "open", nil, &protocol.BoardOpenResult{})
}

// BoardInvite runs `board invite`.
func (c *Client) BoardInvite(ctx context.Context, req *protocol.BoardInvite) (*protocol.BoardInviteResult, error) {
	return boardCall(ctx, c, "invite", req, &protocol.BoardInviteResult{})
}

// BoardWithdraw runs `board withdraw`.
func (c *Client) BoardWithdraw(ctx context.Context, req *protocol.BoardWithdraw) (*protocol.BoardWithdrawResult, error) {
	return boardCall(ctx, c, "withdraw", req, &protocol.BoardWithdrawResult{})
}

// BoardRemove runs `board remove`.
func (c *Client) BoardRemove(ctx context.Context, req *protocol.BoardRemove) (*protocol.BoardRemoveResult, error) {
	return boardCall(ctx, c, "remove", req, &protocol.BoardRemoveResult{})
}

// FilePush runs `file push` (4.4.14). The caller sets ctx's deadline, for as
// long as a file may take.
func (c *Client) FilePush(ctx context.Context, req *protocol.FilePush) (*protocol.FilePushResult, error) {
	return groupCall(ctx, c, "file", "push", req, &protocol.FilePushResult{})
}

// FileRead runs `file read` (4.4.14), as FilePush does its own.
func (c *Client) FileRead(ctx context.Context, req *protocol.FileRead) (*protocol.FileReadResult, error) {
	return groupCall(ctx, c, "file", "read", req, &protocol.FileReadResult{})
}

// FileMissing runs `file missing` (4.4.14).
func (c *Client) FileMissing(ctx context.Context, req *protocol.FileMissing) (*protocol.FileMissingResult, error) {
	return groupCall(ctx, c, "file", "missing", req, &protocol.FileMissingResult{})
}

// boardCall runs one command of the board with its bounds.
func boardCall[T protocol.Validator](ctx context.Context, c *Client, verb string, req any, out T) (T, error) {
	return groupCall(ctx, c, "board", verb, req, out)
}

func groupCall[T protocol.Validator](ctx context.Context, c *Client, group, verb string, req any, out T) (T, error) {
	var none T
	env, err := c.callWithin(ctx, protocol.MaxBoardDocumentBytes, group, verb, nil, req)
	if err != nil {
		return none, err
	}
	if derr := decodeResult(env, out); derr != nil {
		return none, derr
	}
	if out.Validate() != nil {
		return none, resultInvalid(group + " " + verb)
	}
	return out, nil
}

// Close runs `session close --session <id>` (SessionEnd; CloseTimeout).
func (c *Client) Close(ctx context.Context, sessionID string) (*CloseResult, error) {
	env, err := c.Call(ctx, "session", "close", sessionFlag(sessionID), nil)
	if err != nil {
		return nil, err
	}
	var out CloseResult
	if derr := decodeResult(env, &out); derr != nil {
		return nil, derr
	}
	if out.SessionID == "" {
		return nil, resultInvalid("session close")
	}
	return &out, nil
}

// ListSessions runs `session list [--include-offline]`.
func (c *Client) ListSessions(ctx context.Context, includeOffline bool) (*ListResult, error) {
	var flags []string
	if includeOffline {
		flags = []string{"--include-offline"}
	}
	env, err := c.Call(ctx, "session", "list", flags, nil)
	if err != nil {
		return nil, err
	}
	var out ListResult
	if derr := decodeResult(env, &out); derr != nil {
		return nil, derr
	}
	for i := range out.Sessions {
		if verr := out.Sessions[i].Validate(); verr != nil {
			return nil, resultInvalid("session list")
		}
	}
	return &out, nil
}

// OwnDescription reads back the session_description the backend holds
// for sessionID (card 25, plan 5.3): one `session list --include-offline`
// — offline included, because the watcher asks right after its session
// was closed under it — and the raw value of the record whose session_id
// matches, or "" when that record carries none or an empty one. listed
// says whether the record was in the list at all: a truncated list (a
// team past the adapter's cap, plan 8) can lack an old closed record, and
// the caller must tell "nothing held" from "nothing seen", because a
// resume that omits the member writes that absence over whatever the
// backend holds. Only the list call's own failure is an error. The value
// is returned as the backend gave it; the caller cleans it (doing.Clean)
// before it travels anywhere.
func (c *Client) OwnDescription(ctx context.Context, sessionID string) (text string, listed bool, err error) {
	list, err := c.ListSessions(ctx, true)
	if err != nil {
		return "", false, err
	}
	for i := range list.Sessions {
		if s := &list.Sessions[i]; s.SessionID == sessionID {
			if s.SessionDescription != nil {
				return *s.SessionDescription, true, nil
			}
			return "", true, nil
		}
	}
	return "", false, nil
}

// Send runs `message send` (the sender is a member of the request).
func (c *Client) Send(ctx context.Context, req *protocol.SendRequest) (*protocol.SendResponse, error) {
	env, err := c.Call(ctx, "message", "send", nil, req)
	if err != nil {
		return nil, err
	}
	var out protocol.SendResponse
	if derr := decodeResult(env, &out); derr != nil {
		return nil, derr
	}
	if verr := out.Validate(); verr != nil {
		return nil, resultInvalid("message send")
	}
	return &out, nil
}

// Receive runs `message receive --session <id> [--limit <n>]`.
func (c *Client) Receive(ctx context.Context, sessionID string, limit int) (*ReceiveResult, error) {
	flags := sessionFlag(sessionID)
	if limit > 0 {
		flags = append(flags, "--limit", strconv.Itoa(limit))
	}
	env, err := c.Call(ctx, "message", "receive", flags, nil)
	if err != nil {
		return nil, err
	}
	var out ReceiveResult
	if derr := decodeResult(env, &out); derr != nil {
		return nil, derr
	}
	for i := range out.Messages {
		if verr := out.Messages[i].Validate(); verr != nil {
			return nil, resultInvalid("message receive")
		}
	}
	return &out, nil
}

// Ack runs `message ack --session <id>`.
func (c *Client) Ack(ctx context.Context, sessionID string, req *protocol.AckRequest) (*protocol.AckResult, error) {
	env, err := c.Call(ctx, "message", "ack", sessionFlag(sessionID), req)
	if err != nil {
		return nil, err
	}
	var out protocol.AckResult
	if derr := decodeResult(env, &out); derr != nil {
		return nil, derr
	}
	if verr := out.Validate(); verr != nil {
		return nil, resultInvalid("message ack")
	}
	return &out, nil
}

// TeamMembers runs `team members` (capability team.roster).
func (c *Client) TeamMembers(ctx context.Context) (*MembersResult, error) {
	env, err := c.Call(ctx, "team", "members", nil, nil)
	if err != nil {
		return nil, err
	}
	var out MembersResult
	if derr := decodeResult(env, &out); derr != nil {
		return nil, derr
	}
	return &out, nil
}

// decodeResult loosely parses an OK envelope's result into v. A malformed
// result is `internal`: the adapter broke its own output.
func decodeResult(env *protocol.Envelope, v any) error {
	if err := protocol.Unmarshal([]byte(env.Result), v); err != nil {
		return &protocol.Error{
			Code:    protocol.CodeInternal,
			Message: "the adapter result is not a valid document",
			Details: map[string]string{"reason": "result_malformed"},
		}
	}
	return nil
}

// resultInvalid is the failure when a decoded result does not satisfy its
// protocol shape. It is `internal`: the value the adapter returned is not a
// valid protocol document.
func resultInvalid(command string) error {
	return &protocol.Error{
		Code:    protocol.CodeInternal,
		Message: "the adapter returned an invalid result for " + command,
		Details: map[string]string{"reason": "result_invalid"},
	}
}

// sessionFlag builds the --session argv flag.
func sessionFlag(id string) []string { return []string{"--session", id} }

// A ServerBuild is the name and the version that a team's Brigade server
// gives itself.
type ServerBuild struct {
	Name    string `json:"name"`
	Version string `json:"version"`
}

// ServerBuild asks the team's server which program it is. It goes through
// the bundled `rest` adapter's own `profile status --ask-server`, a command
// the protocol leaves to each adapter (4.2), so it is for a client whose
// adapter is that one ([config.Adapter.OnServer]).
func (c *Client) ServerBuild(ctx context.Context) (*ServerBuild, error) {
	env, err := c.Call(ctx, "profile", "status", []string{"--ask-server"}, nil)
	if err != nil {
		return nil, err
	}
	var out struct {
		Server ServerBuild `json:"server"`
	}
	if err := protocol.Unmarshal([]byte(env.Result), &out); err != nil {
		return nil, err
	}
	return &out.Server, nil
}
