package commands

import (
	"context"
	"fmt"
	"io"
	"log/slog"
	"os"
	"os/signal"
	"path/filepath"
	"strconv"
	"strings"
	"syscall"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit"
	adapterlog "github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/inbound"
	"github.com/appshapes/brigade/internal/harness/notify"
	"github.com/appshapes/brigade/internal/harness/pidfile"
	"github.com/appshapes/brigade/internal/limits"
	"github.com/appshapes/brigade/internal/procutil"
	"github.com/appshapes/brigade/internal/protocol"
)

// `brigade inbox wake` (work item 533) is the Antigravity CLI idle waker.
// Antigravity hooks do not receive ANTIGRAVITY_LS_ADDRESS or
// ANTIGRAVITY_CSRF_TOKEN, so a hook-spawned watcher cannot wake an idle agy
// session (work item 531). Instead, the agent starts `brigade inbox wake`
// once as a background daemon outside the command sandbox. It holds a
// per-session lock (a second waker of the same agy process exits 0 and does
// nothing), watches the session's inbox sink against the PreInvocation drain cursor,
// and for each new unread arrival invokes `agy agentapi send-message` with a
// short fixed notice and no message text on argv. The woken turn's
// PreInvocation hook delivers the actual `<brigade-message>` frame as a user
// step. The waker ends with its agy process, and until then stands aside
// while the session is not its own to wake (inCharge).
const (
	// WakePoll is how often the waker checks the inbox sink for unread lines.
	WakePoll = 250 * time.Millisecond
	// WakeSettle is the brief coalesce window after a new unread record lands
	// so bursts trigger one wake and mid-turn arrivals already drained by
	// PreInvocation or Stop trigger none.
	WakeSettle = 350 * time.Millisecond
	// WakeLiveness is how often the waker checks its agy process, the
	// session's map and the antigravity_wake option.
	WakeLiveness = 2 * time.Second

	wakeProbeTimeout = 10 * limits.Times * time.Second
	wakeCallTimeout  = 15 * limits.Times * time.Second
	wakeRetryInitial = 2 * time.Second
	wakeRetryMax     = 30 * time.Second
	// wakeTurnMaxAge bounds how long a turn-active marker suppresses waking
	// if a turn ends abruptly without firing Stop.
	wakeTurnMaxAge = 10 * time.Minute

	// WakeTitle is the fixed `--title` passed to `agy agentapi send-message`.
	WakeTitle = "Brigade"
	// WakeNotice is the fixed notice passed to `agy agentapi send-message`.
	// Worded as a factual notice (not an instruction), with no teammate text,
	// no sender name and no message id: the woken turn's PreInvocation hook
	// injects the actual `<brigade-message>` frame as a user step.
	WakeNotice = "Brigade: a team message arrived. It follows as a message your user did not type, if not already delivered."

	// WakeAlreadyRunningLine is printed when another waker already holds the
	// session lock; the second waker exits 0 and does nothing.
	WakeAlreadyRunningLine = "Brigade: waker already running for this session."
	// WakeStartedLine is printed once the startup probe succeeds and the
	// waker is watching the session's sink; nobody has to read it.
	WakeStartedLine = "Brigade: waker listening for team messages."
	// WakeEndedLine is printed when the waker stops because its agy process
	// ended.
	WakeEndedLine = "Brigade: this session ended; the waker stops."

	envAgyLSAddress   = "ANTIGRAVITY_LS_ADDRESS"
	envAgyCSRFToken   = "ANTIGRAVITY_CSRF_TOKEN" //nolint:gosec // G101: env var name, not a secret
	envAgyAgentAPIExe = "ANTIGRAVITY_AGENTAPI_EXE"
	agyProgram        = "agy"
)

// wakeEnvVars are the Antigravity runtime variables forwarded to `agy
// agentapi` beside adapterkit.ChildEnv's base allowlist. Never BRIGADE_*.
var wakeEnvVars = []string{
	envAgyLSAddress,
	envAgyCSRFToken,
	config.AntigravitySessionIDVar,
	"ANTIGRAVITY_TRAJECTORY_ID",
	"ANTIGRAVITY_APP_DATA_DIR",
	envAgyAgentAPIExe,
	"ANTIGRAVITY_LS_VERSION",
	"ANTIGRAVITY_PROJECT_ID",
	"ANTIGRAVITY_AGENT",
	"ANTIGRAVITY_SOURCE_METADATA",
	"ANTIGRAVITY_ROOT_CONVERSATION_ID",
}

// inboxWake implements `brigade inbox wake`.
func inboxWake(inv Invocation, args []string) error {
	if len(args) > 0 {
		return usage("inbox wake takes no arguments: brigade inbox wake")
	}
	if !config.InSession(inv.Environ) {
		return notInSession("inbox wake")
	}
	if config.HostOf(inv.Environ).Delivery() != config.DeliverNextCall {
		return usage("inbox wake is only for Antigravity CLI sessions")
	}
	if on, why := antigravityWakeEnabled(inv.Environ); !on {
		return &protocol.Error{
			Code:    protocol.CodeConfig,
			Message: why,
			Details: map[string]string{"reason": "waker_disabled"},
		}
	}
	stateDir, err := config.BrigadeStateDir(inv.Environ)
	if err != nil {
		return err
	}
	m, err := config.Session(inv.Environ, stateDir)
	if err != nil {
		return err
	}
	if config.Host(m.Harness).Delivery() != config.DeliverNextCall {
		return usage("inbox wake is only for Antigravity CLI sessions")
	}
	convID := adapterkit.Getenv(inv.Environ, config.AntigravitySessionIDVar)
	if convID == "" || convID != m.ClaudeSessionID {
		return &protocol.Error{
			Code:    protocol.CodeConfig,
			Message: "the environment conversation id does not match this registered Antigravity CLI session",
			Details: map[string]string{"reason": config.ReasonInvalidNativeID},
		}
	}
	lsAddr := adapterkit.Getenv(inv.Environ, envAgyLSAddress)
	csrfToken := adapterkit.Getenv(inv.Environ, envAgyCSRFToken)
	if lsAddr == "" || csrfToken == "" {
		return &protocol.Error{
			Code:    protocol.CodeConfig,
			Message: "ANTIGRAVITY_LS_ADDRESS and ANTIGRAVITY_CSRF_TOKEN are required; start `brigade inbox wake` from the agent outside the command sandbox",
			Details: map[string]string{"reason": "waker_env_missing"},
		}
	}
	exe, err := resolveAgyExecutable(inv.Environ, inv.Deps.WakeRun != nil)
	if err != nil {
		return err
	}

	logger := wakeLogger(inv, csrfToken)
	lookup := inv.Deps.Lookup
	if lookup == nil {
		lookup = procutil.Lookup
	}
	hostPID := m.LivenessPID()
	hostInfo, err := lookup(hostPID)
	if err == nil && (!hostInfo.Exists || hostInfo.Zombie || hostInfo.Foreign) {
		return writeLines(inv.Out, WakeEndedLine)
	}
	hostStart := hostInfo.StartToken
	// The address and the token in the environment are those of the agy
	// process that started this command. When the conversation was resumed in
	// another one since, the map names that one: a waker here would wake the
	// wrong process and keep the other's waker out.
	if !descendsFrom(inv.Deps, lookup, hostPID) {
		return &protocol.Error{
			Code:    protocol.CodeConfig,
			Message: "this conversation is now open in another agy process; start `brigade inbox wake` here again after your user's next prompt here",
			Details: map[string]string{"reason": "waker_other_process"},
		}
	}

	sinkDir := inbound.SinkDir(stateDir, m.BrigadeSessionID)
	if err := adapterkit.MkdirPrivate(sinkDir); err != nil {
		return &protocol.Error{
			Code:    protocol.CodeConfig,
			Message: "the inbox directory could not be created",
			Details: map[string]string{"reason": "sink_dir_unwritable"},
		}
	}
	lockFile, err := adapterkit.OpenNoFollow(inbound.WakeLockPath(stateDir, m.BrigadeSessionID), os.O_CREATE|os.O_RDWR, 0o600)
	if err != nil {
		return &protocol.Error{
			Code:    protocol.CodeConfig,
			Message: "the waker lock file could not be opened",
			Details: map[string]string{"reason": "waker_lock_unreadable"},
		}
	}
	defer func() { _ = lockFile.Close() }()

	childEnv := wakeChildEnv(inv.Environ)
	runWake := inv.Deps.WakeRun
	if runWake == nil {
		runWake = func(ctx context.Context, argv, env []string) error {
			return adapterkit.RunQuiet(ctx, adapterkit.QuietSpec{Argv: argv, Env: env})
		}
	}

	w := &waker{
		inv:       inv,
		stateDir:  stateDir,
		sessionID: m.BrigadeSessionID,
		convID:    convID,
		hostPID:   hostPID,
		hostStart: hostStart,
		exe:       exe,
		childEnv:  childEnv,
		lookup:    lookup,
		runWake:   runWake,
		logger:    logger,
		lockFile:  lockFile,
		poll:      durOr(inv.Deps.WakePoll, WakePoll),
		settle:    durOr(inv.Deps.WakeSettle, WakeSettle),
		liveness:  durOr(inv.Deps.WakeLiveness, WakeLiveness),
	}
	if !w.inCharge() && readWakeHolder(lockFile) == hostPID {
		return writeLines(inv.Out, WakeAlreadyRunningLine)
	}
	defer w.release()
	if err := w.probe(); err != nil {
		return err
	}
	_ = writeLines(inv.Out, WakeStartedLine)
	return w.loop()
}

type waker struct {
	inv       Invocation
	stateDir  string
	sessionID string
	convID    string
	hostPID   int
	hostStart string
	exe       string
	childEnv  []string
	lookup    pidfile.LookupFunc
	runWake   func(ctx context.Context, argv, env []string) error
	logger    *slog.Logger
	lockFile  *os.File
	held      bool // lockFile is locked by this waker
	poll      time.Duration
	settle    time.Duration
	liveness  time.Duration
}

// probe checks that agy's local API answers before the waker stays, so a
// sandboxed start fails at once and the agent knows to run it outside.
func (w *waker) probe() error {
	ctx, cancel := context.WithTimeout(context.Background(), wakeProbeTimeout)
	defer cancel()
	if err := w.runWake(ctx, []string{w.exe, "agentapi", "get-conversation-metadata", w.convID}, w.childEnv); err != nil {
		w.logger.Warn("waker startup probe failed", adapterlog.Err(err))
		return &protocol.Error{
			Code:    protocol.CodeConfig,
			Message: "cannot reach Antigravity's local API (likely inside the command sandbox); re-run `brigade inbox wake` outside the command sandbox as a background daemon",
			Details: map[string]string{"reason": "waker_unreachable"},
		}
	}
	return nil
}

// inCharge reports whether this waker is the one that wakes the session now,
// and takes or gives back the session's lock to match. It is not while idle
// wake is off, while the session is another agy process's (the conversation
// was resumed there) or gone, and while another waker holds the lock. It then
// stands aside and does not end: agy starts a model turn to report a
// background command that ended, and two processes on one conversation would
// wake each other that way without end (work item 533).
func (w *waker) inCharge() bool {
	on, _ := antigravityWakeEnabled(w.inv.Environ)
	current, err := config.Session(w.inv.Environ, w.stateDir)
	if !on || err != nil || current.BrigadeSessionID != w.sessionID || current.LivenessPID() != w.hostPID {
		w.release()
		return false
	}
	if w.held {
		return true
	}
	if err := adapterkit.TryLockFile(w.lockFile); err != nil {
		if !adapterkit.LockWouldBlock(err) {
			w.logger.Warn("the waker lock could not be taken", adapterlog.Err(err))
		}
		return false
	}
	w.held = true
	// From byte 1: on Windows byte 0 is the locked range, which no other
	// handle can read.
	if _, err := w.lockFile.WriteAt(fmt.Appendf(nil, "%-*d", wakeHolderWidth, w.hostPID), 1); err != nil {
		w.logger.Warn("the waker lock's holder could not be written", adapterlog.Err(err))
	}
	return true
}

func (w *waker) release() {
	if w.held {
		_ = adapterkit.ReleaseFile(w.lockFile)
		w.held = false
	}
}

// wakeHolderWidth is the width of the holder's agy process id in the lock
// file, padded so that a shorter one covers a longer one.
const wakeHolderWidth = 20

// readWakeHolder is the agy process whose waker took the lock last, 0 when
// the file does not say.
func readWakeHolder(f *os.File) int {
	buf := make([]byte, wakeHolderWidth)
	n, _ := f.ReadAt(buf, 1)
	pid, _ := strconv.Atoi(strings.TrimSpace(string(buf[:n])))
	return pid
}

func (w *waker) loop() error {
	base, cancel := context.WithCancel(context.Background())
	defer cancel()
	ctx, stopSig := signal.NotifyContext(base, syscall.SIGTERM, syscall.SIGINT)
	defer stopSig()

	stopCh := w.inv.Deps.WakeStop
	if stopCh == nil {
		var release func()
		stopCh, release = procutil.StopRequests()
		defer release()
	}

	pollTick := time.NewTicker(w.poll)
	defer pollTick.Stop()
	liveTick := time.NewTicker(w.liveness)
	defer liveTick.Stop()

	var (
		lastWoken    string
		pendingSince time.Time
		retryAt      time.Time
		retryDelay   time.Duration
	)

	for {
		select {
		case <-ctx.Done():
			return nil
		case <-stopCh:
			return nil
		case <-liveTick.C:
			if w.hostEnded() {
				_ = writeLines(w.inv.Out, WakeEndedLine)
				return nil
			}
			w.inCharge()
		case <-pollTick.C:
			if !w.held {
				pendingSince = time.Time{}
				continue
			}
			fp := inbound.UnreadFingerprint(w.stateDir, w.sessionID)
			if fp == "" {
				lastWoken = ""
				pendingSince = time.Time{}
				retryAt = time.Time{}
				retryDelay = 0
				continue
			}
			if fp == lastWoken {
				continue
			}
			now := w.inv.Deps.now()
			if inbound.TurnActive(w.stateDir, w.sessionID, now, wakeTurnMaxAge) {
				// A turn is already open: PreInvocation or Stop delivers
				// mid-turn arrivals natively without a redundant wake.
				pendingSince = time.Time{}
				continue
			}
			if pendingSince.IsZero() {
				pendingSince = now
				if w.settle > 0 {
					continue
				}
			}
			if w.settle > 0 && now.Sub(pendingSince) < w.settle {
				continue
			}
			if !retryAt.IsZero() && now.Before(retryAt) {
				continue
			}
			if !w.inCharge() {
				continue
			}
			if inbound.TurnActive(w.stateDir, w.sessionID, w.inv.Deps.now(), wakeTurnMaxAge) {
				pendingSince = time.Time{}
				continue
			}
			// Re-read after the settle window so a burst of records coalesces
			// into one wake and a turn that already drained them wakes nothing.
			fp = inbound.UnreadFingerprint(w.stateDir, w.sessionID)
			if fp == "" || fp == lastWoken {
				if fp == "" {
					lastWoken = ""
				}
				pendingSince = time.Time{}
				continue
			}
			cctx, ccancel := context.WithTimeout(ctx, wakeCallTimeout)
			err := w.runWake(cctx, []string{w.exe, "agentapi", "send-message", "--title", WakeTitle, w.convID, WakeNotice}, w.childEnv)
			ccancel()
			if err != nil {
				if ctx.Err() != nil {
					return nil
				}
				w.logger.Warn("waker send-message failed; will retry", adapterlog.Err(err))
				retryDelay = nextWakeBackoff(retryDelay)
				retryAt = w.inv.Deps.now().Add(retryDelay)
				continue
			}
			w.logger.Info("waker woke idle Antigravity session", slog.String("session_id", w.sessionID))
			lastWoken = fp
			pendingSince = time.Time{}
			retryAt = time.Time{}
			retryDelay = 0
		}
	}
}

// hostEnded reports whether the agy process that this waker belongs to is
// gone.
func (w *waker) hostEnded() bool {
	info, err := w.lookup(w.hostPID)
	if err != nil {
		w.logger.Warn("waker host pid lookup failed", adapterlog.Err(err))
		return false
	}
	return !info.Exists || info.Zombie || info.Foreign ||
		(w.hostStart != "" && info.StartToken != "" && info.StartToken != w.hostStart)
}

// antigravityWakeEnabled reports whether the member's antigravity_wake
// option in antigravity-options.json allows the idle waker to run (work item
// 533). Missing file, absent key, or "on" → (true, ""); "off", any invalid
// JSON value (including null/array/object), invalid JSON, oversized file, or
// an unreadable existing file fails closed to false with a fixed message that
// never echoes the file's content.
func antigravityWakeEnabled(environ []string) (bool, string) {
	on, warn := config.AntigravityWakeEnabled(environ, os.ReadFile)
	if on {
		return true, ""
	}
	if warn != "" {
		return false, strings.TrimPrefix(warn, "Brigade: ")
	}
	return false, `idle wake is off (antigravity_wake is "off" in ` + config.AntigravityOptionsFile + `)`
}

func resolveAgyExecutable(environ []string, injected bool) (string, error) {
	if p := adapterkit.Getenv(environ, envAgyAgentAPIExe); p != "" && filepath.IsAbs(p) {
		if injected {
			return p, nil
		}
		if info, err := os.Stat(p); err == nil && info.Mode().IsRegular() && adapterkit.IsExecutable(info) {
			return p, nil
		}
	}
	if injected {
		return agyProgram, nil
	}
	if p, ok := notify.LookPath(adapterkit.Getenv(environ, "PATH"), agyProgram); ok {
		return p, nil
	}
	return "", &protocol.Error{
		Code:    protocol.CodeConfig,
		Message: "no executable `agy` found in ANTIGRAVITY_AGENTAPI_EXE or PATH",
		Details: map[string]string{"reason": "agy_not_found"},
	}
}

func wakeChildEnv(environ []string) []string {
	var extra []string
	for _, name := range wakeEnvVars {
		if v := adapterkit.Getenv(environ, name); v != "" {
			extra = append(extra, name+"="+v)
		}
	}
	return adapterkit.ChildEnv(environ, extra...)
}

func wakeLogger(inv Invocation, csrfToken string) *slog.Logger {
	level := slog.LevelWarn
	if inv.LogLevel != "" {
		if parsed, err := adapterlog.ParseLevel(inv.LogLevel); err == nil {
			level = parsed
		}
	}
	w := inv.Err
	if w == nil {
		w = io.Discard
	}
	return adapterlog.New(w, level, adapterlog.NewRedactor(csrfToken)).With(slog.String("comp", "waker"))
}

func durOr(d, fallback time.Duration) time.Duration {
	if d > 0 {
		return d
	}
	return fallback
}

func nextWakeBackoff(cur time.Duration) time.Duration {
	if cur <= 0 {
		return wakeRetryInitial
	}
	next := cur * 2
	if next > wakeRetryMax {
		return wakeRetryMax
	}
	return next
}
