package workitem

import (
	"cmp"
	"fmt"
	"maps"
	"slices"
	"strconv"
	"strings"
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
	// MarkTakenBack takes an answer back: the one it names counts for nothing,
	// as if nobody had given it, and nothing is said in its place.
	MarkTakenBack = "taken_back"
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
	// maxAnswers is how many answers one names that did not know each other. The
	// latest are named; one that is left out counts on, and the next answer
	// names it.
	maxAnswers = 200
	// maxAsked is how many questions an answer that a mark is still so says its
	// writer was asked: the oldest. One it leaves out it was not asked, which
	// matters only once an answer before it is taken back.
	maxAsked = 200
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
	// Of is the version of the mark that a same is still so of, or of the
	// answer that is taken back.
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
//
// Answers is the answers that its writer had before them: the versions of the
// marks and of the sames that no other of them named. Read is how far they had
// read each item and the roadmap item over it. An answer takes the place of those it knew, and of what those
// knew, for all work of which its writer had read every change there was; of two
// that did not know each other both count (see views). One that names none knew
// none.
type Considered struct {
	Answers []string          `json:"answers,omitempty"`
	Read    map[string]string `json:"read,omitempty"`
	Serves  map[string]string `json:"serves,omitempty"`
	Breaks  map[string]string `json:"breaks,omitempty"`
	Edits   []string          `json:"edits,omitempty"`
	// Releases is how each of the items was in the releases it named, and
	// Dropped which of the mark's own releases were dropped.
	Releases map[string]map[string]string `json:"releases,omitempty"`
	Dropped  []string                     `json:"dropped,omitempty"`
	// Asked is, of an answer that a mark is still so, the questions that its
	// writer was asked, each as Cause.asked writes it. When an answer that they
	// took for good turns out to be none, theirs answers these and no other (see
	// partly).
	Asked []string `json:"asked,omitempty"`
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
	// Decided names the decision that it follows from.
	Decided *DecisionRef `json:"decided,omitzero"`
	// Corrected is that a later mark took its place, because it was wrong.
	Corrected bool `json:"corrected,omitzero"`
	// TakenBack is that somebody took it back.
	TakenBack bool `json:"taken_back,omitzero"`
	Said

	// lapsed is that it counts for nothing: it was taken back, or the mark that
	// it was said over was. Whatever reads an answer asks this (or Gone), and
	// never TakenBack, which is only how that came.
	lapsed bool

	considered *Considered
	// knew is the places of the answers that its writer had before them.
	knew []int
	// from is the moment it is true from.
	from time.Time
}

// Said is when something was said or done, and by whom.
type Said struct {
	At      time.Time `json:"at"`
	By      string    `json:"by,omitzero"`
	ByID    string    `json:"by_id,omitzero"`
	Session string    `json:"session,omitzero"`
	// Theirs is there for what was done in another tool.
	Theirs *Theirs `json:"theirs,omitzero"`
}

// An edit is one change of a demand that nobody said was wording.
type edit struct {
	version string
	decided *DecisionRef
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
	Mark *Mark `json:"mark,omitzero"`
	// Same is the last that somebody said that Mark is still so.
	Same   *Still `json:"same,omitzero"`
	Coming []Mark `json:"coming,omitzero"`
	// ReplacedBy is the ids of the requirements that take its place, or will
	// once they hold.
	ReplacedBy []string `json:"replaced_by,omitzero"`
	Doubt      *Doubt   `json:"doubt,omitzero"`
}

// Still is one answer that a mark is still so, and the version that takes it
// back.
type Still struct {
	Version string `json:"version"`
	Said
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
	// edit is the version of the edit of the demand.
	edit string
}

// asked is the question in one line, its words with a space between them: an
// edit of the demand by its version, and else what happened to which item or
// release, and when.
func (c Cause) asked() string {
	if c.Cause == CauseDemand {
		return c.Cause + " " + c.edit
	}
	words := []string{c.Cause}
	for _, id := range []string{c.Item, c.Release} {
		if id != "" {
			words = append(words, id)
		}
	}
	return strings.Join(append(words, c.At.UTC().Format(time.RFC3339Nano)), " ")
}

// answers reports whether an answer to that question, as asked wrote it,
// answers this cause. A release that came out with work for the requirement is
// one question, whichever of its items somebody had not seen.
func (c Cause) answers(asked string) bool {
	if c.asked() == asked {
		return true
	}
	what, when, ok := strings.Cut(asked, " "+c.Release+" ")
	at, err := time.Parse(time.RFC3339Nano, when)
	return ok && err == nil && c.Cause == CauseReleased && what == CauseReleased && !c.At.After(at)
}

// validAsked reports whether a line reads as asked writes one.
func validAsked(line string) bool {
	words := strings.Split(line, " ")
	last := words[len(words)-1]
	if words[0] == CauseDemand {
		return len(words) == 2 && ValidVersion(last)
	}
	at, err := time.Parse(time.RFC3339Nano, last)
	return len(words) >= 3 && len(words) <= 4 && err == nil && at.UTC().Format(time.RFC3339Nano) == last &&
		!slices.ContainsFunc(words[1:len(words)-1], func(id string) bool { return !ValidID(id) })
}

func validMark(is string) bool {
	return slices.Contains([]string{MarkHolds, MarkInPart, MarkNot, MarkDropped, MarkSame, MarkTakenBack}, is)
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
	taken := m.Is == MarkTakenBack
	if m.Is != MarkSame && !taken || !ValidVersion(m.Of) {
		m.Of = ""
	}
	if taken || !ValidVersion(m.Corrects) {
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
	if m.Is == MarkSame || taken {
		m.Does, m.DoesNot, m.Since, m.Confirmed = "", "", nil, false
	}
	if m.Considered != nil {
		m.Considered.sanitize()
	}
}

// readTo is how far somebody has read an item: the version of its last change,
// how many changes it had, and how many of those said how it stands.
type readTo struct {
	last          string
	all, standing int
}

func (r readTo) String() string { return fmt.Sprintf("%s.%d.%d", r.last, r.all, r.standing) }

// parseRead reads what String wrote; ok is false for any other text.
func parseRead(text string) (r readTo, ok bool) {
	parts := strings.Split(text, ".")
	if len(parts) != 3 {
		return r, false
	}
	r.last = parts[0]
	r.all, _ = strconv.Atoi(parts[1])
	r.standing, _ = strconv.Atoi(parts[2])
	return r, ValidVersion(r.last) && r.all > 0 && r.all <= MaxChanges && r.standing >= 0 && r.standing <= r.all && r.String() == text
}

// read is how far whoever has the item's first n changes has read it.
func (it *Item) read(n int) readTo {
	r := readTo{last: it.written[n-1].version, all: n}
	for _, w := range it.written[:n] {
		if w.stands {
			r.standing++
		}
	}
	return r
}

func (c *Considered) sanitize() {
	c.Answers = named(c.Answers, maxAnswers)
	read := map[string]string{}
	for _, id := range slices.Sorted(maps.Keys(c.Read)) {
		if _, ok := parseRead(c.Read[id]); ok && ValidID(id) && len(read) < maxConsidered+MaxRoadmap {
			read[id] = c.Read[id]
		}
	}
	c.Read = read
	for _, stood := range []*map[string]string{&c.Serves, &c.Breaks} {
		clean := map[string]string{}
		for _, id := range slices.Sorted(maps.Keys(*stood)) {
			if ValidID(id) && validStand((*stood)[id]) && len(clean) < maxConsidered {
				clean[id] = (*stood)[id]
			}
		}
		*stood = clean
	}
	c.Edits = named(c.Edits, maxEdits)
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
	var asked []string
	for _, line := range c.Asked {
		if validAsked(line) && !slices.Contains(asked, line) && len(asked) < maxAsked {
			asked = append(asked, line)
		}
	}
	c.Asked = asked
}

// named is the first most of those that are versions, each once.
func named(all []string, most int) []string {
	var out []string
	for _, v := range all {
		if ValidVersion(v) && !slices.Contains(out, v) && len(out) < most {
			out = append(out, v)
		}
	}
	return out
}

func validStand(s string) bool {
	return slices.Contains([]string{StandsOnLists, StateLater, StateDone, StateDropped, StateEnded, standsGone}, s)
}

func validIn(s string) bool {
	return slices.Contains([]string{InPlanned, InCarried, InWithout, InUnsaid, InEarlier}, s)
}

// markWords says a mark in the history's words, with those before it.
func markWords(m *MarkFields, before []Mark) []string {
	if m.Is == MarkTakenBack {
		return takenBackWords(m.Of, before)
	}
	said := map[string]string{
		MarkHolds: "said that it holds", MarkInPart: "said that it holds in part", MarkNot: "said that it does not hold",
		MarkDropped: "said that it was dropped", MarkSame: "said that nothing changed",
	}[m.Is]
	if m.Corrects != "" {
		said += ", in the place of a mark that was wrong"
	}
	if m.Is == MarkSame && slices.ContainsFunc(before, func(had Mark) bool { return had.Is == MarkTakenBack && had.Of == m.Of }) {
		said += ", over a mark that was taken back"
	}
	return []string{said}
}

// takenBackWords says what was taken back and whose it was, and each answer
// that goes with it: nobody's answer is gone without a line that says so.
func takenBackWords(version string, before []Mark) []string {
	i := markAt(before, version)
	if i < 0 {
		return []string{"took back an answer that is not here"}
	}
	whose := func(m *Mark) string {
		words := map[string]string{
			MarkHolds: "that it holds", MarkInPart: "that it holds in part", MarkNot: "that it does not hold",
			MarkDropped: "that it was dropped", MarkSame: "that nothing changed",
		}[m.Is]
		if m.By != "" {
			words += ", which " + m.By + " had said"
		}
		return words
	}
	out := []string{"took back " + whose(&before[i])}
	for _, with := range goesWith(before, version) {
		out = append(out, "with it goes "+whose(&with)+" over it")
	}
	return out
}

// markAt is the place of the answer with that version, -1 when none has it: a
// take-back is no answer.
func markAt(marks []Mark, version string) int {
	for i := len(marks) - 1; i >= 0; i-- {
		if marks[i].Version == version && marks[i].Is != MarkTakenBack {
			return i
		}
	}
	return -1
}

// goesWith is every answer that the mark with that version is still so, which
// nobody has taken back: when that mark is taken back they count for nothing.
func goesWith(marks []Mark, version string) []Mark {
	var out []Mark
	for _, m := range marks {
		if m.Is == MarkSame && m.Of == version && !slices.ContainsFunc(marks, func(by Mark) bool { return by.Is == MarkTakenBack && by.Of == m.Version }) {
			out = append(out, m)
		}
	}
	return out
}

// GoesWith is goesWith of the requirement.
func (r *Requirement) GoesWith(version string) []Mark { return goesWith(r.Marks, version) }

// said is when a change was written and by whom.
func (b *Board) said(c *Change) Said {
	by, byID := b.writer(c)
	return Said{At: c.At, By: by, ByID: byID, Session: c.Session, Theirs: c.Theirs}
}

// mark adds the mark a change carries, and says so.
func (r *Requirement) mark(c *Change, said Said) []string {
	m := c.Mark
	if m == nil {
		return nil
	}
	what := markWords(m, r.Marks)
	r.Marks = append(r.Marks, Mark{
		Version: c.version(), Is: m.Is, Does: m.Does, DoesNot: m.DoesNot, Since: m.Since, Confirmed: m.Confirmed,
		Corrects: m.Corrects, Of: m.Of, Decided: c.Decided, Said: said, considered: m.Considered,
	})
	return what
}

// correct says of each mark whether a later one corrected it or took it back,
// and which of those before it its writer had. A correction that was taken back
// corrects nothing.
func (r *Requirement) correct() {
	at := make(map[string]int, len(r.Marks))
	for i := range r.Marks {
		m := &r.Marks[i]
		if m.knew = nil; m.considered != nil {
			for _, version := range m.considered.Answers {
				if j, ok := at[version]; ok {
					m.knew = append(m.knew, j)
				}
			}
		}
		at[m.Version] = i
		if m.Is == MarkTakenBack {
			if j := markAt(r.Marks[:i], m.Of); j >= 0 {
				r.Marks[j].TakenBack = true
			}
		}
	}
	for i := range r.Marks {
		m := &r.Marks[i]
		over := -1
		if m.Is == MarkSame {
			over = markAt(r.Marks, m.Of)
		}
		m.lapsed = m.TakenBack || over >= 0 && r.Marks[over].TakenBack
		if m.Corrects != "" && !m.lapsed {
			if j := markAt(r.Marks[:i], m.Corrects); j >= 0 {
				r.Marks[j].Corrected = true
			}
		}
	}
}

// Says reports whether a mark counts: nobody corrected it or took it back, and
// it is one and no answer about another.
func (m *Mark) Says() bool {
	return !m.Gone() && m.Is != MarkSame && m.Is != MarkTakenBack
}

// Gone reports whether the answer counts for nothing: corrected, taken back, or
// said over a mark that was taken back.
func (m *Mark) Gone() bool { return m.Corrected || m.lapsed }

// today reports whether a mark says something of today, or of a day before it.
func (m *Mark) today() bool {
	return m.Confirmed && m.Says()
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
	if out.Mark != nil {
		for _, m := range slices.Backward(r.Marks) {
			if m.Is == MarkSame && m.Of == out.Mark.Version && !m.Gone() {
				out.Same = &Still{m.Version, m.Said}
				break
			}
		}
	}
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
		if !m.Says() || m.Confirmed {
			continue
		}
		last := func(of string) bool {
			return !slices.ContainsFunc(r.Marks[i+1:], func(next Mark) bool { return next.Says() && slices.Contains(next.Since.moments(), of) })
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
	b.decide()
	b.parts = b.readParts()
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
	c := b.standing(r)
	c.Read = map[string]string{}
	for _, it := range b.carriable(r) {
		c.Read[it.ID] = it.read(len(it.written)).String()
		if above := b.RoadmapOf(it); above != nil {
			c.Read[above.ID] = above.read(len(above.written)).String()
		}
	}
	c.Answers = r.lastAnswers()
	return c
}

// lastAnswers is the versions of the answers that no other knew, the last
// first.
func (r *Requirement) lastAnswers() []string {
	var out []string
	known := make([]bool, len(r.Marks))
	for i := len(r.Marks) - 1; i >= 0 && len(out) < maxAnswers; i-- {
		if !known[i] {
			out = append(out, r.Marks[i].Version)
			r.knownBy(i, known)
		}
	}
	return out
}

// standing is how everything behind the requirement stands now.
func (b *Board) standing(r *Requirement) *Considered {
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

// knownBy marks every answer that the writer of the mark at that place had
// before them, and what the writers of those had.
func (r *Requirement) knownBy(i int, known []bool) {
	for next := []int{i}; len(next) > 0; {
		last := next[len(next)-1]
		next = next[:len(next)-1]
		for _, j := range r.Marks[last].knew {
			if !known[j] {
				known[j] = true
				next = append(next, j)
			}
		}
	}
}

// counting is the places of the answers that count over the mark of today, by
// what they say of the work, and which of them were said over it: that mark, every
// answer that it is still so, and what its writer did not know. An answer that
// its writer had read counts only for work of which they had not read all, and
// one that somebody gave to another mark after this one was said counts for
// nothing. So does one that was taken back, or whose mark was.
func (r *Requirement) counting(today *Mark) (count []int, over []bool) {
	now := slices.IndexFunc(r.Marks, func(m Mark) bool { return m.Version == today.Version })
	before, after := make([]bool, len(r.Marks)), make([]bool, len(r.Marks))
	over = make([]bool, len(r.Marks))
	r.knownBy(now, before)
	for i := range r.Marks {
		m := &r.Marks[i]
		after[i] = slices.ContainsFunc(m.knew, func(j int) bool { return j == now || after[j] })
		if m.Is == MarkTakenBack || m.lapsed {
			continue
		}
		of := i == now || m.Is == MarkSame && m.Of == today.Version
		if of || !after[i] && (m.Is == MarkSame || m.Confirmed) {
			count, over[i] = append(count, i), of || !before[i]
		}
	}
	return count, over
}

// partly reports whether the answer at that place, that a mark is still so,
// answers no more than what its writer was asked: they took an answer for good
// that counts for nothing, and had not heard so. Whatever that one had silenced
// was never put to them. known is the answers they had. A mark says how it is,
// whatever was asked.
func (r *Requirement) partly(i int, known []bool) bool {
	if r.Marks[i].Is != MarkSame {
		return false
	}
	told := map[string]bool{}
	for j, by := range r.Marks {
		if by.Is == MarkTakenBack && known[j] {
			told[by.Of] = true
		}
	}
	for j := range r.Marks {
		if had := &r.Marks[j]; known[j] && had.lapsed && !told[had.Version] && (had.Is != MarkSame || !told[had.Of]) {
			return true
		}
	}
	return false
}

// written is one change of an item.
type written struct {
	version string
	seq     int
	// stands is whether it says how the item stands: its state, its list, or
	// what it is linked to.
	stands bool
}

func newWritten(c *Change) written {
	s := cmp.Or(c.Set, &Fields{})
	return written{c.version(), c.Seq, s.State != nil || s.Closed != nil || s.List != nil || s.Kind != nil || s.Roadmap != nil || s.Serves != nil || s.Breaks != nil || s.Releases != nil}
}

// beside reports whether somebody changed how the item stands, or what it is
// linked to, without knowing what somebody else had read of it, and that one
// not this. Whoever had the last change that was read writes a higher sequence.
// So one that was written beside it stands before it, where there are more than
// were read then, or after it with the same sequence, and no clock is asked. One
// that was made over exactly what was read counts as made after the answer.
//
// A comment beside it is no such change, but it tells of one: whoever comments
// there and then says how the item stands writes a higher sequence. Of an
// answer that does not say how far it had read, and of one whose changes are
// not all here yet, nobody knows.
func (it *Item) beside(to string) bool {
	had, ok := parseRead(to)
	i := slices.IndexFunc(it.written, func(w written) bool { return w.version == had.last })
	if !ok || i < 0 || i+1 < had.all {
		return true
	}
	after := it.written[i+1:]
	if i+1 == had.all && !slices.ContainsFunc(after, func(w written) bool { return w.seq <= it.written[i].seq }) {
		return false
	}
	return it.read(i+1).standing != had.standing || slices.ContainsFunc(after, func(w written) bool { return w.stands })
}

// settles reports whether that answer takes the place, for an
// item, of the answers that its writer knew: when nobody changed the item, or
// the roadmap item over it, beside it, or when the item stands as the answer
// had it, which asks what its writer was asked.
func (b *Board) settles(had *Considered, id string, now *Considered) bool {
	it, read := b.ByID(id), had.Read
	if it == nil || had.same(now, id) {
		return true
	}
	if it.beside(read[id]) {
		return false
	}
	above := b.RoadmapOf(it)
	return above == nil || read[above.ID] == "" || !above.beside(read[above.ID])
}

// views is how everything stood in the eyes of whoever answered over the mark of
// today: one view, and more where the answers of two count for one item. now is
// how everything stands.
//
// An answer settles only what its writer had seen. For an item it takes the
// place of every answer they knew, unless somebody changed the item beside
// what they had read and it does not stand as they had it: then those count
// too. And of two answers that did not know each other both count, until
// somebody answers who had them. An edit of the demand and a release that was
// dropped are no standing: whoever saw one has answered it.
//
// One that answers only what its writer was asked (see partly) counts too, and
// takes the place of none before it: these count beside it, and where there is
// none, that nobody had answered does. What it was asked it has answered for all
// of them, which each view says of itself.
func (b *Board) views(r *Requirement, today *Mark, now *Considered) []view {
	count, over := r.counting(today)
	known := map[int][]bool{}
	knew := func(i, j int) bool {
		if known[i] == nil {
			known[i] = make([]bool, len(r.Marks))
			r.knownBy(i, known[i])
		}
		return known[i][j]
	}
	views := []view{{}}
	ids := map[string]bool{}
	var partly []int
	for _, i := range count {
		if had := r.Marks[i].considered; had != nil {
			knew(i, i)
			edits, dropped := had.Edits, had.Dropped
			if r.partly(i, known[i]) {
				partly = append(partly, i)
				edits, dropped = had.askedOf(CauseDemand), had.askedOf(CauseReleaseDropped)
			}
			if over[i] {
				views[0].Dropped = append(views[0].Dropped, dropped...)
				views[0].Edits = append(views[0].Edits, edits...)
			}
			for _, words := range []map[string]string{had.Serves, had.Breaks} {
				for id := range words {
					ids[id] = true
				}
			}
		}
	}
	views[0].Serves, views[0].Breaks, views[0].Releases = map[string]string{}, map[string]string{}, map[string]map[string]string{}
	from := map[string][]int{}
	for id := range ids {
		var counts, settle []int
		for _, i := range slices.Backward(count) {
			if had := r.Marks[i].considered; !had.has(id) || slices.ContainsFunc(settle, func(by int) bool { return knew(by, i) }) {
				continue
			}
			counts = append(counts, i)
			if !slices.Contains(partly, i) && b.settles(r.Marks[i].considered, id, now) {
				settle = append(settle, i)
			}
		}
		if len(counts) > 0 && !slices.ContainsFunc(counts, func(i int) bool { return !slices.Contains(partly, i) }) {
			counts = append(counts, nobody)
		}
		from[id] = counts
		for len(views) < len(counts) {
			// The last that counts for an item stands in every view after it.
			views = append(views, view{Considered: views[len(views)-1].clone()})
		}
		for i := range views {
			if at := counts[min(i, len(counts)-1)]; at != nobody {
				views[i].take(r.Marks[at].considered, id)
			}
		}
	}
	for i := range views {
		views[i].answered = func(item string, c Cause) bool {
			had := nobody
			if counts := from[item]; len(counts) > 0 {
				had = counts[min(i, len(counts)-1)]
			}
			return slices.ContainsFunc(partly, func(by int) bool {
				return (had == nobody || knew(by, had)) && slices.ContainsFunc(r.Marks[by].considered.Asked, c.answers)
			})
		}
	}
	return views
}

// nobody is the place of no answer.
const nobody = -1

// view is how everything stood in the eyes of one answer, and which causes
// that somebody finds in them were answered since.
type view struct {
	Considered
	answered func(item string, c Cause) bool
}

// askedOf is the edits, or the releases, of the questions of that kind which
// its writer was asked.
func (c *Considered) askedOf(cause string) []string {
	var out []string
	for _, line := range c.Asked {
		if words := strings.Split(line, " "); words[0] == cause {
			out = append(out, words[1])
		}
	}
	return out
}

// has reports whether the answer had the item.
func (c *Considered) has(id string) bool {
	if c == nil {
		return false
	}
	_, serves := c.Serves[id]
	_, breaks := c.Breaks[id]
	return serves || breaks
}

// same reports whether the item stands alike in both.
func (c *Considered) same(o *Considered, id string) bool {
	return c.Serves[id] == o.Serves[id] && c.Breaks[id] == o.Breaks[id] && maps.Equal(c.Releases[id], o.Releases[id])
}

// take takes how the item stood from an answer.
func (c *Considered) take(from *Considered, id string) {
	if word, ok := from.Serves[id]; ok {
		c.Serves[id] = word
	}
	if word, ok := from.Breaks[id]; ok {
		c.Breaks[id] = word
	}
	if in, ok := from.Releases[id]; ok {
		c.Releases[id] = in
	}
}

func (c Considered) clone() Considered {
	c.Serves, c.Breaks, c.Releases = maps.Clone(c.Serves), maps.Clone(c.Breaks), maps.Clone(c.Releases)
	return c
}

// Seen reports whether everything behind the requirement stands as it did at
// the last answer over its mark of today, and at each of several that did not
// know each other: to give that answer again would say nothing.
func (b *Board) Seen(r *Requirement) bool {
	today := r.Mark()
	if today == nil {
		return false
	}
	now := b.standing(r)
	return !slices.ContainsFunc(b.views(r, today, now), func(had view) bool { return !b.asIn(now, &had.Considered, today) })
}

// asIn reports whether everything stands now as in what was considered.
func (b *Board) asIn(now, had *Considered, today *Mark) bool {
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
// mark is so, in the eyes of any who had not seen the other's answer; nil when
// nothing does.
func (b *Board) doubt(r *Requirement, today *Mark) *Doubt {
	var after []Cause
	views := b.views(r, today, b.standing(r))
	if today.Is != MarkNot {
		for _, e := range r.edits[max(0, len(r.edits)-maxEdits):] {
			if !slices.Contains(views[0].Edits, e.version) {
				after = append(after, Cause{Cause: CauseDemand, Said: e.Said, edit: e.version})
			}
		}
	}
	for i := range views {
		had := len(after)
		for _, cause := range b.causes(r, today, &views[i]) {
			at := slices.IndexFunc(after[:had], cause.happened)
			switch {
			case at < 0:
				after = append(after, cause)
			case cause.At.After(after[at].At):
				after[at] = cause
			}
		}
	}
	if len(after) == 0 {
		return nil
	}
	slices.SortStableFunc(after, func(x, y Cause) int {
		return cmp.Or(x.At.Compare(y.At), cmp.Compare(x.Cause, y.Cause), cmp.Compare(x.Item, y.Item), cmp.Compare(x.Release, y.Release))
	})
	return &Doubt{Since: after[0].At, After: after}
}

// happened reports whether two views found one thing. A release that came out
// is one, whichever of its items a view had not.
func (c Cause) happened(o Cause) bool {
	return c.Cause == o.Cause && c.Item == o.Item && c.Release == o.Release && (c.Cause == CauseReleased || c.At.Equal(o.At))
}

// causes is what stands otherwise than one view had it.
func (b *Board) causes(r *Requirement, today *Mark, had *view) []Cause {
	var after []Cause
	moved := map[string]bool{}
	add := func(it *Item, cause string, said Said) {
		if cause == "" {
			return
		}
		moved[it.ID] = true
		if c := (Cause{Cause: cause, Item: it.ID, Said: said}); !had.answered(it.ID, c) {
			after = append(after, c)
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
	return append(after, b.releaseCauses(r, today, had, moved)...)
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
func (b *Board) releaseCauses(r *Requirement, today *Mark, had *view, moved map[string]bool) []Cause {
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
			if !seen && said.At.Before(it.trail[began].At) || had.answered(it.ID, Cause{Cause: CauseReleased, Release: id, Said: said}) {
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
				if c := (Cause{Cause: CauseSlipped, Item: it.ID, Release: id, Said: *slipped}); !had.answered(it.ID, c) {
					out = append(out, c)
				}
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

// Mark writes what who says of the requirement, with what stood behind it, and
// gives its version. A day that has not come is no mark of today: the caller
// refuses it.
func (s Store) Mark(b *Board, r *Requirement, m MarkFields, comment string, who Author) (string, error) {
	at := s.now()
	s.Now = func() time.Time { return at }
	m.Considered = b.Considers(r)
	since := m.Since
	if last := r.Mark(); m.Is == MarkSame && last != nil {
		m.Of, since = last.Version, last.Since
		if doubt := b.Reading(r).Doubt; doubt != nil {
			for _, c := range doubt.After[:min(len(doubt.After), maxAsked)] {
				m.Considered.Asked = append(m.Considered.Asked, c.asked())
			}
		}
	}
	m.Considered.Dropped = b.dropped(since)
	m.Confirmed = m.Is != MarkSame && b.IsSo(m.Since, at)
	c := &Change{Mark: &m, Comment: comment}
	err := s.next(RequirementsDir, &r.Record, c, who)
	return c.version(), err
}

// TakeBack writes that the answer with that version counts for nothing. It is
// no answer, so it considers nothing but the answers its writer had: whoever
// answers after it knows of it.
func (s Store) TakeBack(r *Requirement, version string, who Author) error {
	m := &MarkFields{Is: MarkTakenBack, Of: version, Considered: &Considered{Answers: r.lastAnswers()}}
	return s.next(RequirementsDir, &r.Record, &Change{Mark: m}, who)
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
			// Whoever took the only mark back is asked of all that is done.
			was := before.reads[r.ID]
			again := was != "" && was != ReadsUnsaid && was != ReadsReplaced
			for _, it := range b.Serving(r.ID) {
				if b.Stands(it) == StateDone && (again || !before.done[it.ID]) {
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
