//go:build !windows

package e2e

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/harness/teamstore"
)

// TestATeamWithTwoOwnersThroughTheRealBinary is work item 773 with the real
// binaries and the real server.
//
//  1. Bob is known by his label alone: alice cannot make him an owner, and in
//     her session the command is refused before anything is sent.
//  2. She says who he is and makes him one. He reads what waits for an owner
//     and rotates the join secret, and neither puts the other out.
//  3. She moves the team. The new server has one owner, and the command says
//     who the other was and how to name him again.
func TestATeamWithTwoOwnersThroughTheRealBinary(t *testing.T) {
	t.Parallel()
	if os.Getenv(serverBinVar) == "" {
		t.Skip("several owners are the built server's: make server-test runs this")
	}
	needsServer(t, "0.76.0")
	from, to := startRestBackend(t), startRestBackend(t)
	r := newRig(t)
	r.secretFile = filepath.Join(r.dirs.Root, "team.secret")
	r.createTeamOnServer(from)
	r.turnBoardOn(map[string]any{"board": true})
	b := &boardTeam{rig: r}
	session := func(who string) session {
		s := r.newSession(who, who+"-session", "", "", "")
		if who == "bob" {
			r.ownStateHome(&s)
		}
		r.restHook(s, "session-start", s.hookDoc("SessionStart", map[string]any{"source": "startup"}))
		return s
	}
	run := func(configDir string, exit int, want string, args ...string) string {
		t.Helper()
		res := r.runIn(r.checkout, r.terminalEnv(configDir), "y\n", args...)
		if res.exit != exit || !strings.Contains(res.stdout+res.stderr, want) {
			t.Fatalf("%v: exit %d, want %d with %q\n%s\n%s", args, res.exit, exit, want, res.stdout, res.stderr)
		}
		return res.stdout
	}

	// --- 1 ---
	alice := session("alice")
	b.reads(alice, "list")
	b.changes(alice, "Hers\n", "add", "--mine")
	if res := r.restJoin(session("bob"), bobLabel); res.exit != 0 {
		t.Fatalf("bob's join: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
	}
	run(r.configDir, 7, "whose name is confirmed", "team", "owner", "add", bobLabel)
	if res := r.run(r.restEnv(alice), "", "team", "owner", "add", bobLabel); res.exit != 2 || !strings.Contains(res.stdout+res.stderr, "run this in your own terminal") {
		t.Errorf("team owner in a session: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
	}

	// --- 2 ---
	refs := map[string]string{}
	for _, configDir := range []string{r.configDir, r.configDirB} {
		binding, err := teamstore.LoadBinding(configDir, teamstore.Key("rest", from.url, r.teamRef))
		if err != nil {
			t.Fatal(err)
		}
		refs[configDir] = binding.PrincipalRef
	}
	// Parted, he is somebody for certain, and whoever had his label before has it still: he is named by his id.
	said := run(r.configDir, 0, "is a person of its own now", "board", "part", refs[r.configDirB])
	_, after, _ := strings.Cut(said, "(")
	bob, _, _ := strings.Cut(after, ")")
	run(r.configDirB, 5, "or an owner of it on a Brigade server", "team", "owner", "add", bob)
	run(r.configDir, 0, "is an owner of the team from now on", "team", "owner", "add", bob)
	if got := run(r.configDirB, 0, bobLabel, "board", "people"); strings.Count(got, " owns the team") != 2 || !strings.Contains(got, "by the word of "+aliceLabel) {
		t.Errorf("who owns the team, as bob reads it:\n%s", got)
	}
	run(r.configDirB, 0, `"secret_version":2`, "team", "rotate-secret", "--secret-file", filepath.Join(r.dirs.Root, "bobs.secret"))
	run(r.configDirB, 3, "take the ownership away from them first", "team", "revoke-member", "--principal", refs[r.configDir])
	run(r.configDirB, 0, "is an owner of the team already", "team", "owner", "add", aliceLabel)

	// --- 3 ---
	res := r.runIn(r.checkout, r.terminalEnv(r.configDir), "y\n", moveArgs(to, filepath.Join(r.dirs.Root, "bobs.secret"))...)
	if res.exit != 0 || !strings.Contains(res.stdout, "you are the only owner on ") || !strings.Contains(res.stdout, bobLabel+": `brigade team owner add ") {
		t.Fatalf("team move: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
	}
	t.Logf("brigade team move:\n%s", res.stdout)
}
