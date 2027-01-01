package commands

import (
	"context"
	"log/slog"
	"os"
	"strconv"
	"strings"
	"time"
	"unicode/utf8"

	"github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/frame"
	"github.com/appshapes/brigade/internal/harness/inbound"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/harness/watchstate"
	"github.com/appshapes/brigade/internal/limits"
	"github.com/appshapes/brigade/internal/procutil"
	"github.com/appshapes/brigade/internal/protocol"
)

// whoamiResult is the --json result of `brigade whoami`: the session's
// identity from the by-pid map and the adapter from the cached describe.
// ShortSessionID is the roster's SESSION cell and the address `brigade
// send` takes: the last shortSessionChars characters of SessionID, taken
// from the same sanitised string, so it is always a tail of that member;
// "" when the id sanitises to nothing (card 157).
type whoamiResult struct {
	MonitorCommand     string `json:"monitor_command,omitzero"`
	MonitorDescription string `json:"monitor_description,omitzero"`
	// Strict is true for a Grok Build session registered with the member's
	// option grok_strict on (work item 377, ADR 0021): the package's skills
	// hold back where it is. Absent everywhere else.
	Strict         bool     `json:"strict,omitzero"`
	SessionID      string   `json:"session_id"`
	ShortSessionID string   `json:"short_session_id"`
	SessionName    string   `json:"session_name"`
	WorkspaceLabel string   `json:"workspace_label,omitzero"`
	TeamRef        string   `json:"team_ref"`
	TeamName       string   `json:"team_name"`
	Inbound        string   `json:"inbound"`
	AdapterName    string   `json:"adapter_name"`
	AdapterVersion string   `json:"adapter_version"`
	AdapterCommand []string `json:"adapter_command"`
	AdapterSource  string   `json:"adapter_source"`
	PermissionMode string   `json:"permission_mode,omitzero"`
	NonInteractive bool     `json:"non_interactive"`
	// Label is this machine's membership label, where it came from and
	// this session's own Claude account (card 191).
	Label whoamiLabel `json:"label"`
	// Delivery is whether this session is receiving, from this machine's
	// own files (card 34).
	Delivery whoamiDelivery `json:"delivery"`
	// Server is the team's Brigade server by its own word (work item 741),
	// absent on another backend.
	Server        *whoamiServer `json:"server,omitzero"`
	SelfSessionID string        `json:"self_session_id"`
	Note          string        `json:"note"`
}

// whoamiDelivery answers "is this session receiving?" from four local
// facts: the watcher's pidfile, the state file it keeps, the time the seen
// file was last written — it is saved after every injection — and the
// pending file of the `hold` policy. No path and no id is in it.
type whoamiDelivery struct {
	Monitor string `json:"monitor,omitzero"`
	// Watcher is WatcherRunning, WatcherNotRunning or WatcherNone.
	Watcher        string `json:"watcher"`
	WatcherVersion string `json:"watcher_version,omitzero"`
	// Connection is the running watcher's own word (watchstate), absent
	// when it wrote none: a watcher older than the state file.
	Connection      string     `json:"connection,omitzero"`
	ConnectionSince *time.Time `json:"connection_since,omitzero"`
	// LastDeliveryAt is absent when nothing was ever delivered here.
	LastDeliveryAt *time.Time `json:"last_delivery_at,omitzero"`
	// Held is absent when the pending file could not be read.
	Held *int `json:"held,omitzero"`
}

// whoamiServer is the name and the version the team's server gives itself.
// Answered is false, and the other two are absent, when it did not answer
// within serverBudget.
type whoamiServer struct {
	Answered bool   `json:"answered"`
	Name     string `json:"name,omitzero"`
	Version  string `json:"version,omitzero"`
}

// serverBudget is how long whoami waits for the team's server: long enough
// for one far away, short enough for a command that answers from this
// machine's files when the server is down.
const serverBudget = 3 * limits.Times * time.Second

// The watcher words of whoamiDelivery.
const (
	WatcherRunning    = "running"
	WatcherNotRunning = "not_running"
	// WatcherNone: the session has no inbox socket, so no watcher runs.
	WatcherNone = "none"
)

// WhoamiNote is the note member of the `whoami --json` result.
const WhoamiNote = "identity read from this session's map and the adapter's describe, the label from this machine's team store (unverified text, like every label) and the session's account from Claude Code's own config, delivery from this machine's own state files; a team's Brigade server was asked for its name and version and for nothing else"

// Whoami implements `brigade whoami [--json]` (6.4): the session's id,
// name, team, profile and adapter from the by-pid map and the cached
// `describe` (one local spawn), and on a team's Brigade server that
// server's own name and version, asked now (work item 741): a server that
// does not answer costs serverBudget and the line says so.
//
// The second line, `short id: <five characters>` (card 157), is the tail of
// the id the roster shows in its SESSION column and `brigade send` takes as
// an address: the id in full is on the line above, but nobody should
// count five characters off the end of a UUID to learn how a teammate
// reaches them. Each form takes the tail of the id as IT prints it
// (shortTail), so the tail is always a suffix of the id beside it, and an
// id that sanitises to nothing gets no line rather than the roster's "?"
// (a placeholder `brigade send` would refuse). `--json` carries it as
// short_session_id.
//
// The human form carries a line `terminal: <plugin binary>` when
// the map knows the path: it is the human-facing home of the plugin
// binary's location after finding F1 took it out of the SessionStart
// context line, and the path docs/team-member/install/terminal.md tells the human to run in a terminal
// `~/.local/bin/brigade`. It stays OUT of `--json`, the form the model
// reads, because a path in front of the model is the finding. The same
// reasoning, with a sharper edge, keeps the frame level (P5-12) to one
// human line, `frame: <level>` — never the custom text, never the file
// path, and nothing in --json: a model told how permissive its own frame
// is might reason about it, which is not a conversation Brigade should
// start; the model already reads the clause verbatim in every frame.
//
// The `label:` line, and the `account:` line under it, are card 191's:
// one machine user has one credential store, so every Claude profile on
// the machine is the same member, labelled by whichever profile joined.
// They say which label this machine's membership carries, where it came
// from and when, and whether this session's own Claude account is it.
//
// The last line, `delivery:`, is card 34's: "did the message get lost, or
// is my session not receiving?" is the first question when a hand-off goes
// quiet, and it is answered from this machine's own files (delivery).
func Whoami(inv Invocation) error {
	if len(inv.Args) > 0 {
		return usage("whoami takes no arguments")
	}
	if !inv.inSession() {
		return notInSession("whoami")
	}
	t, err := inv.resolveSession("")
	if err != nil {
		return err
	}
	m := t.session
	d := inv.delivery(t)
	label := inv.label(t)
	server := inv.serverBuild(t)
	if inv.JSON {
		id := sanitizeID(m.BrigadeSessionID)
		return writeJSON(inv.Out, whoamiResult{
			MonitorCommand:     m.MonitorCommand(),
			MonitorDescription: m.MonitorDescription(),
			Strict:             m.Grok != nil && m.Grok.Strict,
			SessionID:          id,
			ShortSessionID:     shortTail(id),
			SessionName:        protocol.SanitizeName(m.SessionName),
			WorkspaceLabel:     protocol.SanitizeLabel(m.WorkspaceLabel),
			TeamRef:            sanitizeID(m.TeamRef),
			TeamName:           protocol.SanitizeName(m.TeamName),
			Inbound:            protocol.SanitizeAttribute(m.Inbound),
			AdapterName:        protocol.SanitizeAttribute(t.describe.Adapter.Name),
			AdapterVersion:     protocol.SanitizeAttribute(t.describe.Adapter.Version),
			AdapterCommand:     append([]string{}, m.AdapterCommand...),
			AdapterSource:      t.adapter.Source,
			PermissionMode:     protocol.SanitizeAttribute(m.PermissionMode),
			NonInteractive:     m.NonInteractive,
			Label:              label,
			Delivery:           d,
			Server:             server,
			SelfSessionID:      id,
			Note:               WhoamiNote,
		})
	}
	id := idLine(m.BrigadeSessionID)
	out := []string{"session " + id + " \"" + nameLine(m.SessionName) + "\"" +
		" in team \"" + nameLine(m.TeamName) + "\"" +
		" (adapter " + attrLine(t.describe.Adapter.Name) + " " + attrLine(t.describe.Adapter.Version) + ")" +
		"; inbound: " + enumLine(m.Inbound)}
	if short := shortTail(id); short != "" {
		out = append(out, "short id: "+short)
	}
	if repo := workspaceLine(m.WorkspaceLabel); repo != "" {
		out = append(out, "repo: "+repo)
	}
	if host := config.Host(m.Harness); host != "" && host.NamedInWhoami() {
		// Card 88: a session of another host says so; a Claude Code
		// session's line stays as it was.
		out = append(out, "host: "+attrLine(m.Harness))
	}
	if m.Grok != nil && m.Grok.Strict {
		// Work item 377: the member's option grok_strict is on for this
		// Grok Build session.
		out = append(out, "strict: on (the option grok_strict)")
	}
	if p := pathLine(m.PluginBin); p != "" {
		out = append(out, "terminal: "+p)
	}
	out = append(out, "frame: "+frameLevelLine(m.FrameLevel, m.FrameText))
	out = append(out, label.lines()...)
	if server != nil {
		out = append(out, server.line())
	}
	out = append(out, "delivery: "+d.line(inv.Deps.now()))
	return writeLines(inv.Out, out...)
}

// serverBuild asks the team's Brigade server which version it is, nil on
// another backend. Best effort: whatever went wrong, the server did not say.
func (inv Invocation) serverBuild(t *target) *whoamiServer {
	if !t.adapter.OnServer() {
		return nil
	}
	ctx, cancel := context.WithTimeout(context.Background(), serverBudget)
	defer cancel()
	b, err := t.client.ServerBuild(ctx)
	if err != nil {
		inv.logger().Debug("whoami: the team's server did not say its version", log.Err(err))
		return &whoamiServer{}
	}
	return &whoamiServer{Answered: true, Name: protocol.SanitizeAttribute(b.Name), Version: protocol.SanitizeAttribute(b.Version)}
}

// line renders the server for the human form.
func (s *whoamiServer) line() string {
	if !s.Answered {
		return "server: did not answer, so its version is not known"
	}
	return "server: " + strings.TrimSpace(attrLine(s.Name)+" "+attrLine(s.Version))
}

// delivery reads the four facts. Every one is best effort: a file that is
// missing is an answer (no watcher, nothing delivered, nothing held), and
// one that cannot be read leaves its fact out rather than guess it.
func (inv Invocation) delivery(t *target) whoamiDelivery {
	m := t.session
	d := whoamiDelivery{Watcher: WatcherNotRunning}
	if config.Host(m.Harness).Delivery() == config.DeliverPagedSink {
		d.Monitor = "unverified"
		if m.Grok != nil {
			d.Monitor = m.Grok.MonitorState
		}
	}
	if m.SocketPath == "" && !config.Host(m.Harness).Pointed() {
		// A Claude Code session without an inbox socket runs no watcher; a
		// Muse Code or Codex CLI session has none and runs one all the same
		// (cards 88, 107), so for it the word is running or not_running.
		d.Watcher = WatcherNone
	}
	lookup := inv.Deps.Lookup
	if lookup == nil {
		lookup = procutil.Lookup
	}
	if config.Host(m.Harness).Delivery() == config.DeliverPagedSink {
		if life, _ := m.GrokLiveness(lookup); life == sessionmap.GrokDead {
			d.Monitor = "paused"
		}
	}
	if w, alive := inv.liveWatcher(t); alive {
		d.Watcher, d.WatcherVersion = WatcherRunning, protocol.SanitizeAttribute(w.Version)
		// The state file speaks for the watcher that wrote it and no other.
		if s, serr := watchstate.Read(watchstate.Path(t.stateDir, m.ClaudePID)); serr == nil && s.PID == w.PID {
			d.Connection, d.ConnectionSince = s.State, &s.Since
		}
	}
	if info, serr := os.Stat(inbound.SeenPath(t.stateDir, m.BrigadeSessionID)); serr == nil {
		at := info.ModTime().UTC()
		d.LastDeliveryAt = &at
	}
	pending, perr := inbound.FilePendingStore{
		Path: inbound.PendingPath(t.stateDir, m.BrigadeSessionID), SessionID: m.BrigadeSessionID,
	}.Load()
	if perr != nil {
		inv.logger().Debug("whoami: pending file unreadable; held count left out", log.Err(perr))
		return d
	}
	held := 0
	for _, e := range pending.Entries {
		if !e.Released() {
			held++
		}
	}
	d.Held = &held
	inv.logger().Debug("whoami: delivery", slog.String("watcher", d.Watcher), slog.Int("held", held))
	return d
}

// line renders the delivery facts for the human form, as of now.
func (d whoamiDelivery) line(now time.Time) string {
	var parts []string
	if d.Monitor != "" {
		parts = append(parts, "monitor "+enumLine(d.Monitor)+" (last native observation); local ACK is not model receipt; unarmed backlog waits for a monitor")
	}
	switch d.Watcher {
	case WatcherRunning:
		w := "watcher running"
		if d.WatcherVersion != "" {
			w += " (" + attrLine(d.WatcherVersion) + ")"
		}
		if d.ConnectionSince != nil {
			since := agoText(now.Sub(*d.ConnectionSince))
			switch d.Connection {
			case watchstate.Connected:
				w += ", connected for " + since
			case watchstate.Retrying:
				w += ", not connected for " + since + " and retrying"
			case watchstate.Connecting:
				w += ", connecting for " + since
			}
		}
		parts = append(parts, w)
	case WatcherNone:
		parts = append(parts, "no watcher: this session has no inbox socket")
	default:
		parts = append(parts, "watcher not running", "the next prompt starts it again")
	}
	if d.LastDeliveryAt != nil {
		parts = append(parts, "last delivery recorded "+agoText(now.Sub(*d.LastDeliveryAt))+" ago")
	} else {
		parts = append(parts, "no delivery recorded")
	}
	if d.Held != nil {
		parts = append(parts, strconv.Itoa(*d.Held)+" held")
	} else {
		parts = append(parts, "held count not readable")
	}
	return strings.Join(parts, "; ")
}

// agoText renders an age in its largest whole unit: 45s, 12m, 3h, 2d. A
// negative age — a clock that stepped back — reads as 0s.
func agoText(d time.Duration) string {
	switch {
	case d < time.Second:
		return "0s"
	case d < time.Minute:
		return strconv.Itoa(int(d/time.Second)) + "s"
	case d < time.Hour:
		return strconv.Itoa(int(d/time.Minute)) + "m"
	case d < 48*time.Hour:
		return strconv.Itoa(int(d/time.Hour)) + "h"
	default:
		return strconv.Itoa(int(d/(24*time.Hour))) + "d"
	}
}

// frameLevelLine is the level name and, for a custom clause, its length in
// characters (the user's own words, without the fold's trailing space) —
// never the text itself.
func frameLevelLine(level, text string) string {
	line := enumLine(level)
	if level == string(frame.LevelCustom) {
		line += " (" + strconv.Itoa(utf8.RuneCountInString(strings.TrimSpace(text))) + " characters)"
	}
	return line
}
