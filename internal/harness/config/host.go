package config

import (
	"path/filepath"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/harness/frame"
	"github.com/appshapes/brigade/internal/procutil"
)

// A Host is the coding harness a session runs in: the value the
// registration's `harness` member carries (protocol.SessionRegistration).
type Host string

// The hosts Brigade recognizes. The empty Host means "not in a session".
//
// This file is the one place a host is named (work item 380, ADR 0019).
// What differs between the harnesses and is a value, or a yes or a no, is
// a column of the table below, and the rest of the tree asks a Host for
// it. `make lint` refuses one of these four names anywhere else, a test
// aside; the files that still decide by host, each for a reason of its
// own, are listed by name beside that rule in .golangci.yml.
//
// A fifth host adds its constant here, its row below, and ITS NAME TO THE
// RULE'S PATTERN in .golangci.yml, which spells the four out: a name the
// pattern does not hold is refused nowhere.
const (
	HostClaude Host = "claude-code"
	HostMuse   Host = "muse"
	HostCodex  Host = "codex"
	HostGrok   Host = "grok"
	// HostAntigravity is Google's Antigravity CLI, `agy` (work item 532).
	HostAntigravity Host = "antigravity"
)

// A HistoryKind names a way a host keeps its own record of a session.
// The reader of each is the watcher's, one implementation a kind
// (internal/harness/watch); the table says which a host has, so that the
// watcher names no host (work item 381). A host that keeps its
// record as another does shares that kind and its reader.
type HistoryKind string

// The kinds of history, by how a session is filed.
const (
	// HistoryNone: the host keeps no record Brigade reads.
	HistoryNone HistoryKind = ""
	// HistoryDatedStore: sessions/YYYY/MM/DD/<id>/session.jsonl, a log
	// of envelopes that repeat the session's id.
	HistoryDatedStore HistoryKind = "dated-store"
	// HistoryRollouts: sessions/YYYY/MM/DD/rollout-…-<id>.jsonl, with an
	// index of the sessions' names beside them.
	HistoryRollouts HistoryKind = "rollouts"
	// HistorySummaries: sessions/<the launch directory>/<id>/summary.json.
	HistorySummaries HistoryKind = "summaries"
	// HistoryAnnotations: annotations/<id>.pbtxt, a protobuf text file
	// whose title field is the conversation's title (work item 544), and
	// brain/<id>/.system_generated/logs/transcript.jsonl, whose responses
	// carry the context in use (work item 534).
	HistoryAnnotations HistoryKind = "annotations"
)

// A DeliveryKind names a way a message is put in front of a host's model
// while its session is idle. The watcher has one implementation a kind
// (internal/harness/watch); the table says which a host has (work item
// 381).
type DeliveryKind string

// The kinds of delivery.
const (
	// DeliverSocket: a post on the session's inbox socket, which the host
	// owns. Also what a host the table does not hold is given.
	DeliverSocket DeliveryKind = ""
	// DeliverFollowedSink: a sink file the watcher appends to and the
	// model's monitor follows (`brigade inbox follow`).
	DeliverFollowedSink DeliveryKind = "followed-sink"
	// DeliverQueue: a command of the host's own that queues a turn into
	// the session from outside.
	DeliverQueue DeliveryKind = "queue"
	// DeliverPagedSink: a private sink file, bound to one live receiver,
	// that the model reads in pages (`brigade inbox read --cursor`).
	DeliverPagedSink DeliveryKind = "paged-sink"
	// DeliverNextCall: the sink file of DeliverFollowedSink, which the
	// watcher appends to as it does there, read by the host's own hook at
	// the session's next model call and put in front of the model then.
	// Nothing outside the session wakes it (work item 532, ADR 0039).
	DeliverNextCall DeliveryKind = "next-call"
)

// A DialectKind names what a host's hook is handed and may print, and how
// its session is keyed: the hook's dialect. The hook has one
// implementation a kind (internal/harness/hook); the table says which a
// host has (work item 381).
type DialectKind string

// The kinds of dialect.
const (
	// DialectPlugin: a plugin's hook as Claude Code runs it. The host is
	// told by its marker in the environment, the document is the shared
	// one, and what the hook prints is lines of text. Also what a host
	// the table does not hold is given.
	DialectPlugin DialectKind = ""
	// DialectMonitor: the same documents, and a cap in bytes on what the
	// hook prints, for a host whose model reads the hook's lines through
	// a monitor.
	DialectMonitor DialectKind = "monitor"
	// DialectThread: the hook carries no marker of its own, so its argv
	// names the host, the document's id is adopted as the marker, and the
	// session is keyed by that id and not by the hook's parent.
	DialectThread DialectKind = "thread"
	// DialectNative: the host's own protocol, JSON in and JSON out, which
	// the hook speaks whole.
	DialectNative DialectKind = "native"
	// DialectInjectSteps: the host's own JSON in and out, as DialectNative,
	// where what the hook says reaches the model as a step the hook adds
	// to the conversation (`injectSteps`), and a Stop answer goes on with
	// `"decision": "continue"` (work item 532, ADR 0039).
	DialectInjectSteps DialectKind = "inject-steps"
)

// hostRow is what the table holds for one host. Every yes or no is worded
// so that no is what a host the table does not know gets: a column added
// for one host changes nothing for the others.
type hostRow struct {
	// name is the product's name, for a line a person reads.
	name string
	// marker is the variable whose presence in an environment means "a
	// session of this host": CLAUDE_PID, or the host's native session id.
	marker string
	// pointed: the session is found through the by-host pointer
	// (sessionmap.ByHost), because the model's shell knows the native id
	// and not the pid. The marker is then that native id.
	pointed bool
	// homeOnly: Brigade's directories are resolved from HOME alone and
	// XDG_* is ignored, because the host's hooks and its shell tool need
	// not agree on XDG_* (cards 88, 107).
	homeOnly bool
	// exclusive: another host's marker beside this one's is refused and
	// not resolved (HostOf's comment has the reason).
	exclusive bool
	// receiver: the session's map must bind a receiver, and an attached
	// pointer is held to it before a command uses the pointer. The check
	// is sessionmap's ValidGrokReceiver, which knows Grok Build's receiver
	// and no other: a second host that says yes here gives that check a
	// form of its own first.
	receiver bool
	// optionsFile is the options file under the config directory, "" for
	// a host whose options arrive as CLAUDE_PLUGIN_OPTION_*.
	optionsFile string
	// ownOptions: inherited CLAUDE_PLUGIN_OPTION_* are no defaults for a
	// key the options file leaves out.
	ownOptions bool
	// pluginRootFlag: the hook's --plugin-root names the package root.
	// pluginRootVar is the variable that names it otherwise, "" for none.
	pluginRootFlag bool
	pluginRootVar  string
	// pluginRootHere: the host runs a plugin's hook in the package's root,
	// so a relative --plugin-root (`.`) is the hook's working directory
	// (Antigravity CLI, work item 532). Another host's relative one names
	// nothing.
	pluginRootHere bool
	// frame is the wording a message is framed in for this host's model:
	// the key frame.BuildFor takes, "" for the text it has always had.
	frame string
	// historyVar and historyDir say where the host keeps its own record
	// of a session, which the watcher reads a name, a model and a context
	// size from: the variable that names the directory, when the host has
	// one, and the directory under HOME otherwise. No historyDir: none.
	historyVar string
	historyDir []string
	// history is how that record is filed and read.
	history HistoryKind
	// delivery is how a message reaches the host's model.
	delivery DeliveryKind
	// dialect is what the host's hook is handed and may print.
	dialect DialectKind
	// hookNamed: the host's hooks name it on their argv (`--host`):
	// because they carry no marker the environment could be told by, or
	// because the argv decides whose hook it is (argvDecides).
	hookNamed bool
	// argvDecides: a hook whose argv names this host is this host's
	// whatever other host's marker the environment carries; the other
	// markers are dropped before anything resolves (Rjae's ruling of
	// 2026-12-14, work item 539, H-c): Codex CLI and Muse Code, whose own
	// marker claims nothing beyond CLAUDE_PID. Grok Build and Antigravity
	// CLI refuse beside another marker instead, as part of their proof.
	argvDecides bool
	// processName: the kernel names a process of this host is known by,
	// where they are measured or pinned, nil where they are not (Muse
	// Code, work item 539, ADR 0053). A command whose
	// nearest host ancestor carries one of them, and is no registered
	// session's process, belongs to that host's session, which is not
	// registered: a name never tells which session, only that one is
	// there.
	processName func(command string) bool
	// rename: the host can be told a session's name from inside it.
	rename bool
	// stop: Brigade's Stop hook on this host carries what is asked at the
	// end of a turn, so the prompt hook need not. Muse Code's asks for the
	// monitor alone, and says no here.
	stop bool
	// promptDiscarded: the host shows nothing a prompt hook prints.
	promptDiscarded bool
	// staysOnMove: a running session does not follow its team to another
	// backend; it stays until it starts again.
	staysOnMove bool
	// unnamed: `brigade whoami` has no `host:` line for it, as it had
	// none before there was a second host.
	unnamed bool
}

// hosts is the table, in the order HostOf asks: Claude Code first, so
// another host's variable leaking into a Claude session changes nothing,
// and Grok Build last, for the reason HostOf gives.
var hosts = []struct {
	host Host
	row  hostRow
}{
	{HostClaude, hostRow{
		name:          "Claude Code",
		marker:        ClaudePIDVar,
		pluginRootVar: ClaudePluginRootVar,
		rename:        true,
		stop:          true,
		unnamed:       true,
	}},
	{HostMuse, hostRow{
		name:          "Muse Code",
		marker:        MuseSessionIDVar,
		pointed:       true,
		homeOnly:      true,
		optionsFile:   MuseOptionsFile,
		pluginRootVar: "MUSE_PLUGIN_ROOT",
		frame:         frame.HostMuse,
		historyDir:    []string{".local", "share", "muse"},
		history:       HistoryDatedStore,
		delivery:      DeliverFollowedSink,
		dialect:       DialectMonitor,
		hookNamed:     true,
		argvDecides:   true,
	}},
	{HostCodex, hostRow{
		name:           "Codex CLI",
		marker:         CodexThreadIDVar,
		pointed:        true,
		homeOnly:       true,
		optionsFile:    CodexOptionsFile,
		pluginRootFlag: true,
		frame:          frame.HostCodex,
		historyVar:     "CODEX_HOME",
		historyDir:     []string{".codex"},
		history:        HistoryRollouts,
		delivery:       DeliverQueue,
		dialect:        DialectThread,
		hookNamed:      true,
		argvDecides:    true,
		processName:    codexProcessName,
	}},
	{HostAntigravity, hostRow{
		name:           "Antigravity CLI",
		marker:         AntigravitySessionIDVar,
		pointed:        true,
		homeOnly:       true,
		exclusive:      true,
		optionsFile:    AntigravityOptionsFile,
		ownOptions:     true,
		pluginRootFlag: true,
		pluginRootHere: true,
		frame:          frame.HostAntigravity,
		historyVar:     "ANTIGRAVITY_APP_DATA_DIR",
		historyDir:     []string{".gemini", "antigravity-cli"},
		history:        HistoryAnnotations,
		delivery:       DeliverNextCall,
		dialect:        DialectInjectSteps,
		hookNamed:      true,
		stop:           true,
		processName:    antigravityProcessName,
	}},
	{HostGrok, hostRow{
		name:            "Grok Build",
		marker:          GrokSessionIDVar,
		pointed:         true,
		homeOnly:        true,
		exclusive:       true,
		receiver:        true,
		optionsFile:     GrokOptionsFile,
		ownOptions:      true,
		pluginRootFlag:  true,
		pluginRootVar:   "GROK_PLUGIN_ROOT",
		frame:           frame.HostGrok,
		historyVar:      "GROK_HOME",
		historyDir:      []string{".grok"},
		history:         HistorySummaries,
		delivery:        DeliverPagedSink,
		dialect:         DialectNative,
		hookNamed:       true,
		stop:            true,
		promptDiscarded: true,
		staysOnMove:     true,
		processName:     grokProcessName,
	}},
}

// Hosts are the hosts of the table, in its order: for what must hold of
// every one of them, a fifth included when it comes.
func Hosts() []Host {
	out := make([]Host, 0, len(hosts))
	for i := range hosts {
		out = append(out, hosts[i].host)
	}
	return out
}

// row is h's row, and the empty row for a host the table does not hold.
func (h Host) row() hostRow {
	for i := range hosts {
		if hosts[i].host == h {
			return hosts[i].row
		}
	}
	return hostRow{}
}

// Name is the host's product name for a line a person reads.
func (h Host) Name() string {
	if name := h.row().name; name != "" {
		return name
	}
	return string(h)
}

// NativeIDVar is the environment variable that carries the host's native
// session id in the model's shell: MUSE_SESSION_ID on Muse Code,
// CODEX_THREAD_ID on Codex CLI, GROK_SESSION_ID on Grok Build, "" for
// Claude Code (whose shell carries CLAUDE_PID instead) and for a terminal.
func (h Host) NativeIDVar() string {
	if r := h.row(); r.pointed {
		return r.marker
	}
	return ""
}

// Pointed reports whether a session of this host is found through the
// by-host pointer (sessionmap.ByHost): the hosts whose shell knows the
// native id and not the pid.
func (h Host) Pointed() bool { return h.row().pointed }

// Frame is the wording a message is framed in for this host's model, as
// frame.BuildFor takes it: "" for Claude Code's, which is also what a
// host the table does not hold reads.
func (h Host) Frame() string { return h.row().frame }

// PluginRoot is the root of the host's Brigade package as a hook of that
// host learns it: from its --plugin-root argument where the host's hooks
// pass one (Codex CLI names nothing in a hook's environment, card 107),
// else from the variable the host sets for a plugin's hook. "" when
// neither says.
func (h Host) PluginRoot(environ []string, flag string) string {
	r := h.row()
	if r.pluginRootFlag && flag != "" {
		return flag
	}
	if r.pluginRootVar == "" {
		return ""
	}
	return adapterkit.Getenv(environ, r.pluginRootVar)
}

// HistoryRoot is the directory the host keeps its own record of its
// sessions in, "" when it keeps none Brigade reads or the directory cannot
// be told: the host's own variable when it is set, which must then be an
// absolute path (a relative one is never joined onto HOME, where it would
// name some other tree), else the host's directory under HOME. XDG_* is
// never asked: as with Brigade's own directories in a pointed session, an
// inherited override is not trusted.
func (h Host) HistoryRoot(environ []string) string {
	r := h.row()
	if len(r.historyDir) == 0 {
		return ""
	}
	if r.historyVar != "" {
		if dir := adapterkit.Getenv(environ, r.historyVar); dir != "" {
			if filepath.IsAbs(dir) {
				return filepath.Clean(dir)
			}
			return ""
		}
	}
	home := adapterkit.HomeDir(environ)
	if home == "" {
		return ""
	}
	return filepath.Join(append([]string{home}, r.historyDir...)...)
}

// PluginRootIsWorkingDir reports whether the host runs a plugin's hook in
// the package's root, so that a relative --plugin-root names the hook's
// working directory: Antigravity CLI.
func (h Host) PluginRootIsWorkingDir() bool { return h.row().pluginRootHere }

// Dialect is what the host's hook is handed and may print: DialectPlugin
// for Claude Code, and for a host the table does not hold.
func (h Host) Dialect() DialectKind { return h.row().dialect }

// NamedByHook reports whether the host's hooks name it on their argv
// (`brigade hook <event> --host <name>`): Codex CLI and Grok Build, whose
// hooks are given no marker of their own, Antigravity CLI, whose hooks
// must not take another host's marker that agy inherited, and Muse Code,
// whose hooks are its own beside another's marker (work item 539).
func (h Host) NamedByHook() bool { return h.row().hookNamed }

// ArgvDecides reports whether a hook whose argv names the host is the
// host's whatever other host's marker the environment carries (work item
// 539): Codex CLI and Muse Code. Such a hook resolves nothing from the
// other markers: WithoutOtherMarkers drops them first.
func (h Host) ArgvDecides() bool { return h.row().argvDecides }

// KnownProcess reports whether command, a process's kernel name, is one
// this host's processes are known by (the processName column): false for
// every name of a host whose names are not measured.
func (h Host) KnownProcess(command string) bool {
	if known := h.row().processName; known != nil {
		return known(command)
	}
	return false
}

// codexProcessName: Codex CLI 0.166.0's TUI, its app-server and `codex
// exec` all run as `codex`, measured on macOS (2026-12-14, work item 539).
// Linux and Windows are not measured; a name they give otherwise is not
// recognised, which leaves such a command as it was before ADR 0053.
func codexProcessName(command string) bool { return command == "codex" }

// antigravityProcessName: Antigravity CLI 1.5.30 runs as `agy`, the
// direct parent of its run_command shell and its map's host_process_pid,
// on macOS arm64 under Rosetta. Reported by a teammate's Antigravity
// session from its own machine on 2026-12-14 (work item 539), not yet
// measured on another; a name only ever leads to "not registered".
func antigravityProcessName(command string) bool { return command == "agy" }

// grokProcessName: the names procutil pins for Grok Build's TUI, the
// parent of its hooks (work items 131 and 377).
func grokProcessName(command string) bool {
	return procutil.GrokName(procutil.Info{Command: command})
}

// WithoutOtherMarkers is environ with the marker of every host but h
// taken out, for a hook whose argv names h where h's argv decides: a Codex
// CLI or Muse Code session started from another harness's session
// inherits that harness's marker, and its hook must neither speak that
// harness's protocol nor take that harness's session (work item 539).
// environ itself is not changed.
func WithoutOtherMarkers(h Host, environ []string) []string {
	out := make([]string, 0, len(environ))
	for _, kv := range environ {
		if markerOfAnotherHost(h, kv) {
			continue
		}
		out = append(out, kv)
	}
	return out
}

// markerOfAnotherHost reports whether the one entry kv sets the marker of
// a host other than h, by the name rule Getenv keeps (case-blind on
// Windows).
func markerOfAnotherHost(h Host, kv string) bool {
	for i := range hosts {
		if hosts[i].host != h && adapterkit.Getenv([]string{kv}, hosts[i].row.marker) != "" {
			return true
		}
	}
	return false
}

// BindsReceiver reports whether a session of the host has a receiver its
// map must bind: one incarnation of one process, which the hook claims at
// a start, holds a prompt and an end to, and retires. Grok Build.
func (h Host) BindsReceiver() bool { return h.row().receiver }

// Delivery is how a message reaches the host's model: DeliverSocket for
// Claude Code, and for a host the table does not hold.
func (h Host) Delivery() DeliveryKind { return h.row().delivery }

// HistoryVar is the variable that names the directory of the host's own
// history, "" for a host that has none: the watcher is given it, since it
// reads that history and is started with an environment built from
// scratch.
func (h Host) HistoryVar() string { return h.row().historyVar }

// History is how the host keeps its own record of a session, HistoryNone
// for a host that keeps none Brigade reads.
func (h Host) History() HistoryKind { return h.row().history }

// Root is the directory the history of this kind is kept in: the
// HistoryRoot of the host that keeps it so, "" for HistoryNone and for a
// kind no host of the table has. A reader that knows its kind and no host
// asks here. It is the FIRST such host's: once two hosts keep one kind,
// each in a directory of its own, a reader must be told its host and ask
// Host.HistoryRoot, and TestAKindOfHistoryKnowsItsRoot fails to say so.
func (k HistoryKind) Root(environ []string) string {
	if k == HistoryNone {
		return ""
	}
	for i := range hosts {
		if hosts[i].row.history == k {
			return hosts[i].host.HistoryRoot(environ)
		}
	}
	return ""
}

// CanRename reports whether the host can be told a session's name from
// inside it (card 174): Claude Code, whose prompt hook has a field for it.
func (h Host) CanRename() bool { return h.row().rename }

// HasStop reports whether Brigade's Stop hook on this host carries what is
// asked at the end of a turn, so the prompt hook need not.
func (h Host) HasStop() bool { return h.row().stop }

// DiscardsPromptOutput reports whether the host shows nothing that a
// prompt hook prints, to the model or to its user: Grok Build.
func (h Host) DiscardsPromptOutput() bool { return h.row().promptDiscarded }

// StaysOnMove reports whether a running session of the host stays on the
// backend its team left until it starts again, where another follows at
// its next prompt: Grok Build, which could be told neither that it
// followed nor the id it has afterwards.
func (h Host) StaysOnMove() bool { return h.row().staysOnMove }

// NamedInWhoami reports whether `brigade whoami` says which host the
// session runs in: every host but Claude Code, whose lines stay as they
// were before there was a second one (card 88).
func (h Host) NamedInWhoami() bool { return !h.row().unnamed }

// HostOf names the host environ belongs to: Claude Code when CLAUDE_PID is
// set (it wins, so another host's variable leaking into a Claude session
// changes nothing), then Muse Code, then Codex CLI, then Antigravity CLI,
// then Grok Build, then a terminal. Grok is LAST for the same reason Claude is first: a
// GROK_SESSION_ID a Grok terminal tool exports is inherited by every
// session started from it, and relabelling such a session would route its
// hooks into the Grok path, where they register nothing and receive
// nothing. The Grok direction of the same leak is REFUSED rather than
// resolved: NativeID answers ambiguous_host for Grok Build when a
// competing marker is set, and the Grok hooks — which name their host with
// --host grok and so do not depend on this function — fail closed there.
// Antigravity CLI is refused the same way (work item 532): an agy started
// from another host's shell inherits that host's marker, and its hook,
// which names --host antigravity, must not take that host's session.
// A hook of Codex CLI or Muse Code never reaches this order with another
// host's marker: its argv decides, and the other markers are dropped
// first (WithoutOtherMarkers, work item 539).
// The order is the table's.
func HostOf(environ []string) Host {
	for i := range hosts {
		if adapterkit.Getenv(environ, hosts[i].row.marker) != "" {
			return hosts[i].host
		}
	}
	return ""
}

// competingMarker reports whether environ carries the marker of a host
// other than h.
func (h Host) competingMarker(environ []string) bool {
	for i := range hosts {
		if hosts[i].host != h && adapterkit.Getenv(environ, hosts[i].row.marker) != "" {
			return true
		}
	}
	return false
}

// MuseSessionID reads MUSE_SESSION_ID as a native session id (card 88):
// NativeID for HostMuse.
func MuseSessionID(environ []string) (string, error) { return NativeID(HostMuse, environ) }

// CodexThreadID reads CODEX_THREAD_ID as a native session id (card 107):
// NativeID for HostCodex.
func CodexThreadID(environ []string) (string, error) { return NativeID(HostCodex, environ) }
