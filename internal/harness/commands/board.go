package commands

import (
	"context"
	"slices"
	"strings"
	"time"

	"github.com/appshapes/brigade/internal/harness/adapterclient"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// `brigade board` (work item 585, ADR 0059): who the people of the team's
// board are, for the team's owner. The server answers nobody else, and what
// it answers is its own record: which installation, one member on one
// machine, is which person.

// The verbs of `brigade board`.
const (
	boardPeople  = "people"
	boardConfirm = "confirm"
	boardJoin    = "join"
	boardPart    = "part"
	// Who opens the board in a browser (board_app.go).
	boardOpen     = "open"
	boardInvite   = "invite"
	boardWithdraw = "withdraw"
	boardRemove   = "remove"
)

var (
	boardVerbs    = []string{boardPeople, boardConfirm, boardJoin, boardPart, boardOpen, boardInvite, boardWithdraw, boardRemove}
	boardAppVerbs = boardVerbs[4:]
)

const (
	// BoardUsage is the whole `usage` message for words that are none.
	BoardUsage = "board takes one verb: people; confirm [<line>…] [--move-done]; join <person> <the person they are>; part <installation>; " +
		"open [--no-open]; invite <name> [--email <address> | --slack <name>]; invite --person <person>; withdraw <invitation>; remove <person>. " +
		"`brigade board people` prints the lines, the persons and the installations, and each is named by the first characters of its id, or by a name that is one's alone"
	// RefusalBoardInSession is the whole message of the `usage` refusal of
	// `board confirm` and `board join` inside a session: they decide who may
	// sign in as whom, which a session that reads teammates' text must not
	// be talked into (as `team transfer`; ADR 0059).
	RefusalBoardInSession = "run this in your own terminal: who a person of the team is, is not settled from a session. " +
		"`brigade whoami` prints the path of the program to run there"
	// BoardPeopleNote is the note of every --json result.
	BoardPeopleNote = "a label is unverified text chosen by the member; person_id and principal_ref are the stable identities"
	// boardNobody is what `people` prints for a team with no persons.
	boardNobody = "the team's board has no people yet: the team's Brigade server makes them when the board first reaches it"
	// boardMore is its line where the answer leaves lines out.
	boardMore = "there is more than is shown here: it comes when some of these are confirmed"
	// boardMoving is its line for a team whose owner has not said that the
	// move is done.
	boardMoving = "the team is still moving in: a label ties nobody until you run `brigade board confirm --move-done`"
	// boardLater says when a running session has its new id.
	boardLater = "a session that runs now goes on as it began; one that starts from now on writes with the new id"
)

// minBoardID is how many characters of an id name it.
const minBoardID = 4

// BoardOptions are the flags of `brigade board`.
type BoardOptions struct {
	// Team names the team, in a terminal.
	Team string
	// MoveDone is confirm's: everyone has moved in.
	MoveDone bool
	// NoOpen is open's: no browser is started.
	NoOpen bool
	// Person is invite's: somebody the board has already, in place of a new
	// person's name.
	Person string
	// Email and Slack are invite's: whom one of the team's gateways gives
	// the link to.
	Email, Slack string
}

// The --json results: the adapter's, with the note.
type (
	boardPeopleResult struct {
		protocol.BoardPeopleResult
		Note string `json:"note"`
	}
	boardConfirmResult struct {
		protocol.BoardConfirmResult
		Note string `json:"note"`
	}
	boardPersonResult struct {
		TeamRef      string `json:"team_ref"`
		PrincipalRef string `json:"principal_ref,omitzero"`
		PersonID     string `json:"person_id"`
		Note         string `json:"note"`
	}
)

// boardWordsFit says whether a verb has the words and the flags it takes.
func boardWordsFit(verb string, args []string, opts BoardOptions) bool {
	words, most := 1, 1
	switch verb {
	case boardPeople, boardOpen:
		words, most = 0, 0
	case boardConfirm:
		words, most = 0, len(args)
	case boardJoin:
		words, most = 2, 2
	case boardInvite:
		if opts.Person != "" {
			words, most = 0, 0
		}
	}
	return len(args) >= words && len(args) <= most &&
		(!opts.MoveDone || verb == boardConfirm) &&
		(!opts.NoOpen || verb == boardOpen) &&
		(opts.Person+opts.Email+opts.Slack == "" || verb == boardInvite) &&
		(opts.Email == "" || opts.Slack == "")
}

// Board implements `brigade board`. What says who somebody is, or lets
// somebody in as a person the board has, refuses to run inside a session,
// before anything is asked.
func Board(inv Invocation, opts BoardOptions) error {
	if len(inv.Args) == 0 || !slices.Contains(boardVerbs, inv.Args[0]) {
		return usage(BoardUsage)
	}
	verb, args := inv.Args[0], inv.Args[1:]
	switch {
	case !boardWordsFit(verb, args, opts):
		return usage(BoardUsage)
	case (verb == boardConfirm || verb == boardJoin) && inv.inSession():
		return inSessionRefusal(RefusalBoardInSession)
	case (verb == boardRemove || opts.Person != "") && inv.inSession():
		return inSessionRefusal(RefusalBoardPersonInSession)
	case opts.Email+opts.Slack != "" && !inv.inSession():
		return usage(RefusalBoardGateway)
	}
	t, err := inv.resolveSession(opts.Team)
	if err != nil {
		return err
	}
	// What a team's backend has is known once this machine has joined it.
	needs := protocol.CapabilityBoardPeople
	if slices.Contains(boardAppVerbs, verb) {
		needs = protocol.CapabilityBoardApp
	}
	if t.describe.Profile.State != protocol.ProfileStateJoined && !slices.Contains(t.describe.Capabilities, needs) {
		return &protocol.Error{Code: protocol.CodeConfig, Message: BoardNotJoined, Details: map[string]string{"reason": "not_joined"}}
	}
	if slices.Contains(boardAppVerbs, verb) {
		if !slices.Contains(t.describe.Capabilities, protocol.CapabilityBoardApp) {
			return &protocol.Error{Code: protocol.CodeConfig, Message: BoardAppOtherBackend, Details: map[string]string{"reason": protocol.ReasonServerLacksApp}}
		}
		return inv.boardApp(t, verb, args, opts)
	}
	if !slices.Contains(t.describe.Capabilities, protocol.CapabilityBoardPeople) {
		return &protocol.Error{
			Code:    protocol.CodeConfig,
			Message: "the people of a board are kept by a Brigade server, and this team is on another backend: its board shows the labels",
			Details: map[string]string{"reason": protocol.ReasonServerLacksPeople},
		}
	}
	list, err := call(func(ctx context.Context) (*protocol.BoardPeopleResult, error) { return t.client.BoardPeople(ctx) })
	if err != nil {
		return adminRefused(err)
	}
	list.TeamRef = sanitizeID(list.TeamRef)
	cleanBoardPeople(list.People, list.Waiting)
	cleanInvitations(list.Invitations)
	switch verb {
	case boardConfirm:
		return inv.confirmPeople(t.client, list, args, opts.MoveDone)
	case boardJoin:
		return inv.joinPeople(t.client, list, args[0], args[1])
	case boardPart:
		return inv.partInstallation(t.client, list, args[0])
	}
	if inv.JSON {
		return writeJSON(inv.Out, boardPeopleResult{BoardPeopleResult: *list, Note: BoardPeopleNote})
	}
	return writeLines(inv.Out, inv.peopleLines(list)...)
}

// cleanBoardPeople cleans every text of a member's in an answer.
func cleanBoardPeople(people []protocol.BoardPerson, lines []protocol.BoardLine) {
	for i := range people {
		p := &people[i]
		p.Name = protocol.SanitizeLabel(p.Name)
		for j := range p.Labels {
			p.Labels[j] = protocol.SanitizeLabel(p.Labels[j])
		}
		for j := range p.Installations {
			in := &p.Installations[j]
			in.PrincipalRef, in.HumanLabel = sanitizeID(in.PrincipalRef), protocol.SanitizeLabel(in.HumanLabel)
		}
		for j := range p.Accounts {
			a := &p.Accounts[j]
			a.Provider, a.Name, a.Address = protocol.SanitizeLabel(a.Provider), protocol.SanitizeLabel(a.Name), protocol.SanitizeLabel(a.Address)
			if a.InvitedBy != nil {
				a.InvitedBy.PersonID, a.InvitedBy.Name = sanitizeID(a.InvitedBy.PersonID), protocol.SanitizeLabel(a.InvitedBy.Name)
			}
		}
	}
	for i := range lines {
		l := &lines[i]
		l.PrincipalRef, l.HumanLabel = sanitizeID(l.PrincipalRef), protocol.SanitizeLabel(l.HumanLabel)
	}
}

func cleanInvitations(invitations []protocol.BoardInvitation) {
	for i := range invitations {
		v := &invitations[i]
		v.Name, v.By.Name = protocol.SanitizeLabel(v.Name), protocol.SanitizeLabel(v.By.Name)
		v.PersonID, v.By.PersonID = sanitizeID(v.PersonID), sanitizeID(v.By.PersonID)
	}
}

// boardWord is a member's label or a person's name as this command prints
// it: in quotes when it has a character that the lines here are made of, so
// that no label reads as an installation, a person or a line of the list.
func boardWord(label string) string {
	word := neutralizeCell(labelLine(label))
	if strings.ContainsAny(word, "[](),;\"'`") {
		return `"` + strings.ReplaceAll(word, `"`, "'") + `"`
	}
	return word
}

// personLine is a person on one line: the name and the start of the id.
func personLine(people []protocol.BoardPerson, id string) string {
	name := "?"
	if p := personOf(people, id); p != nil {
		name = boardWord(p.Name)
	}
	return name + " (" + neutralizeCell(id[:min(8, len(id))]) + ")"
}

func personOf(people []protocol.BoardPerson, id string) *protocol.BoardPerson {
	i := slices.IndexFunc(people, func(p protocol.BoardPerson) bool { return p.PersonID == id })
	if i < 0 {
		return nil
	}
	return &people[i]
}

// alsoCalled is the labels of a person that are not among the words.
func alsoCalled(p *protocol.BoardPerson, words ...string) []string {
	var also []string
	for _, label := range append([]string{p.Name}, p.Labels...) {
		if !slices.ContainsFunc(words, func(w string) bool { return workitem.SameMember(w, label) }) {
			also = append(also, boardWord(label))
			words = append(words, label)
		}
	}
	return also
}

// installationLine is an installation on one line, as `team members` has
// it: the label and the start of the reference.
func installationLine(label, principalRef string) string {
	ref := "[" + neutralizeCell(shortPrincipal(principalRef)) + "]"
	if labelLine(label) == "" {
		return ref
	}
	return boardWord(label) + " " + ref
}

func boardDay(at *time.Time) string {
	if at == nil {
		return "?"
	}
	return at.UTC().Format("2006-01-02 15:04 UTC")
}

// boardLine says one line of the list in words: the claim it makes. A
// person's name is the board's word, which a member's file can change, so a
// person who goes by another label than the line's is said to.
func boardLine(people []protocol.BoardPerson, l *protocol.BoardLine) string {
	who := personLine(people, l.PersonID)
	if p := personOf(people, l.PersonID); p != nil {
		if also := alsoCalled(p, l.HumanLabel, p.Name); len(also) > 0 {
			who += ", who also goes by " + strings.Join(also, ", ")
		}
	}
	if l.PrincipalRef != "" {
		return installationLine(l.HumanLabel, l.PrincipalRef) + ", joined " + boardDay(l.JoinedAt) + ", is " + who
	}
	if l.Into != "" {
		return personLine(people, l.PersonID) + " is " + personLine(people, l.Into) + ", by their label, by a sign-in or by the board that moved in; it cannot be undone"
	}
	return "what " + boardWord(l.HumanLabel) + " did on the board before " + boardDay(l.Before) + " was " + who
}

// peopleLines is the human form of `people`.
func (inv Invocation) peopleLines(list *protocol.BoardPeopleResult) []string {
	if len(list.People) == 0 {
		return []string{boardNobody}
	}
	rows := [][]string{{"PERSON", "NAME", "ALSO", "INSTALLATIONS"}}
	for i := range list.People {
		p := &list.People[i]
		var installations []string
		for _, in := range p.Installations {
			line := installationLine(in.HumanLabel, in.PrincipalRef)
			switch {
			case !in.Active:
				line += " left"
			case !in.Confirmed:
				line += " by its label"
			}
			installations = append(installations, line)
		}
		rows = append(rows, []string{p.PersonID[:8], boardWord(p.Name), dashed(alsoCalled(p, p.Name)), dashed(installations)})
	}
	var out []string
	for _, row := range padTable(rows) {
		out = append(out, tableRow(row))
	}
	return append(append(out, appLines(list)...), inv.waitingLines(list)...)
}

func dashed(words []string) string {
	if len(words) == 0 {
		return "-"
	}
	return strings.Join(words, ", ")
}

// waitingLines is what waits for the owner, those that a confirmation of
// the whole list leaves out last.
func (inv Invocation) waitingLines(list *protocol.BoardPeopleResult) []string {
	people, waiting := list.People, list.Waiting
	var whole, apart []string
	for i := range waiting {
		l := &waiting[i]
		line := "  " + columns(l.Line, boardLine(people, l))
		if l.Apart {
			apart = append(apart, line)
		} else {
			whole = append(whole, line)
		}
	}
	out := []string{""}
	where := ""
	if inv.inSession() {
		where = ", in your own terminal"
	}
	if len(whole) > 0 {
		out = append(out, "waiting for your word: `brigade board confirm` confirms all of these, or the ones you name"+where)
		out = append(out, whole...)
	}
	if len(apart) > 0 {
		out = append(out, "these could be someone else: each is confirmed by itself, `brigade board confirm <line>`"+where+
			"; `brigade board part <installation>` makes an installation a person of its own")
		out = append(out, apart...)
	}
	if len(waiting) == 0 {
		out = append(out, "nothing waits for your word")
	}
	if list.More {
		out = append(out, boardMore)
	}
	if !list.MoveDone {
		out = append(out, boardMoving)
	}
	return out
}

// confirmPeople confirms the lines named, or with none every line that does
// not stand apart.
func (inv Invocation) confirmPeople(c *adapterclient.Client, list *protocol.BoardPeopleResult, args []string, moveDone bool) error {
	req := &protocol.BoardConfirm{All: len(args) == 0, MoveDone: moveDone}
	for _, arg := range args {
		var found []string
		for _, l := range list.Waiting {
			if named(l.Line, arg) {
				found = append(found, l.Line)
			}
		}
		if len(found) != 1 {
			return boardNotOne("lines", "a line named is not one of those that `brigade board people` prints as waiting; nothing was confirmed")
		}
		if !slices.Contains(req.Lines, found[0]) {
			req.Lines = append(req.Lines, found[0])
		}
	}
	res, err := call(func(ctx context.Context) (*protocol.BoardConfirmResult, error) { return c.BoardConfirm(ctx, req) })
	if err != nil {
		return adminRefused(err)
	}
	res.TeamRef = sanitizeID(res.TeamRef)
	cleanBoardPeople(res.People, res.Waiting)
	cleanInvitations(res.Invitations)
	cleanBoardPeople(nil, res.Confirmed)
	if inv.JSON {
		return writeJSON(inv.Out, boardConfirmResult{BoardConfirmResult: *res, Note: BoardPeopleNote})
	}
	out := []string{"confirmed: nothing; no line waits that you can confirm with the whole list"}
	if n := len(res.Confirmed); n > 0 {
		out = []string{"confirmed " + itoa(n) + ":"}
		// Whoever is another person by now is in the list that was read before, and no more in the answer.
		people := slices.Concat(list.People, res.People)
		for i := range res.Confirmed {
			out = append(out, "  "+columns(res.Confirmed[i].Line, boardLine(people, &res.Confirmed[i])))
		}
		out = append(out, boardLater)
	}
	if moveDone {
		out = append(out, "the move is done: a new member whose label nobody has or had is a person at once")
	}
	return writeLines(inv.Out, append(out, inv.waitingLines(&protocol.BoardPeopleResult{People: res.People, Waiting: res.Waiting, More: res.More, MoveDone: res.MoveDone})...)...)
}

// joinPeople says that one person is another.
func (inv Invocation) joinPeople(c *adapterclient.Client, list *protocol.BoardPeopleResult, person, into string) error {
	from, err := onePerson(list, person)
	if err != nil {
		return err
	}
	to, err := onePerson(list, into)
	if err != nil {
		return err
	}
	if from == to {
		return boardNotOne("person_id", "both names are the same person; nothing was joined")
	}
	res, err := call(func(ctx context.Context) (*protocol.BoardJoinResult, error) {
		return c.BoardJoin(ctx, &protocol.BoardJoin{Into: to, PersonID: from})
	})
	if err != nil {
		return adminRefused(err)
	}
	if inv.JSON {
		return writeJSON(inv.Out, boardPersonResult{TeamRef: sanitizeID(res.TeamRef), PersonID: res.PersonID, Note: BoardPeopleNote})
	}
	return writeLines(inv.Out,
		"joined: "+personLine(list.People, from)+" is "+personLine(list.People, to)+", with all they did and every installation of theirs; this cannot be undone",
		boardLater)
}

// partInstallation makes an installation a person of its own.
func (inv Invocation) partInstallation(c *adapterclient.Client, list *protocol.BoardPeopleResult, name string) error {
	labels := map[string]string{}
	for _, p := range list.People {
		for _, in := range p.Installations {
			labels[in.PrincipalRef] = in.HumanLabel
		}
	}
	for _, l := range list.Waiting {
		if l.PrincipalRef != "" {
			labels[l.PrincipalRef] = l.HumanLabel
		}
	}
	var byID, byLabel []string
	for ref, label := range labels {
		if named(ref, name) {
			byID = append(byID, ref)
		}
		if workitem.SameMember(labelLine(label), labelLine(name)) {
			byLabel = append(byLabel, ref)
		}
	}
	found := oneNamed(name, byID, byLabel)
	if found == "" {
		return boardNotOne("principal_ref", "that names no one installation of the team; `brigade board people` prints each with the first characters of its reference in brackets")
	}
	res, err := call(func(ctx context.Context) (*protocol.BoardPartResult, error) {
		return c.BoardPart(ctx, &protocol.BoardPart{PrincipalRef: found})
	})
	if err != nil {
		return adminRefused(err)
	}
	if inv.JSON {
		return writeJSON(inv.Out, boardPersonResult{
			TeamRef: sanitizeID(res.TeamRef), PrincipalRef: sanitizeID(res.PrincipalRef), PersonID: res.PersonID, Note: BoardPeopleNote,
		})
	}
	return writeLines(inv.Out,
		"parted: "+installationLine(labels[found], found)+" is a person of its own now ("+res.PersonID[:8]+"), with none of what was done before",
		boardLater)
}

// named reports whether a word is an id, or enough of its beginning.
func named(id, word string) bool {
	id, word = strings.ToLower(id), strings.ToLower(word)
	return id == word || len(word) >= minBoardID && strings.HasPrefix(id, word)
}

// oneNamed is the one a word names: the whole of an id, else the only one
// that it is the beginning of the id of, or the name of. A word that is the
// beginning of one id and somebody else's name is nobody's: a member picks
// their label.
func oneNamed(word string, byID, byName []string) string {
	if slices.Contains(byID, strings.ToLower(word)) {
		return strings.ToLower(word)
	}
	all := slices.Compact(slices.Sorted(slices.Values(slices.Concat(byID, byName))))
	if len(all) != 1 {
		return ""
	}
	return all[0]
}

// onePerson is the person a word names: the beginning of the id, or a name
// or label that is one person's alone.
func onePerson(list *protocol.BoardPeopleResult, word string) (string, error) {
	var byID, byName []string
	label := labelLine(word)
	for _, p := range list.People {
		if named(p.PersonID, word) {
			byID = append(byID, p.PersonID)
		}
		same := func(l string) bool { return workitem.SameMember(labelLine(l), label) }
		if same(p.Name) || slices.ContainsFunc(p.Labels, same) {
			byName = append(byName, p.PersonID)
		}
	}
	if found := oneNamed(word, byID, byName); found != "" {
		return found, nil
	}
	return "", boardNotOne("person_id", "that names no one person of the team; `brigade board people` prints each with the first characters of its id")
}

// boardNotOne is the refusal of a word that names nobody, or more than one.
func boardNotOne(field, message string) *protocol.Error {
	return &protocol.Error{
		Code: protocol.CodeInvalidInput, Message: message,
		Details: map[string]string{"field": field, "reason": "invalid_value"},
	}
}
