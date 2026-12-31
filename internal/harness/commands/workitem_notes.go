package commands

import (
	"slices"
	"strings"
	"time"

	"github.com/appshapes/brigade/internal/harness/digest"
	"github.com/appshapes/brigade/internal/harness/state"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// A comment that is for somebody (work item 639, ADR 0087): `brigade work-item
// comment <number> --for <label>` writes it and tells the person as a question
// is told; `--answers` says that a comment is the answer of this session's user.

const (
	// notesInADay is how many comments one person is given in a day. It holds
	// back a session that means well: two machines do not know of each other's
	// yet, and any machine can write any file.
	notesInADay = 10
	// noteSentChars is how much of a comment goes out; the board has all of it.
	noteSentChars = 3000

	// ReasonNotesInADay and ReasonNoSuchMember are details.reason values.
	ReasonNotesInADay  = "too_many_in_a_day"
	ReasonNoSuchMember = "no_such_member"
	// ReasonManyMembers is a name that several people of the board go by.
	ReasonManyMembers = "several_members"

	workItemNoteRead = "the whole team can read it, as it can every comment"
)

// workItemNoteResult is what the --json result says of a comment that is for
// somebody: whom, and how they were told or why they were not.
type workItemNoteResult struct {
	For     string        `json:"for"`
	ForID   string        `json:"for_id,omitzero"`
	Own     bool          `json:"own,omitzero"`
	Sent    *decisionSent `json:"sent,omitzero"`
	NotSent string        `json:"not_sent,omitzero"`
}

// selfOn is this session's member as the board has them: a person who was
// joined into another is that one.
func selfOn(board *workitem.Board, who workitem.Author) workitem.Member {
	self := workitem.Member{ID: who.ID, Label: who.Member}
	if p := board.Person(who.ID); p != nil {
		self.ID = p.ID
	}
	return self
}

// noteFor is whom --for names on the board, and whether that is this
// session's own member.
func (inv Invocation) noteFor(ask *workItemAsk, board *workitem.Board, who workitem.Author) (workitem.Member, bool, error) {
	self := selfOn(board, who)
	refuse := func(reason, message string) (workitem.Member, bool, error) {
		return workitem.Member{}, false, &protocol.Error{Code: protocol.CodeInvalidInput, Message: message + "; nothing was written", Details: map[string]string{"field": "for", "reason": reason}}
	}
	me := strings.EqualFold(ask.noteFor, givenByMe)
	if me {
		if self.Label == "" {
			return refuse(ReasonLabelNeeded, "this session has no roster label, so --for me names nobody")
		}
		ask.noteFor = self.Label
	}
	to := workitem.Member{Label: ask.noteFor}
	if len(board.People()) > 0 {
		// A board that knows its people: a name of none of them would stand on
		// nobody's Home, and nobody would hear of it.
		ids := board.Called(ask.noteFor)
		if me && board.Person(self.ID) != nil {
			ids = []string{self.ID}
		}
		switch len(ids) {
		case 0:
			if err := oneOfAlike(board, ask.noteFor, "for"); err != nil {
				return workitem.Member{}, false, err
			}
			return refuse(ReasonNoSuchMember, "nobody on the board goes by that name: name a person as brigade board people prints them")
		case 1:
		default:
			if !slices.Contains(ids, self.ID) || !workitem.SameMember(to.Label, self.Label) {
				return refuse(ReasonManyMembers, "several people on the board go by that name: name the person by another of their labels, as brigade board people prints them")
			}
			ids = []string{self.ID}
		}
		to = workItemMember(&workItemAsk{to: ask.noteFor, toID: ids[0]}, board)
	}
	own := to.ID != "" && to.ID == self.ID || (to.ID == "" || self.ID == "") && workitem.SameMember(to.Label, self.Label)
	// What they leave for themselves is no flood, and counts for nothing.
	if !own && notesSince(board, to, inv.Deps.now().Add(-24*time.Hour)) >= notesInADay {
		return refuse(ReasonNotesInADay, labelLine(to.Label)+" was given "+itoa(notesInADay)+" comments by others in the last 24 hours, which is as many as a person is given in a day: say it in a comment that is for nobody, or tell your user")
	}
	return to, own, nil
}

// notesSince is how many comments that others wrote for a person the board has
// since a time.
func notesSince(board *workitem.Board, to workitem.Member, since time.Time) int {
	count := 0
	for _, it := range board.Items {
		for i := range it.Comments {
			if c := &it.Comments[i]; c.IsFor(to) && !c.IsOwn() && c.At.After(since) {
				count++
			}
		}
	}
	return count
}

// noteStanding is the line of a comment by a session that is no answer, on a
// work item where a comment for its own member is not answered; "" for none.
func noteStanding(it *workitem.Item, self workitem.Member) string {
	n := len(it.NotesFor(self))
	if n == 0 {
		return ""
	}
	what := "a comment for you stands here and is not answered"
	if n > 1 {
		what = itoa(n) + " comments for you stand here and are not answered"
	}
	return what + ": this one leaves that as it is (--answers, only when your user has answered in words)"
}

// tellNote sends a comment to the person it is for, whom the command was
// given by that name, the way a question is sent (sendDecision), and says how,
// or why nobody was told. The comment is on the board already, so a send that
// fails is no error of the command.
func (inv Invocation) tellNote(it *workitem.Item, board *workitem.Board, to workitem.Member, named string, who workitem.Author, text string, reach boardReach) (*decisionSent, string) {
	return inv.teller(board).tell(to, named, func(route digest.Delivery) (string, string) { return noteMessage(it, who, text, route, reach) })
}

// noteMessage is a comment as it travels.
func noteMessage(it *workitem.Item, who workitem.Author, text string, route digest.Delivery, reach boardReach) (body, summary string) {
	name := itoa(it.Number) + " " + workItemText(it.Title)
	sent := protocol.TruncateRunes(text, noteSentChars)
	if sent != text {
		sent += "\n\n(The rest is on the work item.)"
	}
	summary = "A comment for you on work item " + name
	body = labelLine(who.Member) + " wrote a comment for you on work item " + name + ":\n\n" + sent
	if reach.home {
		body += "\n\nIt stands on your Home of the board until you put it away or answer there."
	}
	if route.How == state.SentSession {
		body = "For the person whose session this is, not for the session: tell them, and answer nothing in their place.\n\n" + body
		if !reach.alone {
			body += "\n\nbrigade work-item show " + itoa(it.Number) + " prints it."
		}
	} else {
		body = "to: " + route.To + "\n\n" + body
	}
	return body, protocol.TruncateRunes(summary, protocol.MaxSummaryChars)
}

// noteLines says how the person was told of a comment that is for them.
func noteLines(n *workItemNoteResult, reach boardReach) []string {
	lines := []string{"for you: it stands on your own Home of the board until you put it away; nothing was sent"}
	if !n.Own {
		lines = noteForLines(n, reach.home)
	} else if !reach.home {
		lines = []string{"for you: the work item says so; nothing was sent, and this team's board has no Home for it to stand on"}
	}
	if reach.alone {
		// The first line of the command says who sees the board: nobody.
		return lines
	}
	return append(lines, workItemNoteRead)
}

func noteForLines(n *workItemNoteResult, home bool) []string {
	name := labelLine(n.For)
	line := "for: " + name + ", on whose Home of the board it stands until they put it away or answer"
	if !home {
		line = "for: " + name + ", as the work item says"
	}
	return []string{line, toldLine(name, n.Sent, n.NotSent)}
}
