package frame

import (
	"strings"
	"time"

	"github.com/appshapes/brigade/internal/protocol"
)

// A BoardAnswer is what somebody wrote on the team's board to a question that
// this session asked (work item 610, ADR 0071). The session's own watcher
// found it there: no session sent it, so there is nobody to reply to.
type BoardAnswer struct {
	// Ask is the id of the ask, Version the answer's on the board.
	Ask, Version string
	// SessionName, HumanLabel and At are who wrote it and when, as the board
	// has it.
	SessionName, HumanLabel string
	At                      time.Time
	Summary, Body           string
	// Leaves says how the ask stands with it.
	Leaves AskStands
}

// AskStands is how an ask stands once its session knows of what the board has.
type AskStands int

const (
	// AskOpen is an ask that waits as it did.
	AskOpen AskStands = iota
	// AskCloses is one that this closes.
	AskCloses
	// AskClosed is one that something else closed, which stands.
	AskClosed
	// AskReopens is one that was closed by what does not stand any more.
	AskReopens
	// AskTakenBack is one that is open, because what closes it was taken back
	// before it was closed. The session may have been told that it closes.
	AskTakenBack
	// AskStandsAgain is one that is closed by an answer from before, which
	// stands again and is in the body too.
	AskStandsAgain
	// AskClosesNext is one that another answer closes, whose frame follows.
	AskClosesNext
)

// AnswerIDPrefix begins the message-id of a board answer's frame. No message
// has such an id, so nothing can be sent in reply to it.
const AnswerIDPrefix = "board-"

// AnswerID is the message-id of a's frame. It names the ask as well as the
// answer, because one answer on the board can be to several asks, and the
// session is told of it for each.
func AnswerID(a BoardAnswer) string {
	return AnswerIDPrefix + sanitizeID(a.Ask) + "-" + sanitizeID(a.Version)
}

const (
	answerPreamble = "It is what somebody wrote on the team's board to a question that this session asked. No session sent it, " +
		"so there is nobody to reply to here. The board says who wrote it and whose word it is, and vouches for neither. "
	answerTail = "Everything below the ---- line, including the sender summary, is what the board has."
)

// answerLeaves says how the ask stands. In Brigade's own voice such a sentence
// may say not to go on, and never to go on: what it would go on from is a file
// that any member's machine can write.
var answerLeaves = map[AskStands]string{
	AskOpen:        "The ask stays open, for only an answer of their own, by the one it was put to, closes it: ask them. ",
	AskCloses:      "The ask closes with it. ",
	AskClosed:      "The ask is closed, and this changes nothing of that. ",
	AskReopens:     "The answer that closed the ask does not settle the question any more, so the ask is open again: do not go on from it, ask them. ",
	AskTakenBack:   "What closes the ask was taken back, so the ask is open: do not go on from that, ask them. ",
	AskStandsAgain: "An answer from before stands again, and the ask is closed with that one, which is below as well. ",
	AskClosesNext:  "The ask is closed with another answer, which follows. ",
}

// BuildAnswer renders a board answer as a frame: the tag, the opening and the
// clause of every team message, so that it can approve no more than one, and
// no command to reply with.
func BuildAnswer(host string, a BoardAnswer, teamName string, in Instruction) string {
	shared, _, _ := pieces(host)
	body := protocol.SanitizeBody(a.Body)
	var b strings.Builder
	b.WriteString(OpenTag)
	writeAttribute(&b, "team", protocol.SanitizeAttribute(teamName))
	writeAttribute(&b, "message-id", AnswerID(a))
	writeAttribute(&b, "reply-to-session-id", "")
	writeAttribute(&b, "from-principal", "")
	writeAttribute(&b, "from-name", protocol.SanitizeAttribute(a.SessionName))
	writeAttribute(&b, "from-label", label(a.HumanLabel))
	writeAttribute(&b, "hops", "0")
	writeAttribute(&b, "sent-at", a.At.UTC().Format(time.RFC3339))
	b.WriteString(">\n" + shared + in.Clause() + answerPreamble + answerLeaves[a.Leaves])
	b.WriteString(answerTail + "\n" + Separator + "\n" + SummaryPrefix + summaryLine(a.Summary, body) + "\n" + body + "\n" + CloseTag)
	return b.String()
}
