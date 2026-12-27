// stop.go is the Stop hook of the manager digest (card 162,
// .context/plans/manager-digest.md §5.3): at the end of a turn, in a
// project that shares a state folder, the hook refreshes the session's
// entry and — when a condition it can see itself holds — asks the model
// once for its end-of-turn state, as the model's next instruction: on
// Claude Code 2.1.163 or later through `hookSpecificOutput.additionalContext`,
// which Claude Code shows as hook feedback (card 186); on an older or
// unknown Claude Code, and on Grok Build, through the `decision: block`
// answer, which Claude Code shows as a hook error. Three gates, each
// its own sentence of the ask: a commit was made in the checkout during
// the turn and no note followed (a note; work item 319 and ADR 0005: the
// turn's own, never an earlier turn's or one a pull brought in, and said
// as what git shows, which is not which session made it), the doing line
// is older than ten minutes after a turn that ran longer than a minute (a
// refreshed line), and anyone is subscribed to the project's digest after
// such a turn (a decision, if
// the model waits on one; card 167 — and since card 236 the sentence says
// the session's own user is asked in the conversation first, the recorded
// ask held for their wait). The cost rules of ruling 8 hold whatever fires: at
// most one ask per ten minutes, never twice in a row, never on the Stop
// that follows an ask (stop_hook_active), never in a quiet session, never
// where the permission rules would make the call a dialog (the doing
// line's own gate), never with the `status` option off, never in a
// non-interactive session. Where a harness has no Stop hook (Codex CLI),
// or Brigade's asks for the monitor alone (Muse Code, dialect_muse.go),
// the prompt hook prints the same ask as a context line at the
// next prompt, under the same gates and the same stamp.

package hook

import (
	"context"
	"encoding/json/v2"
	"errors"
	"io"
	"io/fs"
	"log/slog"
	"path/filepath"
	"strconv"
	"strings"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/harness/state"
)

// The Stop hook's budgets and thresholds.
const (
	// stopBudget keeps the hook under the 5 s timeout hooks.json declares.
	// It is Deps.StopBudget's production value.
	stopBudget = promptBudget
	// stopAskInterval is the floor between two asks in one conversation.
	stopAskInterval = 10 * time.Minute
	// stopLongTurn is how long a turn must have run for the doing-line and
	// the decision gates to open.
	stopLongTurn = time.Minute
	// stopDoingStale is how old the last published doing line must be for
	// its gate to open; no line ever published counts as stale.
	stopDoingStale = 10 * time.Minute
	// stopMinBudget is what must remain of the budget before an ask is
	// stamped and written (the P5-18 shape, as the doing reminder's).
	stopMinBudget = time.Second
)

// stopFeedbackSince is the first Claude Code whose Stop hook takes
// `hookSpecificOutput.additionalContext` as feedback that keeps the turn
// going without the hook-error label (its 2.1.163 changelog; measured on
// 2.1.316, card 186). An older Claude Code's handling of that document is
// undocumented, so it keeps the block answer. The version compared is
// the session map's harness_version, which SessionStart took from the
// registry, else the registry read at the Stop.
var stopFeedbackSince = [3]int{2, 1, 163}

// The two verdicts a stop stamp records.
const (
	stopAsked = "asked"
	stopQuiet = "quiet"
)

// The three sentences of the ask, and its frame. Constants: no session
// text, nothing to sanitise, the bare `brigade` only (the F1 rule of
// startLineUse; stopAsk names the command through commandIn on a host with
// no such PATH), and the closing says a refusal is final. The note sentence
// says what the hook found, a commit made in the checkout during the
// turn, and not that the session made it: a checkout's sessions share its
// HEAD, its reflog and their author, so the model, which knows whether it
// committed, is told to judge (work item 319, ADR 0005). A host with no
// Stop hook has nothing that marks a turn's end, so the prompt that
// carries the ask there says "since this session's previous prompt",
// which is all it knows.
const (
	stopAskOpen     = "Brigade state (one ask, then finish): "
	stopAskNote     = "a commit was made in this checkout during this turn" + stopAskNoteRest
	promptAskNote   = "a commit was made in this checkout since this session's previous prompt" + stopAskNoteRest
	stopAskNoteRest = " and no note followed; if this session or an agent it started made it, record one line with `brigade note <<'EOF'`, the line, `EOF`, starting Done: (what shipped), Next: (what comes next) or Blocked: (what you wait on); if another session made it, nothing is needed."
	stopAskDoing    = "your roster line is older than ten minutes and this turn ran long; if the work changed, set it with `brigade doing <<'EOF'`, one short sentence, `EOF`."
	stopAskDecision = "if you are waiting on a person for a decision, record it with `brigade decision --to <their roster label> --options \"a | b\" <<'EOF'`, the question, `EOF`: for anyone but your own user it is sent at once; your own user is asked here in the conversation first, and the recorded one is held and reaches them only if they have not answered here within their wait."
	stopAskClose    = " No secrets, local paths or customer names. Subagents leave it alone. If a command is refused, do not run it another way; the work is done."
)

// stopStampPath is the Stop hook's ask stamp for a process:
// ${stateDir}/state/<pid>.stop-ask, `<RFC3339Nano> <claude_session_id>
// <asked|quiet>`: when Brigade last asked in that conversation, and
// whether the last Stop it judged asked.
func stopStampPath(stateDir string, pid int) string {
	return filepath.Join(stateDir, "state", strconv.Itoa(pid)+".stop-ask")
}

// A stopStamp is the parsed stamp: ours when it names the conversation,
// at when Brigade last asked (zero for never), lastAsked whether the
// previous judged Stop asked.
type stopStamp struct {
	ours      bool
	at        time.Time
	lastAsked bool
}

// readStopStamp reads the stamp under the strict private-file rules;
// every failure is the missing state.
func readStopStamp(path, sessionID string) stopStamp {
	data, err := adapterkit.ReadStrict(path)
	if err != nil {
		return stopStamp{}
	}
	fields := strings.Fields(string(data))
	if len(fields) != 3 || fields[1] != sessionID {
		return stopStamp{}
	}
	at, err := time.Parse(time.RFC3339Nano, fields[0])
	if err != nil {
		return stopStamp{}
	}
	return stopStamp{ours: true, at: at, lastAsked: fields[2] == stopAsked}
}

// writeStopStamp writes the stamp the retry stamp's way. False, with one
// debug line, when it cannot be written — the caller then asks nothing.
func (r *run) writeStopStamp(path string, at time.Time, sessionID, verdict string) bool {
	if err := adapterkit.MkdirPrivate(filepath.Dir(path)); err != nil {
		r.log.Debug("stop: state directory not created; no ask", log.Err(err))
		return false
	}
	if err := adapterkit.WriteAtomic(path, []byte(at.UTC().Format(time.RFC3339Nano)+" "+sessionID+" "+verdict+"\n")); err != nil {
		r.log.Debug("stop: ask stamp not written; no ask", log.Err(err))
		return false
	}
	return true
}

// stop is `brigade hook stop` on Claude Code (card 162), and on Muse Code
// the ask for its monitor (armStop) and nothing else: the entry's
// git facts refreshed, then the ask when its gates hold. Exit 0 whatever
// happens; the one stdout document is the ask, as feedback when the
// version — the session map's harness_version, which SessionStart took
// from the registry, else the registry read at the Stop — is
// stopFeedbackSince or later and as the block answer otherwise (card 186).
func (r *run) stop() int {
	in, err := r.readInput()
	if err != nil {
		r.log.Warn("stop: bad stdin", log.Err(err))
		return 0
	}
	f, err := r.facts()
	if err != nil {
		r.log.Warn("stop: session facts", log.Err(err))
		return 0
	}
	ctx, cancel := r.hookContext(r.deps.StopBudget)
	defer cancel()
	m, err := sessionmap.Store{StateDir: f.stateDir}.ReadByPID(f.pid)
	if err != nil {
		if !errors.Is(err, fs.ErrNotExist) {
			r.log.Warn("stop: the session map cannot be trusted; nothing done", log.Err(err))
		}
		return 0
	}
	if f.host.Delivery() == config.DeliverFollowedSink {
		r.armStop(f, in, m)
		return 0
	}
	if in.PermissionMode != "" {
		m.PermissionMode = in.PermissionMode
	}
	e := r.stateStop(ctx, f, m, r.deps.Now())
	reason := r.stopAsk(ctx, f, in, m, e)
	if reason == "" {
		return 0
	}
	version := m.HarnessVersion
	if version == "" || version == unknownVersion {
		version = r.registryEntry(f).Version
	}
	if versionAtLeast(version, stopFeedbackSince) {
		r.emitFeedback(reason)
	} else {
		r.emitBlock(reason)
	}
	return 0
}

// emitBlock writes the Stop hook's block answer: the one JSON document on
// stdout, which Claude Code reads as the reason to continue and shows as
// a hook error, and Grok Build as its continuation.
func (r *run) emitBlock(reason string) {
	r.emitStopAnswer(marshalBlock(reason))
}

// emitFeedback writes the Stop hook's feedback answer: the one JSON
// document on stdout, which Claude Code 2.1.163+ hands the model as
// additional context, keeping the turn going, and shows as hook feedback.
func (r *run) emitFeedback(text string) {
	r.emitStopAnswer(marshalFeedback(text))
}

// emitStopAnswer writes one Stop answer document and its newline.
func (r *run) emitStopAnswer(b []byte, err error) {
	if err != nil {
		r.log.Warn("stop: the answer could not be encoded; nothing asked", log.Err(err))
		return
	}
	if r.streams.Out == nil {
		return
	}
	_, _ = io.WriteString(r.streams.Out, string(b)+"\n")
}

// versionAtLeast reports whether v, a version of exactly three dot-separated
// runs of decimal digits ("2.1.316"), is floor or later. Anything else — "",
// "unknown", a sign, a space, a suffix, a fourth part — is false: the caller
// keeps its older behaviour for a version it cannot read.
func versionAtLeast(v string, floor [3]int) bool {
	parts := strings.Split(v, ".")
	if len(parts) != len(floor) {
		return false
	}
	var got [3]int
	for i, part := range parts {
		if strings.Trim(part, "0123456789") != "" {
			return false
		}
		n, err := strconv.Atoi(part)
		if err != nil {
			return false
		}
		got[i] = n
	}
	for i := range got {
		if got[i] != floor[i] {
			return got[i] > floor[i]
		}
	}
	return true
}

// stopAsk judges the gates and answers the ask, or "". It reads the
// options for `status`, the stamp for the cadence, the entry for the
// facts and reports.json for the subscribers; it writes the stamp on every
// judged Stop — asked or quiet — so "never twice in a row" has a record
// to read, and only when it could be written is an ask answered.
func (r *run) stopAsk(ctx context.Context, f facts, in input, m *sessionmap.ByPID, e *state.Entry) string {
	if e == nil || in.stopActive() || in.SessionID == "" || m.ClaudeSessionID != in.SessionID || m.NonInteractive || f.entrypoint == entrypointSDK {
		return ""
	}
	if m.InboundRequest != "" {
		return "" // a quiet session (the quiet skill's hold or refuse)
	}
	if !doingModePrints(m.DoingMode) || !doingLineEligible(m.DoingMode, m.PermissionMode) {
		return ""
	}
	opts, err := r.options()
	if err != nil || !opts.Status {
		return ""
	}
	now := r.deps.Now()
	path := stopStampPath(f.stateDir, f.pid)
	stamp := readStopStamp(path, in.SessionID)
	if stamp.ours && (stamp.lastAsked || now.Sub(stamp.at) < stopAskInterval) {
		r.writeStopStamp(path, stamp.at, in.SessionID, stopQuiet)
		return ""
	}
	sentences := stopSentences(e, m, stamp, now, hostHasStop(f.host))
	if len(sentences) == 0 {
		r.writeStopStamp(path, stamp.at, in.SessionID, stopQuiet)
		return ""
	}
	if deadline, ok := ctx.Deadline(); ok && time.Until(deadline) < stopMinBudget {
		r.log.Debug("stop: too little budget left for the ask")
		return ""
	}
	if !r.writeStopStamp(path, now, in.SessionID, stopAsked) {
		return ""
	}
	r.log.Info("stop: state asked", slog.Int("sentences", len(sentences)))
	return r.commandIn(f, stopAskOpen+strings.Join(sentences, " ")+stopAskClose)
}

// stopSentences is the three gates, each its sentence when it holds: a
// commit of the turn with no note after it (noteDue), said as the Stop
// hook's sentence or, on a host with none, as the prompt's; after a turn
// longer than stopLongTurn, a doing line older than stopDoingStale (or
// none ever) and, with anyone subscribed to the project's digest, the
// decision.
func stopSentences(e *state.Entry, m *sessionmap.ByPID, stamp stopStamp, now time.Time, hasStop bool) []string {
	var out []string
	if noteDue(e, stamp) {
		if hasStop {
			out = append(out, stopAskNote)
		} else {
			out = append(out, promptAskNote)
		}
	}
	longTurn := !e.LastPromptAt.IsZero() && now.Sub(e.LastPromptAt) >= stopLongTurn
	if longTurn {
		var lastDoing time.Time
		if n := len(e.Doing); n > 0 {
			lastDoing = e.Doing[n-1].At
		}
		if lastDoing.IsZero() || now.Sub(lastDoing) >= stopDoingStale {
			out = append(out, stopAskDoing)
		}
		if reports, err := state.ReadReports(m.StateFolder); err == nil && len(reports.Subscribers) > 0 {
			out = append(out, stopAskDecision)
		}
	}
	return out
}

// noteDue is the note gate (work item 319, ADR 0005): one of the entry's
// commits — the session's author's, since the session started — that
// HEAD's reflog shows was made in this checkout (its Made flag: a commit,
// an amend, a cherry-pick, a merge commit, never a fast-forward), made
// after the prompt that began the turn, and newer than the last note and
// the last ask. The entry's list alone is not the turn's: it holds every
// commit of the author that reached the checkout since the session
// started, so an earlier turn's commit, one another session of the member
// made while this one waited, and one a pull brought in all stood in it,
// and the gate that read only its newest asked for each of them in this
// turn's name.
//
// A commit made here carries the time it was made, in whole seconds, so
// it is the turn's when that second is later than the prompt's: one made
// in the prompt's own second, before it, is another session's, and no
// model commits within a second of its prompt. A commit whose own turn
// ended without this judgement — the cadence silenced its ask, the turn
// was interrupted, the commit landed while the session waited — is not
// asked about later: the turn it belonged to is over. No prompt stamped
// means no turn to judge, and an entry whose commits were not refreshed
// (git failed under its budget, a reflog nobody can read) asks nothing.
func noteDue(e *state.Entry, stamp stopStamp) bool {
	if e.LastPromptAt.IsZero() {
		return false
	}
	turn := e.LastPromptAt.Truncate(time.Second)
	var lastNote time.Time
	if n := len(e.Notes); n > 0 {
		lastNote = e.Notes[n-1].At
	}
	for _, c := range e.Commits {
		if c.Made && c.At.After(turn) && c.At.After(lastNote) && c.At.After(stamp.at) {
			return true
		}
	}
	return false
}

// stopActive reports the document's stop_hook_active in either spelling
// (Claude Code's snake case; Grok's camel case, merged by decodeGrok).
func (in input) stopActive() bool { return in.StopHookActive || in.StopHookActiveSnake }

// stateStop refreshes the entry's git facts at the end of a turn — a
// commit made during the turn is among them, and the note gate finds it
// there — and answers the entry, or nil for a session that shares no
// state or has no entry.
func (r *run) stateStop(ctx context.Context, f facts, m *sessionmap.ByPID, now time.Time) *state.Entry {
	s, ok := stateStore(f, m)
	if !ok {
		return nil
	}
	e, err := s.Load(m.BrigadeSessionID)
	if err != nil {
		return nil
	}
	e.Inbound = m.Inbound
	r.stateRefreshGit(ctx, m, e, stateGitBudgetPrompt)
	e.UpdatedAt = now
	r.stateSave(s, e)
	return e
}

// promptStateAsk is the prompt hook's half of the parity rule: on a host
// with no Stop hook that carries it (Muse Code, Codex CLI; Claude Code and
// Grok Build run one) the same ask, under the same gates and stamp, is printed as a
// context line at the next prompt.
func (r *run) promptStateAsk(ctx context.Context, f facts, in input, m *sessionmap.ByPID, e *state.Entry) {
	if hostHasStop(f.host) || e == nil {
		return
	}
	reason := r.stopAsk(ctx, f, in, m, e)
	if reason == "" || !r.fits(reason) {
		return
	}
	r.say(reason)
}

// hostHasStop reports whether the host runs a Stop hook of its own, so
// the prompt hook need not carry the ask.
func hostHasStop(h config.Host) bool { return h.HasStop() }

// marshalBlock is the block answer's JSON: {"decision":"block","reason":…}.
func marshalBlock(reason string) ([]byte, error) {
	return json.Marshal(struct {
		Decision string `json:"decision"`
		Reason   string `json:"reason"`
	}{"block", reason})
}

// marshalFeedback is the feedback answer's JSON:
// {"hookSpecificOutput":{"hookEventName":"Stop","additionalContext":…}}.
func marshalFeedback(text string) ([]byte, error) {
	type specific struct {
		HookEventName     string `json:"hookEventName"`
		AdditionalContext string `json:"additionalContext"`
	}
	return json.Marshal(struct {
		HookSpecificOutput specific `json:"hookSpecificOutput"`
	}{specific{"Stop", text}})
}
