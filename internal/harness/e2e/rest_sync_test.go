//go:build !windows

package e2e

import (
	"maps"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/harness/teamstore"
	"github.com/appshapes/brigade/internal/testutil"
)

// File sync and the Brigade Board on a team on a Brigade server (work item
// 89; the first check of work item 272, before the `appshapes` team moves):
// the two real-Syncthing tests of sync_test.go and board_test.go, each run
// again with the team created by `team create --adapter rest` and both
// sessions attached through the bundled `rest` adapter. No folder a member
// syncs travels through the server, and the board does through one that
// keeps boards (rest_board_test.go). What the server carries here is each
// session's `sync_peer` and `workspace_label`, which the other member's
// watcher reads from the roster to introduce the two machines; these tests
// are that, end to end, with the real binaries.
//
// Like every test of the real daemon they are skipped unless
// BRIGADE_TEST_SYNCTHING=1. The backend is the stand-in server, or the
// built `brigade-server` that BRIGADE_E2E_SERVER names, over TLS with its
// own certificate pinned in the team file.

// serverBackend is a team on the server at backend: the admin's `team
// create` in the rig's checkout, which makes alice the first member, and
// bob's own join. The rig's fs store is never used.
func (r *rig) serverBackend(backend restBackend) syncBackend {
	t := r.t
	t.Helper()
	r.secretFile = filepath.Join(r.dirs.Root, "team.secret")
	r.createTeamOnServer(backend)
	return syncBackend{
		env:  r.restEnv,
		hook: r.restHook,
		// bob joins as a member does: inside his session, in his own
		// checkout, with the file that holds the secret. Until then his
		// session is attached to nothing and is told to join.
		join: func(bob session, checkout string) {
			t.Helper()
			res := r.restHook(bob, "session-start", bob.hookDoc("SessionStart", map[string]any{"source": "startup"}))
			if r.mapExists(bob) || !strings.Contains(res.stdout, "team join") {
				t.Fatalf("a session of a member who has not joined: stdout %q, map %v", res.stdout, r.mapExists(bob))
			}
			res = r.runIn(checkout, r.restEnv(bob), "", "team", "join", "--secret-file", r.secretFile, "--label", bobLabel)
			if res.exit != 0 {
				t.Fatalf("team join: exit %d\nstdout: %s\nstderr: %s", res.exit, res.stdout, res.stderr)
			}
			binding, err := teamstore.LoadBinding(r.configDirB, r.teamKey)
			if err != nil || binding.Adapter != "rest" || binding.URL != backend.url || binding.TeamRef != r.teamRef {
				t.Fatalf("bob's binding after the join: %+v %v", binding, err)
			}
		},
		files: backend.dir,
		tokenNowhere: func(token string) {
			t.Helper()
			if hits := tokenHits(t, token, r.dirs.Root); len(hits) != 0 {
				t.Errorf("the messaging token is in %v", hits)
			}
			if backend.dir == "" {
				return
			}
			if hits := tokenHits(t, token, backend.dir); len(hits) != 0 {
				t.Errorf("the messaging token is in the server's files: %v", hits)
			}
		},
	}
}

// TestTwoSessionsOfATeamOnAServerSyncAFolder is
// TestTwoSessionsSyncAFolderThroughSyncthing on a team on a server: two
// members, two machines, two checkouts of one repository whose team file
// lists a folder. The two instances find each other from the roster the
// server answers, a file crosses each way, an edit on both sides leaves a
// conflict copy, and each instance stops with its machine's last session.
func TestTwoSessionsOfATeamOnAServerSyncAFolder(t *testing.T) {
	syncthing := syncthingOnPath(t)
	backend := startRestBackend(t)
	r := newRig(t)
	r.twoSessionsSyncAFolder(syncthing, r.serverBackend(backend))
}

// TestABoardSpansTheRepositoriesOfATeamOnAServer is
// TestABoardSpansTheTeamsRepositories on a team on a server that keeps no
// boards, one before 0.11.0: file sync alone brings the board, as it does on
// any other backend. A work item added in one repository is on the other
// member's board, its changes cross back, two work items that took one
// number are put right, and nothing of the board is in a checkout or in the
// server's files.
func TestABoardSpansTheRepositoriesOfATeamOnAServer(t *testing.T) {
	syncthing := syncthingOnPath(t)
	backend := startStub(t, "--without-board")
	r := newRig(t)
	r.aBoardSpansTheTeamsRepositories(syncthing, r.serverBackend(backend))
}

// TestABoardComesBothWays: on a server that keeps boards and with file sync
// on, the same change files reach a machine from the server and from the
// other machine. The two never write against each other: both folders end
// with the same files and none of Syncthing's conflict copies.
func TestABoardComesBothWays(t *testing.T) {
	syncthing := syncthingOnPath(t)
	b := newBoardTeam(t, startRestBackend(t), map[string]any{"board": true}, true)
	path := "PATH=" + b.emptyPath + string(os.PathListSeparator) + b.bundledSync(syncthing)
	b.alice.extraEnv, b.bob.extraEnv = []string{path}, []string{path}
	homes := map[string]string{
		"alice": filepath.Join(b.stateDirOf(b.alice), "sync", "syncthing"),
		"bob":   filepath.Join(b.stateDirOf(b.bob), "sync", "syncthing"),
	}
	t.Cleanup(func() {
		b.reapWatchers()
		for _, home := range homes {
			stopDaemon(t, home)
		}
	})
	b.startAlice()
	b.startBob()
	b.liveWatcher(b.bob)
	am, bm := b.mustMap(b.alice), b.mustMap(b.bob)
	status := func(s session) (st syncStatus, ok bool) {
		res := b.run(b.restEnv(s), "", "sync", "status", "--json")
		if res.exit != 0 {
			return st, false
		}
		st = jsonResult[syncStatus](t, res.stdout)
		return st, st.Running && st.Peer != ""
	}
	var devA, devB string
	testutil.Eventually(t, waitLong, pollSync, func() bool {
		a, up := status(b.alice)
		o, also := status(b.bob)
		devA, devB = a.Peer, o.Peer
		return up && also
	})
	reached := false
	testutil.Eventually(t, waitSync, pollSync, func() bool {
		a, _ := status(b.alice)
		o, _ := status(b.bob)
		if len(a.Peers) == 0 || len(o.Peers) == 0 {
			return false
		}
		if !reached {
			reached = true
			reachOnLoopback(t, homes["alice"], devB, homes["bob"])
			reachOnLoopback(t, homes["bob"], devA, homes["alice"])
		}
		return a.Peers[0].Connected && o.Peers[0].Connected
	})
	for range 5 {
		b.workItem(b.alice, "From alice\n", "add")
		b.workItem(b.bob, "From bob\n", "add")
	}
	// Ten work items, and a change more for each number that was mended.
	testutil.Eventually(t, waitLong, pollEvery, func() bool {
		a, o := boardFiles(t, am.BoardFolder), boardFiles(t, bm.BoardFolder)
		return len(a) >= 10 && maps.Equal(a, o)
	})
	if items := b.workItem(b.bob, "", "list").Items; len(items) != 10 {
		t.Fatalf("bob lists %d work items, want 10", len(items))
	}
	for _, folder := range []string{am.BoardFolder, bm.BoardFolder} {
		for path := range boardFiles(t, folder) {
			if strings.Contains(path, "sync-conflict") {
				t.Errorf("a conflict copy: %s", path)
			}
		}
	}
}
