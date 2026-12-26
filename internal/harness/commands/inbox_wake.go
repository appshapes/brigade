package commands

import (
	"context"
	"io"
	"log/slog"
	"os"
	"os/signal"
	"path/filepath"
	"strings"
	"syscall"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit"
	adapterlog "github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/buildinfo"
	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/inbound"
	"github.com/appshapes/brigade/internal/harness/notify"
	"github.com/appshapes/brigade/internal/harness/pidfile"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/procutil"
	"github.com/appshapes/brigade/internal/protocol"
)

// `brigade inbox wake` (work item 533) is the Antigravity CLI idle waker.
// Antigravity hooks do not receive ANTIGRAVITY_LS_ADDRESS or
// ANTIGRAVITY_CSRF_TOKEN, so a hook-spawned watcher cannot wake an idle agy
// session (work item 531). Instead, the agent starts `brigade inbox wake`
// once as a background daemon outside the command sandbox. It holds a
// per-session lock (a second waker exits 0 immediately and does nothing),
// watches the session's inbox sink against the PreInvocation drain cursor,
// and for each new unread arrival invokes `agy agentapi send-message` with a
// short fixed notice and no message text on argv. The woken turn's
// PreInvocation hook delivers the actual `<brigade-message>` frame as a user
// step. The waker exits cleanly when the agy host process or session ends.
const (
	// WakePoll is how often the waker checks the inbox sink for unread lines.
	WakePoll = 250 * time.Millisecond
	// WakeSettle is the brief coalesce window after a new unread record lands
	// so bursts trigger one wake and mid-turn arrivals already drained by
	// PreInvocation or Stop trigger none.
	WakeSettle = 350 * time.Millisecond
	// WakeLiveness is how often the waker verifies the agy host process and
	// session map are still alive.
	WakeLiveness = 2 * time.Second

	wakeProbeTimeout = 10 * time.Second
	wakeCallTimeout  = 15 * time.Second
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
	// waker is watching the session's sink.
	WakeStartedLine = "Brigade: waker listening for team messages."
	// WakeEndedLine is printed when the waker stops because the session ended.
	WakeEndedLine = "Brigade: this session ended; the waker stops."
	// WakeDisabledLine is printed when a running waker stops because the
	// member's antigravity_wake option is off or invalid (work item 533).
	WakeDisabledLine = "Brigade: idle wake is off (antigravity_wake); the waker stops."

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
	if err := adapterkit.TryLockFile(lockFile); err != nil {
		if adapterkit.LockWouldBlock(err) {
			return writeLines(inv.Out, WakeAlreadyRunningLine)
		}
		return &protocol.Error{
			Code:    protocol.CodeConfig,
			Message: "the waker lock could not be acquired",
			Details: map[string]string{"reason": "waker_lock_failed"},
		}
	}

	childEnv := wakeChildEnv(inv.Environ)
	runWake := inv.Deps.WakeRun
	if runWake == nil {
		runWake = func(ctx context.Context, argv, env []string) error {
			return adapterkit.RunQuiet(ctx, adapterkit.QuietSpec{Argv: argv, Env: env})
		}
	}

	// Probe reachability before staying resident so a sandboxed invocation
	// fails immediately and the agent knows to re-run outside the sandbox.
	pctx, pcancel := context.WithTimeout(context.Background(), wakeProbeTimeout)
	probeErr := runWake(pctx, []string{exe, "agentapi", "get-conversation-metadata", convID}, childEnv)
	pcancel()
	if probeErr != nil {
		logger.Warn("waker startup probe failed", adapterlog.Err(probeErr))
		return &protocol.Error{
			Code:    protocol.CodeConfig,
			Message: "cannot reach Antigravity's local API (likely inside the command sandbox); re-run `brigade inbox wake` outside the command sandbox as a background daemon",
			Details: map[string]string{"reason": "waker_unreachable"},
		}
	}

	pidPath := inbound.WakePidPath(stateDir, m.BrigadeSessionID)
	pidEntry, hasPid := writeWakePidfile(pidPath, m.BrigadeSessionID, lookup, logger)
	if hasPid {
		defer func() {
			if _, rerr := pidfile.Remove(pidPath, pidEntry); rerr != nil {
				logger.Debug("waker pidfile not removed", adapterlog.Err(rerr))
			}
		}()
	}

	if err := writeLines(inv.Out, WakeStartedLine); err != nil {
		return nil
	}

	w := &waker{
		inv:       inv,
		stateDir:  stateDir,
		sessionID: m.BrigadeSessionID,
		binding:   m,
		convID:    convID,
		hostPID:   hostPID,
		hostStart: hostStart,
		exe:       exe,
		childEnv:  childEnv,
		lookup:    lookup,
		runWake:   runWake,
		logger:    logger,
		poll:      durOr(inv.Deps.WakePoll, WakePoll),
		settle:    durOr(inv.Deps.WakeSettle, WakeSettle),
		liveness:  durOr(inv.Deps.WakeLiveness, WakeLiveness),
	}
	return w.loop()
}

type waker struct {
	inv       Invocation
	stateDir  string
	sessionID string
	binding   *sessionmap.ByPID
	convID    string
	hostPID   int
	hostStart string
	exe       string
	childEnv  []string
	lookup    pidfile.LookupFunc
	runWake   func(ctx context.Context, argv, env []string) error
	logger    *slog.Logger
	poll      time.Duration
	settle    time.Duration
	liveness  time.Duration
}

func (w *waker) loop() error {
	base, cancel := context.WithCancel(context.Background())
	defer cancel()
	ctx, stopSig := signal.NotifyContext(base, syscall.SIGTERM, syscall.SIGINT)
	defer stopSig()

	stopCh := w.inv.Deps.WakeStop
	if stopCh == nil {
		stopCh, _ = procutil.StopRequests()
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
			if line := w.stopReason(); line != "" {
				_ = writeLines(w.inv.Out, line)
				return nil
			}
		case <-pollTick.C:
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
			if line := w.stopReason(); line != "" {
				_ = writeLines(w.inv.Out, line)
				return nil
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

// stopReason returns the line to print when the waker must stop — because
// antigravity_wake was switched off (or set to an invalid value), the agy
// host process exited, or the session's by-pid map no longer names this
// session and host process — or "" while the waker may keep running.
func (w *waker) stopReason() string {
	if on, _ := antigravityWakeEnabled(w.inv.Environ); !on {
		return WakeDisabledLine
	}
	info, err := w.lookup(w.hostPID)
	switch {
	case err != nil:
		w.logger.Warn("waker host pid lookup failed", adapterlog.Err(err))
	case !info.Exists, info.Zombie, info.Foreign:
		return WakeEndedLine
	case w.hostStart != "" && info.StartToken != "" && info.StartToken != w.hostStart:
		return WakeEndedLine
	}
	current, err := config.Session(w.inv.Environ, w.stateDir)
	if err != nil {
		return WakeEndedLine
	}
	if current.BrigadeSessionID != w.sessionID || current.LivenessPID() != w.hostPID {
		return WakeEndedLine
	}
	return ""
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

func writeWakePidfile(path, sessionID string, lookup pidfile.LookupFunc, logger *slog.Logger) (pidfile.Entry, bool) {
	selfPID := os.Getpid()
	info, err := lookup(selfPID)
	if err != nil || info.StartToken == "" {
		return pidfile.Entry{}, false
	}
	entry := pidfile.Entry{
		PID:              selfPID,
		StartToken:       info.StartToken,
		BrigadeSessionID: sessionID,
		Version:          buildinfo.String(),
	}
	if err := pidfile.Create(path, entry); err != nil {
		v, cerr := pidfile.Check(path, lookup)
		if cerr != nil {
			logger.Debug("waker pidfile unreadable; replacing", adapterlog.Err(cerr))
			_ = os.Remove(path)
			if err := pidfile.Create(path, entry); err != nil {
				logger.Warn("waker pidfile not written", adapterlog.Err(err))
				return pidfile.Entry{}, false
			}
			return entry, true
		}
		if rerr := pidfile.Replace(path, v.Entry, entry); rerr != nil {
			logger.Warn("waker pidfile not replaced", adapterlog.Err(rerr))
			return pidfile.Entry{}, false
		}
	}
	return entry, true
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
