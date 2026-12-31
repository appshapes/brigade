// Package stub is a stand-in Brigade backend for tests: an http.Handler
// that implements the backend REST contract (docs/backend-rest-v1.md) by
// running the filesystem adapter (internal/adapters/fs) in-process for
// every request.
//
// It is a TEST FIXTURE. It is INSECURE and it is NEVER SHIPPED: the store
// behind it is the fs adapter's, one directory tree with no access control
// beyond file modes, its credentials live in memory and die with the
// process, and it serves plain HTTP. It exists so the bundled `rest`
// adapter's tests and its conformance run have a server to talk to, with
// no Docker and no local stack. cmd/brigade-rest-stub is the development
// binary around it.
//
// How it maps the contract onto the fs adapter:
//
//   - A principal is one private configuration directory, which the fs
//     adapter sees as one profile; every principal shares one store root.
//     A credential is 32 random bytes; the stub keeps the credential's
//     SHA-256 and the directory it names, nothing else.
//   - A request is one fs command run with fs.Run: the request body (or
//     the member of it that is the command's input) on stdin, the session
//     as `--session`, the principal's directory in the environment. The
//     command's envelope is the response's.
//   - What the fs adapter answers about its own files is translated to
//     what a server would say: a profile bound to no team is the uniform
//     `unauthorized` of 4.5.7, and `usage` and `config`, which a server
//     never answers, are `internal`.
//   - `team_ref` in a request is checked against the team the principal's
//     profile is bound to; a mismatch is the same uniform `unauthorized`.
//   - `after`, `cursor` and `wait_seconds` are the stub's own (receive.go):
//     it remembers, per session, the order in which it first saw each
//     pending message id, and polls `message receive` while a request
//     waits.
//   - The owner, the secret versions and the bans of the contract's
//     section 3a are the stub's own too (admin.go): the fs adapter has no
//     team administration, so the stub keeps them in memory beside its
//     credentials and ends a membership by running `team leave` for the
//     member it revokes.
//   - The record of where a team went, which its owner writes and clears
//     and every active member reads, is the stub's own too (move.go): the
//     fs adapter's own record is its creator's, and a team here has an
//     owner that a transfer changes.
//   - A team that is taken in by request, and the move its owner opens and
//     closes, are the stub's own as well (takein.go): the fs adapter has
//     no command that takes a team in, so the stub writes the team's
//     record through fs.TakeIn, joins the caller to it, and keeps the
//     owner and the move ticket in memory.
//   - The people of a board and who opens it in a browser (the contract's
//     sections 3e and 3f) are left out, as a server may: their rules are
//     brigade-server's, whose own run of the conformance suite has the
//     cases (C-58, C-59, C-60, C-62).
//   - A team's board is the stub's own too (board.go), in memory: the fs
//     adapter knows of none.
package stub

import (
	"bytes"
	"crypto/rand"
	"crypto/sha256"
	"crypto/subtle"
	"encoding/base64"
	"encoding/hex"
	"encoding/json/jsontext"
	"encoding/json/v2"
	"errors"
	"io"
	"net/http"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/appshapes/brigade/internal/adapters/fs"
	"github.com/appshapes/brigade/internal/buildinfo"
	"github.com/appshapes/brigade/internal/protocol"
)

// serverName is the `server.name` of /v1/info.
const serverName = "brigade-rest-stub"

// contractVersion is the contract this stub implements.
const contractVersion = "1"

// maxBodyBytes is the contract's cap on a request body.
const maxBodyBytes = 1 << 20

// createTokenHeader carries the creation token of the contract's section 3.
const createTokenHeader = "Brigade-Create-Token" //nolint:gosec // G101: a header name, not a credential

// defaultPoll is how often a waiting receive looks at the inbox again. The
// contract gives a waiting request one second to answer after an
// acceptance; a tenth of that leaves room for a loaded test machine.
const defaultPoll = 100 * time.Millisecond

// Options configure a Server. The zero value is a server anyone may create
// a team on.
type Options struct {
	// CreateToken, when not empty, is the creation token /v1/team/create
	// requires in the Brigade-Create-Token header.
	CreateToken string
	// Poll is how often a waiting receive polls the inbox; zero means
	// defaultPoll.
	Poll time.Duration
	// WithoutTeamAdmin makes the server one that leaves the administration
	// endpoints out, as the contract's section 5 lets a server do: its
	// /v1/info lists no capability, the three paths are unknown, and the
	// roster carries no joined_secret_version.
	WithoutTeamAdmin bool
	// WithoutTakeIn makes the server one that leaves out the three
	// endpoints of a team's take-in and its move, as the contract lets a
	// server do: its /v1/info does not list team.take_in and the three
	// paths are unknown.
	WithoutTakeIn bool
	// WithoutTeamMove makes the server one that keeps no record of where a
	// team went, as the contract lets a server do and as every server
	// before 0.8.0 is: its /v1/info does not list team.move and the two
	// paths are unknown.
	WithoutTeamMove bool
	// WithoutBoard makes the server one that keeps no board, as the
	// contract lets a server do and as every server before 0.11.0 is: it
	// does not list board.exchange, the two paths are unknown, and a
	// receive ignores board_after.
	WithoutBoard bool
}

// A Server is one stand-in backend over one directory.
type Server struct {
	dir         string
	store       string
	poll        time.Duration
	createToken string
	nonce       string
	teamAdmin   bool
	takeIn      bool
	moves       bool
	keepsBoards bool
	// now is the server's clock: what a move ticket's end is counted from
	// and held against, and what a waiting receive's time is counted by. A
	// test sets it.
	now func() time.Time
	// pause is how a waiting receive passes the time between two looks at
	// its inbox: time.After. A test puts its own in, so that it knows when
	// a receive is held and decides when it looks again, and holds what the
	// contract says of a wait without measuring the machine (work item 444).
	pause func(time.Duration) <-chan time.Time

	// membership makes the requests that change who is in a team, or read
	// it to decide something, take turns: a create, a join and the three
	// administration requests each run several fs commands that belong
	// together.
	membership sync.Mutex

	mu         sync.Mutex
	principals map[[sha256.Size]byte]*principal
	created    int
	inboxes    map[string]*inbox
	// byRef names every principal that created or joined a team by its
	// principal_ref, and teams holds what the contract's section 3a adds
	// to a team (admin.go).
	byRef map[string]*principal
	teams map[string]*team
	// boards is every team's board, by team_ref (board.go).
	boards map[string]*board
	// files is every team's files, by team_ref and the file's id (files.go).
	files map[string]map[string]*kept
}

// A principal is the server's record of one member's installation: the
// environment that points the fs adapter at its private directory. mu
// makes the fs commands run for one principal take turns, because each
// reads and rewrites that directory's two files. ref is its principal_ref,
// known once it has created or joined a team, and is read and written
// under the server's mu.
type principal struct {
	mu  sync.Mutex
	dir string
	env []string
	ref string
}

// New returns a server that keeps everything under dir, which must exist
// and should be empty and private to the caller: the store under
// dir/store and one directory per principal under dir/principals.
func New(dir string, o Options) (*Server, error) {
	var seed [8]byte
	if _, err := rand.Read(seed[:]); err != nil {
		return nil, err
	}
	poll := o.Poll
	if poll <= 0 {
		poll = defaultPoll
	}
	return &Server{
		dir:         dir,
		store:       filepath.Join(dir, "store"),
		poll:        poll,
		createToken: o.CreateToken,
		nonce:       hex.EncodeToString(seed[:]),
		teamAdmin:   !o.WithoutTeamAdmin,
		takeIn:      !o.WithoutTakeIn,
		moves:       !o.WithoutTeamMove,
		keepsBoards: !o.WithoutBoard,
		now:         time.Now,
		pause:       time.After,
		principals:  map[[sha256.Size]byte]*principal{},
		inboxes:     map[string]*inbox{},
		byRef:       map[string]*principal{},
		teams:       map[string]*team{},
		boards:      map[string]*board{},
		files:       map[string]map[string]*kept{},
	}, nil
}

// A call is one request being answered.
type call struct {
	r    *http.Request
	body []byte
	doc  map[string]jsontext.Value
	key  [sha256.Size]byte
	who  *principal // nil when the request carries no known credential
}

// An endpoint is one path of the contract's section 2.
type endpoint struct {
	// open endpoints run without a known credential: /v1/info, and the two
	// that create a principal.
	open bool
	// admin endpoints are the three of the contract's section 3a, which a
	// server may leave out.
	admin bool
	// takeIn endpoints are the three of a team's take-in and its move,
	// which a server may leave out as well.
	takeIn bool
	// moves endpoints are the two that keep and answer the record of where
	// a team went, which a server may leave out as well (move.go).
	moves bool
	// board endpoints are the two of a team's board, which a server may
	// leave out as well (board.go).
	board bool
	// reads endpoints change nothing the server holds. A request to any
	// other, answered for a credential the stub knows, is its principal's
	// own and ends the retry key a team keeps for that principal
	// (takein.go).
	reads bool
	run   func(*Server, *call) (any, *protocol.Error)
}

// endpoints is the contract's section 2.
var endpoints = map[string]endpoint{
	"/v1/info":               {open: true, reads: true, run: (*Server).info},
	"/v1/team/create":        {open: true, run: (*Server).teamCreate},
	"/v1/team/join":          {open: true, run: (*Server).teamJoin},
	"/v1/team/leave":         {run: (*Server).teamLeave},
	"/v1/team/members":       {reads: true, run: (*Server).teamMembers},
	"/v1/team/rotate-secret": {admin: true, run: (*Server).teamRotateSecret},
	"/v1/team/revoke-member": {admin: true, run: (*Server).teamRevokeMember},
	"/v1/team/transfer":      {admin: true, run: (*Server).teamTransfer},
	"/v1/team/take-in":       {open: true, takeIn: true, run: (*Server).teamTakeIn},
	"/v1/team/open-move":     {takeIn: true, run: (*Server).teamOpenMove},
	"/v1/team/close-move":    {takeIn: true, run: (*Server).teamCloseMove},
	"/v1/team/move":          {moves: true, run: (*Server).teamMove},
	"/v1/team/moved":         {moves: true, reads: true, run: (*Server).teamMoved},
	"/v1/board/push":         {board: true, run: (*Server).boardPush},
	"/v1/board/changes":      {board: true, reads: true, run: (*Server).boardChanges},
	"/v1/file/push":          {board: true, run: (*Server).filePush},
	"/v1/file/read":          {board: true, reads: true, run: (*Server).fileRead},
	"/v1/file/missing":       {board: true, reads: true, run: (*Server).fileMissing},
	"/v1/session/register":   {run: (*Server).sessionRegister},
	"/v1/session/heartbeat":  {run: (*Server).sessionHeartbeat},
	"/v1/session/list":       {reads: true, run: (*Server).sessionList},
	"/v1/session/close":      {run: (*Server).sessionClose},
	"/v1/message/send":       {run: (*Server).messageSend},
	"/v1/message/receive":    {reads: true, run: (*Server).messageReceive},
	"/v1/message/ack":        {run: (*Server).messageAck},
	"/v1/credential/revoke":  {run: (*Server).credentialRevoke},
}

// ServeHTTP answers one request with one result envelope and the status
// the contract's section 1 pairs with it.
func (s *Server) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	// The paths a server may keep a connection after are five (section
	// 1). The stub closes it after every other, as brigade-server does.
	switch r.URL.Path {
	case "/v1/message/receive", "/v1/board/push", "/v1/board/changes", "/v1/file/push", "/v1/file/read":
	default:
		w.Header().Set("Connection", "close")
	}
	ep, known := endpoints[r.URL.Path]
	if !known || (ep.admin && !s.teamAdmin) || (ep.takeIn && !s.takeIn) || (ep.moves && !s.moves) || (ep.board && !s.keepsBoards) {
		writeError(w, &protocol.Error{Code: protocol.CodeNotFound, Message: "no such endpoint"})
		return
	}
	if r.Method != http.MethodPost {
		writeError(w, invalid("method", "invalid_value", "every request of this contract is a POST"))
		return
	}
	most := int64(maxBodyBytes)
	if r.URL.Path == "/v1/board/push" {
		most = maxPushBytes
	}
	body, err := io.ReadAll(http.MaxBytesReader(w, r.Body, most))
	if err != nil {
		writeError(w, invalid("body", "too_long", "the request body could not be read or is longer than its path takes"))
		return
	}
	c := &call{r: r, body: body}
	if protocol.Unmarshal(body, &c.doc) != nil || c.doc == nil {
		writeError(w, invalid("body", "malformed_json", "the request body is not one JSON object"))
		return
	}
	if presented, ok := strings.CutPrefix(r.Header.Get("Authorization"), "Bearer "); ok && presented != "" {
		c.key = sha256.Sum256([]byte(presented))
		c.who = s.lookup(c.key)
	}
	if !ep.open && c.who == nil {
		writeError(w, unknownCredential())
		return
	}
	// The principal the request's own credential names, before the endpoint
	// runs: a take-in made again is answered for a principal it carried no
	// credential of.
	asked := c.who
	result, perr := ep.run(s, c)
	if perr != nil {
		writeError(w, perr)
		return
	}
	if asked != nil && !ep.reads {
		s.endRetryKeys(asked)
	}
	writeResult(w, result)
}

// ---- the endpoints ----

// info answers /v1/info. A server that carries the administration
// endpoints lists `team.admin` in `capabilities`, and one that carries the
// endpoints of a team's take-in lists `team.take_in`, and one that keeps
// the record of where a team went lists `team.move`, and one that keeps
// boards lists `board.exchange` and `board.files`, because the stub keeps
// the two together; a server that leaves all of them out has no such member
// (the contract's sections 3a to 3d, and 3g).
func (s *Server) info(*call) (any, *protocol.Error) {
	out := map[string]any{
		"contract_version": contractVersion,
		"server":           map[string]string{"name": serverName, "version": buildinfo.String()},
	}
	if capabilities := s.capabilities(); len(capabilities) > 0 {
		out["capabilities"] = capabilities
	}
	return out, nil
}

// capabilities names what the server carries beyond the contract's required
// surface.
func (s *Server) capabilities() []string {
	var capabilities []string
	if s.teamAdmin {
		capabilities = append(capabilities, capTeamAdmin)
	}
	if s.takeIn {
		capabilities = append(capabilities, capTeamTakeIn)
	}
	if s.moves {
		capabilities = append(capabilities, capTeamMove)
	}
	if s.keepsBoards {
		capabilities = append(capabilities, capBoardExchange, capBoardFiles)
	}
	return capabilities
}

// mayCreate is the creation rule of the contract's section 3: a server
// that was given a creation token answers a creation, and a take-in, which
// puts a team on the server as a creation does, only to a request that
// carries it.
func (s *Server) mayCreate(c *call) *protocol.Error {
	if s.createToken == "" {
		return nil
	}
	presented := c.r.Header.Get(createTokenHeader)
	if subtle.ConstantTimeCompare([]byte(presented), []byte(s.createToken)) != 1 {
		return &protocol.Error{Code: protocol.CodeUnauthorized, Message: "this server does not let this caller create a team"}
	}
	return nil
}

// teamCreate creates a team as the caller: the principal a known
// credential names, else a new principal whose credential rides the
// result. A create that fails for a new principal leaves nothing behind.
func (s *Server) teamCreate(c *call) (any, *protocol.Error) {
	if perr := s.mayCreate(c); perr != nil {
		return nil, perr
	}
	req := &protocol.TeamCreateRequest{}
	if perr := decode(c.body, req); perr != nil {
		return nil, perr
	}
	s.membership.Lock()
	defer s.membership.Unlock()
	b, perr := s.bind(c, &protocol.TeamCreateRequest{TeamName: req.TeamName, HumanLabel: req.HumanLabel}, "team", "create")
	if perr != nil {
		return nil, perr
	}
	var created protocol.TeamCreateResult
	if protocol.Decode(b.result, &created) != nil {
		return nil, internal()
	}
	s.founded(&created, b.who)
	return s.answer(b)
}

// teamJoin joins a team as the caller, as teamCreate creates one. A
// rejected secret is the fs adapter's one fixed `unauthorized`, and a
// principal that would have been new is discarded. The secret that joins
// is the team's current one and a banned principal's join is the rejected
// join (the contract's section 3a), which admission decides before the fs
// adapter is asked.
func (s *Server) teamJoin(c *call) (any, *protocol.Error) {
	req := &protocol.TeamJoinRequest{}
	if perr := decode(c.body, req); perr != nil {
		return nil, perr
	}
	s.membership.Lock()
	defer s.membership.Unlock()
	secret, perr := s.admission(c.who, req.JoinSecret)
	if perr != nil {
		return nil, perr
	}
	b, perr := s.bind(c, &protocol.TeamJoinRequest{JoinSecret: secret, HumanLabel: req.HumanLabel}, "team", "join")
	if perr != nil {
		return nil, perr
	}
	var joined protocol.TeamJoinResult
	if protocol.Decode(b.result, &joined) != nil {
		return nil, internal()
	}
	s.admitted(&joined, b.who)
	return s.answer(b)
}

// A binding is a create or a join that succeeded: the fs adapter's result,
// the principal it ran for, and whether that principal is new and so is
// still owed its credential.
type binding struct {
	result jsontext.Value
	who    *principal
	fresh  bool
}

// bind runs a create or a join for the call's principal, or for a new one
// that exists only if the command succeeds.
func (s *Server) bind(c *call, input any, args ...string) (*binding, *protocol.Error) {
	who, fresh := c.who, false
	if who == nil {
		who, fresh = s.newPrincipal(), true
	}
	stdin, err := json.Marshal(input)
	if err != nil {
		return nil, internal()
	}
	result, perr := s.fs(who, stdin, args...)
	if perr != nil {
		if fresh {
			_ = os.RemoveAll(who.dir)
		}
		return nil, perr
	}
	return &binding{result: result, who: who, fresh: fresh}, nil
}

// answer is the result of a create or a join as the response carries it:
// the fs adapter's result, with a new principal's credential added.
func (s *Server) answer(b *binding) (any, *protocol.Error) {
	if !b.fresh {
		return b.result, nil
	}
	members := map[string]jsontext.Value{}
	if protocol.Unmarshal(b.result, &members) != nil {
		return nil, internal()
	}
	issued, err := s.issue(b.who)
	if err != nil {
		return nil, internal()
	}
	members["credential"] = jsontext.Value(strconv.Quote(issued))
	return members, nil
}

// teamLeave revokes the caller's membership of the team the request
// names. Leaving a team the caller is not an active member of is the
// success it always is (4.4.10: idempotent), and changes nothing.
func (s *Server) teamLeave(c *call) (any, *protocol.Error) {
	teamRef, perr := text(c.doc, "team_ref", true)
	if perr != nil {
		return nil, perr
	}
	status, perr := s.status(c.who)
	if perr != nil {
		return nil, perr
	}
	if status.TeamRef != teamRef {
		return &protocol.TeamLeaveResult{TeamRef: teamRef, PrincipalRef: status.PrincipalRef, Left: true}, nil
	}
	return s.fs(c.who, nil, "team", "leave")
}

// teamMembers answers the roster of the team the request names, with the
// version of the secret each member last joined with beside it when the
// server carries the administration endpoints (the contract's section 3a).
func (s *Server) teamMembers(c *call) (any, *protocol.Error) {
	if perr := s.inTeam(c); perr != nil {
		return nil, perr
	}
	result, perr := s.fs(c.who, nil, "team", "members")
	if perr != nil || !s.teamAdmin {
		return result, perr
	}
	return s.withJoinedVersions(result)
}

// sessionRegister registers a session in the team the request names. The
// body is the registration with `team_ref` beside it; the fs adapter reads
// the registration and ignores the member it does not know.
func (s *Server) sessionRegister(c *call) (any, *protocol.Error) {
	if perr := s.inTeam(c); perr != nil {
		return nil, perr
	}
	if perr := leaseInRange(c.body); perr != nil {
		return nil, perr
	}
	result, perr := s.fs(c.who, c.body, "session", "register")
	capabilities := s.capabilities()
	if perr != nil || len(capabilities) == 0 {
		return result, perr
	}
	// What the server carries is in this answer too, so that a session
	// needs no request more to know it (the contract's section 3d).
	var registered map[string]any
	if protocol.Unmarshal(result, &registered) != nil {
		return nil, internal()
	}
	registered["server_capabilities"] = capabilities
	return registered, nil
}

func (s *Server) sessionHeartbeat(c *call) (any, *protocol.Error) {
	id, perr := text(c.doc, "session_id", true)
	if perr != nil {
		return nil, perr
	}
	heartbeat := c.doc["heartbeat"]
	if len(heartbeat) == 0 || heartbeat.Kind() != '{' {
		return nil, invalid("heartbeat", "required", "heartbeat must be an object")
	}
	if perr := leaseInRange(heartbeat); perr != nil {
		return nil, perr
	}
	return s.fs(c.who, heartbeat, "session", "heartbeat", "--session="+id)
}

func (s *Server) sessionList(c *call) (any, *protocol.Error) {
	if perr := s.inTeam(c); perr != nil {
		return nil, perr
	}
	id, perr := text(c.doc, "session_id", false)
	if perr != nil {
		return nil, perr
	}
	args := []string{"session", "list"}
	if id != "" {
		args = append(args, "--session="+id)
	}
	var includeOffline bool
	if raw, present := c.doc["include_offline"]; present {
		if json.Unmarshal(raw, &includeOffline) != nil {
			return nil, invalid("include_offline", "invalid_value", "include_offline must be a boolean")
		}
	}
	if includeOffline {
		args = append(args, "--include-offline")
	}
	return s.fs(c.who, nil, args...)
}

func (s *Server) sessionClose(c *call) (any, *protocol.Error) {
	id, perr := text(c.doc, "session_id", true)
	if perr != nil {
		return nil, perr
	}
	return s.fs(c.who, nil, "session", "close", "--session="+id)
}

// messageSend hands the body to the fs adapter as it arrived, so the
// forbidden members of 4.4.6 are refused there and every other unknown
// member is ignored.
func (s *Server) messageSend(c *call) (any, *protocol.Error) {
	return s.fs(c.who, c.body, "message", "send")
}

func (s *Server) messageAck(c *call) (any, *protocol.Error) {
	id, perr := text(c.doc, "session_id", true)
	if perr != nil {
		return nil, perr
	}
	stdin, err := json.Marshal(map[string]jsontext.Value{"message_ids": orNull(c.doc["message_ids"])})
	if err != nil {
		return nil, internal()
	}
	return s.fs(c.who, stdin, "message", "ack", "--session="+id)
}

// credentialRevoke makes the presented credential unknown. The
// principal's directory, and so its membership, stays as it is.
func (s *Server) credentialRevoke(c *call) (any, *protocol.Error) {
	s.mu.Lock()
	delete(s.principals, c.key)
	s.mu.Unlock()
	return map[string]bool{"revoked": true}, nil
}

// ---- principals and credentials ----

// lookup returns the principal a credential's hash names, or nil.
func (s *Server) lookup(key [sha256.Size]byte) *principal {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.principals[key]
}

// newPrincipal reserves a private directory for a principal that does not
// exist yet. The fs adapter creates it on its first write.
func (s *Server) newPrincipal() *principal {
	s.mu.Lock()
	s.created++
	n := s.created
	s.mu.Unlock()
	dir := filepath.Join(s.dir, "principals", strconv.Itoa(n))
	return &principal{dir: dir, env: []string{
		"BRIGADE_CONFIG_DIR=" + filepath.Join(dir, "config"),
		"BRIGADE_STATE_DIR=" + filepath.Join(dir, "state"),
		"BRIGADE_FS_ROOT=" + s.store,
		"BRIGADE_PROFILE=default",
		"BRIGADE_LOG_LEVEL=error",
	}}
}

// issue mints a credential for who and remembers its hash.
func (s *Server) issue(who *principal) (string, error) {
	var raw [32]byte
	if _, err := rand.Read(raw[:]); err != nil {
		return "", err
	}
	issued := base64.RawURLEncoding.EncodeToString(raw[:])
	s.mu.Lock()
	s.principals[sha256.Sum256([]byte(issued))] = who
	s.mu.Unlock()
	return issued, nil
}

// profileStatus is what the fs adapter's `profile status` says about a
// principal's directory.
type profileStatus struct {
	TeamRef      string `json:"team_ref"`
	TeamName     string `json:"team_name"`
	PrincipalRef string `json:"principal_ref"`
}

// status reads the team a principal is bound to and its principal_ref.
func (s *Server) status(who *principal) (*profileStatus, *protocol.Error) {
	result, perr := s.fs(who, nil, "profile", "status")
	if perr != nil {
		return nil, perr
	}
	out := &profileStatus{}
	if protocol.Unmarshal(result, out) != nil {
		return nil, internal()
	}
	return out, nil
}

// inTeam checks the request's `team_ref` against the team the caller is
// bound to. A request that names another team, or a caller bound to none,
// is the uniform `unauthorized` of 4.5.7, the same bytes for a team that
// exists and one that does not (C-26, C-43).
func (s *Server) inTeam(c *call) *protocol.Error {
	teamRef, perr := text(c.doc, "team_ref", true)
	if perr != nil {
		return perr
	}
	status, perr := s.status(c.who)
	if perr != nil {
		return perr
	}
	if status.TeamRef == "" || status.TeamRef != teamRef {
		return notMember()
	}
	return nil
}

// ---- the fs adapter ----

// fs runs one fs adapter command for a principal and returns its result,
// or its failure as a server would word it.
func (s *Server) fs(who *principal, stdin []byte, args ...string) (jsontext.Value, *protocol.Error) {
	who.mu.Lock()
	defer who.mu.Unlock()
	var stdout bytes.Buffer
	fs.Run(args, bytes.NewReader(stdin), &stdout, io.Discard, who.env)
	var env protocol.Envelope
	if protocol.Unmarshal(stdout.Bytes(), &env) != nil || env.Validate() != nil {
		return nil, internal()
	}
	if env.OK {
		return env.Result, nil
	}
	return nil, translate(env.Error)
}

// translate turns the fs adapter's failure into the server's. A server
// never answers `usage`, `config` or `protocol_mismatch` (the contract's
// section 1): the fs adapter's "profile is not bound to a team" is, seen
// from a server, a principal that is not an active member of a team, and
// the rest of those three, like a directory that lost its credential,
// would be the stub's own fault.
func translate(e *protocol.ErrorObject) *protocol.Error {
	if e.Code == protocol.CodeConfig && e.Details["reason"] == "no_team_bound" {
		return notMember()
	}
	if _, answered := statuses[e.Code]; !answered || e.Code == protocol.CodeUnauthenticated {
		return internal()
	}
	return &protocol.Error{Code: e.Code, Message: e.Message, RetryAfterMS: e.RetryAfterMS, Details: e.Details}
}

// ---- errors ----

// notMember is the uniform unauthorized of 4.5.7, the fs adapter's own
// words for it.
func notMember() *protocol.Error {
	return &protocol.Error{Code: protocol.CodeUnauthorized, Message: "not an active member of this team"}
}

// secretRejected is the rejected join of the contract's section 3, the fs
// adapter's own words for it, so a join the stub refuses itself (a secret
// that was rotated away, a banned principal) is byte-identical to one the
// fs adapter refuses (a wrong secret, an unknown team).
func secretRejected() *protocol.Error {
	return &protocol.Error{Code: protocol.CodeUnauthorized, Message: "join secret rejected"}
}

func unknownCredential() *protocol.Error {
	return &protocol.Error{Code: protocol.CodeUnauthenticated, Message: "the credential is not known to this server"}
}

func internal() *protocol.Error {
	return &protocol.Error{Code: protocol.CodeInternal, Message: "the stand-in server failed"}
}

func invalid(field, reason, message string) *protocol.Error {
	return &protocol.Error{
		Code:    protocol.CodeInvalidInput,
		Message: message,
		Details: map[string]string{"field": field, "reason": reason},
	}
}

// ---- requests ----

// decode reads a request body as one of the protocol's shapes.
func decode(body []byte, v protocol.Validator) *protocol.Error {
	return asError(protocol.Decode(body, v))
}

// asError is err as the protocol error it is, nil for nil.
func asError(err error) *protocol.Error {
	if err == nil {
		return nil
	}
	var perr *protocol.Error
	if errors.As(err, &perr) && perr != nil {
		return perr
	}
	return internal()
}

// text reads a string member of the request. A required one must be
// present and not empty; an optional one may be absent.
func text(doc map[string]jsontext.Value, name string, required bool) (string, *protocol.Error) {
	raw, present := doc[name]
	if !present {
		if required {
			return "", invalid(name, "required", "required member "+name+" is missing or empty")
		}
		return "", nil
	}
	var value string
	if json.Unmarshal(raw, &value) != nil {
		return "", invalid(name, "invalid_value", name+" must be a string")
	}
	if value == "" && required {
		return "", invalid(name, "required", "required member "+name+" is missing or empty")
	}
	return value, nil
}

// number reads an optional integer member within low..high; absent is def.
func number(doc map[string]jsontext.Value, name string, def, low, high int) (int, *protocol.Error) {
	raw, present := doc[name]
	if !present {
		return def, nil
	}
	var value int
	if json.Unmarshal(raw, &value) != nil || value < low || value > high {
		return 0, &protocol.Error{
			Code:    protocol.CodeInvalidInput,
			Message: name + " must be between " + strconv.Itoa(low) + " and " + strconv.Itoa(high),
			Details: map[string]string{"field": name, "reason": "out_of_range", "min": strconv.Itoa(low), "max": strconv.Itoa(high)},
		}
	}
	return value, nil
}

// orNull is raw, or JSON null for an absent member, so a document built
// around it stays valid JSON and the fs adapter names the missing member.
func orNull(raw jsontext.Value) jsontext.Value {
	if len(raw) == 0 {
		return jsontext.Value("null")
	}
	return raw
}

// leaseInRange holds a registration's or a heartbeat's lease_seconds to
// the range every version 1 server implements (the contract's section 5),
// BAP/1's 30..600. The fs adapter's own range starts at 1.
func leaseInRange(document []byte) *protocol.Error {
	var doc struct {
		LeaseSeconds *int `json:"lease_seconds"`
	}
	// A document that does not parse has no lease to check, and the fs
	// adapter refuses it for what it is.
	_ = protocol.Unmarshal(document, &doc)
	return asError(protocol.DefaultLease().CheckSeconds("lease_seconds", doc.LeaseSeconds))
}

// ---- responses ----

// statuses is the contract's status table.
var statuses = map[protocol.Code]int{
	protocol.CodeInvalidInput:    http.StatusBadRequest,
	protocol.CodeUnauthenticated: http.StatusUnauthorized,
	protocol.CodeUnauthorized:    http.StatusForbidden,
	protocol.CodeNotFound:        http.StatusNotFound,
	protocol.CodeConflict:        http.StatusConflict,
	protocol.CodeLoopDetected:    http.StatusUnprocessableEntity,
	protocol.CodeRateLimited:     http.StatusTooManyRequests,
	protocol.CodeInternal:        http.StatusInternalServerError,
	protocol.CodeUnavailable:     http.StatusServiceUnavailable,
}

func writeResult(w http.ResponseWriter, result any) {
	raw, err := json.Marshal(result)
	if err != nil {
		writeError(w, internal())
		return
	}
	write(w, http.StatusOK, &protocol.Envelope{OK: true, ProtocolVersion: protocol.ProtocolVersion, Result: raw})
}

func writeError(w http.ResponseWriter, perr *protocol.Error) {
	status, known := statuses[perr.Code]
	if !known {
		perr, status = internal(), http.StatusInternalServerError
	}
	write(w, status, &protocol.Envelope{OK: false, ProtocolVersion: protocol.ProtocolVersion, Error: perr.Object()})
}

func write(w http.ResponseWriter, status int, env *protocol.Envelope) {
	body, err := json.Marshal(env)
	if err != nil {
		http.Error(w, "internal error", http.StatusInternalServerError)
		return
	}
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(status)
	_, _ = w.Write(append(body, '\n'))
}
