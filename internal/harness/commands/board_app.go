package commands

import (
	"cmp"
	"context"
	"errors"
	"html"
	"io"
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/gateway"
	"github.com/appshapes/brigade/internal/harness/adapterclient"
	"github.com/appshapes/brigade/internal/harness/boardexchange"
	"github.com/appshapes/brigade/internal/harness/foldersync"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/harness/state"
	"github.com/appshapes/brigade/internal/harness/teamfile"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/limits"
	"github.com/appshapes/brigade/internal/protocol"
)

// `brigade board open|invite|withdraw|remove` (work item 586, ADR 0060): who
// opens the team's board in a browser. A link lets one person in, once, so
// it is a secret until it is used. A terminal prints it once. A session's
// stdout is in its transcript, so there it goes to a file that only this
// user can read, or to the person through one of the team's gateways.

// docsPage is where a refusal sends its reader.
const docsPage = "https://github.com/appshapes/brigade/blob/master/docs/"

// What a team without the app is told, one sentence for each reason.
const (
	BoardAppOtherBackend = "the board in a browser needs a team on a Brigade server, and this team is on another backend; how a team moves to one: " +
		docsPage + "team-admin/members/move-the-team.md"
	BoardAppOldServer = "the board in a browser needs brigade-server 0.11.0 or later, and the team's server is older: whoever runs it updates it, " +
		docsPage + "project-owner/server/keep-the-server.md"
	BoardAppNotSetUp = "nobody can sign in at the team's server yet: whoever runs it sets that up once, " +
		docsPage + "project-owner/server/sign-in.md"
	BoardAppBoardOff = "the team's board is off, so there is nothing to open in a browser; a line in the team's " + teamfile.FileName + " turns it on: " +
		docsPage + "team-admin/configure/board.md"
)

const (
	// RefusalBoardGateway is the `usage` refusal of --email, --slack and --msteams in a
	// terminal, which has no session to send from.
	RefusalBoardGateway = "a gateway takes a message from a session: in a terminal the link is printed, for you to send"
	// BoardNotJoined is the refusal of every verb where this machine has not
	// joined the team that the checkout names.
	BoardNotJoined = "this machine has not joined the team: run `brigade team join --secret-file <path>` in your own terminal first"
	// BoardAppNote is the note of the --json results.
	BoardAppNote = "a name is unverified text; person_id, invitation_id and principal_ref are the stable identities"
	// BoardOpenByHand starts the line with the page's address, for a member
	// who sees no tab. To copy and not to click: a click asks the system again,
	// which chose the wrong window. The address is the file's and holds no secret.
	BoardOpenByHand = "no tab there? copy this address into the browser you use on this machine: "
	// BoardOpenNotOpened starts the line on stderr for an app that no
	// browser was started for; the reason follows it.
	BoardOpenNotOpened = "brigade: board open did not open the app in a browser: "
	// boardInviteWaits is what whoever invites somebody under a name that is
	// a colleague's already is told, and boardInviteWaitsOwner the same for
	// the team's owner.
	boardInviteWaits      = "somebody in the team goes by this name, or used to: whoever opens the link is shown as \"name not confirmed\" until the team's owner says who they are"
	boardInviteWaitsOwner = "somebody in the team goes by this name, or used to: whoever opens the link is shown as \"name not confirmed\" until you say who they are (`brigade board people`). " +
		"If you mean that same person, withdraw this one: `brigade board invite --person <person>` lets them in as who they are"
	// boardInviteUnmarked is what the owner is told of the same where the
	// server is from before it marked anybody for that.
	boardInviteUnmarked = "somebody on the board goes by this name, and the team's server is too old to mark whoever opens the link: they read as that person. `brigade board invite --person <person>` lets in " +
		"that person themselves; for somebody else, withdraw this one and invite them by a name that tells the two apart"
	// boardAppNotBegun and boardAppNotInCheckout refuse for a board that the
	// server has nothing of: it could not be asked long enough to begin one,
	// or nothing here says that the team has one.
	boardAppNotBegun      = "the team's board is not on the server yet, and the server could not be asked long enough to begin it: run the same command again"
	boardAppNotInCheckout = "the team's board is not on the server yet: run the same command in a checkout of the team whose .brigade.json turns the board on, which begins it"
	// boardOwnLinkLine says what the page of a member's own link does.
	boardOwnLinkLine = "the page asks whether this installation is yours, and then you sign in; it works once, for 5 minutes"
)

// invitationFileLife is how long the file of an invitation is kept: as long
// as a server keeps the invitation.
const invitationFileLife = 7 * 24 * time.Hour

type (
	boardOpenResult struct {
		TeamRef string `json:"team_ref"`
		AppURL  string `json:"app_url"`
		// Link is in a terminal's answer alone, and there only when no
		// browser was started.
		Link string `json:"link,omitzero"`
		// File is the page that goes on to the app, and URL the same as
		// a file: address, which holds no secret.
		File   string     `json:"file,omitzero"`
		URL    string     `json:"url,omitzero"`
		EndsAt *time.Time `json:"ends_at,omitzero"`
		// Opened says that the default browser was asked, which is all that
		// the command can know.
		Opened bool   `json:"opened"`
		Note   string `json:"note"`
	}
	boardInviteResult struct {
		TeamRef      string    `json:"team_ref"`
		InvitationID string    `json:"invitation_id"`
		Name         string    `json:"name"`
		PersonID     string    `json:"person_id,omitzero"`
		EndsAt       time.Time `json:"ends_at"`
		// Waits is that whoever opens the link waits for the owner's word.
		Waits bool `json:"waits,omitzero"`
		// One of three: a terminal has the link, a session the file it is
		// in, or how it was sent.
		Link      string `json:"link,omitzero"`
		File      string `json:"file,omitzero"`
		SentBy    string `json:"sent_by,omitzero"`
		MessageID string `json:"message_id,omitzero"`
		Note      string `json:"note"`
	}
	boardWithdrawResult struct {
		protocol.BoardWithdrawResult
		Note string `json:"note"`
	}
	boardRemoveResult struct {
		protocol.BoardRemoveResult
		// Waiting is the installations that nobody has said are this
		// person's, though their label or the board says so.
		Waiting []protocol.BoardRemains `json:"waiting,omitzero"`
		Note    string                  `json:"note"`
	}
)

// boardApp runs one of the four verbs. Their words were counted before.
func (inv Invocation) boardApp(t *target, verb string, args []string, opts BoardOptions) error {
	switch verb {
	case boardOpen, boardInvite:
		if inv.boardIsOff(t) {
			return &protocol.Error{Code: protocol.CodeConfig, Message: BoardAppBoardOff, Details: map[string]string{"reason": ReasonNoBoard}}
		}
		run := func() error {
			if verb == boardOpen {
				return inv.openBoardApp(t, opts.NoOpen)
			}
			return inv.inviteToBoard(t, args, opts)
		}
		err := run()
		if !isReason(err, ReasonNoBoard) {
			return err
		}
		says := boardAppNotInCheckout
		if inv.boardIsOn(t) {
			// What was pushed can have been lost on its way, and then the server has still nothing of it.
			if inv.beginBoard(t) {
				if err = run(); !isReason(err, ReasonNoBoard) {
					return err
				}
			}
			says = boardAppNotBegun
		}
		// The server's own words send the user to add something, which nobody has to.
		return &protocol.Error{Code: protocol.CodeConflict, Message: says, Details: map[string]string{"reason": ReasonNoBoard}}
	case boardWithdraw:
		return inv.withdrawInvitation(t, args[0])
	default:
		return inv.removePerson(t, args[0], opts.Team)
	}
}

// boardIsOff says whether the team has turned its board off, as far as this
// machine can say: a session that has the board says no, and else the team
// file of the checkout says it, when it is this team's. A session can be
// without a board that the file turns on: its server is older, or the line
// is newer than the session. The server then says what is missing.
func (inv Invocation) boardIsOff(t *target) bool {
	if t.inSession && t.session.BoardFolder != "" {
		return false
	}
	if on, says := inv.fileSaysBoard(t); says {
		return !on
	}
	return t.inSession
}

// boardIsOn says whether the team has turned its board on, for certain: a
// terminal in a folder of no team can be told by nothing.
func (inv Invocation) boardIsOn(t *target) bool {
	if on, says := inv.fileSaysBoard(t); says {
		return on
	}
	return t.inSession && t.session.BoardFolder != ""
}

// fileSaysBoard is what the team file of the checkout says of the board,
// when it is this team's.
func (inv Invocation) fileSaysBoard(t *target) (on, says bool) {
	path, ok := teamfile.Discover(inv.mustGetwd())
	if !ok {
		return false, false
	}
	f, err := teamfile.Parse(path)
	if err != nil || t.describe.Profile.TeamRef != f.TeamRef {
		return false, false
	}
	return f.Sync != nil && f.Sync.Board, true
}

// boardBeginBudget is how long that waits for the server: nothing opens
// without it, so a slow line gets more than a change does that can go later.
const boardBeginBudget = 10 * limits.Times * time.Second

// beginBoard brings the team's board to a server that has nothing of it
// (work item 722): what this machine has, or, where nothing is on the board
// yet, a first change that says nothing. The server makes the people of a
// team when its board arrives, and lets nobody in before. False is a server
// that could not be asked: its first refusal stands.
func (inv Invocation) beginBoard(t *target) bool {
	m := t.session
	if m == nil {
		m = &sessionmap.ByPID{ConfigDir: t.configDir, TeamKey: t.profile}
	}
	folder := cmp.Or(m.BoardFolder, foldersync.BoardPath(t.stateDir, t.describe.Profile.TeamRef))
	place := boardexchange.Place{Folder: folder, StateDir: t.stateDir, TeamKey: t.profile}
	server := inv.newBoardServer(place, t.client)
	server.deadline = time.Now().Add(boardBeginBudget)
	_, err := server.read(folder)
	if err == nil && place.Empty() {
		store := workitem.Store{Folder: folder, Now: inv.Deps.Now, Wrote: server.written}
		if err = store.Begin(inv.workItemAuthor(m)); err == nil {
			server.send()
		}
	}
	if err != nil {
		inv.logger().Info("board: the team's board could not be brought to its server", log.Err(err))
	}
	return err == nil
}

// boardAppRefused puts the sentence for the reason, with its page, in place
// of the adapter's.
func boardAppRefused(err error) error {
	var perr *protocol.Error
	if !errors.As(err, &perr) || perr.Code != protocol.CodeConfig {
		return adminRefused(err)
	}
	message := map[string]string{
		protocol.ReasonServerLacksApp: BoardAppOldServer,
		protocol.ReasonAppNotSetUp:    BoardAppNotSetUp,
	}[perr.Details["reason"]]
	if message == "" {
		return err
	}
	out := *perr
	out.Message = message
	return &out
}

// openBoardApp opens the app for the member who runs the command. The
// address that the browser is given may hold a secret, and a program's
// arguments are open to every user of the machine, so what is opened is a
// page of this user's own that goes on to it.
func (inv Invocation) openBoardApp(t *target, noOpen bool) error {
	res, err := call(func(ctx context.Context) (*protocol.BoardOpenResult, error) { return t.client.BoardOpen(ctx) })
	if err != nil {
		return boardAppRefused(err)
	}
	out := boardOpenResult{TeamRef: sanitizeID(res.TeamRef), AppURL: res.AppURL, EndsAt: res.EndsAt, Note: BoardAppNote}
	if t.inSession || !noOpen {
		if out.File, err = privateFile(t.stateDir, "open", filepath.Base(foldersync.BoardPath(t.stateDir, res.TeamRef))+".html", openingPage(cmp.Or(res.Link, res.AppURL))); err != nil {
			inv.logger().Warn("board open: the page could not be written", log.Err(err))
			return &protocol.Error{Code: protocol.CodeInternal, Message: "the page that opens the app could not be written"}
		}
		out.URL = fileURL(out.File)
	}
	if !noOpen {
		if err := inv.openPage(out.File); err == nil {
			out.Opened = true
			out.Note += PageOpenedNote
		} else if inv.Err != nil {
			_, _ = io.WriteString(inv.Err, BoardOpenNotOpened+oneLine(protocol.Sanitize(err.Error()))+"\n")
		}
	}
	if !t.inSession && !out.Opened {
		out.Link = res.Link
	}
	if inv.JSON {
		return writeJSON(inv.Out, out)
	}
	var lines []string
	switch {
	case out.Opened:
		lines = []string{"asked your default browser to open the board's app, " + res.AppURL, BoardOpenByHand + out.URL}
	case res.Link == "":
		lines = []string{"open in a browser: " + res.AppURL}
	case t.inSession:
		lines = []string{"wrote: " + out.URL, "open that page in a browser on this machine: it goes on to the board's app, " + res.AppURL}
	default:
		lines = []string{"open in a browser: " + res.Link}
	}
	if res.Link != "" {
		lines = append(lines, boardOwnLinkLine)
	}
	return writeLines(inv.Out, lines...)
}

// openingPage is the page that goes on to an address. The address was
// checked to have no character that ends an attribute.
func openingPage(address string) string {
	a := html.EscapeString(address)
	return `<!DOCTYPE html>
<html lang="en">
<meta charset="utf-8">
<meta name="referrer" content="no-referrer">
<meta http-equiv="refresh" content="0; url=` + a + `">
<title>The Brigade Board</title>
<p><a href="` + a + `">Open the Brigade Board</a></p>
</html>
`
}

// privateFile writes a file of the app's that only this user can read,
// under Brigade's state directory, and lets go of those of its kind whose
// invitation is over.
func privateFile(stateDir, kind, name, content string) (string, error) {
	dir := filepath.Join(stateDir, "app", kind)
	//nolint:gosec // G302: a directory needs its search bit; 0700 is its owner alone
	if err := cmp.Or(os.MkdirAll(dir, 0o700), os.Chmod(dir, 0o700)); err != nil {
		return "", err
	}
	old, _ := os.ReadDir(dir)
	for _, e := range old {
		if info, err := e.Info(); err == nil && info.Mode().IsRegular() && time.Since(info.ModTime()) > invitationFileLife {
			_ = os.Remove(filepath.Join(dir, e.Name()))
		}
	}
	path := filepath.Join(dir, name)
	return path, adapterkit.WriteAtomic(path, []byte(content))
}

// inviteToBoard makes a link for a new person, or with --person for one the
// board has, and gives it to whoever ran the command.
func (inv Invocation) inviteToBoard(t *target, args []string, opts BoardOptions) error {
	send, err := t.invitationRoad(opts)
	if err != nil {
		return err
	}
	req, isOwner := &protocol.BoardInvite{}, false
	// Only the owner is told who the people are.
	list, err := call(func(ctx context.Context) (*protocol.BoardPeopleResult, error) { return t.client.BoardPeople(ctx) })
	switch {
	case opts.Person != "":
		if err != nil {
			return boardAppRefused(err)
		}
		if req.PersonID, err = onePerson(list, opts.Person); err != nil {
			return err
		}
	default:
		req.Name = oneLine(protocol.Sanitize(args[0]))
		if req.Name == "" {
			return boardNotOne("name", "the name of the person to invite has nothing in it that can be shown")
		}
		isOwner = err == nil
	}
	res, err := call(func(ctx context.Context) (*protocol.BoardInviteResult, error) { return t.client.BoardInvite(ctx, req) })
	if err != nil {
		return boardAppRefused(err)
	}
	out := boardInviteResult{
		TeamRef: sanitizeID(res.TeamRef), InvitationID: res.InvitationID, Name: protocol.SanitizeLabel(res.Name),
		PersonID: res.PersonID, EndsAt: res.EndsAt, Waits: res.Waits, Note: BoardAppNote,
	}
	until := boardDay(&res.EndsAt)
	who := boardWord(out.Name)
	if out.PersonID != "" {
		who += " (" + out.PersonID[:8] + ")"
	}
	lines := []string{"invited: " + who + ", until " + until + "; the link lets one person in, once, so give it to them alone"}
	switch {
	case send != nil:
		// The message is the one place the link is in, so an invitation that
		// did not go out is nobody's and ends.
		id, err := inv.sendInvitation(t, send, res)
		if err != nil {
			_, werr := call(func(ctx context.Context) (*protocol.BoardWithdrawResult, error) {
				return t.client.BoardWithdraw(ctx, &protocol.BoardWithdraw{InvitationID: res.InvitationID})
			})
			return invitationNotSent(err, res.InvitationID, werr == nil)
		}
		out.SentBy, out.MessageID = send.kind, id
		lines = append(lines, "sent: to "+oneLine(protocol.Sanitize(send.to))+" through the "+state.RoadName(send.kind)+" gateway, message "+idLine(id))
	case t.inSession:
		if out.File, err = privateFile(t.stateDir, "invitations", res.InvitationID+".txt", res.Link+"\n"); err != nil {
			inv.logger().Warn("board invite: the link could not be written", log.Err(err))
			return invitationNotSent(&protocol.Error{Code: protocol.CodeInternal, Message: "the link's file could not be written"}, res.InvitationID, false)
		}
		lines = append(lines, "wrote: the link, to "+out.File+", which only this user can read; it is not printed in a session")
	default:
		out.Link = res.Link
		lines = append(lines, res.Link)
	}
	unmarked := isOwner && !res.Waits && goesBy(list, req.Name)
	if inv.JSON {
		if unmarked {
			out.Note += ". " + strings.ToUpper(boardInviteUnmarked[:1]) + boardInviteUnmarked[1:]
		}
		return writeJSON(inv.Out, out)
	}
	switch {
	case res.Waits && isOwner:
		lines = append(lines, boardInviteWaitsOwner)
	case res.Waits:
		lines = append(lines, boardInviteWaits)
	case unmarked:
		lines = append(lines, boardInviteUnmarked)
	}
	return writeLines(inv.Out, append(lines, "`brigade board withdraw "+res.InvitationID+"` ends it while nobody has opened it")...)
}

// goesBy says whether a person of the list has that name or label.
func goesBy(list *protocol.BoardPeopleResult, name string) bool {
	same := func(l string) bool { return workitem.SameMember(labelLine(l), labelLine(name)) }
	return slices.ContainsFunc(list.People, func(p protocol.BoardPerson) bool {
		return same(p.Name) || slices.ContainsFunc(p.Labels, same)
	})
}

// An invitationSend is the gateway that takes an invitation, and to whom.
type invitationSend struct{ kind, to, session string }

// slackID is a member's id in Slack, which the gateway takes as it is.
var slackID = regexp.MustCompile(`^[UW][A-Z0-9]{8,}$`)

// invitationRoad finds the gateway that --email, --slack or --msteams names,
// before an invitation is made; nil for none.
func (t *target) invitationRoad(opts BoardOptions) (*invitationSend, error) {
	send, harness := invitationSend{kind: state.RecipientEmail, to: opts.Email}, gateway.HarnessEmail
	if opts.Slack != "" {
		send, harness = invitationSend{kind: state.RecipientSlack, to: opts.Slack}, gateway.HarnessSlack
		if !strings.Contains(send.to, "@") && !strings.HasPrefix(send.to, "#") && !slackID.MatchString(send.to) {
			send.to = "@" + send.to
		}
	}
	unwanted := " \t\r\n"
	if opts.MSTeams != "" {
		// A person's name on Teams is a first and a last one.
		send, harness = invitationSend{kind: state.RecipientMSTeams, to: strings.TrimSpace(opts.MSTeams)}, gateway.HarnessMSTeams
		if len(send.to) > len(state.MSTeamsPrefix) && strings.EqualFold(send.to[:len(state.MSTeamsPrefix)], state.MSTeamsPrefix) {
			send.to = strings.TrimSpace(send.to[len(state.MSTeamsPrefix):])
		}
		if unwanted = "\t\r\n"; !strings.Contains(send.to, "@") && !strings.HasPrefix(send.to, "#") {
			send.to = "@" + send.to
		}
	}
	kind := state.RecipientKind(send.to)
	switch {
	case send.to == "":
		return nil, nil
	case strings.HasPrefix(send.to, "#"), opts.MSTeams != "" && strings.Contains(send.to, "@thread."):
		// The second is a channel's id in Teams, which reads as an address.
		return nil, boardNotOne(send.kind, "a link lets one person in: name a person, not a channel")
	case kind == "" && opts.MSTeams != "" || strings.ContainsAny(send.to, unwanted) || opts.Email != "" && kind != state.RecipientEmail:
		return nil, boardNotOne(send.kind, "that is no address the "+state.RoadName(send.kind)+" gateway can send to")
	}
	list, err := callWithin(RosterTimeout, func(ctx context.Context) (*adapterclient.ListResult, error) { return t.client.ListSessions(ctx, false) })
	if err != nil {
		return nil, err
	}
	for i := range list.Sessions {
		if s := &list.Sessions[i]; s.Harness == harness && s.State != protocol.SessionStateOffline {
			send.session = s.SessionID
			return &send, nil
		}
	}
	return nil, &protocol.Error{
		Code: protocol.CodeConfig, Message: "the team has no " + state.RoadName(send.kind) + " gateway running, so nobody was invited; without --" + send.kind + " the link is written to a file",
		Details: map[string]string{"reason": "no_gateway"},
	}
}

// sendInvitation gives the link to the gateway.
func (inv Invocation) sendInvitation(t *target, send *invitationSend, res *protocol.BoardInviteResult) (string, error) {
	team := attrLine(t.describe.Profile.TeamName)
	req := &protocol.SendRequest{
		SenderSessionID: t.selfSessionID(), RecipientSessionID: send.session,
		Summary: protocol.TruncateRunes("Your invitation to the board of "+team, protocol.MaxSummaryChars),
		Body: "to: " + send.to + "\n\nYou are invited to the work board of the team " + team + ".\n\n" +
			"Open this link and sign in: " + res.Link + "\n\n" +
			"It lets one person in, once, until " + boardDay(&res.EndsAt) + ". Do not pass it on.\n",
	}
	req.IdempotencyKey = IdempotencyKey(req, inv.Deps.now())
	resp, err := call(func(ctx context.Context) (*protocol.SendResponse, error) { return t.client.Send(ctx, req) })
	if err != nil {
		return "", err
	}
	return sanitizeID(resp.MessageID), nil
}

// invitationNotSent says what became of an invitation whose link reached
// nobody.
func invitationNotSent(err error, id string, withdrawn bool) error {
	perr := &protocol.Error{Code: protocol.CodeInternal, Message: "the invitation did not go out"}
	var said *protocol.Error
	if errors.As(err, &said) {
		c := *said
		perr = &c
	}
	if withdrawn {
		perr.Message += "; nobody has the link, and the invitation was withdrawn"
	} else {
		perr.Message += "; `brigade board withdraw " + id + "` ends the invitation"
	}
	return perr
}

// withdrawInvitation ends an invitation, and the file its link is in.
func (inv Invocation) withdrawInvitation(t *target, id string) error {
	req := &protocol.BoardWithdraw{InvitationID: strings.ToLower(id)}
	if req.Validate() != nil {
		return boardNotOne("invitation_id", "an invitation is named by its 8 characters, as `brigade board invite` printed them")
	}
	res, err := call(func(ctx context.Context) (*protocol.BoardWithdrawResult, error) {
		return t.client.BoardWithdraw(ctx, req)
	})
	if err != nil {
		return boardAppRefused(err)
	}
	_ = os.Remove(filepath.Join(t.stateDir, "app", "invitations", res.InvitationID+".txt"))
	res.TeamRef, res.Name = sanitizeID(res.TeamRef), protocol.SanitizeLabel(res.Name)
	if inv.JSON {
		return writeJSON(inv.Out, boardWithdrawResult{BoardWithdrawResult: *res, Note: BoardAppNote})
	}
	return writeLines(inv.Out, "withdrawn: the invitation of "+boardWord(res.Name)+"; its link opens nothing now")
}

// removePerson lets a person in no more. It ends no membership, so it says
// how each installation of theirs is ended, and which others may be theirs:
// one that waits for the owner's word is nobody's to the server, and whoever
// has it signs in with it as a new person.
func (inv Invocation) removePerson(t *target, word, team string) error {
	list, err := call(func(ctx context.Context) (*protocol.BoardPeopleResult, error) { return t.client.BoardPeople(ctx) })
	if err != nil {
		return boardAppRefused(err)
	}
	id, err := onePerson(list, word)
	if err != nil {
		return err
	}
	res, err := call(func(ctx context.Context) (*protocol.BoardRemoveResult, error) {
		return t.client.BoardRemove(ctx, &protocol.BoardRemove{PersonID: id})
	})
	if err != nil {
		return boardAppRefused(err)
	}
	res.TeamRef, res.Name = sanitizeID(res.TeamRef), protocol.SanitizeLabel(res.Name)
	for i := range res.Installations {
		in := &res.Installations[i]
		in.PrincipalRef, in.HumanLabel = sanitizeID(in.PrincipalRef), protocol.SanitizeLabel(in.HumanLabel)
	}
	cleanBoardPeople(nil, list.Waiting)
	var waiting []protocol.BoardRemains
	for _, l := range list.Waiting {
		if l.PrincipalRef != "" && l.PersonID == id {
			waiting = append(waiting, protocol.BoardRemains{PrincipalRef: l.PrincipalRef, HumanLabel: l.HumanLabel})
		}
	}
	if inv.JSON {
		return writeJSON(inv.Out, boardRemoveResult{BoardRemoveResult: *res, Waiting: waiting, Note: BoardAppNote})
	}
	if team != "" {
		team = " --team " + shellWord(oneLine(protocol.Sanitize(team)))
	}
	ends := func(in protocol.BoardRemains) string {
		return "  " + installationLine(in.HumanLabel, in.PrincipalRef) + "  brigade team revoke-member" + team + " --principal " + neutralizeCell(in.PrincipalRef)
	}
	who := boardWord(res.Name) + " (" + res.PersonID[:8] + ")"
	if p := personOf(list.People, id); p != nil && p.Named != nil {
		who = knownLine(list.People, id)
	}
	// revoke-member refuses in a session.
	each, end := "Each of these ends one installation", "End each that is"
	if t.inSession {
		each, end = each+" from your own terminal", end+", from your own terminal"
	}
	lines := []string{"removed: " + who + " is out of this team's board, in every browser, and the links they made that nobody opened let nobody in"}
	if !res.Changed {
		lines = []string{"removed already: " + who + " is out of this team's board"}
	}
	if len(res.Installations) > 0 {
		lines = append(lines, "they are in the team still. "+each+", and with --ban after it that one cannot join again:")
		for _, in := range res.Installations {
			lines = append(lines, ends(in))
		}
	}
	if len(waiting) > 0 {
		lines = append(lines, "by what `brigade board people` says of who waits, these may be theirs too, and whoever has one can sign in with it. "+end+":")
		for _, in := range waiting {
			lines = append(lines, ends(in))
		}
	}
	if len(res.Installations)+len(waiting) > 0 {
		lines = append(lines, "whoever has the join secret can join as a new installation: to keep them out, run `brigade team rotate-secret"+team+" --secret-file <path>` too")
	} else {
		lines = append(lines, "no installation in the team is known as theirs")
	}
	return writeLines(inv.Out, append(lines, "`brigade board invite"+team+" --person "+res.PersonID[:8]+"` lets them in again")...)
}

// appLines is what `people` prints of the app: who signs in with what, who
// was removed, and the invitations nobody has opened. A team without the
// app has none of it.
func appLines(list *protocol.BoardPeopleResult) []string {
	var signedIn, removed, invited []string
	by := func(i *protocol.BoardInviter) string {
		if i.PersonID == "" {
			return boardWord(i.Name)
		}
		return personLine(list.People, i.PersonID)
	}
	for i := range list.People {
		p := &list.People[i]
		who := personLine(list.People, p.PersonID)
		for _, a := range p.Accounts {
			line := "  " + who + "  " + boardWord(a.Provider) + ": " + boardWord(a.Name) + ", " + boardWord(a.Address) + ", since " + boardDay(&a.Since)
			if a.InvitedBy != nil {
				line += ", invited by " + by(a.InvitedBy)
			}
			signedIn = append(signedIn, line)
		}
		if p.Removed {
			removed = append(removed, "  "+who)
		}
	}
	for i := range list.Invitations {
		v := &list.Invitations[i]
		who := boardWord(v.Name)
		if v.PersonID != "" {
			who = personLine(list.People, v.PersonID)
		}
		invited = append(invited, "  "+v.InvitationID+"  "+who+", invited by "+by(&v.By)+", until "+boardDay(&v.EndsAt))
	}
	var out []string
	section := func(title string, lines []string) {
		if len(lines) > 0 {
			out = append(append(out, "", title), lines...)
		}
	}
	section("who signs in to the board's app, by what the provider said of them then:", signedIn)
	section("removed from the app; `brigade board invite --person <person>` lets one in again:", removed)
	section("invitations nobody has opened; `brigade board withdraw <invitation>` ends one:", invited)
	return out
}
