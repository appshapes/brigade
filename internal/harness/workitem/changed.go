// changed.go is what changed for a project since a day (work item 579): for
// whoever comes back to its page.
package workitem

import (
	"cmp"
	"slices"
	"strings"
	"time"
)

// What happened, as a Happened says it.
const (
	HappenedMarked    = "marked"
	HappenedDemanded  = "demanded"
	HappenedEnded     = "ended"
	HappenedPutOff    = "put_off"
	HappenedSlipped   = "slipped"
	HappenedPublished = "published"
	HappenedNotOut    = "not_out"
	HappenedBroken    = "broken"
	HappenedInDoubt   = "in_doubt"
	HappenedDecided   = "decided"
	HappenedCommented = "commented"
	HappenedProject   = "project"
)

// HappenedNew is what a HappenedDemanded says in Is of a demand that was made
// then, and a HappenedProject of the project: any other demand asks for something else than it did.
const HappenedNew = "new"

// MaxHappened caps what one answer has of it, the latest.
const MaxHappened = 500

// A Happened is one thing that changed, and what it is about: a requirement,
// with a mark's word, HappenedNew or a doubt's cause in Is, an item or a release, or the project itself, with what became of it in Is. An item that slipped, or that
// breaks a requirement, has both.
type Happened struct {
	What        string `json:"what"`
	Requirement string `json:"requirement,omitzero"`
	Is          string `json:"is,omitzero"`
	Item        string `json:"item,omitzero"`
	Release     string `json:"release,omitzero"`
	// Decision is the version of a HappenedDecided, whose kind is in Is; Decided
	// the decision that a mark or a demand says it follows from.
	Decision string       `json:"decision,omitzero"`
	Decided  *DecisionRef `json:"decided,omitzero"`
	Said
}

// Changed is what changed for the project from that moment on, the latest
// first: the marks that were set and stand, and none that is said ahead, the answers that one is still so, what was taken back, the demands that are new or ask for
// something else, the releases that came out, what a release came out without
// or lost while it was planned, the work that came to break a requirement and
// put no mark in doubt by it,
// what became of the project's own name and texts,
// each thing that put a mark in doubt which nobody has answered yet, and the
// roadmap items that ended or were put off, and what was decided on the
// project, on its requirements and in its work, and the comments on a
// requirement. An item is said once for each,
// as it stands now: what was opened again since is none.
func (b *Board) Changed(project string, from time.Time) []Happened {
	var out []Happened
	add := func(h Happened) {
		if !h.At.Before(from) {
			out = append(out, h)
		}
	}
	if p := b.Project(project); p != nil {
		add(Happened{What: HappenedProject, Is: HappenedNew, Decided: p.madeFrom, Said: p.made})
		for _, h := range p.rewritten {
			add(h)
		}
	}
	for _, r := range b.Requirements(project) {
		add(Happened{What: HappenedDemanded, Requirement: r.ID, Is: HappenedNew, Decided: r.madeFrom, Said: r.made})
		for _, e := range r.edits {
			add(Happened{What: HappenedDemanded, Requirement: r.ID, Decided: e.decided, Said: e.Said})
		}
		for _, m := range r.Marks {
			if m.Is == MarkTakenBack && markAt(r.Marks, m.Of) < 0 {
				continue // it names no answer
			}
			if (m.Is == MarkSame || m.Is == MarkTakenBack || m.Confirmed) && !m.Gone() {
				add(Happened{What: HappenedMarked, Requirement: r.ID, Is: m.Is, Decided: m.Decided, Said: m.Said})
			}
		}
		var asked []string
		if doubt := b.Reading(r).Doubt; doubt != nil {
			for _, c := range doubt.After {
				if c.Cause == CauseBreaks {
					asked = append(asked, c.Item)
				}
				add(Happened{What: HappenedInDoubt, Requirement: r.ID, Is: c.Cause, Item: c.Item, Release: c.Release, Said: c.Said})
			}
		}
		for _, it := range b.Breaking(r.ID) {
			if at := it.crossed(true, func(s *footing) bool { return slices.Contains(s.breaks, r.ID) }); at != nil && !slices.Contains(asked, it.ID) {
				add(Happened{What: HappenedBroken, Requirement: r.ID, Item: it.ID, Said: at.Said})
			}
		}
	}
	decided := func(of Happened, comments []Comment) {
		for _, d := range Decisions(comments) {
			if d.Kind != DecisionQuestion && d.Reads != "" && d.Reads != ReadsTakenBack {
				of.What, of.Is, of.Decision, of.Said = HappenedDecided, d.Kind, d.Version, d.said
				add(of)
			}
		}
	}
	if p := b.Project(project); p != nil {
		decided(Happened{}, p.Comments)
	}
	for _, r := range b.Requirements(project) {
		decided(Happened{Requirement: r.ID}, r.Comments)
		for _, c := range r.Comments {
			if c.Decision == nil {
				add(Happened{What: HappenedCommented, Requirement: r.ID, Said: Said{At: c.At, By: c.By, ByID: c.ByID, Session: c.Session, Theirs: c.Theirs}})
			}
		}
	}
	mine := map[string]*Release{}
	for _, r := range b.Releases(project) {
		if r.Dropped {
			continue
		}
		mine[r.ID] = r
		if r.Out() {
			said := r.out
			said.At = r.at
			add(Happened{What: HappenedPublished, Release: r.ID, Said: said})
		} else if !r.out.At.IsZero() {
			add(Happened{What: HappenedNotOut, Release: r.ID, Said: r.out})
		}
	}
	for _, it := range b.Items {
		if in := b.ProjectOf(it); it.IsRoadmap() && in != nil && in.ID == project {
			switch stands := b.Stands(it); {
			case stands == StateLater:
				add(Happened{What: HappenedPutOff, Item: it.ID, Said: b.turned(it, true)})
			case isEnded(stands):
				add(Happened{What: HappenedEnded, Item: it.ID, Said: b.turned(it, true)})
			}
		}
		if in := b.ProjectOf(it); in != nil && in.ID == project {
			decided(Happened{Item: it.ID}, it.Comments)
		}
		for id, said := range it.slips(mine) {
			add(Happened{What: HappenedSlipped, Item: it.ID, Release: id, Said: said})
		}
	}
	slices.SortFunc(out, func(x, y Happened) int {
		return cmp.Or(y.At.Compare(x.At), strings.Compare(x.What, y.What), strings.Compare(x.Requirement, y.Requirement),
			strings.Compare(x.Item, y.Item), strings.Compare(x.Release, y.Release), strings.Compare(x.Is, y.Is), strings.Compare(x.Decision, y.Decision))
	})
	return out
}

// Finished is one work item of a project that nobody has to do now: how it
// stands in Is (StateDone, StateDropped, StateEnded or StateLater), the roadmap
// item it is under, and since when and by whose word it stands so.
type Finished struct {
	Item  string `json:"item"`
	Under string `json:"under,omitzero"`
	Is    string `json:"is"`
	Said
}

// FinishedSince is the work of the project that was finished, dropped or put off
// from that moment on and is so still, the latest first; at most MaxHappened of
// it belong in an answer, beside what Changed has. A roadmap item is in Changed,
// and what one that is put off holds back is told by its own line there. Who
// said it is whoever moved it to the list for finished work, and not who closed
// it later.
func (b *Board) FinishedSince(project string, from time.Time) []Finished {
	var out []Finished
	for _, it := range b.Items {
		if in := b.ProjectOf(it); it.IsRoadmap() || in == nil || in.ID != project {
			continue
		}
		stands := b.standsBySelf(it.State, it.List)
		if stands == StandsOnLists {
			continue
		}
		one := Finished{Item: it.ID, Is: stands, Said: b.turned(it, false)}
		if above := b.RoadmapOf(it); above != nil {
			one.Under = above.ID
		}
		if !one.At.Before(from) {
			out = append(out, one)
		}
	}
	slices.SortFunc(out, func(x, y Finished) int {
		return cmp.Or(y.At.Compare(x.At), strings.Compare(x.Item, y.Item))
	})
	return out
}

// slips is when the item last slipped out of each of those releases: the
// release came out without it, or the item left it, also by being put off or
// dropped. What a release carried is in it. No clock is asked: a publish names
// its moment first and then moves what is unfinished.
func (it *Item) slips(of map[string]*Release) map[string]Said {
	out := map[string]Said{}
	for i := 1; i < len(it.trail); i++ {
		now := &it.trail[i]
		for _, id := range it.trail[i-1].releases {
			r := of[id]
			if r == nil || slices.Contains(now.releases, id) || r.Out() && r.says[it.ID].version != "" {
				continue
			}
			out[id] = now.Said
		}
	}
	for _, id := range it.Releases {
		// One that names it again did not slip by leaving it.
		delete(out, id)
	}
	for id, r := range of {
		names := func(s footing) bool { return slices.Contains(s.releases, id) }
		if r.CameWithout(it.ID) && slices.ContainsFunc(it.trail, names) {
			out[id] = r.says[it.ID].Said
		}
	}
	return out
}
