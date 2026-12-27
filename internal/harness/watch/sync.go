package watch

import (
	"context"
	"errors"
	"log/slog"
	"os"
	"slices"
	"strconv"
	"strings"
	"time"

	adlog "github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/harness/adapterclient"
	"github.com/appshapes/brigade/internal/harness/foldersync"
	"github.com/appshapes/brigade/internal/harness/notice"
	"github.com/appshapes/brigade/internal/harness/polling"
	"github.com/appshapes/brigade/internal/harness/teamfile"
	"github.com/appshapes/brigade/internal/harness/teamstore"
	"github.com/appshapes/brigade/internal/protocol"
)

// DefaultSyncInterval is how often the sync goroutine runs an `apply`
// whatever the roster says (folder-sync plan §4.3): `apply` is idempotent
// and local — it talks to this machine's engine, never the backend — so
// a quiet minute costs one apply, which also refreshes the notice line's
// connected count and restores an attach a replaced watcher's late
// detach dropped.
const DefaultSyncInterval = 60 * time.Second

// DefaultSyncListInterval is how often the sync goroutine reads the
// roster from the backend when the team file's `polling.roster_seconds`
// does not say: an `apply` follows at once when the teammates' peers
// changed, so a teammate who starts a session is introduced within about
// 15 s (P18-6; 60.8 s was measured with the roster read only on the 60 s
// round). 0.25.0 made it 5 min, because the read, with offline sessions
// included, was most of a team's backend egress (measured 2026-10-06);
// 0.26.0 restored 15 s (Rjae's ruling, 2026-10-06), and a team whose plan
// caps egress sets its own value.
const DefaultSyncListInterval = polling.DefaultRosterSeconds * time.Second

// syncNoticeMessageChars caps how much of an adapter's own error message
// the one notice line carries: enough for "syncthing is not on PATH",
// short enough that a chatty adapter cannot fill the next prompt's
// context.
const syncNoticeMessageChars = 160

// syncSetup is the file-sync configuration the hook froze into the by-pid
// map (folder-sync plan §4.3), read once when the watcher starts: the
// hook respawns the watcher when any of it changes (hook/start.go,
// "sync changed"). The zero value (no adapter) runs no sync goroutine.
type syncSetup struct {
	adapter   string
	folders   []string
	root      string
	scope     string
	pluginBin string
	// board is this machine's folder for the team's board of work items
	// (card 263), "" for a team with none: a folder of the team's, not of
	// this repository, shared with every teammate's peer.
	board string
	// served says that the board comes through the team's Brigade server
	// (work item 584), so a machine with no engine has it all the same.
	served bool
	// configDir is this member's store, where the team of the checkout
	// the folders are in is on record (leftOver); "" in a map that does
	// not carry it, and the question is then not asked.
	configDir string
}

// enabled reports whether the map froze a sync configuration.
func (s syncSetup) enabled() bool { return s.adapter != "" }

// runSync is the sync goroutine (folder-sync plan §4.3), started beside
// the injector when the map carries sync members and ended by ctx once
// the session's own exit path has run. It drives the sync adapter through
// its verbs:
//
//   - describe: an adapter that cannot be spawned or answers an error
//     earns ONE notice line (the next prompt prints it) and the goroutine
//     ends — the session goes on without file sync;
//   - attach: the engine runs on this machine with this session counted,
//     and its descriptor becomes this session's sync_peer, heartbeated at
//     the next liveness tick so the roster carries it at once;
//   - apply, immediately after the attach: the project's folders and
//     the peer of every teammate's session that is online now in the
//     same repository (card 60: offline sessions are not read — their
//     machines run no Brigade engine, so their peers could not connect,
//     and their rows were two thirds of the roster's bytes; a peer
//     introduced earlier stays configured, the adapter removes none);
//     and, for a team with a board (card 263), the board's folder in
//     the same apply, marked as the team's, with the peer of every
//     teammate's online session whatever its repository beside the
//     repository's own;
//   - then rounds on two tickers: the roster is read every
//     SyncListInterval (a failed read waits for the next one, and until a
//     read succeeds nothing is applied), and apply runs
//     again when the teammates' peers changed, once more at the round
//     after an apply that changed them (a peer just introduced connects a
//     moment after that apply reported it, and this one refreshes the
//     notice's count), every SyncInterval with the peers of the last read,
//     or when the last one failed. `attach` is repeated before each of
//     these applies (it is idempotent) so a reference a replaced watcher's
//     late `detach` dropped is restored within one SyncInterval;
//   - detach, on the way out: the engine stops with the last session.
//
// attach and detach carry the watcher's own pid, so the adapter can prune
// this session's reference if the watcher dies without its exit path.
// The adapter's results are logged as scalars only — counts and states,
// never a body — and each apply's summary is the notice line when it
// changed.
func (w *watcher) runSync(ctx context.Context) {
	client := &foldersync.Client{
		Adapter:   w.sync.adapter,
		PluginBin: w.sync.pluginBin,
		StateDir:  w.rc.env.StateDir,
		PID:       os.Getpid(),
		Environ:   w.environ,
		Logger:    w.log,
		Command:   w.deps.SyncCommand,
	}
	desc, err := client.Describe(ctx)
	if err != nil {
		w.syncUnavailable(ctx, err)
		return
	}
	w.log.Info("sync adapter described",
		slog.String("sync_adapter", w.sync.adapter), slog.String("name", protocol.SanitizeAttribute(desc.Name)),
		slog.String("version", protocol.SanitizeAttribute(desc.Version)), slog.Int("folders", len(w.sync.folders)),
		slog.Bool("board", w.sync.board != ""))
	// The detach is registered before the first attach: an attach that
	// counted this session in and then failed (or was cut short by the
	// session's end) must not leave the reference behind, and detach is
	// idempotent.
	defer w.syncDetach(client)
	if err := w.syncAttach(ctx, client); err != nil {
		w.syncUnavailable(ctx, err)
		return
	}
	listTick := time.NewTicker(w.deps.SyncListInterval)
	defer listTick.Stop()
	applyTick := time.NewTicker(w.deps.SyncInterval)
	defer applyTick.Stop()
	var (
		lastSummary string
		peers       syncPeerSets // the teammates' peers of the last roster read
		listed      bool         // a roster read has succeeded
		readDue     = true       // the roster is to be read this round
		applied     string       // the peer set of the last apply that completed
		applyDue    = true       // an apply is due: the first, SyncInterval's, or a retry
		followUp    bool         // the last apply introduced a change: apply once more
		attached    = true       // the attach above stands for the first apply
	)
	for {
		if readDue {
			if p, ok := w.syncRoster(ctx); ok {
				peers, listed = p, true
			}
			// A failed read, the first or a later one, waits for the next
			// SyncListInterval: a backend that answers nothing (an outage,
			// a plan's limit) is asked no more often than one that answers.
			// Until a read succeeds nothing is applied; afterwards the last
			// peers stand.
			readDue = false
		}
		if set := peerSet(peers); listed && (applyDue || set != applied || followUp) {
			if !attached {
				if err := w.syncAttach(ctx, client); err != nil && ctx.Err() == nil {
					w.log.Warn("sync attach failed; the last peer stands", slog.String("code", string(codeOf(err))), adlog.Err(err))
				}
			}
			attached = false
			applyDue = true
			if summary := w.syncApply(ctx, client, peers); summary != "" {
				// A peer that apply has just introduced connects a moment
				// later, after this apply reported it unconnected: one
				// more apply at the next round refreshes the notice's
				// count rather than a SyncInterval on.
				followUp = set != applied
				applied, applyDue = set, false
				if summary != lastSummary {
					lastSummary = summary
					w.writeNotice(notice.TopicSync, summary)
				}
			}
		}
		select {
		case <-ctx.Done():
			return
		case <-listTick.C:
			readDue = true
		case <-applyTick.C:
			applyDue = true
		}
	}
}

// syncPeerSets is the teammates' peers of one roster read: repo, those
// of the sessions in this session's repository, which the project's
// folders are shared with; and team, those of every session of the team,
// which its board is shared with (card 263; empty for a team with none).
type syncPeerSets struct {
	repo []foldersync.Peer
	team []foldersync.Peer
}

// peerSet is a canonical form of a round's peers — the descriptors of
// each set, sorted — so a round can tell whether the teammates changed.
func peerSet(peers syncPeerSets) string {
	sorted := func(list []foldersync.Peer) string {
		ds := make([]string, 0, len(list))
		for _, p := range list {
			ds = append(ds, p.Peer)
		}
		slices.Sort(ds)
		return strings.Join(ds, "\n")
	}
	if len(peers.team) == 0 {
		return sorted(peers.repo)
	}
	return sorted(peers.repo) + "\n\nteam\n" + sorted(peers.team)
}

// syncRoster reads the teammates' peers for this round; false (logged)
// when the roster could not be read: the peers of the last read that
// succeeded stand, and runSync decides when to read again.
func (w *watcher) syncRoster(ctx context.Context) (syncPeerSets, bool) {
	own := ""
	if p := w.syncPeer.Load(); p != nil {
		own, _ = foldersync.PeerFor(w.sync.adapter, *p)
	}
	peers, err := w.syncPeers(ctx, own)
	if err != nil {
		if ctx.Err() == nil {
			w.log.Warn("sync: the roster could not be read; the last peers stand",
				slog.String("code", string(codeOf(err))), adlog.Err(err))
		}
		return syncPeerSets{}, false
	}
	return peers, true
}

// syncAttach runs `attach` and publishes the descriptor: stored into
// syncPeer with the adapter's prefix (the wire form, §4.3), and — when it
// is new — heartbeated at the next liveness tick rather than the next
// heartbeat interval, so teammates' next `apply` can introduce it.
func (w *watcher) syncAttach(ctx context.Context, client *foldersync.Client) error {
	res, err := client.Attach(ctx, w.sessionID)
	if err != nil {
		return err
	}
	wire := foldersync.WirePeer(w.sync.adapter, res.Peer)
	if old := w.syncPeer.Load(); old == nil || *old != wire {
		w.syncPeer.Store(&wire)
		w.state.heartbeatSoon()
		w.log.Info("sync attached; the next heartbeat carries the peer", slog.String("sync_adapter", w.sync.adapter))
	}
	return nil
}

// syncApply is one `apply` with the folders and the round's teammates'
// peers: the project's folders, for the peers of the repository's
// sessions, and — for a team with a board (card 263) — the board's
// folder, marked as the team's, for the peers of the whole team's. The
// folders' ids and labels carry the repository's name the hook froze
// (card 42), not the session's workspace label; the board's id carries
// the team alone. It returns the summary line for the notice, or "" when
// the apply did not complete (logged; the next round tries again).
func (w *watcher) syncApply(ctx context.Context, client *foldersync.Client, peers syncPeerSets) string {
	folders := foldersync.Folders(w.teamRef, w.sync.root, w.sync.scope, w.sync.folders)
	root := w.sync.root
	leftOver := w.leftOver()
	if leftOver {
		// Asked for nothing of the checkout: no folder of it, and no root
		// either, which is what an adapter pauses a dropped folder by.
		folders, root = nil, ""
		if w.sync.board == "" {
			return leftOverSummary
		}
	}
	offered := len(peers.repo)
	if w.sync.board != "" {
		// The board is Brigade's own folder, private like the state
		// directory it is under; an adapter would create it with a
		// project folder's mode. A failure here is the adapter's to
		// report as a folder it could not use.
		if err := os.MkdirAll(w.sync.board, 0o700); err != nil {
			w.log.Warn("sync: the board folder could not be created", adlog.Err(err))
		}
		folders = append(folders, foldersync.BoardFolder(w.teamRef, w.sync.board))
		// Every peer of the repository's sessions is one of the team's.
		offered = len(peers.team)
	}
	res, err := client.Apply(ctx, w.sessionID, foldersync.ApplySet{Folders: folders, Peers: peers.repo, TeamPeers: peers.team, Root: root})
	if err != nil {
		if ctx.Err() == nil {
			w.log.Warn("sync apply failed", slog.String("code", string(codeOf(err))), adlog.Err(err))
		}
		return ""
	}
	states := make([]string, 0, len(res.Folders))
	for _, f := range res.Folders {
		states = append(states, protocol.SanitizeAttribute(f.State))
	}
	summary, connected := syncSummary(res, folders)
	if leftOver {
		summary += "; " + leftOverNote
	}
	w.log.Info("sync applied",
		slog.Int("folders", len(res.Folders)), slog.Int("peers_offered", offered),
		slog.Int("peers", len(res.Peers)), slog.Int("connected", connected),
		slog.String("folder_states", strings.Join(states, ",")))
	return summary
}

// leftOverNote is what a session says of a checkout that is another
// team's now, and leftOverSummary the whole notice of one that has no
// board to share either.
const (
	leftOverNote    = "this checkout is joined to another team now, and this session leaves its folders to that team's sessions"
	leftOverSummary = "Brigade sync: " + leftOverNote
)

// leftOver reports whether the checkout this session started in is joined,
// in this member's own store, to another team than the session's (work
// item 276). Such a session is left over from the checkout's earlier team.
// It is still a member of that team, so its messages and its board go on,
// and it stops asking for the checkout's folders: the adapter reads the
// team file fresh every round and moves a folder to the team the file
// names (work item 275), so a working tree switched to a branch whose
// file still names the earlier team, an old branch, a bisect, a revert,
// would have a left-over session move the folder back and share it with
// the earlier team's devices again. The store is the member's own consent,
// which no commit changes.
//
// The checkout asked about is the one the folders are in, the sync root's,
// which is not always the one the session registered in: a session that
// began again from a second checkout of its team shares that one's folders.
//
// The store is read at every apply, a round a minute. A checkout that has
// no record, or whose record cannot be read, is treated as before: the
// session asks. A read that fails after the session was found left over
// changes nothing, though: the last answer stands until the store is read
// again, because one round's asking is enough to move a folder back. Only
// runSync's goroutine calls it.
func (w *watcher) leftOver() bool {
	if w.sync.root == "" || w.sync.configDir == "" {
		return false
	}
	checkout, err := teamfile.Canonicalize(w.sync.root)
	if err != nil {
		return w.wasLeftOver
	}
	pin, pinned, err := teamstore.LookupPin(w.sync.configDir, checkout)
	if err != nil {
		if w.wasLeftOver {
			w.log.Warn("sync: this member's record of the checkout's team could not be read; the last answer stands", adlog.Err(err))
		}
		return w.wasLeftOver
	}
	now := pinned && pin.TeamRef != "" && pin.TeamRef != w.teamRef
	if now != w.wasLeftOver {
		w.log.Info("sync: the checkout's team on this member's record", slog.Bool("another_team", now))
	}
	w.wasLeftOver = now
	return now
}

// syncSummary is an apply's notice line — `Brigade sync: <f> folders, <c>
// of <p> peers connected`, where f counts the folders the adapter
// reported but a paused one the project no longer lists, followed by `;
// 1 folder is held by another checkout` (or `; <n> folders are held …`)
// when the adapter reported conflict_path for any, and by `; 1 folder no
// longer listed is paused` (or `; <n> folders no longer listed are
// paused`) for a folder it reported paused that the project no longer
// lists — and the connected count.
func syncSummary(res *foldersync.ApplyResult, listed []foldersync.Folder) (string, int) {
	connected := 0
	for _, p := range res.Peers {
		if p.Connected {
			connected++
		}
	}
	ids := make(map[string]bool, len(listed))
	for _, f := range listed {
		ids[f.ID] = true
	}
	shown, held, paused := 0, 0, 0
	for _, f := range res.Folders {
		if f.State == foldersync.StatePaused && !ids[f.ID] {
			paused++
			continue
		}
		shown++
		if f.State == foldersync.StateConflictPath {
			held++
		}
	}
	line := "Brigade sync: " + strconv.Itoa(shown) + " folders, " +
		strconv.Itoa(connected) + " of " + strconv.Itoa(len(res.Peers)) + " peers connected"
	switch {
	case held == 1:
		line += "; 1 folder is held by another checkout"
	case held > 1:
		line += "; " + strconv.Itoa(held) + " folders are held by another checkout"
	}
	switch {
	case paused == 1:
		line += "; 1 folder no longer listed is paused"
	case paused > 1:
		line += "; " + strconv.Itoa(paused) + " folders no longer listed are paused"
	}
	return line, connected
}

// syncPeers reads the roster through the watcher's own backend client
// (online sessions only, card 60) and keeps the teammates' peers this adapter
// can use: not this session, and a sync_peer carrying THIS adapter's
// prefix, which is stripped. For the project's folders (repo) they are
// the peers of the sessions with the same workspace_label — by default
// the repository's name, so a session is introduced to the sessions of
// its own repository; the folder ids are kept apart by the repository's
// name itself (foldersync.FolderID), whatever label a member chose. A
// session that shares no workspace label cannot tell its repository's
// sessions from the rest, so it offers no peer for them at all. For the
// team's board (team, card 263) they are the peers of every session of
// the team, whatever its label: the board is the team's, and a teammate
// in another repository holds it too. In each set a descriptor is
// offered once, and never this machine's own (another session here
// shares its engine).
func (w *watcher) syncPeers(ctx context.Context, own string) (syncPeerSets, error) {
	lctx, cancel := context.WithTimeout(ctx, adapterclient.DefaultTimeout)
	defer cancel()
	list, err := w.client.ListSessions(lctx, false)
	if err != nil {
		return syncPeerSets{}, err
	}
	label := w.state.snapshot().workspaceLabel
	peers := syncPeerSets{repo: []foldersync.Peer{}, team: []foldersync.Peer{}}
	seenRepo, seenTeam := map[string]bool{own: true}, map[string]bool{own: true}
	for _, rec := range list.Sessions {
		if rec.IsSelf || rec.SyncPeer == nil {
			continue
		}
		d, ok := foldersync.PeerFor(w.sync.adapter, *rec.SyncPeer)
		if !ok {
			continue
		}
		peer := foldersync.Peer{Peer: d, Label: foldersync.PeerLabel(rec.HumanLabel, rec.PrincipalRef)}
		if w.sync.board != "" && !seenTeam[d] {
			seenTeam[d] = true
			peers.team = append(peers.team, peer)
		}
		if label != "" && rec.WorkspaceLabel != nil && *rec.WorkspaceLabel == label && !seenRepo[d] {
			seenRepo[d] = true
			peers.repo = append(peers.repo, peer)
		}
	}
	return peers, nil
}

// syncDetach runs `detach` on the way out, with its own budget: ctx has
// already ended by then, and the engine must still hear that this session
// is gone.
func (w *watcher) syncDetach(client *foldersync.Client) {
	ctx, cancel := context.WithTimeout(context.Background(), foldersync.CallTimeout)
	defer cancel()
	res, err := client.Detach(ctx, w.sessionID)
	if err != nil {
		w.log.Warn("sync detach failed", slog.String("code", string(codeOf(err))), adlog.Err(err))
		return
	}
	w.log.Info("sync detached", slog.Bool("stopped", res.Stopped))
}

// syncUnavailable is the one notice for an adapter the session cannot
// use; the goroutine ends after it and the session runs without file
// sync until its next start. A failure that is only the session ending
// (ctx done: the call was cut short) earns no notice — there is no next
// prompt to print it at, and the adapter was not shown unusable.
func (w *watcher) syncUnavailable(ctx context.Context, err error) {
	if ctx.Err() != nil {
		w.log.Info("sync adapter call cut short by the session's end", slog.String("sync_adapter", w.sync.adapter))
		return
	}
	w.log.Warn("sync adapter unavailable; file sync is off for this session",
		slog.String("sync_adapter", w.sync.adapter), slog.String("code", string(codeOf(err))), adlog.Err(err))
	if w.sync.served && len(w.sync.folders) == 0 {
		// The board was all there was to sync, and it comes without an
		// engine: nothing is missing that anyone would act on.
		return
	}
	w.writeNotice(notice.TopicSync, syncUnavailableNotice(w.sync.adapter, err))
}

// syncUnavailableNotice renders that notice: an external adapter missing
// from PATH is named as the executable the user would install; the
// bundled adapter's executable missing is the plugin's own binary, which
// no PATH holds; any other failure carries its code and the adapter's own
// message, sanitised onto one capped line (it is local text from the
// user's own adapter, and it is the one place a "syncthing is not on
// PATH" can reach the human).
func syncUnavailableNotice(adapter string, err error) string {
	name := protocol.SanitizeAttribute(adapter)
	if foldersync.IsNotFound(err) {
		if adapter == foldersync.BundledAdapter {
			return "Brigade sync: the plugin's brigade binary could not be run; file sync is off for this session"
		}
		return "Brigade sync: " + foldersync.ExternalPrefix + name + " is not on PATH; file sync is off for this session"
	}
	code, msg := codeOf(err), ""
	var perr *protocol.Error
	if errors.As(err, &perr) && perr != nil {
		msg = strings.Join(strings.Fields(protocol.Sanitize(perr.Message)), " ")
		msg = protocol.TruncateRunes(msg, syncNoticeMessageChars)
	}
	detail := string(code)
	if msg != "" {
		detail += ": " + msg
	}
	return "Brigade sync: the " + name + " sync adapter is not usable (" + detail + "); file sync is off for this session"
}
