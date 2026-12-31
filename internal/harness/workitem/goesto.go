// goesto.go is what somebody here says of whether a work item that was made
// here is to have a card on a board in another tool (work item 762). It is a
// word on the board like any other and moves nothing by itself: the server
// makes the card, and only on a board that an owner of the team said yes to.
package workitem

// GoesTo names the board, by its id there and the name it had when it was
// said. One with neither says that the item stays here alone. A change
// without one says nothing, and then what the team chose for new work holds.
type GoesTo struct {
	Board   string `json:"board,omitzero"`
	BoardID string `json:"board_id,omitzero"`
}

// OnlyHere reports whether it says that the item stays here alone.
func (g *GoesTo) OnlyHere() bool { return g != nil && g.BoardID == "" }

// clean is what can be used of g: nil for one that names a board without an
// id that can be one, which must not read as the word to stay here.
func (g *GoesTo) clean() *GoesTo {
	if g == nil || *g == (GoesTo{}) {
		return g
	}
	if g.BoardID = elsewhereID(g.BoardID); g.BoardID == "" {
		return nil
	}
	g.Board = elsewhereName(g.Board)
	return g
}

// applyGoesTo sets it, and says so. A board is said again each time: the word
// counts from the owner's yes on, so one from before it has to be repeated.
func (f *Fields) applyGoesTo(it *Item) []string {
	if f.GoesTo == nil || it.GoesTo.OnlyHere() && f.GoesTo.OnlyHere() {
		return nil
	}
	it.GoesTo = f.GoesTo
	switch {
	case it.GoesTo.OnlyHere():
		return []string{"said that it stays here alone"}
	case it.GoesTo.Board == "":
		return []string{"put it on a board elsewhere too"}
	}
	return []string{"put it on the board " + it.GoesTo.Board + " too"}
}
