package commands

import (
	"slices"
	"strings"

	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// The refusals of `onto` (work item 762): no board of that name, or two; and
// a work item that has its card there already.
const (
	ReasonNoSuchBoard = "no_such_board"
	ReasonHasACard    = "has_a_card"
)

// workItemOntoNone is the word for a work item that stays here alone.
const workItemOntoNone = "none"

// boardsThere is the boards in other tools that work items here came from,
// each once and by the name it has now, in the order of their names. One that
// the team let go of is not among them.
func boardsThere(board *workitem.Board) []workitem.GoesTo {
	var all []workitem.GoesTo
	for _, it := range board.Items {
		e := it.Elsewhere
		if e == nil || e.BoardID == "" || e.Stands != workitem.ElsewhereOpen {
			continue
		}
		if !slices.ContainsFunc(all, func(had workitem.GoesTo) bool { return had.BoardID == e.BoardID }) {
			all = append(all, workitem.GoesTo{Board: e.Board, BoardID: e.BoardID})
		}
	}
	slices.SortFunc(all, func(a, b workitem.GoesTo) int {
		if by := strings.Compare(strings.ToLower(a.Board), strings.ToLower(b.Board)); by != 0 {
			return by
		}
		return strings.Compare(a.BoardID, b.BoardID)
	})
	return all
}

// workItemOnto is the board that `name` names, by its name or its id there,
// or the word that the work item stays here alone.
func workItemOnto(board *workitem.Board, name string) (*workitem.GoesTo, error) {
	if name == workItemOntoNone {
		return &workitem.GoesTo{}, nil
	}
	all := boardsThere(board)
	var found []workitem.GoesTo
	for _, one := range all {
		if one.BoardID == name {
			return &one, nil
		}
		if strings.EqualFold(one.Board, name) {
			found = append(found, one)
		}
	}
	if len(found) == 1 {
		return &found[0], nil
	}
	message := "no work item here is on a board of that name in another tool"
	details := map[string]string{"field": "board", "reason": ReasonNoSuchBoard}
	if len(found) > 1 {
		details[detailFound] = itoa(len(found))
		message, all = "more than one board has that name: name it by its id", found
	}
	if len(all) == 0 {
		message += ", and none is on any"
	} else {
		names := make([]string, len(all))
		for i, one := range all {
			names[i] = workItemText(one.Board) + " (" + one.BoardID + ")"
		}
		message += "; the boards are " + strings.Join(names, ", ")
	}
	return nil, &protocol.Error{Code: protocol.CodeNotFound, Message: message, Details: details}
}

// workItemThere is the listing's --onto: the work items whose card is on the
// board of that name or id in another tool, or was when the team let go of it,
// and with none those that are only here. Two boards of one name are both
// meant, because their work reads alike here. A name that no work item has is
// refused, so that a slip is not told as "there is none".
func workItemThere(board *workitem.Board, name string) (func(*workitem.Item) bool, error) {
	switch name {
	case "":
		return func(*workitem.Item) bool { return true }, nil
	case workItemOntoNone:
		return func(it *workitem.Item) bool { return it.Elsewhere == nil || it.Elsewhere.Board == "" }, nil
	}
	is := func(it *workitem.Item) bool {
		e := it.Elsewhere
		return e != nil && e.Board != "" && (e.BoardID == name || strings.EqualFold(e.Board, name))
	}
	if slices.ContainsFunc(board.Items, is) {
		return is, nil
	}
	var names []string
	for _, it := range board.Items {
		if e := it.Elsewhere; e != nil && e.Board != "" && !slices.Contains(names, workItemText(e.Board)) {
			names = append(names, workItemText(e.Board))
		}
	}
	message := "no work item here is from a board of that name in another tool, and none is from any"
	if len(names) > 0 {
		slices.Sort(names)
		message = "no work item here is from a board of that name in another tool; there is work from " + strings.Join(names, ", ")
	}
	return nil, &protocol.Error{Code: protocol.CodeNotFound, Message: message, Details: map[string]string{"field": "onto", "reason": ReasonNoSuchBoard}}
}

// ontoLater says when the card is there, and that the work item's files go
// along: a session cannot see what the owners allowed.
func ontoLater(to *workitem.GoesTo, files int) []string {
	lines := []string{"the team's server makes its card on " + workItemText(to.Board) + " now; if no owner of the team lets changes go there yet, it makes none: say this again once one does"}
	if files > 0 {
		lines = append(lines, "where an owner of the team lets files go there, all files of this work item go onto the card too, "+itoa(files)+" now, and everybody who can read that board can open them")
	}
	return lines
}

// workItemOntoAsked is what `onto` writes: nothing when that was said
// already, but for a board, which is a word that can have come before the
// owner's. A roadmap item goes on no board there, and one that has its card
// there is not taken off it from here.
func workItemOntoAsked(ask *workItemAsk, board *workitem.Board, it *workitem.Item, name string) (set *workitem.Fields, done, same string, more []string, err error) {
	refuse := func(reason, message string) error {
		return &protocol.Error{Code: protocol.CodeInvalidInput, Message: itoa(it.Number) + message, Details: map[string]string{"field": "number", "reason": reason}}
	}
	if it.IsRoadmap() {
		return nil, "", "", nil, refuse(ReasonIsRoadmapItem, " is a roadmap item, and only a work item goes on a board in another tool")
	}
	if e := it.Elsewhere; e != nil {
		on := workitem.InTool(e.Tool)
		return nil, "", "", nil, refuse(ReasonHasACard, " has its card "+on+" already: what becomes of that is said "+on)
	}
	to, err := workItemOnto(board, ask.onto)
	if err != nil {
		return nil, "", "", nil, err
	}
	if !to.OnlyHere() || !it.GoesTo.OnlyHere() {
		set = &workitem.Fields{GoesTo: to}
	}
	if to.OnlyHere() {
		return set, "stays here alone: " + name, "unchanged: " + name + " stays here alone already", nil, nil
	}
	return set, "goes on " + workItemText(to.Board) + " too: " + name, "", ontoLater(to, len(it.Files)), nil
}

// ontoWords is show's line of it, "" for one of which nobody said anything
// or that has its card.
func ontoWords(it *workitem.Item) string {
	switch {
	case it.GoesTo == nil || it.Elsewhere != nil || it.IsRoadmap():
		return ""
	case it.GoesTo.OnlyHere():
		return "stays here alone: yes"
	}
	return "meant for: " + workItemText(it.GoesTo.Board) + ", and has no card there yet"
}
