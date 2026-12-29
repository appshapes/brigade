package hook

import (
	"context"
	"errors"
	"io/fs"
	"log/slog"
	"os"
	"path/filepath"
	"runtime"
	"slices"
	"strconv"
	"strings"
	"sync"
	"time"
	"unicode/utf8"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/buildinfo"
	"github.com/appshapes/brigade/internal/harness/account"
	"github.com/appshapes/brigade/internal/harness/adapterclient"
	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/doing"
	"github.com/appshapes/brigade/internal/harness/foldersync"
	"github.com/appshapes/brigade/internal/harness/frame"
	"github.com/appshapes/brigade/internal/harness/inbound"
	"github.com/appshapes/brigade/internal/harness/notify"
	"github.com/appshapes/brigade/internal/harness/pidfile"
	"github.com/appshapes/brigade/internal/harness/policy"
	"github.com/appshapes/brigade/internal/harness/polling"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/harness/teamfile"
	"github.com/appshapes/brigade/internal/harness/teammove"
	"github.com/appshapes/brigade/internal/harness/teamstore"
	"github.com/appshapes/brigade/internal/harness/watch"
	"github.com/appshapes/brigade/internal/protocol"
)

// sessionStart is `brigade hook session-start` (6.3, 6.5, 6.10, D36, D9).
func (r *run) sessionStart() int {
	in, err := r.readInput()
	if err != nil {
		r.fail("session-start: bad stdin", err, notConnected(protocol.CodeConfig))
		return 0
	}
	f, err := r.facts()
	if err != nil {
		code, _ := codeOf(err)
		r.fail("session-start: session facts", err, notConnected(code))
		return 0
	}
	ctx, cancel := r.hookContext(startBudget)
	defer cancel()
	release, ok := r.registrationGate(ctx, f, in, codexEnd(f), 12*time.Second)
	if !ok {
		return 0
	}
	defer release()
	if in.Source == sourceCompact {
		// /compact re-fires SessionStart in the same process with the
		// same native id: refresh the map, no network.
		r.refreshMap(f, in)
		r.zeroDoingStamp(f)
		return 0
	}

	r.starting = true
	r.connect(ctx, f, in, r.deps.PidfileWait)
	return 0
}

// refreshMap is the `source = compact` path: the session name, the
// permission mode, the transcript path and updated_at are refreshed in the
// by-pid map, nothing else happens — the frame members in particular are
// left as SessionStart froze them, so a mid-session edit of a frame_file
// cannot take effect on /compact (P5-12).
func (r *run) refreshMap(f facts, in input) {
	store := sessionmap.Store{StateDir: f.stateDir}
	m, err := store.ReadByPID(f.pid)
	if err != nil {
		r.log.Debug("compact: no usable session map to refresh", log.Err(err))
		return
	}
	id := r.identity(f, in)
	m.SessionName = id.name
	if in.PermissionMode != "" {
		m.PermissionMode = in.PermissionMode
	}
	if p := transcriptPath(in); p != "" {
		m.TranscriptPath = p
	}
	m.UpdatedAt = r.deps.Now()
	if err := store.WriteByPID(m); err != nil {
		r.log.Warn("compact: session map not refreshed", log.Err(err))
	}
}

// zeroDoingStamp is the `source = compact` half of the doing reminder
// (card 25, plan 5.3): the summary may have dropped the full text, so a
// reminder stamp this pid holds is zeroed — its time, never its
// conversation id — and the next eligible prompt re-issues FULL. Every
// other SessionStart source leaves the stamp alone: the conversation id
// inside it is what makes a new conversation's first prompt say BLANK,
// and a SessionStart runs in the background, so removing the file here
// could race that first prompt (plan 5.4). A stamp that is not there, or
// not readable as one, stays as it is: the prompt hook reads either as
// missing.
func (r *run) zeroDoingStamp(f facts) {
	path := doingStampPath(f.stateDir, f.pid)
	data, err := adapterkit.ReadStrict(path)
	if err != nil {
		if !errors.Is(err, fs.ErrNotExist) {
			r.log.Debug("compact: doing stamp unreadable; left as it is", log.Err(err))
		}
		return
	}
	_, id, ok := strings.Cut(strings.TrimSpace(string(data)), " ")
	if !ok || id == "" {
		return
	}
	r.writeDoingStamp(path, time.Time{}, id)
}

// resolved is everything the register/heartbeat paths share.
type resolved struct {
	opts    config.Options
	teamKey string
	// checkout is the canonical directory of the checkout the team was
	// resolved from: the one the session registers in, and the map's
	// `checkout` (work item 327).
	checkout    string
	teamFile    *teamfile.File
	adapter     config.Adapter
	argv        []string
	id          identity
	dec         policy.Decision
	instruction frame.Instruction
	client      *adapterclient.Client
	store       sessionmap.Store
	// workspaceLabel is the label the session registers (P11-5): the
	// user's own, else the repository name derived from the checkout;
	// "" sends nothing.
	workspaceLabel string
	// doingRules is what the permission rules Brigade can read say about
	// `brigade doing` (card 25, plan 5.2), scanned in resolve beside the
	// native scan; doingMode is the mode the map carries, set by connect —
	// from the adapter's capabilities, the option and doingRules on the
	// register path; on the continue path from the existing map's
	// capability verdict with the option and doingRules resolved again.
	doingRules policy.Verdict
	doingMode  string
	// sync is file sync as this SessionStart resolved it and the map
	// freezes it (folder-sync plan §4.3), zero when the session syncs
	// nothing; syncLine is the one line that says so after the context
	// line, "" when there is nothing to say.
	sync     frozenSync
	syncLine string
	// syncMissing is the program that file sync needs and this machine does
	// not have (work item 741), "" when it can run or nothing is synced.
	syncMissing string
	// boardPath is this machine's folder for the team's board, whatever
	// the member's `sync` option says, "" for a team whose file does not
	// turn the board on (work item 584).
	boardPath string
	// polling is the team file's `polling` member as the map freezes it
	// (card 53), zero for the defaults.
	polling frozenPolling
	// messageSound is the `message_sound` option as the map carries it
	// (card 35): on, and a player this machine has; soundLine is the one
	// line SessionStart prints when the option is on and no player is.
	// messageNotification and notificationLine are the same for
	// `message_notification` (card 36).
	messageSound        bool
	soundLine           string
	messageNotification bool
	notificationLine    string
	// ensureLine is the line of the write this resolution made to the
	// member's user settings file (ensureInboundSetting), "" when it made
	// none. It is the first of dec.Warnings too, for a start that says
	// them; a start that keeps a session says none of the decision's
	// warnings, and still says what was written (finishKept).
	ensureLine string
}

// connect registers (or re-attaches to) the Brigade session and prints
// the context line. pidfileWait bounds the wait for the watcher's pidfile;
// the prompt hook's retry passes a shorter one. Every failure prints a
// `not connected` line and returns, but for a start of a session that is
// running, which is kept where it is and says so (keep, stay,
// keepUnresolved); the exit status is the caller's 0.
func (r *run) connect(ctx context.Context, f facts, in input, pidfileWait time.Duration) {
	if f.host.BindsReceiver() && !r.claimGrok(f, in) {
		return
	}
	// A start over a session that is running is a `/clear` of it, and its
	// document's directory is wherever the model is: one that is not joined,
	// one with no team file, one whose file has no record behind it. What
	// the resolution says of such a directory (`not joined`, `not
	// connected`) is not true of the session, so it is held until it is
	// known whether a team was resolved, and dropped when the session is
	// kept (keepUnresolved). The same when what the resolution refused was
	// the member's own settings (an option, the frame text, the adapter): the
	// session is kept with what it had, and says so (settingRefused). The
	// line of a follow is held with the rest and is not dropped: the start
	// that keeps the session says it (sayFollowed).
	running := r.runningSession(f)
	var said []string
	if running != nil {
		r.held = &said
	}
	res, ok := r.resolve(ctx, f, in)
	if running != nil {
		r.held = nil
	}
	if !ok && running != nil && stillMember(running) {
		why := "this start resolved no team where it comes from"
		if r.settingRefused != "" {
			why = "this start could not use the member's settings"
		}
		r.log.Info(why+"; the running session is kept where it is", slog.Int("lines_dropped", len(said)))
		r.keepUnresolved(ctx, f, in, running)
		return
	}
	for _, line := range said {
		r.say(line)
	}
	if !ok {
		return
	}
	res.workspaceLabel = workspaceLabel(res.opts, in.Cwd)
	existing := r.existingMap(res.store, f.pid)
	sameGrok := f.host.BindsReceiver() && existing != nil && r.grokMatches(existing, in) && existing.TeamKey == res.teamKey && existing.ConfigDir == res.opts.ConfigDir && slices.Equal(existing.AdapterCommand, res.argv)
	var prior *sessionmap.ByPID
	if f.host.BindsReceiver() && existing != nil && (in.Source == "load" || !sameGrok) {
		// A load creates a fresh receiver even if the PID/native UUID
		// recurs. Repeated new hooks for the same live receiver are idempotent.
		// The previous incarnation's sink files move after register when the
		// Brigade session id is unchanged. Retire the old watcher before
		// publishing a replacement.
		if existing.ValidGrokReceiver() {
			saved := *existing
			g := *existing.Grok
			saved.Grok = &g
			prior = &saved
		}
		v := r.checkPidfile(f)
		if v.Found && v.Alive {
			r.stopWatcher(v.Entry, f)
			if next := r.checkPidfile(f); next.Found && next.Alive {
				r.say("Brigade: previous watcher is still retiring; retry on the next prompt.")
				return
			}
		}
		r.retirePointer(f, res.store, existing, in)
		_ = res.store.DeleteByPID(f.pid)
		existing = nil
	}
	r.retirePointer(f, res.store, existing, in)
	verdict := r.checkPidfile(f)
	now := r.deps.Now()

	// A map that names another team key is a session registered on another
	// backend: the team moved, and this run resolved the backend it is on
	// now (work item 327, ADR 0008). That session does not continue here.
	// The backend this run talks to has never heard of its id, so the id is
	// neither heartbeated there nor offered as a resume hint: before this
	// rule a /clear after a move did both, and any answer to the heartbeat
	// but not_found left a map naming the new backend and the old session.
	// The watcher of the old session is left running until the new
	// registration is made: the watcher this run starts retires it, and it
	// closes its session where it registered it.
	elsewhere := existing != nil && existing.TeamKey != res.teamKey
	watcherOfExisting := existing != nil && verdict.Found && verdict.Alive && verdict.Entry.BrigadeSessionID == existing.BrigadeSessionID
	// ours: the map is this process's beyond doubt. Its watcher is alive, or
	// it names the conversation this document names. A map a dead process
	// left under the same pid is neither.
	ours := existing != nil && (watcherOfExisting || (in.SessionID != "" && existing.ClaudeSessionID == in.SessionID))
	// another: the map names a checkout, and this start comes from another
	// one. A hook document's directory follows the model (a `cd`, a
	// worktree), so a start can come from anywhere.
	another := existing != nil && existing.Checkout != "" && existing.Checkout != res.checkout
	// foreign: a session is running, its watcher alive, and this start comes
	// from another checkout than the one it registered in: a `/clear` while
	// the model works elsewhere. A session is its own checkout's, at a start
	// as at a prompt (moveSession): one that moved to whatever backend the
	// checkout of its last `/clear` was on would go back and forth between
	// two checkouts of one team. So this start changes neither where the
	// session is attached nor the checkout it is of.
	foreign := another && watcherOfExisting && !r.moving
	// displaced: the start comes from another checkout and no watcher is
	// alive, so nothing shows a session running in the checkout the map
	// names. What the map can still say is that it names this conversation,
	// and on Codex CLI that is no evidence of a running session at all: a
	// thread is keyed by its id, its map outlives its process, and a thread
	// that is resumed in another checkout names the conversation its map
	// names. Such a start is of a session that begins where it is: it
	// registers there, as it did before a map named a checkout, and is that
	// checkout's. Nothing that keeps a running session applies to it.
	displaced := another && !watcherOfExisting && !r.moving
	// staying: this is a session's start (a /clear among them, which fires
	// it again in the same process), the session is running on the backend
	// its team left, and what would move it may not: then it is kept where
	// it is, as a prompt keeps it (reattach), and is never told that it is
	// `not connected`, which it is not. A prompt that moves a session
	// (r.moving) decides both for itself.
	staying := elsewhere && ours && !r.moving && !displaced
	if foreign && elsewhere {
		r.log.Info("this start comes from another checkout than the session's own; the session stays where it is")
		r.keep(ctx, f, in, res, existing, now, watcherOfExisting)
		return
	}
	if elsewhere && r.moving && existing.SessionName != "" {
		// A prompt's document names no title, and the name a running session
		// has is the map's, which the prompt hook keeps level with a rename.
		res.id.name = existing.SessionName
	}

	// Idempotent per CLAUDE_PID (E0-8: SessionStart re-fires on /clear;
	// D9): a live watcher for this pid that serves the session the map
	// names means the session continues.
	watcherLive := watcherOfExisting && !elsewhere
	continueGrok := existing != nil && sameGrok
	if existing != nil && (watcherLive || continueGrok) {
		// The continue path has no describe, so the capability half of
		// the doing mode is the existing map's — unsupported stays
		// unsupported, absent stays absent until the prompt hook's
		// one-time resolution of P16-5 — and the option and the rules are
		// resolved again (plan 5.3): an opt-out takes effect at this
		// SessionStart, not the next session. Whether the heartbeat blanks
		// the doing line is decided HERE, where the document and the
		// existing map are both in view, and handed to heartbeat.
		res.doingMode = continuedDoingMode(existing.DoingMode, res.opts, res.doingRules)
		// The same for the board (work item 584): whether the server keeps
		// it is what the registration was answered, and this start makes
		// none.
		res.exchangeBoard(existing.BoardExchange, r.commandName(f))
		if f.host.BindsReceiver() && existing.ValidGrokReceiver() {
			// What the start that registered it could not take over, or did not
			// come to. A session that an older Brigade began has nothing written
			// down, and `inbox read` knows what that means for its files.
			if _, known := inbound.ReadGrokReads(f.stateDir, existing.BrigadeSessionID); known {
				r.takeOverGrok(f, existing)
			}
		}
		blank := blankDoingLine(in, existing, res.doingMode)
		reason := respawnReason(verdict.Entry, f)
		if !watcherLive {
			reason = "not running"
		}
		if reason == "" && !res.sync.frozenIn(existing) {
			// The watcher reads the sync members once, when it starts its
			// sync adapter (folder-sync plan §4.3): an edited `sync` member or
			// a flipped `sync` option takes effect through a new watcher.
			reason = "sync changed"
		}
		if reason == "" && !res.polling.frozenIn(existing) {
			// The same for the `polling` member (card 53): the watcher reads
			// its intervals once, when it starts.
			reason = "polling changed"
		}
		if reason == "" && f.hostProcessPID > 0 && f.hostProcessPID != existing.HostProcessPID {
			// The watcher reads host_process_pid once, when it starts (work
			// item 559): a conversation or thread continued in a new host
			// process must replace a watcher still watching the prior pid.
			reason = "host process changed"
		}
		watcherRuns := watcherLive
		if reason != "" {
			r.log.Info("watcher "+reason+"; respawning", slog.Int("watcher_pid", verdict.Entry.PID),
				slog.String("watcher_version", verdict.Entry.Version))
			if verdict.Found && verdict.Alive {
				r.stopWatcher(verdict.Entry, f)
			}
			m := r.continueMap(f, in, res, existing, now)
			// The replacement reads the map once, when it starts: this
			// SessionStart's map is written first, as the register path
			// does, or a "sync changed" respawn would run the OLD sync
			// members while the line below announces the new ones.
			// finish() writes it again, harmlessly.
			if f.host.BindsReceiver() {
				if !r.publishGrok(f, res.store, m, now) {
					return
				}
			} else if err := res.store.WriteByPID(m); err != nil {
				r.log.Warn("session map not written before the respawn", log.Err(err))
			}
			watcherRuns = r.spawnWatcher(ctx, f, m, pidfileWait)
		}
		// The heartbeat carries the policy the session runs under: the
		// decision tightened by the request the session continues with
		// (card 126), never the bare decision, or the roster would show a
		// quiet session as accepting until the watcher's next heartbeat.
		effective := sessionmap.TightenInbound(res.dec.Policy.String(), existing.InboundRequest)
		hbErr := r.heartbeat(ctx, res, existing.BrigadeSessionID, effective, blank)
		if hbErr == nil || !isCode(hbErr, protocol.CodeConflict, protocol.CodeNotFound) {
			if hbErr != nil {
				r.log.Warn("heartbeat failed; the watcher keeps trying", log.Err(hbErr))
			}
			m := r.continueMap(f, in, res, existing, now)
			r.finish(ctx, f, in, res, m, now, watcherRuns)
			return
		}
		// The server no longer has the session (closed or expired and
		// gone): retire the watcher and register afresh.
		r.log.Info("session is gone server-side; registering again", log.Err(hbErr))
		r.stopWatcher(verdict.Entry, f)
		verdict = pidfile.Verdict{}
	}
	if verdict.Found && verdict.Alive && !elsewhere {
		// A live watcher serving another session for this pid (the map
		// was replaced): it must not keep draining the old inbox.
		r.log.Info("retiring a watcher of another session", slog.Int("watcher_pid", verdict.Entry.PID))
		r.stopWatcher(verdict.Entry, f)
	}
	// The request `brigade inbound` recorded lasts for the session's process
	// (card 126), and a move is not its end: a quiet session stays quiet on
	// the backend its team went to. It is carried only from a map that is
	// this process's beyond doubt: its watcher is alive, or it names the
	// conversation this document names. A map a dead process left under the
	// same pid gives a new session no request.
	request := ""
	if elsewhere && ours {
		request = existing.InboundRequest
	}
	if staying {
		// Messages that wait for the session on the backend it is leaving
		// stay there, so it stays with them: the test a prompt makes.
		if held := r.heldCount(f, existing); held > 0 {
			r.log.Info("the team moved and messages wait for this session where it is; it stays", slog.Int("held", held))
			r.stay(ctx, f, in, res, existing, now, watcherOfExisting, toldWaits, moveWaitsLine(held))
			return
		}
	}
	// failed is how a registration that could not be made ends: a session
	// that is running where the team left it is kept there and told so,
	// and tries again at a later prompt; any other is `not connected`.
	failed := func(what string, err error, line string) {
		if !staying {
			r.fail(what, err, line)
			return
		}
		r.log.Warn(what+"; this session stays where it is", log.Err(err))
		r.stampRetry(f)
		r.stay(ctx, f, in, res, existing, now, watcherOfExisting, toldUnreached, moveUnreachedLine)
	}

	dctx, dcancel := context.WithTimeout(ctx, adapterclient.DescribeTimeout)
	desc, err := res.client.Describe(dctx)
	dcancel()
	if err != nil {
		failed("session-start: describe", err, r.joinIn(f, notConnectedFor(err)))
		return
	}
	// The doing mode is resolved from THIS describe (plan 5.2): no extra
	// spawn, because the register path also runs under the prompt hook's
	// 4.5 s retry budget (the P5-18 trap).
	res.doingMode = doingMode(res.opts, desc.Capabilities, res.doingRules)
	// The lease the watcher's heartbeats will ask for, asked for at once
	// (card 53): left out, the adapter grants its own default, which may
	// be shorter than a heartbeat, and a first heartbeat that failed would
	// leave the new session offline until the next one.
	lease := polling.Lease(res.polling.heartbeat, desc.Lease)
	reg := &protocol.SessionRegistration{
		Harness:        string(f.host),
		HarnessVersion: res.id.harnessVersion,
		SessionName:    res.id.name,
		Activity:       res.id.activity,
		Inbound:        sessionmap.TightenInbound(res.dec.Policy.String(), request),
		LeaseSeconds:   &lease,
		BrigadeVersion: r.deps.BrigadeVersion(),
		SyncPeer:       r.deps.SyncPeer(),
	}
	ended, resumed := false, func() {}
	if !elsewhere {
		var kept string
		if reg.Resume, ended, kept = r.resumeHint(f, in, res.store, existing, res.teamKey); kept != "" {
			request = kept
			reg.Inbound = sessionmap.TightenInbound(res.dec.Policy.String(), request)
		}
	}
	if ended {
		// Two starts of the conversation at once: one of them has the session,
		// and has written its map before the other looks who has it.
		release, ok := r.resumeGate(ctx, f)
		resumed = sync.OnceFunc(release)
		defer resumed()
		switch {
		case !ok:
			ended = false
		case r.isTaken(f, res.store, reg.Resume.SessionID):
			reg.Resume, ended = nil, false
		}
	}
	if res.id.model != "" {
		model := res.id.model
		reg.Model = &model
	}
	if res.workspaceLabel != "" {
		label := res.workspaceLabel
		reg.WorkspaceLabel = &label
	}
	// Card 24, part C: the member's default label, for an adapter that
	// announces session.human_label to adopt into a membership that has
	// none. Absent when the `label` option is `none` or the account email
	// cannot be read — the fill is best effort and never a refusal.
	if label := r.humanLabel(res.opts); label != "" {
		reg.HumanLabel = &label
	}
	result, err := r.register(ctx, res.client, reg, ended)
	if err != nil {
		failed("session-start: register", err, r.joinIn(f, notConnectedFor(err)))
		return
	}
	res.exchangeBoard(result.KeepsBoards(), r.commandName(f))
	m := r.buildMap(f, in, res, result.SessionID, desc.Profile.TeamRef, desc.Profile.TeamName, now, now)
	m.PersonID, m.WaitingID = result.PersonID, result.WaitingID
	if existing != nil && existing.BrigadeSessionID == m.BrigadeSessionID && !existing.RegisteredAt.IsZero() {
		m.RegisteredAt = existing.RegisteredAt
	}
	if request != "" {
		m.SetInboundRequest(request)
	}
	if ours && !displaced && existing.Checkout != "" {
		// A session of this process that is registered again (the backend
		// no longer had it, or its own checkout moved) is still its
		// checkout's, wherever this hook's directory is. One that starts in
		// another checkout with no watcher alive is that checkout's
		// (displaced).
		m.Checkout = existing.Checkout
	}
	if err := r.adoptGrokBacklog(f.stateDir, prior, m); err != nil {
		// The move renames one file at a time and stops at the first
		// failure, so the error can arrive with part of the backlog already
		// in the new directory — which this path never publishes. Move it
		// back before restoring the previous map, or those records would
		// sit in a directory no reader resolves.
		r.restoreGrokBacklog(f.stateDir, res.store, prior, m)
		r.fail("session-start: grok backlog not moved", err, r.joinIn(f, notConnected(protocol.CodeConfig)))
		return
	}
	if f.host.BindsReceiver() {
		if !r.publishGrok(f, res.store, m, now) {
			r.restoreGrokBacklog(f.stateDir, res.store, prior, m)
			return
		}
		// What an ended process of this session left unread (work item 733).
		// A failure leaves it where it is, for the next start.
		r.takeOverGrok(f, m)
	} else if err := res.store.WriteByPID(m); err != nil {
		failed("session-start: session map not written", err, r.joinIn(f, notConnected(protocol.CodeConfig)))
		return
	}
	resumed()
	spawned := r.spawnWatcher(ctx, f, m, pidfileWait)
	if elsewhere {
		r.leftBehind(ctx, f, existing, now)
	}
	r.finish(ctx, f, in, res, m, now, spawned)
}

func (r *run) continueMap(f facts, in input, res resolved, existing *sessionmap.ByPID, now time.Time) *sessionmap.ByPID {
	m := r.buildMap(f, in, res, existing.BrigadeSessionID, existing.TeamRef, existing.TeamName, existing.RegisteredAt, now)
	// Who the member is on the board is what the registration answered.
	m.PersonID, m.WaitingID = existing.PersonID, existing.WaitingID
	// The session continues, so the runtime request `brigade inbound`
	// recorded in it continues too (card 126): /clear keeps a quiet
	// session quiet. The decision is this SessionStart's; the effective
	// policy is derived from both.
	if existing.InboundRequest != "" {
		m.SetInboundRequest(existing.InboundRequest)
	}
	// And it is the checkout's it registered in (work item 327), wherever
	// this start's directory is: a session that continues was not
	// registered again. A map from before the member existed takes this
	// start's.
	if existing.Checkout != "" {
		m.Checkout = existing.Checkout
	}
	if f.host.BindsReceiver() && existing.ValidGrokReceiver() {
		g := *existing.Grok
		// The option is this start's, not the one the receiver was first
		// registered under: `brigade whoami` and the skills go by it.
		g.Strict = res.opts.GrokStrict
		if g.LaunchCwd == "" {
			g.LaunchCwd = in.launchCwd
		}
		m.Grok = &g
	}
	return m
}

// Publish both sides before starting the watcher, whose first injection/tick
// validates the exact pointer. The hook transaction keeps finish/Stop/prompt
// from replacing this binding while the child is being admitted.
// adoptGrokBacklog moves the previous incarnation's sink files when a
// replacement resumes the same Brigade session. A new session id leaves
// the old directory alone. Nothing to move is success.
func (r *run) adoptGrokBacklog(stateDir string, prior, next *sessionmap.ByPID) error {
	if prior == nil || next == nil || next.Grok == nil || !prior.ValidGrokReceiver() {
		return nil
	}
	if prior.BrigadeSessionID != next.BrigadeSessionID || prior.Grok.Incarnation == next.Grok.Incarnation {
		return nil
	}
	return inbound.AdoptGrokSink(stateDir, prior.BrigadeSessionID, prior.Grok.Incarnation, next.Grok.Incarnation)
}

// restoreGrokBacklog puts a moved backlog back when the move itself failed
// partway or the new binding cannot be published, and writes the previous
// map so the next attempt can retry. The reverse move is the same one: every
// file the forward pass renamed goes back under the previous incarnation,
// and the unpublished directory is removed once it is empty.
func (r *run) restoreGrokBacklog(stateDir string, store sessionmap.Store, prior, next *sessionmap.ByPID) {
	if prior == nil || next == nil || next.Grok == nil || !prior.ValidGrokReceiver() || prior.BrigadeSessionID != next.BrigadeSessionID || prior.Grok.Incarnation == next.Grok.Incarnation {
		return
	}
	if err := inbound.AdoptGrokSink(stateDir, prior.BrigadeSessionID, next.Grok.Incarnation, prior.Grok.Incarnation); err != nil {
		r.log.Warn("Grok backlog could not be restored", log.Err(err))
	}
	if err := store.WriteByPID(prior); err != nil {
		r.log.Warn("previous Grok receiver map could not be restored", log.Err(err))
	}
}

func (r *run) publishGrok(f facts, store sessionmap.Store, m *sessionmap.ByPID, now time.Time) bool {
	if err := store.WriteByPID(m); err != nil {
		r.log.Warn("Grok receiver map not published", log.Err(err))
		return false
	}
	if err := store.WriteByHost(string(f.host), m.ClaudeSessionID, &sessionmap.ByHost{HostPID: m.ClaudePID, BrigadeSessionID: m.BrigadeSessionID, UpdatedAt: now}); err != nil {
		r.log.Warn("Grok receiver pointer not published", log.Err(err))
		return false
	}
	return true
}

// respawnReason says why a live watcher serving this session must be
// replaced, or "" when it stays. "coordinates changed": the socket path or
// the token rotated, so the watcher holds stale coordinates and every
// later post would fail own-child verification (D9; cold in practice,
// E0-5 (c)). "version changed": the watcher was spawned by another Brigade
// version — the pidfile carries buildinfo.String() from 0.5.1, and one
// without it is a 0.5.0 or older watcher — and an updated plugin must
// replace it, or the session keeps running the old watcher until it ends
// (found on the 0.5.0 update: every running watcher stayed 0.4.1 and no
// session ever reported a model).
func respawnReason(e pidfile.Entry, f facts) string {
	if e.SocketPath != f.socket || e.TokenSHA256 != pidfile.TokenSHA256(f.token) {
		return "coordinates changed"
	}
	if e.Version != buildinfo.String() {
		return "version changed"
	}
	return ""
}

// resolve is the attach-only resolution of P7-6 (brief §4): (1) the
// project's team file is discovered — none, or no repository at all,
// means Brigade stays OFF, silently (DEBUG only; a repo without Brigade
// must not nag); (2) the per-checkout pin must exist and match the file
// (a human consented HERE, and the file has not been re-pointed since);
// (3) the binding must exist and match the file field-by-field (the key
// is never trusted alone); (4) only then is the adapter resolved — by
// the file's NAME, strictly user-side — and the frozen chain runs with
// the team key as the profile. The hook can not join on a team file's
// word: the one path that transmits a secret or writes the store is the
// follow of a move, in followMove or in the child a prompt starts
// (move.go), which acts only on the record of the backend the member
// consented to (work item 273, ADR 0003; work item 327, ADR 0008), and the
// refusal lines echo nothing from a mismatched file.
func (r *run) resolve(ctx context.Context, f facts, in input) (resolved, bool) {
	opts, err := r.options()
	if err != nil {
		r.settingRefused = keptOptionLine(err)
		r.fail("session-start: options", err, r.joinIn(f, optionsLine(err)))
		return resolved{}, false
	}
	// The start facts go down BEFORE the team gates (P7-11): joined or not,
	// a command run inside this session can then find the store the hooks
	// use. Best effort — a session that cannot write its state directory
	// fails at the map write below with its own line.
	r.writeStartFacts(f, in, opts)
	tf, key, checkout, ok := r.resolveTeam(ctx, f, opts, in)
	if !ok {
		return resolved{}, false
	}
	adapter, err := config.ResolveAdapter(opts, opts.ConfigDir, tf.Adapter)
	if err != nil {
		r.settingRefused = keptAdapterLine(tf.Adapter, err)
		r.fail("session-start: adapter resolution", err, adapterLine(tf.Adapter, err))
		return resolved{}, false
	}
	argv, err := adapterArgv(adapter)
	if err != nil {
		r.settingRefused = keptAdapterLine(tf.Adapter, err)
		r.fail("session-start: adapter command", err, adapterLine(tf.Adapter, err))
		return resolved{}, false
	}
	id := r.identity(f, in)
	ensureLine := ""
	scan := pointedScan
	doingRules := policy.VerdictNone
	if !f.pointed() {
		// The three readers of Claude Code's own settings files (card 50,
		// the native scan, the doing rules) have nothing to read on Muse
		// Code or Codex CLI, whose own approval policy is the gate (card
		// 88, decision D5; card 107, D5).
		ensureLine = r.ensureInboundSetting(f, opts, in.PermissionMode)
		scan = policy.ScanNative(f.claudeConfigDir, in.Cwd, r.deps.ReadFile)
		doingRules = policy.ScanDoingRules(f.claudeConfigDir, doingScanDirs(r.environ, in), r.deps.ReadFile)
	}
	dec := policy.Decide(policy.Inputs{
		Option:         opts.TeamInbound,
		OptionWarning:  opts.TeamInboundWarning,
		Native:         scan,
		PermissionMode: in.PermissionMode,
		NonInteractive: id.nonInteractive,
		Entrypoint:     id.entrypoint,
	})
	if ensureLine != "" {
		// Printed right after the context line, before the policy's own
		// warnings: what was written comes before what follows from it.
		dec.Warnings = append([]string{ensureLine}, dec.Warnings...)
	}
	instruction, err := r.frameInstruction(opts)
	if err != nil {
		r.settingRefused = keptFrameLine(err)
		r.fail("session-start: frame text", err, frameLine(err))
		return resolved{}, false
	}
	sync, syncLine := r.resolveSync(opts, tf, in.Cwd, foldersync.BoardPath(f.stateDir, tf.TeamRef), r.commandName(f))
	missing := r.syncMissing(f, sync.adapter)
	if missing != "" {
		syncLine = syncOffLine(missing + syncOffNotOnPath)
	}
	polling := resolvePolling(tf)
	messageSound, soundLine := r.resolveAnnounce(opts.MessageSound, r.deps.SoundPlayer, announceSound)
	messageNotification, notificationLine := r.resolveAnnounce(opts.MessageNotification, r.deps.Notifier, announceNotification)
	return resolved{
		sync:                sync,
		syncLine:            syncLine,
		syncMissing:         missing,
		boardPath:           boardPathOf(tf, foldersync.BoardPath(f.stateDir, tf.TeamRef)),
		polling:             polling,
		messageSound:        messageSound,
		soundLine:           soundLine,
		messageNotification: messageNotification,
		notificationLine:    notificationLine,
		opts:                opts,
		teamKey:             key,
		checkout:            checkout,
		teamFile:            tf,
		adapter:             adapter,
		argv:                argv,
		id:                  id,
		dec:                 dec,
		instruction:         instruction,
		client:              r.client(adapter, key, opts.ConfigDir, f.stateDir),
		store:               sessionmap.Store{StateDir: f.stateDir},
		doingRules:          doingRules,
		ensureLine:          ensureLine,
	}, true
}

// pointedScan stands in for the native scan on Muse Code and Codex CLI
// (card 88, D5; card 107): no native hold or refuse was found (there is no
// file to find one in), and the one explicit accept the card-50 parity rule
// asks of a session that bypasses prompts is deemed given — Muse's `--yolo`
// and Codex's `--dangerously-bypass-approvals-and-sandbox` are the user's
// own choice for the whole session, and Brigade's inbound option is the one
// knob left, exactly as the decision's "allow-all by default, options to
// restrict" asks.
var pointedScan = policy.Scan{UserAccept: true}

// doingScanDirs names the directories whose project settings the doing
// scan reads (plan 5.2): CLAUDE_PROJECT_DIR from the hook's environment
// when it is absolute — the project root Claude Code itself reads its
// project settings from — and the document's cwd. The scan adds the
// repository toplevel of each.
func doingScanDirs(environ []string, in input) []string {
	var dirs []string
	if p := adapterkit.Getenv(environ, envProjectDir); filepath.IsAbs(p) {
		dirs = append(dirs, p)
	}
	return append(dirs, in.Cwd)
}

// doingMode resolves the by-pid map's `doing_mode` (plan 5.2, first
// match wins): unsupported when the adapter does not advertise
// `session.description`; off when the `share_doing` option is false;
// unasked when an ask or deny in the settings Brigade can read matches
// the verb, or a candidate file could not be read or parsed, or the
// Claude config directory is unresolved (Blocked); allowed when an allow
// entry exactly covers it; quiet otherwise. The verb publishes in every
// mode but the first two; the words decide only which lines the prompt
// hook may print (P16-5).
func doingMode(opts config.Options, capabilities []string, rules policy.Verdict) string {
	if !slices.Contains(capabilities, doingCapability) {
		return doing.ModeUnsupported
	}
	return doingModeWithin(opts, rules)
}

// doingModeWithin is the option-and-rules half of doingMode, for an
// adapter known to announce the capability.
func doingModeWithin(opts config.Options, rules policy.Verdict) string {
	switch {
	case !opts.ShareDoing:
		return doing.ModeOff
	case rules == policy.VerdictBlocked:
		return doing.ModeUnasked
	case rules == policy.VerdictAllowed:
		return doing.ModeAllowed
	default:
		return doing.ModeQuiet
	}
}

// continuedDoingMode re-resolves the map's doing_mode on the continue
// path, where no describe runs (plan 5.3): the capability verdict is the
// existing map's — unsupported stays unsupported, and an absent member (a
// map written before the mode existed) stays absent for the prompt hook's
// one-time resolution — while the option and the rules go through the
// same arms as a fresh resolution, so `share_doing` turned off, or a rule
// added since, lands at the next SessionStart of any kind but compact
// rather than at the next session. Without this the verb would keep
// publishing after the opt-out until the session ended.
func continuedDoingMode(existing string, opts config.Options, rules policy.Verdict) string {
	switch existing {
	case "", doing.ModeUnsupported:
		return existing
	}
	return doingModeWithin(opts, rules)
}

// blankDoingLine decides whether the continue path's heartbeat carries
// session_description "" — the wire form of "none" (plan 5.3). It does
// when the native session id changed, a real conversation switch (/clear,
// or an in-process /resume; a same-id re-fire such as /reload-plugins is
// not one), whatever the option says: a doing line lives inside one
// conversation (ruling 5). And it does, on a same-id re-fire too, when the
// existing map's mode published and the new resolution is off: opting out
// retracts at the next SessionStart of any kind but compact. Only when the
// mode is known and not unsupported: an adapter without the capability
// would refuse the member, and a map without the mode has not been
// resolved yet.
func blankDoingLine(in input, existing *sessionmap.ByPID, mode string) bool {
	if mode == "" || mode == doing.ModeUnsupported {
		return false
	}
	if in.SessionID != existing.ClaudeSessionID {
		return true
	}
	return mode == doing.ModeOff && existing.DoingMode != doing.ModeOff
}

// doingCapability is the 4.7 capability an adapter advertises when it
// stores and lists `session_description` (C-13, C-19).
const doingCapability = "session.description"

// writeStartFacts records what the hook knows before the team gates —
// the resolved config dir above all — so an in-session `team create` or
// `team join` in a not-yet-attached session writes to the same store the
// hooks read (P7-11). The `label` option rides along for the same reason
// and no other: plugin options never reach the Bash tool, so this is
// where an in-session join reads it (card 24, part B). The OPTION is
// written, never a label — the account email is read at the point of use,
// so this file never carries a member's email. Through sessionmap (the
// state directory), never the team store: the hook still cannot join.
// The `team_move_in_session` option rides along too (work item 328, ADR
// 0007), as the one word a command reads: "off" when the member turned it
// off, nothing when it is on.
func (r *run) writeStartFacts(f facts, in input, opts config.Options) {
	store := sessionmap.Store{StateDir: f.stateDir}
	teamMove := ""
	if !opts.TeamMoveInSession {
		teamMove = config.SyncOff
	}
	err := store.WriteStart(&sessionmap.StartFacts{
		ClaudePID:         f.pid,
		ClaudeSessionID:   in.SessionID,
		ConfigDir:         opts.ConfigDir,
		PluginBin:         f.pluginBin,
		LabelOption:       opts.Label,
		TeamMoveInSession: teamMove,
		WrittenAt:         r.deps.Now(),
	})
	if err != nil {
		r.log.Warn("session-start: start facts not written", log.Err(err))
		return
	}
	if f.pointed() && in.SessionID != "" {
		// The model's shell on a pointed host knows the native id, not the
		// key (card 116): the start pointer is how an in-session `team join`
		// finds these facts before the session has a map and a by-host
		// pointer of its own.
		if perr := store.WriteStartPointer(string(f.host), in.SessionID, f.pid, r.deps.Now()); perr != nil {
			r.log.Warn("session-start: start pointer not written", log.Err(perr))
		}
	}
}

// humanLabel is the member's DEFAULT display label, sent on every
// registration for an adapter that announces session.human_label to adopt
// into a membership that has none (card 24, part C). The `label` option
// decides, exactly as it does for a `team create` or `team join`: `none`
// sends nothing, a literal is that text, `account` — the default — is the
// Claude account email. Reading that email is best effort: a failure is a
// debug line without the value and an empty label, never a refusal, so a
// session whose account cannot be read registers as every session did
// before this version.
//
// The rule is account.Label's, the same on every harness (ADR 0014, work
// item 379). Until then a Muse Code, Codex CLI or Grok Build session sent
// no label here, while its `team join` and its watcher sent the account's.
func (r *run) humanLabel(opts config.Options) string {
	label, _, err := account.Label(opts.Label, r.environ)
	if err != nil {
		r.log.Debug("claude account email unavailable", log.Err(err))
	}
	return label
}

// workspaceLabel is the label a session registers (P11-5): the user's
// own when the option names one, else the repository name derived from
// the checkout — the value that tells a session in one of a team's
// repositories from a session in the next, and that survives a /rename
// where the session name does not. "" when share_workspace_label is off
// or the cwd is in no repository: then nothing is sent.
func workspaceLabel(opts config.Options, cwd string) string {
	if !opts.ShareWorkspaceLabel {
		return ""
	}
	if opts.WorkspaceLabel != "" {
		return opts.WorkspaceLabel
	}
	top, ok := teamfile.Toplevel(cwd)
	if !ok {
		return ""
	}
	return teamfile.RepoName(top)
}

// frozenSync is file sync as SessionStart freezes it into the by-pid map
// (folder-sync plan §4.3): the adapter NAME, the folders exactly as the
// team file lists them, the canonical repository toplevel they are
// relative to, and the repository's name, which scopes their ids (card
// 42). The zero value syncs nothing.
type frozenSync struct {
	adapter string
	folders []string
	root    string
	scope   string
	// stateFolder is the absolute path of the listed folder the team
	// file's `sync.state` names (card 162), "" when it names none.
	stateFolder string
	// boardFolder is the absolute path of the team's board on this
	// machine (card 263), "" when the team file's `sync.board` is not
	// true.
	boardFolder string
	// boardExchange says that the board is exchanged with the team's
	// Brigade server (work item 584): settled by exchangeBoard once the
	// session's registration has said whether the server keeps boards.
	boardExchange bool
}

// frozenIn reports whether m already carries exactly this configuration:
// on the continue path a difference is a respawn reason, because the
// watcher reads these members once, when it starts its sync goroutine.
func (s frozenSync) frozenIn(m *sessionmap.ByPID) bool {
	return m.SyncAdapter == s.adapter && m.SyncRoot == s.root && m.SyncScope == s.scope &&
		m.StateFolder == s.stateFolder && m.BoardFolder == s.boardFolder && m.BoardExchange == s.boardExchange && slices.Equal(m.SyncFolders, s.folders)
}

// frozenPolling is the team file's `polling` member as SessionStart
// freezes it into the by-pid map (card 53): the seconds it sets, 0 for a
// value it leaves to the default. The zero value is the defaults.
type frozenPolling struct {
	heartbeat int
	roster    int
	// idleClose is `idle_close_hours` (card 61): nil for the default, 0
	// for off, as the team file's parser gave it.
	idleClose *int
}

// resolvePolling is the member's values, or the defaults when the team
// file has none, or none usable (which earned card 32's kind of line,
// pollingUnusableLine, already).
func resolvePolling(tf *teamfile.File) frozenPolling {
	if tf == nil || tf.Polling == nil {
		return frozenPolling{}
	}
	return frozenPolling{heartbeat: tf.Polling.HeartbeatSeconds, roster: tf.Polling.RosterSeconds, idleClose: tf.Polling.IdleCloseHours}
}

// frozenIn reports whether m already carries exactly these values: on the
// continue path a difference is a respawn reason, because the watcher
// reads them once, when it starts.
func (p frozenPolling) frozenIn(m *sessionmap.ByPID) bool {
	return m.HeartbeatSeconds == p.heartbeat && m.RosterSeconds == p.roster && sameHours(m.IdleCloseHours, p.idleClose)
}

// sameHours is equality of two optional hour values: both absent, or both
// present and equal.
func sameHours(a, b *int) bool {
	if a == nil || b == nil {
		return a == nil && b == nil
	}
	return *a == *b
}

// mapEntrypoint is the entrypoint the map carries (card 61): the one the
// identity resolved when it has the shape the map accepts, else nothing
// — a value Claude Code never sets is not worth a refused map, and an
// absent one is never idle-closed.
func mapEntrypoint(entrypoint string) string {
	if sessionmap.ValidEntrypoint(entrypoint) {
		return entrypoint
	}
	return ""
}

// The reasons the SessionStart sync line gives for a session that syncs
// nothing although its team file declares a usable `sync` member.
const (
	syncOffOption     = "the sync option is off"
	syncOffNoFolders  = "no folders listed"
	syncOffUnresolved = "the checkout's toplevel could not be resolved"
	// File sync runs in the watcher: a session with none syncs nothing.
	syncOffNoSocket  = "no watcher runs without an inbox socket"
	syncOffNoWatcher = "the watcher has not started yet"
	// syncOffNotOnPath follows the name of the program that is missing.
	syncOffNotOnPath = " is not on PATH"
)

// resolveSync decides what file sync this session runs (folder-sync plan
// §4.3) and the one line that says so after the context line. A team file
// without a `sync` member says nothing — a project that syncs nothing
// must not be told so at every start — and one whose member is unusable
// has already earned card 32's line (syncUnusableLine), so it gets no
// second. Otherwise: the option off, or nothing to sync (no folders and
// no board), is a `file sync off` line naming why; a usable member with
// folders, the team's board (card 263) or both, and the option on, freezes
// the adapter's name, the folders and the canonical toplevel (the folders
// are relative to it, teamfile.SyncConfig) and says `file sync on`. The
// board is frozen as boardPath, this machine's folder for the team's
// board under the state directory: it is the team's, not this checkout's,
// so it needs no listed folder. The caller names it after the team
// file's team_ref — the one the binding was matched against field by
// field, and so the one the session registers under and the watcher
// derives the folder's id from. An adapter that is not on PATH is still
// frozen: the caller's line says that it is missing (syncMissing), and the
// watcher looks for itself (watch/sync.go).
func (r *run) resolveSync(opts config.Options, tf *teamfile.File, cwd, boardPath, command string) (frozenSync, string) {
	switch {
	case tf == nil || tf.Sync == nil:
		return frozenSync{}, ""
	case !opts.Sync:
		return frozenSync{}, syncOffLine(syncOffOption)
	case len(tf.Sync.Folders) == 0 && !tf.Sync.Board:
		return frozenSync{}, syncOffLine(syncOffNoFolders)
	}
	root, ok := syncRoot(cwd)
	if !ok {
		r.log.Warn("session-start: sync root unresolved; file sync is off")
		return frozenSync{}, syncOffLine(syncOffUnresolved)
	}
	sync := frozenSync{adapter: tf.Sync.Adapter, folders: slices.Clone(tf.Sync.Folders), root: root, scope: syncScope(cwd)}
	if tf.Sync.State != "" {
		// The state folder is one of the listed folders or a path under
		// one (the parser saw to it), so it rides the sync of a folder the
		// adapter is handed (foldersync.Folders): its path is the root and
		// the state as written.
		sync.stateFolder = filepath.Join(root, tf.Sync.State)
	}
	if tf.Sync.Board {
		// A path the map would refuse costs the session its board, never
		// its map: the state directory is absolute and the folder's name
		// a hash, so this is belt and braces.
		if filepath.IsAbs(boardPath) && filepath.Clean(boardPath) == boardPath {
			sync.boardFolder = boardPath
		} else if len(sync.folders) == 0 {
			r.log.Warn("session-start: the board folder is not an absolute path; file sync is off")
			return frozenSync{}, syncOffLine(syncOffUnresolved)
		}
	}
	return sync, syncOnLine(len(tf.Sync.Folders), sync.boardFolder != "", tf.Sync.Adapter, command)
}

// boardPathOf is the path of a board the team file turns on, "" for a team
// without one and for a path the map would refuse.
func boardPathOf(tf *teamfile.File, path string) string {
	if tf == nil || tf.Sync == nil || !tf.Sync.Board || !filepath.IsAbs(path) || filepath.Clean(path) != path {
		return ""
	}
	return path
}

// exchangeBoard settles whether the session exchanges the team's board with
// the team's server: the team file turns the board on and the server keeps
// boards (plan 1.5). Then the session has the board's folder with the `sync`
// option off and with no folder that could be resolved as well, because no
// sync engine is what brings it, and the sync line says so. A board that
// neither the server nor file sync brings to anyone is this machine's
// alone, and the line says that instead (work item 741).
func (res *resolved) exchangeBoard(serverKeepsBoards bool, command string) {
	if !serverKeepsBoards || res.boardPath == "" {
		if res.syncMissing != "" && res.sync.boardFolder != "" {
			res.syncLine = unsharedBoardLine(res.syncMissing, res.adapter.OnServer(), command)
		}
		return
	}
	res.sync.boardFolder, res.sync.boardExchange = res.boardPath, true
	res.syncLine = servedBoardLine(res.syncLine, command)
}

// syncMissing is foldersync.Missing for a session that syncs through
// adapter, "" for one that syncs nothing.
func (r *run) syncMissing(f facts, adapter string) string {
	if adapter == "" {
		return ""
	}
	return r.deps.SyncMissing(adapter, f.stateDir, r.environ)
}

// unsharedBoardLine is the sync line of a session whose team has a board
// that nothing brings to a teammate.
func unsharedBoardLine(missing string, onServer bool, command string) string {
	return "Brigade: " + syncBoardWords(command) + " is on this machine alone, and no teammate sees it: " + foldersync.BoardNotShared(missing, onServer) + "."
}

// servedBoardLine is the sync line of a session whose board comes through
// the team's server: a line that says file sync is on names the board
// already, and one that says it is off names it here, with the command that
// lists its work items.
func servedBoardLine(line, command string) string {
	line = strings.TrimSuffix(line, ".")
	if strings.HasPrefix(line, syncOnWords) {
		return line + "; the board comes through the team's Brigade server too."
	}
	return line + "; " + syncBoardWords(command) + " comes through the team's Brigade server."
}

// syncScope is the repository's name for the folder ids (card 42):
// teamfile.RepoName of the toplevel cwd is in, the value the roster's
// REPO column shows by default. It is derived, never the
// `workspace_label` option and whatever `share_workspace_label` says:
// the id must be the same on every teammate's checkout, and it is sent
// to nobody but the sync engine. "" when the checkout has no name the
// map would take; the folders then keep their earlier ids.
func syncScope(cwd string) string {
	top, ok := teamfile.Toplevel(cwd)
	if !ok {
		return ""
	}
	if name := teamfile.RepoName(top); sessionmap.ValidSyncScope(name) {
		return name
	}
	return ""
}

// syncRoot is the canonical (symlink-free, clean, absolute) toplevel of
// the repository cwd is in — the root the team file's folders are
// relative to — or false. The map refuses anything else, and a refused
// map would cost the whole session its connection, not just its sync.
func syncRoot(cwd string) (string, bool) {
	top, ok := teamfile.Toplevel(cwd)
	if !ok {
		return "", false
	}
	root, err := teamfile.Canonicalize(top)
	if err != nil || !filepath.IsAbs(root) || filepath.Clean(root) != root {
		return "", false
	}
	return root, true
}

// syncOnLine and syncOffLine are the one SessionStart sync line (§4.3).
// The adapter is a validated name and why is one of this file's fixed
// reasons; neither carries a folder, a path or a value from the option.
// A team with a board (card 263) is told so here, with the command that
// lists its work items: the line is how a session learns the board
// exists. command is how this host's model can run brigade (commandName):
// the bare word on Claude Code, the package's path on a host whose shell
// has none on PATH (work item 432).
func syncOnLine(folders int, board bool, adapter, command string) string {
	what := strconv.Itoa(folders) + " folder(s)"
	switch {
	case board && folders == 0:
		what = syncBoardWords(command)
	case board:
		what += " and " + syncBoardWords(command)
	}
	return syncOnWords + what + " through " + attr(adapter) + "."
}

// syncOnWords is how the line of a session that syncs begins.
const syncOnWords = "Brigade: file sync on: "

// syncBoardWords is how the sync line names the team's board: by the
// feature's name, Brigade Board (work item 268), so a session whose user
// says "the brigade board" knows what is meant and which command reads it.
func syncBoardWords(command string) string {
	return "the team's Brigade Board of work items (`" + command + " work-item list`)"
}

func syncOffLine(why string) string {
	return "Brigade: file sync off (" + why + ")."
}

// The two things a session can announce a message's arrival with, as
// the session-start line names them: `message sound` (card 35) and
// `message notification` (card 36).
const (
	announceSound        = "message sound"
	announceNotification = "message notification"
)

// resolveAnnounce decides whether this session's watcher plays a sound,
// or shows a notification, as a message arrives: the option on, and a
// program this machine has (probe: the hook's SoundPlayer or Notifier
// seam). Off says nothing — the default must not be announced at every
// start — and on with a program says nothing either: the sound or the
// banner speaks for itself. On without one is one line naming why, so a
// member who set the option and gets nothing knows what to install.
// Nothing here runs a program; the reason is one of notify's fixed
// texts, never a path.
func (r *run) resolveAnnounce(on bool, probe func(string) ([]string, string), what string) (bool, string) {
	if !on {
		return false, ""
	}
	if _, why := probe(pathValue(r.environ)); why != "" {
		return false, announceOffLine(what, why)
	}
	return true, ""
}

// sayAnnounce prints the one line for a sound or a notification the
// session cannot make: the resolver's (no program), or — since both run
// in the watcher — file sync's reasons for a session that runs none.
func (r *run) sayAnnounce(f facts, on bool, line, what string, watcherRuns bool) {
	switch {
	case on && !watcherRuns && !r.canInject(f):
		r.say(announceOffLine(what, syncOffNoSocket))
	case on && !watcherRuns:
		r.say(announceOffLine(what, syncOffNoWatcher))
	case line != "":
		r.say(line)
	}
}

// announceOffLine is the one SessionStart line for a session whose
// `message_sound` or `message_notification` option is on and which
// cannot honour it.
func announceOffLine(what, why string) string {
	return "Brigade: " + what + " off (" + why + ")."
}

// soundPlayer and notifier are the production SoundPlayer and Notifier:
// notify's resolvers over notify's own PATH search — the watcher's, which
// skips a relative entry — so the hook, probing from the project
// directory, answers as the watcher will.
func soundPlayer(pathVar string) ([]string, string) {
	return notify.Sound(runtime.GOOS, func(name string) (string, bool) { return notify.LookPath(pathVar, name) }, notify.Exists)
}

func notifier(pathVar string) ([]string, string) {
	return notify.Banner(runtime.GOOS, func(name string) (string, bool) { return notify.LookPath(pathVar, name) })
}

// pathValue is the PATH value of environ, last occurrence winning (and
// whichever case Windows spelt it in).
func pathValue(environ []string) string {
	return adapterkit.Getenv(environ, "PATH")
}

// resolveTeam runs steps 1-3: discovery, the pin gate, the binding gate.
// A false return means the session does not attach; whether a line was
// printed depends on which gate said no (no file at all says nothing). A
// pin that does not match the file is the drift line, with one exception:
// a team that moved to another backend on its administrator's record is
// followed there (followMove), and the gates go on against the new pin.
// A pin that matches because a follow outside a session's start wrote it
// earns that follow's line here (tellFollowed).
func (r *run) resolveTeam(ctx context.Context, f facts, opts config.Options, in input) (tf *teamfile.File, key, checkout string, ok bool) {
	var err error
	path, found := teamfile.Discover(in.Cwd)
	if !found {
		r.log.Debug("no team file discovered; Brigade stays off")
		return nil, "", "", false
	}
	tf, err = teamfile.Parse(path)
	if err != nil {
		r.fileRefused = teamFileLine(err)
		r.fail("session-start: team file", err, r.fileRefused)
		return nil, "", "", false
	}
	canon, err := teamfile.Canonicalize(filepath.Dir(path))
	if err != nil {
		r.fail("session-start: canonicalize checkout", err, r.joinIn(f, notConnected(protocol.CodeConfig)))
		return nil, "", "", false
	}
	pin, pinned, err := teamstore.LookupPin(opts.ConfigDir, canon)
	if err != nil {
		r.fail("session-start: pin store", err, r.joinIn(f, notConnectedFor(err)))
		return nil, "", "", false
	}
	if !pinned {
		r.log.Debug("no pin for this checkout", slog.String("canonical", canon))
		r.say(notJoinedLine(tf.TeamName, r.commandName(f)))
		return nil, "", "", false
	}
	if pin.Matches(tf) {
		// The checkout is where its team file says: what an earlier follow
		// left for its prompts, of a backend the file named then, is nothing
		// to say of it now, and would be said falsely the next time the file
		// names that backend (work item 341).
		r.dropNotFollowedMark(f.stateDir, opts.ConfigDir, canon)
		// A follow that ran outside a session's start had nobody to tell:
		// the first hook of the checkout after it says its line.
		r.tellFollowed(f, opts, tf, canon, pin)
	} else if !r.followMove(ctx, f, in, opts, tf, canon, pin) {
		// The drift line deliberately echoes NOTHING from the file: the
		// file in front of us is unconsented input until a human reviews
		// the change in a terminal, or until the backend the member joined
		// says the team went where the file says (followMove).
		// A prompt that finds a follow at work says nothing here: the file may
		// be vouched for before the next one (work item 594).
		if r.followAtWork {
			return nil, "", "", false
		}
		// Two answers of the follow have a line of their own: the two
		// backends each record that the team moved to the other, and the one
		// the team moved to did not answer. Where a line names a command it
		// names it as this host's model can run it: the bare word is on no
		// PATH of a Muse Code, Codex CLI or Grok Build session's shell (work
		// item 359; the lines that ask for a command got this in work item 249
		// and these, which answer a refusal, were left).
		line := r.commandIn(f, notFollowedLine(r.notFollowed))
		r.fileRefused = line
		r.say(line)
		return nil, "", "", false
	}
	key = teamstore.Key(tf.Adapter, tf.URL, tf.TeamRef)
	binding, err := teamstore.LoadBinding(opts.ConfigDir, key)
	if err != nil {
		r.log.Debug("no binding for the pinned team", log.Err(err))
		r.say(notJoinedLine(tf.TeamName, r.commandName(f)))
		return nil, "", "", false
	}
	if err := teamstore.VerifyBinding(binding, tf); err != nil {
		r.fail("session-start: binding mismatch", err, notJoinedLine(tf.TeamName, r.commandName(f)))
		return nil, "", "", false
	}
	return tf, key, canon, true
}

// followMove follows the team to the backend the team file names, when
// the backend this checkout's pin names holds the administrator's record
// of exactly that move (work item 273, ADR 0003; internal/harness/teammove,
// which is where the comparison and the store's one hook-reached writer
// live). It reports whether the pin now matches the file, and says the one
// line of a follow before any other. Nothing is asked of any backend
// unless the file names the SAME team at another backend, the option
// follow_team_move is on, and the session names no adapter command of its
// own: a session that does has one adapter for everything, and a follow
// asks two. A session's start follows here, in its own run. The prompt
// hook's registration retry, which runs the same resolution in a few
// seconds, does not: it starts the follow as a child (followAtPrompt, work
// item 327, ADR 0008), and a later prompt finds the pin the child wrote.
// Every other outcome is silence here and the
// drift line in the caller, with the reason in the log and never in a
// line: the file is unconsented input, and why it was not followed is the
// member's to read in their own terminal.
func (r *run) followMove(ctx context.Context, f facts, in input, opts config.Options, tf *teamfile.File, canon string, pin *teamstore.Pin) bool {
	if !teammove.Candidate(pin, tf) {
		return false
	}
	if opts.FollowTeamMoveWarning != "" {
		r.say(opts.FollowTeamMoveWarning)
	}
	if !followAllowed(opts) {
		r.log.Info("the team file names another backend for this team; this run does not follow a move",
			slog.Bool("follow_team_move", opts.FollowTeamMove), slog.Bool("adapter_command", opts.AdapterCommand != ""))
		return false
	}
	if !r.starting {
		if f.host.StaysOnMove() {
			// Grok Build discards what a prompt hook prints, so a session
			// there could not be told that it followed: it follows when it
			// starts.
			return false
		}
		return r.followAtPrompt(ctx, f, in, opts, tf, canon)
	}
	// What a child left for the prompts, that nothing vouched for the file, is
	// taken away before this start asks again: nothing but the store's lock
	// shows a start's follow to a prompt, and it asks its adapter who it is
	// before it takes that (work item 594).
	if mark, marked := readFollowedMark(config.MoveNotFollowedMark(f.stateDir, opts.ConfigDir, canon), teamstore.Key(tf.Adapter, tf.URL, tf.TeamRef)); marked && mark.Reason == unvouched {
		r.dropNotFollowedMark(f.stateDir, opts.ConfigDir, canon)
	}
	out, err := teammove.Follow(ctx, teammove.Inputs{
		ConfigDir: opts.ConfigDir, Checkout: canon, File: tf, Pin: pin,
		Client: r.moveClient(opts.ConfigDir, f.stateDir),
		Now:    r.deps.Now, Log: r.log,
	})
	// Why it did not follow is left for the session's next prompt where the
	// prompt has the same line to say, the two backends naming each other
	// included, and taken back by any other outcome that learned something:
	// a start that follows leaves nothing of what an earlier follow said.
	r.markNotFollowed(f.stateDir, opts.ConfigDir, canon, teamstore.Key(tf.Adapter, tf.URL, tf.TeamRef), out, false)
	if !out.Followed {
		attrs := []any{slog.String("reason", out.Reason)}
		if err != nil {
			attrs = append(attrs, log.Err(err))
		}
		r.log.Info("the team file names another backend for this team, and the move was not followed", attrs...)
		// A start says what its own follow found. One that could not ask (the
		// lock was held, or the backend the member joined did not answer) has
		// a reason with no line of its own, and says the drift line, which
		// names `brigade team join`: where that backend is gone for good,
		// which is how a migration ends, the join is the only way in, and a
		// start that said what an earlier follow had left said it with no
		// end (work item 341). The mark stays for the checkout's prompts.
		r.notFollowed = out.Reason
		if out.Reason == teammove.ReasonRejoinRefused && !r.refusalUntold(f, opts, teamstore.Key(tf.Adapter, tf.URL, tf.TeamRef)) {
			// The member was told of this refusal already, by this start's
			// like or by a prompt: this one says what a team file nobody
			// followed is told.
			r.notFollowed = ""
		}
		return false
	}
	r.log.Info("followed the team's recorded move", slog.Bool("joined", out.Joined))
	// This start's line is the member's only word of how the machine got in.
	// When a child that a prompt started made the join, and this follow found
	// the membership there (it completed a child that was stopped before its
	// pin, or the child wrote the pin while this one waited for the lock),
	// the child's mark is what says that the ticket was used, as it does for
	// a child that completes another (leaveFollowedMark).
	joined := out.Joined
	if mark, marked := readFollowedMark(config.MoveFollowedMark(f.stateDir, opts.ConfigDir, canon), teamstore.Key(tf.Adapter, tf.URL, tf.TeamRef)); marked && mark.Joined {
		joined = true
	}
	r.sayFollowed(followedLine(tf, pin, joined, r.commandName(f)), canon)
	// This start said the line: nothing is left for a later hook to say.
	r.dropFollowedMark(f, opts, canon)
	return true
}

// followAllowed reports whether the member's options let a session follow
// a move: the option follow_team_move is on, and the session does not name
// its adapter itself.
func followAllowed(opts config.Options) bool {
	return opts.FollowTeamMove && opts.AdapterCommand == ""
}

// moveClient builds the adapter clients of a follow: by the adapter's
// NAME, strictly user-side, as a terminal join resolves one (adapters.json,
// or a bundled adapter), for the member's store configDir.
func (r *run) moveClient(configDir, stateDir string) func(name, profile string) (teammove.Caller, error) {
	return func(name, profile string) (teammove.Caller, error) {
		adapter, err := config.ResolveAdapter(config.Options{}, configDir, name)
		if err != nil {
			return nil, err
		}
		return r.client(adapter, profile, configDir, stateDir), nil
	}
}

// frameInstruction resolves the frame's instruction paragraph (P5-12): the
// named level of the frame option, or — when frame_file is set, which wins
// — the user's own clause read ONCE, here, through r.deps.ReadFile, folded
// to one line and checked. The result is frozen into the by-pid map; the
// watcher and the prompt-hook poll never re-read the file, so a file
// swapped after SessionStart changes nothing until the next SessionStart
// (a new session, /clear, /reload-plugins). Every failure is `config` with
// its own details.reason; the path is never part of any error.
func (r *run) frameInstruction(opts config.Options) (frame.Instruction, error) {
	if opts.FrameFile == "" {
		return frame.Instruction{Level: opts.Frame}, nil
	}
	folded, err := readClause(opts.FrameFile, r.deps.ReadFile)
	if err != nil {
		return frame.Instruction{}, err
	}
	return frame.Instruction{Level: frame.LevelCustom, Custom: folded}, nil
}

// readClause applies rules 3-7 of the P5-12 brief to a frame_file: an
// existing regular file (a directory, a FIFO or a device is refused before
// any open, so nothing can block the hook), within frame.MaxCustomBytes
// (checked on the size before the read and on the bytes after it), valid
// UTF-8, then frame.FoldClause and frame.CheckClause. A symlink is
// followed: the path is the user's own setting.
func readClause(path string, readFile func(string) ([]byte, error)) (string, error) {
	fi, err := os.Stat(path)
	switch {
	case err != nil:
		return "", frameFileErr(frame.ReasonFileUnreadable, "frame_file does not exist or cannot be read")
	case !fi.Mode().IsRegular():
		return "", frameFileErr(frame.ReasonFileUnreadable, "frame_file is not a regular file")
	case fi.Size() > frame.MaxCustomBytes:
		return "", frameFileErr(frame.ReasonFileTooLarge, "frame_file must be at most 4096 bytes")
	}
	data, err := readFile(path)
	if err != nil {
		return "", frameFileErr(frame.ReasonFileUnreadable, "frame_file does not exist or cannot be read")
	}
	if len(data) > frame.MaxCustomBytes {
		return "", frameFileErr(frame.ReasonFileTooLarge, "frame_file must be at most 4096 bytes")
	}
	if !utf8.Valid(data) {
		return "", frameFileErr(frame.ReasonFileNotUTF8, "frame_file must be UTF-8 text")
	}
	folded := frame.FoldClause(string(data))
	if err := frame.CheckClause(folded); err != nil {
		return "", err
	}
	return folded, nil
}

// frameFileErr is the `config` failure for a frame_file the hook could not
// use; fixed text, never the path.
func frameFileErr(reason, message string) *protocol.Error {
	return &protocol.Error{
		Code:    protocol.CodeConfig,
		Message: message,
		Details: map[string]string{"option": "frame_file", "reason": reason},
	}
}

// adapterArgv is the map's adapter_command: the resolved argv prefix, []
// for the bundled Supabase adapter, or the one-element marker of the
// bundled `rest` adapter (Adapter.Encode's array, kept as a slice).
func adapterArgv(a config.Adapter) ([]string, error) {
	if a.Bundled {
		return a.Command(), nil
	}
	if err := sessionmap.CheckAdapterCommand(a.Argv); err != nil {
		return nil, err
	}
	return a.Command(), nil
}

// existingMap reads this pid's by-pid map; a missing or refused map is
// nil (a refused one is overwritten by the registration that follows, so
// a planted map never survives a SessionStart).
func (r *run) existingMap(store sessionmap.Store, pid int) *sessionmap.ByPID {
	m, err := store.ReadByPID(pid)
	if err != nil {
		if !errors.Is(err, fs.ErrNotExist) {
			r.log.Warn("existing session map refused; it will be replaced", log.Err(err))
		}
		return nil
	}
	return m
}

// checkPidfile judges this pid's watcher pidfile; an unreadable file is
// logged and treated as none (the watcher's own guard decides what to do
// with it).
func (r *run) checkPidfile(f facts) pidfile.Verdict {
	v, err := pidfile.Check(pidfile.Path(f.stateDir, f.pid), r.deps.Lookup)
	if err != nil {
		r.log.Warn("watcher pidfile unreadable", log.Err(err))
		return pidfile.Verdict{}
	}
	return v
}

// heartbeat sends the current name, activity and inbound policy for a
// session that continues (WatchRequestTimeout). With blankDoing it also
// carries session_description "" — how a conversation switch and an
// opt-out retract the doing line (card 25, plan 5.3). The verdict is
// connect's (blankDoingLine): this function sees neither the document nor
// the existing map, and the member is otherwise absent, never "".
func (r *run) heartbeat(ctx context.Context, res resolved, sessionID, inbound string, blankDoing bool) error {
	hctx, cancel := context.WithTimeout(ctx, adapterclient.WatchRequestTimeout)
	defer cancel()
	name, activity := res.id.name, res.id.activity
	// brigade_version rides this heartbeat too (C-46): a session that
	// continues is exactly the case a plugin update produces — the hook is
	// the first process of the new binary to reach the backend, before the
	// replaced watcher's first heartbeat — so the roster learns here.
	// sync_peer rides it when the hook knows one (C-47); absent, the stored
	// peer stands (4.4.4).
	hb := &protocol.HeartbeatRequest{
		Activity:       &activity,
		SessionName:    &name,
		Inbound:        &inbound,
		BrigadeVersion: r.deps.BrigadeVersion(),
		SyncPeer:       r.deps.SyncPeer(),
	}
	if blankDoing {
		none := ""
		hb.SessionDescription = &none
	}
	_, err := res.client.Heartbeat(hctx, sessionID, hb)
	// Logged after the answer, so the line reports a blank that landed,
	// not one that was asked for: a failed heartbeat leaves the old
	// sentence standing (plan 8), and nothing retries it.
	if err == nil && blankDoing {
		r.log.Debug("doing line blanked at session start")
	}
	return err
}

// register runs `session register` (RegisterTimeout) and, when the resume
// hint is refused with not_found or conflict (session_live, 4.5.8),
// registers again without it. A session whose process is known to have ended is
// live only for the server, which has not heard it yet: it is closed there and
// resumed.
func (r *run) register(ctx context.Context, c *adapterclient.Client, reg *protocol.SessionRegistration, ended bool) (*adapterclient.RegisterResult, error) {
	try := func() (*adapterclient.RegisterResult, error) {
		rctx, cancel := context.WithTimeout(ctx, adapterclient.RegisterTimeout)
		defer cancel()
		return c.Register(rctx, reg)
	}
	result, err := try()
	if ended && reg.Resume != nil && isCode(err, protocol.CodeConflict) {
		cctx, cancel := context.WithTimeout(ctx, adapterclient.RegisterTimeout)
		_, cerr := c.Close(cctx, reg.Resume.SessionID)
		cancel()
		if cerr == nil {
			result, err = try()
		}
	}
	if err == nil || reg.Resume == nil || !isCode(err, protocol.CodeNotFound, protocol.CodeConflict) {
		return result, err
	}
	r.log.Info("resume hint refused; registering a fresh session", log.Err(err))
	reg.Resume = nil
	return try()
}

// resumeHint is the `resume.session_id` of the registration (3.7, E0-5
// (f)): the by-native entry for this native id (any source), else the
// one of the conversation that this Muse Code process cleared, else the
// session this pid's own map named (its watcher died, or the server said
// the session was gone); skipped when a live pidfile of ANOTHER pid names
// that session, because the original process is still running. An id is a
// hint only to the backend that issued it: a by-native entry written under
// another team key, which is what a team that moved leaves behind, is not
// offered (work item 327), and the caller offers none at all for a map
// that names another key. ended says that the process which had the session on
// this machine is known to be gone, or in Muse Code that nothing here has it (isFree), and request is the member's wish to hold or
// refuse that a cleared conversation of this process had.
func (r *run) resumeHint(f facts, in input, store sessionmap.Store, existing *sessionmap.ByPID, teamKey string) (ref *protocol.ResumeRef, ended bool, request string) {
	if f.host.BindsReceiver() && in.Source != "load" {
		return nil, false, ""
	}
	hint := ""
	if bn, err := store.ReadByNative(in.SessionID); err == nil && bn.BrigadeSessionID != "" && (bn.TeamKey == "" || bn.TeamKey == teamKey) {
		hint = bn.BrigadeSessionID
	} else if existing != nil {
		hint = existing.BrigadeSessionID
	} else if f.host.History() == config.HistoryDatedStore {
		// Muse Code tells of a /clear as of a session's end, which took the map away,
		// and runs this hook at the new conversation's first prompt, under an id that
		// nothing knows. The session is the one of the conversation before, with what
		// waits in its inbox (work item 733).
		for _, id := range watch.MuseConversationsBefore(r.environ, in.SessionID) {
			if bn, err := store.ReadByNative(id); err == nil && bn.BrigadeSessionID != "" && (bn.TeamKey == "" || bn.TeamKey == teamKey) {
				hint = bn.BrigadeSessionID
				if bn.RequestPID == f.pid {
					request = bn.InboundRequest
				}
				break
			}
		}
	}
	if hint == "" {
		return nil, false, ""
	}
	ended = r.leftByEnded(f, store, hint)
	other, ok := r.otherLiveWatcher(f, hint)
	for try := 0; ok && try < 2 && r.hostEnded(f, store, other.hostPID); try++ {
		// The session was killed and resumed at once: the watcher of the process
		// that is gone is about to notice it. What waits for that session would
		// wait for ever if this start took another one.
		previous := f
		previous.pid = other.hostPID
		r.stopWatcher(other.entry, previous)
		ended = true
		other, ok = r.otherLiveWatcher(f, hint)
	}
	if ok {
		r.log.Info("resume hint skipped: another live watcher serves that session", slog.Int("watcher_pid", other.entry.PID))
		return nil, false, request
	}
	// This process may have left that conversation a moment ago, by a /clear or on
	// the way back to it. Its watcher was told to stop, and the server may not have
	// heard it yet.
	if existing == nil && f.host.History() == config.HistoryDatedStore {
		ended = ended || r.isFree(f, store, hint)
	}
	return &protocol.ResumeRef{SessionID: hint}, ended, request
}

// otherLiveWatcher reports whether a live pidfile of a pid other than f.pid
// names sessionID, and which watcher pid holds it.
func (r *run) otherLiveWatcher(f facts, sessionID string) (liveWatcher, bool) {
	dir := filepath.Dir(pidfile.Path(f.stateDir, f.pid))
	entries, err := os.ReadDir(dir)
	if err != nil {
		return liveWatcher{}, false
	}
	for _, e := range entries {
		name := e.Name()
		if e.IsDir() || !strings.HasSuffix(name, ".json") {
			continue
		}
		pid, perr := strconv.Atoi(strings.TrimSuffix(name, ".json"))
		if perr != nil || pid <= 0 || pid == f.pid {
			continue
		}
		v, cerr := pidfile.Check(filepath.Join(dir, name), r.deps.Lookup)
		if cerr == nil && v.Found && v.Alive && v.Entry.BrigadeSessionID == sessionID {
			return liveWatcher{hostPID: pid, entry: v.Entry}, true
		}
	}
	return liveWatcher{}, false
}

// A liveWatcher is a running watcher and the pid of the by-pid map it serves.
type liveWatcher struct {
	hostPID int
	entry   pidfile.Entry
}

// hostEnded reports whether the host process behind another by-pid map is gone.
// What cannot be told is not gone.
func (r *run) hostEnded(f facts, store sessionmap.Store, pid int) bool {
	m, err := store.ReadByPID(pid)
	switch {
	case err == nil && m.HostProcessPID > 0:
		pid = m.HostProcessPID
	case err != nil && f.hostProcessPID > 0:
		return false // the map's name is a thread's or a conversation's there, and no process
	}
	info, err := r.deps.Lookup(pid)
	return err == nil && (!info.Exists || info.Zombie)
}

// leftByEnded reports whether by-pid maps still name the session and the
// process of each is gone: it was killed together with its watcher, which would
// have removed the map. A map that was written where process numbers mean other
// processes (another machine, a container) says nothing of that here, and
// neither does one from before a map said where it was written.
func (r *run) leftByEnded(f facts, store sessionmap.Store, sessionID string) bool {
	here := r.deps.PIDSpace()
	maps := othersOf(f, store, sessionID)
	for _, m := range maps {
		if here == "" || m.PIDSpace != here || !r.hostEnded(f, store, m.ClaudePID) {
			return false
		}
	}
	return len(maps) > 0
}

// isTaken reports whether a process that runs has the session by now.
func (r *run) isTaken(f facts, store sessionmap.Store, sessionID string) bool {
	if _, ok := r.otherLiveWatcher(f, sessionID); ok {
		return true
	}
	return slices.ContainsFunc(othersOf(f, store, sessionID), func(m *sessionmap.ByPID) bool {
		return !r.hostEnded(f, store, m.ClaudePID)
	})
}

// isFree reports whether nothing on this machine's record has the session: no
// process that runs, and no map that was written where process numbers mean other
// processes, of which nothing can be said here.
func (r *run) isFree(f facts, store sessionmap.Store, sessionID string) bool {
	here := r.deps.PIDSpace()
	return !r.isTaken(f, store, sessionID) && !slices.ContainsFunc(othersOf(f, store, sessionID), func(m *sessionmap.ByPID) bool {
		return here == "" || m.PIDSpace != here
	})
}

// othersOf are the by-pid maps that name the session, but for the one of the
// process that this start is of. Where a map is keyed by the conversation, that
// one is another process's when it names another.
func othersOf(f facts, store sessionmap.Store, sessionID string) []*sessionmap.ByPID {
	entries, _ := os.ReadDir(store.ByPIDDir())
	var maps []*sessionmap.ByPID
	for _, e := range entries {
		name, ok := strings.CutSuffix(e.Name(), ".json")
		pid, err := strconv.Atoi(name)
		if !ok || err != nil || pid <= 0 {
			continue
		}
		m, err := store.ReadByPID(pid)
		if err != nil || m.BrigadeSessionID != sessionID || pid == f.pid && m.HostProcessPID == f.hostProcessPID {
			continue
		}
		maps = append(maps, m)
	}
	return maps
}

// resumeGate lets one start at a time take over the session of a process that
// is gone. The caller holds it until its map is written.
func (r *run) resumeGate(ctx context.Context, f facts) (release func(), ok bool) {
	wait := adapterclient.RegisterTimeout
	if deadline, has := ctx.Deadline(); has {
		wait = min(wait, time.Until(deadline)/2)
	}
	dir := filepath.Join(f.stateDir, "state")
	if err := adapterkit.MkdirPrivate(dir); err != nil {
		return func() {}, false
	}
	lock, err := adapterkit.LockFile(filepath.Join(dir, "resume.lock"), wait)
	if err != nil {
		r.log.Info("another start has not finished taking over a session", log.Err(err))
		return func() {}, false
	}
	return func() { _ = lock.Unlock() }, true
}

func (r *run) takeOverGrok(f facts, m *sessionmap.ByPID) {
	if err := inbound.TakeOverGrokSinks(f.stateDir, m.BrigadeSessionID, m.Grok.Incarnation); err != nil {
		r.log.Warn("unread messages of an ended Grok process were not all taken over", log.Err(err))
	}
}

// buildMap assembles the by-pid map from the resolved values (3.2). It
// carries the RESOLVED profile, config dir, adapter command, frame
// instruction (the level, and the folded text only under custom) and
// doing mode (one of five words, card 25), never a raw option, never the
// frame_file path, never a settings rule, and never the token. The
// transcript path is the document's own (absolute, else none): /clear
// re-fires SessionStart with a new native session and a new transcript,
// and this rewrite is how the watcher learns of it.
func (r *run) buildMap(f facts, in input, res resolved, sessionID, teamRef, teamName string, registeredAt, now time.Time) *sessionmap.ByPID {
	harness, model := "", ""
	if f.pointed() {
		// The harness member is written for the pointed hosts only: an
		// absent member reads as claude-code, so every map from before card
		// 88 is a Claude map. The model is the document's, folded and
		// sanitised to an attribute (the wire's `model` member is one).
		harness = string(f.host)
		model = protocol.SanitizeAttribute(oneLine(in.Model, 64))
	}
	m := &sessionmap.ByPID{
		Harness:                harness,
		Model:                  model,
		HostProcessPID:         f.hostProcessPID,
		PIDSpace:               r.deps.PIDSpace(),
		ClaudePID:              f.pid,
		ClaudeSessionID:        in.SessionID,
		BrigadeSessionID:       sessionID,
		TeamRef:                teamRef,
		TeamName:               teamName,
		SessionName:            res.id.name,
		WorkspaceLabel:         res.workspaceLabel,
		LabelOption:            res.opts.Label,
		DoingMode:              res.doingMode,
		PermissionMode:         in.PermissionMode,
		NonInteractive:         res.id.nonInteractive,
		Inbound:                res.dec.Policy.String(),
		InboundDecided:         res.dec.Policy.String(),
		FrameLevel:             string(res.instruction.Level),
		FrameText:              res.instruction.Custom,
		SocketPath:             f.socket,
		TranscriptPath:         transcriptPath(in),
		TeamKey:                res.teamKey,
		ConfigDir:              res.opts.ConfigDir,
		Checkout:               res.checkout,
		AdapterCommand:         res.argv,
		PluginBin:              f.pluginBin,
		SyncAdapter:            res.sync.adapter,
		SyncFolders:            res.sync.folders,
		SyncRoot:               res.sync.root,
		SyncScope:              res.sync.scope,
		StateFolder:            res.sync.stateFolder,
		BoardFolder:            res.sync.boardFolder,
		BoardExchange:          res.sync.boardExchange,
		MessageSound:           res.messageSound,
		MessageNotification:    res.messageNotification,
		MessageIntervalSeconds: int(res.opts.MessageInterval / time.Second),
		HeartbeatSeconds:       res.polling.heartbeat,
		RosterSeconds:          res.polling.roster,
		IdleCloseHours:         res.polling.idleClose,
		Entrypoint:             mapEntrypoint(res.id.entrypoint),
		HarnessVersion:         res.id.harnessVersion,
		RegisteredAt:           registeredAt,
		UpdatedAt:              now,
	}
	if f.host.BindsReceiver() {
		info, _ := r.grokProcess()
		m.Model, m.TranscriptPath = "", ""
		m.Grok = &sessionmap.GrokReceiver{Cwd: in.Cwd, LaunchCwd: in.launchCwd, ProcessStart: info.StartToken, Incarnation: in.grokIncarnation, MonitorState: "unarmed", Strict: res.opts.GrokStrict}
	}
	return m
}

// finish writes the maps (the by-pid map is rewritten on every
// SessionStart), runs the shadowing check and the weekly prune, and prints
// the context line with the policy warnings and the team-file notes.
// watcherRuns says whether a watcher serves the session now — spawned by
// this SessionStart, or live and kept — because file sync runs in the
// watcher: without one the sync line says off, whatever was resolved.
func (r *run) finish(ctx context.Context, f facts, in input, res resolved, m *sessionmap.ByPID, now time.Time, watcherRuns bool) {
	if err := res.store.WriteByPID(m); err != nil {
		r.fail("session-start: session map not written", err, r.joinIn(f, notConnected(protocol.CodeConfig)))
		return
	}
	r.writeByNative(res.store, in.SessionID, m, now)
	r.writeByHost(f, res.store, in.SessionID, m, now)
	// The session's state entry (card 162): written once the map is, so
	// a command run in the session finds the folder the map names.
	r.stateStart(ctx, f, res.opts, m, now)
	warnings := append([]string{}, res.dec.Warnings...)
	if r.optionsWarning != "" {
		warnings = append(warnings, r.optionsWarning)
	}
	if res.opts.FrameWarning != "" {
		warnings = append(warnings, res.opts.FrameWarning)
	}
	if path, ok := r.shadowing(f); ok {
		warnings = append(warnings, shadowLine(path))
	}
	// Card 32: what the opened team file ignored, and a sync member it
	// could not use — both after consent only, and neither stops the
	// session connecting.
	warnings = append(warnings, teamFileNotes(res.teamFile)...)
	r.pruneCache(f, now)
	r.sayContext(f, m)
	if line := res.syncLine; line != "" {
		if res.sync.adapter != "" && !watcherRuns && res.syncMissing == "" {
			line = syncOffLine(syncOffNoWatcher)
			if !r.canInject(f) {
				line = syncOffLine(syncOffNoSocket)
			}
			if res.sync.boardExchange {
				line = servedBoardLine(line, r.commandName(f))
			}
		}
		r.say(line)
	}
	// The sound and the notification run in the watcher, as file sync
	// does: a session with none says so with the same reasons (cards 35
	// and 36).
	r.sayAnnounce(f, res.messageSound, res.soundLine, announceSound, watcherRuns)
	r.sayAnnounce(f, res.messageNotification, res.notificationLine, announceNotification, watcherRuns)
	if res.opts.SyncWarning != "" {
		warnings = append(warnings, res.opts.SyncWarning)
	}
	if res.opts.MessageSoundWarning != "" {
		warnings = append(warnings, res.opts.MessageSoundWarning)
	}
	if res.opts.MessageNotificationWarning != "" {
		warnings = append(warnings, res.opts.MessageNotificationWarning)
	}
	if res.opts.MessageIntervalWarning != "" {
		warnings = append(warnings, res.opts.MessageIntervalWarning)
	}
	// The end-of-turn ask's option (work item 439): its line was written
	// with the option (card 162) and said by nothing, so a value that is
	// neither word switched the ask off without a word.
	if res.opts.StatusWarning != "" {
		warnings = append(warnings, res.opts.StatusWarning)
	}
	// Said at every start, as each option's is, and not only on the day a
	// team moves: a member who misspelt the option should learn it before
	// the day it matters (work item 273).
	if res.opts.FollowTeamMoveWarning != "" {
		warnings = append(warnings, res.opts.FollowTeamMoveWarning)
	}
	if res.opts.GrokStrictWarning != "" && f.host.BindsReceiver() {
		warnings = append(warnings, res.opts.GrokStrictWarning)
	}
	if f.host.Delivery() == config.DeliverNextCall {
		if _, warn := config.AntigravityWakeEnabled(r.environ, r.deps.ReadFile); warn != "" {
			warnings = append(warnings, warn)
		}
	}
	// The same for the option that keeps `team move` out of a session
	// (work item 328, ADR 0007).
	if res.opts.TeamMoveInSessionWarning != "" {
		warnings = append(warnings, res.opts.TeamMoveInSessionWarning)
	}
	for _, w := range warnings {
		r.say(w)
	}
	if !r.moving {
		// A start said the session's context line: the notice of a move
		// whose hook was stopped has nothing left to tell.
		r.dropMovedNotice(f)
	}
}

// sayContext says the context line of the session m describes and, after
// it, the host's own line: Grok Build's monitor state, Muse Code's arming
// line, Codex CLI's line of how a message arrives. It is what every start
// that leaves a session attached says first, whether it registered the
// session, continued it or kept it where it is.
func (r *run) sayContext(f facts, m *sessionmap.ByPID) {
	r.say(r.startLineIn(f, m.SessionName, m.BrigadeSessionID, m.TeamName, m.Inbound))
	// What follows the start line says how a message reaches the model in
	// this host, so it goes by the host's delivery.
	switch f.host.Delivery() {
	case config.DeliverPagedSink:
		state := "unverified"
		if m.Grok != nil {
			switch m.Grok.MonitorState {
			case "unarmed", "arming-attempted", "unverified", "paused", "armed":
				state = m.Grok.MonitorState
			}
		}
		r.say("Brigade: monitor " + state + " (last local observation). If unarmed, setup follows the first completed turn; use /brigade:team-messaging for status or explicit retry. Startup notices are UI-only. Local backlog may already be locally ACKed.")
	case config.DeliverFollowedSink:
		// The monitor is what makes a Muse session a peer (card 88): the
		// arming line follows the context line on every SessionStart but
		// compact, because a resume starts a new process and the old
		// monitor died with the old one.
		r.say(armLine(r.commandName(f)))
	case config.DeliverQueue:
		// Nothing to arm on Codex (card 107): the line says how a message
		// arrives and where the command is.
		r.say(codexLine(r.commandName(f)))
	case config.DeliverNextCall:
		r.sayNextCall(r.commandName(f))
	case config.DeliverSocket:
	}
}

// retirePointer removes the by-host pointer of the thread this host pid
// served BEFORE this SessionStart, when the document names another (card
// 107): Codex's `/new` opens a new thread in the same TUI, whose
// SessionStart fires at the new chat's first prompt while the old thread
// keeps accepting rows unseen, so a stale pointer would let a command in
// the old thread's shell act as this session. The map is rewritten with
// the new id by the same SessionStart; this removes the old road to it.
func (r *run) retirePointer(f facts, store sessionmap.Store, existing *sessionmap.ByPID, in input) {
	if !f.pointed() || existing == nil || existing.ClaudeSessionID == "" || existing.ClaudeSessionID == in.SessionID {
		return
	}
	if f.host.BindsReceiver() {
		p, err := store.ReadByHost(string(f.host), existing.ClaudeSessionID)
		if err != nil || p.HostPID != existing.ClaudePID || p.BrigadeSessionID != existing.BrigadeSessionID {
			return
		}
	}
	if err := store.DeleteByHost(string(f.host), existing.ClaudeSessionID); err != nil {
		r.log.Debug("the previous thread's pointer was not removed", log.Err(err))
		return
	}
	if f.host.BindsReceiver() {
		_ = store.DeleteStartPointer(string(f.host), existing.ClaudeSessionID)
	}
	r.log.Info("retired the pointer of the previous native session of this process")
}

// writeByHost records the by-host pointer of a pointed-host session (Muse
// Code, card 88; Codex CLI, card 107): native id → host pid and Brigade
// session, so a command in the model's shell, which knows the native id
// and not the pid, finds the map. Nothing on Claude Code, where CLAUDE_PID
// is in the shell.
func (r *run) writeByHost(f facts, store sessionmap.Store, nativeID string, m *sessionmap.ByPID, now time.Time) {
	if !f.pointed() || nativeID == "" {
		return
	}
	err := store.WriteByHost(string(f.host), nativeID, &sessionmap.ByHost{
		HostPID:          f.pid,
		BrigadeSessionID: m.BrigadeSessionID,
		UpdatedAt:        now,
	})
	if err != nil {
		r.log.Warn("by-host pointer not written", log.Err(err))
	}
}

// writeByNative records the resume hint for this native id, overwriting
// any previous entry (a native id recurs, E0-5 item 6). An id that is not
// a safe path component is skipped with a log line.
func (r *run) writeByNative(store sessionmap.Store, nativeID string, m *sessionmap.ByPID, now time.Time) {
	if nativeID == "" {
		return
	}
	err := store.WriteByNative(nativeID, &sessionmap.ByNative{
		BrigadeSessionID: m.BrigadeSessionID,
		TeamRef:          m.TeamRef,
		TeamKey:          m.TeamKey,
		SessionName:      m.SessionName,
		UpdatedAt:        now,
	})
	if err != nil {
		r.log.Warn("by-native map not written", log.Err(err))
	}
}

// shadowing reports a `brigade` on the hook's own PATH that is not the
// plugin's bootstrap (E0-8 (e): the plugin's bin/ is appended LAST to the
// Bash tool's PATH, so any other one wins there).
func (r *run) shadowing(f facts) (string, bool) {
	found, ok := r.deps.LookPath(pathValue(r.environ), "brigade")
	if !ok {
		return "", false
	}
	// Fail closed when the plugin's own path is unknown (CLAUDE_PLUGIN_ROOT
	// unset or relative): without it the guard below cannot tell the
	// plugin's bootstrap from a shadow, and a warning that names the
	// plugin's bin/brigade would put the absolute path back in front of the
	// model — the form P5-13 removed from the context line (F1).
	if f.pluginBin == "" || samePath(found, f.pluginBin) {
		return "", false
	}
	return found, true
}

// samePath reports whether two paths name the same file after symlinks.
func samePath(a, b string) bool {
	ra, err := filepath.EvalSymlinks(a)
	if err != nil {
		ra = filepath.Clean(a)
	}
	rb, err := filepath.EvalSymlinks(b)
	if err != nil {
		rb = filepath.Clean(b)
	}
	return ra == rb
}

// lookPath searches pathVar (a PATH value) for an executable regular file
// named name, exactly as a shell would, and returns the first hit.
func lookPath(pathVar, name string) (string, bool) {
	for _, dir := range filepath.SplitList(pathVar) {
		if dir == "" {
			dir = "."
		}
		p := filepath.Join(dir, name)
		fi, err := os.Stat(p)
		if err != nil || !adapterkit.IsExecutable(fi) {
			continue
		}
		if abs, aerr := filepath.Abs(p); aerr == nil {
			p = abs
		}
		return p, true
	}
	return "", false
}
