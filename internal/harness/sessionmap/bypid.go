// Package sessionmap is the hook-written state that binds a Claude Code
// process to its Brigade session (plan 3.2, 6.5): the by-pid map at
// ${stateDir}/sessions/by-pid/<claude_pid>.json, from which the
// session-bound commands and the watcher resolve EVERYTHING (profile,
// config dir, adapter argv, Brigade session id, team, socket path), and the
// by-native map at ${stateDir}/sessions/by-native/<claude_session_id>.json,
// which lets a later `claude --resume` re-open the same Brigade session
// (3.7). Neither map ever holds the messaging token (3.2).
//
// Trust: the by-pid map is an unauthenticated trust boundary guarded by
// filesystem permissions alone (E0-7) — whoever can write it decides which
// profile and team a session acts as. The reader therefore applies every
// check available and refuses anything else with `config`,
// details.reason "map_not_private": a regular file opened without following
// a symlink, mode granting nothing to group or other, owned by the current
// uid, within the size cap, valid JSON of the expected shape whose
// claude_pid matches its file name. A hook that rewrites the map on every
// SessionStart (E0-8: it re-fires on /clear) is what keeps a planted map
// from surviving to the first Bash call; this package supplies the
// overwrite semantics that idempotence needs.
//
// Every side effect here is a file under the caller's Store.StateDir; the
// clock is the caller's (RegisteredAt/UpdatedAt are set by the hook) and
// the owner check is injectable through Store.Stat, so tests stay hermetic.
package sessionmap

import (
	"errors"
	"path"
	"path/filepath"
	"regexp"
	"strings"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/harness/doing"
	"github.com/appshapes/brigade/internal/harness/frame"
	"github.com/appshapes/brigade/internal/harness/notify"
	"github.com/appshapes/brigade/internal/harness/polling"
	"github.com/appshapes/brigade/internal/protocol"
)

// The details.reason values of the `config` errors this package returns.
const (
	// ReasonMapNotPrivate: the file failed the privacy checks (mode, owner,
	// symlink, regular file). details.check names which.
	ReasonMapNotPrivate = "map_not_private"
	// ReasonMapMalformed: the file is not a JSON object of the expected
	// shape, or exceeds MaxMapBytes.
	ReasonMapMalformed = "map_malformed"
	// ReasonMapInvalid: the JSON parsed but a member fails Validate;
	// details.field names it.
	ReasonMapInvalid = "map_invalid"
	// ReasonMapMismatch: the by-pid file's claude_pid is not the pid in its
	// file name (a copied or planted file).
	ReasonMapMismatch = "map_mismatch"
	// ReasonMapUnreadable: an I/O failure other than "missing" — the
	// underlying error is never echoed.
	ReasonMapUnreadable = "map_unreadable"
	// ReasonStateDirRelative: the Store's StateDir is empty or relative;
	// the harness always computes an absolute one (3.2).
	ReasonStateDirRelative = "state_dir_relative"
)

// ByPID is the by-pid map (plan 3.2): everything a session-bound command
// or the watcher needs, resolved by the hook once at SessionStart. It
// carries RESOLVED values only — the profile after its default applied,
// the config dir as an absolute path, the adapter as the argv prefix
// ResolveAdapter produced — never a raw option value and never the token.
type ByPID struct {
	// Grok binds monitor state to one direct TUI incarnation; absent on other hosts.
	Grok *GrokReceiver `json:"grok,omitzero"`
	// ClaudePID is the Claude Code process id; it is also the file name.
	ClaudePID int `json:"claude_pid"`
	// ClaudeSessionID is the native session id from the hook's stdin; it
	// is never sent to any backend (T10).
	ClaudeSessionID string `json:"claude_session_id"`
	// BrigadeSessionID is the adapter-assigned session id (4.4.3).
	BrigadeSessionID string `json:"brigade_session_id"`
	// TeamRef and TeamName are the profile's team binding at registration.
	TeamRef  string `json:"team_ref"`
	TeamName string `json:"team_name"`
	// SessionName is the display name registered (6.5).
	SessionName string `json:"session_name"`
	// WorkspaceLabel is the label registered with the session (P11-5):
	// the repository name the hook derived, or the user's own; "" when
	// sharing is off. The watcher carries it on a re-open, because a
	// resume that omits it clears it at the backend.
	WorkspaceLabel string `json:"workspace_label,omitempty"`
	// LabelOption is the `label` option as the hook resolved it (card 24,
	// part C): config.LabelAccount, config.LabelNone, or a literal the
	// member gave. The OPTION rides here, never a label — the account
	// email is read at the point of use by the watcher, exactly as
	// StartFacts does it, so this file never carries a member's email.
	// The watcher sends the resolved label on every registration, so a
	// membership whose label is empty is filled at the next session start
	// and at every watcher replacement.
	LabelOption string `json:"label_option,omitzero"`
	// DoingMode is the RESOLVED doing mode of card 25 (plan 5.2): one of
	// doing.ModeUnsupported, ModeOff, ModeUnasked, ModeAllowed and
	// ModeQuiet, frozen here by the SessionStart hook from the adapter's
	// capabilities, the `share_doing` option and the permission rules in
	// the settings it can read. `brigade doing` reads it to decide whether
	// to publish (the Bash-tool verb never sees CLAUDE_PLUGIN_OPTION_*);
	// the prompt hook reads it to decide whether a line may be printed. It
	// is safe on disk because it is one of five fixed words — never a
	// sentence, never a rule, never a byte of a settings file. Absent
	// (omitzero) in a map written before the mode existed; a reader treats
	// absent as "publish, print nothing" until the prompt hook resolves it
	// once.
	DoingMode string `json:"doing_mode,omitzero"`
	// PermissionMode is the hook stdin's permission_mode as last seen. The
	// inbound policy reads it for one rule (card 50): a bypassPermissions
	// session whose user settings carry no crossSessionInbound accept is
	// refused, because Claude Code would hold every post for a dialog.
	PermissionMode string `json:"permission_mode"`
	// NonInteractive is true for a `claude -p` session (CLAUDE_CODE_ENTRYPOINT
	// sdk-cli, 6.5); diagnostics only.
	NonInteractive bool `json:"non_interactive"`
	// Inbound is the EFFECTIVE policy the session runs under: accept, hold
	// or refuse (6.8) — the stronger of InboundDecided and InboundRequest
	// (card 126). It is the one member the watcher, the prompt hook's poll,
	// `inbox` and `whoami` read; nothing reads the other two to decide.
	Inbound string `json:"inbound"`
	// InboundDecided is the policy the hook decided (policy.Decide: the
	// team_inbound option, the native scan, the parity rule) — the
	// CEILING a runtime request can tighten below and return to, never
	// rise above (card 126). The SessionStart hook writes it and the
	// prompt hook rewrites it at every re-decision. Absent (omitzero) in a
	// map from before the member existed, where Decided reads Inbound.
	InboundDecided string `json:"inbound_decided,omitzero"`
	// InboundRequest is the runtime request `brigade inbound hold|refuse`
	// recorded for this one session (card 126): "" for none, else hold or
	// refuse. It is never accept — `brigade inbound accept` clears it —
	// so a request can only tighten. It lasts for the session's process:
	// the continue path of SessionStart (/clear) and the compact refresh
	// carry it, and so does the registration that moves a running session
	// to the backend its team went to (work item 327), and the one that goes
	// on after a /clear that the host told of as an end (ByNative); any other
	// fresh registration starts without one.
	InboundRequest string `json:"inbound_request,omitzero"`
	// FrameLevel is the instruction paragraph the frame carries: open,
	// guarded, strict, or custom for a user-supplied clause (P5-12). The
	// hook resolves it ONCE at SessionStart and freezes it here, so the
	// watcher never re-reads a user file minutes or hours later.
	FrameLevel string `json:"frame_level"`
	// FrameText is the resolved custom clause, EMPTY unless FrameLevel is
	// custom: a named level's text is a Go constant and is never carried
	// here, so a rewritten map cannot smuggle a different paragraph in
	// under a level's name.
	FrameText string `json:"frame_text"`
	// SocketPath is CLAUDE_CODE_MESSAGING_SOCKET as the hook saw it, or ""
	// on a host without an inbox socket. The token is NOT here.
	SocketPath string `json:"socket_path"`
	// TranscriptPath is the native transcript path from the hook's stdin,
	// read by the watcher for the model and context facts; it is never
	// sent to any backend (T10). "" when the hook document carried none
	// (or a relative one); omitted from the file then, so a map from
	// before it existed still reads.
	TranscriptPath string `json:"transcript_path,omitzero"`
	// Profile is the resolved profile name.
	TeamKey string `json:"team_key"`
	// ConfigDir is the resolved absolute Brigade config directory.
	ConfigDir string `json:"config_dir"`
	// Checkout is the canonical directory of the checkout the session
	// registered in: the one whose team file and pin its registration was
	// resolved from (work item 327, ADR 0008). A team's move is followed
	// for this checkout and no other: a prompt whose directory is in
	// another checkout of the member's changes nothing about where the
	// session is attached. Absent (omitzero) in a map written before the
	// member existed; the prompt hook then records the first checkout of
	// the session's team that a prompt comes from (hook/move.go).
	Checkout string `json:"checkout,omitzero"`
	// AdapterCommand is the resolved argv prefix prepended verbatim to
	// every adapter invocation; [] means the bundled adapter, which the
	// adapterclient resolves through os.Executable() at spawn time and
	// which is deliberately never pinned to a path here.
	AdapterCommand []string `json:"adapter_command"`
	// PluginBin is the bootstrap's resolved realpath when the hook knows
	// it (the shadowing check of 6.2), else "".
	PluginBin string `json:"plugin_bin"`
	// SyncAdapter, SyncFolders and SyncRoot are file sync as the hook
	// resolved it at SessionStart (folder-sync plan §4.3) and froze it for
	// the watcher, which drives the adapter, and for `brigade sync
	// status`: the NAME of the sync adapter the team file's `sync` member
	// gives (never a path — foldersync resolves it), the folders it lists
	// exactly as written (relative to the checkout), and the canonical
	// repository toplevel they are relative to. The adapter and the root
	// are set together — a usable member with something to sync and the
	// `sync` option on — or neither is, and then this session syncs
	// nothing; the folders are empty for a project that syncs only its
	// team's board (BoardFolder, card 263). Absent (omitzero) in a map
	// from before file sync existed, which reads as "off".
	SyncAdapter string   `json:"sync_adapter,omitzero"`
	SyncFolders []string `json:"sync_folders,omitzero"`
	SyncRoot    string   `json:"sync_root,omitzero"`
	// SyncScope is the repository's name as the hook derived it
	// (teamfile.RepoName), frozen beside the three above: the part of a
	// folder's id that keeps two repositories of one team apart (card
	// 42). It is never the `workspace_label` option, which a member may
	// set to anything: an id must be the same on every checkout. Absent
	// (omitzero) with sync off, in a map from before it existed, and for
	// a checkout with no name to derive — then the folders keep the ids
	// of 0.11.0 to 0.15.0 (foldersync.LegacyFolderID).
	SyncScope string `json:"sync_scope,omitzero"`
	// SyncMissing is the program that SyncAdapter needs and that was not on
	// the PATH of the hook that started this session (work item 741). The
	// watcher has that PATH and a command has its shell's, so a command
	// reads this instead of looking for itself: a board that file sync
	// alone would share is then on this machine alone. Absent (omitzero)
	// with nothing missing, with sync off, and in a map from before it
	// existed.
	SyncMissing string `json:"sync_missing,omitzero"`
	// StateFolder is the absolute path of the project's state folder
	// (card 162, manager-digest plan §5.1): the listed folder the team
	// file's `sync.state` names, under SyncRoot, where this session's
	// state entry is projected and where the watcher reads the team's.
	// Frozen beside the sync members and under the same conditions (sync
	// on, the member usable, the root resolved); absent (omitzero) for a
	// project that shares no state, with sync off, and in a map from
	// before it existed. The watcher reads it once, when it starts.
	StateFolder string `json:"state_folder,omitzero"`
	// BoardFolder is the absolute path of the team's board of work items
	// on this machine (card 263): a folder under Brigade's state directory
	// named after the team's reference (foldersync.BoardPath), outside
	// every checkout, which the sync
	// adapter shares with every teammate's machine whatever repository
	// their session is in. Frozen beside the sync members when the team
	// file's `sync.board` is true and under their conditions (sync on,
	// the member usable, the root resolved), with or without a listed
	// folder; absent (omitzero) for a team with no board, with sync off,
	// and in a map from before it existed. The watcher reads it once,
	// when it starts; `brigade work-item` reads it at every call.
	BoardFolder string `json:"board_folder,omitzero"`
	// BoardExchange says that the board is exchanged with the team's
	// Brigade server (work item 584, ADR 0058): the server this session
	// registered with keeps its teams' boards (server_capabilities, 4.4.2),
	// and the team's board is on. The board folder then stands without a
	// sync adapter: with sync off and with no engine too. Absent (omitzero)
	// for every other team, in a map from before it existed, and so in a
	// session that registered before the server took boards.
	BoardExchange bool `json:"board_exchange,omitzero"`
	// PersonID is who this session's member is on the team's board, as the
	// team's server answered this session's registration (work item 585,
	// 4.4.12): what `brigade work-item` writes beside the member's label,
	// offline too. Absent (omitzero) while the server does not know it, for
	// a team whose board no server keeps, and in a map from before it
	// existed; a change then carries the label alone.
	PersonID string `json:"person_id,omitzero"`
	// WaitingID is there while the member waits for the word of the team's
	// owner on who they are (work item 692): what stands beside the label in
	// a change in place of a person's id. Nobody has it as a person until the
	// owner has spoken, and it leads to the member's from then on.
	WaitingID string `json:"waiting_id,omitzero"`
	// MessageSound is the `message_sound` option as the hook resolved it
	// (card 35): true when this session's watcher plays one quiet sound
	// as a message arrives. The watcher re-reads it on every liveness
	// tick, so a SessionStart that flips the option takes effect without
	// a respawn. Absent (omitzero) when off, so a map from before the
	// option existed reads as off.
	MessageSound bool `json:"message_sound,omitzero"`
	// MessageNotification is the `message_notification` option the same
	// way (card 36): a desktop notification as a message arrives.
	MessageNotification bool `json:"message_notification,omitzero"`
	// MessageIntervalSeconds is the `message_interval` option as the hook
	// resolved it (card 38): the seconds between two sounds, or two
	// notifications, within notify's bounds. Absent (omitzero) in a map
	// from before the option existed, which Interval reads as the default.
	MessageIntervalSeconds int `json:"message_interval_seconds,omitzero"`
	// HeartbeatSeconds and RosterSeconds are the team file's `polling`
	// member as the hook froze it (card 53): how often the watcher
	// heartbeats — its lease is polling.LeaseBeats of them — and how often
	// folder sync reads the roster, each within package polling's bounds.
	// The watcher reads them once, when it starts, so the hook respawns it
	// when either changes. Absent (omitzero) for a value the member leaves
	// out, a team file without one, or a map from before it existed, all
	// read as the default.
	HeartbeatSeconds int `json:"heartbeat_seconds,omitzero"`
	RosterSeconds    int `json:"roster_seconds,omitzero"`
	// IdleCloseHours is the team file's `idle_close_hours` as the hook
	// froze it (card 61): nil for a member left out (polling's default), 0
	// for off. Entrypoint is the session's CLAUDE_CODE_ENTRYPOINT as the
	// hook saw it (else the registry's `entrypoint`), a short token the
	// hook validated; "" when neither had one. Together they decide
	// IdleClose: the watcher closes a session for want of activity only
	// when its host keeps the process after the conversation is closed
	// (polling.IdleCloseHost). Both read once at the watcher's start.
	IdleCloseHours *int   `json:"idle_close_hours,omitzero"`
	Entrypoint     string `json:"entrypoint,omitzero"`
	// HarnessVersion is the Claude Code version from the registry's
	// `version` member when present, else "unknown".
	HarnessVersion string `json:"harness_version"`
	// Harness is the host the session runs in (card 88): "muse" for a Muse
	// Code session, whose pid is the hook's parent and whose native id is
	// MUSE_SESSION_ID; "codex" for a Codex CLI session (card 107); absent
	// (omitzero) for a Claude Code session and for every map written before
	// the member existed, which read as claude-code. The watcher and the
	// commands key their host-specific behaviour (the sink, the queue, the
	// frame's prose) on it.
	Harness string `json:"harness,omitzero"`
	// HostProcessPID is the process whose life is the session's when that
	// process is NOT the map's key (card 107; work item 532): a Codex CLI
	// session is keyed by a number derived from its thread id, because Codex
	// runs its hooks from the shared app-server daemon, whose pid every
	// Codex session on the machine would otherwise share; an Antigravity CLI
	// session is keyed by a number derived from its conversation id, because
	// one agy process can hold one conversation after another (/new). The
	// hook's parent goes here, and the watcher polls it instead of the key:
	// on Codex the process that also runs the model's commands (measured on
	// 0.166.0, work item 539: the `codex exec` process, the TUI in embedded
	// mode, the app-server in daemon mode), and the agy process on
	// Antigravity. A command's session is decided by it (config.
	// CommandEnviron). Absent (omitzero) for every other host, where the key
	// is the process.
	HostProcessPID int `json:"host_process_pid,omitzero"`
	// PIDSpace is where the map's process numbers mean what they say (work item
	// 733): this run of this machine and, on Linux, the pid namespace. A start
	// that finds the map elsewhere, in a home that two machines or a container
	// share, cannot tell by them that a process is gone. Absent (omitzero) in a
	// map from before the member existed, and where it could not be told.
	PIDSpace string `json:"pid_space,omitzero"`
	// Model is the model the host named in the hook's stdin (Muse Code
	// does; Claude Code's comes from the transcript instead), sanitised,
	// for the heartbeat's `model` member. Absent (omitzero) when the host
	// named none.
	Model string `json:"model,omitzero"`
	// RegisteredAt is when the Brigade session was registered; UpdatedAt
	// when this file was last rewritten. Both are the hook's clock.
	RegisteredAt time.Time `json:"registered_at,omitzero"`
	UpdatedAt    time.Time `json:"updated_at,omitzero"`
}

// Validate checks the members every by-pid map must carry before it is
// written or trusted: a positive pid, a Brigade session id, a valid
// profile name, an absolute config dir, an inbound value this harness
// implements (accept, hold or refuse) — with, when the decided policy is
// present, the effective value equal to the stronger of it and the request,
// so a map can neither loosen a request nor carry a request of accept
// (card 126) — a well-formed adapter argv, an
// absolute or empty socket path, an absolute or empty transcript path (the
// watcher opens it; a relative one would name a file relative to whatever
// its cwd is), an absent or valid doing mode (one of the five words of
// package doing; absent is a map from before the mode existed), and the
// frame members of P5-12 (a level
// among the four; a text only under custom, and then a non-empty one
// within frame.MaxCustomBytes that passes frame.CheckClause). The failure
// is `config` with details.field naming the member; the value is never
// echoed.
func (m *ByPID) Validate() error {
	switch {
	case m.ClaudePID <= 0:
		return errInvalid("claude_pid")
	case m.BrigadeSessionID == "":
		return errInvalid("brigade_session_id")
	case adapterkit.CheckProfileName(m.TeamKey) != nil:
		return errInvalid("team_key")
	case !filepath.IsAbs(m.ConfigDir):
		return errInvalid("config_dir")
	case m.Checkout != "" && !filepath.IsAbs(m.Checkout):
		return errInvalid("checkout")
	case m.Inbound != protocol.InboundAccept && m.Inbound != protocol.InboundHold && m.Inbound != protocol.InboundRefuse:
		return errInvalid("inbound")
	case m.InboundDecided != "" && m.InboundDecided != protocol.InboundAccept && m.InboundDecided != protocol.InboundHold && m.InboundDecided != protocol.InboundRefuse:
		return errInvalid("inbound_decided")
	case m.InboundRequest != "" && m.InboundRequest != protocol.InboundHold && m.InboundRequest != protocol.InboundRefuse:
		return errInvalid("inbound_request")
	case m.InboundDecided != "" && m.Inbound != TightenInbound(m.InboundDecided, m.InboundRequest):
		return errInvalid("inbound")
	case CheckAdapterCommand(m.AdapterCommand) != nil:
		return errInvalid("adapter_command")
	case m.SocketPath != "" && !filepath.IsAbs(m.SocketPath):
		return errInvalid("socket_path")
	case m.TranscriptPath != "" && !filepath.IsAbs(m.TranscriptPath):
		return errInvalid("transcript_path")
	case m.DoingMode != "" && !doing.ValidMode(m.DoingMode):
		return errInvalid("doing_mode")
	case !frame.Level(m.FrameLevel).Valid():
		return errInvalid("frame_level")
	case m.FrameLevel != string(frame.LevelCustom) && m.FrameText != "":
		return errInvalid("frame_text")
	case m.FrameLevel == string(frame.LevelCustom) && frame.CheckClause(m.FrameText) != nil:
		return errInvalid("frame_text")
	case m.MessageIntervalSeconds != 0 && (m.MessageIntervalSeconds < int(notify.IntervalFloor/time.Second) || m.MessageIntervalSeconds > int(notify.IntervalCeiling/time.Second)):
		return errInvalid("message_interval_seconds")
	case m.HeartbeatSeconds != 0 && !polling.HeartbeatInRange(m.HeartbeatSeconds):
		return errInvalid("heartbeat_seconds")
	case m.RosterSeconds != 0 && !polling.RosterInRange(m.RosterSeconds):
		return errInvalid("roster_seconds")
	case m.IdleCloseHours != nil && !polling.IdleCloseInRange(*m.IdleCloseHours):
		return errInvalid("idle_close_hours")
	case m.Entrypoint != "" && !ValidEntrypoint(m.Entrypoint):
		return errInvalid("entrypoint")
	case m.Harness != "" && CheckHost(m.Harness) != nil:
		return errInvalid("harness")
	case m.HostProcessPID < 0:
		return errInvalid("host_process_pid")
	case m.Model != "" && protocol.SanitizeAttribute(m.Model) != m.Model:
		return errInvalid("model")
	}
	return m.validateSync()
}

// MaxEntrypointChars bounds the entrypoint token the map carries.
const MaxEntrypointChars = 64

// ValidEntrypoint reports whether s is an entrypoint token the map may
// carry: 1 to MaxEntrypointChars ASCII letters, digits, '-', '_' or '.',
// the shape of every value Claude Code is known to set ("cli", "sdk-cli",
// "claude-vscode"). The hook blanks anything else rather than write it.
func ValidEntrypoint(s string) bool {
	if s == "" || len(s) > MaxEntrypointChars {
		return false
	}
	for i := 0; i < len(s); i++ {
		c := s[i]
		switch {
		case c >= 'a' && c <= 'z', c >= 'A' && c <= 'Z', c >= '0' && c <= '9', c == '-', c == '_', c == '.':
		default:
			return false
		}
	}
	return true
}

// IdleClose is the idle close this map asks for (card 61): the team's
// hours, else polling's default, as a duration — and zero, which the
// watcher reads as never, when the member is 0 or when the entrypoint is
// not a host that keeps its process after the conversation is closed.
func (m *ByPID) IdleClose() time.Duration {
	if !polling.IdleCloseHost(m.Entrypoint) {
		return 0
	}
	return polling.IdleClose(m.IdleCloseHours)
}

// Interval is the interval between two message sounds, or two
// notifications, this map asks for: the member's seconds, or
// notify.DefaultInterval when the member is absent.
func (m *ByPID) Interval() time.Duration {
	if m.MessageIntervalSeconds == 0 {
		return notify.DefaultInterval
	}
	return time.Duration(m.MessageIntervalSeconds) * time.Second
}

// Heartbeat is the heartbeat interval this map asks for: the member's
// seconds, or polling's default when the member is absent.
func (m *ByPID) Heartbeat() time.Duration { return polling.Heartbeat(m.HeartbeatSeconds) }

// Roster is the interval between two folder-sync roster reads this map
// asks for: the member's seconds, or polling's default.
func (m *ByPID) Roster() time.Duration { return polling.Roster(m.RosterSeconds) }

// syncAdapterName is the team file's adapter-name rule (folder-sync plan
// §4.1): a map member names an adapter, never a path or a command.
var syncAdapterName = regexp.MustCompile(`^[a-z0-9][a-z0-9_-]{0,31}$`)

// validateSync checks the sync members as one: all absent, or an
// adapter name, a clean absolute root and something to sync — at least
// one folder, each a clean relative path that stays under the root, or
// the team's board (card 263), or both — a scope that is absent or a
// repository name, and a state folder and a board folder that are each
// absent or a clean absolute path (cards 162, 263); a board exchanged with
// the team's server stands alone too. Only what the watcher
// needs to build a folder path and id it can hand an adapter: the team
// file's parser applied its own rules before the hook froze these.
func (m *ByPID) validateSync() error {
	if m.BoardExchange && m.BoardFolder == "" {
		return errInvalid("board_exchange")
	}
	if m.PersonID != "" && !protocol.ValidPersonID(m.PersonID) {
		return errInvalid("person_id")
	}
	if m.WaitingID != "" && !protocol.ValidPersonID(m.WaitingID) {
		return errInvalid("waiting_id")
	}
	if m.BoardFolder != "" && (!filepath.IsAbs(m.BoardFolder) || filepath.Clean(m.BoardFolder) != m.BoardFolder) {
		return errInvalid("board_folder")
	}
	if m.SyncMissing != "" && (m.SyncAdapter == "" || !syncAdapterName.MatchString(m.SyncMissing)) {
		return errInvalid("sync_missing")
	}
	if m.SyncAdapter == "" && len(m.SyncFolders) == 0 && m.SyncRoot == "" && m.SyncScope == "" && m.StateFolder == "" && (m.BoardFolder == "" || m.BoardExchange) {
		return nil
	}
	switch {
	case !syncAdapterName.MatchString(m.SyncAdapter):
		return errInvalid("sync_adapter")
	case !filepath.IsAbs(m.SyncRoot) || filepath.Clean(m.SyncRoot) != m.SyncRoot:
		return errInvalid("sync_root")
	case len(m.SyncFolders) == 0 && m.BoardFolder == "":
		return errInvalid("sync_folders")
	case m.SyncScope != "" && !ValidSyncScope(m.SyncScope):
		return errInvalid("sync_scope")
	case m.StateFolder != "" && (!filepath.IsAbs(m.StateFolder) || filepath.Clean(m.StateFolder) != m.StateFolder):
		return errInvalid("state_folder")
	}
	// The folder rule is the team file's (internal/harness/teamfile/sync.go
	// checkFolder) and nothing more: relative, path.Clean-unchanged, not ".".
	// A folder above the root ("../shared") is allowed on purpose — open by
	// default (owner ruling 2026-09-22) — and the two checks MUST agree: a
	// folder the parser calls usable that the map refused would fail
	// WriteByPID and cost every teammate of that project the session's
	// connection (Fable pre-release review, 2026-09-23).
	for _, f := range m.SyncFolders {
		if f == "" || f == "." || strings.HasPrefix(f, "/") || path.Clean(f) != f {
			return errInvalid("sync_folders")
		}
	}
	return nil
}

// ValidSyncScope reports whether s can be a folder id's scope: a
// repository name as teamfile.RepoName writes one — a label that
// sanitising leaves unchanged — with no "/", because the bundled adapter
// splits a folder's label "<scope>/<folder>" at its first one. The hook
// asks before it freezes a scope, so a name that fails is left out
// rather than costing the session its map.
func ValidSyncScope(s string) bool {
	return s != "" && s != "." && s != ".." && !strings.Contains(s, "/") && protocol.SanitizeLabel(s) == s
}

// LivenessPID is the process the watcher polls for the session's life: the
// host process the map names when it is not the key (card 107), else the
// key itself.
func (m *ByPID) LivenessPID() int {
	if m.HostProcessPID > 0 {
		return m.HostProcessPID
	}
	return m.ClaudePID
}

// Instruction is the frame instruction the map carries, for the two
// injectors (the watcher and the prompt-hook poll) to hand to
// inbound.Config. It is built, never validated, here: ReadByPID has
// already validated the members, and inbound.New validates it again as
// its own layer.
func (m *ByPID) Instruction() frame.Instruction {
	return frame.Instruction{Level: frame.Level(m.FrameLevel), Custom: m.FrameText}
}

// BundledRestCommand is the adapter_command of the second bundled adapter,
// this executable's `adapter rest` (work item 89): one element that is
// not a path. Like [], it names no file, so no map pins a binary; and no
// executable can be meant by it, because a command starts with an absolute
// path.
const BundledRestCommand = "bundled:rest"

// IsBundledRest reports whether argv is BundledRestCommand alone.
func IsBundledRest(argv []string) bool {
	return len(argv) == 1 && argv[0] == BundledRestCommand
}

// CheckAdapterCommand validates a resolved adapter argv prefix: every
// element non-empty and, when there is one, the first an absolute path.
// An empty argv is valid and means the bundled adapter, and so is
// BundledRestCommand alone. A relative executable is refused because a
// planted map must not be able to make the harness exec a path relative to
// whatever the cwd happens to be.
func CheckAdapterCommand(argv []string) error {
	if IsBundledRest(argv) {
		return nil
	}
	for _, a := range argv {
		if a == "" {
			return errors.New("adapter command has an empty element")
		}
	}
	if len(argv) > 0 && !filepath.IsAbs(argv[0]) {
		return errors.New("adapter command must start with an absolute path")
	}
	return nil
}

// errInvalid is the `config` failure for a map member that fails Validate.
func errInvalid(field string) *protocol.Error {
	return &protocol.Error{
		Code:    protocol.CodeConfig,
		Message: "the session map is not usable (member " + field + " is missing or invalid); restart the session or run /reload-plugins so the hook rewrites it",
		Details: map[string]string{"reason": ReasonMapInvalid, "field": field},
	}
}
