//go:build !windows

package e2e

import (
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/harness/teamstore"
	"github.com/appshapes/brigade/internal/protocol"
	"github.com/appshapes/brigade/internal/testutil"
	"github.com/appshapes/brigade/internal/testutil/fakesock"
)

// TestThePeopleOfABoardThroughTheRealBinary is work item 585 with the real
// binaries and the real server: bob joins under alice's label, in capitals.
//
//  1. alice's session after the board's first push has her person's id, and
//     her changes carry it beside the label. bob's has none, and his carry
//     the label alone: both find what he took by "mine".
//  2. The owner's commands: bob is refused, alice reads who waits, and parts
//     bob inside her session.
//  3. bob's next session has an id of its own, and each finds their own. What
//     an older plugin reads, the labels, is in every change.
//  4. bob joins again under another label: he is the same person, and what he
//     did shows the new name.
//  5. He names himself, he cannot name her, and she names him: her machine
//     shows the name, and what is written still says his label.
//  6. alice's session says that he is her, and his next session has her id.
//
// The stand-in server does not know the people, so this runs where a built
// server is named (`make server-test`).
func TestThePeopleOfABoardThroughTheRealBinary(t *testing.T) {
	t.Parallel()
	if os.Getenv(serverBinVar) == "" {
		t.Skip("the people are the built server's: make server-test runs this")
	}
	needsServer(t, "0.17.0")
	b := newBoardTeam(t, startRestBackend(t), map[string]any{"board": true}, false)
	start := func(s session) string {
		b.restHook(s, "session-start", s.hookDoc("SessionStart", map[string]any{"source": "startup"}))
		return b.mustMap(s).PersonID
	}
	mine := func(s session) []string {
		var out []string
		for _, it := range b.workItem(s, "", "list", "--mine").Items {
			out = append(out, it.Title)
		}
		return out
	}

	// --- 1 ---
	b.startAlice()
	if id := b.mustMap(b.alice).PersonID; id != "" {
		t.Errorf("alice's session has the id %s before the team has a board", id)
	}
	b.arrives(b.alice)
	b.workItem(b.alice, "Early\n", "add", "--mine")
	// Her command sent it, or her watcher does: the next session of hers has an
	// id once the server has the board, and with it the person.
	var people result
	testutil.Await(t, waitLong, pollEvery, "alice among the people of the server's board", func() bool {
		people = b.runIn(b.checkout, b.terminalEnv(b.configDir), "", "board", "people")
		return people.exit == 0 && strings.Contains(people.stdout, aliceLabel)
	}, func() string { return people.stdout + people.stderr + b.boardState() })
	alice := b.newSession("alice", "", "alice-again", fakesock.New(t).Path(), "cc-messaging-secret-alice-MUST-NOT-LEAK-again")
	aliceID := start(alice)
	if !protocol.ValidPersonID(aliceID) {
		t.Fatalf("alice's next session has the id %q", aliceID)
	}
	b.workItem(alice, "Hers\n", "add", "--mine")
	b.front.mu.Lock()
	b.front.bob = true
	b.front.mu.Unlock()
	b.restHook(b.bob, "session-start", b.bob.hookDoc("SessionStart", map[string]any{"source": "startup"}))
	if res := b.restJoin(b.bob, strings.ToUpper(aliceLabel)); res.exit != 0 {
		t.Fatalf("bob's join: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
	}
	if id := start(b.bob); id != "" {
		t.Fatalf("bob's session, under alice's label, has the id %s", id)
	}
	waiting := b.mustMap(b.bob).WaitingID
	if !protocol.ValidPersonID(waiting) || b.mustMap(alice).WaitingID != "" {
		t.Fatalf("bob waits with the id %q, and alice, who is somebody, with %q", waiting, b.mustMap(alice).WaitingID)
	}
	// bob's machine has no watcher, and his commands exchange the board themselves.
	b.reads(b.bob, "list")
	b.changes(b.bob, "His, by the label\n", "add", "--mine")
	// alice's has one, which brings it: her command does not ask for itself. Her look comes first, because any command
	// of bob's would send what this one had left unsent without a word.
	testutil.Await(t, waitLong, pollEvery, "what bob added in alice's list", func() bool { return slices.Contains(mine(alice), "His, by the label") }, b.boardState)
	if got := mine(b.bob); !slices.Contains(got, "His, by the label") {
		t.Errorf("bob finds %v by mine", got)
	}
	// His label reads as hers, so the line says that nobody has confirmed whose it is (work item 692).
	marked := strings.ToUpper(aliceLabel) + " (name not confirmed"
	createdBy := func(title string) string { return b.createdBy(alice, title) }
	if got := createdBy("His, by the label"); !strings.Contains(got, marked) {
		t.Errorf("who made what bob added while he waits: %q", got)
	}
	if got := createdBy("Hers"); strings.Contains(got, "not confirmed") {
		t.Errorf("who made what alice added: %q", got)
	}

	// --- 2 ---
	if res := b.runIn(b.checkout, b.terminalEnv(b.configDirB), "", "board", "people"); res.exit != 5 || !strings.Contains(res.stdout+res.stderr, "not an active member of this team") {
		t.Errorf("bob's people: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
	}
	terminal := b.terminalEnv(b.configDir)
	res := b.runIn(b.checkout, terminal, "", "board", "people")
	if res.exit != 0 || !strings.Contains(res.stdout, aliceID[:8]) || !strings.Contains(res.stdout, "these could be someone else") || !strings.Contains(res.stdout, strings.ToUpper(aliceLabel)) {
		t.Fatalf("alice's people: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
	}
	t.Logf("brigade board people:\n%s", res.stdout)
	bobRef := b.rosterOf(b.configDirB)[strings.ToUpper(aliceLabel)].ref
	if res := b.run(b.restEnv(alice), "", "board", "part", bobRef[:8]); res.exit != 0 || !strings.Contains(res.stdout, "is a person of its own now") {
		t.Fatalf("board part in a session: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
	}

	// --- 3 ---
	bob := b.newSession("bob", "bob-again", "", "", "")
	bob.stateHome, bob.extraEnv = b.bob.stateHome, b.bob.extraEnv
	bobID := start(bob)
	if bobID != waiting || bobID == aliceID {
		t.Fatalf("bob's next session has the id %q, he waited with %q, and alice is %s", bobID, waiting, aliceID)
	}
	// What he wrote while he waited is his.
	testutil.Await(t, waitLong, pollEvery, "bob among the people on alice's machine", func() bool { return !strings.Contains(createdBy("His, by the label"), "not confirmed") }, b.boardState)
	b.changes(bob, "His\n", "add", "--mine")
	testutil.Await(t, waitLong, pollEvery, "bob's work item on alice's machine", func() bool { return len(b.titles(alice)) == 4 }, b.boardState)
	if got := mine(bob); !slices.Contains(got, "His") || slices.Contains(got, "Hers") {
		t.Errorf("bob finds %v by mine", got)
	}
	if got := mine(alice); !slices.Contains(got, "Early") || !slices.Contains(got, "Hers") || slices.Contains(got, "His") {
		t.Errorf("alice finds %v by mine", got)
	}
	for title, id := range map[string]string{"Hers": aliceID, "His": bobID, "His, by the label": ""} {
		content := b.changeOf(b.mustMap(alice).BoardFolder, title)
		label := aliceLabel
		if title != "Hers" {
			label = strings.ToUpper(aliceLabel)
		}
		if !strings.Contains(content, `"by":"`+label+`"`) || !strings.Contains(content, `"assignee":"`+label+`"`) {
			t.Errorf("%s: an older plugin finds no label in %s", title, content)
		}
		if with := strings.Contains(content, `"by_id":"`+id+`"`) && strings.Contains(content, `"assignee_id":"`+id+`"`); with != (id != "") {
			t.Errorf("%s: the ids in %s, want %q", title, content, id)
		}
		if with := strings.Contains(content, `"waiting_id":"`+waiting+`"`); with != (id == "") {
			t.Errorf("%s: what bob waited with in %s", title, content)
		}
	}

	// --- 4 ---
	if res := b.restJoin(bob, bobLabel); res.exit != 0 {
		t.Fatalf("bob's join under another label: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
	}
	last := b.newSession("bob", "bob-last", "", "", "")
	last.stateHome, last.extraEnv = b.bob.stateHome, b.bob.extraEnv
	if id := start(last); id != bobID {
		t.Errorf("bob under another label is %s, and was %s", id, bobID)
	}
	number := 0
	for _, it := range b.workItem(alice, "", "list").Items {
		if it.Title == "His" {
			number = it.Number
		}
	}
	testutil.Eventually(t, waitLong, pollEvery, func() bool {
		got := b.workItem(alice, "", "show", itoa(number)).Item
		return got.Assignee == bobLabel && got.CreatedBy == bobLabel
	})

	// --- 5 ---
	if res := b.run(b.restEnv(last), "", "board", "name", "me", "Bob"); res.exit != 0 || !strings.Contains(res.stdout, "the board shows Bob ("+bobID[:8]+")") {
		t.Fatalf("bob's own name: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
	}
	if res := b.run(b.restEnv(last), "", "board", "name", aliceID[:8], "Kim"); res.exit != 5 || !strings.Contains(res.stdout+res.stderr, "only an owner of the team gives somebody else a name") {
		t.Errorf("a name for alice by bob: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
	}
	if res := b.run(b.restEnv(alice), "", "board", "name", bobLabel, "Bob Berg"); res.exit != 0 {
		t.Fatalf("a name for bob by the owner: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
	}
	testutil.Await(t, waitLong, pollEvery, "bob's name on alice's machine", func() bool {
		return b.workItem(alice, "", "show", itoa(number)).Item.Assignee == "Bob Berg"
	}, b.boardState)
	// He is still found by the label and by the name, and each writes the label.
	b.changes(alice, "For him\n", "add", "--to", "Bob Berg")
	if content := b.changeOf(b.mustMap(alice).BoardFolder, "For him"); !strings.Contains(content, `"assignee":"`+bobLabel+`"`) || !strings.Contains(content, `"assignee_id":"`+bobID+`"`) {
		t.Errorf("what alice assigned to him by the name: %s", content)
	}
	if res := b.run(b.restEnv(alice), "", "board", "people"); !strings.Contains(res.stdout, "Bob Berg ("+bobID[:8]+") was named by "+aliceLabel) || !strings.Contains(res.stdout, bobLabel) {
		t.Errorf("who named bob:\n%s\n%s", res.stdout, res.stderr)
	}

	// --- 6 ---
	if res := b.run(b.restEnv(alice), "", "board", "join", bobID[:8], aliceID[:8]); res.exit != 0 || !strings.Contains(res.stdout, "this cannot be undone") {
		t.Fatalf("board join in a session: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
	}
	joined := b.newSession("bob", "bob-joined", "", "", "")
	joined.stateHome, joined.extraEnv = b.bob.stateHome, b.bob.extraEnv
	if id := start(joined); id != aliceID {
		t.Errorf("bob, who is alice by her word, is %s, and she is %s", id, aliceID)
	}
}

// createdBy is the line of `work-item show` that says who made the work item with that title.
func (b *boardTeam) createdBy(s session, title string) string {
	b.t.Helper()
	for _, it := range b.workItem(s, "", "list").Items {
		if it.Title != title {
			continue
		}
		res := b.run(b.restEnv(s), "", "work-item", "show", itoa(it.Number))
		for l := range strings.Lines(res.stdout) {
			if strings.Contains(l, "created") {
				return strings.TrimSpace(l)
			}
		}
		b.t.Fatalf("show %d says nothing of who made it:\n%s\n%s", it.Number, res.stdout, res.stderr)
	}
	b.t.Fatalf("no work item with the title %q", title)
	return ""
}

// changeOf is the change file under folder that gave a work item its title.
func (b *boardTeam) changeOf(folder, title string) string {
	b.t.Helper()
	for path, content := range boardFiles(b.t, folder) {
		if strings.HasPrefix(path, "items"+string(filepath.Separator)) && strings.Contains(content, `"title":"`+title+`"`) {
			return content
		}
	}
	b.t.Fatalf("no change with the title %q in the folder", title)
	return ""
}

// TestPeopleKeepTheirIdsWhenTheirTeamMovesThroughTheRealBinary: a team with a
// board moves from one server to another by the one command.
//
//  1. Bob has a random id there: he joined under alice's label and she
//     parted him, so nothing but the board's files can carry it.
//  2. On the new server the board brings both persons. Their label is two
//     people's, so nobody is tied, not alice either, who took the team in.
//     Bob's session follows, and writes with the id it waits with: the board
//     says that his name is not confirmed.
//  3. The list confirmed as a whole leaves both lines out. She confirms each
//     by itself, in her session, and the next sessions have the ids they had.
func TestPeopleKeepTheirIdsWhenTheirTeamMovesThroughTheRealBinary(t *testing.T) {
	t.Parallel()
	if os.Getenv(serverBinVar) == "" {
		t.Skip("the people are the built server's: make server-test runs this")
	}
	needsServer(t, "0.17.0")
	from, to := startRestBackend(t), startRestBackend(t)
	r := newRig(t)
	r.secretFile = filepath.Join(r.dirs.Root, "team.secret")
	r.createTeamOnServer(from)
	r.turnBoardOn(map[string]any{"board": true})
	b := &boardTeam{rig: r}
	session := func(who string) (session, string) {
		s := r.newSession(who, who+"-session", "", "", "")
		if who == "bob" {
			r.ownStateHome(&s)
		}
		r.restHook(s, "session-start", s.hookDoc("SessionStart", map[string]any{"source": "startup"}))
		if !r.mapExists(s) {
			return s, ""
		}
		return s, r.mustMap(s).PersonID
	}
	board := func(args ...string) string {
		t.Helper()
		res := r.runIn(r.checkout, r.terminalEnv(r.configDir), "", append([]string{"board"}, args...)...)
		if res.exit != 0 {
			t.Fatalf("board %v: exit %d\n%s\n%s", args, res.exit, res.stdout, res.stderr)
		}
		return res.stdout
	}

	// --- 1 ---
	first, _ := session("alice")
	b.reads(first, "list")
	b.changes(first, "Hers\n", "add", "--mine")
	_, aliceID := session("alice")
	bob, _ := session("bob")
	if res := r.restJoin(bob, aliceLabel); res.exit != 0 {
		t.Fatalf("bob's join: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
	}
	binding, err := teamstore.LoadBinding(r.configDirB, teamstore.Key("rest", from.url, r.teamRef))
	if err != nil {
		t.Fatal(err)
	}
	board("part", binding.PrincipalRef)
	bob, bobID := session("bob")
	if !protocol.ValidPersonID(aliceID) || !protocol.ValidPersonID(bobID) || aliceID == bobID {
		t.Fatalf("before the move alice is %q and bob %q", aliceID, bobID)
	}
	b.reads(bob, "list")
	b.changes(bob, "His\n", "add", "--mine")
	r.restHook(bob, "session-end", bob.hookDoc("SessionEnd", map[string]any{"reason": "exit"}))
	// alice's machine is the one that brings the board over, bob's change with it.
	last, _ := session("alice")
	if got := b.reads(last, "list").Items; len(got) != 2 {
		t.Fatalf("alice reads %+v before the move", got)
	}

	// --- 2 ---
	if res := r.runIn(r.checkout, r.terminalEnv(r.configDir), "y\n", moveArgs(to, r.secretFile)...); res.exit != 0 {
		t.Fatalf("team move: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
	}
	// The watcher of her next session gives the new server the board.
	moved := r.newSession("alice", "", "alice-moved", fakesock.New(t).Path(), "cc-messaging-secret-alice-MUST-NOT-LEAK-moved")
	r.restHook(moved, "session-start", moved.hookDoc("SessionStart", map[string]any{"source": "startup"}))
	r.liveWatcher(moved)
	testutil.Eventually(t, waitLong, pollEvery, func() bool { return strings.Contains(board("people"), bobID[:8]) })
	if _, id := session("alice"); id != "" {
		t.Errorf("alice, whose label is two people's, is %s before she said so", id)
	}
	waits, id := session("bob")
	if id != "" {
		t.Errorf("bob, whom nobody confirmed there, is %s", id)
	}
	// What he writes meanwhile is marked, and what he wrote before the move is still his (work item 692).
	b.reads(waits, "list")
	b.changes(waits, "Written meanwhile\n", "add")
	if got := b.createdBy(waits, "Written meanwhile"); !strings.Contains(got, aliceLabel+" (name not confirmed") {
		t.Errorf("who made what bob added on the new server: %q", got)
	}
	if got := b.createdBy(waits, "His"); strings.Contains(got, "not confirmed") {
		t.Errorf("who made what bob added before the move: %q", got)
	}

	// --- 3 ---
	if said := board("confirm", "--move-done"); !strings.Contains(said, "confirmed: nothing") || !strings.Contains(said, "the move is done") {
		t.Fatalf("the whole list confirmed, with a label of two people's in it:\n%s", said)
	}
	for configDir, id := range map[string]string{r.configDir: aliceID, r.configDirB: bobID} {
		binding, err := teamstore.LoadBinding(configDir, teamstore.Key("rest", to.url, r.teamRef))
		if err != nil {
			t.Fatal(err)
		}
		line := ""
		for l := range strings.Lines(board("people")) {
			if strings.Contains(l, "["+binding.PrincipalRef[:8]+"], joined ") && strings.Contains(l, "("+id[:8]+")") {
				line = strings.Fields(l)[0]
			}
		}
		if line == "" {
			t.Fatalf("no line says that %s may be %s:\n%s", binding.PrincipalRef, id, board("people"))
		}
		if res := r.run(r.restEnv(moved), "", "board", "confirm", line); res.exit != 0 || !strings.Contains(res.stdout, "confirmed 1:") {
			t.Fatalf("board confirm in a session: exit %d\n%s\n%s", res.exit, res.stdout, res.stderr)
		}
	}
	if _, id := session("alice"); id != aliceID {
		t.Errorf("alice is %q on the new server, and was %s", id, aliceID)
	}
	bob, id = session("bob")
	if id != bobID {
		t.Errorf("bob is %q on the new server, and was %s", id, bobID)
	}
	items := b.workItem(bob, "", "list", "--mine").Items
	if len(items) != 1 || items[0].Title != "His" {
		t.Errorf("bob finds %+v by mine", items)
	}
	if got := b.createdBy(bob, "Written meanwhile"); strings.Contains(got, "not confirmed") {
		t.Errorf("who made what bob added while he waited, now that he is confirmed: %q", got)
	}
}
