package workitem

import (
	"cmp"
	"slices"

	"github.com/appshapes/brigade/internal/protocol"
)

// A note is a comment that is for somebody (work item 639, ADR 0087): it
// stands on their Home in the board's app until they put it away or answer.
// The board holds whom it is for and whether it was answered. Who opened it
// and who put it away is a person's own, and no file of the board has it.

// IsNote reports whether the comment is for somebody.
func (c *Comment) IsNote() bool { return c.For != "" || c.ForID != "" }

// IsFor reports whether the note is for m, by the person's id where both have
// one and by the label otherwise.
func (c *Comment) IsFor(m Member) bool {
	return c.IsNote() && isMember(c.isFor().Label, c.ForID, m)
}

// IsOwn reports whether the note is for whoever wrote it.
func (c *Comment) IsOwn() bool {
	return c.IsNote() && c.isBy(c.isFor())
}

// isFor is whom the note is for, by the label they go by. Somebody who is not
// here yet goes by none: whoever joins under their name is somebody else.
func (c *Comment) isFor() Member {
	if c.forNotHere {
		return Member{ID: c.ForID}
	}
	return Member{ID: c.ForID, Label: cmp.Or(c.forLabel, c.For)}
}

// isBy reports whether m wrote the comment here. Nobody here wrote one that
// is from another tool, whatever its name.
func (c *Comment) isBy(m Member) bool {
	return c.Theirs == nil && isMember(cmp.Or(c.byLabel, c.By), c.ByID, m)
}

// isMember reports whether a label and an id of the board are m's.
func isMember(label, id string, m Member) bool {
	if id != "" && m.ID != "" {
		return id == m.ID
	}
	return label != "" && SameMember(label, m.Label)
}

// maxNotesAnswered is how many notes one comment answers.
const maxNotesAnswered = 100

// readNotes says of each note whether the person it is for has answered it:
// whether a comment of theirs names it. A comment names the notes that its
// writer had before them, so one that comes late, from a machine that was
// offline, is not answered by what was written without it. The app names them
// for a comment by the person's own hand, but for the notes they wrote to
// themselves: they are the one who comments there next, and those would be gone
// without a word. A session names them only when its user has answered in
// words, because all of a member's sessions write in their name.
func readNotes(comments []Comment) {
	for i := range comments {
		n := &comments[i]
		if !n.IsNote() {
			continue
		}
		who := n.isFor()
		n.Answered = slices.ContainsFunc(comments, func(c Comment) bool {
			return slices.Contains(c.Answers, n.Version) && c.isBy(who)
		})
	}
}

// NotesFor is the notes on the item that are for m and not answered.
func (it *Item) NotesFor(m Member) []Comment {
	var out []Comment
	for i := range it.Comments {
		if c := &it.Comments[i]; c.IsFor(m) && !c.Answered {
			out = append(out, *c)
		}
	}
	return out
}

// sanitizeNote brings what a change says of whom its comment is for into the
// forms the board holds. Without a comment there is nothing to be for anybody.
func (c *Change) sanitizeNote() {
	c.For, c.ForID = protocol.SanitizeLabel(Line(c.For)), personID(c.ForID)
	c.Answers = named(c.Answers, maxNotesAnswered)
	if c.Comment == "" {
		c.For, c.ForID, c.Answers = "", "", nil
	}
}

// comment is the comment that a change of a work item carries.
func (b *Board) comment(c *Change, by, byID string) Comment {
	said := Comment{At: c.At, By: by, ByID: byID, Session: c.Session, Text: c.Comment, For: c.For, ForID: c.ForID, Answers: c.Answers, Theirs: c.Theirs, byLabel: b.LabelNow(by, byID)}
	if !said.IsNote() {
		return said
	}
	said.Version = c.version()
	if b.people != nil {
		said.For, said.ForID, _ = b.people.who(c.For, c.ForID, c.At)
		said.forLabel, said.forNotHere = b.LabelNow(said.For, said.ForID), b.NotHereYet(Member{ID: said.ForID}) != nil
	}
	return said
}
