// roadmap.go is the board's roadmap (work item 404, ADR 0027): the pieces
// of intent larger than one work item, in an order, each with the work
// items that carry it.
//
// A roadmap item is a work item of another kind. It has a number of the
// board's one sequence, a title, a description, comments and a
// history, and every change of it is a change of a work item: only its
// Kind says what it is. It is in no list (work item 579, ADR 0070): where it
// is on the roadmap is read from the work under it (Board.Part). One that was
// made before that has a list still, which says that it is done, or put off,
// as a work item's does, until a change says its state; from then on it has none. A work item is under one roadmap item at most, by
// its Roadmap field, which holds that item's id. Roadmap items do not
// nest: one that carries a Roadmap of its own is read as under none.
//
// The order is kept as the lists' order is. One change under `roadmap/`
// names the roadmap items, all of them and in order, and the last such
// change is the order. So two machines that reorder at once end with the
// later of the two orders, and the other is still in the folder. A
// roadmap item the order does not name follows the ones it names, by
// number: one added on another machine meanwhile is never lost. An id in
// the order that is no open roadmap item of the board is passed over.
//
// A reader from before all this knows neither field and never reads the
// directory: it shows a roadmap item as one more work item in its list.

package workitem

import (
	"cmp"
	"slices"
)

// KindRoadmap is the Kind of a roadmap item.
const KindRoadmap = "roadmap"

// MaxRoadmap caps the roadmap items one change of the order names.
const MaxRoadmap = 500

// IsRoadmap reports whether the item is a roadmap item.
func (it *Item) IsRoadmap() bool { return it.Kind == KindRoadmap }

// cleanOrder is the ids a change of the roadmap read from the folder
// names: each one that can be an id, a repeat dropped, at most MaxRoadmap.
func cleanOrder(ids []string) []string {
	if len(ids) == 0 {
		return nil
	}
	out := make([]string, 0, min(len(ids), MaxRoadmap))
	for _, id := range ids {
		if !ValidID(id) || len(out) >= MaxRoadmap || slices.Contains(out, id) {
			continue
		}
		out = append(out, id)
	}
	return out
}

// The parts of the roadmap, in the order they are shown.
const (
	PartSettle = "settle"
	PartNow    = "now"
	PartNext   = "next"
	PartLater  = "later"
)

// Part is the part of the roadmap an item is in, "" for one that is no
// roadmap item or has ended. Nobody says it: put off is later; one that has
// work under it of which nothing is left on the lists is to be settled,
// because somebody has to say whether it ended; one with a work item in
// progress is now; and every other is next, in the roadmap's order.
func (b *Board) Part(it *Item) string { return b.parts[it.ID] }

func (b *Board) readParts() map[string]string {
	parts := map[string]string{}
	for _, it := range b.Items {
		if !it.IsRoadmap() {
			continue
		}
		switch b.Stands(it) {
		case StandsOnLists:
			parts[it.ID] = ""
		case StateLater:
			parts[it.ID] = PartLater
		}
	}
	for _, it := range b.Items {
		part, ok := parts[it.Roadmap]
		if !ok || it.IsRoadmap() || part == PartLater || part == PartNow {
			continue
		}
		switch {
		case b.Stands(it) != StandsOnLists:
			parts[it.Roadmap] = cmp.Or(part, PartSettle)
		case b.InProgress(it.List):
			parts[it.Roadmap] = PartNow
		default:
			parts[it.Roadmap] = PartNext
		}
	}
	for id, part := range parts {
		parts[id] = cmp.Or(part, PartNext)
	}
	return parts
}

// Order is the ids the latest change of the roadmap names, in its order,
// as the folder holds them: what a carried board must still read as.
func (b *Board) Order() []string { return slices.Clone(b.order) }

// EndedRoadmapItems is the board's roadmap items that ended, by number:
// off the roadmap until one is reopened.
func (b *Board) EndedRoadmapItems() []*Item {
	var out []*Item
	for _, it := range b.Items {
		if it.IsRoadmap() && it.Ended() {
			out = append(out, it)
		}
	}
	return out
}

// RoadmapItems is the board's roadmap items that have not ended, the ones
// put off among them, in order: those the latest order names, as it names
// them, then every other by number.
func (b *Board) RoadmapItems() []*Item {
	var out []*Item
	for _, id := range b.order {
		if it := b.ByID(id); it != nil && it.IsRoadmap() && !it.Ended() {
			out = append(out, it)
		}
	}
	named := len(out)
	// Items is by number already.
	for _, it := range b.Items {
		if it.IsRoadmap() && !it.Ended() && !slices.Contains(out[:named], it) {
			out = append(out, it)
		}
	}
	return out
}

// RoadmapOf is the roadmap item the work item is under: nil for a work
// item under none, for one whose roadmap item this board does not hold or
// holds as something else, and for a roadmap item, which is under none.
func (b *Board) RoadmapOf(it *Item) *Item {
	if it.IsRoadmap() || it.Roadmap == "" {
		return nil
	}
	if r := b.ByID(it.Roadmap); r != nil && r.IsRoadmap() {
		return r
	}
	return nil
}

// Under is the work items under the roadmap item with that id, by number,
// the ones that ended too.
func (b *Board) Under(id string) []*Item {
	var out []*Item
	for _, it := range b.Items {
		if !it.IsRoadmap() && it.Roadmap == id {
			out = append(out, it)
		}
	}
	return out
}

// FinishedList is the board's list for finished work: the one whose key
// is `done`, or else the last list the board shows, which is what the
// package's skills tell a session to move finished work to. A list the
// team hid holds work set aside, never finished work, so a board whose
// lists are all hidden and none keyed `done` has no such list.
func (b *Board) FinishedList() (List, bool) {
	if l, ok := byKey(b.Lists, "done"); ok {
		return l, true
	}
	for i := len(b.Lists) - 1; i >= 0; i-- {
		if !b.Lists[i].Hidden {
			return b.Lists[i], true
		}
	}
	return List{}, false
}
