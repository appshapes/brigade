// people.go is the board's people (work item 585, ADR 0059): who the labels
// in the changes stand for.
//
// A person has an id that never changes, a name to show, and the labels it
// goes by. The team's Brigade server makes the people and writes each into
// the folder as changes under `people/<id>/`, so they travel and fold as the
// rest does; the last change of a person says all of it. A board on no such
// server has none, and reads by its labels alone.
//
// A change since then carries the ids beside the labels (`by_id`,
// `assignee_id`), and a reader shows the person's name of now. A change from
// before, or by a writer with no id, carries a label alone. It is a person's
// when that person alone goes by the label at the time of the change; else
// it shows its label, and AssigneeMayBe says whom a filter finds it by.
//
// Like all of the folder it is anyone's text: a file here changes what is
// shown, and gives nobody anything. Who may sign in is the server's own
// record.

package workitem

import (
	"cmp"
	"path/filepath"
	"regexp"
	"slices"
	"time"

	"github.com/appshapes/brigade/internal/protocol"
)

// PeopleDir is the folder's directory of the people, one directory each.
const PeopleDir = "people"

// MaxPeople caps the people of a board, and MaxPersonLabels the labels of
// one.
const (
	MaxPeople       = 1000
	MaxPersonLabels = 32
)

// MaxSays caps what is said of a person, in characters.
const MaxSays = protocol.MaxPersonSaysRunes

// A Person is one person as its latest change states it.
type Person struct {
	// ID is the name of the person's directory, in the form of a work
	// item's id.
	ID   string `json:"id,omitzero"`
	Name string `json:"name,omitzero"`
	// Labels are the labels the person goes by, or went by.
	Labels []PersonLabel `json:"labels,omitzero"`
	// Into is the person this one turned out to be: all that is this one's
	// is that one's.
	Into string `json:"into,omitzero"`
	// Named is there for one who was given a name.
	Named *PersonNamed `json:"named,omitzero"`
	// Waits is there for one whom the team's owner has not said who they are:
	// they signed in to the board's app while they waited for that word.
	Waits bool `json:"waits,omitzero"`
	// Elsewhere is who they are in other tools, and NotHere is there for one
	// who is known from there alone: nobody has let them in, so they can be
	// given work and can be asked nothing (elsewhere.go).
	Elsewhere []PersonElsewhere `json:"elsewhere,omitzero"`
	NotHere   bool              `json:"not_here,omitzero"`
	// Says is what they or an owner of the team wrote of what they do.
	Says string `json:"says,omitzero"`
	// Gateway is there for one that is no person: a gateway of the server's
	// own, which the server alone says.
	Gateway *PersonGateway `json:"gateway,omitzero"`
}

// A PersonGateway is what a gateway carries, and what it is called and said
// to be where nobody gave it a name or described it. Ended is there for one
// that the server has no more.
type PersonGateway struct {
	Kind  string `json:"kind"`
	Name  string `json:"name,omitzero"`
	Says  string `json:"says,omitzero"`
	Ended bool   `json:"ended,omitzero"`
}

// gatewayKind is the form of what a gateway carries. A server to come may
// have others than these: email, slack and msteams.
var gatewayKind = regexp.MustCompile(`^[a-z]{1,32}$`)

// ShownSays is what is said of them: what somebody wrote, or what a gateway
// is.
func (p *Person) ShownSays() string {
	if p.Says == "" && p.Gateway != nil && !p.Gateway.Ended {
		return p.Gateway.Says
	}
	return p.Says
}

// A PersonNamed says that the name of a person was given to them: the label
// it stands in front of, who gave it, by the person's id, and when.
type PersonNamed struct {
	Label string    `json:"label,omitzero"`
	ByID  string    `json:"by_id,omitzero"`
	At    time.Time `json:"at,omitzero"`
}

// Label is the one they go by now, which is their name for one who was
// given none. What a gateway is called by itself is no label of anybody.
func (p *Person) Label() string {
	if p.Named != nil && p.Named.Label != "" {
		return p.Named.Label
	}
	if n := len(p.Labels); p.Gateway != nil && p.Named == nil && n > 0 {
		return p.Labels[n-1].Label
	}
	return p.Name
}

// A PersonLabel is one label of a person.
type PersonLabel struct {
	Label string `json:"label"`
	// From is the time from which a change with the label alone is this
	// person's, and SharedFrom the time from which it is nobody's in
	// particular, because somebody else goes by the label too. Zero is no
	// bound.
	From       time.Time `json:"from,omitzero"`
	SharedFrom time.Time `json:"shared_from,omitzero"`
}

// sanitize is Change.sanitize for a person.
func (p *Person) sanitize() {
	p.Name = protocol.SanitizeLabel(Line(p.Name))
	labels := p.Labels
	p.Labels = nil
	for _, l := range labels {
		l.Label = protocol.SanitizeLabel(Line(l.Label))
		if l.Label == "" || len(p.Labels) >= MaxPersonLabels || p.goesBy(l.Label) {
			continue
		}
		p.Labels = append(p.Labels, l)
	}
	if !ValidID(p.Into) {
		p.Into = ""
	}
	p.Elsewhere = cleanPersonElsewhere(p.Elsewhere)
	p.Says = protocol.TruncateRunes(Line(p.Says), MaxSays)
	if g := p.Gateway; g != nil {
		if gatewayKind.MatchString(g.Kind) {
			g.Name, g.Says = protocol.SanitizeLabel(Line(g.Name)), protocol.TruncateRunes(Line(g.Says), MaxSays)
		} else {
			p.Gateway = nil
		}
	}
	if p.Named != nil {
		p.Named.Label, p.Named.ByID = protocol.SanitizeLabel(Line(p.Named.Label)), personID(p.Named.ByID)
	}
}

func (p *Person) goesBy(label string) bool {
	return slices.ContainsFunc(p.Labels, func(l PersonLabel) bool { return SameMember(l.Label, label) })
}

// people is a board's people and what they make of its labels.
type people struct {
	// all is every person by id, one that is another by now included.
	all []*Person
	// known is what each label was found to stand for.
	known map[string][]claim
}

// A claim is one person's to a label.
type claim struct {
	who          *Person
	from, shared time.Time
}

// readPeople folds the people of the board that src has in folder. A board without the
// directory has none.
func readPeople(src source, folder string) (*people, int, error) {
	p := &people{known: map[string][]claim{}}
	dir := filepath.Join(folder, PeopleDir)
	entries, skipped, err := src.list(dir)
	if err != nil {
		return nil, 0, err
	}
	for i, d := range entries {
		if i >= 2*MaxPeople || len(p.all) >= MaxPeople {
			skipped += len(entries) - i
			break
		}
		if !d.IsDir() || !ValidID(d.Name()) {
			skipped++
			continue
		}
		changes, n, err := readChanges(src, filepath.Join(dir, d.Name()), d.Name())
		if err != nil {
			return nil, 0, err
		}
		skipped += n
		var last *Person
		for _, c := range changes {
			if c.Person != nil {
				last = c.Person
			}
		}
		if last != nil {
			last.ID = d.Name()
			p.all = append(p.all, last)
		}
	}
	return p, skipped, nil
}

// person is the one with that id, or nil.
func (p *people) person(id string) *Person {
	i, ok := slices.BinarySearchFunc(p.all, id, func(who *Person, id string) int { return cmp.Compare(who.ID, id) })
	if !ok {
		return nil
	}
	return p.all[i]
}

// now is who that person is by now: the one its Into leads to. A chain that
// comes back on itself leads nowhere, and one that names a person the board
// does not have ends before it.
func (p *people) now(who *Person) *Person {
	at := who
	for range p.all {
		next := p.person(at.Into)
		if at.Into == "" || next == nil {
			return at
		}
		at = next
	}
	return who
}

// claims is every claim to a label, one for each person who goes by it.
func (p *people) claims(label string) []claim {
	if known, ok := p.known[label]; ok {
		return known
	}
	var out []claim
	for _, who := range p.all {
		for _, l := range who.Labels {
			if SameMember(l.Label, label) {
				out = append(out, claim{who: p.now(who), from: l.From, shared: l.SharedFrom})
			}
		}
	}
	p.known[label] = out
	return out
}

// who reads a change's label and id at the time of the change: the name to
// show, the person's id, or, for a label that is no one person's then, the
// ids of those a filter finds it by. An id the board has no person for yet
// stays that id, under the label.
func (p *people) who(label, id string, at time.Time) (shown, person string, may []string) {
	if id != "" {
		if who := p.person(id); who != nil {
			who = p.now(who)
			return cmp.Or(who.Name, label), who.ID, nil
		}
		return label, id, nil
	}
	if label == "" || len(p.all) == 0 {
		return label, "", nil
	}
	claims := p.claims(label)
	var one *Person
	alone := true
	for _, c := range claims {
		if !c.from.IsZero() && at.Before(c.from) {
			continue
		}
		may = append(may, c.who.ID)
		if !c.shared.IsZero() && !at.Before(c.shared) {
			continue
		}
		alone = alone && (one == nil || one == c.who)
		one = c.who
	}
	if one != nil && alone {
		return cmp.Or(one.Name, label), one.ID, nil
	}
	if len(may) == 0 && len(claims) > 0 {
		// From before anybody's time: the first to have had the label.
		first := slices.MinFunc(claims, func(x, y claim) int { return x.from.Compare(y.from) }).from
		for _, c := range claims {
			if c.from.Equal(first) {
				may = append(may, c.who.ID)
			}
		}
	}
	slices.Sort(may)
	return label, "", slices.Compact(may)
}

// People is every person of the board by id, without those who are another
// by now.
func (b *Board) People() []*Person {
	var out []*Person
	for _, who := range b.people.list() {
		if b.people.now(who) == who {
			out = append(out, who)
		}
	}
	return out
}

func (p *people) list() []*Person {
	if p == nil {
		return nil
	}
	return p.all
}

// Called is the ids of the people whom a word that somebody typed stands for
// now: those shown by it, a name they were given included, and those who go by
// it. What a gateway is called by itself stands for it only where nobody else
// has that name.
func (b *Board) Called(word string) []string {
	is := func(who *Person) bool { return SameMember(who.Label(), word) || who.goesBy(word) }
	isShown := func(who *Person) bool { return SameMember(who.Name, word) }
	ids := b.which(func(who *Person) bool { return is(who) || isShown(who) && (who.Gateway == nil || who.Named != nil) })
	if len(ids) == 0 {
		ids = b.which(isShown)
	}
	return ids
}

// GoBy is the ids of the people who go by that label now. A name that somebody
// was given is none: whoever joins with it as a label is not that person. Nor
// is the name of one who is known from another tool alone, and has no label.
func (b *Board) GoBy(label string) []string {
	return b.which(func(who *Person) bool { return !who.NotHere && SameMember(who.Label(), label) || who.goesBy(label) })
}

// LabelFor is the label of the one person who was given that name, where
// nobody goes by it as a label, and else the word itself.
func (b *Board) LabelFor(word string) string {
	if ids := b.Called(word); len(ids) == 1 && len(b.GoBy(word)) == 0 {
		return b.Person(ids[0]).Label()
	}
	return word
}

func (b *Board) which(is func(*Person) bool) []string {
	var out []string
	for _, who := range b.people.list() {
		if is(who) {
			out = append(out, b.people.now(who).ID)
		}
	}
	slices.Sort(out)
	return slices.Compact(out)
}

// LabelsOf is every label that is now that person's alone, the latest first:
// their own, and those of everybody who was joined into them.
func (b *Board) LabelsOf(id string) []string {
	var out []string
	for _, who := range b.people.list() {
		if b.people.now(who).ID != id {
			continue
		}
		for _, l := range slices.Backward(who.Labels) {
			if l.SharedFrom.IsZero() && !slices.ContainsFunc(out, func(had string) bool { return SameMember(had, l.Label) }) {
				out = append(out, l.Label)
			}
		}
	}
	return out
}

// Means is who a change of now with that label alone is by or for: the
// person's id, or none when it is no one person's.
func (b *Board) Means(label string, now time.Time) string {
	if b.people == nil {
		return ""
	}
	_, id, _ := b.people.who(label, "", now)
	return id
}

// A Member is who a filter asks for: a person's id, a label, or both.
type Member struct {
	ID    string
	Label string
	// Typed says that Label is a word somebody asked with, which can be a name
	// that a person was given, and not what a member goes by.
	Typed bool
}

// AssignedTo reports whether the item is assigned to m, or may be: a label
// alone is found by everyone it may stand for. With no id, a label stands
// for everyone who goes by it, and a word that was typed for everyone it is a
// name of too.
func (b *Board) AssignedTo(it *Item, m Member) bool {
	ids := []string{m.ID}
	if m.ID == "" && m.Typed {
		ids = b.Called(m.Label)
	} else if m.ID == "" {
		ids = b.GoBy(m.Label)
	} else if who := b.people.find(m.ID); who != nil {
		ids[0] = who.ID
	}
	if slices.ContainsFunc(ids, func(id string) bool {
		return id == it.AssigneeID || slices.Contains(it.AssigneeMayBe, id)
	}) {
		return true
	}
	// A label the board has nobody for.
	if m.ID != "" && len(it.AssigneeMayBe) > 0 || b.people.find(it.AssigneeID) != nil || m.ID != "" && it.AssigneeID != "" {
		return false
	}
	return SameMember(m.Label, it.Assignee)
}

// writer reads a change's label and ids of whoever wrote it. The id that they
// waited with leads to their person once the team's owner has said who they
// are. Until then they are nobody, whoever has their label: a team can have
// moved since, and there the label alone reads as somebody's.
func (p *people) writer(label, id, waiting string, at time.Time) (shown, person string) {
	if id == "" && waiting != "" {
		if p.find(waiting) == nil {
			return label, ""
		}
		id = waiting
	}
	shown, person, _ = p.who(label, id, at)
	return shown, person
}

// find is who the person with that id is by now, or nil.
func (p *people) find(id string) *Person {
	if p == nil {
		return nil
	}
	who := p.person(id)
	if who == nil {
		return nil
	}
	return p.now(who)
}

// Person is who the person with that id is by now, or nil.
func (b *Board) Person(id string) *Person { return b.people.find(id) }

// LabelNow is the label that somebody goes by now, who is shown by that name
// and has that id: the name itself for one who was given none.
func (b *Board) LabelNow(name, id string) string {
	who := b.people.find(id)
	if who == nil || who.Named == nil || !SameMember(who.Name, name) {
		return name
	}
	return who.Label()
}

// NotConfirmed reports whether the board has people and the one that a line names is
// none of them, or one who waits: whoever waits for the word of the team's owner is
// shown by the label they typed, which can read as a colleague's. A board without
// people says it of nobody, and it is not said of a writer in another tool: the
// name ends in where it is from, and only a change that says so is one.
func (b *Board) NotConfirmed(name, id string, theirs *Theirs) bool {
	if name == "" || theirs != nil || len(b.people.list()) == 0 {
		return false
	}
	who := b.people.find(id)
	return who == nil || who.Waits
}

// Unassigned reports whether the item is nobody's.
func (it *Item) Unassigned() bool { return it.Assignee == "" && it.AssigneeID == "" }

// personID is a change's id of a person, or none for what can be none.
func personID(id string) string {
	if !ValidID(id) {
		return ""
	}
	return id
}
