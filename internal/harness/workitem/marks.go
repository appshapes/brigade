package workitem

import (
	"cmp"
	"maps"
	"slices"
	"time"
)

// What somebody said of a requirement (work item 579): whether it holds, what
// of it does and what does not, and since when. Each mark is a change of its
// own in the requirement's directory, so all of them are kept, with who said
// each. How the page reads a requirement, and whether what was said of it is
// in doubt, is read here and written nowhere.

// What a mark can say.
const (
	MarkHolds   = "holds"
	MarkInPart  = "in_part"
	MarkNot     = "does_not_hold"
	MarkDropped = "dropped"
	// MarkSame answers a doubt: what was said last is still so.
	MarkSame = "same"
)

// How a requirement reads.
const (
	ReadsHolds    = MarkHolds
	ReadsInPart   = MarkInPart
	ReadsNotYet   = "not_yet"
	ReadsNoLonger = "no_longer"
	ReadsDropped  = MarkDropped
	ReadsReplaced = "replaced"
	ReadsUnsaid   = "unsaid"
)

// What puts a mark in doubt.
const (
	CauseDemand      = "demand"
	CauseEnded       = "ended"
	CausePutOff      = "put_off"
	CauseDropped     = "dropped"
	CauseOpenedAgain = "opened_again"
	CauseBreaks      = "breaks"
	CauseUnlinked    = "unlinked"
	// CauseSlipped is an item that is not to go out any more in a release it was
	// to go out in, or that one came out without. CauseReleased is a release that came
	// out with work for the requirement, and CauseReleaseDropped one of the
	// mark's own that was dropped.
	CauseSlipped        = "slipped"
	CauseReleased       = "released"
	CauseReleaseDropped = "release_dropped"
)

// standsGone is how an item that no longer counts for a requirement stands in
// what a mark considered.
const standsGone = "gone"

// Caps: the characters of what holds and of what does not; the items that
// count for one requirement, those that serve it and those that break it; and
// the edits of its demand that a mark names.
const (
	MaxMarkTextChars = 2000
	maxConsidered    = 2000
	maxEdits         = 200
)

// MarkFields is a mark as a change carries it.
type MarkFields struct {
	Is      string `json:"is"`
	Does    string `json:"does,omitzero"`
	DoesNot string `json:"does_not,omitzero"`
	Since   *Since `json:"since,omitzero"`
	// Confirmed is that it was so when it was written.
	Confirmed bool `json:"confirmed,omitzero"`
	// Considered is what its writer had before them.
	Considered *Considered `json:"considered,omitzero"`
	// Corrects names, by its version, the mark that was wrong.
	Corrects string `json:"corrects,omitzero"`
	// Of is the version of the mark that a same is still so of.
	Of string `json:"of,omitzero"`
}

// Since is from when a mark is true: when the last of its releases came out,
// a day, or since before this was kept.
type Since struct {
	Releases []string `json:"releases,omitzero"`
	Date     string   `json:"date,omitzero"`
	Before   bool     `json:"before,omitzero"`
}

// Considered is what stood behind a requirement when somebody marked it, or
// said that nothing changed: how each item that counts for it stood, by its
// id, and the edits of its demand. What stands otherwise now is a doubt. So no
// clock is asked, and what came from an older machine, or by hand, shows too.
type Considered struct {
	Serves map[string]string `json:"serves,omitempty"`
	Breaks map[string]string `json:"breaks,omitempty"`
	Edits  []string          `json:"edits,omitempty"`
	// Releases is how each of the items was in the releases it named, and
	// Dropped which of the mark's own releases were dropped.
	Releases map[string]map[string]string `json:"releases,omitempty"`
	Dropped  []string                     `json:"dropped,omitempty"`
}

// A Mark is one mark as it is read.
type Mark struct {
	// Version names it, by the change that wrote it.
	Version   string `json:"version"`
	Is        string `json:"is"`
	Does      string `json:"does,omitzero"`
	DoesNot   string `json:"does_not,omitzero"`
	Since     *Since `json:"since,omitzero"`
	Confirmed bool   `json:"confirmed,omitzero"`
	Corrects  string `json:"corrects,omitzero"`
	Of        string `json:"of,omitzero"`
	// Corrected is that a later mark took its place, because it was wrong.
	Corrected bool `json:"corrected,omitzero"`
	Said

	considered *Considered
	// from is the moment it is true from.
	from time.Time
}

// Said is when something was said or done, and by whom.
type Said struct {
	At      time.Time `json:"at"`
	By      string    `json:"by,omitzero"`
	ByID    string    `json:"by_id,omitzero"`
	Session string    `json:"session,omitzero"`
}

// An edit is one change of a demand that nobody said was wording.
type edit struct {
	version string
	Said
}

// A footing is how an item stood after one of its changes, in what a requirement
// asks of it.
type footing struct {
	Said
	version string
	// also is the changes after it that said how it stands though it stood so
	// already: two people who finish one work item at once both did.
	also                     []string
	state, list, roadmap     string
	serves, breaks, releases []string
}

// A Reading is what the page says of a requirement.
type Reading struct {
	Requirement string `json:"requirement"`
	Reads       string `json:"reads"`
	// Mark is the one that counts today, and Coming those said for what is
	// not so yet.
	Mark   *Mark  `json:"mark,omitzero"`
	Coming []Mark `json:"coming,omitzero"`
	// ReplacedBy is the ids of the requirements that take its place, or will
	// once they hold.
	ReplacedBy []string `json:"replaced_by,omitzero"`
	Doubt      *Doubt   `json:"doubt,omitzero"`
}

// A Doubt is why what was said last may not be so any more, the oldest cause
// first.
type Doubt struct {
	Since time.Time `json:"since"`
	After []Cause   `json:"after"`
}

// A Cause is one thing that happened, and the item or the release it happened
// to; neither for an edit of the demand.
type Cause struct {
	Cause string `json:"cause"`
	Item  string `json:"item,omitzero"`
	// Release is the release of the last three; of an item that slipped, the one
	// it was to go out in.
	Release string `json:"release,omitzero"`
	Said
}

func validMark(is string) bool {
	return slices.Contains([]string{MarkHolds, MarkInPart, MarkNot, MarkDropped, MarkSame}, is)
}

// startOf is the first moment of a day, in UTC.
func startOf(day string) (time.Time, bool) {
	if len(day) != len(time.DateOnly) {
		return time.Time{}, false
	}
	t, err := time.Parse(time.RFC3339, day+"T00:00:00Z")
	return t, err == nil
}

// ValidDay reports whether s is a day, as 2026-12-24.
func ValidDay(s string) bool {
	_, ok := startOf(s)
	return ok
}

// HasCome reports whether the day has begun at that moment, wherever it
// begins first: a mark says a day in its writer's time zone, which no file
// carries.
func HasCome(day string, at time.Time) bool {
	from, ok := startOf(day)
	return ok && !from.After(at.Add(14*time.Hour))
}

func (m *MarkFields) sanitize() {
	m.Does, m.DoesNot = *cutBlock(&m.Does, MaxMarkTextChars), *cutBlock(&m.DoesNot, MaxMarkTextChars)
	if m.Is != MarkSame || !ValidVersion(m.Of) {
		m.Of = ""
	}
	if !ValidVersion(m.Corrects) {
		m.Corrects = ""
	}
	if s := m.Since; s != nil {
		var releases []string
		for _, id := range s.Releases {
			if ValidID(id) && !slices.Contains(releases, id) && len(releases) < MaxReleasesNamed {
				releases = append(releases, id)
			}
		}
		switch {
		case len(releases) > 0:
			m.Since = &Since{Releases: releases}
		case ValidDay(s.Date):
			m.Since = &Since{Date: s.Date}
		case s.Before:
			m.Since = &Since{Before: true}
		default:
			m.Since = nil
		}
	}
	if m.Is == MarkSame {
		m.Does, m.DoesNot, m.Since, m.Confirmed = "", "", nil, false
	}
	if m.Considered != nil {
		m.Considered.sanitize()
	}
}

func (c *Considered) sanitize() {
	for _, stood := range []*map[string]string{&c.Serves, &c.Breaks} {
		clean := map[string]string{}
		for _, id := range slices.Sorted(maps.Keys(*stood)) {
			if ValidID(id) && validStand((*stood)[id]) && len(clean) < maxConsidered {
				clean[id] = (*stood)[id]
			}
		}
		*stood = clean
	}
	var edits []string
	for _, v := range c.Edits {
		if ValidVersion(v) && !slices.Contains(edits, v) && len(edits) < maxEdits {
			edits = append(edits, v)
		}
	}
	c.Edits = edits
	releases := map[string]map[string]string{}
	for _, id := range slices.Sorted(maps.Keys(c.Releases)) {
		in := map[string]string{}
		for _, release := range slices.Sorted(maps.Keys(c.Releases[id])) {
			if word := c.Releases[id][release]; ValidID(release) && validIn(word) && len(in) < MaxReleasesNamed {
				in[release] = word
			}
		}
		if ValidID(id) && len(in) > 0 && len(releases) < maxConsidered {
			releases[id] = in
		}
	}
	c.Releases = releases
	var dropped []string
	for _, id := range c.Dropped {
		if ValidID(id) && !slices.Contains(dropped, id) && len(dropped) < MaxReleasesNamed {
			dropped = append(dropped, id)
		}
	}
	c.Dropped = dropped
}

func validStand(s string) bool {
	return slices.Contains([]string{StandsOnLists, StateLater, StateDone, StateDropped, StateEnded, standsGone}, s)
}

func validIn(s string) bool {
	return slices.Contains([]string{InPlanned, InCarried, InWithout, InUnsaid, InEarlier}, s)
}

// markWords says a mark in the history's words.
func markWords(m *MarkFields) string {
	said := map[string]string{
		MarkHolds: "said that it holds", MarkInPart: "said that it holds in part", MarkNot: "said that it does not hold",
		MarkDropped: "said that it was dropped", MarkSame: "said that nothing changed",
	}[m.Is]
	if m.Corrects != "" {
		said += ", in the place of a mark that was wrong"
	}
	return said
}

// said is when a change was written and by whom.
func (b *Board) said(c *Change) Said {
	by, byID := b.writer(c)
	return Said{At: c.At, By: by, ByID: byID, Session: c.Session}
}

// mark adds the mark a change carries, and says so.
func (r *Requirement) mark(c *Change, said Said) []string {
	m := c.Mark
	if m == nil {
		return nil
	}
	r.Marks = append(r.Marks, Mark{
		Version: c.version(), Is: m.Is, Does: m.Does, DoesNot: m.DoesNot, Since: m.Since, Confirmed: m.Confirmed,
		Corrects: m.Corrects, Of: m.Of, Said: said, considered: m.Considered,
	})
	return []string{markWords(m)}
}

// correct says of each mark whether a later one corrected it.
func (r *Requirement) correct() {
	for i := range r.Marks {
		for j := i - 1; j >= 0 && r.Marks[i].Corrects != ""; j-- {
			if wrong := &r.Marks[j]; wrong.Version == r.Marks[i].Corrects {
				wrong.Corrected = true
				break
			}
		}
	}
}

// today reports whether a mark says something of today, or of a day before it.
func (m *Mark) today() bool {
	return m.Confirmed && !m.Corrected && m.Is != MarkSame
}

// date says from when each of a requirement's marks is true. One that is said of
// the moment it was written at comes after every mark before it in the order
// they were written in, though the clock of another machine ran ahead: its
// writer had read them.
func (b *Board) date(r *Requirement) {
	var last time.Time
	for i := range r.Marks {
		m := &r.Marks[i]
		m.from = b.since(m)
		if m.from.Equal(m.At) && m.from.Before(last) {
			m.from = last
		}
		if m.today() && m.from.After(last) {
			last = m.from
		}
	}
}

// since is the end of a mark's day, or when it was written if that was earlier,
// or if it names none; when the last of its releases came out; and when it was
// written if one of them is not out, or not on this machine yet.
func (b *Board) since(m *Mark) time.Time {
	switch {
	case m.Since == nil:
		return m.At
	case m.Since.Before:
		return time.Time{}
	case m.Since.Date != "":
		return moment(m.Since.Date, m.At)
	}
	var last time.Time
	for _, id := range m.Since.Releases {
		r := b.Release(id)
		if r == nil || !r.Out() {
			return m.At
		}
		if r.at.After(last) {
			last = r.at
		}
	}
	return last
}

// moments is what a mark is said of: its releases, its day, "before" or, with
// none of them, "" for when it was written.
func (s *Since) moments() []string {
	switch {
	case s == nil:
		return []string{""}
	case s.Before:
		return []string{"before"}
	case s.Date != "":
		return []string{s.Date}
	}
	return s.Releases
}

// everHeld reports whether a mark that stands said once that it holds.
func (r *Requirement) everHeld() bool {
	return slices.ContainsFunc(r.Marks, func(m Mark) bool { return m.today() && m.Is == MarkHolds })
}

// Mark is the one that counts today: of the confirmed ones the latest by the
// moment it is true from, then by the order they were written in; nil when
// nobody has said.
func (r *Requirement) Mark() *Mark {
	var last *Mark
	for i := range r.Marks {
		if m := &r.Marks[i]; m.today() && (last == nil || !m.from.Before(last.from)) {
			last = m
		}
	}
	return last
}

// MarkNamed is the mark with that version, nil when it has none.
func (r *Requirement) MarkNamed(version string) *Mark {
	for i := range r.Marks {
		if r.Marks[i].Version == version {
			return &r.Marks[i]
		}
	}
	return nil
}

// Reading is how the page reads a requirement.
func (b *Board) Reading(r *Requirement) Reading {
	out := Reading{Requirement: r.ID, Reads: ReadsUnsaid, Mark: r.Mark(), Coming: r.coming()}
	replaced := false
	for _, by := range b.requirements {
		if by.Replaces != r.ID || by.ID == r.ID {
			continue
		}
		held := by.everHeld()
		if last := by.Mark(); held || last == nil || last.Is != MarkDropped {
			out.ReplacedBy = append(out.ReplacedBy, by.ID)
		}
		replaced = replaced || held
	}
	switch {
	case replaced:
		out.Reads = ReadsReplaced
	case out.Mark == nil:
	case out.Mark.Is == MarkNot:
		out.Reads = ReadsNotYet
		if r.heldBefore(out.Mark) {
			out.Reads = ReadsNoLonger
		}
	default:
		out.Reads = out.Mark.Is
	}
	if !replaced && out.Mark != nil && out.Mark.Is != MarkDropped {
		out.Doubt = b.doubt(r, out.Mark)
	}
	return out
}

// heldBefore reports whether it held, or held in part, before the mark last.
func (r *Requirement) heldBefore(last *Mark) bool {
	return slices.ContainsFunc(r.Marks, func(m Mark) bool {
		return m.today() && (m.Is == MarkHolds || m.Is == MarkInPart) && !m.from.After(last.from)
	})
}

// coming is the marks that were said ahead: of each release, or of each other
// moment, the last one said, when nobody has confirmed it.
func (r *Requirement) coming() []Mark {
	var out []Mark
	for i, m := range r.Marks {
		counts := func(m Mark) bool { return !m.Corrected && m.Is != MarkSame }
		if !counts(m) || m.Confirmed {
			continue
		}
		last := func(of string) bool {
			return !slices.ContainsFunc(r.Marks[i+1:], func(next Mark) bool { return counts(next) && slices.Contains(next.Since.moments(), of) })
		}
		if slices.ContainsFunc(m.Since.moments(), last) {
			out = append(out, m)
		}
	}
	return out
}

// stood is how the item stood after a step, by itself.
func (b *Board) stood(s *footing) string { return b.standsBySelf(s.state, s.list) }

// follow adds a step when the change left the item otherwise than the last.
func (it *Item) follow(c *Change, said Said) {
	now := footing{Said: said, version: c.version(), releases: it.Releases, state: it.State, list: it.List, roadmap: it.Roadmap, serves: it.Serves, breaks: it.Breaks}
	if n := len(it.trail); n > 0 {
		had := &it.trail[n-1]
		if had.state == now.state && had.list == now.list && had.roadmap == now.roadmap &&
			slices.Equal(had.serves, now.serves) && slices.Equal(had.breaks, now.breaks) && slices.Equal(had.releases, now.releases) {
			if c.Set != nil && (c.Set.State != nil || c.Set.List != nil || c.Set.Closed != nil) {
				had.also = append(had.also, now.version)
			}
			return
		}
	}
	it.trail = append(it.trail, now)
}

// turned is the change after which the item stands as it does now: of its own,
// of its roadmap item's when that one put it off, or the hiding of its list.
// Not itself is how it stands whatever its roadmap item does.
func (b *Board) turned(it *Item, itself bool) Said {
	i := len(it.trail) - 1
	word := b.stood(&it.trail[i])
	var above *Item
	if itself && word == StandsOnLists && b.Stands(it) == StateLater {
		above = b.RoadmapOf(it)
	}
	for i > 0 {
		had := &it.trail[i-1]
		if b.stood(had) != word || above != nil && (had.roadmap != above.ID || b.InProgress(had.list)) {
			break
		}
		i--
	}
	at := it.trail[i].Said
	if above != nil {
		if put := b.turned(above, true); put.At.After(at.At) {
			return put
		}
	}
	if hid, ok := b.hid[it.List]; ok && it.State == StateOpen && word == StateLater && hid.At.After(at.At) {
		return hid
	}
	return at
}

// crossed is the last step of the item from which on what in reads is no
// longer what it was: in before it and not after it, or the other way round;
// nil when there is none.
func (it *Item) crossed(into bool, in func(*footing) bool) *footing {
	if i := it.crossedAt(into, in); i >= 0 {
		return &it.trail[i]
	}
	return nil
}

// crossedAt is the place of that step, -1 when there is none.
func (it *Item) crossedAt(into bool, in func(*footing) bool) int {
	for i := len(it.trail) - 1; i >= 0; i-- {
		before := i > 0 && in(&it.trail[i-1])
		if now := in(&it.trail[i]); now == into && before != into {
			return i
		}
	}
	return -1
}

// changedWithin reports whether the item stood otherwise at the step by which
// in stopped being so, as crossed finds it, than when it had begun to be.
func (b *Board) changedWithin(it *Item, in func(*footing) bool) bool {
	left := it.crossedAt(false, in)
	began := left - 1
	for began > 0 && in(&it.trail[began-1]) {
		began--
	}
	return b.stood(&it.trail[left]) != b.stood(&it.trail[began])
}

// behind is every item that ever served a requirement, that ever broke one and
// that was ever under a roadmap item, by the other's id.
type behind struct {
	serving, breaking, under map[string][]*Item
}

func (b *Board) link() {
	b.at = make(map[string]int, len(b.Items))
	for i, it := range b.Items {
		b.at[it.ID] = i
	}
	b.saidIn = map[string][]*Release{}
	for _, r := range b.releases {
		for id := range r.says {
			b.saidIn[id] = append(b.saidIn[id], r)
		}
	}
	if len(b.requirements) == 0 {
		return
	}
	b.behind = behind{serving: map[string][]*Item{}, breaking: map[string][]*Item{}, under: map[string][]*Item{}}
	add := func(to map[string][]*Item, id string, it *Item) {
		if had := to[id]; len(had) == 0 || had[len(had)-1] != it {
			to[id] = append(had, it)
		}
	}
	for _, it := range b.Items {
		for i := range it.trail {
			s := &it.trail[i]
			for _, id := range s.serves {
				add(b.behind.serving, id, it)
			}
			for _, id := range s.breaks {
				add(b.behind.breaking, id, it)
			}
			if s.roadmap != "" && !it.IsRoadmap() {
				add(b.behind.under, s.roadmap, it)
			}
		}
	}
}

// byID puts the items in the order of their ids, each once, and keeps the
// first that count.
func byID(items []*Item) []*Item {
	slices.SortFunc(items, func(x, y *Item) int { return cmp.Compare(x.ID, y.ID) })
	items = slices.Compact(items)
	return items[:min(len(items), maxConsidered)]
}

// counted is every item that ever counted for the requirement by what it was
// for: those that served it, and those under one of them.
func (b *Board) counted(r *Requirement) []*Item {
	all := slices.Clone(b.behind.serving[r.ID])
	for _, it := range b.behind.serving[r.ID] {
		if it.IsRoadmap() {
			all = append(all, b.behind.under[it.ID]...)
		}
	}
	return byID(all)
}

// servesFor is how an item stands in what the requirement asks of those that
// serve it, and whether it serves it itself; standsGone for one that no longer
// counts.
func (b *Board) servesFor(it *Item, r *Requirement) (word string, itself bool) {
	if slices.Contains(it.Serves, r.ID) {
		return b.Stands(it), true
	}
	if above := b.RoadmapOf(it); above != nil && slices.Contains(above.Serves, r.ID) {
		// That its roadmap item was put off is said of that one.
		return b.standsBySelf(it.State, it.List), false
	}
	return standsGone, false
}

// Considers is what a mark of the requirement written now considers.
func (b *Board) Considers(r *Requirement) *Considered {
	c := &Considered{Serves: map[string]string{}, Breaks: map[string]string{}, Releases: map[string]map[string]string{}}
	for _, it := range b.counted(r) {
		c.Serves[it.ID], _ = b.servesFor(it, r)
	}
	for _, it := range byID(slices.Clone(b.behind.breaking[r.ID])) {
		c.Breaks[it.ID] = standsGone
		if slices.Contains(it.Breaks, r.ID) {
			c.Breaks[it.ID] = b.Stands(it)
		}
	}
	for _, e := range r.edits[max(0, len(r.edits)-maxEdits):] {
		c.Edits = append(c.Edits, e.version)
	}
	for _, it := range b.carriable(r) {
		if in := b.inReleases(it); in != nil {
			c.Releases[it.ID] = in
		}
	}
	return c
}

// answered is what the mark of today considered, and every answer that it is
// still so: of each item how it stood at the last that had it. An answer
// belongs to the mark that it was given to, and counts for no other: whoever
// said that nothing changed since one had not read the next.
func (r *Requirement) answered(today *Mark) Considered {
	all := Considered{Serves: map[string]string{}, Breaks: map[string]string{}, Releases: map[string]map[string]string{}}
	add := func(had *Considered) {
		if had == nil {
			return
		}
		for _, words := range []map[string]string{had.Serves, had.Breaks} {
			for id := range words {
				// An item that it had and that named no release then is in none.
				delete(all.Releases, id)
			}
		}
		maps.Copy(all.Serves, had.Serves)
		maps.Copy(all.Breaks, had.Breaks)
		maps.Copy(all.Releases, had.Releases)
		all.Dropped = append(all.Dropped, had.Dropped...)
		all.Edits = append(all.Edits, had.Edits...)
	}
	add(today.considered)
	for i := range r.Marks {
		if m := &r.Marks[i]; m.Is == MarkSame && m.Of == today.Version {
			add(m.considered)
		}
	}
	return all
}

// Seen reports whether everything behind the requirement stands as it did at
// the last answer over its mark of today: to give that answer again would say
// nothing.
func (b *Board) Seen(r *Requirement) bool {
	today := r.Mark()
	if today == nil {
		return false
	}
	had, now := r.answered(today), b.Considers(r)
	for _, words := range [][2]map[string]string{{now.Serves, had.Serves}, {now.Breaks, had.Breaks}} {
		for id, word := range words[0] {
			if words[1][id] != word || !maps.Equal(now.Releases[id], had.Releases[id]) {
				return false
			}
		}
	}
	unseen := func(now, had []string) bool {
		return slices.ContainsFunc(now, func(id string) bool { return !slices.Contains(had, id) })
	}
	return !unseen(now.Edits, had.Edits) && !unseen(b.dropped(today.Since), had.Dropped)
}

func isEnded(stands string) bool {
	return stands == StateDone || stands == StateDropped || stands == StateEnded
}

// doubt is what stands otherwise than when somebody last said that today's
// mark is so; nil when nothing does.
func (b *Board) doubt(r *Requirement, today *Mark) *Doubt {
	had, moved := r.answered(today), map[string]bool{}
	var after []Cause
	if today.Is != MarkNot {
		for _, e := range r.edits[max(0, len(r.edits)-maxEdits):] {
			if !slices.Contains(had.Edits, e.version) {
				after = append(after, Cause{Cause: CauseDemand, Said: e.Said})
			}
		}
	}
	add := func(it *Item, cause string, said Said) {
		if cause != "" {
			after = append(after, Cause{Cause: cause, Item: it.ID, Said: said})
			moved[it.ID] = true
		}
	}
	for _, it := range b.counted(r) {
		was, seen := had.Serves[it.ID]
		word, itself := b.servesFor(it, r)
		if word != standsGone {
			if !seen || was == standsGone {
				was = b.before(it, r, itself)
			}
			add(it, servesCause(was, word, itself), b.turned(it, itself))
		} else if left := b.left(it, r, was, seen); left != nil {
			add(it, CauseUnlinked, left.Said)
		}
	}
	breaks := func(s *footing) bool { return slices.Contains(s.breaks, r.ID) }
	for _, it := range byID(slices.Clone(b.behind.breaking[r.ID])) {
		was, seen := had.Breaks[it.ID]
		if slices.Contains(it.Breaks, r.ID) {
			cause := breaksCause(was, b.Stands(it), today.Is, b.inOut(it))
			said := b.turned(it, true)
			if cause == CauseBreaks {
				said = it.crossed(true, breaks).Said
			}
			add(it, cause, said)
			continue
		}
		left := it.crossed(false, breaks)
		if was == standsGone || was == StateDone {
			continue
		}
		if stood := b.stood(left); seen || stood != StandsOnLists && stood != StateDone && b.changedWithin(it, breaks) {
			add(it, CauseUnlinked, left.Said)
		}
	}
	after = append(after, b.releaseCauses(r, today, &had, moved)...)
	if len(after) == 0 {
		return nil
	}
	slices.SortStableFunc(after, func(x, y Cause) int {
		return cmp.Or(x.At.Compare(y.At), cmp.Compare(x.Cause, y.Cause), cmp.Compare(x.Item, y.Item), cmp.Compare(x.Release, y.Release))
	})
	return &Doubt{Since: after[0].At, After: after}
}

// before is how the item stood when it began to count for the requirement: to
// say what finished work was for changes nothing that was said, and to open it
// again after that does. Its own changes are held against each other by their
// order, and only those of two things by their times.
func (b *Board) before(it *Item, r *Requirement, itself bool) string {
	serves := func(s *footing) bool { return slices.Contains(s.serves, r.ID) }
	if itself {
		at := it.crossedAt(true, serves)
		return b.stoodAt(it, at-1, it.trail[at].At, true)
	}
	above := b.RoadmapOf(it)
	at := it.crossedAt(true, func(s *footing) bool { return s.roadmap == above.ID })
	when := it.trail[at].At
	if since := above.crossed(true, serves).At; since.After(when) {
		when = since
		for at < len(it.trail) && it.trail[at].At.Before(when) {
			at++
		}
	}
	return b.stoodAt(it, at-1, when, false)
}

// stoodAt is how the item stood after its step i, at the time when; before the
// first, as it was made. Itself is with what its roadmap item did to it then.
func (b *Board) stoodAt(it *Item, i int, when time.Time, itself bool) string {
	s := &it.trail[max(i, 0)]
	word := b.stood(s)
	if hid, ok := b.hid[s.list]; ok && word == StateLater && s.state == StateOpen && !hid.At.Before(when) {
		word = StandsOnLists
	}
	above := b.ByID(s.roadmap)
	if !itself || word != StandsOnLists || b.InProgress(s.list) || it.IsRoadmap() || above == nil || !above.IsRoadmap() {
		return word
	}
	at := 0
	for at < len(above.trail) && above.trail[at].At.Before(when) {
		at++
	}
	if b.stoodAt(above, at-1, when, false) == StateLater {
		return StateLater
	}
	return word
}

// dropped is those of the releases a mark is said of that were dropped.
func (b *Board) dropped(since *Since) []string {
	var out []string
	if since == nil {
		return nil
	}
	for _, id := range since.Releases {
		if r := b.Release(id); r != nil && r.Dropped {
			out = append(out, id)
		}
	}
	return out
}

// carriable is every item whose releases matter to a requirement: those that
// count for it and those that break it.
func (b *Board) carriable(r *Requirement) []*Item {
	return byID(append(b.counted(r), b.behind.breaking[r.ID]...))
}

// inOut reports whether every release that counts for the item is out with it.
func (b *Board) inOut(it *Item) bool {
	for _, word := range b.inReleases(it) {
		if word != InCarried && word != InEarlier {
			return false
		}
	}
	return true
}

// began is the place of the step by which the item began to count for the
// requirement, -1 for one that does not count now.
func (b *Board) began(it *Item, r *Requirement) int {
	serves := func(s *footing) bool { return slices.Contains(s.serves, r.ID) }
	switch {
	case slices.Contains(it.Serves, r.ID):
		return it.crossedAt(true, serves)
	case slices.Contains(it.Breaks, r.ID):
		return it.crossedAt(true, func(s *footing) bool { return slices.Contains(s.breaks, r.ID) })
	}
	above := b.RoadmapOf(it)
	if above == nil || !slices.Contains(above.Serves, r.ID) {
		return -1
	}
	at := it.crossedAt(true, func(s *footing) bool { return s.roadmap == above.ID })
	since := above.crossed(true, serves).At
	for at+1 < len(it.trail) && !it.trail[at+1].At.After(since) {
		at++
	}
	return at
}

// releaseCauses is what happened to the releases that the work is to go out
// in: an item left one, or it came out without it; one came out with work for
// the requirement; or one of the mark's own was dropped. moved is the items
// that are a cause already, by how they stand.
func (b *Board) releaseCauses(r *Requirement, today *Mark, had *Considered, moved map[string]bool) []Cause {
	var out []Cause
	released := map[string]Said{}
	for _, it := range b.carriable(r) {
		began := b.began(it, r)
		if began < 0 {
			continue
		}
		_, serves := had.Serves[it.ID]
		_, breaks := had.Breaks[it.ID]
		seen := serves && had.Serves[it.ID] != standsGone || breaks && had.Breaks[it.ID] != standsGone
		was := had.Releases[it.ID]
		if !seen {
			// What it named since it began to count, it was to go out in.
			was = map[string]string{}
			for _, s := range it.trail[began:] {
				for _, id := range s.releases {
					was[id] = InPlanned
				}
			}
		}
		now := b.inReleases(it)
		stands := b.Stands(it)
		for _, id := range slices.Sorted(maps.Keys(now)) {
			if now[id] != InCarried || was[id] == InCarried {
				continue
			}
			said := b.Release(id).says[it.ID].Said
			if !seen && said.At.Before(it.trail[began].At) {
				continue
			}
			if last, ok := released[id]; !ok || said.At.After(last.At) {
				released[id] = said
			}
		}
		if moved[it.ID] || stands != StandsOnLists && stands != StateDone {
			continue
		}
		for _, id := range slices.Sorted(maps.Keys(was)) {
			if slipped := b.slipped(it, id, was[id], now[id]); slipped != nil && (seen || !slipped.At.Before(it.trail[began].At)) {
				out = append(out, Cause{Cause: CauseSlipped, Item: it.ID, Release: id, Said: *slipped})
			}
		}
	}
	for _, id := range slices.Sorted(maps.Keys(released)) {
		out = append(out, Cause{Cause: CauseReleased, Release: id, Said: released[id]})
	}
	for _, id := range b.dropped(today.Since) {
		if !slices.Contains(had.Dropped, id) {
			out = append(out, Cause{Cause: CauseReleaseDropped, Release: id, Said: b.Release(id).dropped})
		}
	}
	return out
}

// slipped is what took an item out of a release between how it was in it at
// the last answer and how it is now; nil when nothing did.
func (b *Board) slipped(it *Item, id, was, now string) *Said {
	r := b.Release(id)
	switch {
	case now == InWithout && was != InWithout:
		said := r.says[it.ID].Said
		return &said
	case now == "" && (was == InCarried || was == InEarlier) && r != nil:
		// It was out, and that was taken back.
		if r.Dropped {
			return &r.dropped
		}
		if says, ok := r.says[it.ID]; ok && says.version == "" {
			return &says.Said
		}
		return nil
	case now != "" || was != InPlanned:
		return nil
	case r != nil && r.Dropped && slices.Contains(it.Releases, id):
		return &r.dropped
	}
	if at := it.crossed(false, func(s *footing) bool { return slices.Contains(s.releases, id) }); at != nil {
		return &at.Said
	}
	return nil
}

// servesCause is what happened to an item that counts for a requirement
// between how it stood at the last answer, or when it began to count, and how
// it stands now. What is done under a roadmap item that is not is no cause:
// work goes on as it was meant to.
func servesCause(was, now string, itself bool) string {
	switch {
	case was == now:
		return ""
	case now == StateLater:
		return CausePutOff
	case now == StateDropped:
		return CauseDropped
	case itself && isEnded(now):
		return CauseEnded
	case now == StandsOnLists && (was == StateDone || itself && isEnded(was)):
		return CauseOpenedAgain
	}
	return ""
}

// breaksCause is the same of an item that breaks it: in doubt while no answer
// had it and it is not done and out, and again when it was dropped, came back, or was mended while the
// mark still says that something is missing.
func breaksCause(was, now, today string, out bool) string {
	unseen := was == "" || was == standsGone
	switch {
	case was == now, unseen && now == StateDone && out:
		return ""
	case unseen:
		return CauseBreaks
	case now == StateDropped:
		return CauseDropped
	case now == StateEnded, now == StateDone && today != MarkHolds:
		return CauseEnded
	case now != StateDone && was == StateDone:
		return CauseOpenedAgain
	}
	return ""
}

// left is the step by which an item stopped counting for a requirement, when
// that is a cause: somebody who tidies up answers no doubt by it. One that no
// answer had, and that was open, or stood as it did when it was named, with
// nothing given up under it, was named by mistake.
func (b *Board) left(it *Item, r *Requirement, was string, seen bool) *footing {
	if was == standsGone {
		return nil
	}
	givenUp := func(stands string) bool { return stands == StateLater || stands == StateDropped }
	serves := func(s *footing) bool { return slices.Contains(s.serves, r.ID) }
	if at := it.crossed(false, serves); at != nil {
		under := slices.ContainsFunc(b.behind.under[it.ID], func(w *Item) bool {
			return givenUp(b.standsBySelf(w.State, w.List))
		})
		if seen || b.stood(at) != StandsOnLists && b.changedWithin(it, serves) || it.IsRoadmap() && under {
			return at
		}
		return nil
	}
	// Under a roadmap item that serves it still: this one was taken off. When
	// it is the other that stopped serving, that one says so.
	under := func(s *footing) bool {
		above := b.ByID(s.roadmap)
		return above != nil && above.IsRoadmap() && slices.Contains(above.Serves, r.ID)
	}
	i := it.crossedAt(false, under)
	if i < 0 {
		return nil
	}
	// Unless an answer had this work, it is held against how it stood when it
	// began to count: under one that served the requirement by then. One that
	// came to serve it later says nothing of what was given up before.
	at, began := &it.trail[i], i
	for began > 0 && under(&it.trail[began-1]) && b.ByID(it.trail[began-1].roadmap).servedAt(it.trail[began].At, r.ID) {
		began--
	}
	stood := b.stood(at)
	if stood != StateDone && (seen || givenUp(stood) && began < i && stood != b.stood(&it.trail[began])) {
		return at
	}
	return nil
}

// IsSo reports whether what is said from that moment on is so already.
func (b *Board) IsSo(since *Since, at time.Time) bool {
	switch {
	case since == nil, since.Before:
		return true
	case since.Date != "":
		return HasCome(since.Date, at)
	}
	return !slices.ContainsFunc(since.Releases, func(id string) bool { r := b.Release(id); return r == nil || !r.Out() })
}

// servedAt reports whether the item served the requirement at that moment.
func (it *Item) servedAt(when time.Time, id string) bool {
	for i := len(it.trail) - 1; i >= 0; i-- {
		if s := &it.trail[i]; !s.At.After(when) {
			return slices.Contains(s.serves, id)
		}
	}
	return false
}

// Mark writes what who says of the requirement, with what stood behind it. A
// day that has not come is no mark of today: the caller refuses it.
func (s Store) Mark(b *Board, r *Requirement, m MarkFields, comment string, who Author) error {
	at := s.now()
	s.Now = func() time.Time { return at }
	m.Considered = b.Considers(r)
	since := m.Since
	if last := r.Mark(); m.Is == MarkSame && last != nil {
		m.Of, since = last.Version, last.Since
	}
	m.Considered.Dropped = b.dropped(since)
	m.Confirmed = m.Is != MarkSame && b.IsSo(m.Since, at)
	return s.next(RequirementsDir, &r.Record, &Change{Mark: &m, Comment: comment}, who)
}

// Questions is what was open on a board before an act: the causes that no
// answer had, by requirement, and the items that were done. Its zero value
// is of a board with no requirement, where nothing is asked.
type Questions struct {
	causes map[string][]Cause
	done   map[string]bool
	reads  map[string]string
}

// Questions is what is open on the board now.
func (b *Board) Questions() Questions {
	if len(b.requirements) == 0 {
		return Questions{}
	}
	q := Questions{causes: map[string][]Cause{}, done: map[string]bool{}, reads: map[string]string{}}
	for _, r := range b.requirements {
		reading := b.Reading(r)
		if q.reads[r.ID] = reading.Reads; reading.Doubt != nil {
			q.causes[r.ID] = reading.Doubt.After
		}
	}
	for _, it := range b.Items {
		q.done[it.ID] = b.Stands(it) == StateDone
	}
	return q
}

// A Question is a requirement that an act left with a question: New is what puts
// in doubt what was said of it and did not before, and Done the items that
// serve it and became done while nobody has said whether it holds.
type Question struct {
	Requirement string   `json:"requirement"`
	New         []Cause  `json:"new,omitzero"`
	Done        []string `json:"done,omitzero"`
}

// is reports whether two are one question: the same thing happened to the same
// item or release, though it happened to it again; and of the demand, the same
// edit.
func (c Cause) is(o Cause) bool {
	return c.Cause == o.Cause && c.Item == o.Item && c.Release == o.Release && (c.Cause != CauseDemand || c.At.Equal(o.At))
}

// Answered is the causes that were open for a requirement and are not now:
// what whoever answered is told, because one may have come while they read.
func (b *Board) Answered(before Questions, requirement string) []Cause {
	var now []Cause
	if r := b.Requirement(requirement); r != nil {
		if doubt := b.Reading(r).Doubt; doubt != nil {
			now = doubt.After
		}
	}
	return slices.DeleteFunc(slices.Clone(before.causes[requirement]), func(c Cause) bool { return slices.ContainsFunc(now, c.is) })
}

// ToSay is what the board leaves to say that was not open before, of every
// requirement of a project that is not dropped, in the board's order.
func (b *Board) ToSay(before Questions) []Question {
	if before.done == nil {
		return nil
	}
	var out []Question
	for _, r := range b.requirements {
		if p := b.Project(r.Project); p == nil || p.Dropped {
			continue
		}
		ask := Question{Requirement: r.ID}
		reading := b.Reading(r)
		if reading.Doubt != nil {
			for _, cause := range reading.Doubt.After {
				if !slices.ContainsFunc(before.causes[r.ID], cause.is) {
					ask.New = append(ask.New, cause)
				}
			}
		} else if reading.Reads == ReadsUnsaid {
			for _, it := range b.Serving(r.ID) {
				if b.Stands(it) == StateDone && !before.done[it.ID] {
					ask.Done = append(ask.Done, it.ID)
				}
			}
		}
		if len(ask.New)+len(ask.Done) > 0 {
			out = append(out, ask)
		}
	}
	return out
}

// A Turned is a requirement that reads otherwise after an act than before it.
type Turned struct {
	Requirement string `json:"requirement"`
	Was         string `json:"was"`
	Reads       string `json:"reads"`
}

// Turned is each requirement that reads otherwise than before, though nobody
// marked it: a release that came out on another day, or was dropped, changes
// the order of the marks that were said of it. In the page's order.
func (b *Board) Turned(before Questions) []Turned {
	var out []Turned
	for _, r := range b.requirements {
		if p := b.Project(r.Project); p == nil || p.Dropped {
			continue
		}
		if was, reads := before.reads[r.ID], b.Reading(r).Reads; was != "" && was != reads {
			out = append(out, Turned{Requirement: r.ID, Was: was, Reads: reads})
		}
	}
	return out
}
