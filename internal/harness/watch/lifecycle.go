package watch

import (
	"errors"
	"io/fs"
	"log/slog"
	"path/filepath"
	"strings"
	"sync"

	adlog "github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/policy"
	"github.com/appshapes/brigade/internal/harness/registry"
	"github.com/appshapes/brigade/internal/harness/socketpost"
	"github.com/appshapes/brigade/internal/protocol"
)

// shared is the state the event loop, the liveness tick and the injector
// read and write: the socket target (the registry may move it), the
// session name and activity (the registry: /rename, busy/idle), the
// inbound policy and the transcript path (the by-pid map).
type shared struct {
	mu       sync.Mutex
	target   socketpost.Target
	name     string
	activity string
	inbound  string
	// workspaceLabel is the map's workspace_label, carried on a re-open
	// (P11-5); "" when the session registered none.
	workspaceLabel string
	// labelOption is the map's label_option (card 24, part C): the
	// OPTION, not a label — the account email is read at the point of
	// use, so neither this state nor the map ever holds it.
	labelOption string
	// doingMode is the map's doing_mode (card 25, plan 5.2): the RESOLVED
	// mode the hook froze, one of five words or "" for a map written
	// before the mode existed. The re-open reads it to decide whether to
	// carry the session's doing line forward (plan 5.3): off and
	// unsupported carry nothing.
	doingMode string
	// transcriptPath is the map's transcript_path, "" when it carries
	// none: the file the command writer reads for the heartbeat's model
	// and context facts. It is local state and never logged.
	transcriptPath string
	model          string
	// nativeID is the map's claude_session_id: the host's own id of the
	// session, which a Codex CLI watcher queues into (`codex queue
	// --thread`, card 107) and which `/new` changes under a running TUI,
	// so refreshMap keeps it current. Local state, never sent (T10).
	nativeID string
	flip     bool // an activity change the next tick must heartbeat at once
	// shown is a change of what the roster shows — the name, the inbound
	// policy — that the next tick must heartbeat at once (card 53). It is
	// apart from flip because the slow schedule reads flip as the person
	// being at the session, and these are not.
	shown bool
}

func newShared(target socketpost.Target, name, inbound, workspaceLabel, labelOption, doingMode, transcriptPath, nativeID string) *shared {
	return &shared{
		target:         target,
		name:           name,
		activity:       protocol.ActivityIdle,
		inbound:        inbound,
		workspaceLabel: workspaceLabel,
		labelOption:    labelOption,
		doingMode:      doingMode,
		transcriptPath: transcriptPath,
		nativeID:       nativeID,
	}
}

// snapshot copies the shared state under the lock.
type sharedSnapshot struct {
	target         socketpost.Target
	name           string
	activity       string
	inbound        string
	workspaceLabel string
	labelOption    string
	doingMode      string
	transcriptPath string
	model          string
	nativeID       string
}

func (s *shared) snapshot() sharedSnapshot {
	s.mu.Lock()
	defer s.mu.Unlock()
	return sharedSnapshot{target: s.target, name: s.name, activity: s.activity, inbound: s.inbound,
		workspaceLabel: s.workspaceLabel, labelOption: s.labelOption, doingMode: s.doingMode, transcriptPath: s.transcriptPath, model: s.model,
		nativeID: s.nativeID}
}

// heartbeatSoon asks the next liveness tick for a heartbeat, through the
// same flag an activity flip raises: the sync goroutine calls it when
// `attach` gives the session a new sync_peer (folder-sync plan §4.3), so
// the roster carries the peer within one tick instead of one interval.
func (s *shared) heartbeatSoon() {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.flip = true
}

// takeHeartbeat reports and clears whatever asks this tick for a
// heartbeat: an activity flip (or a new sync peer, heartbeatSoon) or a
// change of what the roster shows.
func (s *shared) takeHeartbeat() bool {
	s.mu.Lock()
	defer s.mu.Unlock()
	due := s.flip || s.shown
	s.flip, s.shown = false, false
	return due
}

// takeFlip reports and clears a pending activity flip.
func (s *shared) takeFlip() bool {
	s.mu.Lock()
	defer s.mu.Unlock()
	f := s.flip
	s.flip = false
	return f
}

// checkLiveness is the 2 s tick of 6.6 (E0-5 corrections applied): the
// Claude process is looked up by STATE (gone, a zombie, a foreign pid or a
// changed start token — pid reuse — all end the watcher); the by-pid map is
// re-read (gone or naming another Brigade session or profile ends the
// watcher; its inbound policy is applied); the registry is re-read for the
// name, the activity and the socket path. A missing socket is NOT an exit
// condition (E0-5 defect 2). It returns the stop reason, "" to go on.
func (w *watcher) checkLiveness() string {
	// The delivery's own part first (deliver.go): a receiver that is gone
	// or is no longer the one this watcher serves.
	if reason := w.delivery().alive(w); reason != "" {
		return reason
	}
	// The texts and the attribute keep their Claude Code wording: the proof
	// scripts and the tests key on them, and the pid is the host process's
	// — CLAUDE_PID, the Muse process, or a Codex session's host_process_pid.
	info, err := w.deps.Lookup(w.hostPID)
	switch {
	case err != nil:
		w.log.Warn("claude pid lookup failed", adlog.Err(err))
	case !info.Exists:
		w.log.Info("claude process is gone", slog.Int("claude_pid", w.hostPID))
		return "claude_gone"
	case info.Zombie:
		w.log.Info("claude process is a zombie", slog.Int("claude_pid", w.hostPID))
		return "claude_gone"
	case info.Foreign:
		w.log.Info("claude pid belongs to another user; treated as reuse", slog.Int("claude_pid", w.hostPID))
		return "claude_gone"
	case w.claudeStart != "" && info.StartToken != "" && info.StartToken != w.claudeStart:
		w.log.Info("claude pid was reused by another process", slog.Int("claude_pid", w.hostPID))
		return "claude_gone"
	}
	if reason := w.refreshMap(); reason != "" {
		return reason
	}
	if !config.Host(w.harness).Pointed() {
		// Muse Code and Codex CLI keep no session registry under a Claude
		// config directory (cards 88, 107). Their names are refreshed from
		// host history by the heartbeat writer (card 117); activity stays
		// as the map and the heartbeats have it.
		w.refreshRegistry()
	}
	// Card 61: with the activity just read, the idle close is the one
	// liveness verdict that is the watcher's own.
	return w.checkIdle()
}

// The looks that Deps.Looked is told of.
const (
	LookLive   = "live"
	LookRecord = "record"
)

func (w *watcher) looked(look string) {
	if w.deps.Looked != nil {
		w.deps.Looked(look)
	}
}

// refreshMap re-reads the by-pid map: gone → "map_gone"; another session
// or profile → "map_mismatch"; otherwise the inbound policy, the frame
// instruction, the name and the transcript path are applied. Any other
// read failure is logged and the last values stand.
func (w *watcher) refreshMap() string {
	m, err := w.store.ReadByPID(w.rc.env.ClaudePID)
	switch {
	case errors.Is(err, fs.ErrNotExist):
		w.log.Info("by-pid map is gone")
		return "map_gone"
	case err != nil:
		w.log.Warn("by-pid map unreadable; keeping the last values", adlog.Err(err))
		return ""
	case m.BrigadeSessionID != w.sessionID:
		w.log.Info("by-pid map names another Brigade session")
		return "map_mismatch"
	case m.TeamKey != w.rc.env.Profile:
		w.log.Info("by-pid map names another team key")
		return "map_mismatch"
	}
	pol := policy.Policy(m.Inbound)
	if !pol.Valid() {
		pol = policy.Refuse
	}
	polChanged := pol != w.pipeline.Policy()
	if polChanged {
		w.log.Info("inbound policy changed", slog.String("inbound", pol.String()))
		w.pipeline.SetPolicy(pol)
	}
	// The map is validated by the reader, so a changed instruction is a
	// hook-rewritten one (a new SessionStart with a changed option or an
	// edited frame_file, P5-12). The level is logged; a custom text never.
	if in := m.Instruction(); in != w.pipeline.Instruction() {
		w.log.Info("frame instruction changed", slog.String("frame_level", string(in.Level)))
		w.pipeline.SetInstruction(in)
	}
	// The sound and notification options, and their interval, are the
	// map's too (cards 35, 36 and 38): a SessionStart that changed one
	// lands here within a tick, with no respawn.
	w.sound.apply(m.MessageSound, m.Interval())
	w.banner.apply(m.MessageNotification, m.Interval())
	w.state.mu.Lock()
	w.state.inbound = pol.String()
	// A footer registration has no model. The real hook supplies it later.
	if m.Model != "" && m.Model != w.state.model {
		w.state.model = m.Model
		w.state.shown = true
	}
	// The roster shows the policy, so a change is heartbeated at once like
	// an activity flip rather than at the next interval (card 53).
	w.state.shown = w.state.shown || polChanged
	if w.state.name == "" && m.SessionName != "" {
		w.state.name = m.SessionName
	}
	// The label is the hook's to set, so the map always wins here.
	w.state.workspaceLabel = m.WorkspaceLabel
	// The same rule for the label option: a SessionStart that changed it
	// wins, and the next re-registration carries the new resolution.
	w.state.labelOption = m.LabelOption
	// And for the doing mode: the hook re-resolves it at every SessionStart
	// but compact, so an opt-out lands here within a tick and the next
	// re-open carries no line (card 25, plan 5.3). One of five words, or
	// none, so the change is logged by value.
	if m.DoingMode != w.state.doingMode {
		w.log.Info("doing mode changed", slog.String("doing_mode", m.DoingMode))
		w.state.doingMode = m.DoingMode
	}
	// /clear gives the session a new native transcript and the hook
	// rewrites the map with its path; the next heartbeat's facts come
	// from the new file. Logged without the path (T10).
	if m.TranscriptPath != w.state.transcriptPath {
		w.log.Info("transcript path updated from the by-pid map", slog.Bool("present", m.TranscriptPath != ""))
		w.state.transcriptPath = m.TranscriptPath
	}
	// Codex's /new gives the same TUI a new thread, and the new thread's
	// first prompt rewrites the map with its id (card 107): the next frame
	// is queued into the thread the person is looking at. Logged without
	// the id (T10).
	newConversation := m.ClaudeSessionID != w.state.nativeID
	if newConversation {
		w.log.Info("native session id updated from the by-pid map")
		w.state.nativeID = m.ClaudeSessionID
		if config.Host(w.harness).Pointed() {
			w.state.name = m.SessionName
		}
	}
	w.state.mu.Unlock()
	if (polChanged || newConversation) && w.injector != nil {
		// What waited for an accepting session goes now, and a sink is noted for
		// its new conversation. Once the state says both: the injector reads it.
		w.injector.kickNow()
	}
	return ""
}

// refreshRegistry re-reads Claude Code's registry entry, best effort: the
// display name (sanitised, folded to one line) and the busy/idle activity
// (a change of either is heartbeated at once; teammates route by the
// name) and the inbox socket path (a new absolute
// path replaces the target; the token stays the one the watcher was
// spawned with). The socket variable is the default when the entry has
// none. Sink mode reads the registry for the name and activity only.
func (w *watcher) refreshRegistry() {
	fsys := w.deps.Registry(w.rc.claudeConfigDir)
	e, err := registry.Read(fsys, w.rc.env.ClaudePID)
	if err != nil && !errors.Is(err, fs.ErrNotExist) {
		w.log.Debug("registry entry unreadable", adlog.Err(err))
	}
	if !e.Found {
		return
	}
	w.state.mu.Lock()
	defer w.state.mu.Unlock()
	if name := oneLineName(e.Name); name != "" && name != w.state.name {
		w.log.Info("session name updated from the registry", slog.String("session_name", name))
		w.state.name = name
		w.state.shown = true
	}
	if act := e.Activity(); act != w.state.activity {
		w.log.Info("activity changed", slog.String("activity", act))
		w.state.activity = act
		w.state.flip = true
	}
	if w.rc.sink != "" {
		return
	}
	if p := e.MessagingSocketPath; p != "" && filepath.IsAbs(p) && p != w.state.target.Path {
		w.log.Info("socket path updated from the registry", slog.String("socket_path", p))
		w.state.target.Path = p
	}
}

// oneLineName sanitises a registry name for the heartbeat: the protocol
// sanitiser (NFC, control characters, forged tags, the 64-code-point
// cap), then every run of whitespace folded to one space — the one
// definition, protocol.OneLineName, that the hook's registeredName shares,
// so the name the map holds is the string this heartbeat sends (card 164).
func oneLineName(raw string) string {
	return protocol.OneLineName(raw)
}

// oneLineModel sanitises a transcript model identity for the heartbeat
// the same way: protocol.SanitizeModel (the pipeline with the
// max_model_chars cap of 4.4.1), then whitespace folded to one space, so
// what travels as `model` is one line that passes 4.4.4's rules whatever
// the transcript held.
func oneLineModel(raw string) string {
	return strings.Join(strings.Fields(protocol.SanitizeModel(raw)), " ")
}
