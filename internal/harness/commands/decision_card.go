package commands

import (
	"errors"
	"slices"
	"strings"

	"github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/harness/doing"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/harness/state"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// An ask that names a work item is on the board too (work item 610, ADR 0071):
// `--to … --card <n>` writes its question there, and `--close` its answer. The
// board leads: the close writes there first, and in the state folder after it.

// The details.reason values of a close.
const (
	ReasonAnsweredByAnother = "answered_by_another"
	ReasonAnsweredApart     = "answered_apart"
)

// decisionOnBoard is where an ask or its answer is on the board.
type decisionOnBoard struct {
	Place   string `json:"place"`
	Version string `json:"version"`
	// Wrote is false for an answer that was there already.
	Wrote bool `json:"wrote"`
	// Unshared is why nobody else sees it there, absent on a shared board.
	Unshared string `json:"unshared,omitzero"`
	// Told is whom the work item waits on by this answer and did not before,
	// and how they were told; given is what they are told of, and board where.
	Told  []workItemTold `json:"told,omitzero"`
	given []given
	board *workitem.Board
}

// cardCall reads the board for an ask, and finds the work item its question
// is on, or the one it names.
func (inv Invocation) cardCall(m *sessionmap.ByPID, ask *state.Decision) (*boardCall, *decisionSpot, *boardServer, error) {
	if m.BoardFolder == "" {
		return nil, nil, nil, &protocol.Error{Code: protocol.CodeConfig, Message: "this team has no board", Details: map[string]string{"reason": ReasonNoBoard}}
	}
	server, err := inv.boardServerOf(m)
	if err != nil {
		return nil, nil, nil, err
	}
	c, err := inv.boardCall(m, inv.workItemAuthor(m), server)
	if err != nil {
		return nil, nil, nil, err
	}
	if at, q := c.askedAs(ask.ID); q != nil {
		return c, at, server, nil
	}
	at, err := c.spot([]string{itoa(ask.Card)})
	return c, at, server, err
}

// cardKeyed is the number of the work item that `--card` names by its key,
// and the line that says the key of now where it was an old one. The ask
// keeps the number, which stays what it is when the work is moved in Jira.
func (inv Invocation) cardKeyed(m *sessionmap.ByPID, ref workItemRef) (workItemRef, []string, error) {
	if m.BoardFolder == "" {
		return ref, nil, &protocol.Error{Code: protocol.CodeConfig, Message: "this team has no board, so --card names nothing by a key", Details: map[string]string{"reason": ReasonNoBoard}}
	}
	server, err := inv.boardServerOf(m)
	if err != nil {
		return ref, nil, err
	}
	c, err := inv.boardCall(m, inv.workItemAuthor(m), server)
	if err != nil {
		return ref, nil, server.missing(err)
	}
	defer server.send()
	it, err := workItemOf(c.board, ref)
	if err != nil {
		return ref, nil, err
	}
	return workItemRef{number: it.Number}, workItemFormerlyLines(movedKeys(c.board, ref), 0), nil
}

// askOnBoard writes the question of an ask on the work item it names. What
// keeps it from there keeps nothing else: the ask goes out as it does without
// a board, and a line says so.
func (inv Invocation) askOnBoard(m *sessionmap.ByPID, d *state.Decision) (on *decisionOnBoard, lines []string, why string) {
	if d.Card == 0 {
		return nil, nil, ""
	}
	c, at, server, err := inv.cardCall(m, d)
	if err == nil {
		defer server.send()
		f := workitem.DecisionFields{Question: d.Question, By: d.By, Ask: d.ID}
		if d.Default != "" {
			f.Question += "\n\nTaken when nobody answers: " + d.Default
		}
		for _, o := range d.Options {
			f.Options = append(f.Options, workitem.DecisionOption{Text: o})
		}
		var to workitem.Member
		if to, err = c.giver(d.To); err == nil {
			f.Of, f.OfID = to.Label, to.ID
			res := &decisionsResult{}
			if lines, err = c.decide(at, f, "", res); err == nil {
				on = &decisionOnBoard{Place: at.name, Version: res.Version, Wrote: true}
				said := "on the board: " + at.name + " " + res.Version + ", which is on every teammate's machine"
				if on.Unshared = inv.boardUnshared(m); on.Unshared != "" {
					said = "on the board: " + at.name + " " + res.Version + "; " + on.Unshared
				}
				if words := workItemWaitWords(res.WaitsOn); words != "" {
					said += "; " + at.name + " " + words
				}
				return on, []string{said}, ""
			}
		}
	}
	inv.logger().Info("decision: the question is not on the board", log.Err(err))
	why = "the board could not be written"
	var perr *protocol.Error
	if errors.As(server.missingSo(err, boardAskStands), &perr) {
		why = perr.Message
	}
	if isReason(err, ReasonBoardArriving) {
		// Its own words say that nothing was changed, and the ask goes out.
		why = boardNothingYet + boardAskStands
	}
	return nil, []string{"not on the board: " + why}, why
}

// closeFlags holds the flags that say what a close is to one another.
func (o DecisionOptions) closeFlags() error {
	said := 0
	for _, on := range []bool{o.GivenBy != "", o.BySession, o.DefaultTaken, o.NotNeeded} {
		if on {
			said++
		}
	}
	if said > 1 {
		return usage("--given-by, --by-this-session, --default-taken and --not-needed each say something else of how the question ended: give one")
	}
	for _, f := range o.given() {
		switch f.name {
		case "close", "given-by", "by-this-session", "default-taken", "not-needed", "over", "given":
		default:
			if f.on {
				return usage("decision --close takes no --" + f.name)
			}
		}
	}
	return nil
}

// closeOnBoard writes how an ask ended on the work item it names, unless the
// board has it, and gives back what the ask's own line is to say. It gives
// back nothing for an ask that the board has nothing of and can have nothing
// of. The caller sends what was written to the server once the ask's own copy
// says that it is closed, because the watcher looks meanwhile.
func (inv Invocation) closeOnBoard(m *sessionmap.ByPID, d *state.Decision, opts DecisionOptions, raw string) (on *decisionOnBoard, outcome string, lines []string, server *boardServer, err error) {
	if d.Card == 0 {
		return nil, "", nil, nil, nil
	}
	c, at, server, err := inv.cardCall(m, d)
	if err == nil {
		on, outcome, lines, err = inv.closeAt(c, at, d, opts, raw)
		if on != nil {
			on.Unshared = inv.boardUnshared(m)
			lines = append(inv.boardUnsharedLines(m), lines...)
		} else if n := len(lines); n > 0 && server.isBehind() {
			lines[n-1] += ". " + server.behindWords() + boardAskStands
		}
		return on, outcome, lines, server, server.missing(err)
	}
	if isReason(err, ReasonNoBoard) || isReason(err, ReasonNoSuchWorkItem) {
		return nil, "", []string{"not on the board: " + messageOf(server.missingSo(err, boardAskStands))}, nil, nil
	}
	return nil, "", nil, nil, err
}

func (inv Invocation) closeAt(c *boardCall, at *decisionSpot, d *state.Decision, opts DecisionOptions, raw string) (on *decisionOnBoard, outcome string, lines []string, err error) {
	if opts.BySession {
		return nil, "", nil, decisionRefused("given_by", ReasonAskedOfAPerson, "it was asked of "+labelLine(d.To)+", and no session answers for a person: --given-by when they gave the answer, --default-taken or --not-needed when nobody did; nothing was written")
	}
	_, q := c.askedAs(d.ID)
	if q != nil && len(q.Settled) > 0 && opts.Over == "" {
		return c.closeAsSettled(at, q, opts, raw)
	}
	if opts.DefaultTaken || opts.NotNeeded {
		return c.closeUnanswered(at, q, opts, raw, inv.secret())
	}
	ask := &decisionAsk{verb: decisionAnswer, of: d.To}
	if err := inv.whose(ask, opts); err != nil {
		var perr *protocol.Error
		if errors.As(err, &perr) && perr.Details["reason"] == ReasonWhoseNeeded {
			perr.Message = "this ask is on the board, on " + at.name + ", so " + perr.Message + ". For a question that nobody answered: --default-taken, when what was to be done then was done, or --not-needed"
		}
		return nil, "", nil, err
	}
	if opts.Over != "" {
		if !workItemVersionsPattern.MatchString(opts.Over) {
			return nil, "", nil, decisionRefused("over", ReasonVersion, "--over takes the versions of the answers that are there, with commas between them")
		}
		ask.over = strings.Split(opts.Over, ",")
	}
	if ask.form, err = closeForm(raw, inv.secret(), d.Options); err != nil {
		return nil, "", nil, err
	}
	var f workitem.DecisionFields
	line := "answered on " + at.name + " as "
	if q != nil {
		f, err = c.answerFields(ask, at, q)
	} else {
		// An ask from before its question went onto the board, or one that the
		// board could not take then.
		put := make([]workitem.DecisionOption, 0, len(d.Options))
		for _, o := range d.Options {
			put = append(put, workitem.DecisionOption{Text: o})
		}
		f, err = c.decisionFields(ask, at, put)
		f.Question, line = d.Question, "written down on "+at.name+" as "
	}
	if err != nil {
		return nil, "", nil, err
	}
	if q == nil {
		// A close that could not write the ask's own copy comes again.
		for _, had := range workitem.Decisions(at.comments) {
			if had.Kind == workitem.DecisionMade && had.Reads == workitem.ReadsStands && c.sameWords(had, f) {
				on = &decisionOnBoard{Place: at.name, Version: had.Version}
				return on, outcomeOf(on, had), []string{"on the board already: " + at.name + ", " + c.decisionHead(had, c.decisionWhose)}, nil
			}
		}
	}
	res := &decisionsResult{}
	if lines, err = c.decide(at, f, line, res); err != nil {
		return nil, "", nil, err
	}
	on = &decisionOnBoard{Place: at.name, Version: res.Version, Wrote: true, given: res.given, board: c.board}
	return on, outcomeOf(on, res.Decisions[0].Decision), lines, nil
}

// sameWords reports whether that decision is what the fields say, by this
// session.
func (c *boardCall) sameWords(d *workitem.Decision, f workitem.DecisionFields) bool {
	by := d.Said()
	// A person is the same by the id: the board may show another name than the
	// label that is written.
	given := d.GivenByID != "" && d.GivenByID == f.GivenByID || d.GivenBy == f.GivenBy
	return by.Session == c.who.Session && (by.ByID != "" && by.ByID == c.who.ID || strings.EqualFold(by.By, c.who.Member)) && given && d.Question == f.Question && d.Answer == f.Answer && slices.Equal(d.Options, f.Options)
}

// closeForm is the outcome of a close as the lines of a decision: those
// lines, or words that are the answer, or one of the options as it was put.
func closeForm(raw, secret string, options []string) (*decisionForm, error) {
	if beginsAsForm(raw) {
		f, err := readDecisionForm(raw, secret, false)
		if err == nil && !f.answers() {
			err = decisionRefused("answer", ReasonAnswerNeeded, "it says what was decided with a line `chosen:`, a line `answer:`, or both; nothing was written")
		}
		return f, err
	}
	text, reason := workitem.CleanBlock(raw, workitem.MaxDecisionChars, secret)
	if reason != "" {
		return nil, textError("outcome", reason, workitem.MaxDecisionChars)
	}
	for _, o := range options {
		if sameOption(o, text) {
			return &decisionForm{options: []optionSaid{{DecisionOption: workitem.DecisionOption{Text: o, Chosen: true}}}}, nil
		}
	}
	return &decisionForm{answer: text}, nil
}

// outcomeOf is the one line of an ask's outcome: what was decided, cut where
// it does not fit, with where the whole is.
func outcomeOf(on *decisionOnBoard, d *workitem.Decision) string {
	var said []string
	for _, o := range d.Chosen() {
		said = append(said, workitem.Line(o.Text))
	}
	if d.Answer != "" {
		said = append(said, workitem.Line(d.Answer))
	}
	text := strings.Join(said, ": ")
	if text == "" {
		text = map[string]string{workitem.EndedDefault: "nobody answered, and what was to be done then was done", workitem.EndedNotNeeded: "needed no longer"}[d.How]
	}
	if d.Kind == workitem.DecisionWithdrawn {
		text = "withdrawn: " + workitem.Line(d.Why)
	}
	where := " (the whole is on " + on.Place + ", " + on.Version + ")"
	if room := state.MaxOutcomeChars - len([]rune(where)); len([]rune(text)) > state.MaxOutcomeChars {
		text = protocol.TruncateRunes(text, room) + where
	}
	return text
}

// closeUnanswered writes that a question ended with nobody's answer.
func (c *boardCall) closeUnanswered(at *decisionSpot, q *workitem.Decision, opts DecisionOptions, raw, secret string) (*decisionOnBoard, string, []string, error) {
	text, reason := workitem.CleanBlock(raw, workitem.MaxDecisionChars, secret)
	if reason != "" && reason != doing.ReasonEmpty {
		return nil, "", nil, textError("outcome", reason, workitem.MaxDecisionChars)
	}
	if opts.Over != "" {
		return nil, "", nil, usage("--over is for an answer that takes the place of another; a question that has one is not ended with --default-taken or --not-needed")
	}
	how := workitem.EndedDefault
	if opts.NotNeeded {
		how = workitem.EndedNotNeeded
	}
	if q == nil {
		return nil, "", []string{"not on the board: " + at.name + " never had this question"}, nil
	}
	res := &decisionsResult{}
	lines, err := c.decide(at, workitem.DecisionFields{Ended: q.Version, How: how, Answer: text}, "ended on "+at.name+" with nobody's answer, as ", res)
	if err != nil {
		return nil, "", nil, err
	}
	on := &decisionOnBoard{Place: at.name, Version: res.Version, Wrote: true}
	return on, outcomeOf(on, res.Decisions[0].Decision), lines, nil
}

// closeAsSettled closes an ask with what the board has. It writes nothing
// there, and says which words it did not write.
func (c *boardCall) closeAsSettled(at *decisionSpot, q *workitem.Decision, opts DecisionOptions, raw string) (*decisionOnBoard, string, []string, error) {
	if q.Reads == workitem.ReadsApart {
		return nil, "", nil, &protocol.Error{Code: protocol.CodeConflict, Message: q.Version + " on " + at.name + " was answered apart, and not alike: ask " + c.whom(q.Of, q.OfID) + " which it is, and close with that and --over " + strings.Join(versionsOf(q.Settled), ",") + "; nothing was written", Details: map[string]string{"field": "close", "reason": ReasonAnsweredApart}}
	}
	d := c.board.Decision(q.Settled[len(q.Settled)-1])
	if q.Reads == workitem.ReadsAnswered {
		// The word of whom it was put to closes it; anybody else's does when the
		// caller says that it is theirs. Of several that are alike, one is enough.
		var giver workitem.Member
		if opts.GivenBy != "" {
			var err error
			if giver, err = c.giver(opts.GivenBy); err != nil {
				return nil, "", nil, err
			}
		}
		theirs := false
		for _, ref := range q.Settled {
			one := c.board.Decision(ref)
			if one == nil || one.GivenBy == "" || theirs {
				continue
			}
			if theirs = c.board.Asked(q, workitem.Member{ID: one.GivenByID, Label: one.GivenBy}) ||
				giver.Label != "" && c.board.Asked(&workitem.Decision{Of: one.GivenBy, OfID: one.GivenByID}, giver); theirs {
				d = one
			}
		}
		if !theirs {
			return nil, "", nil, &protocol.Error{
				Code: protocol.CodeConflict,
				Message: at.name + " has an answer to " + q.Version + " that is not the word of " + c.whom(q.Of, q.OfID) + ", whom it was put to: " + c.decisionHead(d, c.decisionWhose) + ": " + decisionSays(d) +
					". Their own answer takes its place with --given-by and --over " + strings.Join(versionsOf(q.Settled), ",") + "; nothing was written",
				Details: map[string]string{"field": "close", "reason": ReasonAnsweredByAnother},
			}
		}
	}
	on := &decisionOnBoard{Place: c.spotAt(d.Ref().In).name, Version: d.Version}
	outcome := outcomeOf(on, d)
	lines := []string{"on the board already: " + on.Place + ", " + c.decisionHead(d, c.decisionWhose)}
	if says := decisionSays(d); says != "" {
		lines[0] += ": " + says
	}
	if text := workitem.Line(raw); text != "" && !strings.EqualFold(text, outcome) && !strings.EqualFold(text, workitem.Line(d.Answer)) {
		lines = append(lines, "not written, as the board has that answer: "+strings.TrimSpace(protocol.TruncateRunes(workItemText(raw), decisionCell)))
	}
	return on, outcome, lines, nil
}

func versionsOf(refs []workitem.DecisionRef) []string {
	var out []string
	for _, r := range refs {
		out = append(out, r.Version)
	}
	return out
}

func messageOf(err error) string {
	var perr *protocol.Error
	if errors.As(err, &perr) {
		return perr.Message
	}
	return "the board could not be read"
}
