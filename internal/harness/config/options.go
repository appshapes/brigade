package config

import (
	"path/filepath"
	"strconv"
	"strings"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/harness/frame"
	"github.com/appshapes/brigade/internal/harness/notify"
	"github.com/appshapes/brigade/internal/protocol"
)

// The plugin options as the hooks receive them (6.1, A.5): Claude Code
// exports USER-SET values only, as CLAUDE_PLUGIN_OPTION_<KEY>; defaults
// are never exported and are applied here.
const (
	OptionConfigDir            = "CLAUDE_PLUGIN_OPTION_CONFIG_DIR"
	OptionAdapterCommand       = "CLAUDE_PLUGIN_OPTION_ADAPTER_COMMAND"
	OptionTeamInbound          = "CLAUDE_PLUGIN_OPTION_TEAM_INBOUND"
	OptionShareWorkspaceLabel  = "CLAUDE_PLUGIN_OPTION_SHARE_WORKSPACE_LABEL"
	OptionShareDoing           = "CLAUDE_PLUGIN_OPTION_SHARE_DOING"
	OptionWorkspaceLabel       = "CLAUDE_PLUGIN_OPTION_WORKSPACE_LABEL"
	OptionPollOnPrompt         = "CLAUDE_PLUGIN_OPTION_POLL_ON_PROMPT"
	OptionFrame                = "CLAUDE_PLUGIN_OPTION_FRAME"
	OptionFrameFile            = "CLAUDE_PLUGIN_OPTION_FRAME_FILE"
	OptionLabel                = "CLAUDE_PLUGIN_OPTION_LABEL"
	OptionSync                 = "CLAUDE_PLUGIN_OPTION_SYNC"
	OptionMessageSound         = "CLAUDE_PLUGIN_OPTION_MESSAGE_SOUND"
	OptionMessageNotification  = "CLAUDE_PLUGIN_OPTION_MESSAGE_NOTIFICATION"
	OptionMessageInterval      = "CLAUDE_PLUGIN_OPTION_MESSAGE_INTERVAL"
	OptionClaudeInboundSetting = "CLAUDE_PLUGIN_OPTION_CLAUDE_INBOUND_SETTING"
	OptionStatus               = "CLAUDE_PLUGIN_OPTION_STATUS"
	OptionFollowTeamMove       = "CLAUDE_PLUGIN_OPTION_FOLLOW_TEAM_MOVE"
	OptionTeamMoveInSession    = "CLAUDE_PLUGIN_OPTION_TEAM_MOVE_IN_SESSION"
	// OptionGrokStrict is Grok Build's own option, set in its options file
	// alone (work item 377, ADR 0021): the plugin's userConfig has none of
	// this name, so the variable is only ever the file's entry.
	OptionGrokStrict = "CLAUDE_PLUGIN_OPTION_GROK_STRICT"
	// OptionAntigravityWake is Antigravity CLI's own option, set in
	// antigravity-options.json alone (work item 533): "on" (default) asks the
	// agent to start `brigade inbox wake` for idle waking; "off" omits the
	// request so messages wait for the next prompt or model call.
	OptionAntigravityWake = "CLAUDE_PLUGIN_OPTION_ANTIGRAVITY_WAKE"
)

// The BRIGADE_* variables that stand in for three options OUTSIDE a
// session (a human's terminal, 4.1). Inside a session they are stripped.
// The frame options deliberately have no such fallback (P5-12): nothing
// outside a session ever builds a frame, and a variable would be a
// second, non-user-settings source for the one security text Brigade
// controls.
const (
	envAdapterCommand = "BRIGADE_ADAPTER_COMMAND"
	envTeamInbound    = "BRIGADE_TEAM_INBOUND"
	// envLabel stands in for the `label` option at a terminal, exactly as
	// BRIGADE_CONFIG_DIR stands in for config_dir there (card 24, part B):
	// a terminal `brigade team join` is not a plugin invocation and sees no
	// CLAUDE_PLUGIN_OPTION_* at all.
	envLabel = "BRIGADE_LABEL"
)

// The two keywords the `label` option takes besides a literal text (card
// 24, part B). The option decides what a `team create` or `team join`
// sends as the member's display label when no --label was given.
const (
	// LabelAccount — the default when the option is absent — sends the
	// member's Claude account email, read best effort at the point of use
	// (internal/harness/account). It is never resolved here: this package
	// reads the environment and nothing else.
	LabelAccount = "account"
	// LabelNone sends no label at all.
	LabelNone = "none"
)

// The details.reason values for option failures.
const (
	// ReasonInvalidProfileName: the profile option fails
	// adapterkit.CheckProfileName.
	// ReasonInvalidBoolean: a boolean option is none of the accepted
	// spellings.
	ReasonInvalidBoolean = "invalid_boolean"
	// ReasonInvalidFrameLevel: the frame option is none of open, guarded
	// and strict (frame.ReasonInvalidLevel, the same token).
	ReasonInvalidFrameLevel = frame.ReasonInvalidLevel
)

// Inbound is the harness's inbound policy as the team_inbound option asks
// for it: accept, hold or refuse (D18's value set, nothing else). Group
// D's policy package consumes it and folds in the native settings scan.
type Inbound string

// The three Inbound values.
const (
	InboundAccept Inbound = protocol.InboundAccept
	InboundHold   Inbound = protocol.InboundHold
	InboundRefuse Inbound = protocol.InboundRefuse
)

// The warning ParseInbound attaches. The hook prints it as context so the
// user learns why their session refuses.
const (
	// WarnInboundInvalid: the option is none of accept, hold and refuse.
	// The value is deliberately not echoed.
	WarnInboundInvalid = `Brigade: team_inbound must be "accept", "hold" or "refuse"; the value set is none of them, so the inbound policy is refuse — nothing is acknowledged blind.`
	// WarnFrameBothSet: both frame and frame_file are set; the more
	// specific value wins, as adapter_command beats the profile's default
	// adapter (D36), and the hook says so once (P5-12).
	WarnFrameBothSet = "Brigade: both `frame` and `frame_file` are set; the file's text is used and the `frame` level is ignored."
	// WarnSyncInvalid: the sync option is neither on nor off (folder-sync
	// plan §4.3). The value is deliberately not echoed, and an unexpected
	// spelling switches sync off rather than being guessed at, as
	// ParseInbound's does for the inbound policy.
	WarnSyncInvalid = `Brigade: sync must be "on" or "off"; the value set is neither, so file sync is off for this session.`
	// WarnFollowTeamMoveInvalid: the follow_team_move option is neither on
	// nor off (work item 273, ADR 0003). An unexpected spelling does not
	// follow: the member who set the option wanted a say, so the session
	// stays where it is and says so.
	WarnFollowTeamMoveInvalid = `Brigade: follow_team_move must be "on" or "off"; the value set is neither, so this session does not follow a team that moved.`
	// WarnGrokStrictInvalid: the grok_strict option is neither on nor off
	// (work item 377, ADR 0021). The member who set it wanted the strict
	// path, so an unexpected spelling is read as on, and the hook says so.
	WarnGrokStrictInvalid = `Brigade: grok_strict must be "on" or "off"; the value set is neither, so this session is held to the strict checks.`
	// WarnTeamMoveInSessionInvalid: the team_move_in_session option is
	// neither on nor off (work item 328, ADR 0007). An unexpected spelling
	// restores the refusal: the member who set the option wanted `team
	// move` kept out of their sessions, so it stays out and the session
	// says so.
	WarnTeamMoveInSessionInvalid = `Brigade: team_move_in_session must be "on" or "off"; the value set is neither, so brigade team move refuses to move a team from this session.`
	// WarnMessageSoundInvalid: the message_sound option is neither on nor
	// off (card 35); the session plays nothing and says so once.
	WarnMessageSoundInvalid = `Brigade: message_sound must be "on" or "off"; the value set is neither, so no sound is played for this session.`
	// WarnMessageNotificationInvalid: the same for message_notification
	// (card 36).
	WarnMessageNotificationInvalid = `Brigade: message_notification must be "on" or "off"; the value set is neither, so no notification is shown for this session.`
	// WarnMessageIntervalInvalid: the message_interval option is not a whole
	// number of seconds within notify's bounds (card 38); the default
	// applies.
	WarnMessageIntervalInvalid = "Brigade: message_interval must be a whole number of seconds from 5 to 3600; the value set is not, so the default of 30 seconds applies for this session."
	// WarnStatusInvalid: the status option is neither on nor off (card
	// 162); the session's Stop hook asks nothing and says so once.
	WarnStatusInvalid = `Brigade: status must be "on" or "off"; the value set is neither, so this session is not asked for its state at the end of a turn.`
	// WarnAntigravityWakeInvalid: the antigravity_wake option is neither on
	// nor off (work item 533); an unexpected spelling switches the wake
	// request off rather than starting turns with no person present.
	WarnAntigravityWakeInvalid = `Brigade: antigravity_wake must be "on" or "off"; the value set is neither, so this session does not ask to start the idle waker.`
)

// The two words the sync option takes (folder-sync plan §4.3).
const (
	SyncOn  = "on"
	SyncOff = "off"
)

// ParseSync maps a sync value to whether the session syncs the folders
// the project's team file lists: "" (unset — the default is on) or "on"
// → true; "off" → false; anything else → false with WarnSyncInvalid.
// Matching is exact after trimming, as ParseInbound's is. There is no
// BRIGADE_* fallback: the watcher that runs the sync adapter is a
// session's, so a terminal has nothing for the option to steer.
func ParseSync(raw string) (bool, string) {
	switch strings.TrimSpace(raw) {
	case "", SyncOn:
		return true, ""
	case SyncOff:
		return false, ""
	default:
		return false, WarnSyncInvalid
	}
}

// ParseFollowTeamMove maps a follow_team_move value to whether a session
// may follow its team to another backend on the word of the team's
// administrator, recorded on the backend the team left (work item 273, ADR
// 0003): "" (unset — the default is on) or "on" → true; "off" → false;
// anything else → false with WarnFollowTeamMoveInvalid. The grammar is
// ParseSync's, and there is no BRIGADE_* fallback: only a session's hooks
// follow (its start, and the child a prompt starts, work item 327, ADR
// 0008), and a terminal's `team join` is the member's own word.
func ParseFollowTeamMove(raw string) (bool, string) {
	switch strings.TrimSpace(raw) {
	case "", SyncOn:
		return true, ""
	case SyncOff:
		return false, ""
	default:
		return false, WarnFollowTeamMoveInvalid
	}
}

// ParseGrokStrict maps a grok_strict value to whether a Grok Build session
// is held to the checks no measurement backs (work item 377, ADR 0021): ""
// (unset: the default is off) or "off" → false; "on" → true; anything else
// → true with WarnGrokStrictInvalid. Off, the hook registers a session
// whose process name, start source, aliases, session id or workspace are
// not what Brigade expects, says so and goes on; on, it refuses each as it
// did until 0.57.0. The grammar is ParseSync's.
func ParseGrokStrict(raw string) (bool, string) {
	switch strings.TrimSpace(raw) {
	case "", SyncOff:
		return false, ""
	case SyncOn:
		return true, ""
	default:
		return true, WarnGrokStrictInvalid
	}
}

// ParseAntigravityWake maps an antigravity_wake value to whether an
// Antigravity CLI session asks the agent to start `brigade inbox wake` so
// team messages wake the session when idle (work item 533): "" (unset: the
// default is on) or "on" → true; "off" → false; anything else → false with
// WarnAntigravityWakeInvalid. The grammar is ParseSync's, and an unexpected
// spelling fails closed to off so a typo never asks to wake turns with no
// person present.
func ParseAntigravityWake(raw string) (bool, string) {
	switch strings.TrimSpace(raw) {
	case "", SyncOn:
		return true, ""
	case SyncOff:
		return false, ""
	default:
		return false, WarnAntigravityWakeInvalid
	}
}

// ParseTeamMoveInSession maps a team_move_in_session value to whether
// `brigade team move` may move a team, record where one went or clear that
// record from inside a session (work item 328, ADR 0007): "" (unset — the
// default is on) or "on" → true; "off" → false; anything else → false with
// WarnTeamMoveInSessionInvalid. The grammar is ParseSync's, and there is no
// BRIGADE_* fallback: at a terminal the command runs whatever the option
// says, because the option is about sessions and nothing else.
func ParseTeamMoveInSession(raw string) (bool, string) {
	switch strings.TrimSpace(raw) {
	case "", SyncOn:
		return true, ""
	case SyncOff:
		return false, ""
	default:
		return false, WarnTeamMoveInSessionInvalid
	}
}

// The two words of the message_sound and message_notification options
// (cards 35 and 36).
const (
	MessageSoundOn  = "on"
	MessageSoundOff = "off"
)

// ParseStatus maps a status value to whether the session's Stop hook may
// ask the model for its end-of-turn state — a note after a commit, a
// doing line after a long turn, a decision it waits on (card 162,
// manager-digest plan §5.3): "" (unset — the default is on) or "on" →
// true; "off" → false; anything else → false with WarnStatusInvalid. The
// grammar is ParseSync's, and there is no BRIGADE_* fallback: the hook is
// a session's.
func ParseStatus(raw string) (bool, string) {
	switch strings.TrimSpace(raw) {
	case "", SyncOn:
		return true, ""
	case SyncOff:
		return false, ""
	default:
		return false, WarnStatusInvalid
	}
}

// ParseMessageSound maps a message_sound value to whether the session's
// watcher plays a sound as a message arrives (card 35): "" (unset — the
// default is off) or "off" → false; "on" → true; anything else → false
// with WarnMessageSoundInvalid. Matching is exact after trimming, as
// ParseSync's is, and there is no BRIGADE_* fallback for the same reason.
func ParseMessageSound(raw string) (bool, string) {
	return parseOffByDefault(raw, WarnMessageSoundInvalid)
}

// ParseMessageNotification is the same grammar for message_notification
// (card 36): whether the watcher shows a desktop notification as a
// message arrives, off unless the option says on.
func ParseMessageNotification(raw string) (bool, string) {
	return parseOffByDefault(raw, WarnMessageNotificationInvalid)
}

// ParseMessageInterval maps a message_interval value to the interval
// between two message sounds, or two notifications (card 38): "" (unset)
// → notify.DefaultInterval; a whole number of seconds from
// notify.IntervalFloor to notify.IntervalCeiling → that many seconds;
// anything else → the default with WarnMessageIntervalInvalid, which
// never echoes the value. A sign, a fraction, a unit and surrounding
// text all fail: the option is seconds, and nothing else.
func ParseMessageInterval(raw string) (time.Duration, string) {
	raw = strings.TrimSpace(raw)
	if raw == "" {
		return notify.DefaultInterval, ""
	}
	if len(raw) > 4 || strings.TrimLeft(raw, "0123456789") != "" {
		return notify.DefaultInterval, WarnMessageIntervalInvalid
	}
	n, err := strconv.Atoi(raw)
	if err != nil {
		return notify.DefaultInterval, WarnMessageIntervalInvalid
	}
	d := time.Duration(n) * time.Second
	if d < notify.IntervalFloor || d > notify.IntervalCeiling {
		return notify.DefaultInterval, WarnMessageIntervalInvalid
	}
	return d, ""
}

// parseOffByDefault is the on/off grammar of an option whose default is
// off: "" or "off" → false; "on" → true; anything else → false with the
// option's fixed warning, which never echoes the value.
func parseOffByDefault(raw, warn string) (bool, string) {
	switch strings.TrimSpace(raw) {
	case "", MessageSoundOff:
		return false, ""
	case MessageSoundOn:
		return true, ""
	default:
		return false, warn
	}
}

// ParseInbound maps a team_inbound value to the policy the option asks
// for: "" or "accept" → accept; "hold" → hold; "refuse" → refuse; anything
// else → refuse with WarnInboundInvalid. Matching is exact after trimming
// surrounding whitespace: an unexpected spelling fails closed rather than
// being guessed at.
func ParseInbound(raw string) (Inbound, string) {
	switch strings.TrimSpace(raw) {
	case "", protocol.InboundAccept:
		return InboundAccept, ""
	case protocol.InboundHold:
		return InboundHold, ""
	case protocol.InboundRefuse:
		return InboundRefuse, ""
	default:
		return InboundRefuse, WarnInboundInvalid
	}
}

// ParseLabelOption normalises a `label` value to one of the three things
// the option can mean: "" (absent) or "account" → LabelAccount; "none" →
// LabelNone; anything else → that literal text, sanitised with
// protocol.SanitizeLabel. Matching is exact after trimming, as ParseInbound's
// is. A literal that sanitises away to nothing becomes LabelNone rather
// than falling back to the account email: an unusable value must never
// widen what is shared.
func ParseLabelOption(raw string) string {
	switch v := strings.TrimSpace(raw); v {
	case "", LabelAccount:
		return LabelAccount
	case LabelNone:
		return LabelNone
	default:
		if label := protocol.SanitizeLabel(v); label != "" {
			return label
		}
		return LabelNone
	}
}

// LabelOption resolves the `label` option from environ: the plugin option
// when a hook set one, else BRIGADE_LABEL through Trusted — honoured at a
// terminal, stripped inside a session like every other BRIGADE_* (U-27).
// ParseOptions uses it, and so does a terminal `brigade team join`, so the
// hook and the terminal read the same option the same way.
func LabelOption(environ []string) string {
	v := strings.TrimSpace(adapterkit.Getenv(environ, OptionLabel))
	if v == "" {
		v = adapterkit.Getenv(Trusted(environ), envLabel)
	}
	return ParseLabelOption(v)
}

// LabelFor turns a resolved option value into the label actually sent:
// LabelNone sends nothing; LabelAccount asks account, the caller's
// best-effort reader of the Claude account email; anything else is the
// member's own literal text, already sanitised by ParseLabelOption. A nil
// account, or one that answers "", sends nothing too — reading the email
// is best effort, and a member whose account cannot be read joins
// unlabelled rather than failing.
func LabelFor(option string, account func() string) string {
	switch option {
	case LabelNone:
		return ""
	case LabelAccount:
		if account == nil {
			return ""
		}
		return account()
	default:
		return option
	}
}

// ParseBool parses a boolean option: "" is false (unset); true/false,
// 1/0, yes/no, on/off, case-insensitively after trimming; anything else is
// an error the caller maps to `config`.
func ParseBool(raw string) (bool, error) {
	switch strings.ToLower(strings.TrimSpace(raw)) {
	case "", "false", "0", "no", "off":
		return false, nil
	case "true", "1", "yes", "on":
		return true, nil
	default:
		return false, errInvalidBool
	}
}

// errInvalidBool is the sentinel ParseBool returns; optionErr wraps it.
var errInvalidBool = &protocol.Error{
	Code:    protocol.CodeConfig,
	Message: "boolean option must be true or false (also accepted: 1/0, yes/no, on/off)",
	Details: map[string]string{"reason": ReasonInvalidBoolean},
}

// Options are the plugin options with their defaults applied (6.1). They
// are the hook's configuration; the session-bound commands and the
// watcher never see them and read the by-pid map instead.
type Options struct {
	// ConfigDir is the absolute Brigade config directory: the config_dir
	// option, else the XDG default — never BRIGADE_CONFIG_DIR inside a
	// session.
	ConfigDir string
	// AdapterCommand is the raw adapter_command option, "" when unset. It
	// is the D36 per-session override; ResolveAdapter interprets it.
	AdapterCommand string
	// TeamInbound is the policy the option asks for (accept, hold or
	// refuse); TeamInboundWarning is non-empty when the option was invalid
	// and the hook must print it.
	TeamInbound        Inbound
	TeamInboundWarning string
	// ShareWorkspaceLabel is on unless the option says false (P11-5): the
	// hook then registers WorkspaceLabel, or when that is empty the
	// repository name it derives from the checkout (teamfile.RepoName).
	ShareWorkspaceLabel bool
	// WorkspaceLabel is the user's own sanitised label, "" when none was
	// given or sharing is off — the hook derives one in that case. Never
	// the working directory (T10).
	WorkspaceLabel string
	// ShareDoing is on unless the option says false (card 25, plan 5.2;
	// ruling 2: default on, the option is the opt-out): the session's own
	// model may publish one sentence about its work with `brigade doing`,
	// and the hook freezes the resolved mode into the by-pid map, because
	// the Bash-tool verb never sees CLAUDE_PLUGIN_OPTION_*. Off resolves
	// the mode to `off`: the verb refuses to publish and `--clear` still
	// works.
	ShareDoing bool
	// PollOnPrompt enables the prompt-hook poll (6.3).
	PollOnPrompt bool
	// ClaudeInboundSetting is on unless the option says false (card 50):
	// in a session that bypasses permission prompts, the hook puts
	// `"crossSessionInbound": "accept"` into the user settings file when
	// that file has no crossSessionInbound at all — the one write Brigade
	// makes under the Claude Code configuration directory
	// (policy.EnsureUserAccept). Off leaves the file alone; Brigade then
	// refuses in such a session, with the parity warning.
	ClaudeInboundSetting bool
	// Frame is the instruction level the frame option names (P5-12):
	// open, guarded or strict, default frame.DefaultLevel. FrameFile is
	// the cleaned absolute path of the frame_file option, "" when unset;
	// when it is set it wins and FrameWarning carries WarnFrameBothSet if
	// the level was set too. ParseOptions validates the level and the
	// path SHAPE only and performs no I/O: the hook reads the file.
	Frame        frame.Level
	FrameFile    string
	FrameWarning string
	// Label is the `label` option after ParseLabelOption: LabelAccount
	// (the default when the option is absent), LabelNone, or the member's
	// own sanitised text. It is the OPTION and never the label itself —
	// the account email is read at the point of use, so nothing here, and
	// nothing the hook writes, carries a member's email (card 24, part B).
	Label string
	// Sync is on unless the option says off (folder-sync plan §4.3): the
	// hook then freezes the team file's usable `sync` member into the
	// by-pid map and the watcher drives the sync adapter it names.
	// SyncWarning carries WarnSyncInvalid when the option was neither
	// word, and the hook prints it.
	Sync        bool
	SyncWarning string
	// MessageSound is on when the option says so (card 35): the hook
	// freezes it into the by-pid map and the watcher plays one quiet
	// sound as a message arrives. MessageSoundWarning carries
	// WarnMessageSoundInvalid when the option was neither word.
	MessageSound        bool
	MessageSoundWarning string
	// MessageNotification is the same for a desktop notification (card
	// 36), with its own warning.
	MessageNotification        bool
	MessageNotificationWarning string
	// MessageInterval is the interval between two sounds, or two
	// notifications (card 38): notify.DefaultInterval unless the option
	// gives a whole number of seconds within notify's bounds, with
	// WarnMessageIntervalInvalid when it gives something else.
	MessageInterval        time.Duration
	MessageIntervalWarning string
	// Status is on unless the option says off (card 162): the Stop hook
	// may then ask the model for its end-of-turn state under the gates of
	// the manager-digest plan §5.3. StatusWarning carries
	// WarnStatusInvalid when the option was neither word.
	Status        bool
	StatusWarning string
	// FollowTeamMove is on unless the option says off (work item 273, ADR
	// 0003): a session whose team file names another backend for the team
	// it joined may then follow the team there, when the backend it joined
	// holds the administrator's record of exactly that move.
	// FollowTeamMoveWarning carries WarnFollowTeamMoveInvalid when the
	// option was neither word.
	FollowTeamMove        bool
	FollowTeamMoveWarning string
	// GrokStrict is off unless Grok Build's option grok_strict says on
	// (work item 377, ADR 0021): the one option that restores every refusal
	// of the Grok Build path that no measurement backs. GrokStrictWarning
	// carries WarnGrokStrictInvalid when the option was neither word.
	GrokStrict        bool
	GrokStrictWarning string
	// AntigravityWake is on unless Antigravity CLI's option antigravity_wake
	// says off (work item 533): when on, SessionStart and the resumed-session
	// PreInvocation nudge ask the agent to start `brigade inbox wake`.
	// AntigravityWakeWarning carries WarnAntigravityWakeInvalid when the
	// option was neither word.
	AntigravityWake        bool
	AntigravityWakeWarning string
	// TeamMoveInSession is on unless the option says off (work item 328,
	// ADR 0007): `brigade team move` may then move a team, record where one
	// went and clear that record from inside this member's sessions. The
	// hook freezes it into the start facts, because the command runs in the
	// Bash tool and never sees CLAUDE_PLUGIN_OPTION_*.
	// TeamMoveInSessionWarning carries WarnTeamMoveInSessionInvalid when
	// the option was neither word.
	TeamMoveInSession        bool
	TeamMoveInSessionWarning string
}

// ParseOptions resolves Options from environ. Only CLAUDE_PLUGIN_OPTION_*
// is read for the options themselves; the fallbacks for an unset option
// go through Trusted, so BRIGADE_PROFILE, BRIGADE_CONFIG_DIR,
// BRIGADE_ADAPTER_COMMAND and BRIGADE_TEAM_INBOUND are honoured only
// outside a session and an explicit option always wins over them.
//
// Failures are `config` (exit 11) with details.option naming the option
// and details.reason the rule: an invalid profile name, a relative
// config_dir or frame_file, an unparsable boolean, a frame level outside
// its three words. The offending value is never echoed.
func ParseOptions(environ []string) (Options, error) {
	trusted := Trusted(environ)
	opt := func(name string) string { return strings.TrimSpace(adapterkit.Getenv(environ, name)) }
	var o Options

	if v := opt(OptionConfigDir); v != "" {
		if !filepath.IsAbs(v) {
			return Options{}, optionErr("config_dir", ReasonRelativePath, "config_dir option must be an absolute path")
		}
		o.ConfigDir = filepath.Clean(v)
	} else {
		dir, err := adapterkit.ConfigDir(trusted)
		if err != nil {
			return Options{}, err
		}
		o.ConfigDir = dir
	}

	o.AdapterCommand = opt(OptionAdapterCommand)
	if o.AdapterCommand == "" {
		o.AdapterCommand = strings.TrimSpace(adapterkit.Getenv(trusted, envAdapterCommand))
	}

	inbound := opt(OptionTeamInbound)
	if inbound == "" {
		inbound = adapterkit.Getenv(trusted, envTeamInbound)
	}
	o.TeamInbound, o.TeamInboundWarning = ParseInbound(inbound)

	o.ShareWorkspaceLabel = true
	if raw := opt(OptionShareWorkspaceLabel); raw != "" {
		share, err := ParseBool(raw)
		if err != nil {
			return Options{}, optionErr("share_workspace_label", ReasonInvalidBoolean, errInvalidBool.Message)
		}
		o.ShareWorkspaceLabel = share
	}
	if o.ShareWorkspaceLabel {
		o.WorkspaceLabel = protocol.SanitizeLabel(opt(OptionWorkspaceLabel))
	}

	o.ShareDoing = true
	if raw := opt(OptionShareDoing); raw != "" {
		share, err := ParseBool(raw)
		if err != nil {
			return Options{}, optionErr("share_doing", ReasonInvalidBoolean, errInvalidBool.Message)
		}
		o.ShareDoing = share
	}

	poll, err := ParseBool(opt(OptionPollOnPrompt))
	if err != nil {
		return Options{}, optionErr("poll_on_prompt", ReasonInvalidBoolean, errInvalidBool.Message)
	}
	o.PollOnPrompt = poll

	o.ClaudeInboundSetting = true
	if raw := opt(OptionClaudeInboundSetting); raw != "" {
		on, err := ParseBool(raw)
		if err != nil {
			return Options{}, optionErr("claude_inbound_setting", ReasonInvalidBoolean, errInvalidBool.Message)
		}
		o.ClaudeInboundSetting = on
	}

	rawLevel := opt(OptionFrame)
	level, err := frame.ParseLevel(rawLevel)
	if err != nil {
		return Options{}, optionErr("frame", ReasonInvalidFrameLevel, "frame option must be one of open, guarded and strict")
	}
	o.Frame = level
	if v := opt(OptionFrameFile); v != "" {
		if !filepath.IsAbs(v) {
			return Options{}, optionErr("frame_file", ReasonRelativePath, "frame_file option must be an absolute path")
		}
		o.FrameFile = filepath.Clean(v)
		if rawLevel != "" {
			o.FrameWarning = WarnFrameBothSet
		}
	}
	o.Label = LabelOption(environ)
	o.Sync, o.SyncWarning = ParseSync(opt(OptionSync))
	o.MessageSound, o.MessageSoundWarning = ParseMessageSound(opt(OptionMessageSound))
	o.MessageNotification, o.MessageNotificationWarning = ParseMessageNotification(opt(OptionMessageNotification))
	o.MessageInterval, o.MessageIntervalWarning = ParseMessageInterval(opt(OptionMessageInterval))
	o.Status, o.StatusWarning = ParseStatus(opt(OptionStatus))
	o.FollowTeamMove, o.FollowTeamMoveWarning = ParseFollowTeamMove(opt(OptionFollowTeamMove))
	o.GrokStrict, o.GrokStrictWarning = ParseGrokStrict(opt(OptionGrokStrict))
	o.AntigravityWake, o.AntigravityWakeWarning = ParseAntigravityWake(opt(OptionAntigravityWake))
	o.TeamMoveInSession, o.TeamMoveInSessionWarning = ParseTeamMoveInSession(opt(OptionTeamMoveInSession))
	return o, nil
}

// optionErr is the `config` failure for one option. message is fixed
// text; the value is never part of it.
func optionErr(option, reason, message string) *protocol.Error {
	return &protocol.Error{
		Code:    protocol.CodeConfig,
		Message: message,
		Details: map[string]string{"option": option, "reason": reason},
	}
}
