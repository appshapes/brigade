// stands.go is how a piece of work ended, and what it waits on (work item
// 609, ADR 0068).
//
// A work item, and a roadmap item, has a state: open, put off until later,
// done, or dropped. One field holds it, so no two of them are true at once,
// and two machines that say different things end with the later one whole.
// Before it there was `closed`, which said that an item had ended and not
// how: it is read still, as StateEnded for true and as open for false, and
// no command writes it. A Brigade from before knows no state and shows an item that ended
// by one as open, so somebody there may well close it: that says less than
// what was said already, and changes nothing over done or dropped.
//
// The state is what somebody said. How an item stands is what every listing
// and every count goes by (Board.Stands): it takes in the list the item is
// in and the roadmap item it is under too.
//
// What an item waits on is a list of work items and of members, written
// whole each time. A wait on a work item is over once that one stands as
// done. When it was dropped, or ended and nobody said how, what the wait was
// for will not come by itself, and a person has to say whether it is still
// needed.
package workitem

import (
	"slices"

	"github.com/appshapes/brigade/internal/protocol"
)

// The states of an item. StateEnded is one that was closed before a state
// could be said; no change sets it by that name.
const (
	StateOpen    = "open"
	StateLater   = "later"
	StateDone    = "done"
	StateDropped = "dropped"
	StateEnded   = "ended"
)

// StandsOnLists is an item that is work now. The other ways to stand are
// StateLater, StateDone, StateDropped and StateEnded.
const StandsOnLists = "lists"

// The caps of what an item waits on: MaxWaits entries, and MaxWaitChars of
// what one waits for from a member.
const (
	MaxWaits     = 12
	MaxWaitChars = 120
)

// A Wait is one thing an item waits on: another item, by its id, a release, by
// its id, until it is out, or a member, by label and person, with what is waited
// for in a few words.
type Wait struct {
	Item     string `json:"item,omitzero"`
	Release  string `json:"release,omitzero"`
	Member   string `json:"member,omitzero"`
	MemberID string `json:"member_id,omitzero"`
	For      string `json:"for,omitzero"`

	// These are of no list that anybody wrote: Decision is the decision that
	// left this waiting, and Question the open question that the member is asked,
	// which with Apart was answered twice, apart (decisions.go).
	Decision string `json:"decision,omitzero"`
	Question string `json:"question,omitzero"`
	Apart    bool   `json:"apart,omitzero"`
}

// Same reports whether two say one thing: a person by whatever name, and
// anybody else by the label.
func (w Wait) Same(o Wait) bool {
	return w.Item == o.Item && w.Release == o.Release && w.For == o.For && w.Question == o.Question && w.MemberID == o.MemberID && (w.MemberID != "" || w.Member == o.Member)
}

// settable reports whether a change can set that state.
func settable(state string) bool {
	return state == StateOpen || state == StateLater || state == StateDone || state == StateDropped
}

// cleanWaits is what a change read from the folder says an item waits on:
// each entry a work item's id, a release's or a member and nothing else, one that names
// neither and a repeat dropped, at most MaxWaits of them.
func cleanWaits(waits []Wait) []Wait {
	out := make([]Wait, 0, min(len(waits), MaxWaits))
	for _, w := range waits {
		switch {
		case ValidID(w.Item):
			w = Wait{Item: w.Item}
		case ValidID(w.Release):
			w = Wait{Release: w.Release}
		default:
			w = Wait{
				Member:   protocol.SanitizeLabel(Line(w.Member)),
				MemberID: personID(w.MemberID),
				For:      protocol.TruncateRunes(Line(w.For), MaxWaitChars),
			}
			if w.Member == "" {
				continue
			}
		}
		if len(out) < MaxWaits && !slices.Contains(out, w) {
			out = append(out, w)
		}
	}
	return out
}

// stateOf is the state after a change of one that was was: what the change
// says, or else what its `closed` comes to.
func (s *Fields) stateOf(was string) string {
	switch {
	case s.State != nil:
		return *s.State
	case s.Closed == nil:
		return was
	case !*s.Closed:
		return StateOpen
	case was == StateDone || was == StateDropped:
		return was
	default:
		return StateEnded
	}
}

// stateWords says a state that another one came after, in the history's
// words.
func stateWords(was, is string) string {
	switch {
	case is == StateLater:
		return "put off"
	case is == StateDone || is == StateDropped:
		return "ended: " + is
	case is == StateEnded:
		return "closed"
	case was == StateLater:
		return "taken up again"
	default:
		return "reopened"
	}
}

// Ended reports whether somebody said that the item ended: done, dropped,
// or closed when no more could be said. An item in the list for finished
// work that nobody ended is none.
func (it *Item) Ended() bool { return isEnd(it.State) }

// isEnd reports whether a state says that something ended, however it did.
func isEnd(state string) bool {
	return state == StateDone || state == StateDropped || state == StateEnded
}

// InProgress reports whether the list with that key is one for work in
// progress: the list keyed `doing` and each one between it and the list for
// finished work, or, on a board with no such key, each one between its first
// list and that; of the lists the board shows.
func (b *Board) InProgress(key string) bool {
	shown := slices.DeleteFunc(slices.Clone(b.Lists), func(l List) bool { return l.Hidden })
	at := func(key string) int { return slices.IndexFunc(shown, func(l List) bool { return l.Key == key }) }
	i, from, to := at(key), at("doing"), len(shown)
	if i >= 0 && i == from {
		return true
	}
	if from < 0 {
		from = 0
	}
	if l, ok := b.FinishedList(); ok && !l.Hidden {
		to = at(l.Key)
	}
	return from < i && i < to
}

// Stands is how the item stands, the one word that listings and counts go
// by: StandsOnLists, StateLater, StateDone, StateDropped or StateEnded.
//
// What is in the list for finished work is done, unless it was dropped or
// put off. What is open in a list the team hid is put off, since such a list
// holds work set aside. And an open work item under a roadmap item that is put
// off is put off with it, unless it is in progress: work under way is never
// out of sight.
func (b *Board) Stands(it *Item) string {
	stands := b.standsBySelf(it.State, it.List)
	if stands != StandsOnLists {
		return stands
	}
	if above := b.RoadmapOf(it); above != nil && !b.InProgress(it.List) && b.Stands(above) == StateLater {
		return StateLater
	}
	return StandsOnLists
}

// standsBySelf is Stands of an item in that state and that list, whatever its
// roadmap item does.
func (b *Board) standsBySelf(state, list string) string {
	l, ok := b.FinishedList()
	switch {
	case state == StateDone, state == StateDropped, state == StateLater:
		return state
	case ok && l.Key == list:
		return StateDone
	case state == StateEnded:
		return StateEnded
	}
	if l, ok := byKey(b.Lists, list); ok && l.Hidden {
		return StateLater
	}
	return StandsOnLists
}

// Waits is what the item waits on now, each entry that is not over: none for
// an item that ended, or that stands as done in the list for finished work.
func (b *Board) Waits(it *Item) []Wait {
	if it.Ended() || b.Stands(it) == StateDone {
		return nil
	}
	var out []Wait
	if !it.Ended() && b.Stands(it) == StandsOnLists {
		out = it.questionWaits()
	}
	for _, w := range it.WaitsSaid() {
		if r := b.Release(w.Release); r != nil && r.Out() && !r.Dropped {
			continue
		}
		if on := b.ByID(w.Item); on == nil || b.Stands(on) != StateDone {
			out = append(out, w)
		}
	}
	return out
}

// Asks reports whether a wait asks a person if it is still needed: the item
// it is on was dropped, or ended and nobody said how; or the release was dropped.
func (b *Board) Asks(w Wait) bool {
	if r := b.Release(w.Release); r != nil {
		return r.Dropped
	}
	on := b.ByID(w.Item)
	if on == nil {
		return false
	}
	stands := b.Stands(on)
	return stands == StateDropped || stands == StateEnded
}

// WaitsOnItself reports whether the item would wait on itself if it waited
// on the item on: they are one, or on waits on it, directly or through
// others. A wait that is over for now counts, because it is back as soon as
// what ended is opened again.
func (b *Board) WaitsOnItself(it, on *Item) bool {
	next, seen := []*Item{on}, map[string]bool{}
	for len(next) > 0 {
		at := next[0]
		next = next[1:]
		if at.ID == it.ID {
			return true
		}
		if seen[at.ID] {
			continue
		}
		seen[at.ID] = true
		for _, w := range at.WaitsSaid() {
			if to := b.ByID(w.Item); to != nil {
				next = append(next, to)
			}
		}
	}
	return false
}

// Has makes the board hold the item in place of the one with its id.
func (b *Board) Has(it *Item) {
	for i, had := range b.Items {
		if had.ID == it.ID {
			b.Items[i] = it
		}
	}
	b.decide()
}
