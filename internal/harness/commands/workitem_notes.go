package commands

import (
	"context"
	"errors"
	"io/fs"
	"slices"
	"strings"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/harness/adapterclient"
	"github.com/appshapes/brigade/internal/harness/digest"
	"github.com/appshapes/brigade/internal/harness/state"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// A comment that is for somebody (work item 639, ADR 0086): `brigade work-item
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
	if notesSince(board, to, inv.Deps.now().Add(-24*time.Hour)) >= notesInADay {
		return refuse(ReasonNotesInADay, labelLine(to.Label)+" was given "+itoa(notesInADay)+" comments in the last 24 hours, which is as many as a person is given in a day: say it in a comment that is for nobody, or tell your user")
	}
	return to, own, nil
}

// notesSince is how many comments for a person the board has since a time.
func notesSince(board *workitem.Board, to workitem.Member, since time.Time) int {
	count := 0
	for _, it := range board.Items {
		for i := range it.Comments {
			if c := &it.Comments[i]; c.IsFor(to) && c.At.After(since) {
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

// tellNote sends a comment to the person it is for, the way a question is
// sent (sendDecision), and says how, or why nobody was told. The comment is
// on the board already, so a send that fails is no error of the command.
func (inv Invocation) tellNote(it *workitem.Item, board *workitem.Board, to workitem.Member, who workitem.Author, text string, home bool) (*decisionSent, string) {
	t, err := inv.resolveSession("")
	if err != nil {
		inv.logger().Warn("work-item: the comment was not sent", log.Err(err))
		return nil, "the send failed (" + string(codeOf(err)) + ")"
	}
	list, err := callWithin(RosterTimeout, func(ctx context.Context) (*adapterclient.ListResult, error) { return t.client.ListSessions(ctx, false) })
	if err != nil {
		inv.logger().Warn("work-item: the roster could not be read", log.Err(err))
		return nil, "the roster could not be read (" + string(codeOf(err)) + ")"
	}
	// The person by the name that was given, and by each label of theirs.
	names := []string{to.Label}
	if p := board.Person(to.ID); p != nil {
		for _, l := range slices.Backward(p.Labels) {
			if l.SharedFrom.IsZero() && !slices.ContainsFunc(names, func(had string) bool { return workitem.SameMember(had, l.Label) }) {
				names = append(names, l.Label)
			}
		}
	}
	var recipients []string
	if t.session.StateFolder != "" {
		reports, err := state.ReadReports(t.session.StateFolder)
		if err != nil && !errors.Is(err, fs.ErrNotExist) {
			inv.logger().Warn("work-item: reports.json unreadable; the comment goes to the person's session", log.Err(err))
		}
		for _, name := range names {
			if reports == nil || recipients != nil {
				break
			}
			if sub := reports.Subscriber(name); sub != nil {
				recipients = sub.Recipients
			}
		}
	}
	route, ok := digest.PickRoute(recipients, "", list.Sessions)
	why := "they have not subscribed, and have no session that can receive a message"
	for _, name := range names {
		if ok {
			break
		}
		pick, err := resolveMember(name, list.Sessions)
		if err == nil {
			route, ok = digest.PickRoute(nil, pick.session.SessionID, list.Sessions)
		} else if isReason(err, "ambiguous") {
			why = "the label names more than one member, and nobody was picked"
		}
	}
	if !ok {
		return nil, why
	}
	body, summary := noteMessage(it, who, text, route, home)
	return inv.sendAlong(t, route, body, summary)
}

// noteMessage is a comment as it travels; home is whether the team's board has
// an app, and so a Home.
func noteMessage(it *workitem.Item, who workitem.Author, text string, route digest.Delivery, home bool) (body, summary string) {
	name := itoa(it.Number) + " " + workItemText(it.Title)
	sent := protocol.TruncateRunes(text, noteSentChars)
	if sent != text {
		sent += "\n\n(The rest is on the work item.)"
	}
	summary = "A comment for you on work item " + name
	body = labelLine(who.Member) + " wrote a comment for you on work item " + name + ":\n\n" + sent
	if home {
		body += "\n\nIt stands on your Home of the board until you put it away or answer there."
	}
	if route.How == state.SentSession {
		body = "For the person whose session this is, not for the session: tell them, and answer nothing in their place.\n\n" + body + "\n\nbrigade work-item show " + itoa(it.Number) + " prints it."
	} else {
		body = "to: " + route.To + "\n\n" + body
	}
	return body, protocol.TruncateRunes(summary, protocol.MaxSummaryChars)
}

// noteLines says how the person was told of a comment that is for them.
func noteLines(n *workItemNoteResult, home bool) []string {
	name := labelLine(n.For)
	if n.Own && !home {
		return []string{"for you: the work item says so; nothing was sent, and this team's board has no Home for it to stand on", workItemNoteRead}
	}
	if n.Own {
		return []string{"for you: it stands on your own Home of the board until you put it away; nothing was sent", workItemNoteRead}
	}
	line := "for: " + name + ", on whose Home of the board it stands until they put it away or answer"
	if !home {
		line = "for: " + name + ", as the work item says"
	}
	switch {
	case n.Sent != nil && n.Sent.How == state.SentSession:
		return []string{line, "told: " + name + " at their session " + shortSession(n.Sent.SessionID) + " as a team message (not subscribed, or no gateway of their recipients on the roster), message " + idLine(n.Sent.MessageID), workItemNoteRead}
	case n.Sent != nil:
		return []string{line, "told: " + name + " at " + n.Sent.To + " through the " + n.Sent.How + " gateway, message " + idLine(n.Sent.MessageID), workItemNoteRead}
	}
	return []string{line, "nobody was told: " + n.NotSent, workItemNoteRead}
}
