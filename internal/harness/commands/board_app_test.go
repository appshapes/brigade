package commands

import (
	"encoding/json/v2"
	"errors"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/harness/foldersync"
	"github.com/appshapes/brigade/internal/harness/teamfile"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
	"github.com/appshapes/brigade/internal/testutil/fakeadapter"
)

const (
	appURL     = "https://brigade.example.com/app/"
	linkSecret = "one-use-secret-MUST-NOT-CROSS"
	appLink    = appURL + "join#" + linkSecret
	ownLink    = `{"team_ref":"team-ref-1","app_url":"` + appURL + `","link":"` + appLink + `","ends_at":"2026-12-24T09:05:00Z"}`
	invitedOne = `{"team_ref":"team-ref-1","invitation_id":"9c41d07e","name":"Dana Li","link":"` + appLink + `","ends_at":"2026-12-31T09:00:00Z"}`
)

// boardAppFixture is boardFixture on a team whose server has the app, with
// a session that has the board.
func boardAppFixture(t *testing.T) *fixture {
	t.Helper()
	f := boardFixture(t)
	f.withBoard(t)
	f.rec.on("describe", okAnswer(describedTeam(protocol.CapabilityBoardPeople, protocol.CapabilityBoardApp))).
		on("board open", okAnswer(ownLink)).
		on("board invite", okAnswer(invitedOne)).
		on("board withdraw", okAnswer(`{"team_ref":"team-ref-1","invitation_id":"9c41d07e","name":"Dana Li"}`))
	return f
}

func describedTeam(capabilities ...string) string {
	doc := string(fakeadapter.DescribeJSON(protocol.ProtocolVersion, capabilities...))
	profile := `{"name":"people","state":"joined","backend":"b","principal_ref":"` + fixturePrincipal + `","team_ref":"` + fixtureTeamRef + `","team_name":"` + fixtureTeamName + `"}`
	i := strings.Index(doc, `"profile":`)
	return doc[:i] + `"profile":` + profile + doc[i+strings.Index(doc[i:], "}")+1:]
}

// boardRun runs `brigade board` and answers what it printed, on both
// streams, and the pages it gave to a browser.
func (f *fixture) boardRun(env []string, asJSON bool, opens error, opts BoardOptions, args ...string) (out, errs string, opened []string, err error) {
	f.out.Reset()
	f.errb.Reset()
	inv := f.inv(env, "", args...)
	inv.JSON = asJSON
	inv.Deps.OpenPage = func(path string) error {
		opened = append(opened, path)
		return opens
	}
	if !inv.inSession() {
		opts.Team = fixtureTeamRef
	}
	err = Board(inv, opts)
	return f.out.String(), f.errb.String(), opened, err
}

// wantPrivate reads a file that only this user may read.
func wantPrivate(t *testing.T, path string) string {
	t.Helper()
	b, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	for _, p := range []string{path, filepath.Dir(path)} {
		info, err := os.Lstat(p)
		if err != nil || !adapterkit.IsPrivate(info) {
			t.Errorf("%s: %v, not private", p, err)
		}
	}
	return string(b)
}

// TestBoardOpen: the browser is given a page of this user's own, never the
// address with the secret, and where it opens the link is printed nowhere.
// Where none opens, a terminal prints the link once and a session the page.
func TestBoardOpen(t *testing.T) {
	t.Parallel()
	f := boardAppFixture(t)
	for name, env := range map[string][]string{"terminal": f.terminalEnv(), "session": f.sessionEnv()} {
		for _, asJSON := range []bool{false, true} {
			out, errs, opened, err := f.boardRun(env, asJSON, nil, BoardOptions{}, "open")
			if err != nil || len(opened) != 1 || strings.Contains(out+errs, linkSecret) || !strings.Contains(out, appURL) {
				t.Fatalf("%s, json %v: %v, %d opened\n%s%s", name, asJSON, err, len(opened), out, errs)
			}
			// Whether a tab was shown is not known, so no form says it was, and
			// each has the page to open by hand.
			address := fileURL(opened[0])
			says := []string{BoardOpenByHand + address + "\n"}
			if asJSON {
				says = []string{`"url":"` + address + `"`, PageOpenedNote}
			} else if strings.Contains(out, "opened") {
				t.Errorf("%s: says that a page was opened:\n%s", name, out)
			}
			for _, what := range says {
				if !strings.Contains(out, what) {
					t.Errorf("%s, json %v: no %q in\n%s", name, asJSON, what, out)
				}
			}
			if page := wantPrivate(t, opened[0]); strings.Count(page, appLink) != 2 || !strings.HasPrefix(opened[0], f.dirs.Root) {
				t.Errorf("%s: the page %s:\n%s", name, opened[0], page)
			}
		}
	}

	no := errors.New("no browser")
	out, errs, _, err := f.boardRun(f.terminalEnv(), false, no, BoardOptions{}, "open")
	if err != nil || out != "open in a browser: "+appLink+"\n"+boardOwnLinkLine+"\n" || errs != BoardOpenNotOpened+"no browser\n" {
		t.Errorf("a terminal with no browser: %v\n%s%s", err, out, errs)
	}
	out, errs, opened, err := f.boardRun(f.terminalEnv(), false, no, BoardOptions{NoOpen: true}, "open")
	if err != nil || !strings.HasPrefix(out, "open in a browser: "+appLink+"\n") || errs != "" || len(opened) != 0 {
		t.Errorf("a terminal, --no-open: %v, %d opened\n%s%s", err, len(opened), out, errs)
	}
	// The file is named as an address or, in JSON, as an escaped path: on
	// Windows the one has slashes and the other two backslashes for each.
	slashes := strings.NewReplacer(`\\`, "/", `\`, "/")
	for _, opts := range []BoardOptions{{}, {NoOpen: true}} {
		for _, asJSON := range []bool{false, true} {
			out, errs, _, err = f.boardRun(f.sessionEnv(), asJSON, no, opts, "open")
			if err != nil || strings.Contains(out+errs, linkSecret) || !strings.Contains(slashes.Replace(out), "/app/open/") {
				t.Errorf("a session with no browser, %+v, json %v: %v\n%s%s", opts, asJSON, err, out, errs)
			}
		}
	}

	// A member who signs in with an account needs no link.
	f.rec.on("board open", okAnswer(`{"team_ref":"team-ref-1","app_url":"`+appURL+`"}`))
	out, _, opened, err = f.boardRun(f.terminalEnv(), false, nil, BoardOptions{}, "open")
	if err != nil || out != "asked your default browser to open the board's app, "+appURL+"\n"+BoardOpenByHand+fileURL(opened[0])+"\n" || !strings.Contains(wantPrivate(t, opened[0]), `url=`+appURL+`"`) {
		t.Errorf("a member with an account: %v\n%s", err, out)
	}
}

// TestTheFirstOpenBeginsTheBoard: a team that has turned its board on and
// has nothing on it opens it, and invites to it, all the same (work item
// 722): the command brings the server a change that says nothing. What this
// machine has goes first, and then no such change is made. Where nothing
// says that the board is on, or the server cannot be read, the refusal
// stands and nothing is written.
func TestTheFirstOpenBeginsTheBoard(t *testing.T) {
	t.Parallel()
	noBoard := answer{errObj: &protocol.ErrorObject{Code: protocol.CodeConflict, Message: "the team's board is not on the server yet", Details: map[string]string{"reason": ReasonNoBoard}}}
	checkouts := map[bool]string{}
	for off, sync := range map[bool]string{false: "true", true: "false"} {
		dir := t.TempDir()
		file := `{"version":1,"adapter":"peoplefake","url":"https://brigade.example.com","publishable_key":"k","team_ref":"` + fixtureTeamRef + `","team_name":"ops","sync":{"board":` + sync + `}}`
		if err := errors.Join(os.Mkdir(filepath.Join(dir, ".git"), 0o700), os.WriteFile(filepath.Join(dir, teamfile.FileName), []byte(file), 0o600)); err != nil {
			t.Fatal(err)
		}
		checkouts[off] = dir
	}
	for name, c := range map[string]struct {
		session, hasBoard, inCheckout bool
		// has is that this machine has a work item the server has not, and away
		// that the server cannot be read.
		has, away bool
		// off is that the team file says so by now.
		off    bool
		verb   []string
		pushes string
		begun  bool
	}{
		"a session":                              {session: true, hasBoard: true, verb: []string{"open"}, pushes: "lists/", begun: true},
		"an invitation":                          {session: true, hasBoard: true, verb: []string{"invite", "Dana Li"}, pushes: "lists/", begun: true},
		"a session older than the board's line":  {session: true, inCheckout: true, verb: []string{"open"}, pushes: "lists/", begun: true},
		"a terminal in the checkout":             {inCheckout: true, verb: []string{"open"}, pushes: "lists/", begun: true},
		"a session whose board was turned off":   {session: true, hasBoard: true, off: true, inCheckout: true, verb: []string{"open"}},
		"a terminal elsewhere":                   {verb: []string{"open"}},
		"a machine with what the server has not": {session: true, hasBoard: true, has: true, verb: []string{"open"}, pushes: "items/", begun: true},
		"a server that cannot be read":           {session: true, hasBoard: true, away: true, verb: []string{"open"}},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			f := boardAppFixture(t)
			if !c.hasBoard {
				f.writeMap(t, f.byPID())
			}
			stateDir := f.dirs.BrigadeState
			if c.session {
				stateDir = f.stateDir
			}
			folder := foldersync.BoardPath(stateDir, fixtureTeamRef)
			if c.has {
				if _, err := (workitem.Store{Folder: folder}).Add(readBoard(t, folder), workitem.Fields{Title: new("Mend the pump"), List: new("todo")}, workitem.Author{}); err != nil {
					t.Fatal(err)
				}
			}
			verb := "board " + c.verb[0]
			done := map[string]string{"open": ownLink, "invite": invitedOne}[c.verb[0]]
			f.rec.on(verb, noBoard, okAnswer(done)).on("board changes", changesDoc(t, "0", false)).on("board push", knownAnswer(t))
			if c.away {
				f.rec.on("board changes", awayAnswer())
			}
			env, opts := f.terminalEnv(), BoardOptions{Team: fixtureTeamRef, NoOpen: true}
			if c.session {
				env, opts = f.sessionEnv(), BoardOptions{NoOpen: true}
			}
			if c.verb[0] == "invite" {
				opts.NoOpen = false
			}
			inv := f.inv(env, "", c.verb...)
			if c.inCheckout {
				inv.Deps.Getwd = func() (string, error) { return checkouts[c.off], nil }
			}
			err := Board(inv, opts)
			pushed := f.rec.specsOf("board push")
			if !c.begun {
				helps := "in a checkout of the team"
				if c.away {
					helps = "run the same command again"
				}
				wantBoardError(t, err, protocol.CodeConflict, "not on the server yet")
				wantBoardError(t, err, protocol.CodeConflict, helps)
				if b := readBoard(t, folder); len(pushed) != 0 || len(f.rec.specsOf(verb)) != 1 || len(b.Items) != 0 {
					t.Errorf("%d pushes, asked %d times", len(pushed), len(f.rec.specsOf(verb)))
				}
				return
			}
			if err != nil || len(pushed) == 0 || len(f.rec.specsOf(verb)) != 2 {
				t.Fatalf("%v; %d pushes, asked %d times", err, len(pushed), len(f.rec.specsOf(verb)))
			}
			var push protocol.BoardPush
			if err := json.Unmarshal(pushed[len(pushed)-1].Stdin, &push); err != nil {
				t.Fatal(err)
			}
			if len(push.Changes) != 1 || !strings.HasPrefix(push.Changes[0].Path, c.pushes) {
				t.Errorf("pushed %+v", push.Changes)
			}
			if b := readBoard(t, folder); !slices.Equal(b.Lists, workitem.DefaultLists()) || b.Skipped != 0 {
				t.Errorf("the board says something new: %+v", b)
			}

			// The push is not heard of here, so it is made again, of the same file.
			f.rec.on(verb, noBoard)
			wantBoardError(t, Board(inv, opts), protocol.CodeConflict, boardAppNotBegun)
			if files, err := filepath.Glob(filepath.Join(folder, "lists", "*")); err != nil || len(files) != strings.Count(c.pushes, "lists/") {
				t.Errorf("run again, the board has the files %v: %v", files, err)
			}
		})
	}
}

// TestBoardInvite: a terminal prints the link once. A session prints the
// file it is in, and no form of the command puts it in the transcript.
func TestBoardInvite(t *testing.T) {
	t.Parallel()
	f := boardAppFixture(t)
	out, _, _, err := f.boardRun(f.terminalEnv(), false, nil, BoardOptions{}, "invite", " Dana  Li ")
	want := "invited: Dana Li, until 2026-12-31 09:00 UTC; the link lets one person in, once, so give it to them alone\n" + appLink +
		"\n`brigade board withdraw 9c41d07e` ends it while nobody has opened it\n"
	if err != nil || out != want {
		t.Fatalf("a terminal: %v\n%s\nwant\n%s", err, out, want)
	}
	wantDoc(t, f.rec.specsOf("board invite")[0].Stdin, map[string]any{"name": "Dana Li"})

	var file string
	for _, asJSON := range []bool{true, false} {
		out, errs, _, err := f.boardRun(f.sessionEnv(), asJSON, nil, BoardOptions{}, "invite", "Dana Li")
		if err != nil || strings.Contains(out+errs, linkSecret) {
			t.Fatalf("a session, json %v: %v\n%s%s", asJSON, err, out, errs)
		}
		if asJSON {
			var env struct{ Result boardInviteResult }
			if err := json.Unmarshal([]byte(out), &env, json.MatchCaseInsensitiveNames(true)); err != nil {
				t.Fatal(err)
			}
			file = env.Result.File
		}
		if got := wantPrivate(t, file); got != appLink+"\n" || !strings.HasPrefix(file, f.stateDir) {
			t.Errorf("the link's file %s has %q", file, got)
		}
		if !asJSON && !strings.Contains(out, "wrote: the link, to "+file+", which only this user can read") {
			t.Errorf("a session is not told where the link is:\n%s", out)
		}
	}

	// A file whose invitation is over goes with the next one, and a
	// withdrawn one's at once.
	stale := filepath.Join(filepath.Dir(file), "00000000.txt")
	if err := errors.Join(os.WriteFile(stale, nil, 0o600), os.Chtimes(stale, time.Time{}, time.Now().Add(-8*24*time.Hour))); err != nil {
		t.Fatal(err)
	}
	if _, _, _, err := f.boardRun(f.sessionEnv(), false, nil, BoardOptions{}, "invite", "Dana Li"); err != nil {
		t.Fatal(err)
	}
	if _, err := os.Lstat(stale); !errors.Is(err, os.ErrNotExist) {
		t.Errorf("the file of an invitation that is over: %v", err)
	}
	out, _, _, err = f.boardRun(f.sessionEnv(), false, nil, BoardOptions{}, "withdraw", "9C41D07E")
	if err != nil || out != "withdrawn: the invitation of Dana Li; its link opens nothing now\n" {
		t.Errorf("withdraw: %v\n%s", err, out)
	}
	if _, err := os.Lstat(file); !errors.Is(err, os.ErrNotExist) {
		t.Errorf("the file of an invitation that was withdrawn: %v", err)
	}
	_, _, _, err = f.boardRun(f.sessionEnv(), false, nil, BoardOptions{}, "withdraw", "Dana Li")
	wantBoardError(t, err, protocol.CodeInvalidInput, "8 characters")
}

// TestBoardInviteAPersonOfTheBoard: --person is the one way to a person who
// is there, because the link gives their past away. A name that somebody
// has goes through, and whoever makes the link is told that the person waits.
func TestBoardInviteAPersonOfTheBoard(t *testing.T) {
	t.Parallel()
	f := boardAppFixture(t)
	// A server from before this marks nobody for it, and says nothing.
	f.rec.on("board invite", okAnswer(strings.Replace(invitedOne, `"name":"Dana Li"`, `"name":"ALICE"`, 1)))
	if old, _, _, err := f.boardRun(f.terminalEnv(), false, nil, BoardOptions{}, "invite", "ALICE"); err != nil || !strings.Contains(old, boardInviteUnmarked+"\n") {
		t.Errorf("the owner's invitation in a name that somebody has, on an older server: %v\n%s", err, old)
	}
	if old, _, _, err := f.boardRun(f.terminalEnv(), true, nil, BoardOptions{}, "invite", "ALICE"); err != nil || !strings.Contains(old, "too old to mark whoever opens the link") {
		t.Errorf("the same as data: %v\n%s", err, old)
	}
	waits := okAnswer(strings.Replace(invitedOne, `"name":"Dana Li"`, `"name":"bob","waits":true`, 1))
	f.rec.on("board invite", waits)
	owners, _, _, err := f.boardRun(f.terminalEnv(), false, nil, BoardOptions{}, "invite", "bob")
	if err != nil || !strings.Contains(owners, boardInviteWaitsOwner+"\n") {
		t.Errorf("the owner's invitation in a name that somebody has: %v\n%s", err, owners)
	}
	asJSON, _, _, err := f.boardRun(f.terminalEnv(), true, nil, BoardOptions{}, "invite", "bob")
	if err != nil || !strings.Contains(asJSON, `"waits":true`) {
		t.Errorf("the same as data: %v\n%s", err, asJSON)
	}
	sent := len(f.rec.specsOf("board invite"))
	f.rec.on("board invite", okAnswer(strings.Replace(invitedOne, `"name":"Dana Li"`, `"name":"bob","person_id":"`+bobID+`"`, 1)))
	out, _, _, err := f.boardRun(f.terminalEnv(), false, nil, BoardOptions{Person: "bob"}, "invite")
	if err != nil || !strings.HasPrefix(out, "invited: bob (b0b00000), until ") || strings.Contains(out, "not confirmed") {
		t.Fatalf("--person: %v\n%s", err, out)
	}
	wantDoc(t, f.rec.specsOf("board invite")[sent].Stdin, map[string]any{"person_id": bobID})

	// A member is not told who the people are, and invites all the same.
	f.rec.on("board people", failAnswer(protocol.CodeUnauthorized, "not an active member of this team")).on("board invite", waits)
	out, _, _, err = f.boardRun(f.terminalEnv(), false, nil, BoardOptions{}, "invite", "bob")
	if err != nil || !strings.Contains(out, boardInviteWaits+"\n") {
		t.Errorf("a member's invitation: %v\n%s", err, out)
	}
}

// TestBoardInviteThroughAGateway: the link goes to the person and nowhere
// else, and an invitation whose message did not go out is withdrawn.
func TestBoardInviteThroughAGateway(t *testing.T) {
	t.Parallel()
	f := boardAppFixture(t)
	f.rec.on("message send", okAnswer(sendResultJSON("message-1", false)))
	roster := func(harnesses ...string) {
		sessions := []map[string]any{}
		for _, h := range harnesses {
			sessions = append(sessions, map[string]any{
				"session_id": "session-of-" + h, "session_name": h, "human_label": h, "principal_ref": h, "state": "idle", "activity": "idle",
				"inbound": "accept", "harness": h, "last_seen_at": fixtureNow, "lease_until": fixtureNow.Add(time.Minute), "created_at": fixtureNow, "is_self": false,
			})
		}
		b, err := json.Marshal(map[string]any{"team_ref": fixtureTeamRef, "team_name": fixtureTeamName, "server_time": fixtureNow, "truncated": false, "sessions": sessions})
		if err != nil {
			t.Fatal(err)
		}
		f.rec.on("session list", okAnswer(string(b)))
	}
	roster("gateway-slack", "gateway-email", "gateway-msteams")
	for i, c := range []struct {
		opts     BoardOptions
		how, to  string
		sessions string
	}{
		{BoardOptions{Email: "dana@example.com"}, "email", "dana@example.com", "session-of-gateway-email"},
		{BoardOptions{Slack: "dana"}, "slack", "@dana", "session-of-gateway-slack"},
		{BoardOptions{Slack: "U0123ABCDE"}, "slack", "U0123ABCDE", "session-of-gateway-slack"},
		{BoardOptions{MSTeams: "Dana Reed"}, "Microsoft Teams", "@Dana Reed", "session-of-gateway-msteams"},
		{BoardOptions{MSTeams: "MSTeams: dana@example.com"}, "Microsoft Teams", "dana@example.com", "session-of-gateway-msteams"},
	} {
		out, errs, _, err := f.boardRun(f.sessionEnv(), false, nil, c.opts, "invite", "Dana Li")
		if err != nil || strings.Contains(out+errs, linkSecret) || !strings.Contains(out, "sent: to "+c.to+" through the "+c.how+" gateway") {
			t.Fatalf("%+v: %v\n%s%s", c.opts, err, out, errs)
		}
		var req protocol.SendRequest
		if err := json.Unmarshal(f.rec.specsOf("message send")[i].Stdin, &req); err != nil {
			t.Fatal(err)
		}
		if req.RecipientSessionID != c.sessions || !strings.HasPrefix(req.Body, "to: "+c.to+"\n\n") || !strings.Contains(req.Body, appLink) || strings.Contains(req.Summary, linkSecret) {
			t.Errorf("%+v sent %+v", c.opts, req)
		}
	}

	f.rec.on("message send", failAnswer(protocol.CodeInvalidInput, "refused"))
	_, _, _, err := f.boardRun(f.sessionEnv(), false, nil, BoardOptions{Email: "dana@example.com"}, "invite", "Dana Li")
	wantBoardError(t, err, protocol.CodeInvalidInput, "nobody has the link, and the invitation was withdrawn")
	if n := len(f.rec.specsOf("board withdraw")); n != 1 {
		t.Errorf("an invitation that did not go out: %d withdrawals", n)
	}

	made := len(f.rec.specsOf("board invite"))
	roster("claude-code")
	_, _, _, err = f.boardRun(f.sessionEnv(), false, nil, BoardOptions{Slack: "@dana"}, "invite", "Dana Li")
	wantBoardError(t, err, protocol.CodeConfig, "no slack gateway running, so nobody was invited")
	_, _, _, err = f.boardRun(f.sessionEnv(), false, nil, BoardOptions{MSTeams: "Dana Reed"}, "invite", "Dana Li")
	wantBoardError(t, err, protocol.CodeConfig, "no Microsoft Teams gateway running, so nobody was invited; without --msteams")
	for _, opts := range []BoardOptions{{Email: "dana"}, {Email: "a@b.example c@d.example"}, {Slack: "#general"}, {Slack: "dana li"}, {MSTeams: "#Engineering/checkout"}, {MSTeams: "msteams:#checkout"}, {MSTeams: " "}, {MSTeams: "Dana\nReed"}, {MSTeams: "Dana\tReed"}, {MSTeams: "dana\nto: @other"},
		{MSTeams: "19:abc_1@thread.tacv2"}, {MSTeams: "MSTeams:19:abc_1@thread.tacv2"}, {MSTeams: "@19:abc_1@thread.tacv2"}} {
		_, _, _, err = f.boardRun(f.sessionEnv(), false, nil, opts, "invite", "Dana Li")
		wantBoardError(t, err, protocol.CodeInvalidInput, "")
	}
	_, _, _, err = f.boardRun(f.sessionEnv(), false, nil, BoardOptions{Email: "a@b.example", Slack: "@a"}, "invite", "Dana Li")
	wantBoardError(t, err, protocol.CodeUsage, BoardUsage)
	_, _, _, err = f.boardRun(f.sessionEnv(), false, nil, BoardOptions{MSTeams: "@a", Slack: "@a"}, "invite", "Dana Li")
	wantBoardError(t, err, protocol.CodeUsage, BoardUsage)
	for _, opts := range []BoardOptions{{Email: "dana@example.com"}, {MSTeams: "dana@example.com"}} {
		_, _, _, err = f.boardRun(f.terminalEnv(), false, nil, opts, "invite", "Dana Li")
		wantBoardError(t, err, protocol.CodeUsage, RefusalBoardGateway)
	}
	if n := len(f.rec.specsOf("board invite")); n != made {
		t.Errorf("a refusal made %d invitations", n-made)
	}
}

// TestBoardRemove: it names what is left in the team and how each ends.
func TestBoardRemove(t *testing.T) {
	t.Parallel()
	f := boardAppFixture(t)
	answer := func(changed, installations string) string {
		return `{"team_ref":"t","person_id":"` + bobID + `","name":"bob","changed":` + changed + `,"installations":[` + installations + `]}`
	}
	f.rec.on("board people", okAnswer(`{`+people+`,"waiting":[
		{"line":"0000000a","person_id":"`+bobID+`","principal_ref":"s-bob-2nd","human_label":"bob","joined_at":"2026-12-24T09:00:00Z"},
		{"line":"0000000b","person_id":"`+aliceID+`","principal_ref":"s-other","human_label":"alice","joined_at":"2026-12-24T09:00:00Z"}]}`))
	f.rec.on("board remove", okAnswer(answer("true", `{"principal_ref":"s-bob-new","human_label":"bob"}`)), okAnswer(answer("false", "")))
	out, _, _, err := f.boardRun(f.terminalEnv(), false, nil, BoardOptions{}, "remove", "bob")
	want := `removed: bob (b0b00000) is out of this team's board, in every browser, and the links they made that nobody opened let nobody in
they are in the team still. Each of these ends one installation, and with --ban after it that one cannot join again:
  bob [s-bob-ne]  brigade team revoke-member --team team-ref-1 --principal s-bob-new
by what ` + "`brigade board people`" + ` says of who waits, these may be theirs too, and whoever has one can sign in with it. End each that is:
  bob [s-bob-2n]  brigade team revoke-member --team team-ref-1 --principal s-bob-2nd
whoever has the join secret can join as a new installation: to keep them out, run ` + "`brigade team rotate-secret --team team-ref-1 --secret-file <path>`" + ` too
` + "`brigade board invite --team team-ref-1 --person b0b00000`" + ` lets them in again
`
	if err != nil || out != want {
		t.Errorf("remove: %v\n%s\nwant\n%s", err, out, want)
	}
	wantDoc(t, f.rec.specsOf("board remove")[0].Stdin, map[string]any{"person_id": bobID})
	out, _, _, err = f.boardRun(f.terminalEnv(), false, nil, BoardOptions{}, "remove", "b0b0")
	if err != nil || !strings.HasPrefix(out, "removed already: bob") || !strings.Contains(out, "`brigade board invite --team team-ref-1 --person b0b00000` lets them in again") {
		t.Errorf("remove again: %v\n%s", err, out)
	}
}

// TestTheOwnerSaysWhoIsLetInInASession: remove says where the commands it
// names are run, because revoke-member refuses there, and the link of an
// invitation that gives somebody's past is in the file alone.
func TestTheOwnerSaysWhoIsLetInInASession(t *testing.T) {
	t.Parallel()
	f := boardAppFixture(t)
	f.rec.on("board people", okAnswer(`{`+people+`,"waiting":[`+bobLine+`]}`))
	f.rec.on("board remove", okAnswer(`{"team_ref":"t","person_id":"`+bobID+`","name":"bob","changed":true,"installations":[{"principal_ref":"r-bob-old","human_label":"bob"}]}`))
	out, _, _, err := f.boardRun(f.sessionEnv(), false, nil, BoardOptions{}, "remove", "bob")
	if err != nil || !strings.HasPrefix(out, "removed: bob (b0b00000)") ||
		!strings.Contains(out, "Each of these ends one installation from your own terminal, and with --ban after it") ||
		!strings.Contains(out, "End each that is, from your own terminal:\n") {
		t.Errorf("remove in a session: %v\n%s", err, out)
	}
	wantDoc(t, f.rec.specsOf("board remove")[0].Stdin, map[string]any{"person_id": bobID})

	for _, asJSON := range []bool{false, true} {
		out, errs, _, err := f.boardRun(f.sessionEnv(), asJSON, nil, BoardOptions{Person: "bob"}, "invite")
		if err != nil || strings.Contains(out+errs, linkSecret) {
			t.Fatalf("invite --person in a session, json %v: %v\n%s%s", asJSON, err, out, errs)
		}
	}
	wantDoc(t, f.rec.specsOf("board invite")[0].Stdin, map[string]any{"person_id": bobID})
	if got := wantPrivate(t, filepath.Join(f.stateDir, "app", "invitations", "9c41d07e.txt")); got != appLink+"\n" {
		t.Errorf("the link's file has %q", got)
	}
}

// TestWhichTeamsGetTheApp: each team without it is told what is missing in
// one sentence that ends in the page about it (the plan's section 8).
func TestWhichTeamsGetTheApp(t *testing.T) {
	t.Parallel()
	page := func(sentence, page string) {
		t.Helper()
		path, ok := strings.CutPrefix(sentence[strings.LastIndex(sentence, " ")+1:], "https://github.com/appshapes/brigade/blob/master/")
		if _, err := os.Stat(filepath.Join("..", "..", "..", filepath.FromSlash(path))); !ok || err != nil || path != page {
			t.Errorf("the page of %q: %v", sentence, err)
		}
	}
	page(BoardAppOtherBackend, "docs/team-admin/members/move-the-team.md")
	page(BoardAppOldServer, "docs/project-owner/server/keep-the-server.md")
	page(BoardAppNotSetUp, "docs/project-owner/server/sign-in.md")
	page(BoardAppBoardOff, "docs/team-admin/configure/board.md")

	lacks := func(reason string) answer {
		return answer{errObj: &protocol.ErrorObject{Code: protocol.CodeConfig, Message: "m", Details: map[string]string{"reason": reason}}}
	}
	for _, verb := range [][]string{{"open"}, {"invite", "Dana Li"}} {
		for _, session := range []bool{true, false} {
			f := boardAppFixture(t)
			told := func(want string) {
				t.Helper()
				env := f.terminalEnv()
				if session {
					env = f.sessionEnv()
				}
				out, errs, opened, err := f.boardRun(env, false, nil, BoardOptions{}, verb...)
				wantBoardError(t, err, protocol.CodeConfig, want)
				if out+errs != "" || len(opened) != 0 {
					t.Errorf("%v: %d opened, printed\n%s%s", verb, len(opened), out, errs)
				}
			}
			f.rec.on("board "+verb[0], lacks(protocol.ReasonServerLacksApp))
			told(BoardAppOldServer)
			f.rec.on("board "+verb[0], lacks(protocol.ReasonAppNotSetUp))
			told(BoardAppNotSetUp)
			if session {
				f.writeMap(t, f.byPID())
				told(BoardAppBoardOff)
			}
			f = boardAppFixture(t)
			f.rec.on("describe", okAnswer(describedTeam("team.roster")))
			told(BoardAppOtherBackend)
		}
	}

	// In a terminal the checkout's file says that the board is off, when it
	// is this team's.
	f := boardAppFixture(t)
	for _, c := range []struct {
		team, sync string
		off        bool
	}{{fixtureTeamRef, `,"sync":{"folders":["docs"]}`, true}, {fixtureTeamRef, "", true}, {fixtureTeamRef, `,"sync":{"board":true}`, false}, {"another", "", false}} {
		dir := t.TempDir()
		if err := os.Mkdir(filepath.Join(dir, ".git"), 0o700); err != nil {
			t.Fatal(err)
		}
		file := `{"version":1,"adapter":"peoplefake","url":"https://brigade.example.com","publishable_key":"k","team_ref":"` + c.team + `","team_name":"ops"` + c.sync + `}`
		if err := os.WriteFile(filepath.Join(dir, teamfile.FileName), []byte(file), 0o600); err != nil {
			t.Fatal(err)
		}
		if _, err := teamfile.Parse(filepath.Join(dir, teamfile.FileName)); err != nil {
			t.Fatalf("the test's own team file: %v", err)
		}
		for _, session := range []bool{false, true} {
			env, opts, off := f.terminalEnv(), BoardOptions{Team: fixtureTeamRef}, c.off
			if session {
				// One without the board goes by the file too, and by itself
				// where the file is another team's.
				f.writeMap(t, f.byPID())
				env, opts, off = f.sessionEnv(), BoardOptions{}, c.off || c.team != fixtureTeamRef
			}
			inv := f.inv(env, "", "open")
			inv.Deps.Getwd = func() (string, error) { return dir, nil }
			inv.Deps.OpenPage = func(string) error { return nil }
			err := Board(inv, opts)
			if off {
				wantBoardError(t, err, protocol.CodeConfig, BoardAppBoardOff)
			} else if err != nil {
				t.Errorf("%+v, session %v: %v", c, session, err)
			}
		}
	}

	// Where this machine has not joined the team, nothing is known of it.
	f = boardAppFixture(t)
	f.rec.on("describe", okAnswer(strings.Replace(describedTeam("team.roster"), `"state":"joined","backend":"b","principal_ref":"`+fixturePrincipal+`","team_ref":"`+fixtureTeamRef+`","team_name":"`+fixtureTeamName+`"`, `"state":"unconfigured"`, 1)))
	for _, verb := range []string{"open", "people"} {
		_, _, _, err := f.boardRun(f.terminalEnv(), false, nil, BoardOptions{}, verb)
		wantBoardError(t, err, protocol.CodeConfig, BoardNotJoined)
	}
}

// TestBoardPeopleOfTheApp: who signs in, who is out and what waits to be
// opened, in the words of whoever they came from.
func TestBoardPeopleOfTheApp(t *testing.T) {
	t.Parallel()
	f := boardAppFixture(t)
	doc := strings.Replace(people, `"labels":["bob"]`, `"labels":["bob"],"removed":true,"accounts":[{"provider":"google","name":"Bob, \u202e(admin)","address":"bob\u001b@example.com","since":"2026-12-24T09:00:00Z","invited_by":{"person_id":"`+aliceID+`","name":"alice"}}]`, 1)
	f.rec.on("board people", okAnswer(`{`+doc+`,"waiting":[],"invitations":[
		{"invitation_id":"9c41d07e","name":"Dana Li","by":{"name":"kim\u001b[31m"},"ends_at":"2026-12-31T09:00:00Z"},
		{"invitation_id":"0c41d07e","name":"bob","person_id":"`+bobID+`","by":{"person_id":"`+aliceID+`","name":"alice"},"ends_at":"2026-12-31T09:00:00Z"}]}`))
	out, _, _, err := f.boardRun(f.terminalEnv(), false, nil, BoardOptions{}, "people")
	want := `
who signs in to the board's app, by what the provider said of them then:
  bob (b0b00000)  google: "Bob, (admin)", bob@example.com, since 2026-12-24 09:00 UTC, invited by alice (a11ce000)

removed from the app; ` + "`brigade board invite --person <person>`" + ` lets one in again:
  bob (b0b00000)

invitations nobody has opened; ` + "`brigade board withdraw <invitation>`" + ` ends one:
  9c41d07e  Dana Li, invited by "kim[31m", until 2026-12-31 09:00 UTC
  0c41d07e  bob (b0b00000), invited by alice (a11ce000), until 2026-12-31 09:00 UTC

nothing waits for your word
`
	if err != nil || !strings.HasSuffix(out, want) {
		t.Errorf("%v\n%s\nwant it to end\n%s", err, out, want)
	}
	// The lines clean what they print once more, so the JSON is what shows it.
	out, _, _, err = f.boardRun(f.terminalEnv(), true, nil, BoardOptions{}, "people")
	if err != nil || !strings.Contains(out, `"name":"Bob, (admin)","address":"bob@example.com"`) {
		t.Errorf("JSON: %v\n%s", err, out)
	}
}
