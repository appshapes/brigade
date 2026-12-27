package commands

import (
	"cmp"
	"slices"
	"strconv"
	"strings"

	"github.com/appshapes/brigade/internal/harness/frame"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/harness/state"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// What the watcher of a session that asked needs of the board (work item 610,
// ADR 0071): what was written there to its question, and how the ask stands
// with it. An ask is closed as long as an answer of the asked person's own
// settles its question, or what it was closed with.

// answerBodyChars is how much of an answer a frame carries; the board has all.
const answerBodyChars = 8000

// An AskAnswer is one thing that the board has to an ask's question: what
// settles it now, or that what the session was told of was taken back.
type AskAnswer struct {
	// Place and Version name it, as `brigade decision show` takes them.
	Place, Version string
	Frame          frame.BoardAnswer
}

// AskOnBoard is what the board has to the question of one ask.
type AskOnBoard struct {
	Answers []AskAnswer
	// Closes is the version of the answer that closes the ask, or keeps it
	// closed, and Outcome its words; both are empty where nothing does.
	Closes, Outcome string
	// Reopens is true for a closed ask whose answer settles nothing any more.
	Reopens bool
}

// AskAnswers is what the board in folder has now to the question of each of
// the asks, by the ask's id; nothing for one that it has no question of.
func AskAnswers(folder string, asks []*state.Decision) (map[string]AskOnBoard, error) {
	board, err := workitem.Read(folder)
	if err != nil {
		return nil, err
	}
	c := &boardCall{board: board, res: &projectResult{}}
	out := map[string]AskOnBoard{}
	for _, d := range asks {
		if at, q := c.askedAs(d.ID); q != nil {
			out[d.ID] = c.askOnBoard(at, q, d)
		}
	}
	return out, nil
}

// askedAs finds the question that carries that ask's id, whatever number the
// work item it is on has now.
func (c *boardCall) askedAs(id string) (*decisionSpot, *workitem.Decision) {
	for _, it := range c.board.Items {
		for _, d := range workitem.Decisions(it.Comments) {
			if d.Kind == workitem.DecisionQuestion && d.Ask == id {
				return c.spotAt(workitem.ItemsDir + "/" + it.ID), d
			}
		}
	}
	return nil, nil
}

func (c *boardCall) askOnBoard(at *decisionSpot, q *workitem.Decision, ask *state.Decision) AskOnBoard {
	var out AskOnBoard
	var stand []*workitem.Decision
	stays := false
	for _, ref := range q.Settled {
		d := c.board.Decision(ref)
		if d == nil {
			continue
		}
		stand = append(stand, d)
		if q.Reads == workitem.ReadsApart {
			continue
		}
		held := !ask.Open() && d.Version == ask.ClosedOn
		if held || c.closesAsk(q, d) && !stays {
			stays = held
			out.Closes, out.Outcome = d.Version, outcomeOf(&decisionOnBoard{Place: c.spotAt(ref.In).name, Version: d.Version}, d)
		}
	}
	out.Reopens = !ask.Open() && ask.ClosedOn != "" && out.Closes == ""
	// of is what d takes back, or d itself.
	leaves := func(d, of *workitem.Decision) frame.AskStands {
		switch {
		case d.Version == out.Closes:
			return frame.AskCloses
		case out.Reopens:
			return frame.AskReopens
		case out.Closes == "" && ask.Open() && d != of && c.closesAsk(q, of):
			return frame.AskTakenBack
		case out.Closes == "" && ask.Open():
			return frame.AskOpen
		case out.Closes != "" && out.Closes != ask.ClosedOn && ask.Told(out.Closes):
			return frame.AskStandsAgain
		case out.Closes != "" && out.Closes != ask.ClosedOn:
			return frame.AskClosesNext
		}
		return frame.AskClosed
	}
	asked := "question " + q.Version + " on " + at.name + " " + strconv.Quote(workItemText(at.title)) + ": " + cutLine(q.Question)
	add := func(d, of *workitem.Decision, head, summary string) {
		on := c.spotAt(d.Ref().In)
		lines := append([]string{asked, head}, c.decisionLines(of)...)
		if leaves(d, of) == frame.AskStandsAgain {
			if i := slices.IndexFunc(stand, func(s *workitem.Decision) bool { return s.Version == out.Closes }); i >= 0 {
				lines = append(append(lines, "stands again: "+c.decisionHead(stand[i], c.decisionWhose)), c.decisionLines(stand[i])...)
				summary += "; what stands again: " + out.Outcome
			}
		}
		text := strings.Join(lines, "\n")
		if len([]rune(text)) > answerBodyChars {
			text = protocol.TruncateRunes(text, answerBodyChars) + "\n(cut here; brigade decision show " + on.args + " " + of.Version + " prints it all)"
		}
		out.Answers = append(out.Answers, AskAnswer{Place: on.name, Version: d.Version, Frame: frame.BoardAnswer{
			Ask: ask.ID, Version: d.Version, SessionName: d.Said().Session, HumanLabel: c.board.LabelNow(d.Said().By, d.Said().ByID), At: d.Said().At,
			Summary: "to your question " + ask.ID + ", on the board: " + summary, Body: text, Leaves: leaves(d, of),
		}})
	}
	for _, d := range c.takenBackOf(ask) {
		of := c.board.Decision(workitem.DecisionRef{In: d.Ref().In, Version: d.To})
		add(d, of, "taken back, by "+c.writer(d.Said())+": "+c.decisionHead(of, c.decisionWhose), "taken back: "+cmp.Or(decisionSays(of), map[string]string{workitem.DecisionWithdrawn: "the withdrawal of the question", workitem.DecisionEnded: "that it ended with nobody's answer"}[of.Kind]))
	}
	// The one that closes the ask goes last, as the others say.
	if i := slices.IndexFunc(stand, func(d *workitem.Decision) bool { return d.Version == out.Closes }); i >= 0 {
		closes := stand[i]
		stand = append(slices.Delete(stand, i, i+1), closes)
	}
	for _, d := range stand {
		on := &decisionOnBoard{Place: c.spotAt(d.Ref().In).name, Version: d.Version}
		add(d, d, c.decisionHead(d, c.decisionWhose), outcomeOf(on, d))
	}
	return out
}

// takenBackOf is the taking back of each answer that the session was told of.
func (c *boardCall) takenBackOf(ask *state.Decision) []*workitem.Decision {
	if len(ask.BoardTold) == 0 {
		return nil
	}
	var out []*workitem.Decision
	for _, at := range c.spots(nil) {
		for _, d := range workitem.Decisions(at.comments) {
			if d.Kind == workitem.DecisionTakenBack && d.Reads != "" && ask.Told(d.To) &&
				!slices.ContainsFunc(out, func(o *workitem.Decision) bool { return o.Ref().In == at.in && o.To == d.To }) {
				out = append(out, d)
			}
		}
	}
	return out
}

// closesAsk is the owner's ruling of 2026-12-25: only the asked person's own.
func (c *boardCall) closesAsk(q, d *workitem.Decision) bool {
	who := workitem.Member{ID: d.Said().ByID, Label: d.Said().By}
	theirs := (who.ID != "" || who.Label != "") && c.board.Asked(q, who)
	if d.Kind == workitem.DecisionAnswer || d.Kind == workitem.DecisionMade {
		return theirs && !d.BySession && c.board.Asked(q, workitem.Member{ID: d.GivenByID, Label: d.GivenBy})
	}
	asker := workitem.Member{ID: q.Said().ByID, Label: q.Said().By}
	return theirs || (who.ID != "" || who.Label != "") && c.board.Asked(&workitem.Decision{Of: who.Label, OfID: who.ID}, asker)
}

// askTold keeps the watcher of this session from handing over what the session
// wrote itself to a question of its own, and says how such an ask stands where
// this leaves it open.
func (inv Invocation) askTold(m *sessionmap.ByPID, version string) []string {
	_, stateDir, err := inv.sessionMap()
	if err != nil || m.StateFolder == "" {
		return nil
	}
	s := state.Store{StateDir: stateDir, Folder: m.StateFolder}
	asks := slices.DeleteFunc(s.AskedBy(m.BrigadeSessionID), func(d *state.Decision) bool { return d.Card == 0 })
	if len(asks) == 0 {
		return nil
	}
	found, err := AskAnswers(m.BoardFolder, asks)
	if err != nil {
		return nil
	}
	var lines []string
	for _, d := range asks {
		on := found[d.ID]
		if !slices.ContainsFunc(on.Answers, func(a AskAnswer) bool { return a.Version == version }) || !d.Tell(version) {
			continue
		}
		if err := s.SaveDecision(d); err != nil {
			inv.logger().Debug("decision: what this session wrote is not marked as known to it")
		}
		closes := ": brigade decision --close " + d.ID + " closes it, with what was decided on stdin"
		switch {
		case on.Reopens:
			lines = append(lines, "the ask "+d.ID+" is open again"+closes)
		case d.Open() && on.Closes == "":
			lines = append(lines, "the ask "+d.ID+" is open still"+closes)
		}
	}
	return lines
}
