package commands

import (
	"cmp"
	"strconv"
	"strings"

	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// What the commands say of another tool, such as Trello (work item 757): where
// a work item comes from, what the tool tells of it, and that somebody who is
// known from there alone is asked nothing.

// ReasonNotHereYet is the details.reason of a question, or a wait, that is put
// to somebody who cannot read the board yet.
const ReasonNotHereYet = "not_here_yet"

// elsewhereDay is how a date of another tool reads.
const elsewhereDay = "2006-01-02"

// toolOf is the name of the tool that a person is known from.
func toolOf(who *workitem.Person) string {
	if len(who.Elsewhere) == 0 {
		return "another tool"
	}
	return workitem.ToolName(who.Elsewhere[0].Tool)
}

// askable refuses to put anything to somebody who is not here yet: they would
// not hear of it, and it would wait for good.
func askable(board *workitem.Board, m workitem.Member, field string) error {
	who := board.NotHereYet(m)
	if who == nil {
		return nil
	}
	return &protocol.Error{
		Code: protocol.CodeInvalidInput,
		Message: labelLine(who.Name) + " came with " + toolOf(who) + " and cannot read this board yet, so nothing is asked of them and nothing waits for them. " +
			"The team's owner invites them on the page People of the board's app; until then a comment can be for them, and work can be theirs. Nothing was written",
		Details: map[string]string{"field": field, "reason": ReasonNotHereYet},
	}
}

// oneOfAlike refuses a name that nobody here has alone, though people of
// another tool do: taken as it is, it would be written with nobody to it, and
// it never means one of them.
func oneOfAlike(board *workitem.Board, word, field string) error {
	alike := board.AlikeThere(word)
	if len(alike) == 0 {
		return nil
	}
	var names []string
	for i, who := range alike {
		if i == mostAlike {
			names = append(names, itoa(len(alike)-i)+" more, whom brigade board people prints")
			break
		}
		names = append(names, strconv.Quote(labelLine(who.Name)))
	}
	message := strconv.Quote(labelLine(word)) + " alone names nobody on this board. "
	if len(alike) == 1 {
		message += "Whoever has that name on " + toolOf(alike[0]) + " is " + names[0] + " here: name them so"
	} else {
		message += itoa(len(alike)) + " people have that name on " + toolOf(alike[0]) + ". Name the one you mean: " + strings.Join(names, " or ")
	}
	return &protocol.Error{
		Code: protocol.CodeInvalidInput, Message: message + ". Nothing was changed",
		Details: map[string]string{"field": field, "reason": ReasonManyMembers},
	}
}

// mostAlike is how many people of one name a refusal names.
const mostAlike = 5

// elsewhereLines is where a work item comes from, for `show`. Whoever it is
// assigned to has a line of their own, so they are not named on the card again.
func elsewhereLines(board *workitem.Board, cards workitem.Cards, it *workitem.Item) []string {
	e := it.Elsewhere
	if e == nil {
		return nil
	}
	tool := workitem.ToolName(e.Tool)
	line := "from " + tool + ": card"
	switch {
	case e.Key != "":
		line = "from " + tool + ": " + e.Key
		if e.Board != "" {
			line += " of " + workItemText(e.Board)
		}
	case e.Number > 0:
		line += " " + itoa(e.Number)
		fallthrough
	default:
		if e.Board != "" {
			line += " of the board " + workItemText(e.Board)
		}
	}
	switch e.Stands {
	case workitem.ElsewhereOpen:
		if e.List != "" {
			line += ", in " + workItemText(e.List) + " there"
		}
		if e.IsComplete() {
			line += ", marked complete there"
		}
	case workitem.ElsewhereMoved:
		line += ", moved there to a " + workitem.BoardIn(e.Tool) + " that is not followed"
	case workitem.ElsewhereLetGo:
		line += ", followed no more"
	default:
		switch e.Gone {
		case workitem.GoneForSome:
			line += ", shown only to some people there, followed no more"
		case workitem.GoneUnreadable:
			line += ", cannot be read there any more"
		default:
			line += ", " + endedThere(it) + " there"
		}
	}
	// How it ended there is no news of a card that has gone since: the app leaves it out too.
	if as := endedAs(e); as != "" && (e.Stands == workitem.ElsewhereOpen || e.Stands == workitem.ElsewhereDone) {
		line += ", as " + strconv.Quote(as)
	}
	if e.Link != "" && e.Gone != workitem.GoneUnreadable {
		line += " (" + e.Link + ")"
	}
	out := []string{line}
	if len(it.FormerKeys) > 0 && e.Key != "" {
		out = append(out, "was "+andOf(it.FormerKeys)+" "+workitem.InTool(e.Tool)+" before")
	}
	assignee := board.Person(it.AssigneeID)
	names := make([]string, 0, len(e.People))
	for _, p := range e.People {
		if assignee == nil || board.Person(p.PersonID) != assignee {
			names = append(names, labelLine(p.Name))
		}
	}
	if len(names) > 0 {
		out = append(out, "  also on it there: "+strings.Join(names, ", "))
	}
	for _, l := range e.Links {
		says := workItemText(cmp.Or(l.Name, l.Link))
		if to := cards.LinkedTo(l.Link); to != nil {
			says = itoa(to.Number) + " " + strconv.Quote(workItemText(to.Title))
		} else if l.Name != "" && l.Name != l.Link {
			says += " (" + l.Link + ")"
		}
		out = append(out, "  links to: "+says)
	}
	if e.Files > 0 {
		out = append(out, "  stayed there: "+counted(e.Files, "file", "files"))
	}
	if e.CommentsLeft > 0 {
		out = append(out, "  stayed there: "+counted(e.CommentsLeft, "comment", "comments"))
	}
	return out
}

// completeOn is the tool in which the card of a work item that stands on the
// lists here is marked as complete. That ends nothing here by itself; whoever
// picks work wants to know it.
func completeOn(board *workitem.Board, it *workitem.Item) string {
	if e := it.Elsewhere; e.IsComplete() && e.Stands == workitem.ElsewhereOpen && board.Stands(it) == workitem.StandsOnLists {
		return e.Tool
	}
	return ""
}

// endedThere is the word for how a card ended there. What is dropped here was
// finished there, and nobody should read that it is done.
func endedThere(it *workitem.Item) string {
	if it.Elsewhere.Stands == workitem.ElsewhereDone && it.State == workitem.StateDropped {
		return "finished"
	}
	return it.Elsewhere.Stands
}

// endedAs is the tool's own word for how a work item ended there.
func endedAs(e *workitem.Elsewhere) string {
	if e.Added != nil {
		for _, one := range e.Added.Lines {
			if one.Name == workitem.LineEndedAs {
				return workItemText(one.Text)
			}
		}
	}
	return ""
}

// lineText is what stands in a line of another tool: a work item that is here
// too is named by its title here.
func lineText(board *workitem.Board, one workitem.AddedLine) string {
	said := one.Text
	if one.Key != "" {
		of := one.Key
		if it := board.Keyed(one.Key); it != nil {
			of += " " + strconv.Quote(it.Title) + " (" + itoa(it.Number) + " here)"
		} else if one.Link != "" {
			of += " (" + one.Link + ")"
		}
		said = strings.TrimSpace(said + " " + of)
	}
	return said
}

// releaseElsewhereLine is what a release is in another tool, for `release show`.
func releaseElsewhereLine(e *workitem.ReleaseElsewhere) string {
	line := "from " + workitem.ToolName(e.Tool) + ": the " + e.Word()
	if e.Key != "" {
		line += " " + e.Key
	}
	if e.Name != "" {
		line += " " + strconv.Quote(workItemText(e.Name))
	}
	if e.Link != "" {
		line += " (" + e.Link + ")"
	}
	return line
}

// addedText is what the tool says of the card that is no part of the
// description, as one text.
func addedText(board *workitem.Board, e *workitem.Elsewhere) string {
	if e == nil || e.Added == nil {
		return ""
	}
	a := e.Added
	var parts []string
	if a.Title != "" {
		parts = append(parts, "The whole title: "+a.Title)
	}
	for _, l := range a.Ticks {
		var lines []string
		if l.Name != "" {
			lines = append(lines, l.Name)
		}
		for _, one := range l.Items {
			box := "[ ] "
			if one.Done {
				box = "[x] "
			}
			lines = append(lines, box+one.Text)
		}
		parts = append(parts, strings.Join(lines, "\n"))
	}
	switch {
	case !a.Due.IsZero() && a.Complete:
		parts = append(parts, "Due "+workitem.InTool(e.Tool)+": "+a.Due.UTC().Format(elsewhereDay)+". Marked complete there.")
	case !a.Due.IsZero():
		parts = append(parts, "Due "+workitem.InTool(e.Tool)+": "+a.Due.UTC().Format(elsewhereDay)+".")
	}
	var rows []string
	for _, one := range a.Lines {
		if one.Name != workitem.LineEndedAs {
			rows = append(rows, one.Name+": "+lineText(board, one))
		}
	}
	if len(rows) > 0 {
		parts = append(parts, strings.Join(rows, "\n"))
	}
	return strings.Join(parts, "\n\n")
}

// addedLines is addedText under a heading of its own.
func addedLines(board *workitem.Board, it *workitem.Item) []string {
	text := addedText(board, it.Elsewhere)
	if text == "" {
		return nil
	}
	return append([]string{"", workitem.InTool(it.Elsewhere.Tool) + " beside the description, and changed only there:"}, workItemBlock(text)...)
}

// changedElsewhere says of a comment that it was changed, or deleted, where it
// was written.
func changedElsewhere(one *workitem.Comment) string {
	if one.Theirs == nil || one.ChangedAt.IsZero() {
		return ""
	}
	in, at := workitem.InTool(one.Theirs.Tool), one.ChangedAt.UTC().Format(workItemStamp)
	switch {
	case one.Theirs.Deleted && one.Theirs.Tool == "jira":
		// Jira answers for both as if there were none.
		return "deleted " + in + ", or only some may read it there, " + at
	case one.Theirs.Deleted:
		return "deleted " + in + " " + at
	}
	return "changed " + in + " " + at
}

// assignedLine is whom a work item is assigned to, with a word for somebody who
// is not here yet.
func assignedLine(board *workitem.Board, it *workitem.Item) string {
	line := labelLine(it.Assignee)
	if who := board.Person(it.AssigneeID); who != nil && who.NotHere {
		line += " (from " + toolOf(who) + ", not on this board yet)"
	}
	return line
}

// elsewhereText is all of it as one text, for the page.
func elsewhereText(board *workitem.Board, cards workitem.Cards, it *workitem.Item) string {
	lines := elsewhereLines(board, cards, it)
	for i, l := range lines {
		lines[i] = strings.TrimSpace(l)
	}
	return strings.TrimSpace(strings.Join(lines, "\n") + "\n\n" + addedText(board, it.Elsewhere))
}
