// place.go is the order of the work items within a list, set by hand
// (work item 592, ADR 0064).
//
// Every work item stands at a point, a short text of `0` to `9` and `a`
// to `z`, and a list is read in the order of its work items' points. One
// that was never placed stands where its number puts it: a `5` and the
// number in nine digits. So a board nobody has ordered reads by number, a
// new work item comes last, and a work item can be put between two that
// were never placed. Placing one writes the point between its two
// neighbours as one change of that work item and touches no other.
//
// The work item's id follows its point in what a reader compares
// (Standing): one text of the two, never the one and then the other,
// because a new point is made between two such texts. Two machines that put two work items into one gap at the
// same moment take the same point, and the ids tell the two apart: both
// moves stand, every machine has the same order, and there is always a
// point between any two.
//
// A place names the list it is in and counts there alone. A move to
// another list writes none, so the work item stands by its number there,
// and is back in its place when it comes back.
//
// Points are compared byte by byte, and as digits in base 36 where a new
// one is made. Rust makes the same ones (server/crates/brigade-board).

package workitem

import (
	"errors"
	"fmt"
	"slices"
	"strings"
)

// A Place is where a work item was put by hand: the list, by its key, and
// the point in it. An empty At is no place: where its number puts it.
type Place struct {
	List string `json:"list"`
	At   string `json:"at"`
}

// pointHead is the least characters a point has, and what the point of a
// number has; pointStep what one has at the bottom, where nearly a million
// steps fit under the next number. MaxPoint is the most: over a thousand
// moves into one and the same gap.
const (
	pointHead = 10
	pointStep = 14
	MaxPoint  = 256
)

const pointDigits = "0123456789abcdefghijklmnopqrstuvwxyz"

func validPoint(at string) bool {
	return len(at) >= pointHead && len(at) <= MaxPoint && strings.Trim(at, pointDigits) == ""
}

// pointOf is where a number puts a work item.
func pointOf(number int) string { return fmt.Sprintf("5%09d", number) }

// Standing is the text a list is ordered by, compared byte by byte: no two
// work items have the same one.
func (it *Item) Standing() string { return it.standingIn(it.List) }

// standingIn is where the work item stands, or would, in the list with
// that key.
func (it *Item) standingIn(list string) string {
	if it.Place.At != "" && it.Place.List == list {
		return it.Place.At + it.ID
	}
	return pointOf(it.Number) + it.ID
}

// A Spot is where to put a work item: the first member that is set says
// it, and none of them is by its number.
type Spot struct {
	Top    bool `json:"top,omitzero"`
	Bottom bool `json:"bottom,omitzero"`
	// After and Before are the ids of work items of the list: directly
	// after the one or, when that is not in the list, directly before the
	// other.
	After  string `json:"after,omitzero"`
	Before string `json:"before,omitzero"`
	// Back is a Standing the work item had: that place again.
	Back string `json:"back,omitzero"`
}

// Why a work item cannot be put somewhere.
var (
	// ErrNoRoom is a gap that so many work items were put into that no
	// point within MaxPoint is left in it.
	ErrNoRoom = errors.New("workitem: there is no room left between the two neighbours")
	// ErrNeighboursGone is a Spot beside work items that are not in the
	// list.
	ErrNeighboursGone = errors.New("workitem: the neighbours are not in the list")
	// ErrNotItsPlace is a Back that never was the work item's.
	ErrNotItsPlace = errors.New("workitem: the work item cannot have had that place")
)

// Placed is the place that puts the work item at spot in the list with
// that key, or nil when it stands there, or would, without another one.
// The neighbours are the list's other work items, the closed ones too,
// so that the order is right in a listing of either; a roadmap item is
// none, because the roadmap has an order of its own.
func (b *Board) Placed(it *Item, list string, spot Spot) (*Place, error) {
	now := it.standingIn(list)
	if spot.Back != "" {
		at, its := strings.CutSuffix(spot.Back, it.ID)
		switch {
		case !its || !validPoint(at):
			return nil, ErrNotItsPlace
		case spot.Back == now:
			return nil, nil
		case at == pointOf(it.Number):
			at = ""
		}
		return &Place{List: list, At: at}, nil
	}
	if spot == (Spot{}) {
		if now == pointOf(it.Number)+it.ID {
			return nil, nil
		}
		return &Place{List: list}, nil
	}
	lo, hi, err := b.gap(it, list, spot)
	if err != nil {
		return nil, err
	}
	if now > lo && (hi == "" || now < hi) {
		return nil, nil
	}
	// An end goes on by one step, so that no number of moves there uses
	// the room up. The bottom is under the number the next work item gets,
	// so that a new one comes after it: its steps are the smaller ones.
	at := ""
	switch end := pointOf(b.NextNumber()); {
	case lo == "":
		at = step(hi, pointHead, -1)
	case hi == "" && lo < end:
		if at = step(lo, pointStep, 1); at >= end {
			at, hi = "", end
		}
	case hi == "":
		at = step(lo, pointHead, 1)
	}
	if at == "" {
		at = between(lo, hi)
	}
	if at == "" {
		return nil, ErrNoRoom
	}
	return &Place{List: list, At: at}, nil
}

// Crowded is the work item to put elsewhere in the list and back, so that
// there is room again where Placed found none: of the two beside that gap
// the one that has the shorter point between its own two neighbours, which
// is the one the others were put against. The work item itself is among the
// neighbours where it stands: it is often as close as the others. It is nil
// when neither has any.
func (b *Board) Crowded(it *Item, list string, spot Spot) *Item {
	lo, hi, err := b.gap(it, list, spot)
	if err != nil {
		return nil
	}
	var all []*Item
	for _, o := range b.Items {
		if o.List == list && !o.IsRoadmap() {
			all = append(all, o)
		}
	}
	slices.SortFunc(all, func(x, y *Item) int { return strings.Compare(x.Standing(), y.Standing()) })
	standing := func(i int) string {
		if i < 0 || i >= len(all) {
			return ""
		}
		return all[i].Standing()
	}
	var found *Item
	shortest := MaxPoint + 1
	for i, o := range all {
		if text := o.Standing(); text != lo && text != hi {
			continue
		}
		if at := between(standing(i-1), standing(i+1)); at != "" && len(at) < shortest {
			found, shortest = o, len(at)
		}
	}
	return found
}

// gap is the standings a work item put at spot is between: an empty lo
// for the top of the list, and an empty hi for the bottom.
func (b *Board) gap(it *Item, list string, spot Spot) (lo, hi string, err error) {
	var others []string
	beside := map[string]string{}
	for _, o := range b.Items {
		if o.ID != it.ID && o.List == list && !o.IsRoadmap() {
			others = append(others, o.Standing())
			beside[o.ID] = others[len(others)-1]
		}
	}
	above := func(text string) (found string) {
		for _, o := range others {
			if o > text && (found == "" || o < found) {
				found = o
			}
		}
		return found
	}
	under := func(text string) (found string) {
		for _, o := range others {
			if o < text && o > found {
				found = o
			}
		}
		return found
	}
	switch {
	case spot.Top:
		return "", above(""), nil
	case spot.Bottom:
		for _, o := range others {
			lo = max(lo, o)
		}
		return lo, "", nil
	case beside[spot.After] != "":
		return beside[spot.After], above(beside[spot.After]), nil
	case beside[spot.Before] != "":
		return under(beside[spot.Before]), beside[spot.Before], nil
	}
	return "", "", ErrNeighboursGone
}

// step is the point one step, up or down as by says, from the first
// length digits of a standing: "" when there is no such point, or nothing
// to go from.
func step(from string, length, by int) string {
	if len(from) < length {
		return ""
	}
	out := []byte(from[:length])
	for i := length - 1; i >= 0; i-- {
		n := strings.IndexByte(pointDigits, out[i]) + by
		if n >= 0 && n < len(pointDigits) {
			out[i] = pointDigits[n]
			return string(out)
		}
		// The step goes over to the digit before.
		out[i] = pointDigits[(n+len(pointDigits))%len(pointDigits)]
	}
	return ""
}

// between is the point halfway between two standings, lo under hi, at the
// shortest length that has one: "" when none within MaxPoint has.
func between(lo, hi string) string {
	digit := func(text string, i int) int {
		if i < len(text) {
			return strings.IndexByte(pointDigits, text[i])
		}
		return 0
	}
	base := len(pointDigits)
	// apart is how far hi is from lo at the length so far. It is 0 or 1
	// when a length has no room, so it never grows past base^pointHead.
	apart := 0
	if hi == "" {
		apart = 1
	}
	out := make([]byte, 0, MaxPoint)
	for i := range MaxPoint {
		apart = apart*base - digit(lo, i)
		if hi != "" {
			apart += digit(hi, i)
		}
		out = append(out, pointDigits[digit(lo, i)])
		if len(out) < pointHead || apart < 2 {
			continue
		}
		for add := apart / 2; add > 0; i-- {
			add += digit(lo, i)
			out[i] = pointDigits[add%base]
			add /= base
		}
		return string(out)
	}
	return ""
}
