package commands

import (
	"cmp"
	"slices"
	"strconv"
	"strings"
	"time"

	"github.com/appshapes/brigade/internal/harness/doing"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// The decisions on the board, as `brigade decision` writes and prints them
// (work item 610, ADR 0071): record, list, show, answer, withdraw and
// take-back. An ask of a person, `--to` and `--close`, is in decision.go.

const (
	decisionRecord   = "record"
	decisionList     = "list"
	decisionShow     = "show"
	decisionAnswer   = "answer"
	decisionWithdraw = "withdraw"
	decisionTakeBack = "take-back"

	// decisionsShown is how many rows a list prints.
	decisionsShown = 50
	// decisionCell is how much of a text one line has.
	decisionCell = 100
	// givenByMe is the member of this session.
	givenByMe = "me"
)

// DecisionBoardUsage is how the verbs are called.
const DecisionBoardUsage = "brigade decision record <place> --given-by <member> | --by-this-session [--given <day>] [--replaces '<place> <version>'] " +
	"(writes down a decision that was made, in the words of whoever made it: writing it decides nothing. On stdin, each at the beginning of a line: `question: …`, `chosen: <option> | <why>`, `turned down: <option> | <why>`, `answer: …`, `link: …`, `next: <member> | <for what>`, `next: <number>` or `next: nothing`) | " +
	"list [<place>] [--open] [--since <day>] [--by <member>] | show <place> <version> | " +
	"answer <place> <version> --given-by <member> | --by-this-session [--given <day>] [--over <versions>] (the same lines without the question: a question that was asked of a person is answered with what they said, when they said it) | " +
	"withdraw <place> <version> (why, on stdin) | take-back <place> <version> (for one that was written down in error); " +
	"a place is a work item's number, a project, or a project and the label of a requirement"

// DecisionBoardNote is the note of a --json result.
const DecisionBoardNote = "read from and written to the team's board, which is on every teammate's machine; who gave a decision and who wrote it down are as the files say, and the board vouches for neither"

// The details.reason values of the refusals.
const (
	ReasonWhoseNeeded       = "whose_needed"
	ReasonAskedOfAPerson    = "asked_of_a_person"
	ReasonNoSuchDecision    = "no_such_decision"
	ReasonNotAQuestion      = "not_a_question"
	ReasonAnsweredAlready   = "answered_already"
	ReasonAskedAlready      = "asked_already"
	ReasonDecisionGone      = "decision_gone"
	ReasonQuestionWithdrawn = "is_a_question"
)

// decisionAsk is one call once its words are read.
type decisionAsk struct {
	verb  string
	place []string
	// version is the decision that the call names; over, given and whose are
	// its flags.
	version  string
	over     []string
	given    string
	givenBy  string
	bySelf   bool
	replaces []string
	open     bool
	since    string
	by       string
	form     *decisionForm
	why      string
	// of is whom the question was put to by the name alone. The same word is
	// them again when the answer is theirs.
	of string
}

// decisionShown is a decision and where it stands.
type decisionShown struct {
	workitem.DecisionRef `json:",inline"`
	// Place is how people name what it stands on.
	Place              string `json:"place"`
	*workitem.Decision `json:"decision"`
	Written            workitem.Said `json:"written"`
}

// decisionsResult is the --json result.
type decisionsResult struct {
	SelfSessionID string `json:"self_session_id"`
	Verb          string `json:"verb"`
	Place         string `json:"place,omitzero"`
	// Version is the one that this call wrote.
	Version   string          `json:"version,omitzero"`
	Changed   bool            `json:"changed"`
	Decisions []decisionShown `json:"decisions"`
	More      int             `json:"more,omitzero"`
	WaitsOn   []workItemWait  `json:"waits_on,omitzero"`
	// Told is each person that it waits on now and did not before, and how
	// they were told; given is what they are told of.
	Told  []workItemTold `json:"told,omitzero"`
	given []given
	// NextAsked is true where nobody said what is waited on now.
	NextAsked  bool                  `json:"next_asked,omitzero"`
	Renumbered []workitem.Renumbered `json:"renumbered,omitzero"`
	Note       string                `json:"note"`
}

// decisionSpot is what a decision stands on.
type decisionSpot struct {
	in string
	// name is how people name it, title its own words and args the words that
	// a command takes for it.
	name, title, args string
	item              *workitem.Item
	comments          []workitem.Comment
}

func decisionRefused(field, reason, why string) *protocol.Error {
	return &protocol.Error{Code: protocol.CodeInvalidInput, Message: why, Details: map[string]string{"field": field, "reason": reason}}
}

// boardDecision is `brigade decision` with a verb.
func (inv Invocation) boardDecision(opts DecisionOptions) error {
	ask, err := inv.decisionAsk(opts)
	if err != nil {
		return err
	}
	m, who, err := inv.boardSession("decision")
	if err != nil {
		return err
	}
	server, err := inv.boardServerOf(m)
	if err != nil {
		return err
	}
	c, err := inv.boardCall(m, who, server)
	if err != nil {
		return err
	}
	res := &decisionsResult{SelfSessionID: m.BrigadeSessionID, Verb: ask.verb, Decisions: []decisionShown{}, Renumbered: c.res.Renumbered, Note: inv.boardNote(m, DecisionBoardNote)}
	lines, err := c.decisionVerb(ask, res)
	if err == nil && res.Changed {
		// Before the server has it: the watcher looks meanwhile.
		lines = append(lines, inv.askTold(m, res.Version)...)
	}
	server.send()
	if err != nil {
		return server.missing(err)
	}
	told, said := inv.tellGiven(res.given, c.board, who, inv.boardReach(m))
	res.Told, lines = told, append(lines, said...)
	if inv.JSON {
		return writeJSON(inv.Out, res)
	}
	return writeLines(inv.Out, slices.Concat(inv.boardUnsharedLines(m), workItemRenumberedLines(res.Renumbered), c.notes, lines)...)
}

// decisionAsk reads the words, the flags and stdin.
func (inv Invocation) decisionAsk(opts DecisionOptions) (*decisionAsk, error) {
	ask := &decisionAsk{verb: inv.Args[0]}
	args := inv.Args[1:]
	takes := map[string][]string{
		decisionRecord:   {"given-by", "by-this-session", "given", "replaces"},
		decisionList:     {"open", "since", "by"},
		decisionShow:     {},
		decisionAnswer:   {"given-by", "by-this-session", "given", "over"},
		decisionWithdraw: {},
		decisionTakeBack: {},
	}
	flags, known := takes[ask.verb]
	if !known {
		return nil, usage("decision has no " + strconv.Quote(workItemText(ask.verb)) + "; " + DecisionUsage + "; " + DecisionBoardUsage)
	}
	for _, f := range opts.given() {
		if f.on && !slices.Contains(flags, f.name) {
			return nil, usage("decision " + ask.verb + " takes no --" + f.name + "; " + DecisionBoardUsage)
		}
	}
	least, most := 1, 2
	switch ask.verb {
	case decisionRecord:
	case decisionList:
		least = 0
	default:
		least, most = 2, 3
	}
	if len(args) < least || len(args) > most {
		return nil, usage("decision " + ask.verb + " does not take these words; " + DecisionBoardUsage)
	}
	ask.place = args
	if least == 2 {
		ask.place, ask.version = args[:len(args)-1], args[len(args)-1]
		if !workitem.ValidVersion(ask.version) {
			return nil, decisionRefused("version", ReasonVersion, "the last word names the decision by its eight characters, as decision list prints them")
		}
	}
	var err error
	ask.open = opts.Open
	if ask.verb == decisionList {
		ask.by = opts.By
		if ask.since = opts.Since; ask.since != "" && !workitem.ValidDay(ask.since) {
			return nil, markRefused("since", ReasonDayForm, "--since takes a day, as 2026-12-24")
		}
		return ask, nil
	}
	if ask.verb == decisionRecord || ask.verb == decisionAnswer {
		if err := inv.whose(ask, opts); err != nil {
			return nil, err
		}
		if opts.Over != "" {
			if !workItemVersionsPattern.MatchString(opts.Over) {
				return nil, decisionRefused("over", ReasonVersion, "--over takes the versions of the answers that are there, with commas between them")
			}
			ask.over = strings.Split(opts.Over, ",")
		}
		ask.replaces = opts.Replaces
		raw, err := inv.readBoardStdin("decision", "decision", workitem.MaxDecisionChars, decisionReadLimit)
		if err != nil {
			return nil, err
		}
		if ask.form, err = readDecisionForm(raw, inv.secret(), ask.verb == decisionRecord); err != nil {
			return nil, err
		}
		if ask.verb == decisionRecord && ask.form.question == "" {
			return nil, decisionRefused("question", doing.ReasonEmpty, "a decision says what was decided: begin a line with `question:`; nothing was written")
		}
		if !ask.form.answers() {
			return nil, decisionRefused("answer", ReasonAnswerNeeded, "it says what was decided with a line `chosen:`, a line `answer:`, or both; nothing was written")
		}
	}
	if ask.verb == decisionWithdraw {
		raw, rerr := inv.readBoardStdin("why", "why", workitem.MaxOptionChars, decisionReadLimit)
		if rerr != nil {
			return nil, rerr
		}
		why, reason := workitem.CleanBlock(raw, workitem.MaxOptionChars, inv.secret())
		if reason != "" {
			return nil, textError("why", reason, workitem.MaxOptionChars)
		}
		ask.why = why
	}
	return ask, err
}

// whose reads whose word it is. Neither is taken for granted.
func (inv Invocation) whose(ask *decisionAsk, opts DecisionOptions) error {
	if (opts.GivenBy != "") == opts.BySession {
		return decisionRefused("given_by", ReasonWhoseNeeded, "say whose word it is: --given-by <member> for the person who said it (me is your own user), or --by-this-session for what this session decided by itself, which then reads that no person said it; nothing was written")
	}
	if ask.bySelf = opts.BySession; !ask.bySelf {
		label, reason := workitem.CleanLine(opts.GivenBy, protocol.MaxHumanLabelChars, inv.secret())
		if reason != "" {
			return workItemWordError("given_by", reason, protocol.MaxHumanLabelChars)
		}
		ask.givenBy = protocol.SanitizeLabel(label)
	}
	if ask.given = opts.Given; ask.given == "" {
		return nil
	}
	if !workitem.ValidDay(ask.given) {
		return markRefused("given", ReasonDayForm, "--given takes the day it was decided, as 2026-12-24")
	}
	if !workitem.HasCome(ask.given, inv.Deps.now()) {
		return markRefused("given", ReasonDayAhead, "that day has not come")
	}
	return nil
}

// oneNamed is giver for a word that is to be written: it never means one of
// several people whom another tool shows by it.
func (c *boardCall) oneNamed(label, field string) (workitem.Member, error) {
	if !strings.EqualFold(label, givenByMe) {
		if err := oneOfAlike(c.board, label, field); err != nil {
			return workitem.Member{}, err
		}
	}
	return c.giver(label)
}

// giver is who that is on the board.
func (c *boardCall) giver(label string) (workitem.Member, error) {
	ask := &workItemAsk{to: label}
	if strings.EqualFold(label, givenByMe) {
		if c.who.Member == "" {
			return workitem.Member{}, &protocol.Error{Code: protocol.CodeConfig, Message: WorkItemNoLabel, Details: map[string]string{"reason": ReasonLabelNeeded}}
		}
		ask.to, ask.toID, ask.mine = c.who.Member, c.who.ID, true
	}
	return workItemMember(ask, c.board), nil
}

// spot is what the words name.
func (c *boardCall) spot(words []string) (*decisionSpot, error) {
	if len(words) == 1 {
		words = []string{strings.TrimSpace(words[0])}
		ref, err := workItemNamed(words[0])
		var it *workitem.Item
		if err == nil {
			it, err = workItemOf(c.board, ref)
			// A project can be called like a key, and a board without Jira has no keys.
			if err != nil && (ref.key == "" || hasKeys(c.board) && len(c.board.ProjectsNamed(workitem.Line(words[0]))) == 0) {
				return nil, err
			}
		}
		if it != nil {
			held, more := workItemCalled(c.board, ref, it, c.res.Renumbered)
			c.notes = append(c.notes, workItemFormerlyLines(held, more)...)
			return c.spotAt(workitem.ItemsDir + "/" + it.ID), nil
		}
		// A requirement in one word, as 'Lantern R17', unless a project is
		// called that.
		if i := strings.LastIndexByte(words[0], ' '); i > 0 && len(c.board.ProjectsNamed(workitem.Line(words[0]))) == 0 {
			words = []string{strings.TrimSpace(words[0][:i]), words[0][i+1:]}
		}
	}
	p, err := c.named(words[0])
	if err != nil {
		return nil, err
	}
	if len(words) == 1 {
		return c.spotAt(workitem.ProjectsDir + "/" + p.ID), nil
	}
	r, err := c.labelled(p, words[1])
	if err != nil {
		return nil, err
	}
	return c.spotAt(workitem.RequirementsDir + "/" + r.ID), nil
}

// spotAt is the same by what a file says of it.
func (c *boardCall) spotAt(in string) *decisionSpot {
	dir, id, _ := strings.Cut(in, "/")
	switch dir {
	case workitem.ItemsDir:
		if it := c.board.ByID(id); it != nil {
			return &decisionSpot{in: in, name: itoa(it.Number), title: it.Title, args: itoa(it.Number), item: it, comments: it.Comments}
		}
	case workitem.RequirementsDir:
		if r := c.board.Requirement(id); r != nil {
			return &decisionSpot{in: in, name: c.cite(r), title: r.Title.Text, args: c.argued(r), comments: r.Comments}
		}
	case workitem.ProjectsDir:
		if p := c.board.Project(id); p != nil {
			return &decisionSpot{in: in, name: workItemText(p.Name), args: c.word(p), comments: p.Comments}
		}
	}
	return &decisionSpot{in: in, name: "something that this machine does not have"}
}

// refName is how a decision is named beside one that stands at in.
func (c *boardCall) refName(ref workitem.DecisionRef, in string) string {
	if ref.In == in {
		return ref.Version
	}
	return c.spotAt(ref.In).name + " " + ref.Version
}

func (c *boardCall) refNames(refs []workitem.DecisionRef, in string) string {
	var out []string
	for _, r := range refs {
		out = append(out, c.refName(r, in))
	}
	return strings.Join(out, " and ")
}

// notConfirmed is said of a member whom a line names and the team's owner has
// not said who they are (work item 692): the label they typed can read as a
// colleague's.
const notConfirmed = "name not confirmed"

// whom is a member where a line says whose word something is: for a person
// who was given a name, the label they go by stands beside it.
func whom(board *workitem.Board, name, id string, theirs *workitem.Theirs) string {
	return marked(whose(board, name, id), board.NotConfirmed(name, id, theirs))
}

func whose(board *workitem.Board, name, id string) string {
	shown, label := labelLine(name), labelLine(board.LabelNow(name, id))
	if shown == "" || workitem.SameMember(shown, label) {
		return shown
	}
	return shown + " (" + label + ")"
}

// nameOn is a member in passing, by the name alone.
func nameOn(board *workitem.Board, name, id string, theirs *workitem.Theirs) string {
	return marked(labelLine(name), board.NotConfirmed(name, id, theirs))
}

func marked(shown string, is bool) string {
	if shown == "" || !is {
		return shown
	}
	return shown + " (" + notConfirmed + ")"
}

func (c *boardCall) whom(name, id string) string { return whom(c.board, name, id, nil) }

// writer is who wrote something down, where the line says whose word it is.
func (c *boardCall) writer(s workitem.Said) string {
	member, session := whom(c.board, s.By, s.ByID, s.Theirs), nameLine(s.Session)
	switch {
	case member != "" && session != "":
		return "session " + session + " of " + member
	case session != "":
		return "session " + session
	case member != "":
		return member
	}
	return "nobody the file names"
}

// decisionWhose is whose word it is, and who wrote it.
func (c *boardCall) decisionWhose(d *workitem.Decision) string {
	if d.BySession {
		return "decided by " + c.writer(d.Said()) + decisionDay(d) + "; no person said it"
	}
	return "decided by " + c.whom(d.GivenBy, d.GivenByID) + decisionDay(d) + ", written by " + c.writer(d.Said())
}

// decisionBy is whose word it is where the line says already who wrote it.
func (c *boardCall) decisionBy(d *workitem.Decision) string {
	if d.BySession {
		return "decided by who wrote it" + decisionDay(d) + "; no person said it"
	}
	return "decided by " + c.whom(d.GivenBy, d.GivenByID) + decisionDay(d)
}

// decisionDay is the day it was decided, where that is not the day it was
// written.
func decisionDay(d *workitem.Decision) string {
	if d.Given == "" {
		return ""
	}
	return " on " + d.Given
}

func cutLine(s string) string {
	first, _, _ := strings.Cut(strings.TrimSpace(s), "\n")
	return protocol.TruncateRunes(workItemText(first), decisionCell)
}

// decisionSays is what was decided, in one line.
func decisionSays(d *workitem.Decision) string {
	var chosen []string
	for _, o := range d.Chosen() {
		chosen = append(chosen, workItemText(o.Text))
	}
	if len(chosen) > 0 {
		return protocol.TruncateRunes(strings.Join(chosen, "; "), decisionCell)
	}
	return cutLine(d.Answer)
}

// decisionReads is what it reads as.
func (c *boardCall) decisionReads(d *workitem.Decision) string {
	in := d.Ref().In
	switch d.Reads {
	case workitem.ReadsOpen:
		words := "open"
		if it := c.spotAt(in).item; it != nil && it.Ended() {
			words += ", and the work has ended"
		}
		return words
	case workitem.ReadsAnswered:
		return "answered by " + c.refNames(d.Settled, in)
	case workitem.ReadsApart:
		if d.Kind == workitem.DecisionQuestion {
			return "answered apart, and not alike, by " + c.refNames(d.Settled, in)
		}
		return "decided apart from " + c.refNames(d.Apart, in)
	case workitem.ReadsWithdrawn:
		return "withdrawn by " + c.refNames(d.Settled, in)
	case workitem.ReadsEnded:
		return "ended with nobody's answer by " + c.refNames(d.Settled, in)
	case workitem.ReadsSettled:
		return "another took its place"
	case workitem.ReadsReplaced:
		return "replaced by " + c.refNames(d.ReplacedBy, in)
	case workitem.ReadsTakenBack:
		return "taken back"
	}
	return ""
}

// decisionHead is one of them in one line; whose says whose word it is.
func (c *boardCall) decisionHead(d *workitem.Decision, whose func(*workitem.Decision) string) string {
	in := d.Ref().In
	to := c.refName(workitem.DecisionRef{In: in, Version: d.To}, in)
	reads := c.decisionReads(d)
	if reads != "" {
		reads = " (" + reads + ")"
	}
	switch d.Kind {
	case workitem.DecisionQuestion:
		line := "question " + d.Version
		if d.Of != "" {
			line += ", asked of " + c.whom(d.Of, d.OfID)
		}
		if d.By != "" {
			line += ", wanted by " + d.By
		}
		return line + reads
	case workitem.DecisionAnswer:
		return "answer " + d.Version + " to " + to + ", " + whose(d) + reads
	case workitem.DecisionWithdrawn:
		return d.Version + " withdraws " + to + reads
	case workitem.DecisionEnded:
		how := " ends " + to + ", which nobody answered: what was to be done then was done"
		if d.How == workitem.EndedNotNeeded {
			how = " ends " + to + ", which is needed no longer"
		}
		return d.Version + how + reads
	case workitem.DecisionTakenBack:
		return d.Version + " takes back " + to
	}
	return "decision " + d.Version + ", " + whose(d) + reads
}

// decisionLines is all that one says: a text of one line after the word it
// belongs to, and a longer one under it and further in, so that no line of a
// text can stand for a word.
func (c *boardCall) decisionLines(d *workitem.Decision) []string {
	var out []string
	text := func(word, text string) {
		if text == "" {
			return
		}
		block := workItemBlock(text)
		if len(block) == 1 {
			out = append(out, "    "+word+": "+strings.TrimSpace(block[0]))
			return
		}
		out = append(out, "    "+word+":")
		for _, l := range block {
			out = append(out, strings.TrimRight("    "+l, " "))
		}
	}
	text("question", d.Question)
	question := d.Kind == workitem.DecisionQuestion
	for _, o := range d.Options {
		word := "turned down"
		switch {
		case o.Chosen:
			word = "chosen"
		case question:
			word = "option"
		}
		if o.Recommended {
			word += ", recommended"
		}
		text(word, o.Text)
		text("  why", o.Why)
	}
	text("answer", d.Answer)
	text("why", d.Why)
	for _, l := range d.Links {
		out = append(out, "    link: "+workItemText(l))
	}
	if len(d.Replaces) > 0 {
		out = append(out, "    in place of: "+c.refNames(d.Replaces, d.Ref().In))
	}
	if d.Next != nil {
		words := formNothing
		if len(*d.Next) > 0 {
			var names []string
			for _, w := range *d.Next {
				name := workItemWaitName(c.board, w)
				if w.For != "" {
					name += " for: " + workItemText(w.For)
				}
				names = append(names, name)
			}
			words = strings.Join(names, "; ")
		}
		out = append(out, "    next: "+words)
	}
	return out
}

// commentLines is comments as a page prints them, the decisions among them.
func commentLines(board *workitem.Board, comments []workitem.Comment) []string {
	c := &boardCall{board: board, res: &projectResult{}}
	var out []string
	for _, one := range comments {
		by := labelLine(one.By)
		if one.Decision != nil {
			by = whose(board, one.By, one.ByID)
		}
		head := "  " + one.At.UTC().Format(workItemStamp) + byLine(by, board.NotConfirmed(one.By, one.ByID, one.Theirs), one.Session)
		if one.IsNote() {
			head += ", for " + nameOn(board, cmp.Or(one.For, one.ForID), one.ForID, nil)
			if one.Answered {
				head += ", who has answered"
			}
		}
		if changed := changedElsewhere(&one); changed != "" {
			head += ", " + changed
			if one.Theirs.Deleted {
				out = append(out, head)
				continue
			}
		}
		head += ":"
		if d := one.Decision; d != nil {
			out = append(append(out, head+" "+c.decisionHead(d, c.decisionBy)), c.decisionLines(d)...)
			if one.Text == "" {
				continue
			}
			head = "    comment:"
		}
		out = append(append(out, head), workItemBlock(one.Text)...)
	}
	return out
}

// commentText is a comment as one text, for the page.
func commentText(board *workitem.Board, one workitem.Comment) string {
	if changed := changedElsewhere(&one); changed != "" {
		// What the page shows of a comment is one text.
		return strings.TrimSpace("(" + changed + ")\n" + protocol.Sanitize(one.Text))
	}
	if one.Decision == nil {
		return protocol.Sanitize(one.Text)
	}
	c := &boardCall{board: board, res: &projectResult{}}
	lines := []string{c.decisionHead(one.Decision, c.decisionBy)}
	for _, l := range c.decisionLines(one.Decision) {
		lines = append(lines, strings.TrimPrefix(l, "    "))
	}
	if one.Text != "" {
		lines = append(lines, "", protocol.Sanitize(one.Text))
	}
	return strings.Join(lines, "\n")
}

func (c *boardCall) decisionShown(d *workitem.Decision) decisionShown {
	return decisionShown{DecisionRef: d.Ref(), Place: c.spotAt(d.Ref().In).name, Decision: d, Written: d.Said()}
}

// decisionVerb does one verb.
func (c *boardCall) decisionVerb(ask *decisionAsk, res *decisionsResult) ([]string, error) {
	if ask.verb == decisionList {
		return c.listDecisions(ask, res)
	}
	at, err := c.spot(ask.place)
	if err != nil {
		return nil, err
	}
	res.Place = at.name
	if ask.verb == decisionRecord {
		return c.recordDecision(ask, at, res)
	}
	d := c.board.Decision(workitem.DecisionRef{In: at.in, Version: ask.version})
	if d == nil {
		return nil, &protocol.Error{Code: protocol.CodeNotFound, Message: at.name + " has no decision " + ask.version + ": brigade decision list " + at.args + " prints those it has", Details: map[string]string{"field": "version", "reason": ReasonNoSuchDecision}}
	}
	switch ask.verb {
	case decisionShow:
		return c.showDecision(at, d, res), nil
	case decisionAnswer:
		return c.answerDecision(ask, at, d, res)
	case decisionWithdraw:
		return c.withdrawDecision(ask, at, d, res)
	}
	return c.takeBackDecision(at, d, res)
}

// thread is a question with all that was said to it, or a decision that had
// none alone, in time order.
func thread(at *decisionSpot, d *workitem.Decision) []*workitem.Decision {
	all := workitem.Decisions(at.comments)
	version := func(v string) *workitem.Decision {
		if i := slices.IndexFunc(all, func(o *workitem.Decision) bool { return o.Version == v }); i >= 0 {
			return all[i]
		}
		return nil
	}
	root := d
	for range 2 { // a taking back, of an answer, of a question
		if of := version(root.To); root.To != "" && of != nil {
			root = of
		}
	}
	return slices.DeleteFunc(all, func(o *workitem.Decision) bool {
		if o == root || o.To == root.Version {
			return false
		}
		of := version(o.To)
		return of == nil || o.To == "" || of.To != root.Version
	})
}

func (c *boardCall) showDecision(at *decisionSpot, d *workitem.Decision, res *decisionsResult) []string {
	out := []string{"on " + at.name}
	if at.title != "" {
		out[0] += " " + strconv.Quote(workItemText(at.title))
	}
	for _, one := range thread(at, d) {
		res.Decisions = append(res.Decisions, c.decisionShown(one))
		s := one.Said()
		out = append(append(out, "", s.At.UTC().Format(workItemStamp)+byLine(whose(c.board, s.By, s.ByID), c.board.NotConfirmed(s.By, s.ByID, s.Theirs), s.Session)+": "+c.decisionHead(one, c.decisionBy)), c.decisionLines(one)...)
	}
	return out
}

// spots is every place of the board with its decisions, or those of one: a
// project has its requirements and its work with it.
func (c *boardCall) spots(at *decisionSpot) []*decisionSpot {
	var out []*decisionSpot
	in := func(p *workitem.Project) bool { return at == nil || p != nil && at.in == workitem.ProjectsDir+"/"+p.ID }
	for _, p := range c.board.Projects() {
		if in(p) {
			out = append(out, c.spotAt(workitem.ProjectsDir+"/"+p.ID))
		}
	}
	for _, r := range c.board.AllRequirements() {
		if in(c.board.Project(r.Project)) {
			out = append(out, c.spotAt(workitem.RequirementsDir+"/"+r.ID))
		}
	}
	for _, it := range c.board.Items {
		if in(c.board.ProjectOf(it)) {
			out = append(out, c.spotAt(workitem.ItemsDir+"/"+it.ID))
		}
	}
	if len(out) == 0 && at != nil {
		return []*decisionSpot{at}
	}
	return out
}

func (c *boardCall) listDecisions(ask *decisionAsk, res *decisionsResult) ([]string, error) {
	var at *decisionSpot
	where := "the board"
	if len(ask.place) > 0 {
		var err error
		if at, err = c.spot(ask.place); err != nil {
			return nil, err
		}
		res.Place, where = at.name, at.name
	}
	var from time.Time
	if ask.since != "" {
		from, _ = time.Parse(time.DateOnly, ask.since)
	}
	var by workitem.Member
	if ask.by != "" {
		var err error
		if by, err = c.giver(ask.by); err != nil {
			return nil, err
		}
	}
	type row struct {
		at   time.Time
		line string
		all  []*workitem.Decision
	}
	var rows []row
	for _, s := range c.spots(at) {
		for _, d := range workitem.Decisions(s.comments) {
			if d.Kind != workitem.DecisionQuestion && d.Kind != workitem.DecisionMade {
				continue
			}
			open := d.Reads == workitem.ReadsOpen || d.Reads == workitem.ReadsApart
			one := row{at: d.Said().At, all: []*workitem.Decision{d}}
			for _, ref := range d.Settled {
				if a := c.board.Decision(ref); a != nil {
					one.all = append(one.all, a)
					if a.Said().At.After(one.at) {
						one.at = a.Said().At
					}
				}
			}
			given := slices.ContainsFunc(one.all, func(a *workitem.Decision) bool {
				return a.GivenBy != "" && c.board.Asked(&workitem.Decision{Of: a.GivenBy, OfID: a.GivenByID}, by)
			})
			if ask.open && !open || one.at.Before(from) || ask.by != "" && !given {
				continue
			}
			one.line = "  " + s.name + " " + d.Version + "  " + one.at.UTC().Format(time.DateOnly) + "  " + c.decisionRow(d)
			rows = append(rows, one)
		}
	}
	if len(rows) == 0 {
		return []string{map[bool]string{true: "no question is open", false: "no decision is written down"}[ask.open] + " on " + where + map[bool]string{true: ", of those you asked for", false: ""}[ask.by != "" || ask.since != ""]}, nil
	}
	slices.SortStableFunc(rows, func(x, y row) int { return cmp.Or(y.at.Compare(x.at), strings.Compare(x.line, y.line)) })
	res.More = max(0, len(rows)-decisionsShown)
	out := []string{"decisions on " + where + ", the latest first:"}
	for _, r := range rows[:len(rows)-res.More] {
		out = append(out, r.line)
		for _, d := range r.all {
			res.Decisions = append(res.Decisions, c.decisionShown(d))
		}
	}
	if res.More > 0 {
		out = append(out, "and "+itoa(res.More)+" more before these: name a place, --since <day>, --by <member> or --open")
	}
	return out, nil
}

// decisionRow is a question or a decision in one line of a listing: what was
// decided, by whom, and what was asked.
func (c *boardCall) decisionRow(d *workitem.Decision) string {
	in := d.Ref().In
	if d.Kind == workitem.DecisionMade {
		line := decisionSays(d) + " [" + c.decisionWhose(d) + "] to: " + cutLine(d.Question)
		if d.Reads != workitem.ReadsStands {
			line += " (" + c.decisionReads(d) + ")"
		}
		return line
	}
	asked := cutLine(d.Question)
	switch d.Reads {
	case workitem.ReadsAnswered, workitem.ReadsApart:
		var said []string
		for _, ref := range d.Settled {
			if a := c.board.Decision(ref); a != nil {
				words := decisionSays(a) + " [" + c.decisionWhose(a)
				if a.Kind == workitem.DecisionWithdrawn || a.Kind == workitem.DecisionEnded {
					words = map[bool]string{true: "withdrawn", false: "ended with nobody's answer"}[a.Kind == workitem.DecisionWithdrawn] + " [by " + c.writer(a.Said())
				}
				said = append(said, words+", "+c.refName(ref, in)+"]")
			}
		}
		if d.Reads == workitem.ReadsApart {
			return "answered apart, and not alike: " + strings.Join(said, " / ") + " to: " + asked
		}
		return said[0] + " to: " + asked
	case workitem.ReadsOpen:
		line := c.decisionReads(d)
		if d.Of != "" {
			line += ", asked of " + c.whom(d.Of, d.OfID)
		}
		if d.By != "" {
			line += ", wanted by " + d.By
		}
		return line + ": " + asked
	}
	return c.decisionReads(d) + ": " + asked
}

// nextOf is what the lines say is waited on now.
func (c *boardCall) nextOf(f *decisionForm, at *decisionSpot) (*[]workitem.Wait, error) {
	if !f.said {
		return nil, nil
	}
	next := []workitem.Wait{}
	for _, n := range f.next {
		w := workitem.Wait{For: workitem.Line(n.why)}
		ref, err := workItemNamed(n.who)
		// A member can be called like a key that is of no space here.
		isWork := err == nil && ref.isWork(c.board)
		switch {
		case isWork && n.why != "":
			return nil, formRefused(n.line, formNext, ReasonDecisionForm, "a work item is waited on by its number alone, until it is done")
		case isWork:
			on, err := workItemOf(c.board, ref)
			if err != nil {
				return nil, err
			}
			c.notes = append(c.notes, workItemFormerlyLines(movedKeys(c.board, ref), 0)...)
			if at.item != nil && c.board.WaitsOnItself(at.item, on) {
				return nil, formRefused(n.line, formNext, ReasonWaitsOnItself, itoa(on.Number)+" is "+at.name+" or waits on it, so neither would ever be done")
			}
			w = workitem.Wait{Item: on.ID}
		case n.why == "":
			return nil, formRefused(n.line, formNext, ReasonWordsNeeded, "say what is waited for from a member after ` | `; a work item is named by its number, and `next: nothing` says that nothing is waited on")
		default:
			m, err := c.oneNamed(workitem.Line(n.who), "next")
			if err != nil {
				return nil, err
			}
			if err := askable(c.board, m, "next"); err != nil {
				return nil, err
			}
			w.Member, w.MemberID = protocol.SanitizeLabel(m.Label), m.ID
		}
		if !slices.ContainsFunc(next, w.Same) {
			next = append(next, w)
		}
	}
	return &next, nil
}

// fields is the part of the change that an answer and a decision share.
func (c *boardCall) decisionFields(ask *decisionAsk, at *decisionSpot, put []workitem.DecisionOption) (workitem.DecisionFields, error) {
	f := workitem.DecisionFields{Options: ask.form.answered(put), Answer: ask.form.answer, BySession: ask.bySelf, Given: ask.given, Links: ask.form.links}
	if !ask.bySelf {
		named := c.oneNamed
		if ask.of != "" && workitem.SameMember(ask.of, ask.givenBy) {
			named = func(label, _ string) (workitem.Member, error) { return c.giver(label) }
		}
		m, err := named(ask.givenBy, "given_by")
		if err != nil {
			return f, err
		}
		f.GivenBy, f.GivenByID = m.Label, m.ID
		if m.ID == "" && strings.EqualFold(ask.givenBy, givenByMe) {
			f.GivenByWaitingID = c.who.WaitingID
		}
	}
	var err error
	f.Next, err = c.nextOf(ask.form, at)
	return f, err
}

// askedOfAPerson refuses a session's own answer to what a person was asked.
func (c *boardCall) askedOfAPerson(q *workitem.Decision) error {
	return decisionRefused("given_by", ReasonAskedOfAPerson, c.refName(q.Ref(), "")+" was asked of "+c.whom(q.Of, q.OfID)+", and no session answers for a person: their answer is written down with --given-by when they give it, and a question that is needed no longer is withdrawn; nothing was written")
}

// askedAPerson is the question to a person that d is, or that d or what it
// took the place of settled; nil where nobody was asked.
func (c *boardCall) askedAPerson(d *workitem.Decision, seen map[workitem.DecisionRef]bool) *workitem.Decision {
	if d == nil || seen[d.Ref()] {
		return nil
	}
	seen[d.Ref()] = true
	if d.Kind == workitem.DecisionQuestion && d.Of != "" {
		return d
	}
	for _, ref := range c.settledBy(d) {
		if q := c.askedAPerson(c.board.Decision(ref), seen); q != nil {
			return q
		}
	}
	return nil
}

func (c *boardCall) recordDecision(ask *decisionAsk, at *decisionSpot, res *decisionsResult) ([]string, error) {
	f, err := c.decisionFields(ask, at, nil)
	if err != nil {
		return nil, err
	}
	f.Question = ask.form.question
	for _, word := range ask.replaces {
		d, err := c.decisionNamed("replaces", word)
		if err != nil {
			return nil, err
		}
		switch {
		case d.Kind == workitem.DecisionTakenBack, d.Kind == workitem.DecisionWithdrawn:
			return nil, decisionRefused("replaces", ReasonNoSuchDecision, "--replaces names a decision, an answer or a question, and "+c.refName(d.Ref(), "")+" is none; nothing was written")
		case d.Reads == workitem.ReadsReplaced, d.Reads == workitem.ReadsTakenBack, d.Reads == workitem.ReadsSettled, d.Kind == workitem.DecisionQuestion && len(d.Settled) > 0:
			return nil, decisionRefused("replaces", ReasonDecisionGone, c.refName(d.Ref(), "")+" does not stand any more ("+c.decisionReads(d)+"): read what does, and name that; nothing was written")
		}
		if q := c.askedAPerson(d, map[workitem.DecisionRef]bool{}); q != nil && ask.bySelf {
			return nil, c.askedOfAPerson(q)
		}
		f.Replaces = append(f.Replaces, d.Ref())
	}
	var open []*workitem.Decision
	for _, d := range workitem.Decisions(at.comments) {
		if d.Kind != workitem.DecisionQuestion || d.Reads != workitem.ReadsOpen || slices.Contains(f.Replaces, d.Ref()) {
			continue
		}
		if sameOption(d.Question, f.Question) {
			return nil, &protocol.Error{Code: protocol.CodeConflict, Message: at.name + " has that question already, as " + d.Version + ", and it is open: write its answer there (decision answer); nothing was written", Details: map[string]string{"field": "question", "reason": ReasonAskedAlready}}
		}
		open = append(open, d)
	}
	lines, err := c.decide(at, f, "written down on "+at.name+" as ", res)
	if err != nil {
		return nil, err
	}
	for _, d := range open {
		lines = append(lines, "still open on "+at.name+": "+d.Version+" "+strconv.Quote(cutLine(d.Question))+"; where this was its answer, take this back and write it there")
	}
	return lines, nil
}

// follows has what this call writes name the decision that --decided names.
func (c *boardCall) follows(word string) error {
	if word == "" {
		return nil
	}
	d, err := c.decisionNamed("decided", word)
	if err != nil {
		return err
	}
	if d.Kind != workitem.DecisionAnswer && d.Kind != workitem.DecisionMade {
		return decisionRefused("decided", ReasonNoSuchDecision, "--decided names an answer or a decision, and "+c.refName(d.Ref(), "")+" is none ("+c.decisionHead(d, c.decisionWhose)+"); nothing was written")
	}
	if d.Reads != workitem.ReadsStands {
		return decisionRefused("decided", ReasonDecisionGone, c.refName(d.Ref(), "")+" does not stand ("+c.decisionReads(d)+"): name what does; nothing was written")
	}
	ref := d.Ref()
	c.store.Decided = &ref
	return nil
}

// because is the decision that something follows from, in words that follow
// what it is; "" for one that names none.
func (c *boardCall) because(ref *workitem.DecisionRef) string {
	if ref == nil {
		return ""
	}
	d := c.board.Decision(*ref)
	if d == nil {
		return "by a decision that this machine does not have (" + ref.Version + ")"
	}
	return c.refName(*ref, "") + ", " + c.decisionWhose(d) + ": " + decisionSays(d) + map[bool]string{false: " (" + c.decisionReads(d) + ")"}[d.Reads == workitem.ReadsStands]
}

func (c *boardCall) becauseOf(ref *workitem.DecisionRef) string {
	if ref == nil {
		return ""
	}
	return ", by decision " + c.because(ref)
}

// decidedWords is what was decided, for the page of what changed: item and
// demand name what it stands on, and neither is there for the project itself.
func (c *boardCall) decidedWords(p *workitem.Project, h workitem.Happened, item, demand string) string {
	on, in := "the project", ""
	switch {
	case h.Item != "":
		on, in = item, workitem.ItemsDir+"/"+h.Item
	case h.Requirement != "":
		on, in = demand, workitem.RequirementsDir+"/"+h.Requirement
	default:
		in = workitem.ProjectsDir + "/" + p.ID
	}
	d := c.board.Decision(workitem.DecisionRef{In: in, Version: h.Decision})
	if d == nil {
		return "a decision on " + on
	}
	return "on " + on + ": " + c.decisionHead(d, c.decisionBy) + map[bool]string{true: ": " + decisionSays(d)}[decisionSays(d) != ""]
}

// decisionsFor is why a requirement is what it is, a line each: the decisions
// on it and those that its demand and its mark name; and of the work that
// serves it how many decisions it has.
func (c *boardCall) decisionsFor(r requirementShown) []string {
	in := workitem.RequirementsDir + "/" + r.ID
	var out []string
	for _, d := range workitem.Decisions(r.Comments) {
		if (d.Kind == workitem.DecisionQuestion || d.Kind == workitem.DecisionMade) && d.Reads != workitem.ReadsTakenBack {
			out = append(out, "decision "+d.Version+": "+c.decisionRow(d))
		}
	}
	var named []workitem.DecisionRef
	refs := []*workitem.DecisionRef{r.Title.Decided, r.Text.Decided}
	if r.Reading.Mark != nil {
		refs = append(refs, r.Reading.Mark.Decided)
	}
	for _, ref := range refs {
		if ref != nil && ref.In != in && !slices.Contains(named, *ref) {
			named = append(named, *ref)
			out = append(out, "decision "+c.because(ref))
		}
	}
	var work []string
	for _, w := range r.ServedBy {
		n := 0
		for _, d := range workitem.Decisions(c.board.ByID(w.ID).Comments) {
			if (d.Kind == workitem.DecisionQuestion || d.Kind == workitem.DecisionMade) && d.Reads != workitem.ReadsTakenBack {
				n++
			}
		}
		if n > 0 {
			work = append(work, counted(n, "decision", "decisions")+" on "+itoa(w.Number))
		}
	}
	if len(work) > 0 {
		out = append(out, "in the work for it: "+strings.Join(work, ", ")+" (brigade decision list <number> prints them)")
	}
	return out
}

// decisionNamed is the decision that a flag names, as '580 5c1f09ab'.
func (c *boardCall) decisionNamed(field, word string) (*workitem.Decision, error) {
	word = strings.TrimSpace(word)
	i := strings.LastIndexByte(word, ' ')
	if i < 0 || !workitem.ValidVersion(word[i+1:]) {
		return nil, decisionRefused(field, ReasonVersion, "--"+field+" names a decision by where it stands and its eight characters in one word, as '580 5c1f09ab' or 'Lantern R17 5c1f09ab'; nothing was written")
	}
	at, err := c.spot([]string{word[:i]})
	if err != nil {
		return nil, err
	}
	d := c.board.Decision(workitem.DecisionRef{In: at.in, Version: word[i+1:]})
	if d == nil {
		return nil, &protocol.Error{Code: protocol.CodeNotFound, Message: at.name + " has no decision " + word[i+1:] + ": brigade decision list " + at.args + " prints those it has; nothing was written", Details: map[string]string{"field": field, "reason": ReasonNoSuchDecision}}
	}
	return d, nil
}

func (c *boardCall) answerDecision(ask *decisionAsk, at *decisionSpot, q *workitem.Decision, res *decisionsResult) ([]string, error) {
	f, err := c.answerFields(ask, at, q)
	if err != nil {
		return nil, err
	}
	return c.decide(at, f, "answered on "+at.name+": "+q.Version+", as ", res)
}

// answerFields is an answer to that question, held to what is there: an answer
// settles only what its writer names.
func (c *boardCall) answerFields(ask *decisionAsk, at *decisionSpot, q *workitem.Decision) (workitem.DecisionFields, error) {
	var none workitem.DecisionFields
	if q.Kind != workitem.DecisionQuestion {
		why := q.Version + " is no question"
		if q.To != "" {
			why += ", but one that names " + q.To
		}
		return none, decisionRefused("version", ReasonNotAQuestion, why+"; a change of mind is a decision of its own that names what it takes the place of (decision record --replaces); nothing was written")
	}
	if q.Of != "" && ask.bySelf {
		return none, c.askedOfAPerson(q)
	}
	if missing := slices.DeleteFunc(slices.Clone(q.Settled), func(r workitem.DecisionRef) bool { return slices.Contains(ask.over, r.Version) }); len(missing) > 0 {
		return none, c.answeredAlready(q)
	}
	for _, r := range q.Settled {
		if d := c.board.Decision(r); d != nil && d.Kind == workitem.DecisionMade {
			return none, decisionRefused("over", ReasonDecisionGone, c.refName(r, at.in)+" is a decision that took the place of the question: write a new one that names it (decision record --replaces); nothing was written")
		}
	}
	for _, v := range ask.over {
		if !slices.ContainsFunc(q.Settled, func(r workitem.DecisionRef) bool { return r.Version == v }) {
			refused := decisionRefused("over", ReasonVersion, v+" is none of what stands to "+q.Version+"; nothing was written")
			refused.Details[detailFound] = "0"
			return none, refused
		}
	}
	if ask.of == "" && q.OfID == "" {
		ask.of = q.Of
	}
	f, err := c.decisionFields(ask, at, q.Options)
	if err != nil {
		return none, err
	}
	f.Answers = append([]string{q.Version}, ask.over...)
	return f, nil
}

// answeredAlready refuses to settle what the caller has not said it read.
func (c *boardCall) answeredAlready(q *workitem.Decision) error {
	var said, over []string
	for _, r := range q.Settled {
		if d := c.board.Decision(r); d != nil {
			line := c.decisionHead(d, c.decisionWhose)
			if says := decisionSays(d); says != "" {
				line += ": " + strconv.Quote(says)
			}
			said, over = append(said, line), append(over, r.Version)
		}
	}
	return &protocol.Error{
		Code:    protocol.CodeConflict,
		Message: q.Version + " is settled: " + strings.Join(said, "; ") + ". When another answer is to take its place all the same, name what you read: --over " + strings.Join(over, ",") + "; nothing was written",
		Details: map[string]string{"field": "version", "reason": ReasonAnsweredAlready},
	}
}

func (c *boardCall) withdrawDecision(ask *decisionAsk, at *decisionSpot, q *workitem.Decision, res *decisionsResult) ([]string, error) {
	switch {
	case q.Kind != workitem.DecisionQuestion:
		return nil, decisionRefused("version", ReasonNotAQuestion, q.Version+" is no question: what was written down in error is taken back (decision take-back); nothing was written")
	case q.Reads == workitem.ReadsWithdrawn:
		return []string{"unchanged: " + q.Version + " on " + at.name + " is withdrawn already"}, nil
	case len(q.Settled) > 0:
		return nil, c.answeredAlready(q)
	}
	return c.decide(at, workitem.DecisionFields{Withdrawn: q.Version, Why: ask.why}, "withdrawn on "+at.name+": "+q.Version+", as ", res)
}

func (c *boardCall) takeBackDecision(at *decisionSpot, d *workitem.Decision, res *decisionsResult) ([]string, error) {
	switch {
	case d.Kind == workitem.DecisionQuestion:
		return nil, decisionRefused("version", ReasonQuestionWithdrawn, d.Version+" is a question: it is withdrawn, with why (decision withdraw); nothing was written")
	case d.Kind == workitem.DecisionTakenBack:
		return nil, decisionRefused("version", ReasonNoSuchDecision, d.Version+" takes back another and is not taken back itself: write the decision down again; nothing was written")
	case d.Reads == workitem.ReadsTakenBack:
		return []string{"unchanged: " + d.Version + " on " + at.name + " is taken back already"}, nil
	}
	before := c.settledBy(d)
	lines, err := c.decide(at, workitem.DecisionFields{TakenBack: d.Version}, "taken back on "+at.name+": "+d.Version+", by ", res)
	if err != nil {
		return nil, err
	}
	for _, ref := range before {
		if now := c.board.Decision(ref); now != nil {
			reads := cmp.Or(c.decisionReads(now), "a decision that stands")
			lines = append(lines, c.refName(ref, at.in)+" is "+reads+" again: "+strconv.Quote(cmp.Or(cutLine(now.Question), decisionSays(now))))
		}
	}
	return lines, nil
}

// settledBy is the questions and the decisions that d took the place of.
func (c *boardCall) settledBy(d *workitem.Decision) []workitem.DecisionRef {
	out := slices.Clone(d.Replaces)
	if d.To != "" {
		out = append(out, workitem.DecisionRef{In: d.Ref().In, Version: d.To})
	}
	return out
}

// decide writes one change of a decision, reads the board again, and says what
// is there now.
func (c *boardCall) decide(at *decisionSpot, f workitem.DecisionFields, line string, res *decisionsResult) ([]string, error) {
	version, err := c.store.Decide(c.board, at.in, f, c.who)
	if err != nil {
		return nil, projectWriteError(err)
	}
	if err := c.again(); err != nil {
		return nil, err
	}
	res.Version, res.Changed = version, true
	now := c.spotAt(at.in)
	d := c.board.Decision(workitem.DecisionRef{In: at.in, Version: version})
	if d == nil {
		return []string{line + version}, nil
	}
	res.Decisions = append(res.Decisions, c.decisionShown(d))
	lines := []string{line + version}
	decides := d.Kind == workitem.DecisionAnswer || d.Kind == workitem.DecisionMade
	if decides {
		lines[0] += ", " + c.decisionWhose(d)
	}
	lines = append(lines, c.decisionLines(d)...)
	if now.item == nil {
		if d.Next != nil && len(*d.Next) > 0 {
			lines = append(lines, "what is next is kept with it, and makes nothing wait: only a work item waits")
		}
		return lines, nil
	}
	if decides && at.item != nil {
		had := at.item.WaitsSaid()
		for _, w := range now.item.WaitsSaid() {
			if w.Member != "" && !slices.ContainsFunc(had, w.Same) {
				res.given = append(res.given, given{to: workitem.Member{ID: w.MemberID, Label: w.Member}, named: w.Member, items: []*workitem.Item{now.item}, waits: true, words: []string{w.For}, by: workitem.Member{ID: d.GivenByID, Label: d.GivenBy}})
			}
		}
	}
	return append(lines, c.waitsNow(now.item, decides && d.Next == nil, res)...), nil
}

// waitsNow is what the item waits on after a decision, and asks where nobody
// said.
func (c *boardCall) waitsNow(it *workitem.Item, unsaid bool, res *decisionsResult) []string {
	n := itoa(it.Number)
	if it.Ended() {
		return []string{n + " is " + workItemEndedWord(it) + ", so it waits on nothing until it is reopened"}
	}
	res.WaitsOn = workItemWaitsOf(c.board, it)
	words := workItemWaitWords(res.WaitsOn)
	lines := []string{n + " " + cmp.Or(words, "waits on nothing now")}
	if res.NextAsked = unsaid; unsaid {
		lines = append(lines, "nobody has said what "+n+" waits on now that this is decided: ask your user, or whoever knows, and write it down (brigade work-item waits "+n+" <number>… | --to <member>, with what for on stdin | none)")
	}
	return lines
}
