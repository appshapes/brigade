package workitem

import (
	"cmp"
	"maps"
	"slices"
	"strings"
	"time"
)

// Releases of a project (work item 579): a name on one of its lines, the day
// it came out, what it carried, and its notes. An item names the releases it is to go out
// in. A release that comes out says of each item whether it carried it, with
// the change after which that stood as done: work that is opened again and
// done a second time is not what it carried.

// ReleasesDir is the folder's directory of them.
const ReleasesDir = "releases"

// Caps of a release. MaxSaid is how many items one change says something of,
// and maxSaidRead how many a release is read to say something of.
const (
	MaxReleases     = 5000
	MaxReleaseChars = 48
	MaxSaid         = 1000
	// MaxNotesChars is as much as the opening text of a project.
	MaxNotesChars = 65536
	maxSaidRead   = 20000
	// maxReleasesRead is maxLinksRead for the releases an item names.
	maxReleasesRead = 80

	releaseFits = 12*(2*MaxReleaseChars+MaxNotesChars+MaxLineChars) + 2*36*MaxSaid + 16<<10

	_ = uint(MaxChangeBytes - releaseFits)
)

// How an item is in a release that it names.
const (
	// InPlanned is a release that is not out.
	InPlanned = "planned"
	// InCarried is one that is out with it, and InWithout one without it.
	InCarried = "carried"
	InWithout = "without"
	// InUnsaid is one that is out while nobody has said which.
	InUnsaid = "unsaid"
	// InEarlier is one that carried it before it was opened again.
	InEarlier = "earlier"
)

// ReleaseFields are the fields of a release a change can set.
type ReleaseFields struct {
	Project *string `json:"project,omitzero"`
	// Line is which of the project's lines it is on, empty for the only one.
	Line *string `json:"line,omitzero"`
	Name *string `json:"name,omitzero"`
	// Published is the day it came out, or the second, in UTC.
	Published *string `json:"published,omitzero"`
	// Carried is the items it came out with, each with the version of the
	// change after which it stood as done; Without those it came out without.
	// What a change says of an item takes the place of what was said of it.
	Carried map[string]string `json:"carried,omitempty"`
	Without []string          `json:"without,omitempty"`
	Dropped *bool             `json:"dropped,omitzero"`
	// Notes is what somebody reads of the release, in Markdown: who must act,
	// and what changed. A reader from before work item 745 does not know it and
	// shows none.
	Notes *string `json:"notes,omitzero"`
	// Elsewhere is all of what the release is in another tool. The team's
	// Brigade server alone writes it, and a reader from before work item 832
	// shows none of it.
	Elsewhere *ReleaseElsewhere `json:"elsewhere,omitzero"`
	// Over is which versions of the notes the change was written over.
	Over *ReleaseOver `json:"over,omitzero"`
}

// ReleaseOver is Over for the notes of a release.
type ReleaseOver struct {
	Notes *[]string `json:"notes,omitzero"`
}

// A Release is one release of a project.
type Release struct {
	Record    `json:",inline"`
	Project   string `json:"project"`
	Line      string `json:"line,omitzero"`
	Name      string `json:"name"`
	Published string `json:"published,omitzero"`
	Dropped   bool   `json:"dropped,omitzero"`
	// Notes is nothing at all for a release that never had any.
	Notes Text `json:"notes,omitzero"`
	// Elsewhere is what it is in another tool.
	Elsewhere *ReleaseElsewhere `json:"elsewhere,omitzero"`

	// at is the moment it came out, out who said so, dropped when it was
	// dropped, and says what was said of each item.
	at      time.Time
	out     Said
	dropped Said
	says    map[string]says
}

// says is what a release says of an item: the version it carried, empty for
// one it came out without.
type says struct {
	version string
	Said
}

// Full is the release's name with its line's before it.
func (r *Release) Full() string {
	if r.Line == "" {
		return r.Name
	}
	return r.Line + " " + r.Name
}

// HasNotes: also where one member removed them while another wrote them anew.
func (r *Release) HasNotes() bool { return r.Notes.Text != "" || len(r.Notes.Beside) > 0 }

// Out reports whether it has come out.
func (r *Release) Out() bool { return r.Published != "" }

const secondLayout = "2006-01-02T15:04:05Z"

// ValidPublished reports whether s is a day, or a second in UTC.
func ValidPublished(s string) bool {
	if ValidDay(s) {
		return true
	}
	_, err := time.Parse(secondLayout, s)
	return err == nil && len(s) == len(secondLayout)
}

// DayOf is the day of what ValidPublished takes.
func DayOf(published string) string { return published[:min(len(published), len(time.DateOnly))] }

// moment is when something was so that was said at a time to be so from a day,
// or a second: the end of that day, and never after it was said; or that
// second, whatever the clock of whoever said it (NextOut).
func moment(from string, said time.Time) time.Time {
	if t, err := time.Parse(secondLayout, from); err == nil {
		return t
	}
	day, ok := startOf(from)
	if end := day.Add(24*time.Hour - time.Second); ok && end.Before(said) {
		return end
	}
	return said
}

// NextOut is the second that a release of the project comes out when nobody
// names a day: now, and after every release of it that the board has as out. A
// machine whose clock runs ahead would put its release after those that come
// out later, and every mark said since them behind one said since it.
func (b *Board) NextOut(project string, now time.Time) string {
	next := now.UTC().Truncate(time.Second)
	for _, r := range b.releases {
		if after := r.at.UTC().Truncate(time.Second).Add(time.Second); r.Project == project && r.Out() && after.After(next) && after.Year() <= 9999 {
			next = after
		}
	}
	return next.Format(secondLayout)
}

func (r *ReleaseFields) sanitize() {
	r.Project = linked(r.Project, false)
	r.Line = cut(r.Line, MaxReleaseChars, true)
	r.Name = cut(r.Name, MaxReleaseChars, false)
	if r.Published != nil && *r.Published != "" && !ValidPublished(*r.Published) {
		r.Published = nil
	}
	carried := map[string]string{}
	for _, id := range slices.Sorted(maps.Keys(r.Carried)) {
		if ValidID(id) && ValidVersion(r.Carried[id]) && len(carried) < MaxSaid {
			carried[id] = r.Carried[id]
		}
	}
	r.Carried = carried
	var without []string
	for _, id := range r.Without {
		if ValidID(id) && !slices.Contains(without, id) && carried[id] == "" && len(without) < MaxSaid {
			without = append(without, id)
		}
	}
	r.Without = without
	r.Notes = cutBlock(r.Notes, MaxNotesChars)
	r.Elsewhere = r.Elsewhere.clean()
	if r.Over != nil {
		cleanVersions(r.Over.Notes)
	}
}

// foldRelease is the release the changes make; nil while they give it no
// project or no name.
func (b *Board) foldRelease(id string, changes []*Change) *Release {
	if len(changes) == 0 {
		return nil
	}
	r := &Release{says: map[string]says{}}
	r.Record = b.record(ReleasesDir, id, changes, func(c *Change, by, byID string) []string {
		set := c.Release
		if set == nil {
			return nil
		}
		said := Said{At: c.At, By: by, ByID: byID, Session: c.Session, Theirs: c.Theirs}
		var what []string
		if set.Project != nil && *set.Project != r.Project {
			what = append(what, "put in another project")
			r.Project = *set.Project
		}
		if set.Line != nil && *set.Line != r.Line {
			what = append(what, "put on another line")
			r.Line = *set.Line
		}
		if set.Name != nil && *set.Name != r.Name {
			what = append(what, "renamed")
			r.Name = *set.Name
		}
		// Two who publish it at once: a day that somebody named stands over the
		// moment the other's machine wrote.
		if set.Published != nil && *set.Published != r.Published && (!ValidDay(r.Published) || *set.Published == "" || ValidDay(*set.Published)) {
			switch {
			case *set.Published == "":
				what = append(what, "said that it is not out")
			case r.Published == "":
				what = append(what, "published")
			default:
				what = append(what, "said that it came out on another day")
			}
			r.Published, r.at, r.out = *set.Published, time.Time{}, said
			if r.Out() {
				r.at = moment(r.Published, c.At)
			}
		}
		if r.say(set, said) {
			what = append(what, "said what it carried")
		}
		what = append(what, r.Notes.write(c, by, byID, set.Notes, cmp.Or(set.Over, &ReleaseOver{}).Notes, "notes")...)
		if set.Dropped != nil && *set.Dropped != r.Dropped {
			what = append(what, "dropped")
			if !*set.Dropped {
				what[len(what)-1] = "taken back"
			}
			r.Dropped, r.dropped = *set.Dropped, said
		}
		return append(what, r.fromElsewhere(set.Elsewhere)...)
	})
	if r.Project == "" || r.Name == "" {
		return nil
	}
	return r
}

// say takes in what a change says of items, and reports whether that is
// anything new.
func (r *Release) say(set *ReleaseFields, said Said) bool {
	changed := false
	one := func(id, version string) {
		had, ok := r.says[id]
		if ok && had.version == version || !ok && len(r.says) >= maxSaidRead {
			return
		}
		r.says[id] = says{version: version, Said: said}
		changed = true
	}
	for _, id := range slices.Sorted(maps.Keys(set.Carried)) {
		one(id, set.Carried[id])
	}
	for _, id := range set.Without {
		one(id, "")
	}
	return changed
}

// order puts the releases by project and line, those that came out by when,
// and after them the others as they were made.
func orderReleases(x, y *Release) int {
	return cmp.Or(strings.Compare(x.Project, y.Project), strings.Compare(x.Line, y.Line),
		cmp.Compare(outFirst(x), outFirst(y)), x.at.Compare(y.at), first(&x.Record, &y.Record))
}

func outFirst(r *Release) int {
	if r.Out() {
		return 0
	}
	return 1
}

// Releases is those of the project with that id, line by line, the dropped
// ones too.
func (b *Board) Releases(project string) []*Release {
	var out []*Release
	for _, r := range b.releases {
		if r.Project == project {
			out = append(out, r)
		}
	}
	return out
}

// AllReleases is every project's.
func (b *Board) AllReleases() []*Release { return b.releases }

// Release is the one with that id, or nil.
func (b *Board) Release(id string) *Release { return b.release[id] }

// ReleasesNamed is the project's releases that carry that name, alone or with
// their line's before it, letter case aside, and were not dropped, the one
// made first before the others.
func (b *Board) ReleasesNamed(project, name string) []*Release {
	var out []*Release
	for _, r := range b.Releases(project) {
		if !r.Dropped && (strings.EqualFold(r.Name, name) || strings.EqualFold(r.Full(), name)) {
			out = append(out, r)
		}
	}
	slices.SortStableFunc(out, func(x, y *Release) int { return first(&x.Record, &y.Record) })
	return out
}

// Planning is every item that names the release, by number.
func (b *Board) Planning(release string) []*Item {
	return b.linking(release, func(it *Item) []string { return it.Releases })
}

// Carried is every item the release says it carried, by number, also one that
// was opened again since, and Without those it says it came out without.
func (b *Board) Carried(r *Release) (carried, without []*Item) {
	for _, it := range b.Items {
		if s, ok := r.says[it.ID]; ok && s.version != "" {
			carried = append(carried, it)
		} else if ok {
			without = append(without, it)
		}
	}
	return carried, without
}

// InRelease is how the item is in a release that it names; "" for one that was
// dropped.
func (b *Board) InRelease(it *Item, id string) string {
	r := b.Release(id)
	switch {
	case r == nil:
		// Not on this machine yet.
		return InPlanned
	case r.Dropped:
		return ""
	case !r.Out():
		return InPlanned
	}
	s, ok := r.says[it.ID]
	switch {
	case !ok:
		return InUnsaid
	case s.version == "":
		return InWithout
	case b.doneSince(it, s.version):
		return InCarried
	}
	return InEarlier
}

// doneSince reports whether the item has stood as done without a break since
// the change of that version.
func (b *Board) doneSince(it *Item, version string) bool {
	for i := len(it.trail) - 1; i >= 0 && b.stood(&it.trail[i]) == StateDone; i-- {
		if s := &it.trail[i]; s.version == version || slices.Contains(s.also, version) {
			return true
		}
	}
	return false
}

// DoneBy is the version of the change after which the item stands as done;
// "" for one that does not.
func (b *Board) DoneBy(it *Item) string {
	if done := b.done(it); done != nil {
		return done.version
	}
	return ""
}

// done is the step after which the item stands as done; nil for one that does
// not.
func (b *Board) done(it *Item) *footing {
	if b.Stands(it) != StateDone {
		return nil
	}
	i := len(it.trail) - 1
	for i > 0 && b.stood(&it.trail[i-1]) == StateDone {
		i--
	}
	return &it.trail[i]
}

// WithRoadmap is the releases that a work item is in because its roadmap item
// names them and it names none of its own that counts (work item 819). Nobody
// writes it on the item: it follows its roadmap item for as long as it is under
// it. They are those still to come, and those that came out with the roadmap
// item when the item was done while nobody has said whether they carried it,
// as a Brigade from before this one leaves it. InRelease says which.
func (b *Board) WithRoadmap(it *Item) []string {
	above := b.RoadmapOf(it)
	if above == nil || len(above.Releases) == 0 || !b.goesOut(above) || !b.goesOut(it) || b.Shipped(it) {
		return nil
	}
	for _, id := range it.Releases {
		if word := b.InRelease(it, id); word != "" && word != InEarlier {
			return nil
		}
	}
	var out []string
	done := b.done(it)
	for _, id := range above.Releases {
		r := b.Release(id)
		if r != nil && it.Project != "" && it.Project != r.Project {
			continue
		}
		switch b.InRelease(it, id) {
		case InPlanned:
			// What somebody closed before the last release came out was over then.
			if r == nil || !it.Ended() || !b.outSince(r, it.closed().At) {
				out = append(out, id)
			}
		case InUnsaid:
			if r.says[above.ID].version != "" && done != nil && !it.Ended() && r.outBy(done.At) {
				out = append(out, id)
			}
		}
	}
	return out
}

// closed is the step after which the item has been closed, for one that is.
// Whoever says later how it ended does not close it anew.
func (it *Item) closed() *footing {
	i := len(it.trail) - 1
	for i > 0 && isEnd(it.trail[i-1].state) {
		i--
	}
	return &it.trail[i]
}

// goesOut reports whether the item is one that can go out: on the lists or done,
// and not put off, dropped, or ended with nobody saying how.
func (b *Board) goesOut(it *Item) bool {
	stands := b.Stands(it)
	return stands == StandsOnLists || stands == StateDone
}

// outSince reports whether another release of r's line came out after that
// moment, or in its second.
func (b *Board) outSince(r *Release, at time.Time) bool {
	return slices.ContainsFunc(b.releases, func(one *Release) bool {
		return one.Project == r.Project && one.Line == r.Line && one.Out() && !one.Dropped && one.outBy(at)
	})
}

// outBy reports whether what was so at that moment was so when the release came
// out. That is said in whole seconds, so what was done in its second counts.
func (r *Release) outBy(at time.Time) bool { return at.Unix() <= r.at.Unix() }

// With is every work item that is in the release because its roadmap item is,
// by number.
func (b *Board) With(release string) []*Item {
	var out []*Item
	for _, it := range b.Items {
		if slices.Contains(b.WithRoadmap(it), release) {
			out = append(out, it)
		}
	}
	return out
}

// Within is everything that is in the release, by number: what names it, and the
// work that is in it because its roadmap item is. InRelease says how.
func (b *Board) Within(release string) []*Item {
	is := map[*Item]bool{}
	for _, it := range append(b.Planning(release), b.With(release)...) {
		is[it] = true
	}
	return slices.DeleteFunc(slices.Clone(b.Items), func(it *Item) bool { return !is[it] })
}

// GoesOut is what is to go out in the release, by number, and what it carried
// once it is out.
func (b *Board) GoesOut(r *Release) []*Item {
	if r.Out() {
		carried, _ := b.Carried(r)
		return carried
	}
	return slices.DeleteFunc(b.Within(r.ID), func(it *Item) bool { return b.InRelease(it, r.ID) != InPlanned })
}

// A Goal is a roadmap item as a release has it: itself, how much more of its
// work is still to go out and is not in this release, and of how much nobody
// has said whether it came out with it.
type Goal struct {
	Item         *Item
	More, Unsaid int
}

// Goals is the roadmap items of what GoesOut has, work and roadmap items: in the
// order of the roadmap, and after them those that ended, by number.
func (b *Board) Goals(r *Release) []Goal {
	in, release := b.GoesOut(r), r.ID
	var goals []Goal
	for _, above := range append(b.RoadmapItems(), b.EndedRoadmapItems()...) {
		if !slices.ContainsFunc(in, func(it *Item) bool { return it == above || b.RoadmapOf(it) == above }) {
			continue
		}
		goal := Goal{Item: above}
		for _, it := range b.Under(above.ID) {
			switch {
			case !b.goesOut(it), b.OffBoard(it), slices.Contains(in, it):
			case b.InRelease(it, release) == InUnsaid && slices.Contains(append(b.WithRoadmap(it), it.Releases...), release):
				goal.Unsaid++
			default:
				goal.More++
			}
		}
		goals = append(goals, goal)
	}
	return goals
}

// SaidAhead is what the release was said to carry before it is out, and still
// stands as done: publishing it stopped after that.
func (b *Board) SaidAhead(r *Release) []*Item {
	var out []*Item
	if !r.Out() {
		for _, it := range b.Items {
			if says := r.says[it.ID]; says.version != "" && b.doneSince(it, says.version) {
				out = append(out, it)
			}
		}
	}
	return out
}

// Shipped reports whether the item is done and out: a release carried it, one
// that it names or that took it out as unfinished, and it is to go out in no
// other.
func (b *Board) Shipped(it *Item) bool {
	if len(it.Releases)+len(b.saidIn[it.ID]) == 0 || b.Stands(it) != StateDone {
		return false
	}
	carried := len(b.CarriedBy(it)) > 0
	for _, id := range it.Releases {
		switch b.InRelease(it, id) {
		case InCarried:
			carried = true
		case InEarlier, "":
		default:
			return false
		}
	}
	return carried
}

// OffBoard reports whether the listings leave the item out: somebody said that
// it ended, or it is done and what it was to go out in is out with it.
func (b *Board) OffBoard(it *Item) bool { return it.Ended() || b.Shipped(it) }

// Unreleased is the releases the item names that are not out.
func (b *Board) Unreleased(it *Item) []string {
	return slices.DeleteFunc(slices.Clone(it.Releases), func(id string) bool { return b.InRelease(it, id) != InPlanned })
}

// CarriedBy is the ids of the releases that came out with the item as it is done
// now and that it does not name: two people published one release at once, and
// each took the other's work out of it as unfinished.
func (b *Board) CarriedBy(it *Item) []string {
	var out []string
	for _, r := range b.saidIn[it.ID] {
		if r.Out() && !r.Dropped && !slices.Contains(it.Releases, r.ID) && r.says[it.ID].version != "" && b.InRelease(it, r.ID) == InCarried {
			out = append(out, r.ID)
		}
	}
	return out
}

// CameWithout reports whether the release is out and said to have come out
// without the item.
func (r *Release) CameWithout(item string) bool {
	says, ok := r.says[item]
	return ok && says.version == "" && r.Out() && !r.Dropped
}

// inReleases is how the item is in each release that counts for it: those it
// names, and the latest of those that came out with it before it lost their
// names. nil for none.
func (b *Board) inReleases(it *Item) map[string]string {
	in := map[string]string{}
	for _, id := range it.Releases[:min(len(it.Releases), MaxReleasesNamed)] {
		if word := b.InRelease(it, id); word != "" {
			in[id] = word
		}
	}
	for _, r := range slices.Backward(b.saidIn[it.ID]) {
		if len(in) == MaxReleasesNamed {
			break
		}
		word := b.InRelease(it, r.ID)
		if (word == InCarried || word == InEarlier) && !slices.Contains(it.Releases, r.ID) {
			in[r.ID] = word
		}
	}
	if len(in) == 0 {
		return nil
	}
	return in
}

// AddRelease writes a new release of a project and gives back its id. The
// caller checked that its name is free on its line.
func (s Store) AddRelease(b *Board, set ReleaseFields, who Author) (string, error) {
	if len(b.releases) >= MaxReleases {
		return "", ErrFull
	}
	id, err := s.newID()
	if err != nil {
		return "", err
	}
	return id, s.next(ReleasesDir, &Record{ID: id}, &Change{Release: &set}, who)
}

// ChangeRelease writes what set says of a release: more than MaxSaid items in
// changes of their own first, and the last of them with the rest of it. One
// that stops half way has not said that the release is out, and is mended by
// saying it again.
func (s Store) ChangeRelease(r *Release, set ReleaseFields, who Author) error {
	if over := r.Notes.over(set.Notes); set.Over == nil && over != nil {
		set.Over = &ReleaseOver{Notes: over}
	}
	carried, without := slices.Sorted(maps.Keys(set.Carried)), set.Without
	at := r.Record
	for {
		one := ReleaseFields{Carried: map[string]string{}}
		last := len(carried) <= MaxSaid && len(without) <= MaxSaid
		if last {
			one = set
			one.Carried = map[string]string{}
		}
		n, m := min(len(carried), MaxSaid), min(len(without), MaxSaid)
		for _, id := range carried[:n] {
			one.Carried[id] = set.Carried[id]
		}
		one.Without, carried, without = without[:m], carried[n:], without[m:]
		if err := s.next(ReleasesDir, &at, &Change{Release: &one}, who); err != nil || last {
			return err
		}
		at.seq++
		at.changes++
	}
}
