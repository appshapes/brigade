package hook

import (
	"context"
	"errors"
	"io/fs"
	"log/slog"
	"path/filepath"
	"strings"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/buildinfo"
	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/doing"
	"github.com/appshapes/brigade/internal/harness/frame"
	"github.com/appshapes/brigade/internal/harness/inbound"
	"github.com/appshapes/brigade/internal/harness/notice"
	"github.com/appshapes/brigade/internal/harness/pidfile"
	"github.com/appshapes/brigade/internal/harness/policy"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/protocol"
)

// prompt is `brigade hook prompt` (6.3): refresh permission_mode and the
// transcript path in the map, decide the inbound policy again with the
// mode this prompt carries and the settings as they are now (card 50),
// follow the session's team when it moved to another backend (move.go,
// work item 327), keep the watcher alive — replaced when the policy
// changed, so it runs under the new one — print the watcher's notice once,
// remind the model of
// its doing line where Brigade may (card 25, plan 5.4), run the opt-in
// poll through the shared inbound pipeline, and print the held notice
// while anything is held under the `hold` policy (P5-9). It prints nothing
// on the common path and exits 0 whatever happens (exit 2 would erase the
// user's prompt).
func (r *run) prompt() int {
	in, err := r.readInput()
	if err != nil {
		r.log.Warn("prompt: bad stdin", log.Err(err))
		return 0
	}
	f, err := r.facts()
	if err != nil {
		r.log.Warn("prompt: session facts", log.Err(err))
		return 0
	}
	ctx, cancel := r.hookContext(r.deps.PromptBudget)
	defer cancel()
	// The notice of a move goes as this hook's last act, after everything
	// it says is out (the deferred document of a rename included): a hook
	// that is stopped before here leaves it for the next prompt (sayMoved).
	defer func() {
		if r.movedSaid {
			r.dropMovedNotice(f)
		}
	}()

	store := sessionmap.Store{StateDir: f.stateDir}
	m, err := store.ReadByPID(f.pid)
	// Serialize only the missing-map retry with early registration. A
	// prompt with a map must still repair an interrupted team move.
	if f.host.Dialect() == config.DialectThread && errors.Is(err, fs.ErrNotExist) {
		release, ok := r.registrationGate(ctx, f, in, codexEnd(f), codexPromptGate)
		if !ok {
			return 0
		}
		defer release()
		m, err = store.ReadByPID(f.pid)
	}
	if errors.Is(err, fs.ErrNotExist) {
		// SessionStart failed (or the plugin was enabled mid-session):
		// the "retrying at your next prompt" of the context line.
		r.retryConnect(ctx, f, in)
		return 0
	}
	if err != nil {
		r.log.Warn("prompt: the session map cannot be trusted; nothing done", log.Err(err))
		return 0
	}
	if f.host.BindsReceiver() && !r.grokMatches(m, in) {
		return 0
	}
	// A pending name (card 174) is taken before anything prints: the title
	// travels in the hook's one JSON document, and every line this prompt
	// says then rides inside it as additionalContext.
	applied := r.takeRename(f, in)
	if applied != "" {
		r.collecting = true
		defer r.emitPromptJSON(applied)
	}
	changed := false
	hostChanged := false
	if f.hostProcessPID > 0 && f.hostProcessPID != m.HostProcessPID {
		// Work item 559: Antigravity CLI and Codex CLI key each session by
		// conversation or thread and keep the host OS process in
		// host_process_pid for watcher liveness. When a conversation is
		// resumed in a new host process without SessionStart re-firing,
		// refresh host_process_pid before ensureWatcher so the watcher
		// monitors the live process instead of closing the session on the
		// dead prior pid.
		r.log.Info("prompt: host process pid updated", slog.Int("from", m.HostProcessPID), slog.Int("to", f.hostProcessPID))
		m.HostProcessPID = f.hostProcessPID
		changed = true
		hostChanged = true
	}
	if name := r.currentName(f, in, applied); name != "" && name != m.SessionName {
		// Card 164: the map follows a rename, so every map reader —
		// `whoami` first — names the session as the roster does.
		r.log.Info("prompt: session name updated", slog.String("session_name", name))
		m.SessionName = name
		changed = true
	}
	if in.PermissionMode != "" && in.PermissionMode != m.PermissionMode {
		m.PermissionMode = in.PermissionMode
		changed = true
	}
	if p := transcriptPath(in); p != "" && p != m.TranscriptPath {
		m.TranscriptPath = p
		changed = true
	}
	decidedBefore := m.InboundDecided
	policyChanged := r.redecide(f, in, m)
	if policyChanged || m.InboundDecided != decidedBefore {
		changed = true
	}
	if changed {
		m.UpdatedAt = r.deps.Now()
		if werr := store.WriteByPID(m); werr != nil {
			r.log.Warn("prompt: session map not updated", log.Err(werr))
			// The watcher reads host_process_pid from disk; respawning
			// without persisting the new pid would monitor the old one.
			hostChanged = false
		}
	}
	replaceReason := ""
	switch {
	case hostChanged && policyChanged:
		replaceReason = "host process and inbound policy changed"
	case hostChanged:
		replaceReason = "host process changed"
	case policyChanged:
		replaceReason = "inbound policy changed"
	}
	// A move this session's hook made and was stopped before saying: this
	// prompt says it.
	r.sayMoved(ctx, f, in, m)
	// The team's move (move.go, work item 327): a session whose team file
	// names another backend for its team starts the follow, or, once the
	// checkout followed, is registered anew where the team is. A session
	// that moved has a new map and a watcher of its own; any other keeps
	// the watcher it has.
	var spawned bool
	if moved := r.moveSession(ctx, f, in, m); moved != nil {
		m, spawned = moved, true
	} else {
		spawned = r.ensureWatcher(ctx, f, m, replaceReason)
	}
	r.printNotice(f)
	r.endedUnread(f, m)
	// Before the poll, not last: the poll can take receiveTimeout of the
	// budget, and the line must not land after untrusted poll frames.
	r.doingNudge(ctx, f, in, m)
	// A map from before the doing mode existed is resolved once, here, for
	// the NEXT prompt (this one printed nothing, as every prompt of an
	// unresolved map does) — never on the prompt that also respawned the
	// watcher, which has already spent the stop wait and the pidfile wait
	// of this budget.
	if m.DoingMode == "" && !spawned {
		r.resolveDoingMode(ctx, f, in, store, m)
	}
	r.poll(ctx, f, m)
	r.heldNotice(f, m)
	// The state entry's prompt stamp and commits (card 162), last: its
	// one possible process, a `git log` after a commit, must not take the
	// poll's share of the budget. On a host with no Stop hook the same
	// prompt carries the end-of-turn ask (stop.go, the parity rule).
	e := r.statePrompt(ctx, f, m, r.deps.Now())
	r.promptStateAsk(ctx, f, in, m, e)
	return 0
}

// currentName is the name the map should carry as of this prompt (card
// 164): the name this prompt applies for `brigade rename`, else what the
// host says the session is called now — Grok's summary title, as at
// SessionStart and compact; elsewhere titleOf, the registry's name (where
// Claude Code writes a /rename, which the watcher reads within a tick and
// heartbeats, so the roster showed the new name while the map — what
// `whoami`, `decision`, `report` and `inbox` read — kept the name the
// session started with) else the document's session_title. Every
// candidate is folded as the heartbeat folds, so the map, `whoami` and the
// roster hold one string. "" — the map's name stands — when the host says
// nothing; the prompt never falls back to the directory's name as a
// registration does. A name applied here is written before Claude Code
// has written the registry, because the model may run `brigade whoami` in
// the turn that follows; the registry confirms it at the next prompt — or
// corrects it, should Claude Code not have applied the title.
func (r *run) currentName(f facts, in input, applied string) string {
	if applied != "" {
		return registeredName(applied)
	}
	if title, ok := dialectOf(f.host).title(r, in); ok {
		return title
	}
	return titleOf(r.registryEntry(f), in)
}

// resolveDoingMode is the prompt hook's one-time resolution of a by-pid
// map without `doing_mode` (card 25, plan 5.2): a session that was already
// running when the plugin updated — the card's own motivating session —
// has a map SessionStart wrote before the member existed, and the
// continue path inherits an absent member rather than describing again.
// So one local describe, capped at doingDescribeTimeout, plus the same
// option and rules scan SessionStart runs, and the word is written back
// for the next prompt's doingNudge; from then on the common path pays
// nothing. A failed describe leaves the member absent, and the next
// prompt tries again — with no floor and no attempt count, so an adapter
// that keeps timing out costs up to doingDescribeTimeout on every later
// prompt of the session (accepted: the pre-feature map is a one-release
// transition, and a floor would need a second stamp); until then the verb
// publishes and no line is printed. Nothing read from a settings file is
// sent, stored or logged — the map carries one of five words.
func (r *run) resolveDoingMode(ctx context.Context, f facts, in input, store sessionmap.Store, m *sessionmap.ByPID) {
	opts, err := r.options()
	if err != nil {
		r.log.Warn("prompt: options unreadable; the doing mode stays unresolved", log.Err(err))
		return
	}
	adapter, err := config.AdapterFromArgv(m.AdapterCommand)
	if err != nil {
		r.log.Warn("prompt: the map's adapter command is unusable; the doing mode stays unresolved", log.Err(err))
		return
	}
	dctx, dcancel := context.WithTimeout(ctx, r.callWait(doingDescribeTimeout))
	desc, err := r.client(adapter, m.TeamKey, m.ConfigDir, f.stateDir).Describe(dctx)
	dcancel()
	if err != nil {
		r.log.Debug("prompt: describe failed; the doing mode stays unresolved", log.Err(err))
		return
	}
	rules := policy.VerdictNone
	if !f.pointed() {
		rules = policy.ScanDoingRules(f.claudeConfigDir, doingScanDirs(r.environ, in), r.deps.ReadFile)
	}
	m.DoingMode = doingMode(opts, desc.Capabilities, rules)
	m.UpdatedAt = r.deps.Now()
	if werr := store.WriteByPID(m); werr != nil {
		r.log.Warn("prompt: session map not updated with the doing mode", log.Err(werr))
		return
	}
	r.log.Info("prompt: doing mode resolved", slog.String("doing_mode", m.DoingMode))
}

// doingNudge prints one of the three doing-line reminders, or nothing
// (card 25, plan 5.4). Everything must hold, in this order: the map's mode
// may print at all (quiet or allowed; unasked, off, unsupported and absent
// never do), the session is interactive and the document names a
// conversation (a map without one would pass the next check and stamp
// `<time> ` — which reads as missing, so BLANK on every prompt); the
// map's conversation is the prompt's (a stale map adopted through pid
// reuse must never induce a publish to an old team); the permission mode
// makes the session eligible;
// the stamp's state picks a line; at least doingNudgeMinBudget of the
// budget remains; the line fits; and the NEW stamp was written first — an
// unwritable state directory means no line, never a per-prompt line. On a
// prompt in an ineligible permission mode with a non-zero same-conversation
// stamp, the stamp is zeroed once instead, so a pivot delivered through
// plan mode is served at the next eligible prompt. No settings file is read
// here (the scan is frozen in doing_mode), the prompt is never read, and
// nothing touches the network.
//
// A host that shows the model nothing a prompt hook prints (Grok Build)
// is not told the line here, and no stamp says it was: its Stop hook says
// it, by the same gates and the same stamp (stopDoingReminder, work item
// 442). The zeroing in an ineligible mode is this hook's there as well.
func (r *run) doingNudge(ctx context.Context, f facts, in input, m *sessionmap.ByPID) {
	line, path, now := r.doingReminder(f, in, m)
	if line == "" || f.host.DiscardsPromptOutput() {
		return
	}
	if deadline, ok := ctx.Deadline(); ok && time.Until(deadline) < doingNudgeMinBudget {
		r.log.Debug("prompt: too little budget left for the doing line")
		return
	}
	if !r.fits(line) {
		return
	}
	if !r.writeDoingStamp(path, now, in.SessionID) {
		return
	}
	r.say(line)
}

// doingReminder is the reminder that is due in this conversation now, by
// doingNudge's gates and the stamp's table, named the way this host's
// model can run it, with the stamp's path and the one reading of the clock
// the line was chosen by: the caller writes the stamp at that instant
// before it says the line. "" when none is due. In an ineligible permission
// mode it zeroes a stamp of this conversation, once, and answers "".
func (r *run) doingReminder(f facts, in input, m *sessionmap.ByPID) (line, path string, now time.Time) {
	if !doingModePrints(m.DoingMode) || m.NonInteractive || f.entrypoint == entrypointSDK || in.SessionID == "" {
		return "", "", time.Time{}
	}
	if m.ClaudeSessionID != in.SessionID {
		r.log.Debug("the map names another conversation; no doing line")
		return "", "", time.Time{}
	}
	path = doingStampPath(f.stateDir, f.pid)
	stamp := readDoingStamp(path, in.SessionID)
	// The caller has already refreshed the map's permission_mode from the
	// document, so the map's word is the document's, else the last seen.
	if !doingLineEligible(m.DoingMode, m.PermissionMode) {
		if stamp.ours && !stamp.at.IsZero() {
			r.writeDoingStamp(path, time.Time{}, in.SessionID)
		}
		return "", "", time.Time{}
	}
	now = r.deps.Now()
	line = doingLineFor(stamp, now)
	if line == "" {
		return "", "", time.Time{}
	}
	return r.commandIn(f, line), path, now
}

// doingModePrints reports whether a map's doing_mode admits any reminder
// (plan 5.2): quiet and allowed do; unasked (a rule or an unreadable
// settings file), off, unsupported and an absent member never do.
func doingModePrints(mode string) bool {
	return mode == doing.ModeQuiet || mode == doing.ModeAllowed
}

// doingLineEligible is plan 5.2's line column: bypassPermissions always
// (nothing prompts there anyway); default, acceptEdits and dontAsk only
// under allowed — an allow entry Brigade could read covers the verb, so
// the call neither prompts nor is denied; plan, an empty mode and any
// unknown word never. `auto` is NOT eligible: whether its classifier
// passes the heredoc is still unmeasured (the card-25 acceptance runs of
// 2026-09-20 were all in bypassPermissions), and a line where the call is
// then refused is the one outcome the gate exists to prevent.
func doingLineEligible(mode, permissionMode string) bool {
	switch permissionMode {
	case "bypassPermissions":
		return true
	case "default", "acceptEdits", "dontAsk":
		return mode == doing.ModeAllowed
	}
	return false
}

// A doingStamp is the parsed reminder stamp: ours when it names the
// prompt's conversation (a missing, unreadable or malformed stamp, or one
// carrying another conversation's id, is treated as missing — the id in
// the stamp, not a removal by a background SessionStart, is what makes a
// conversation's first prompt reliable, plan 5.4), and at is when Brigade
// last reminded — zero after a /compact or an ineligible-mode zeroing.
type doingStamp struct {
	ours bool
	at   time.Time
}

// readDoingStamp reads `<RFC3339Nano> <claude_session_id>` under the
// strict private-file rules; every failure is the missing state.
func readDoingStamp(path, sessionID string) doingStamp {
	data, err := adapterkit.ReadStrict(path)
	if err != nil {
		return doingStamp{}
	}
	when, id, ok := strings.Cut(strings.TrimSpace(string(data)), " ")
	if !ok || id != sessionID {
		return doingStamp{}
	}
	at, err := time.Parse(time.RFC3339Nano, when)
	if err != nil {
		return doingStamp{}
	}
	return doingStamp{ours: true, at: at}
}

// doingLineFor is plan 5.4's stamp table: missing or another
// conversation's → BLANK; ours and zeroed → FULL; ours and
// doingNudgeInterval old → SHORT; younger → nothing.
func doingLineFor(stamp doingStamp, now time.Time) string {
	switch {
	case !stamp.ours:
		return doingLineBlank
	case stamp.at.IsZero():
		return doingLineFull
	case now.Sub(stamp.at) >= doingNudgeInterval:
		return doingLineShort
	}
	return ""
}

// writeDoingStamp writes the stamp for conversation sessionID at `at`
// (the zero time zeroes it), the retry stamp's way: MkdirPrivate on the
// state directory, then WriteAtomic. False, with one debug line, when it
// cannot be written — the caller then prints nothing.
func (r *run) writeDoingStamp(path string, at time.Time, sessionID string) bool {
	if err := adapterkit.MkdirPrivate(filepath.Dir(path)); err != nil {
		r.log.Debug("prompt: state directory not created; no doing line", log.Err(err))
		return false
	}
	if err := adapterkit.WriteAtomic(path, []byte(at.Format(time.RFC3339Nano)+" "+sessionID+"\n")); err != nil {
		r.log.Debug("prompt: doing stamp not written; no doing line", log.Err(err))
		return false
	}
	return true
}

// heldNotice prints inbound.HeldNotice for the messages held under the
// hold policy and not yet released (3.8): on EVERY prompt while anything is
// held — unlike the watcher's one-shot notice, which printNotice removes —
// and after the poll, so the count reflects what the poll just released.
// It reads the pending file directly, not through a pipeline: the notice
// needs no policy, no clock and no adapter. A missing file prints nothing;
// a refused or malformed one prints nothing and logs one Warn — a broken
// file is a diagnostic, not something the model needs. The names in the
// line are sender-controlled text and go through the notice's sanitiser.
func (r *run) heldNotice(f facts, m *sessionmap.ByPID) {
	pending, err := inbound.FilePendingStore{
		Path: inbound.PendingPath(f.stateDir, m.BrigadeSessionID), SessionID: m.BrigadeSessionID,
	}.Load()
	if err != nil {
		r.log.Warn("prompt: pending file refused; no held notice", log.Err(err))
		return
	}
	var held []inbound.PendingEntry
	for _, e := range pending.Entries {
		if !e.Released() {
			held = append(held, e)
		}
	}
	if line := inbound.HeldNotice(held); line != "" && r.fits(line) {
		r.say(line)
	}
}

// retryConnect re-runs the registration at most once per
// registerRetryInterval, inside the prompt budget. The stamp is written
// only AFTER the attempt returns (P5-18): Claude Code kills a hook that
// outlives its timeout with SIGTERM, and a stamp written before the
// attempt (E5 §3 measured it on a cold cache: download inside the budget,
// registration killed at 5 s) silenced every prompt for the next minute
// with nothing on screen. A killed attempt now leaves no stamp and the next
// prompt tries again; a RETURNED failure still stamps, so a backend that is
// down is asked once a minute, not once a prompt. One attempt leaves none: a
// prompt that only said that the last follow came back without following
// asked nothing (toldUnvouched), and the next prompt starts the next follow.
func (r *run) retryConnect(ctx context.Context, f facts, in input) {
	stamp := retryStampPath(f.stateDir, f.pid)
	if data, err := adapterkit.ReadStrict(stamp); err == nil {
		if last, perr := time.Parse(time.RFC3339Nano, strings.TrimSpace(string(data))); perr == nil && r.deps.Now().Sub(last) < registerRetryInterval {
			r.log.Debug("prompt: not registered; the last retry was recent")
			return
		}
	}
	r.log.Info("prompt: not registered; retrying the registration")
	r.connect(ctx, f, in, min(r.deps.PidfileWait, promptPidfileWait))
	if _, err := (sessionmap.Store{StateDir: f.stateDir}).ReadByPID(f.pid); err == nil {
		// The session is attached now: what its conversation was told while
		// it was not (that a follow was started for it, move.go) is over.
		r.forgetTold(f)
	}
	if r.toldUnvouched {
		return
	}
	if err := adapterkit.MkdirPrivate(filepath.Join(f.stateDir, "state")); err == nil {
		if werr := adapterkit.WriteAtomic(stamp, []byte(r.deps.Now().Format(time.RFC3339Nano)+"\n")); werr != nil {
			r.log.Debug("prompt: retry stamp not written", log.Err(werr))
		}
	}
}

// redecide runs the SessionStart policy decision again with this prompt's
// permission_mode and the settings files as they are now (card 50), and
// applies the outcome to the map when it differs from the policy the map
// holds: the SessionStart document may have carried no mode, the user may
// have switched modes since, and the user settings file may have gained —
// or lost — the `crossSessionInbound` accept the parity rule asks for,
// which must take effect without a new session. First, as at SessionStart,
// the accept is written into that file when the session bypasses prompts
// and the file has none (ensureInboundSetting, whose line is printed), so
// the scan that follows sees it. A changed policy prints the decision's
// warnings (the refuse side) or one fixed line naming the new policy (the
// accept side, unless the write's own line already said so), and reports
// true so the caller replaces the watcher, which runs under the policy in
// its environment. An unchanged policy prints nothing more: the warnings
// were printed when it was decided. A document without permission_mode
// decides nothing; neither does a hook whose options cannot be read.
//
// The decision is the ceiling (card 126): the map's effective policy is
// the stronger of it and the runtime request `brigade inbound` recorded,
// so a re-decision never lifts a hold or refuse the person asked for in
// this session, and the decided member is rewritten whether or not the
// effective policy moved (the caller writes the map when it did).
func (r *run) redecide(f facts, in input, m *sessionmap.ByPID) bool {
	if in.PermissionMode == "" {
		return false
	}
	opts, err := r.options()
	if err != nil {
		r.log.Warn("prompt: options unreadable; inbound policy not decided again", log.Err(err))
		return false
	}
	ensureLine := ""
	scan := pointedScan
	if !f.pointed() {
		ensureLine = r.ensureInboundSetting(f, opts, in.PermissionMode)
		scan = policy.ScanNative(f.claudeConfigDir, in.Cwd, r.deps.ReadFile)
	}
	if ensureLine != "" && r.fits(ensureLine) {
		r.say(ensureLine)
	}
	dec := policy.Decide(policy.Inputs{
		Option:         opts.TeamInbound,
		OptionWarning:  opts.TeamInboundWarning,
		Native:         scan,
		PermissionMode: in.PermissionMode,
		NonInteractive: m.NonInteractive,
		Entrypoint:     f.entrypoint,
	})
	m.InboundDecided = dec.Policy.String()
	next := policy.Tighten(dec.Policy, m.InboundRequest).String()
	if next == m.Inbound {
		return false
	}
	r.log.Info("prompt: inbound policy changed", slog.String("from", m.Inbound), slog.String("to", next))
	m.Inbound = next
	switch {
	case dec.Policy == policy.Refuse:
		for _, w := range dec.Warnings {
			if r.fits(w) {
				r.say(w)
			}
		}
	case ensureLine != "" && next == dec.Policy.String():
		// The write's line already says messages are delivered.
	default:
		// The effective policy is accept or hold here: refuse needs the
		// decision or the request to be refuse, and a request of refuse
		// made the map refuse the moment it was recorded.
		if line := policyNowLine(policy.Policy(next)); r.fits(line) {
			r.say(line)
		}
	}
	return true
}

// policyNowLine is the one line the prompt hook prints when the inbound
// policy moved off refuse (card 50): fixed text plus one of the three
// policy words.
func policyNowLine(p policy.Policy) string {
	return "Brigade: this session's inbound policy is now " + p.String() + "; team messages are " +
		map[policy.Policy]string{policy.Accept: "delivered as they arrive", policy.Hold: "held for `brigade inbox release`"}[p] + "."
}

// ensureWatcher respawns the watcher when its pidfile is missing or dead
// (6.6) and reports whether it did. A pidfile with a foreign start_token
// is dead here and replaced by the watcher itself. Without a socket (and
// no sink) there is nothing to inject into and nothing is spawned. With
// replaceReason non-empty, a live watcher of this version is replaced too:
// the inbound policy it was started under changed (card 50), or the
// conversation's host process pid changed on resume (work item 559). A
// live watcher that serves another session than the map names is no
// watcher of this session: the session's own is started beside it, and
// retires it (work item 327).
func (r *run) ensureWatcher(ctx context.Context, f facts, m *sessionmap.ByPID, replaceReason string) bool {
	if !r.canInject(f) {
		r.log.Debug("prompt: no inbox socket; the watcher is not needed")
		return false
	}
	v, err := pidfile.Check(pidfile.Path(f.stateDir, f.pid), r.deps.Lookup)
	switch {
	case err != nil:
		r.log.Warn("prompt: watcher pidfile unreadable; spawning anyway", log.Err(err))
	case v.Found && v.Alive && v.Entry.BrigadeSessionID != m.BrigadeSessionID:
		// A live watcher of another session than the map names: the one the
		// session had before a hook moved it and was stopped before it
		// started the watcher of the session it has now (reattach). That
		// watcher ends by itself once it sees the map, after its tick and
		// its `session close` on the backend the team left, and until then
		// it stood for a watcher here: a prompt in that time started none,
		// and the session waited for another prompt to be served. The
		// watcher that is started retires it (its guard), as the one the
		// hook that moves a session starts does, and neither is waited for.
		r.log.Info("prompt: the live watcher serves another session; starting this session's", slog.Int("watcher_pid", v.Entry.PID))
		return r.spawnWatcher(ctx, f, m, 0)
	case v.Found && v.Alive && v.Entry.Version == buildinfo.String() && replaceReason == "":
		return false
	case v.Found && v.Alive:
		// A live watcher of another Brigade version — the plugin was
		// updated under a running session — of another inbound policy, or
		// of a previous host process pid. Replace it here, at the next
		// prompt, rather than when the session ends (the SessionStart
		// path's respawnReason, applied to the coordinates it cannot have
		// changed). Within the prompt budget: watcherStopWait plus
		// promptPidfileWait leave room for the process to exit.
		reason := "version changed"
		if v.Entry.Version == buildinfo.String() {
			reason = replaceReason
		}
		r.log.Info("prompt: watcher "+reason+"; respawning", slog.Int("watcher_pid", v.Entry.PID),
			slog.String("watcher_version", v.Entry.Version))
		r.stopWatcher(v.Entry, f)
		r.spawnWatcher(ctx, f, m, min(r.deps.PidfileWait, promptPidfileWait))
		return true
	}
	r.log.Info("prompt: watcher not alive; respawning")
	r.spawnWatcher(ctx, f, m, min(r.deps.PidfileWait, promptPidfileWait))
	return true
}

// printNotice prints the watcher's notices once and removes them (3.2):
// one line per topic, oldest first (the notice package, card 34). The
// file is taken before it is read, so a line the watcher writes meanwhile
// waits for the next prompt instead of being removed unread. A notice file
// that is not a private file is removed unread.
//
// A notice of the watcher's own topic is one of its fixed lines, and the
// ones of a watcher that stopped for good end in a command for the session
// to run. The watcher writes them for Claude Code, with the bare word, and
// here the command is named the way this host's model can run it
// (commandIn; work item 432). The other topics carry what a team, a
// teammate or a folder said, and are printed as they were written.
func (r *run) printNotice(f facts) {
	notices, err := notice.Take(noticePath(f.stateDir, f.pid))
	if err != nil {
		r.log.Warn("prompt: notice file refused and removed", log.Err(err))
		return
	}
	for _, n := range notices {
		line := oneLine(n.Text, 512)
		if n.Topic == notice.TopicWatcher {
			line = r.commandIn(f, line)
		}
		if line != "" && r.fits(line) {
			r.say(line)
		}
	}
}

// poll is the `poll_on_prompt` fallback (6.3): `message receive --limit
// 20` through the SAME inbound pipeline as the watcher, sharing its seen
// file and its pending file. Under refuse nothing is fetched, printed or
// acknowledged. Under accept each frame is printed as frame.PollPreamble
// plus the bare frame until OutputCap would be exceeded; only the printed
// frames are acknowledged, in one `message ack`. Under hold (P5-9, 3.9)
// the fetched messages become pending entries — nothing is printed and
// nothing acknowledged — and the release file is applied exactly as the
// watcher applies it, so a host with no inbox socket has a working release
// path: released frames are printed under the accept path up to the cap,
// only the printed ones are acknowledged, and the rest stay stamped in the
// pending file for the next prompt.
func (r *run) poll(ctx context.Context, f facts, m *sessionmap.ByPID) {
	if f.host.DiscardsPromptOutput() {
		return
	} // Native prompt hook stdout is discarded, never injection.
	if f.host.Delivery() == config.DeliverNextCall {
		// Antigravity CLI (work item 532): every message comes through the
		// watcher's sink and is handed over as a user message. What this
		// hook prints is Brigade's own text, which agy puts in a system
		// message, so a frame is never printed here.
		return
	}
	if f.host.Delivery() == config.DeliverSocket && m.SocketPath != "" && m.TranscriptPath != "" {
		// The watcher brings every message through the socket, and one stays
		// unacknowledged on the server until the session's record shows that
		// the model has it (work item 730). Fetched here as well, it would be
		// read twice.
		return
	}
	opts, err := r.options()
	if err != nil {
		r.log.Warn("prompt: options unreadable; no poll", log.Err(err))
		return
	}
	if !opts.PollOnPrompt {
		return
	}
	pol := policy.Policy(m.Inbound)
	if pol != policy.Accept && pol != policy.Hold {
		r.log.Debug("prompt: inbound policy is refuse; no poll")
		return
	}
	adapter, err := config.AdapterFromArgv(m.AdapterCommand)
	if err != nil {
		r.log.Warn("prompt: the map's adapter command is unusable; no poll", log.Err(err))
		return
	}
	client := r.client(adapter, m.TeamKey, m.ConfigDir, f.stateDir)
	rctx, rcancel := context.WithTimeout(ctx, r.callWait(receiveTimeout))
	received, err := client.Receive(rctx, m.BrigadeSessionID, pollLimit)
	rcancel()
	if err != nil {
		r.log.Warn("prompt: poll failed", log.Err(err))
		return
	}
	pipe, err := inbound.New(inbound.Config{
		Policy:      pol,
		Instruction: m.Instruction(),
		SessionID:   m.BrigadeSessionID,
		TeamName:    m.TeamName,
		Wrap:        false,
		Clock:       inbound.ClockFunc(r.deps.Now),
		Seen:        inbound.FileSeenStore{Path: inbound.SeenPath(f.stateDir, m.BrigadeSessionID)},
		Pending: inbound.FilePendingStore{
			Path: inbound.PendingPath(f.stateDir, m.BrigadeSessionID), SessionID: m.BrigadeSessionID,
		},
		Logger: r.log,
	})
	if err != nil {
		r.log.Warn("prompt: pipeline", log.Err(err))
		return
	}
	var ack []string
	for i := range received.Messages {
		if d := pipe.Offer(received.Messages[i]); d.Ack {
			ack = append(ack, d.MessageID)
		}
	}
	r.applyRelease(f, m, pipe)
	for {
		item, ok := pipe.Next()
		if !ok {
			break
		}
		text := item.Content
		if item.Kind == inbound.ItemMessage {
			text = frame.PollPreamble + "\n" + item.Content
		}
		if !r.fits(text) {
			pipe.Done(item, inbound.ErrNotInjected)
			continue
		}
		r.say(text)
		if d := pipe.Done(item, nil); d.Ack {
			ack = append(ack, d.MessageID)
		}
	}
	if len(ack) == 0 {
		return
	}
	if _, err := client.Ack(ctx, m.BrigadeSessionID, &protocol.AckRequest{MessageIDs: ack}); err != nil {
		r.log.Warn("prompt: ack failed; the messages are redelivered", log.Err(err), slog.Int("count", len(ack)))
	}
}

// applyRelease is the poll's copy of the watcher's release path (3.5's
// four steps): read the release file, stamp and persist through the
// pipeline, delete the file by content, then queue whatever is stamped and
// deliverable so the drain below prints it. A file naming another session
// or one the strict reader refuses is left in place.
func (r *run) applyRelease(f facts, m *sessionmap.ByPID, pipe *inbound.Pipeline) {
	path := inbound.ReleasePath(f.stateDir, m.BrigadeSessionID)
	rel, raw, err := inbound.ReadRelease(path)
	switch {
	case errors.Is(err, fs.ErrNotExist):
	case err != nil:
		r.log.Warn("prompt: release file refused; left in place", log.Err(err))
	case rel.SessionID != m.BrigadeSessionID:
		r.log.Warn("prompt: release file names another session; left in place")
	default:
		gone := pipe.Forget(rel.GoneIDs)
		res := pipe.Release(rel.MessageIDs)
		r.log.Info("prompt: release file applied", slog.Int("gone", gone), slog.Int("stamped", len(res.Stamped)), slog.Int("unknown", len(res.Unknown)))
		if _, cerr := inbound.ConsumeRelease(path, raw); cerr != nil {
			r.log.Warn("prompt: release file not removed", log.Err(cerr))
		}
	}
	pipe.Release(nil)
}
