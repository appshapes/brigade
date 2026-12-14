//go:build !windows

package e2e

import (
	"bytes"
	"context"
	"encoding/json/v2"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"syscall"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/foldersync"
	"github.com/appshapes/brigade/internal/harness/teamfile"
	"github.com/appshapes/brigade/internal/harness/teamstore"
	"github.com/appshapes/brigade/internal/harness/teamstore/write"
	"github.com/appshapes/brigade/internal/procutil"
	"github.com/appshapes/brigade/internal/testutil"
	"github.com/appshapes/brigade/internal/testutil/fakesock"
)

// syncthingVar opts in to the one e2e test that runs the real `syncthing`
// on PATH. `make test` stays hermetic without it: no daemon, no network,
// no port 22000.
const syncthingVar = "BRIGADE_TEST_SYNCTHING"

// Hang catchers for the smoke, never performance bounds (plan 7.3):
// waitSync covers the watcher's roster read (every 15 s: the rig's team
// file sets the `polling` member's roster_seconds to 15, where the default
// is 300 — a peer published after a session's last read is introduced at
// the next one, since the 60 s re-apply reuses the last read's peers) plus
// Syncthing's discovery;
// waitFile covers a transfer, which Syncthing starts after its filesystem
// watcher's 10 s delay.
const (
	waitSync  = 180 * time.Second
	waitFile  = 120 * time.Second
	pollSync  = 500 * time.Millisecond
	syncLabel = "smoke"
	syncDir   = "shared"
	// syncOrigin is the `origin` remote both checkouts of the smoke's one
	// repository have, and syncRepo the name in it: the folder ids carry
	// it (card 42), whatever the checkouts' directories are called.
	syncOrigin = "git@git.example.invalid:smoke/smoke-repository.git"
	syncRepo   = "smoke-repository"
)

// syncStatus is the --json result of `brigade sync status`, the members
// this file reads.
type syncStatus struct {
	Sync       string                   `json:"sync"`
	Running    bool                     `json:"running"`
	Peer       string                   `json:"peer"`
	Folders    []foldersync.FolderState `json:"folders"`
	Peers      []syncStatusPeer         `json:"peers"`
	Configured []foldersync.Folder      `json:"configured"`
}

type syncStatusPeer struct {
	Peer      string `json:"peer"`
	Connected bool   `json:"connected"`
}

// A syncBackend is what the real-Syncthing tests ask of the backend the
// team is on. No file travels through a backend: what file sync needs of
// one is a session's `sync_peer` and `workspace_label`, read back from
// the roster. So each test's body is one for every backend, and these are
// the differences: the fs adapter (fsBackend), or a team on a Brigade
// server through the bundled `rest` adapter (serverBackend).
type syncBackend struct {
	// env is a session's hook environment, and hook runs one of its
	// lifecycle hooks.
	env  func(session) []string
	hook func(s session, sub, doc string) result
	// join makes bob's machine a member of the team in his own checkout,
	// before his session's first attached start.
	join func(bob session, checkout string)
	// files is the directory the backend keeps its own files in; "" for
	// one that keeps none on disk.
	files string
	// tokenNowhere fails the test when a session's messaging token is in
	// a file the run left behind.
	tokenNowhere func(token string)
}

// fsBackend is the fs adapter behind the rig's recording wrapper: bob is
// a member since createTeam, so his checkout needs only its pin.
func (r *rig) fsBackend() syncBackend {
	return syncBackend{
		env:          r.env,
		hook:         r.hook,
		join:         func(_ session, checkout string) { r.pinCheckout(checkout, r.configDirB) },
		files:        r.root,
		tokenNowhere: r.assertTokenNowhere,
	}
}

// syncthingOnPath is the opt-in of every test here: the real `syncthing`
// on PATH, or a skip.
func syncthingOnPath(t *testing.T) string {
	t.Helper()
	if os.Getenv(syncthingVar) != "1" {
		t.Skip("set " + syncthingVar + "=1 to run against the syncthing on PATH")
	}
	syncthing, err := exec.LookPath("syncthing")
	if err != nil {
		t.Fatalf("%s=1 but syncthing is not on PATH: %v", syncthingVar, err)
	}
	return syncthing
}

// TestTwoSessionsSyncAFolderThroughSyncthing is the real-binary smoke of
// the folder-sync plan (§5.2): two personas on this machine, each with its
// own config dir, state dir and checkout of one repository whose
// .brigade.json lists a `sync` folder, the fs adapter as the backend, the
// hooks as real processes and the REAL detached watchers driving the
// bundled Syncthing adapter — so two dedicated Syncthing instances, one
// per state dir.
//
//  1. SessionStart for both says file sync is on; the roster shows both
//     sessions carrying a `syncthing:` sync_peer; each session's `brigade
//     sync status` reports its engine running with the folder configured
//     and the other instance's device connected.
//  2. A file alice writes appears at bob's, and one bob writes at alice's.
//  3. One file edited on both sides within a second leaves a
//     .sync-conflict-* copy on at least one side.
//  4. SessionEnd for alice stops her instance (no other session of hers
//     references it: its pidfile and process are gone) while bob's runs
//     on; SessionEnd for bob stops his.
//  5. U-25: neither instance's API key is on any argv while they run, nor
//     in any file under the rig but the instance's own config.xml.
//
// Every duration measured is logged; every wait is a hang catcher.
func TestTwoSessionsSyncAFolderThroughSyncthing(t *testing.T) {
	syncthing := syncthingOnPath(t)
	r := newRig(t)
	r.createTeam()
	r.twoSessionsSyncAFolder(syncthing, r.fsBackend())
}

// twoSessionsSyncAFolder is the smoke above on the team the rig's checkout
// names, whatever backend b it is on.
func (r *rig) twoSessionsSyncAFolder(syncthing string, b syncBackend) {
	t := r.t
	pathDir := r.bundledSync(syncthing)

	// The team file gains the sync member; bob's checkout is a second
	// directory holding the identical file, joined in his own store. Both
	// are checkouts of one repository: the same `origin`.
	raw := r.teamFileWithSync(syncDir)
	bobCheckout := filepath.Join(r.dirs.Root, "checkout-bob")
	r.writeCheckout(r.checkout, syncOrigin, raw)
	r.writeCheckout(bobCheckout, syncOrigin, raw)

	// Two sessions with sockets (a watcher runs only for one), bob's with
	// his own state dir and checkout, both with one workspace label of
	// their own choosing: only sessions of the same label are introduced,
	// and the folder's id carries the repository's name, not the label.
	sockA, sockB := fakesock.New(t), fakesock.New(t)
	tokenA := "cc-messaging-secret-A-MUST-NOT-LEAK-" + testutil.RunID()
	tokenB := "cc-messaging-secret-B-MUST-NOT-LEAK-" + testutil.RunID()
	alice := r.newSession("alice", "", aliceName, sockA.Path(), tokenA)
	bob := r.newSession("bob", "", bobName, sockB.Path(), tokenB)
	bob.cwd = bobCheckout
	r.ownStateHome(&bob, "xdg-state-bob")
	for _, s := range []*session{&alice, &bob} {
		s.extraEnv = []string{"PATH=" + r.emptyPath + string(os.PathListSeparator) + pathDir, config.OptionWorkspaceLabel + "=" + syncLabel}
	}
	b.join(bob, bobCheckout)
	homes := map[string]string{
		"alice": filepath.Join(r.stateDirOf(alice), "sync", "syncthing"),
		"bob":   filepath.Join(r.stateDirOf(bob), "sync", "syncthing"),
	}
	// Runs before the rig's own reaping (Cleanup is LIFO): the watchers
	// first, whose exit detaches, then any instance a failed run left.
	t.Cleanup(func() {
		r.reapWatchers()
		for _, home := range homes {
			stopDaemon(t, home)
		}
	})

	// --- 1. start, publish, configure, connect ------------------------------
	start := time.Now()
	for _, s := range []session{alice, bob} {
		res := b.hook(s, "session-start", s.hookDoc("SessionStart", map[string]any{"source": "startup"}))
		if !strings.Contains(res.stdout, "Brigade: file sync on: 1 folder(s) through syncthing.") {
			t.Fatalf("session-start for %s did not turn file sync on:\nstdout: %s\nstderr: %s", s.profile, res.stdout, res.stderr)
		}
		if m := r.mustMap(s); m.SyncAdapter != "syncthing" || strings.Join(m.SyncFolders, ",") != syncDir || m.SyncScope != syncRepo || m.PluginBin != r.pluginBin {
			t.Fatalf("%s's map: sync %q %v scope %q plugin_bin %q", s.profile, m.SyncAdapter, m.SyncFolders, m.SyncScope, m.PluginBin)
		}
		r.liveWatcher(s)
	}
	mA, mB := r.mustMap(alice), r.mustMap(bob)

	peers := map[string]string{} // session id → descriptor
	testutil.Eventually(t, waitLong, pollSync, func() bool {
		roster := jsonResult[rosterResult](t, r.mustRun(b.env(alice), "", "sessions", "--json").stdout)
		for _, rec := range roster.Sessions {
			if rec.SyncPeer != nil {
				if d, ok := strings.CutPrefix(*rec.SyncPeer, "syncthing:"); ok {
					peers[rec.SessionID] = d
				}
			}
		}
		return peers[mA.BrigadeSessionID] != "" && peers[mB.BrigadeSessionID] != ""
	})
	t.Logf("both sessions carried a syncthing: sync_peer %s after the first SessionStart", time.Since(start).Round(time.Millisecond))
	devA, devB := peers[mA.BrigadeSessionID], peers[mB.BrigadeSessionID]
	if devA == devB {
		t.Fatalf("both sessions published one device id %s: one instance, not two", devA)
	}

	status := func(s session) syncStatus {
		t.Helper()
		return jsonResult[syncStatus](t, r.mustRun(b.env(s), "", "sync", "status", "--json").stdout)
	}
	folderID := foldersync.FolderID(r.teamRef, syncRepo, syncDir)
	configured := func(st syncStatus, root string) bool {
		for _, f := range st.Folders {
			if f.ID == folderID && samePath(f.Path, filepath.Join(root, syncDir)) {
				return true
			}
		}
		return false
	}
	peerState := func(st syncStatus, dev string) (listed, connected bool) {
		for _, p := range st.Peers {
			if p.Peer == dev {
				return true, p.Connected
			}
		}
		return false, false
	}
	var introduced, connected time.Duration
	testutil.Eventually(t, waitSync, pollSync, func() bool {
		sa, sb := status(alice), status(bob)
		if !sa.Running || !sb.Running || sa.Peer != devA || sb.Peer != devB {
			t.Fatalf("sync status: alice running=%v peer=%s, bob running=%v peer=%s", sa.Running, sa.Peer, sb.Running, sb.Peer)
		}
		la, ca := peerState(sa, devB)
		lb, cb := peerState(sb, devA)
		if introduced == 0 && la && lb {
			introduced = time.Since(start)
			// Brigade introduced each to the other, from the roster.
			// Finding the other's address is Syncthing's discovery, which
			// this machine may not offer the rig (reachOnLoopback).
			reachOnLoopback(t, homes["alice"], devB, homes["bob"])
			reachOnLoopback(t, homes["bob"], devA, homes["alice"])
		}
		if !configured(sa, r.checkout) || !configured(sb, bobCheckout) || !ca || !cb {
			return false
		}
		connected = time.Since(start)
		return true
	})
	t.Logf("each instance listed the other's device %s after the first SessionStart; both reported it connected at %s (%s after both were introduced)",
		introduced.Round(time.Millisecond), connected.Round(time.Millisecond), (connected - introduced).Round(time.Millisecond))
	// Each instance listens on a port of its own (listen-port), never
	// Syncthing's default 22000, so neither shares a port with the other
	// or with a Syncthing the person runs; how they connected, in
	// Syncthing's own words, is worth recording.
	listen := map[string]string{}
	for name, home := range homes {
		raw, err := os.ReadFile(filepath.Join(home, "listen-port")) //nolint:gosec // G304: the instance's own file under the test's tree
		if err != nil {
			t.Fatalf("%s's instance has no listen-port: %v", name, err)
		}
		listen[name] = strings.TrimSpace(string(raw))
		if listen[name] == "22000" || listen[name] == "" {
			t.Fatalf("%s's instance listens on %q, want a port of its own", name, listen[name])
		}
	}
	if listen["alice"] == listen["bob"] {
		t.Fatalf("both instances kept listen port %s", listen["alice"])
	}
	t.Logf("listen ports: alice %s, bob %s", listen["alice"], listen["bob"])
	// A fresh instance starts on Syncthing's default (22000) before attach
	// patches its listen addresses; once patched it must hold no 22000
	// listener. Measured with lsof where the machine has it, by process
	// group: daemon.pid names Syncthing's monitor process (v2.1.5 runs one
	// even with --no-restart), and its child — in the group the Setsid
	// start made — holds the sockets.
	if lsof, err := exec.LookPath("lsof"); err == nil {
		for name, home := range homes {
			pid := strconv.Itoa(daemonPID(t, home))
			var ports string
			for deadline := time.Now().Add(waitLong); ; time.Sleep(pollSync) {
				out, _ := exec.CommandContext(t.Context(), lsof, "-nP", "-a", "-g", pid, "-iTCP", "-sTCP:LISTEN").Output() //nolint:gosec // G204: lsof found on PATH, an argv array, and a pid this test read
				ports = string(out)
				if strings.Contains(ports, ":"+listen[name]+" ") && !strings.Contains(ports, ":22000 ") {
					break
				}
				if time.Now().After(deadline) {
					t.Fatalf("%s's instance (pid %s) TCP listeners after %s, want %s and not 22000:\n%s", name, pid, waitLong, listen[name], ports)
				}
			}
			t.Logf("%s's instance listens (TCP) on its own port %s and not on 22000", name, listen[name])
		}
	} else {
		t.Log("no lsof on this machine: the instances' listeners were not inspected")
	}
	for _, name := range []string{"alice", "bob"} {
		for _, line := range engineLog(t, homes[name], "listener starting", "Failed to listen", "Established secure connection") {
			t.Logf("%s's syncthing.log: %s", name, line)
		}
	}
	for name, home := range homes {
		if _, err := os.Stat(filepath.Join(home, "daemon.pid")); err != nil {
			t.Fatalf("%s's instance has no daemon.pid: %v", name, err)
		}
	}
	// The notice follows each apply; the apply after the one that
	// introduced the other device (at the next roster read) reports it
	// connected. A prompt prints the notice only when it changed.
	var notices []string
	testutil.Eventually(t, waitSync, pollSync, func() bool {
		res := b.hook(alice, "prompt", alice.hookDoc("UserPromptSubmit", map[string]any{"permission_mode": "default", "prompt": "never read"}))
		if out := strings.TrimSpace(res.stdout); out != "" {
			notices = append(notices, out)
		}
		return strings.Contains(res.stdout, "Brigade sync: 1 folders, 1 of 1 peers connected")
	})
	t.Logf("alice's prompts printed %q; the last %s after the first SessionStart", notices, time.Since(start).Round(time.Millisecond))

	// --- 5 (while running). U-25: no API key on any argv ------------------------
	keys := map[string]string{"alice": apiKey(t, homes["alice"]), "bob": apiKey(t, homes["bob"])}
	ps := psArgs(t)
	for name, home := range homes {
		if !strings.Contains(ps, home) {
			t.Fatalf("ps shows no process naming %s's instance home: the argv check is not live\n%s", name, ps)
		}
		if strings.Contains(ps, keys[name]) {
			t.Errorf("%s's instance API key is on a process's argv", name)
		}
	}

	// --- 2. a file each way ---------------------------------------------------
	aliceDir, bobDir := filepath.Join(r.checkout, syncDir), filepath.Join(bobCheckout, syncDir)
	took := syncFile(t, aliceDir, bobDir, "from-alice.txt", "written in alice's checkout\n")
	t.Logf("alice's file appeared in bob's checkout %s after it was written", took.Round(time.Millisecond))
	took = syncFile(t, bobDir, aliceDir, "from-bob.txt", "written in bob's checkout\n")
	t.Logf("bob's file appeared in alice's checkout %s after it was written", took.Round(time.Millisecond))

	// --- 3. a conflict ----------------------------------------------------------
	took = syncFile(t, aliceDir, bobDir, "both.txt", "the base both sides start from\n")
	t.Logf("the conflict's base reached bob %s after it was written", took.Round(time.Millisecond))
	edited := time.Now()
	writeFile(t, filepath.Join(aliceDir, "both.txt"), "alice's edit, the longer of the two\n")
	writeFile(t, filepath.Join(bobDir, "both.txt"), "bob's edit\n")
	gap := time.Since(edited)
	if gap >= time.Second {
		t.Fatalf("the two edits were %s apart, not within a second", gap)
	}
	var copies []string
	testutil.Eventually(t, waitFile, pollSync, func() bool {
		copies = nil
		for _, dir := range []string{aliceDir, bobDir} {
			m, _ := filepath.Glob(filepath.Join(dir, "both.sync-conflict-*"))
			copies = append(copies, m...)
		}
		return len(copies) > 0
	})
	t.Logf("edits %s apart; a conflict copy appeared %s later: %v", gap.Round(time.Microsecond), time.Since(edited).Round(time.Millisecond), relTo(r.dirs.Root, copies))

	// --- 4. the engines stop with their last session ------------------------------
	pidA, pidB := daemonPID(t, homes["alice"]), daemonPID(t, homes["bob"])
	ended := time.Now()
	b.hook(alice, "session-end", alice.hookDoc("SessionEnd", map[string]any{"reason": "other"}))
	testutil.Eventually(t, waitLong, pollEvery, func() bool {
		_, err := os.Lstat(filepath.Join(homes["alice"], "daemon.pid"))
		return !alive(pidA) && os.IsNotExist(err)
	})
	t.Logf("alice's instance (pid %d) and its pidfile were gone %s after her session-end", pidA, time.Since(ended).Round(time.Millisecond))
	if refs, err := os.ReadDir(filepath.Join(homes["alice"], "refs")); err != nil || len(refs) != 0 {
		t.Errorf("alice's refs after her session-end: %v %v", refs, err)
	}
	if !alive(pidB) {
		t.Fatal("bob's instance stopped with alice's session")
	}
	ended = time.Now()
	b.hook(bob, "session-end", bob.hookDoc("SessionEnd", map[string]any{"reason": "other"}))
	testutil.Eventually(t, waitLong, pollEvery, func() bool {
		_, err := os.Lstat(filepath.Join(homes["bob"], "daemon.pid"))
		return !alive(pidB) && os.IsNotExist(err)
	})
	t.Logf("bob's instance (pid %d) and its pidfile were gone %s after his session-end", pidB, time.Since(ended).Round(time.Millisecond))

	// --- 5. U-25: the keys in no file but their own config ----------------------
	// Syncthing keeps the key in config.xml and, measured with v2.1.5, in
	// the config.xml.v0 it archives when it first migrates a fresh config:
	// both are its own files in the instance's home. Anywhere else is a
	// leak.
	for name, key := range keys {
		found := false
		for _, hit := range tokenHits(t, key, r.dirs.Root) {
			if filepath.Dir(hit) == homes[name] && strings.HasPrefix(filepath.Base(hit), "config.xml") {
				if hit == filepath.Join(homes[name], "config.xml") {
					found = true
				}
				continue
			}
			t.Errorf("%s's instance API key appears in %s", name, hit)
		}
		if !found {
			t.Errorf("the key walk did not find %s's key in its own config.xml: the walk is not live", name)
		}
	}
	b.tokenNowhere(tokenA)
	b.tokenNowhere(tokenB)
}

// The two repositories of TestTwoRepositoriesOfOneTeamSyncApart, and the
// one folder both list.
const (
	webOrigin = "git@git.example.invalid:team/web.git"
	apiOrigin = "https://git.example.invalid/team/api"
	webRepo   = "web"
	apiRepo   = "api"
	teamDir   = ".brigade"
)

// TestTwoRepositoriesOfOneTeamSyncApart is card 42's case with the real
// binaries: ONE team across TWO repositories, both carrying the same
// .brigade.json with the same `sync.folders`, on a machine that holds a
// checkout of each — and a teammate's machine that holds both too. Two
// personas, each with one state dir (so one Syncthing instance serves
// both of a persona's sessions) and two checkouts.
//
//  1. SessionStart in all four checkouts turns file sync on and freezes
//     the repository's name as the folder ids' scope.
//  2. The two repositories' folders have two ids, the same on both
//     machines, and both replace the one id they shared before 0.16.0.
//  3. On each machine both folders are held at their own paths — neither
//     is `conflict_path` — and the notice names no folder held by another
//     checkout.
//  4. A file written in one repository's folder reaches the teammate's
//     checkout of THAT repository, and neither checkout of the other.
//  5. A machine's instance runs until the last of its two sessions ends.
func TestTwoRepositoriesOfOneTeamSyncApart(t *testing.T) {
	syncthing := syncthingOnPath(t)
	r := newRig(t)
	r.createTeam()
	pathDir := r.bundledSync(syncthing)
	raw := r.teamFileWithSync(teamDir)

	// A checkout per persona and repository; every one holds the identical
	// team file. No label option: a session's label is its repository's
	// name, so a session is introduced to its own repository's sessions.
	type place struct {
		persona, repo, dir string
		s                  session
	}
	places := []*place{
		{persona: "alice", repo: webRepo, dir: r.checkout},
		{persona: "alice", repo: apiRepo, dir: filepath.Join(r.dirs.Root, "alice", "api-checkout")},
		{persona: "bob", repo: webRepo, dir: filepath.Join(r.dirs.Root, "bob", "web-checkout")},
		{persona: "bob", repo: apiRepo, dir: filepath.Join(r.dirs.Root, "bob", "api-checkout")},
	}
	var tokens []string
	for _, p := range places {
		origin, store := webOrigin, ""
		if p.repo == apiRepo {
			origin = apiOrigin
		}
		if p.persona == "bob" {
			store = r.configDirB
		}
		r.syncCheckout(p.dir, origin, raw, store)
		token := "cc-messaging-secret-" + p.persona + "-" + p.repo + "-MUST-NOT-LEAK-" + testutil.RunID()
		tokens = append(tokens, token)
		p.s = r.newSession(p.persona, "", p.persona+"-"+p.repo, fakesock.New(t).Path(), token)
		p.s.cwd = p.dir
		if p.persona == "bob" {
			r.ownStateHome(&p.s, "xdg-state-bob")
		}
		p.s.extraEnv = []string{"PATH=" + r.emptyPath + string(os.PathListSeparator) + pathDir}
	}
	aliceWeb, aliceAPI, bobWeb, bobAPI := places[0], places[1], places[2], places[3]
	homes := map[string]string{
		"alice": filepath.Join(r.stateDirOf(aliceWeb.s), "sync", "syncthing"),
		"bob":   filepath.Join(r.stateDirOf(bobWeb.s), "sync", "syncthing"),
	}
	t.Cleanup(func() {
		r.reapWatchers()
		for _, home := range homes {
			stopDaemon(t, home)
		}
	})

	// --- 1. four sessions start ---------------------------------------------
	start := time.Now()
	for _, p := range places {
		res := r.hook(p.s, "session-start", p.s.hookDoc("SessionStart", map[string]any{"source": "startup"}))
		if !strings.Contains(res.stdout, "Brigade: file sync on: 1 folder(s) through syncthing.") {
			t.Fatalf("session-start for %s/%s did not turn file sync on:\nstdout: %s\nstderr: %s", p.persona, p.repo, res.stdout, res.stderr)
		}
		if m := r.mustMap(p.s); m.SyncScope != p.repo || m.WorkspaceLabel != p.repo {
			t.Fatalf("%s/%s's map: sync_scope %q, workspace_label %q", p.persona, p.repo, m.SyncScope, m.WorkspaceLabel)
		}
		r.liveWatcher(p.s)
	}

	// --- 2. two ids, the same on both machines ----------------------------------
	status := func(p *place) syncStatus {
		t.Helper()
		return jsonResult[syncStatus](t, r.mustRun(r.env(p.s), "", "sync", "status", "--json").stdout)
	}
	webID, apiID := foldersync.FolderID(r.teamRef, webRepo, teamDir), foldersync.FolderID(r.teamRef, apiRepo, teamDir)
	before := foldersync.LegacyFolderID(r.teamRef, teamDir)
	if webID == apiID || webID == before || apiID == before {
		t.Fatalf("ids: web %s, api %s, before 0.16.0 %s; want three", webID, apiID, before)
	}
	for _, p := range places {
		want := webID
		if p.repo == apiRepo {
			want = apiID
		}
		c := status(p).Configured
		if len(c) != 1 || c[0].ID != want || c[0].Replaces != before || c[0].Label != p.repo+"/"+teamDir || !samePath(filepath.Dir(c[0].Path), p.dir) {
			t.Fatalf("%s/%s configured %+v, want id %s replacing %s", p.persona, p.repo, c, want, before)
		}
	}

	// --- 3. both folders held on both machines, the machines connected ---------
	device := func(p *place) string {
		t.Helper()
		var dev string
		testutil.Eventually(t, waitLong, pollSync, func() bool {
			dev = status(p).Peer
			return dev != ""
		})
		return dev
	}
	devA, devB := device(aliceWeb), device(bobWeb)
	if devA == devB || device(aliceAPI) != devA || device(bobAPI) != devB {
		t.Fatalf("devices: alice %s, bob %s; want one instance for each persona's two sessions", devA, devB)
	}
	holds := func(p *place) (held bool, state string) {
		t.Helper()
		want := webID
		if p.repo == apiRepo {
			want = apiID
		}
		for _, f := range status(p).Folders {
			if f.ID == want {
				return samePath(f.Path, filepath.Join(p.dir, teamDir)), f.State
			}
		}
		return false, ""
	}
	reached := false
	testutil.Eventually(t, waitSync, pollSync, func() bool {
		for _, p := range places {
			held, state := holds(p)
			if state == foldersync.StateConflictPath {
				t.Fatalf("%s/%s's folder is %s: another checkout holds its id", p.persona, p.repo, state)
			}
			if !held {
				return false
			}
		}
		connected := func(p *place, dev string) (listed, up bool) {
			for _, peer := range status(p).Peers {
				if peer.Peer == dev {
					return true, peer.Connected
				}
			}
			return false, false
		}
		la, ca := connected(aliceWeb, devB)
		lb, cb := connected(bobWeb, devA)
		if !reached && la && lb {
			reached = true
			reachOnLoopback(t, homes["alice"], devB, homes["bob"])
			reachOnLoopback(t, homes["bob"], devA, homes["alice"])
		}
		return ca && cb
	})
	t.Logf("four folders held at their own paths and the two machines connected %s after the first SessionStart", time.Since(start).Round(time.Millisecond))
	for _, p := range places {
		var notices []string
		testutil.Eventually(t, waitSync, pollSync, func() bool {
			res := r.hook(p.s, "prompt", p.s.hookDoc("UserPromptSubmit", map[string]any{"permission_mode": "default", "prompt": "never read"}))
			if out := strings.TrimSpace(res.stdout); out != "" {
				notices = append(notices, out)
			}
			if strings.Contains(res.stdout, "held by another checkout") {
				t.Fatalf("%s/%s's notice: %q", p.persona, p.repo, res.stdout)
			}
			return strings.Contains(res.stdout, "Brigade sync: 1 folders, 1 of 1 peers connected")
		})
		t.Logf("%s/%s's prompts printed %q", p.persona, p.repo, notices)
	}

	// --- 4. a file stays in its repository ----------------------------------------
	folder := func(p *place) string { return filepath.Join(p.dir, teamDir) }
	took := syncFile(t, folder(aliceWeb), folder(bobWeb), "web.md", "written in alice's web checkout\n")
	t.Logf("the web repository's file reached bob's web checkout %s after it was written", took.Round(time.Millisecond))
	took = syncFile(t, folder(bobAPI), folder(aliceAPI), "api.md", "written in bob's api checkout\n")
	t.Logf("the api repository's file reached alice's api checkout %s after it was written", took.Round(time.Millisecond))
	// One more each way, after which a file that had crossed between the
	// repositories would have had a whole round to arrive.
	syncFile(t, folder(bobWeb), folder(aliceWeb), "web-2.md", "written in bob's web checkout\n")
	syncFile(t, folder(aliceAPI), folder(bobAPI), "api-2.md", "written in alice's api checkout\n")
	for _, p := range places {
		want, never := []string{"web-2.md", "web.md"}, []string{"api.md", "api-2.md"}
		if p.repo == apiRepo {
			want, never = []string{"api-2.md", "api.md"}, []string{"web.md", "web-2.md"}
		}
		var got []string
		entries, err := os.ReadDir(folder(p))
		if err != nil {
			t.Fatal(err)
		}
		for _, e := range entries {
			if !strings.HasPrefix(e.Name(), ".st") && !strings.HasPrefix(e.Name(), ".syncthing.") {
				got = append(got, e.Name())
			}
		}
		slices.Sort(got)
		if !slices.Equal(got, want) {
			t.Errorf("%s/%s's folder holds %v, want %v and never %v", p.persona, p.repo, got, want, never)
		}
	}

	// --- 5. an instance runs until the last of its sessions ends -----------------
	for _, persona := range []string{"alice", "bob"} {
		pid := daemonPID(t, homes[persona])
		var own []*place
		for _, p := range places {
			if p.persona == persona {
				own = append(own, p)
			}
		}
		r.hook(own[0].s, "session-end", own[0].s.hookDoc("SessionEnd", map[string]any{"reason": "other"}))
		testutil.Eventually(t, waitLong, pollEvery, func() bool {
			refs, err := os.ReadDir(filepath.Join(homes[persona], "refs"))
			return err == nil && len(refs) == 1
		})
		if !alive(pid) {
			t.Fatalf("%s's instance stopped with the first of her two sessions", persona)
		}
		r.hook(own[1].s, "session-end", own[1].s.hookDoc("SessionEnd", map[string]any{"reason": "other"}))
		testutil.Eventually(t, waitLong, pollEvery, func() bool {
			_, err := os.Lstat(filepath.Join(homes[persona], "daemon.pid"))
			return !alive(pid) && os.IsNotExist(err)
		})
	}
	for _, token := range tokens {
		r.assertTokenNowhere(token)
	}
}

// bundledSync makes the rig's plugin binary the real one and returns a
// PATH directory holding syncthing alone. The bundled adapter is
// [plugin_bin, "sync-adapter", "syncthing"]: the plugin root's bin/brigade
// becomes a symlink to the built binary (the hook resolves plugin_bin
// through it), and a session whose PATH ends in the returned directory
// finds syncthing and nothing else.
func (r *rig) bundledSync(syncthing string) string {
	r.t.Helper()
	bootstrap := filepath.Join(r.dirs.PluginRoot, "bin", "brigade")
	if err := os.Remove(bootstrap); err != nil {
		r.t.Fatal(err)
	}
	if err := os.Symlink(r.brigade, bootstrap); err != nil {
		r.t.Fatal(err)
	}
	r.pluginBin = realpath(r.t, bootstrap)
	pathDir := filepath.Join(r.dirs.Root, "path-syncthing")
	if err := os.MkdirAll(pathDir, 0o700); err != nil {
		r.t.Fatal(err)
	}
	if err := os.Symlink(syncthing, filepath.Join(pathDir, "syncthing")); err != nil {
		r.t.Fatal(err)
	}
	return pathDir
}

// teamFileWithSync is the team file `team create` wrote, with a `sync`
// member listing folders and a `polling` member reading the roster every
// 15 s (card 53: the default 300 s would outlast waitSync when a peer
// publishes after the other session's first read).
func (r *rig) teamFileWithSync(folders ...string) []byte {
	r.t.Helper()
	raw, err := os.ReadFile(filepath.Join(r.checkout, teamfile.FileName))
	if err != nil {
		r.t.Fatal(err)
	}
	var doc map[string]any
	if err := json.Unmarshal(raw, &doc); err != nil {
		r.t.Fatal(err)
	}
	doc["sync"] = map[string]any{"folders": folders}
	doc["polling"] = map[string]any{"roster_seconds": 15}
	raw, err = json.Marshal(doc)
	if err != nil {
		r.t.Fatal(err)
	}
	return append(raw, '\n')
}

// syncCheckout makes dir a checkout of the repository at origin that
// holds the team file, and pins it in the store at configDir ("" for the
// rig's own checkout, which `team create` pinned).
func (r *rig) syncCheckout(dir, origin string, teamFile []byte, configDir string) {
	r.t.Helper()
	r.writeCheckout(dir, origin, teamFile)
	if dir == r.checkout && configDir == "" {
		return
	}
	if configDir == "" {
		configDir = r.configDir
	}
	r.pinCheckout(dir, configDir)
}

// writeCheckout makes dir a checkout of the repository at origin that
// holds the team file, and joins it to nothing.
func (r *rig) writeCheckout(dir, origin string, teamFile []byte) {
	r.t.Helper()
	if err := os.MkdirAll(filepath.Join(dir, ".git"), 0o700); err != nil {
		r.t.Fatal(err)
	}
	gitConfig := "[core]\n\tbare = false\n[remote \"origin\"]\n\turl = " + origin + "\n"
	if err := os.WriteFile(filepath.Join(dir, ".git", "config"), []byte(gitConfig), 0o600); err != nil {
		r.t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(dir, teamfile.FileName), teamFile, 0o600); err != nil {
		r.t.Fatal(err)
	}
}

// pinCheckout pins the checkout at dir to the rig's fs team in the store
// at configDir: what a member of that team has for a checkout they joined.
func (r *rig) pinCheckout(dir, configDir string) {
	r.t.Helper()
	canon, err := teamfile.Canonicalize(dir)
	if err != nil {
		r.t.Fatal(err)
	}
	if err := write.Pin(configDir, canon, teamstore.Pin{
		Adapter: "fs", URL: "http://127.0.0.1:1", PublishableKey: "placeholder", TeamRef: r.teamRef,
	}); err != nil {
		r.t.Fatal(err)
	}
}

// reachOnLoopback gives the instance at home the loopback address of the
// instance at otherHome for device, which Brigade has introduced already
// (the bundled adapter leaves a device the instance holds as it is, so
// the address stays). Where a device is reachable is Syncthing's
// discovery, not Brigade's: a Syncthing already running on the machine —
// a developer's own Brigade instance — holds the local discovery port,
// and the rig must not depend on the public discovery servers either.
// The API key travels in one request header to 127.0.0.1 and nowhere
// else.
func reachOnLoopback(t *testing.T, home, device, otherHome string) {
	t.Helper()
	read := func(path string) string {
		raw, err := os.ReadFile(path) //nolint:gosec // G304: an instance's own file under the test's tree
		if err != nil {
			t.Fatal(err)
		}
		return strings.TrimSpace(string(raw))
	}
	patchDevice(t, home, device, map[string]any{"addresses": []string{"tcp://127.0.0.1:" + read(filepath.Join(otherHome, "listen-port"))}})
}

// pauseDevice pauses or resumes the connection of the instance at home to
// device, by Syncthing's own API: while it is paused, nothing that either
// machine writes reaches the other. The bundled adapter never posts a
// device it holds again, so the pause stays until the test lifts it.
func pauseDevice(t *testing.T, home, device string, paused bool) {
	t.Helper()
	patchDevice(t, home, device, map[string]any{"paused": paused})
}

// patchDevice PATCHes members of a device's configuration in the instance
// at home, leaving its other members as they are.
func patchDevice(t *testing.T, home, device string, members map[string]any) {
	t.Helper()
	port, err := os.ReadFile(filepath.Join(home, "port")) //nolint:gosec // G304: the instance's own file under the test's tree
	if err != nil {
		t.Fatal(err)
	}
	body, err := json.Marshal(members)
	if err != nil {
		t.Fatal(err)
	}
	url := "http://127.0.0.1:" + strings.TrimSpace(string(port)) + "/rest/config/devices/" + device
	ctx, cancel := context.WithTimeout(t.Context(), waitLong)
	defer cancel()
	req, err := http.NewRequestWithContext(ctx, http.MethodPatch, url, bytes.NewReader(body))
	if err != nil {
		t.Fatal(err)
	}
	req.Header.Set("X-API-Key", apiKey(t, home))
	req.Header.Set("Content-Type", "application/json")
	client := &http.Client{Transport: &http.Transport{Proxy: nil}}
	resp, err := client.Do(req)
	if err != nil {
		t.Fatalf("patch a device: %v", err)
	}
	defer func() { _ = resp.Body.Close() }()
	if resp.StatusCode != http.StatusOK {
		t.Fatalf("patch a device: HTTP %d", resp.StatusCode)
	}
}

// syncFile writes name under from and waits for it to appear under to
// with the same content, returning how long that took.
func syncFile(t *testing.T, from, to, name, content string) time.Duration {
	t.Helper()
	written := time.Now()
	writeFile(t, filepath.Join(from, name), content)
	testutil.Eventually(t, waitFile, pollSync, func() bool {
		got, err := os.ReadFile(filepath.Join(to, name)) //nolint:gosec // G304: the test's own checkout
		return err == nil && string(got) == content
	})
	return time.Since(written)
}

func writeFile(t *testing.T, path, content string) {
	t.Helper()
	if err := os.WriteFile(path, []byte(content), 0o600); err != nil {
		t.Fatal(err)
	}
}

// apiKey reads an instance's API key from its config.xml, for the U-25
// checks only; the test never puts it anywhere.
func apiKey(t *testing.T, home string) string {
	t.Helper()
	raw, err := os.ReadFile(filepath.Join(home, "config.xml")) //nolint:gosec // G304: the instance's own config under the test's tree
	if err != nil {
		t.Fatal(err)
	}
	_, rest, ok := bytes.Cut(raw, []byte("<apikey>"))
	key, _, ok2 := bytes.Cut(rest, []byte("</apikey>"))
	if !ok || !ok2 || len(key) < 16 {
		t.Fatalf("no API key in %s/config.xml", home)
	}
	return string(key)
}

// psArgs is every process's full argv on this machine, as ps prints it.
func psArgs(t *testing.T) string {
	t.Helper()
	out, err := exec.CommandContext(t.Context(), "ps", "-axww", "-o", "args=").Output()
	if err != nil {
		t.Fatalf("ps: %v", err)
	}
	return string(out)
}

// daemonPID is the pid an instance's daemon.pid names ("<pid> <token>").
func daemonPID(t *testing.T, home string) int {
	t.Helper()
	raw, err := os.ReadFile(filepath.Join(home, "daemon.pid")) //nolint:gosec // G304: the instance's own pidfile under the test's tree
	if err != nil {
		t.Fatalf("daemon.pid: %v", err)
	}
	pidText, _, _ := strings.Cut(strings.TrimSpace(string(raw)), " ")
	pid, err := strconv.Atoi(pidText)
	if err != nil || pid <= 0 {
		t.Fatalf("daemon.pid %q", raw)
	}
	return pid
}

// stopDaemon is the cleanup of an instance a failed run left: the pid its
// daemon.pid names, when it is still this user's live process, is
// SIGTERMed and then SIGKILLed.
func stopDaemon(t *testing.T, home string) {
	t.Helper()
	raw, err := os.ReadFile(filepath.Join(home, "daemon.pid")) //nolint:gosec // G304: the instance's own pidfile under the test's tree
	if err != nil {
		return
	}
	pidText, _, _ := strings.Cut(strings.TrimSpace(string(raw)), " ")
	pid, err := strconv.Atoi(pidText)
	if err != nil || pid <= 0 {
		return
	}
	if info, err := procutil.Lookup(pid); err != nil || !info.Exists || info.Zombie || info.Foreign {
		return
	}
	_ = syscall.Kill(pid, syscall.SIGTERM)
	// The hang catcher, not a bound on how fast Syncthing exits under load
	// (work item 448).
	deadline := time.Now().Add(waitLong)
	for alive(pid) {
		if time.Now().After(deadline) {
			_ = syscall.Kill(pid, syscall.SIGKILL)
			t.Errorf("syncthing %d under %s survived SIGTERM; SIGKILLed", pid, home)
			return
		}
		time.Sleep(pollEvery)
	}
}

// samePath reports whether a and b name one path once symlinks are
// resolved (the adapter reports the canonical /private/var form of the
// rig's /var paths on macOS).
func samePath(a, b string) bool {
	ra, errA := filepath.EvalSymlinks(a)
	rb, errB := filepath.EvalSymlinks(b)
	return errA == nil && errB == nil && ra == rb
}

// engineLog is the distinct lines of an instance's syncthing.log that
// contain any of needles, for the measurements the test logs.
func engineLog(t *testing.T, home string, needles ...string) []string {
	t.Helper()
	raw, err := os.ReadFile(filepath.Join(home, "syncthing.log")) //nolint:gosec // G304: the instance's own log under the test's tree
	if err != nil {
		t.Fatalf("syncthing.log: %v", err)
	}
	seen := map[string]bool{}
	var out []string
	for line := range strings.SplitSeq(string(raw), "\n") {
		for _, n := range needles {
			if strings.Contains(line, n) && !seen[line] {
				seen[line] = true
				out = append(out, line)
			}
		}
	}
	return out
}

// relTo shortens paths under root for a log line.
func relTo(root string, paths []string) []string {
	out := make([]string, 0, len(paths))
	for _, p := range paths {
		if rel, err := filepath.Rel(root, p); err == nil {
			p = rel
		}
		out = append(out, p)
	}
	return out
}

// TestALeftOverSessionLeavesItsCheckoutsFolderAloneThroughSyncthing is work
// item 276 through the built binaries: the real hooks, the real detached
// watcher, the bundled Syncthing adapter and a Syncthing of its own.
//
// A session shares its checkout's folder. A folder that goes from the
// instance comes back within a round, because the session asks for it every
// round: that is the control. Then the member's own store joins the checkout
// to another team, while the team file in the working tree still names the
// session's team, as on a branch from before the change. The folder goes
// again, as it does when the other team's session takes it. The session,
// left over from the checkout's earlier team, says at a prompt that it
// leaves the folders to that team's sessions, and the folder does not come
// back.
func TestALeftOverSessionLeavesItsCheckoutsFolderAloneThroughSyncthing(t *testing.T) {
	syncthing := syncthingOnPath(t)
	r := newRig(t)
	r.createTeam()
	b := r.fsBackend()
	pathDir := r.bundledSync(syncthing)
	r.writeCheckout(r.checkout, syncOrigin, r.teamFileWithSync(syncDir))
	sock := fakesock.New(t)
	alice := r.newSession("alice", "", aliceName, sock.Path(), "cc-messaging-secret-MUST-NOT-LEAK-"+testutil.RunID())
	alice.extraEnv = []string{"PATH=" + r.emptyPath + string(os.PathListSeparator) + pathDir, config.OptionWorkspaceLabel + "=" + syncLabel}
	home := filepath.Join(r.stateDirOf(alice), "sync", "syncthing")
	t.Cleanup(func() {
		r.reapWatchers()
		stopDaemon(t, home)
	})
	res := b.hook(alice, "session-start", alice.hookDoc("SessionStart", map[string]any{"source": "startup"}))
	if !strings.Contains(res.stdout, "Brigade: file sync on: 1 folder(s) through syncthing.") {
		t.Fatalf("session-start did not turn file sync on:\nstdout: %s\nstderr: %s", res.stdout, res.stderr)
	}
	r.liveWatcher(alice)

	folderID := foldersync.FolderID(r.teamRef, syncRepo, syncDir)
	configured := func() bool {
		// Before the watcher has attached there is no engine to ask: the folder is not configured yet.
		res := r.run(b.env(alice), "", "sync", "status", "--json")
		if res.exit != 0 {
			return false
		}
		for _, f := range jsonResult[syncStatus](t, res.stdout).Folders {
			if f.ID == folderID {
				return true
			}
		}
		return false
	}
	// remove takes the folder out of the instance's configuration, by Syncthing's own API, and leaves its files.
	remove := func() {
		t.Helper()
		port, err := os.ReadFile(filepath.Join(home, "port")) //nolint:gosec // G304: the instance's own file under the test's tree
		if err != nil {
			t.Fatal(err)
		}
		ctx, cancel := context.WithTimeout(t.Context(), waitLong)
		defer cancel()
		url := "http://127.0.0.1:" + strings.TrimSpace(string(port)) + "/rest/config/folders/" + folderID
		req, err := http.NewRequestWithContext(ctx, http.MethodDelete, url, http.NoBody)
		if err != nil {
			t.Fatal(err)
		}
		req.Header.Set("X-API-Key", apiKey(t, home))
		resp, err := (&http.Client{Transport: &http.Transport{Proxy: nil}}).Do(req)
		if err != nil {
			t.Fatalf("remove the folder: %v", err)
		}
		defer func() { _ = resp.Body.Close() }()
		if resp.StatusCode != http.StatusOK {
			t.Fatalf("remove the folder: HTTP %d", resp.StatusCode)
		}
		if configured() {
			t.Fatal("the folder is still configured after its removal")
		}
	}
	start := time.Now()
	testutil.Eventually(t, waitSync, pollSync, configured)
	t.Logf("the folder was configured %s after SessionStart", time.Since(start).Round(time.Millisecond))

	// --- the control: a session of the checkout's own team asks every round ---
	start = time.Now()
	remove()
	testutil.Eventually(t, waitSync, pollSync, configured)
	t.Logf("a session of the checkout's team put the folder back %s after it went", time.Since(start).Round(time.Millisecond))

	// --- the member's store joins the checkout to another team; the file still names the session's ---
	canon, err := teamfile.Canonicalize(r.checkout)
	if err != nil {
		t.Fatal(err)
	}
	if err := write.Pin(r.configDir, canon, teamstore.Pin{
		Adapter: "fs", URL: "http://127.0.0.1:1", PublishableKey: "placeholder", TeamRef: "another-team-" + testutil.RunID(),
	}); err != nil {
		t.Fatal(err)
	}
	start = time.Now()
	remove()
	testutil.Eventually(t, waitSync, pollSync, func() bool {
		res := r.hook(alice, "prompt", alice.hookDoc("UserPromptSubmit", map[string]any{"permission_mode": "default", "prompt": "never read"}))
		return strings.Contains(res.stdout, "this checkout is joined to another team now, and this session leaves its folders to that team's sessions")
	})
	t.Logf("the left-over session said so %s after the folder went", time.Since(start).Round(time.Millisecond))
	// One more round, to be past any apply that was on its way: the folder has not come back.
	time.Sleep(75 * time.Second)
	if configured() {
		t.Fatal("a session left over from the checkout's earlier team put its folder back")
	}
}
