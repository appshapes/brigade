// Package watch is the detached inbound watcher of plan 6.6 and 6.8 — the
// process `brigade hook session-start` spawns with Setsid and the
// hook-built environment, and which then supervises the adapter's
// `message watch` child, runs every `message` event through the shared
// receive-side pipeline (internal/harness/inbound), injects each frame
// into the Claude Code session's inbox socket (internal/harness/socketpost)
// or, in the test harness's sink mode, appends it to a file, acknowledges
// only what was injected, heartbeats the Brigade session, and exits when
// the Claude Code process, the by-pid map or a SIGTERM says the session is
// over. Under the `hold` policy (P5-9) nothing is injected or acknowledged:
// the pipeline records each message in the session's pending file, and the
// watcher applies the release file `brigade inbox release` writes in a
// terminal — on its 2 s liveness tick and once when the watch child is
// ready — injecting exactly the released ids through the accept path. When
// the map carries a file-sync configuration (folder-sync plan §4.3) it also
// drives the project's sync adapter for the session's life (sync.go).
//
// Configuration comes ONLY from the environment the hook built
// (config.FromWatcherEnv: BRIGADE_CLAUDE_PID, BRIGADE_PROFILE,
// BRIGADE_CONFIG_DIR, BRIGADE_STATE_DIR, BRIGADE_ADAPTER_COMMAND as the
// resolved JSON array, BRIGADE_TEAM_INBOUND) plus CLAUDE_CODE_MESSAGING_SOCKET,
// CLAUDE_CODE_MESSAGING_TOKEN and CLAUDE_CONFIG_DIR, and from the by-pid map
// the hook wrote, which is the trust boundary (E0-7): the Brigade session
// id, the team, the name, the inbound policy and the profile are read from
// it, and a map that names another team key than the environment is `config`.
// The messaging token is held in memory only, goes on the socket auth line
// and nowhere else, and is registered with the log redactor.
//
// The watcher writes nothing to its stdout: its stdout and stderr are the
// log file the hook opened, and its own diagnostics go through adapterkit/log
// into ${stateDir}/logs/watcher-<claude_pid>.log, rotated once at LogRotateBytes.
//
// Every side effect that a lifecycle test needs to control is in [Deps]:
// process facts, the signal a superseded watcher receives, the clock, the
// registry, the socket poster, the request/response spawn seam, the
// intervals and schedules, the log rotation threshold, and a stop channel
// that ends the watcher exactly as SIGTERM would (so an in-process test never
// signals its own test binary). [RealDeps] is what internal/app passes.
package watch

import (
	"context"
	"errors"
	"fmt"
	"io"
	"io/fs"
	"log/slog"
	"os"
	"os/signal"
	"path/filepath"
	"strings"
	"sync"
	"sync/atomic"
	"syscall"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit"
	adlog "github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/buildinfo"
	"github.com/appshapes/brigade/internal/cli"
	"github.com/appshapes/brigade/internal/harness/adapterclient"
	"github.com/appshapes/brigade/internal/harness/backoff"
	"github.com/appshapes/brigade/internal/harness/boardexchange"
	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/foldersync"
	"github.com/appshapes/brigade/internal/harness/inbound"
	"github.com/appshapes/brigade/internal/harness/notice"
	"github.com/appshapes/brigade/internal/harness/notify"
	"github.com/appshapes/brigade/internal/harness/pidfile"
	"github.com/appshapes/brigade/internal/harness/policy"
	"github.com/appshapes/brigade/internal/harness/polling"
	"github.com/appshapes/brigade/internal/harness/registry"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/harness/socketpost"
	"github.com/appshapes/brigade/internal/harness/transcript"
	"github.com/appshapes/brigade/internal/harness/watchstate"
	"github.com/appshapes/brigade/internal/limits"
	"github.com/appshapes/brigade/internal/procutil"
	"github.com/appshapes/brigade/internal/protocol"
)

// The two Claude Code variables the watcher reads beside config's own
// (6.6). They are inherited from the hook's from-scratch environment, never
// from a session, and the token never leaves this process except on the
// socket auth line.
const (
	SocketVar = "CLAUDE_CODE_MESSAGING_SOCKET"
	TokenVar  = "CLAUDE_CODE_MESSAGING_TOKEN" //nolint:gosec // G101: the NAME of the variable, not a credential
	// LogLevelVar is the hook's BRIGADE_LOG_LEVEL for the watcher's own log.
	LogLevelVar = "BRIGADE_LOG_LEVEL"
	// SinkFlag and HostFlag are the two argv flags: `brigade watch --sink
	// <absolute file>` (the test harness and a Muse Code session, card 88)
	// or `brigade watch --host codex` (a Codex CLI session, card 107, whose
	// frames go out through `codex queue`).
	SinkFlag = "sink"
	HostFlag = "host"
	// StdinCommandsCapability is the describe capability that selects the
	// stdin command path over the one-shot calls (4.7).
	StdinCommandsCapability = "message.watch.stdin_commands"
	// DescriptionCapability is the describe capability an adapter that
	// stores and lists session_description advertises (4.7, C-13, C-19);
	// the re-open carries the doing line only when it is announced.
	DescriptionCapability = "session.description"
)

// The production values of the [Deps] knobs (6.6, 6.8).
const (
	// DefaultHeartbeatInterval is the periodic heartbeat of a team whose
	// team file does not set `polling.heartbeat_seconds`: 6.6's 30 s
	// (0.25.0 shipped 100 s; 0.26.0 restored 30 s). An activity flip, a
	// rename and an inbound change are each heartbeated at the next
	// liveness tick as well.
	DefaultHeartbeatInterval = polling.DefaultHeartbeatSeconds * time.Second
	DefaultPollInterval      = 2 * time.Second
	DefaultReadyTimeout      = 10 * limits.Times * time.Second
	// DefaultFatalExitGrace is how long a child may outlive an `error`
	// event it flagged retryable: false before it is stopped (C-37: 10 s).
	DefaultFatalExitGrace = 10 * time.Second
	// DefaultReplaceWait is how long the guard waits for a superseded
	// watcher to remove its pidfile after the SIGTERM.
	DefaultReplaceWait = 2 * limits.Times * time.Second
	// DefaultCloseWaitClean and DefaultCloseWaitDeath bound the session
	// close on the exit path: 1 s after a clean stop, 3 s when the Claude
	// process died (6.6, 3.8).
	DefaultCloseWaitClean = 1 * limits.Times * time.Second
	DefaultCloseWaitDeath = 3 * limits.Times * time.Second
	// DefaultGiveUpFailures inside DefaultGiveUpWindow ends the fast
	// restarts (6.6). A failure a restart can fix — `unavailable`,
	// `rate_limited` — then puts the watcher on the slow schedule, where it
	// stays until a child has been ready for DefaultHealthyAfter (card 34);
	// any other ends the watcher with exit 3, and the next prompt hook
	// respawns it.
	DefaultGiveUpFailures = 10
	DefaultGiveUpWindow   = 5 * time.Minute
	// DefaultActivityRetryGap is the least time a slow wait lasts before the
	// session's own activity may cut it short (card 34): a prompt is the
	// moment a person is waiting, so the watcher tries then rather than up
	// to five minutes later — but not more often than the fast schedule's
	// own cap, however busy the session is.
	DefaultActivityRetryGap = backoff.WatchRestartMax
	// DefaultHealthyAfter is how long a watch child must have been ready
	// before its end counts as a fresh failure sequence rather than one
	// more consecutive failure, and before a watcher on the slow schedule
	// says it has reconnected.
	DefaultHealthyAfter = time.Minute
	// DefaultLogRotateBytes is the log rotation threshold (6.6: 5 MB), the
	// sync adapters' log shares it.
	DefaultLogRotateBytes = foldersync.LogRotateBytes
	// DefaultLeaseSeconds is the lease the heartbeat asks for at the
	// default heartbeat, before it is clamped into the adapter's
	// advertised range: polling.LeaseBeats beats (6.6's 90 s at the 30 s
	// default). A team's own heartbeat derives its own
	// lease the same way (leaseWanted). It is not
	// protocol.LeaseDefaultSeconds, the lease an adapter grants a caller
	// that names none: a session whose watcher died without its exit path
	// shows online for up to one lease.
	DefaultLeaseSeconds = polling.LeaseBeats * polling.DefaultHeartbeatSeconds
	// ExitGaveUp is the exit status after DefaultGiveUpFailures of a kind
	// the slow schedule does not take.
	ExitGaveUp = 3
)

// PostFunc has socketpost.Post's shape.
type PostFunc func(ctx context.Context, target socketpost.Target, content string, opts socketpost.Options) error

// Deps are the injectable side effects of the watcher. The zero value of
// every member means its production default; RealDeps spells them out.
type Deps struct {
	// Lookup answers process facts (procutil.Lookup).
	Lookup pidfile.LookupFunc
	// Signal delivers sig to pid (syscall.Kill): the guard's SIGTERM to a
	// live watcher holding different values. A test injects a recorder so
	// it never signals its own process.
	Signal func(pid int, sig syscall.Signal) error
	// Clock is the time source (time.Now) for the pipeline, the give-up
	// window and the sink records.
	Clock func() time.Time
	// Registry opens Claude Code's session registry (registry.Dir).
	Registry func(claudeConfigDir string) fs.FS
	// Post writes one frame to the inbox socket (socketpost.Post) with
	// PostOptions.
	Post        PostFunc
	PostOptions socketpost.Options
	// Spawn is the request/response spawn seam of adapterclient.Client for
	// the one-shot ack/heartbeat/close calls; nil is the real spawn.
	Spawn adapterclient.SpawnFunc
	// Signals are the process signals that end the watcher (SIGTERM,
	// SIGINT). nil registers none, which an in-process test wants.
	Signals []os.Signal
	// Stop ends the watcher exactly as a signal would; nil in production.
	Stop <-chan struct{}
	// Looked is called at the end of each look of the two loops whose looks a
	// test has to wait for: LookLive, at the host process, the map, the
	// transcript's time and the registry, and LookRecord, at the session's
	// record. nil in production: nothing but a test's code can set it, no
	// option, variable, file or flag.
	Looked func(look string)
	// Writers counts the live state-directory writers (writers.go), for a
	// test that asserts the exit ordering: it is zero the instant Run
	// returns. nil in production, which counts nothing.
	Writers *WriterCount
	// BrigadeVersion is this binary's own version as a heartbeat and a
	// re-open report it (brigade_version, C-46); nil means
	// buildinfo.Claimed, which is nil itself for a binary with no version
	// to claim. A test injects one: a test binary has none.
	BrigadeVersion func() *string
	// SyncPeer seeds the folder-sync peer descriptor every heartbeat and
	// every re-open report (sync_peer, C-47); nil, or a nil answer, means
	// none yet and the member is absent — which never clears a stored one
	// (4.4.4). Production knows none at start: the watcher's sync goroutine
	// (plan folder-sync.md 4.3) stores the descriptor `attach` returns into
	// watcher.syncPeer. A test injects one.
	SyncPeer func() *string
	// SyncCommand, when set, is the sync adapter's argv prefix instead of
	// the one foldersync resolves from the map's sync_adapter (the plugin
	// binary, or brigade-sync-<name> on PATH). nil in production; a test
	// points it at `/bin/sh <fixture script>`.
	SyncCommand []string
	// SyncInterval is how often the sync goroutine re-applies folders and
	// peers, a local call (DefaultSyncInterval); SyncListInterval is how
	// often it reads the roster from the backend, applying at once when
	// the teammates' peers changed — zero, as in production, means the
	// map's `roster_seconds` (the team file's polling member, else
	// DefaultSyncListInterval); a test sets its own.
	SyncInterval     time.Duration
	SyncListInterval time.Duration
	// StatePruneDelay is how long after its start the state goroutine
	// first prunes the state folder (card 162, state.go), and
	// StatePruneInterval how often after that; StateCheckInterval is how
	// often the producer looks at the folder, and the unit of a
	// producer's rank delay; zero means the production cadence, a test
	// sets its own.
	StatePruneDelay    time.Duration
	StatePruneInterval time.Duration
	StateCheckInterval time.Duration
	// RecordInterval is how often the session's record is looked at while a
	// message is with Claude Code (record.go); zero means RecordInterval.
	RecordInterval time.Duration
	// StateChecked, when set, is called by the state goroutine each time
	// one of its checks has ended (state.go), so a test waits for checks
	// that ran where it would otherwise sleep through an interval of
	// them (work item 336). nil in production, which tells nobody.
	StateChecked func()
	// HoldGiveUp is how long after its wait ended a held ask that cannot
	// be sent is still tried before the hold ends unsent (card 236,
	// askhold.go); zero means DefaultHoldGiveUp, a test sets its own.
	HoldGiveUp time.Duration
	// Announce runs a program that speaks no protocol to completion: the
	// message-arrival sound player or desktop notifier (cards 35 and 36,
	// announce.go) and, in a Codex CLI session, `codex queue` (card 107,
	// codexqueue.go). argv is the fixed list the caller built, env the
	// from-scratch child environment; nil means adapterkit.RunQuiet. A test
	// injects a recorder.
	Announce func(ctx context.Context, argv, env []string) error
	// SoundCommand and BannerCommand, when set, are the player's and the
	// notifier's argv instead of the ones the notify package finds on
	// PATH; nil in production, a test sets them so the machine's own
	// programs do not decide the test. QueueCommand is the same for the
	// `codex` executable a Codex session's watcher queues into (card 107):
	// the argv prefix that stands for `codex`, nil in production.
	SoundCommand  []string
	BannerCommand []string
	QueueCommand  []string

	// HeartbeatInterval is the periodic heartbeat; zero, as in
	// production, means the map's `heartbeat_seconds` (the team file's
	// polling member, else DefaultHeartbeatInterval); a test sets its own.
	// LeaseSeconds is the lease the heartbeats ask for; zero, as in
	// production, derives it from the heartbeat (polling.LeaseSeconds); a
	// test whose heartbeat is milliseconds sets one, rather than ask a
	// one-second lease of its fs store.
	HeartbeatInterval time.Duration
	LeaseSeconds      int
	PollInterval      time.Duration
	ReadyTimeout      time.Duration
	FatalExitGrace    time.Duration
	ReplaceWait       time.Duration
	CloseWaitClean    time.Duration
	CloseWaitDeath    time.Duration
	// RestartSchedule builds the watch-child restart schedule
	// (backoff.WatchRestart); SlowSchedule the one it falls back to when the
	// give-up rule trips on a failure a restart can fix (backoff.WatchSlow);
	// InjectSchedule the socket failure schedule (backoff.AdapterError).
	RestartSchedule func() *backoff.Schedule
	SlowSchedule    func() *backoff.Schedule
	InjectSchedule  func() *backoff.Schedule
	GiveUpFailures  int
	GiveUpWindow    time.Duration
	HealthyAfter    time.Duration
	// ActivityRetryGap is DefaultActivityRetryGap.
	ActivityRetryGap time.Duration
	LogRotateBytes   int64
}

// stopRequests is the platform's out-of-band stop (procutil.StopRequests):
// nil on unix, where SIGTERM is the stop; on Windows the named event a
// hook's or another watcher's procutil.Terminate sets, read once per
// process because the event is this process's own.
var stopRequests, _ = procutil.StopRequests()

// RealDeps are the production dependencies.
func RealDeps() Deps {
	return Deps{
		Lookup:             procutil.Lookup,
		Signal:             realSignal,
		Clock:              time.Now,
		Registry:           registry.Dir,
		Post:               socketpost.Post,
		Announce:           runQuiet,
		Signals:            []os.Signal{syscall.SIGTERM, syscall.SIGINT},
		Stop:               stopRequests,
		PollInterval:       DefaultPollInterval,
		ReadyTimeout:       DefaultReadyTimeout,
		FatalExitGrace:     DefaultFatalExitGrace,
		ReplaceWait:        DefaultReplaceWait,
		CloseWaitClean:     DefaultCloseWaitClean,
		CloseWaitDeath:     DefaultCloseWaitDeath,
		RestartSchedule:    func() *backoff.Schedule { return backoff.WatchRestart(nil) },
		SlowSchedule:       func() *backoff.Schedule { return backoff.WatchSlow(nil) },
		InjectSchedule:     func() *backoff.Schedule { return backoff.AdapterError(nil) },
		GiveUpFailures:     DefaultGiveUpFailures,
		GiveUpWindow:       DefaultGiveUpWindow,
		HealthyAfter:       DefaultHealthyAfter,
		ActivityRetryGap:   DefaultActivityRetryGap,
		LogRotateBytes:     DefaultLogRotateBytes,
		SyncInterval:       DefaultSyncInterval,
		StatePruneDelay:    DefaultStatePruneDelay,
		StatePruneInterval: DefaultStatePruneInterval,
		StateCheckInterval: DefaultStateCheckInterval,
		RecordInterval:     RecordInterval,
		HoldGiveUp:         DefaultHoldGiveUp,
	}
}

// fromMap fills the knobs a team tunes in its team file's `polling`
// member (card 53) from the by-pid map the hook froze it into, unless a
// test set them: the heartbeat interval and the roster read's.
func (d Deps) fromMap(m *sessionmap.ByPID) Deps {
	if d.HeartbeatInterval <= 0 {
		d.HeartbeatInterval = m.Heartbeat()
	}
	if d.SyncListInterval <= 0 {
		d.SyncListInterval = m.Roster()
	}
	return d
}

// withDefaults fills every zero member with its production value, so a
// test may override one knob and inherit the rest. The heartbeat and the
// roster read are the map's, filled by fromMap once it is read.
func (d Deps) withDefaults() Deps {
	prod := RealDeps()
	if d.Lookup == nil {
		d.Lookup = prod.Lookup
	}
	if d.Signal == nil {
		d.Signal = prod.Signal
	}
	if d.Clock == nil {
		d.Clock = prod.Clock
	}
	if d.Registry == nil {
		d.Registry = prod.Registry
	}
	if d.Post == nil {
		d.Post = prod.Post
	}
	if d.Announce == nil {
		d.Announce = prod.Announce
	}
	if d.BrigadeVersion == nil {
		d.BrigadeVersion = buildinfo.Claimed
	}
	if d.PollInterval <= 0 {
		d.PollInterval = prod.PollInterval
	}
	if d.ReadyTimeout <= 0 {
		d.ReadyTimeout = prod.ReadyTimeout
	}
	if d.FatalExitGrace <= 0 {
		d.FatalExitGrace = prod.FatalExitGrace
	}
	if d.ReplaceWait <= 0 {
		d.ReplaceWait = prod.ReplaceWait
	}
	if d.CloseWaitClean <= 0 {
		d.CloseWaitClean = prod.CloseWaitClean
	}
	if d.CloseWaitDeath <= 0 {
		d.CloseWaitDeath = prod.CloseWaitDeath
	}
	if d.RestartSchedule == nil {
		d.RestartSchedule = prod.RestartSchedule
	}
	if d.SlowSchedule == nil {
		d.SlowSchedule = prod.SlowSchedule
	}
	if d.InjectSchedule == nil {
		d.InjectSchedule = prod.InjectSchedule
	}
	if d.GiveUpFailures <= 0 {
		d.GiveUpFailures = prod.GiveUpFailures
	}
	if d.GiveUpWindow <= 0 {
		d.GiveUpWindow = prod.GiveUpWindow
	}
	if d.HealthyAfter <= 0 {
		d.HealthyAfter = prod.HealthyAfter
	}
	if d.ActivityRetryGap <= 0 {
		d.ActivityRetryGap = prod.ActivityRetryGap
	}
	if d.LogRotateBytes <= 0 {
		d.LogRotateBytes = prod.LogRotateBytes
	}
	if d.SyncInterval <= 0 {
		d.SyncInterval = prod.SyncInterval
	}
	if d.StatePruneDelay <= 0 {
		d.StatePruneDelay = prod.StatePruneDelay
	}
	if d.StatePruneInterval <= 0 {
		d.StatePruneInterval = prod.StatePruneInterval
	}
	if d.StateCheckInterval <= 0 {
		d.StateCheckInterval = prod.StateCheckInterval
	}
	if d.RecordInterval <= 0 {
		d.RecordInterval = prod.RecordInterval
	}
	if d.HoldGiveUp <= 0 {
		d.HoldGiveUp = prod.HoldGiveUp
	}
	return d
}

// args are the parsed argv of `brigade watch`.
type args struct {
	sink     string
	host     string
	logLevel string
}

// parseArgs accepts exactly `[--sink <path> | --host codex] [--log-level
// <level>]`, in either `--flag value` or `--flag=value` form. Anything else
// is `usage`.
func parseArgs(argv []string) (args, error) {
	var a args
	for i := 0; i < len(argv); i++ {
		name, value, hasValue := strings.Cut(strings.TrimLeft(argv[i], "-"), "=")
		if !strings.HasPrefix(argv[i], "-") || name == "" {
			return a, errors.New("unexpected argument; usage: brigade watch [--sink <absolute file> | --host codex]")
		}
		if !hasValue {
			if i+1 >= len(argv) {
				return a, errors.New("flag --" + name + " needs a value")
			}
			i++
			value = argv[i]
		}
		switch name {
		case SinkFlag:
			if !filepath.IsAbs(value) {
				return a, errors.New("--sink must be an absolute path")
			}
			a.sink = value
		case HostFlag:
			// The host whose own command the watcher delivers through:
			// the one whose delivery is a queue, which the hook names
			// here where it starts a watcher with no sink.
			if config.Host(value).Delivery() != config.DeliverQueue {
				return a, errors.New("--host names a host the watcher cannot deliver into: it takes one that is reached through a command of its own, as codex is")
			}
			a.host = value
		case "log-level":
			if _, err := adlog.ParseLevel(value); err != nil {
				return a, errors.New("--log-level must be one of error, warn, info, debug")
			}
			a.logLevel = value
		default:
			return a, errors.New("unknown flag; usage: brigade watch [--sink <absolute file> | --host codex]")
		}
	}
	return a, nil
}

// runConfig is everything Run resolved before the supervisor starts.
type runConfig struct {
	env  config.WatcherEnv
	sink string
	// host is the delivery host of `--host`: the one whose delivery is a
	// queue (config.DeliverQueue, Codex CLI today), whose frames
	// go out through `codex queue` (card 107); "" for a socket or a sink.
	host            string
	socketPath      string
	token           string
	claudeConfigDir string
	level           slog.Level
}

// loadConfig resolves the configuration from argv and the hook-built
// environment (6.6). A `--sink` with the socket variable set is `usage`:
// a real session must never be diverted to a file; so is `--host` with
// either, since a session has one road in. Without a socket, a sink or a
// host there is nothing to inject into: `config`.
func loadConfig(a args, environ []string) (runConfig, error) {
	var rc runConfig
	env, err := config.FromWatcherEnv(environ)
	if err != nil {
		return rc, err
	}
	rc.env = env
	rc.socketPath = adapterkit.Getenv(environ, SocketVar)
	rc.token = adapterkit.Getenv(environ, TokenVar)
	rc.sink = a.sink
	rc.host = a.host
	if rc.sink != "" && rc.socketPath != "" {
		return rc, &protocol.Error{
			Code:    protocol.CodeUsage,
			Message: "--sink is refused while " + SocketVar + " is set: a live session is never diverted to a file",
			Details: map[string]string{"reason": "sink_with_socket"},
		}
	}
	if rc.host != "" && (rc.sink != "" || rc.socketPath != "") {
		return rc, &protocol.Error{
			Code:    protocol.CodeUsage,
			Message: "--host is refused with --sink or while " + SocketVar + " is set: a session has one road in",
			Details: map[string]string{"reason": "host_with_socket_or_sink"},
		}
	}
	if rc.sink == "" && rc.socketPath == "" && rc.host == "" {
		return rc, &protocol.Error{
			Code:    protocol.CodeConfig,
			Message: "nothing to inject into: none of " + SocketVar + ", --sink and --host is set",
			Details: map[string]string{"reason": "no_socket"},
		}
	}
	if rc.socketPath != "" && !filepath.IsAbs(rc.socketPath) {
		return rc, &protocol.Error{
			Code:    protocol.CodeConfig,
			Message: SocketVar + " must be an absolute path",
			Details: map[string]string{"reason": "socket_relative"},
		}
	}
	dir, err := config.ClaudeConfigDir(environ)
	if err != nil {
		return rc, err
	}
	rc.claudeConfigDir = dir
	levelText := a.logLevel
	if levelText == "" {
		levelText = adapterkit.Getenv(environ, LogLevelVar)
	}
	rc.level = slog.LevelInfo
	if levelText != "" {
		lvl, perr := adlog.ParseLevel(levelText)
		if perr != nil {
			return rc, &protocol.Error{
				Code:    protocol.CodeConfig,
				Message: LogLevelVar + " must be one of error, warn, info, debug",
				Details: map[string]string{"reason": "invalid_log_level"},
			}
		}
		rc.level = lvl
	}
	return rc, nil
}

// Run is `brigade watch [--sink <file> | --host codex]`: the detached watcher's whole
// life, from the hook-built environment to the removed pidfile. It returns
// the process exit status: 0 after a clean end (the session is over, or
// another watcher already serves it), 2 for a usage refusal, 11 for a
// configuration it cannot honour, the 4.6 status of a non-retryable watch
// failure (4, 5, 10, 11, …) or ExitGaveUp after too many restarts of a
// child that fails for a reason the slow schedule does not take. Nothing
// is ever written to streams.Out; early refusals go to streams.Err in the
// one-line `brigade watch failed (<code>): <message>` form, everything
// after that to the log file.
func Run(argv []string, streams cli.Streams, environ []string, deps Deps) int {
	d := deps.withDefaults()
	a, err := parseArgs(argv)
	if err != nil {
		return reportEarly(streams.Err, &protocol.Error{Code: protocol.CodeUsage, Message: err.Error()})
	}
	rc, err := loadConfig(a, environ)
	if err != nil {
		return reportEarly(streams.Err, err)
	}

	logFile := newRotatingFile(logPath(rc.env.StateDir, rc.env.ClaudePID), d.LogRotateBytes)
	defer func() { _ = logFile.Close() }()
	var sink io.Writer = logFile
	if oerr := logFile.open(); oerr != nil {
		// A read-only state dir: the hook's stderr (the same log file when
		// it could be opened, else wherever the hook pointed it) is the
		// fallback rather than silence.
		sink = streams.Err
	}
	redactor := adlog.NewRedactor(rc.token)
	lg := adlog.New(sink, rc.level, redactor)

	w, code, err := newWatcher(rc, environ, d, lg)
	if err != nil {
		lg.Error("watcher cannot start", slog.String("code", string(codeOf(err))), adlog.Err(err))
		return code
	}
	return w.run()
}

// reportEarly writes the one-line failure of a refusal that happened before
// the log existed and returns the code's exit status.
func reportEarly(errw io.Writer, err error) int {
	code := codeOf(err)
	msg := "internal error"
	var perr *protocol.Error
	if errors.As(err, &perr) && perr != nil {
		msg = perr.Message
	}
	_, _ = fmt.Fprintf(errw, "%s watch failed (%s): %s\n", cli.Program, code, msg)
	return code.Exit()
}

// codeOf is the 4.6 code of err: a *protocol.Error's own, else internal.
func codeOf(err error) protocol.Code {
	var perr *protocol.Error
	if errors.As(err, &perr) && perr != nil {
		return perr.Code
	}
	return protocol.CodeInternal
}

// logPath is ${stateDir}/logs/watcher-<claude_pid>.log (3.2).
func logPath(stateDir string, claudePID int) string {
	return filepath.Join(stateDir, "logs", fmt.Sprintf("watcher-%d.log", claudePID))
}

// A watcher is one running `brigade watch`.
type watcher struct {
	// page is the board's page this watcher writes again at its heartbeat
	// when the board changed (ADR 0047); nil for a team with no board.
	page *boardPage
	// board exchanges the team's board with the team's Brigade server
	// (board.go, work item 584); nil for every other team.
	board *boardExchange

	deps    Deps
	rc      runConfig
	environ []string
	log     *slog.Logger
	client  *adapterclient.Client
	store   sessionmap.Store

	sessionID string
	teamRef   string
	// hostPID is the process whose life is the session's: the map's key
	// (CLAUDE_PID, the Muse process) or, for a Codex CLI session, the host
	// process the map names beside its thread-derived key (card 107).
	hostPID     int
	claudeStart string // the host pid's start token at startup (pid reuse)
	pipeline    *inbound.Pipeline
	pidPath     string
	releasePath string // the hold policy's release file (inbound.ReleasePath)
	entry       pidfile.Entry
	// lastReleaseIssue is the last reason the release file was left in
	// place, so a file that is refused on every tick is logged once.
	lastReleaseIssue string

	state    *shared
	injector *injector

	// writers counts the goroutines that can write under the state
	// directory, and writersLive is the same count for the log line the
	// join writes when it waits (writers.go); run joins them all before
	// its exit line and before the pidfile is released.
	writers     sync.WaitGroup
	writersLive atomic.Int64

	// transcript is the incremental reader of the session's native
	// transcript (internal/harness/transcript), refreshed right before
	// each heartbeat for the model and context facts it carries; nil
	// while the map names no path. lastModel is the model value last
	// heartbeated, for the one log line a change earns. Both are used
	// by heartbeat() alone — the session's command writer — under
	// transcriptMu, which exists because attempt's writerStopWait hang
	// catcher lets a writer stalled on a child's full stdin pipe outlive
	// its attempt, so two writers can briefly coexist.
	transcriptMu sync.Mutex
	transcript   *transcript.Reader
	lastModel    string
	// marks is what the record says of Brigade's messages and the pipeline was
	// not told yet (record.go), under transcriptMu too. record says that the
	// pipeline waits for it; taking is what was last shown of it, and
	// noRecordSince since when one was missed: both the looks' own,
	// which are the injector's first one and then the record loop's.
	marks         []transcript.Mark
	grew          bool // the record, since the last look
	record        bool
	taking        inbound.Taking
	noRecordSince time.Time
	// These are the injector goroutine's alone: the sink of a later conversation
	// ("" while rc.sink is the one), whether what an earlier one held is carried
	// over, and the conversation that the sink is written down for (deliver_muse.go).
	laterSink    string
	carried      bool
	conversation string
	carryAt      time.Time
	// hostFacts is guarded by transcriptMu, like the Claude reader. Only
	// heartbeat's command writer reads host history; hooks never do.
	hostFacts hostFactsReader

	// harnessVersion is the map's harness_version, carried on a re-open
	// registration (reopen.go); reopening keeps two re-open triggers —
	// the RPC path's error and an error event — from racing. harness is
	// the map's harness ("" reads as claude-code). The shared state keeps the
	// model, the host-named one a heartbeat carries when no transcript
	// supplies it (card 88).
	grokReceiver   *sessionmap.ByPID
	harnessVersion string
	harness        string
	reopening      atomic.Bool
	// brigadeVersion is THIS binary's own version as it reports it on the
	// wire (brigade_version, C-46), or nil when it has none to claim
	// (buildinfo.Claimed). It rides every heartbeat and every re-open, which
	// is how the roster learns that `/reload-plugins` replaced the watcher
	// with a newer one. A field rather than a call so a test can set it.
	brigadeVersion *string
	// syncPeer is this session's folder-sync peer descriptor as the wire
	// carries it (sync_peer, C-47), or nil while no sync adapter has
	// attached. It rides every heartbeat and every re-open — a resume that
	// omits it clears it at the backend, as it does the label. An atomic
	// because the goroutine that learns it (the sync adapter's `attach`,
	// plan folder-sync.md 4.3) is not the one that heartbeats.
	syncPeer atomic.Pointer[string]
	// sync is the file-sync configuration the map froze (sync.go); the
	// zero value runs no sync goroutine. stateFolder is the state folder
	// the map names (card 162, state.go), "" for none; teamName the map's
	// team name for the digest's header; produceAt and produceRoster are
	// the producer's: when this session produces the due digest and the
	// roster it ranked itself on, the state goroutine's alone.
	sync syncSetup
	// wasLeftOver is the last answer of leftOver, kept across a read of the
	// store that fails. runSync's goroutine alone reads and writes it.
	wasLeftOver   bool
	stateFolder   string
	teamName      string
	produceAt     time.Time
	produceRoster []protocol.SessionRecord
	// produceRetry holds, by lower-cased label, the time before which a
	// subscriber whose digest could not be sent is not tried again.
	produceRetry map[string]time.Time
	// startedAt is when this watcher was made, and holdRetry, by decision
	// id, the time before which a held ask that could not be sent is not
	// tried again (askhold.go, card 236); the state goroutine's alone.
	startedAt time.Time
	holdRetry map[string]time.Time
	// sound plays the message-arrival sound and banner shows the desktop
	// notification (announce.go, cards 35 and 36).
	sound  *announcer
	banner *announcer

	// degradedSince is when the give-up rule tripped on a failure a restart
	// can fix and the supervisor went to the slow schedule (card 34); zero
	// while it restarts at the fast pace. The supervisor's goroutine alone
	// reads and writes it: supervise, and the event loop it calls.
	degradedSince time.Time
	// codexMissing is set once a Codex session's watcher has logged that
	// no `codex` is on its PATH (codexqueue.go), so the line is not
	// repeated at every arrival.
	codexMissing atomic.Bool

	// idleClose is the map's IdleClose (card 61, idleclose.go): how long
	// the session may go without activity before this watcher closes it,
	// for a host that keeps its process after the conversation is closed
	// (the VS Code extension); zero for every other host and for a team
	// that switched it off. lastActive is the start, then the last
	// liveness tick that saw activity; transcriptSeen the transcript
	// mtime that tick compared. The supervisor's goroutine alone touches
	// them, through checkLiveness.
	idleClose      time.Duration
	lastActive     time.Time
	transcriptSeen time.Time

	// ctx ends with a signal, the Stop channel or a liveness verdict;
	// cancel is what every exit path calls first.
	ctx    context.Context
	cancel context.CancelFunc
	// stopReason names why ctx was cancelled ("signal", "stop",
	// "claude_gone", "map_gone", …); "" while running.
	stopReason string
	// answers is the check of the board for this session's asks
	// (boardanswer.go).
	answers boardAnswers
}

// newWatcher reads the by-pid map (the trust boundary) and builds the
// client, the pipeline and the shared state. A failure is a `config`
// exit 11 unless the error says otherwise.
func newWatcher(rc runConfig, environ []string, d Deps, lg *slog.Logger) (*watcher, int, error) {
	store := sessionmap.Store{StateDir: rc.env.StateDir}
	m, err := store.ReadByPID(rc.env.ClaudePID)
	switch {
	case errors.Is(err, fs.ErrNotExist):
		return nil, protocol.CodeConfig.Exit(), &protocol.Error{
			Code:    protocol.CodeConfig,
			Message: "no by-pid map for this session; the hook did not run",
			Details: map[string]string{"reason": config.ReasonNotRegistered},
		}
	case err != nil:
		return nil, codeOf(err).Exit(), err
	}
	if berr := deliveryOf(m.Harness).bind(&rc, m, d); berr != nil {
		return nil, protocol.CodeConfig.Exit(), berr
	}
	if m.TeamKey != rc.env.Profile {
		return nil, protocol.CodeConfig.Exit(), &protocol.Error{
			Code:    protocol.CodeConfig,
			Message: "the by-pid map names a different profile than the watcher's environment",
			Details: map[string]string{"reason": "map_team_key_mismatch"},
		}
	}
	if rc.host != "" && m.Harness != rc.host {
		// The hook that spawned this watcher wrote the map; a map naming
		// another harness is not the one it meant (card 107).
		return nil, protocol.CodeConfig.Exit(), &protocol.Error{
			Code:    protocol.CodeConfig,
			Message: "the by-pid map names a different harness than the watcher's --host",
			Details: map[string]string{"reason": "map_harness_mismatch"},
		}
	}
	d = d.fromMap(m)
	pol := policy.Policy(m.Inbound)
	if !pol.Valid() {
		pol = policy.Refuse
	}
	// The frame instruction comes from the MAP, as the policy does (P5-12):
	// the hook resolved it once at SessionStart; an invalid one is a
	// `config` exit from inbound.New, never a silent fallback.
	// A Muse Code session (card 88) reads the sink through a monitor and a
	// Codex CLI session (card 107) takes the frame as a queued turn, not
	// through Claude Code's inbox: no variant-C wrapper, and the frame's
	// prose is that host's receiver variant.
	pointed := config.Host(m.Harness).Pointed()
	pipe, err := inbound.New(inbound.Config{
		Policy:      pol,
		Instruction: m.Instruction(),
		SessionID:   m.BrigadeSessionID,
		TeamName:    m.TeamName,
		Wrap:        !pointed,
		Host:        config.Host(m.Harness).Frame(),
		Clock:       inbound.ClockFunc(d.Clock),
		Seen:        inbound.FileSeenStore{Path: inbound.SeenPath(rc.env.StateDir, m.BrigadeSessionID)},
		Pending: inbound.FilePendingStore{
			Path: inbound.PendingPath(rc.env.StateDir, m.BrigadeSessionID), SessionID: m.BrigadeSessionID,
		},
		Record: keepsRecord(&rc, m),
		Over: inbound.FileOverStore{
			Path: inbound.OverPath(rc.env.StateDir, m.BrigadeSessionID), Process: hostProcess(d, m.LivenessPID()),
		},
		Logger: lg,
	})
	if err != nil {
		return nil, protocol.CodeConfig.Exit(), err
	}
	levelText := "info"
	if rc.level == slog.LevelDebug {
		levelText = "debug"
	}
	client := &adapterclient.Client{
		Adapter:   rc.env.Adapter,
		Profile:   rc.env.Profile,
		ConfigDir: rc.env.ConfigDir,
		StateDir:  rc.env.StateDir,
		LogLevel:  levelText,
		Environ:   environ,
		Logger:    lg,
		Spawn:     d.Spawn,
	}
	w := &watcher{
		deps:         d,
		rc:           rc,
		environ:      environ,
		log:          lg,
		client:       client,
		store:        store,
		sessionID:    m.BrigadeSessionID,
		teamRef:      m.TeamRef,
		hostPID:      m.LivenessPID(),
		grokReceiver: m,
		pipeline:     pipe,
		record:       keepsRecord(&rc, m),
		harnessVersion: func() string {
			if m.HarnessVersion != "" {
				return m.HarnessVersion
			}
			return "unknown"
		}(),
		harness:        m.Harness,
		brigadeVersion: d.BrigadeVersion(),
		pidPath:        pidfile.Path(rc.env.StateDir, rc.env.ClaudePID),
		releasePath:    inbound.ReleasePath(rc.env.StateDir, m.BrigadeSessionID),
		state: newShared(socketpost.Target{Path: rc.socketPath, Token: rc.token},
			m.SessionName, m.Inbound, m.WorkspaceLabel, m.LabelOption, m.DoingMode, m.TranscriptPath, m.ClaudeSessionID),
		sync: syncSetup{
			adapter: m.SyncAdapter, served: m.BoardExchange, folders: m.SyncFolders, root: m.SyncRoot, scope: m.SyncScope, pluginBin: m.PluginBin, board: m.BoardFolder,
			configDir: rc.env.ConfigDir,
		},
		stateFolder: m.StateFolder,
		teamName:    m.TeamName,
		startedAt:   d.Clock(),
		idleClose:   m.IdleClose(),
	}
	w.page = newBoardPage(rc.env.StateDir, m.BoardFolder, m.TeamName)
	if m.BoardExchange && m.BoardFolder != "" {
		w.board = newBoardExchange(boardexchange.Place{Folder: m.BoardFolder, StateDir: rc.env.StateDir, TeamKey: m.TeamKey},
			boardClient{client}, lg, d.Clock)
	}
	w.sound = newSoundAnnouncer(w)
	w.banner = newBannerAnnouncer(w)
	w.sound.apply(m.MessageSound, m.Interval())
	w.banner.apply(m.MessageNotification, m.Interval())
	w.state.model = m.Model
	if d.SyncPeer != nil {
		w.syncPeer.Store(d.SyncPeer())
	}
	return w, 0, nil
}

// run is the watcher's life after configuration: the single-instance
// guard, the supervisor, the pidfile removal.
func (w *watcher) run() int {
	base, cancel := context.WithCancel(context.Background())
	w.ctx, w.cancel = base, cancel
	if len(w.deps.Signals) > 0 {
		sctx, stop := signal.NotifyContext(base, w.deps.Signals...)
		defer stop()
		w.ctx = sctx
	}
	if w.deps.Stop != nil {
		go func() {
			select {
			case <-w.deps.Stop:
				w.stop("stop")
			case <-w.ctx.Done():
			}
		}()
	}
	defer cancel()

	mode := "socket"
	switch {
	case w.rc.sink != "":
		mode = "sink"
	case w.rc.host != "":
		mode = "queue"
	}
	w.log.Info("watcher starting",
		slog.Int("claude_pid", w.rc.env.ClaudePID),
		slog.Int("host_pid", w.hostPID),
		slog.String("session_id", w.sessionID),
		slog.String("profile", w.rc.env.Profile),
		slog.String("inbound", w.state.snapshot().inbound),
		slog.String("mode", mode),
		slog.Int("pid", os.Getpid()),
	)

	if info, err := w.deps.Lookup(w.hostPID); err == nil {
		w.claudeStart = info.StartToken
		if w.grokReceiver != nil && w.grokReceiver.Grok != nil {
			w.claudeStart = w.grokReceiver.Grok.ProcessStart
		}
	}
	w.armIdleClose()

	proceed, code := w.acquire()
	if !proceed {
		return code
	}
	defer w.release()
	defer w.delivery().retire(w)
	w.ensureSinkDir()

	w.injector = newInjector(w)
	ictx, icancel := context.WithCancel(base)
	defer icancel()
	w.goWriter("injector", func() {
		if w.record {
			w.lookAtRecord()
			w.goWriter("record", func() { w.recordLoop(ictx) })
		}
		w.injector.loop(ictx)
	})
	// The sync goroutine (sync.go) runs beside the injector when the map
	// froze a sync configuration. It writes under the state directory —
	// its adapter's log, and the engine's own state there — so it is a
	// writer the join below waits for; its context ends only after the
	// session's exit path has run, so its `detach` follows the close.
	scancel := func() {}
	if w.sync.enabled() {
		var sctx context.Context
		sctx, scancel = context.WithCancel(base)
		w.goWriter("sync", func() { w.runSync(sctx) })
	}
	defer scancel()
	// The state goroutine (state.go, card 162) prunes the state folder the
	// map names; it writes in the checkout, not the state directory, and
	// is joined like the rest so nothing of it outlives the exit line.
	stcancel := func() {}
	if w.stateFolder != "" {
		var stctx context.Context
		stctx, stcancel = context.WithCancel(base)
		w.goWriter("state", func() { w.runState(stctx) })
	}
	defer stcancel()
	// The board goroutine (board.go, work item 584) writes the board's
	// folder and what is kept beside the exchange's lock; the lock is given
	// up as it returns, before the exit line.
	bcancel := func() {}
	if w.board != nil {
		var bctx context.Context
		bctx, bcancel = context.WithCancel(base)
		w.goWriter("board", func() { w.board.loop(bctx) })
	}
	defer bcancel()
	// The sound player and the notifier run under their own context so
	// the exit can end one in progress and wait for it (bounded by the
	// seam's SIGTERM-then-SIGKILL) before the pidfile is released.
	pctx, pcancel := context.WithCancel(base)
	w.sound.bind(pctx)
	w.banner.bind(pctx)
	defer pcancel()

	code = w.supervise()
	w.clearStatus()
	icancel()
	scancel()
	stcancel()
	bcancel()
	pcancel()
	w.sound.join()
	w.banner.join()
	notify.Close() // Windows: the notification-area icon, if one was added
	// Nothing may still be writing under the state directory when Run
	// returns: the join comes before the exit line and before the deferred
	// pidfile release (P14-6, writers.go).
	w.joinWriters()
	attrs := append([]slog.Attr{slog.Int("exit", code), slog.String("reason", w.reasonOfStop())}, w.stateForLog()...)
	w.log.LogAttrs(base, slog.LevelInfo, "watcher exiting", attrs...)
	return code
}

// stop records why the watcher is ending and cancels its context; the
// first reason wins.
func (w *watcher) stop(reason string) {
	w.state.mu.Lock()
	if w.stopReason == "" {
		w.stopReason = reason
	}
	w.state.mu.Unlock()
	w.cancel()
}

// stopping reports whether the watcher's context has ended.
func (w *watcher) stopping() bool {
	select {
	case <-w.ctx.Done():
		return true
	default:
		return false
	}
}

// reasonOfStop is the recorded stop reason, "signal" when the context
// ended without one (a signal cancels the context directly).
func (w *watcher) reasonOfStop() string {
	w.state.mu.Lock()
	defer w.state.mu.Unlock()
	if w.stopReason == "" && w.ctx.Err() != nil {
		w.stopReason = "signal"
	}
	return w.stopReason
}

// applyRelease is the hold policy's release path (3.6, P5-9), run on the
// liveness tick and once when the watch child is ready: read the release
// file `brigade inbox release` wrote, stamp and persist the released ids
// in the pending file, and only THEN delete the release file by content
// (inbound.ConsumeRelease) — a batch written meanwhile leaves different
// bytes and is applied on the next tick; a crash between the two steps
// re-applies the same stamps, which is idempotent. A file naming another
// session, or one the strict reader refuses, is left in place and logged
// once. Whatever is stamped and deliverable is then queued and the
// injector woken, so a released message whose envelope arrived after the
// stamp (a restart's redelivery) goes out within one tick.
func (w *watcher) applyRelease() {
	rel, raw, err := inbound.ReadRelease(w.releasePath)
	switch {
	case errors.Is(err, fs.ErrNotExist):
		w.lastReleaseIssue = ""
	case err != nil:
		w.releaseIssue("release file refused; left in place", err)
	case rel.SessionID != w.sessionID:
		w.releaseIssue("release file names another session; left in place", inbound.ErrReleaseForeignSession)
	default:
		w.lastReleaseIssue = ""
		gone := w.pipeline.Forget(rel.GoneIDs)
		res := w.pipeline.Release(rel.MessageIDs)
		w.log.Info("release file applied", slog.Int("gone", gone),
			slog.Int("ids", len(rel.MessageIDs)), slog.Int("stamped", len(res.Stamped)),
			slog.Int("queued", len(res.Queued)), slog.Int("waiting", res.Waiting), slog.Int("unknown", len(res.Unknown)))
		if removed, cerr := inbound.ConsumeRelease(w.releasePath, raw); cerr != nil {
			w.log.Warn("release file not removed", adlog.Err(cerr))
		} else if !removed {
			w.log.Info("release file was rewritten while it was applied; the next tick applies the rest")
		}
		if len(res.Queued) > 0 {
			w.injector.kickNow()
		}
	}
	if res := w.pipeline.Release(nil); len(res.Queued) > 0 {
		w.log.Info("released messages queued", slog.Int("queued", len(res.Queued)), slog.Int("waiting", res.Waiting))
		w.injector.kickNow()
	}
}

// releaseIssue logs why the release file was left in place, once per
// distinct reason rather than on every tick.
func (w *watcher) releaseIssue(msg string, err error) {
	key := msg + ": " + err.Error()
	if w.lastReleaseIssue == key {
		return
	}
	w.lastReleaseIssue = key
	w.log.Warn(msg, adlog.Err(err))
}

// setStatus writes down the watcher's connection state for `brigade
// whoami` (watchstate, card 34): a state word and the time it began. Best
// effort, logged: nothing the watcher does depends on the file.
func (w *watcher) setStatus(state string, since time.Time) {
	path := watchstate.Path(w.rc.env.StateDir, w.rc.env.ClaudePID)
	if err := watchstate.Write(path, os.Getpid(), state, since); err != nil {
		w.log.Warn("watch state not written", adlog.Err(err))
	}
}

// clearStatus removes the state file on the way out, when it is this
// watcher's own.
func (w *watcher) clearStatus() {
	if err := watchstate.Remove(watchstate.Path(w.rc.env.StateDir, w.rc.env.ClaudePID), os.Getpid()); err != nil {
		w.log.Warn("watch state not removed", adlog.Err(err))
	}
}

// writeNotice records line as the topic's notice in
// ${stateDir}/state/<pid>.notice (3.2: the next prompt hook prints the
// file's lines once). Best effort, logged.
//
// The file holds one line per topic (notice, card 34). A topic's newer line
// replaces its older one: the two lines of the slow schedule are about one
// fact, whether the session receives, and the later is the true one. A
// line of another topic — a sync summary — stays beside it, where it used
// to replace it.
func (w *watcher) writeNotice(topic, line string) {
	path := notice.Path(w.rc.env.StateDir, w.rc.env.ClaudePID)
	if err := notice.Put(path, topic, line, w.deps.Clock()); err != nil {
		w.log.Warn("notice not written", adlog.Err(err))
		return
	}
	w.log.Info("notice written", slog.String("topic", topic), slog.String("notice", line))
}
