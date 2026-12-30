package commands

import (
	"regexp"

	"github.com/appshapes/brigade/internal/harness/workitem"
)

// renumberedWords is how the history says that a work item got another
// number, and nothing beside it (workitem.Item's history).
var renumberedWords = regexp.MustCompile(`^renumbered from (\d+) to (\d+)$`)

// numberSaid is the line of the history for a number that the server gave
// by itself (work item 779), in the words of numberSaid in
// server/app/src/core/in-step.ts, and empty for any other line. Such a
// change names nobody: what was made here under a number of the cards, on a
// machine that did not know of their board, has another, or a card has its
// own again.
func numberSaid(board *workitem.Board, e workitem.Event) string {
	is := renumberedWords.FindStringSubmatch(e.What)
	if is == nil || e.By != "" || e.Theirs != nil && !e.Theirs.Old {
		return ""
	}
	if e.Theirs != nil {
		return "Brigade renumbered from " + is[1] + " to its card's number on " + workitem.ToolName(e.Theirs.Tool) + ", " + is[2]
	}
	for _, it := range board.Items {
		if it.Elsewhere != nil {
			return "Brigade renumbered from " + is[1] + ", a number for cards on " + workitem.ToolName(it.Elsewhere.Tool) + ", to " + is[2]
		}
	}
	return ""
}
