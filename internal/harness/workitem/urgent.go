// urgent.go is the mark "Urgent" of a work item (work item 677, ADR 0088):
// it is on or off, with no steps between, and it moves nothing in a list.
package workitem

// Urgent reports whether the item is urgent now: a work item that is marked
// so and has not ended. The mark itself stays, so work that is reopened, or
// leaves the list for finished work, is urgent again. A roadmap item takes
// none, whatever a change says of it.
func (b *Board) Urgent(it *Item) bool {
	if !it.Urgent || it.IsRoadmap() {
		return false
	}
	stands := b.Stands(it)
	return stands == StandsOnLists || stands == StateLater
}

// applyUrgent puts the mark on or takes it off, and says so.
func (f *Fields) applyUrgent(it *Item) []string {
	if f.Urgent == nil || *f.Urgent == it.Urgent {
		return nil
	}
	it.Urgent = *f.Urgent
	if it.Urgent {
		return []string{"marked this urgent"}
	}
	return []string{"took the mark Urgent off"}
}
