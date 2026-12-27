package commands

import (
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// workItemUrgentAsked is what `urgent` writes (work item 677, ADR 0088):
// nothing when the mark is as asked already. A roadmap item is refused.
func workItemUrgentAsked(ask *workItemAsk, board *workitem.Board, it *workitem.Item, name string) (set *workitem.Fields, done, same string, more []string, err error) {
	if it.IsRoadmap() {
		return nil, "", "", nil, &protocol.Error{
			Code:    protocol.CodeInvalidInput,
			Message: itoa(it.Number) + " is a roadmap item, and only a work item is urgent: mark the work under it (brigade work-item show " + itoa(it.Number) + " names it)",
			Details: map[string]string{"field": "number", "reason": ReasonIsRoadmapItem},
		}
	}
	urgent := !ask.not
	if urgent != it.Urgent {
		set = &workitem.Fields{Urgent: &urgent}
	}
	if !urgent {
		return set, "no longer urgent: " + name, "unchanged: " + name + " is not marked as urgent", nil, nil
	}
	if stands := board.Stands(it); stands != workitem.StandsOnLists && stands != workitem.StateLater {
		if stands == workitem.StateEnded {
			stands = "closed"
		}
		more = append(more, itoa(it.Number)+" is "+stands+": the mark shows once it is open again")
	}
	return set, "marked as urgent: " + name, "unchanged: " + name + " is already marked as urgent", more, nil
}
