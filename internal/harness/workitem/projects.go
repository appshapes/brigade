// projects.go is what a product is to do, kept on the board (work item 579):
// projects, and the requirements of each.
//
// A project has a name, an opening text and what is out of its scope. A
// requirement is one thing it must do, with a label people cite. Each is a
// directory of changes and folds as a work item does; a text of either keeps
// what two people wrote at once (texts.go). An item is in one project or in
// none, and says which requirements it serves and which it breaks.
//
// Nothing offers this yet: no command writes it until the last part of the
// work has landed, and a board without it reads as before.

package workitem

import (
	"cmp"
	"errors"
	"path/filepath"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"time"

	"github.com/appshapes/brigade/internal/protocol"
)

// ProjectsDir and RequirementsDir are the folder's directories of the two,
// one directory each below them.
const (
	ProjectsDir     = "projects"
	RequirementsDir = "requirements"
)

// The caps of the two. The text caps are in code points.
const (
	MaxProjects             = 200
	MaxProjectNameChars     = 48
	MaxProjectTextChars     = 65536
	MaxOutOfScopeChars      = 16384
	MaxRequirements         = 5000
	MaxLabelChars           = 32
	MaxRequirementTextChars = 16384
	MaxHeadingChars         = 200
	// MaxLinks caps the requirements an item serves, and those it breaks;
	// MaxReleasesNamed the releases a mark names.
	MaxLinks         = 24
	MaxReleasesNamed = 8
)

// projectFits and requirementFits are changeFits for the two: the largest
// change of each at the caps. A project's comment is a change of its own,
// because with both texts beside it the change would not fit.
const (
	projectFits     = 12*(MaxProjectNameChars+MaxProjectTextChars+MaxOutOfScopeChars) + 16<<10
	requirementFits = 12*(MaxLabelChars+MaxTitleChars+MaxRequirementTextChars+MaxHeadingChars+MaxCommentChars) + 16<<10
	markFits        = 12*(2*MaxMarkTextChars+MaxCommentChars) + 2*30*maxConsidered + (24+32*MaxReleasesNamed)*maxConsidered + 40*(maxConsidered+MaxRoadmap) + 12*(maxEdits+maxAnswers) + 16<<10

	_ = uint(MaxChangeBytes - projectFits)
	_ = uint(MaxChangeBytes - requirementFits)
	_ = uint(MaxChangeBytes - markFits)
)

// ProjectFields are the fields of a project a change can set: a nil member is
// left as it was.
type ProjectFields struct {
	Name       *string `json:"name,omitzero"`
	Text       *string `json:"text,omitzero"`
	OutOfScope *string `json:"out_of_scope,omitzero"`
	// Dropped is a project that was added by mistake or is no more: it is
	// in no list and gives its name free, and its page can still be read.
	Dropped *bool `json:"dropped,omitzero"`
	// Over is which versions of the two texts the change was written over.
	Over *ProjectOver `json:"over,omitzero"`
}

// ProjectOver is Over for the texts of a project.
type ProjectOver struct {
	Text       *[]string `json:"text,omitzero"`
	OutOfScope *[]string `json:"out_of_scope,omitzero"`
}

// RequirementFields are the fields of a requirement a change can set.
type RequirementFields struct {
	// Project is the id of its project, and Label what people cite it by.
	Project *string `json:"project,omitzero"`
	Label   *string `json:"label,omitzero"`
	// Title is the demand, in one line; Text what belongs to it; Heading
	// the part of the page it stands under, empty for none.
	Title   *string `json:"title,omitzero"`
	Text    *string `json:"text,omitzero"`
	Heading *string `json:"heading,omitzero"`
	// Place is its point among the project's requirements (place.go).
	Place *string `json:"place,omitzero"`
	// Replaces is the id of the requirement it takes the place of once it
	// holds.
	Replaces *string `json:"replaces,omitzero"`
	// Wording is that the change of the demand asks for nothing else: what
	// was said of it is as true as before.
	Wording bool `json:"wording,omitzero"`
	// Over is which versions of the demand and of the text the change was
	// written over.
	Over *RequirementOver `json:"over,omitzero"`
}

// RequirementOver is Over for the texts of a requirement.
type RequirementOver struct {
	Title *[]string `json:"title,omitzero"`
	Text  *[]string `json:"text,omitzero"`
}

// A Text is a text as it is shown, and what was written at the same time.
type Text struct {
	Text string `json:"text"`
	// Version names the version shown; empty for a text nobody wrote.
	Version string        `json:"version,omitzero"`
	Beside  []TextVersion `json:"beside,omitzero"`
	// Decided names the decision that the version shown follows from. A
	// requirement that is edited follows from what it followed from before:
	// what asks for something else is a requirement of its own.
	Decided *DecisionRef `json:"decided,omitzero"`

	all versions
	// follows is each version there has been, oldest first, and its decision.
	follows []following
}

type following struct {
	version, text string
	from          *DecisionRef
}

// Record is what a project and a requirement both have: who made it and
// when, what was said of it, and what happened to it.
type Record struct {
	ID          string    `json:"id"`
	CreatedAt   time.Time `json:"created_at"`
	CreatedBy   string    `json:"created_by,omitzero"`
	CreatedByID string    `json:"created_by_id,omitzero"`
	UpdatedAt   time.Time `json:"updated_at"`
	Comments    []Comment `json:"comments"`
	History     []Event   `json:"history"`

	seq, changes int
	// made is who made it, and madeFrom the decision it follows from.
	made     Said
	madeFrom *DecisionRef
}

// A Project is one product with a page of its own.
type Project struct {
	Record     `json:",inline"`
	Name       string `json:"name"`
	Text       Text   `json:"text"`
	OutOfScope Text   `json:"out_of_scope"`
	Dropped    bool   `json:"dropped,omitzero"`

	// rewritten is each change of its texts and its name, and of whether it
	// is there, after the one that made it.
	rewritten []Happened
}

// Links changes the requirements an item names, by id: it adds and drops,
// and never writes the whole list, so that of two people who each add one
// at the same moment both are kept.
type Links struct {
	Add  []string `json:"add,omitzero"`
	Drop []string `json:"drop,omitzero"`
}

// A Requirement is one thing a project must do.
type Requirement struct {
	Record  `json:",inline"`
	Project string `json:"project"`
	Label   string `json:"label"`
	// Former is the labels it had before, oldest first: after two machines
	// took one label, the requirement made later was given another.
	Former   []string `json:"former_labels,omitzero"`
	Title    Text     `json:"title"`
	Text     Text     `json:"text"`
	Heading  string   `json:"heading,omitzero"`
	Place    string   `json:"place,omitzero"`
	Replaces string   `json:"replaces,omitzero"`
	// Marks is what was said of it, oldest first (marks.go).
	Marks []Mark `json:"marks,omitzero"`

	edits []edit
}

// cut makes a one-line text of a change; keep says whether an empty one says
// something.
func cut(s *string, chars int, keep bool) *string {
	if s == nil {
		return nil
	}
	t := protocol.TruncateRunes(Line(*s), chars)
	if t == "" && !keep {
		return nil
	}
	return &t
}

func cutBlock(s *string, chars int) *string {
	if s == nil {
		return nil
	}
	t := protocol.TruncateRunes(Block(*s), chars)
	return &t
}

// linked is an id a change names, or none where an empty one says so.
func linked(id *string, none bool) *string {
	if id != nil && (ValidID(*id) || none && *id == "") {
		return id
	}
	return nil
}

func (p *ProjectFields) sanitize() {
	p.Name = cut(p.Name, MaxProjectNameChars, false)
	p.Text = cutBlock(p.Text, MaxProjectTextChars)
	p.OutOfScope = cutBlock(p.OutOfScope, MaxOutOfScopeChars)
	if p.Over != nil {
		cleanVersions(p.Over.Text)
		cleanVersions(p.Over.OutOfScope)
	}
}

func (r *RequirementFields) sanitize() {
	r.Project = linked(r.Project, false)
	r.Label = cut(r.Label, MaxLabelChars, false)
	r.Title = cut(r.Title, MaxTitleChars, false)
	r.Text = cutBlock(r.Text, MaxRequirementTextChars)
	r.Heading = cut(r.Heading, MaxHeadingChars, true)
	if r.Place != nil && !validPoint(*r.Place) {
		r.Place = nil
	}
	r.Replaces = linked(r.Replaces, true)
	if r.Over != nil {
		cleanVersions(r.Over.Title)
		cleanVersions(r.Over.Text)
	}
}

func (l *Links) sanitize(most int) {
	if l == nil {
		return
	}
	for _, ids := range []*[]string{&l.Add, &l.Drop} {
		var clean []string
		for _, id := range *ids {
			if ValidID(id) && !slices.Contains(clean, id) && len(clean) < most {
				clean = append(clean, id)
			}
		}
		*ids = clean
	}
}

// apply changes the list, which holds most, and gives the words of that: said,
// or none when nothing is left.
func (l *Links) apply(had *[]string, most int, said, none string) []string {
	if l == nil {
		return nil
	}
	now := slices.Clone(*had)
	now = slices.DeleteFunc(now, func(id string) bool { return slices.Contains(l.Drop, id) })
	for _, id := range l.Add {
		if len(now) < most && !slices.Contains(now, id) {
			now = append(now, id)
		}
	}
	if slices.Equal(now, *had) {
		return nil
	}
	*had = now
	if len(now) == 0 {
		*had = nil
		return []string{none}
	}
	return []string{said}
}

// write is one change of a text: what it says of its history, in words that
// begin with the text's own.
func (t *Text) write(c *Change, by, byID string, text *string, named *[]string, word string) []string {
	if text == nil {
		return nil
	}
	var what []string
	if *text != t.Text {
		what = append(what, word+" changed")
	}
	had := len(t.all)
	t.all = t.all.write(TextVersion{Version: c.version(), At: c.At, By: by, ByID: byID, Session: c.Session, Text: *text, Theirs: c.Theirs}, named)
	if named != nil && had > 1 && len(t.all) == 1 {
		what = append(what, word+" settled")
	}
	t.Text, t.Decided = *text, c.Decided
	if c.Decided == nil && c.Requirement != nil {
		t.Decided = t.followed(*text, named)
	}
	t.follows = append(t.follows, following{version: c.version(), text: *text, from: t.Decided})
	t.Version, t.Beside = t.all.shown()
	return what
}

// followed is the decision that other words, written over the named versions or
// over all of them when named is nil, follow from: that of the version with the
// very same words, which who settles two texts may keep, or of the latest.
func (t *Text) followed(text string, named *[]string) *DecisionRef {
	var latest *following
	for i := range slices.Backward(t.follows) {
		f := &t.follows[i]
		if named != nil && !slices.Contains(*named, f.version) {
			continue
		}
		if f.text == text {
			return f.from
		}
		latest = cmp.Or(latest, f)
	}
	if latest == nil {
		return nil
	}
	return latest.from
}

// over names the version shown, for a change that sets the text.
func (t *Text) over(text *string) *[]string {
	if text == nil {
		return nil
	}
	named := []string{}
	if t.Version != "" {
		named = append(named, t.Version)
	}
	return &named
}

// Versions names every version of the text, the one shown first: what the
// change that settles it is written over.
func (t *Text) Versions() []string { return t.all.names() }

// Shows and Unread are Item's of the same names, for one text.
func (t *Text) Shows(version string) bool { return t.all.shows(version) }

// Unread reports whether a version stands there that the names leave out.
func (t *Text) Unread(names []string) bool { return t.all.unread(names) }

// record folds what every change says beside its fields; apply sets the
// fields of one and says what changed.
func (b *Board) record(dir, id string, changes []*Change, apply func(c *Change, by, byID string) []string) Record {
	r := Record{ID: id, Comments: []Comment{}, History: []Event{}, changes: len(changes), CreatedAt: changes[0].At}
	r.CreatedBy, r.CreatedByID = b.writer(changes[0])
	r.made, r.madeFrom = b.said(changes[0]), changes[0].Decided
	for i, c := range changes {
		r.seq = max(r.seq, c.Seq)
		if c.At.After(r.UpdatedAt) {
			r.UpdatedAt = c.At
		}
		by, byID := b.writer(c)
		what := apply(c, by, byID)
		if i == 0 {
			what = []string{"created"}
		}
		if c.Comment != "" {
			r.Comments = append(r.Comments, Comment{At: c.At, By: by, ByID: byID, Session: c.Session, Text: c.Comment, Theirs: c.Theirs})
			what = append(what, "commented")
		}
		if d, said := b.decision(c, dir+"/"+id); d != nil && dir != ReleasesDir {
			r.Comments = append(r.Comments, Comment{At: c.At, By: by, ByID: byID, Session: c.Session, Decision: d})
			what = append(what, said)
		}
		if len(what) > 0 {
			r.History = append(r.History, Event{At: c.At, By: by, ByID: byID, Session: c.Session, What: strings.Join(what, "; "), Decided: c.Decided, Theirs: c.Theirs})
		}
	}
	return r
}

// rewrites is what a HappenedProject says in Is, by the history's words.
var rewrites = map[string]string{
	"renamed": "renamed", "text changed": "text", "what is out of scope changed": "out_of_scope", "dropped": "dropped", "taken back": "taken_back",
}

// foldProject is the project the changes make; nil while none names it.
func (b *Board) foldProject(id string, changes []*Change) *Project {
	if len(changes) == 0 {
		return nil
	}
	p := &Project{}
	p.Record = b.record(ProjectsDir, id, changes, func(c *Change, by, byID string) []string {
		set := c.Project
		if set == nil {
			return nil
		}
		var what []string
		if set.Name != nil && *set.Name != p.Name {
			what = append(what, "renamed")
			p.Name = *set.Name
		}
		over := cmp.Or(set.Over, &ProjectOver{})
		what = append(what, p.Text.write(c, by, byID, set.Text, over.Text, "text")...)
		what = append(what, p.OutOfScope.write(c, by, byID, set.OutOfScope, over.OutOfScope, "what is out of scope")...)
		if set.Dropped != nil && *set.Dropped != p.Dropped {
			what = append(what, "dropped")
			if !*set.Dropped {
				what[len(what)-1] = "taken back"
			}
			p.Dropped = *set.Dropped
		}
		for _, word := range what {
			if is := rewrites[word]; is != "" && c != changes[0] {
				p.rewritten = append(p.rewritten, Happened{What: HappenedProject, Is: is, Decided: c.Decided, Said: b.said(c)})
			}
		}
		return what
	})
	if p.Name == "" {
		return nil
	}
	return p
}

// foldRequirement is the requirement the changes make; nil while they give
// it no project, no label or no demand.
func (b *Board) foldRequirement(id string, changes []*Change) *Requirement {
	if len(changes) == 0 {
		return nil
	}
	r := &Requirement{}
	r.Record = b.record(RequirementsDir, id, changes, func(c *Change, by, byID string) []string {
		said := Said{At: c.At, By: by, ByID: byID, Session: c.Session, Theirs: c.Theirs}
		what := r.mark(c, said)
		set := c.Requirement
		if set == nil {
			return what
		}
		title, text := r.Title.Text, r.Text.Text
		if set.Project != nil && *set.Project != r.Project {
			what = append(what, "put in another project")
			r.Project = *set.Project
		}
		if set.Label != nil && *set.Label != r.Label {
			if r.Label != "" {
				what = append(what, "relabelled from "+r.Label+" to "+*set.Label)
				r.Former = append(r.Former, r.Label)
			}
			r.Label = *set.Label
		}
		over := cmp.Or(set.Over, &RequirementOver{})
		what = append(what, r.Title.write(c, by, byID, set.Title, over.Title, "demand")...)
		what = append(what, r.Text.write(c, by, byID, set.Text, over.Text, "text")...)
		if title != "" && !set.Wording && (r.Title.Text != title || r.Text.Text != text) {
			r.edits = append(r.edits, edit{version: c.version(), decided: c.Decided, Said: said})
		}
		if set.Heading != nil && *set.Heading != r.Heading {
			what = append(what, "put under another heading")
			r.Heading = *set.Heading
		}
		if set.Place != nil && *set.Place != r.Place {
			what = append(what, "placed")
			r.Place = *set.Place
		}
		if set.Replaces != nil && *set.Replaces != r.Replaces {
			what = append(what, "replaces another now")
			if *set.Replaces == "" {
				what[len(what)-1] = "replaces none now"
			}
			r.Replaces = *set.Replaces
		}
		return what
	})
	if r.Project == "" || r.Label == "" || r.Title.Text == "" {
		return nil
	}
	r.correct()
	former := r.Former[:0]
	for _, l := range r.Former {
		if l != r.Label && !slices.Contains(former, l) {
			former = append(former, l)
		}
	}
	r.Former = former
	return r
}

// readEach folds what each directory below dir makes, by id: the first most
// of them, out of at most twice as many entries.
func readEach[T any](src source, folder, dir string, most int, fold func(id string, changes []*Change) *T) (all []*T, skipped int, err error) {
	entries, skipped, err := src.list(filepath.Join(folder, dir))
	if err != nil {
		return nil, 0, err
	}
	for i, d := range entries {
		if i >= 2*most || len(all) >= most {
			return all, skipped + len(entries) - i, nil
		}
		if !d.IsDir() || !ValidID(d.Name()) {
			skipped++
			continue
		}
		changes, n, err := readChanges(src, filepath.Join(folder, dir, d.Name()), d.Name())
		if err != nil {
			return nil, 0, err
		}
		skipped += n
		if one := fold(d.Name(), changes); one != nil {
			all = append(all, one)
		}
	}
	return all, skipped, nil
}

// readProjects reads the projects, the requirements and the releases of the
// board.
func (b *Board) readProjects(src source, folder string) error {
	projects, skipped, err := readEach(src, folder, ProjectsDir, MaxProjects, b.foldProject)
	if err != nil {
		return err
	}
	b.Skipped += skipped
	requirements, skipped, err := readEach(src, folder, RequirementsDir, MaxRequirements, b.foldRequirement)
	if err != nil {
		return err
	}
	b.Skipped += skipped
	b.projects, b.requirements = projects, requirements
	releases, skipped, err := readEach(src, folder, ReleasesDir, MaxReleases, b.foldRelease)
	if err != nil {
		return err
	}
	b.Skipped += skipped
	slices.SortFunc(releases, orderReleases)
	b.releases, b.release = releases, make(map[string]*Release, len(releases))
	for _, r := range releases {
		b.release[r.ID] = r
	}
	for _, r := range requirements {
		b.date(r)
	}
	slices.SortFunc(b.projects, func(x, y *Project) int {
		return cmp.Or(strings.Compare(x.Name, y.Name), first(&x.Record, &y.Record))
	})
	slices.SortFunc(b.requirements, func(x, y *Requirement) int {
		return cmp.Or(strings.Compare(x.Project, y.Project), strings.Compare(x.standing(), y.standing()))
	})
	return nil
}

// first orders two records by when they were made, then by id.
func first(x, y *Record) int {
	return cmp.Or(x.CreatedAt.Compare(y.CreatedAt), strings.Compare(x.ID, y.ID))
}

// maxLinksRead is the most requirements an item is read to serve or to break:
// several people who each add some at once pass MaxLinks, and are kept.
const maxLinksRead = 240

// labelPattern is a label the board gave.
var labelPattern = regexp.MustCompile(`^[Rr]([0-9]{1,9})$`)

func labelNumber(label string) int {
	m := labelPattern.FindStringSubmatch(label)
	if m == nil {
		return 0
	}
	n, _ := strconv.Atoi(m[1])
	return n
}

// labels gives a project's requirements their numbers: one more than any
// that was given, and past the greatest a label has room for, which nobody
// comes to but by typing one, the lowest that was not.
type labels struct {
	given  map[int]bool
	last   int
	lowest int
}

const maxLabelNumber = 999_999_999

func (b *Board) labels(project string) *labels {
	l := &labels{given: map[int]bool{}}
	for _, r := range b.Requirements(project) {
		for _, label := range append([]string{r.Label}, r.Former...) {
			l.take(label)
		}
	}
	return l
}

// take notes a label as given.
func (l *labels) take(label string) {
	n := labelNumber(label)
	l.given[n] = true
	l.last = max(l.last, n)
}

func (l *labels) next() string {
	n := l.last + 1
	if n > maxLabelNumber {
		l.lowest++
		for l.given[l.lowest] {
			l.lowest++
		}
		n = l.lowest
	}
	label := "R" + strconv.Itoa(n)
	l.take(label)
	return label
}

// unplaced is where a requirement with no point stands: behind the others.
// The store gives every one a point.
const unplaced = "z"

// standing is where the requirement stands among its project's: its point,
// and then its id, as a work item's (place.go).
func (r *Requirement) standing() string { return cmp.Or(r.Place, unplaced) + r.ID }

// pointBetween is a point between two standings, an empty one being an end,
// where it goes on by one step; empty when there is no room.
func pointBetween(lo, hi string) string {
	point := ""
	switch {
	case lo == "" && hi == "":
		point = pointOf(1)
	case lo == "":
		point = step(hi, pointHead, -1)
	case hi == "":
		point = step(lo, pointHead, 1)
	}
	return cmp.Or(point, between(lo, hi))
}

// PlaceOf is the point that puts a requirement at spot among the project's
// others: Top, Bottom, or After or Before another by its id. It is empty
// when r stands there already; r is nil for one that is not made yet.
func (b *Board) PlaceOf(r *Requirement, project string, spot Spot) (string, error) {
	var others []string
	at, before := -1, -1
	for _, o := range b.Requirements(project) {
		if r != nil && o.ID == r.ID {
			continue
		}
		others = append(others, o.standing())
		switch o.ID {
		case spot.After:
			at = len(others)
		case spot.Before:
			before = len(others) - 1
		}
	}
	if at < 0 {
		at = before
	}
	switch {
	case spot.Top:
		at = 0
	case spot.Bottom:
		at = len(others)
	case at < 0:
		return "", ErrNeighboursGone
	}
	lo, hi := "", ""
	if at > 0 {
		lo = others[at-1]
	}
	if at < len(others) {
		hi = others[at]
	}
	if r != nil && r.Project == project && r.Place != "" && r.standing() > lo && (hi == "" || r.standing() < hi) {
		return "", nil
	}
	point := pointBetween(lo, hi)
	if point == "" {
		return "", ErrNoRoom
	}
	return point, nil
}

// Projects is every project, by name, the dropped ones too.
func (b *Board) Projects() []*Project { return b.projects }

// ProjectsNamed is the projects that carry that name, letter case aside, and
// were not dropped: more than one after two machines took it at the same
// moment. The one made first is first and answers to the name; the others
// are named by their id until they have another.
func (b *Board) ProjectsNamed(name string) []*Project {
	var out []*Project
	for _, p := range b.projects {
		if !p.Dropped && strings.EqualFold(p.Name, name) {
			out = append(out, p)
		}
	}
	slices.SortStableFunc(out, func(x, y *Project) int { return first(&x.Record, &y.Record) })
	return out
}

// Project is the one with that id, or nil.
func (b *Board) Project(id string) *Project {
	if i := slices.IndexFunc(b.projects, func(p *Project) bool { return p.ID == id }); i >= 0 {
		return b.projects[i]
	}
	return nil
}

// ProjectOf is the project an item is in: its own, or for a work item that
// says none its roadmap item's; nil for none, and for one the board has not.
func (b *Board) ProjectOf(it *Item) *Project {
	if it.Project == "" {
		if above := b.RoadmapOf(it); above != nil {
			return b.Project(above.Project)
		}
	}
	return b.Project(it.Project)
}

// Requirements is those of the project with that id, in the page's order.
func (b *Board) Requirements(project string) []*Requirement {
	var out []*Requirement
	for _, r := range b.requirements {
		if r.Project == project {
			out = append(out, r)
		}
	}
	return out
}

// AllRequirements is every project's, by project and then in the page's
// order.
func (b *Board) AllRequirements() []*Requirement { return b.requirements }

// Requirement is the one with that id, or nil.
func (b *Board) Requirement(id string) *Requirement {
	if i := slices.IndexFunc(b.requirements, func(r *Requirement) bool { return r.ID == id }); i >= 0 {
		return b.requirements[i]
	}
	return nil
}

// Labelled is the project's requirement of that label, letter case aside,
// and when none has it now the one that had it: of two that carry it the one
// made first, which keeps it.
func (b *Board) Labelled(project, label string) *Requirement {
	var now, before *Requirement
	for _, r := range b.Requirements(project) {
		switch {
		case strings.EqualFold(r.Label, label):
			if now == nil || first(&r.Record, &now.Record) < 0 {
				now = r
			}
		case before == nil && slices.ContainsFunc(r.Former, func(l string) bool { return strings.EqualFold(l, label) }):
			before = r
		}
	}
	return cmp.Or(now, before)
}

// NextLabel is the label a new requirement of the project gets.
func (b *Board) NextLabel(project string) string { return b.labels(project).next() }

// LabelClashes is every requirement whose label an older one of its project
// carries too, in the page's order: each is to be given another.
func (b *Board) LabelClashes() []*Requirement {
	var out []*Requirement
	for _, r := range b.requirements {
		if b.Labelled(r.Project, r.Label) != r {
			out = append(out, r)
		}
	}
	return out
}

// Serving is every item that serves the requirement with that id itself, by
// number, and Breaking every one that breaks it.
func (b *Board) Serving(requirement string) []*Item {
	return b.linking(requirement, func(it *Item) []string { return it.Serves })
}

// Breaking is Serving for the items that break it.
func (b *Board) Breaking(requirement string) []*Item {
	return b.linking(requirement, func(it *Item) []string { return it.Breaks })
}

func (b *Board) linking(requirement string, links func(*Item) []string) []*Item {
	var out []*Item
	for _, it := range b.Items {
		if slices.Contains(links(it), requirement) {
			out = append(out, it)
		}
	}
	return out
}

// ErrOneAtATime is a project's change asked to carry a comment beside its
// fields, which might not fit in one file.
var ErrOneAtATime = errors.New("workitem: a project's comment is a change of its own")

// AddProject writes a new project and gives back its id.
func (s Store) AddProject(b *Board, set ProjectFields, who Author) (string, error) {
	if len(b.projects) >= MaxProjects {
		return "", ErrFull
	}
	id, err := s.newID()
	if err != nil {
		return "", err
	}
	return id, s.next(ProjectsDir, &Record{ID: id}, &Change{Project: &set}, who)
}

// ChangeProject writes one change of a project: the fields set gives it, or
// the comment.
func (s Store) ChangeProject(p *Project, set *ProjectFields, comment string, who Author) error {
	if set != nil && comment != "" {
		return ErrOneAtATime
	}
	if set != nil && set.Over == nil {
		if over := (ProjectOver{Text: p.Text.over(set.Text), OutOfScope: p.OutOfScope.over(set.OutOfScope)}); over != (ProjectOver{}) {
			set.Over = &over
		}
	}
	return s.next(ProjectsDir, &p.Record, &Change{Project: set, Comment: comment}, who)
}

// AddRequirement writes a new requirement of a project, under the label and
// at the place set gives it, or the project's next and its last, and gives
// back its id. The caller checked
// that the label is free.
func (s Store) AddRequirement(b *Board, set RequirementFields, who Author) (string, error) {
	if len(b.requirements) >= MaxRequirements {
		return "", ErrFull
	}
	id, err := s.newID()
	if err != nil {
		return "", err
	}
	return id, s.addRequirement(b, id, set, who)
}

// addRequirement is AddRequirement under an id of the caller's.
func (s Store) addRequirement(b *Board, id string, set RequirementFields, who Author) error {
	if set.Label == nil && set.Project != nil {
		label := b.NextLabel(*set.Project)
		set.Label = &label
	}
	if set.Place == nil && set.Project != nil {
		at, err := b.PlaceOf(nil, *set.Project, Spot{Bottom: true})
		if err != nil {
			return err
		}
		set.Place = &at
	}
	return s.next(RequirementsDir, &Record{ID: id}, &Change{Requirement: &set}, who)
}

// ChangeRequirement writes one change of a requirement: the fields set gives
// it, the comment, or both.
func (s Store) ChangeRequirement(r *Requirement, set *RequirementFields, comment string, who Author) error {
	if set != nil && set.Over == nil {
		if over := (RequirementOver{Title: r.Title.over(set.Title), Text: r.Text.over(set.Text)}); over != (RequirementOver{}) {
			set.Over = &over
		}
	}
	return s.next(RequirementsDir, &r.Record, &Change{Requirement: set, Comment: comment}, who)
}

// A Relabelled is one requirement RepairLabels gave another label.
type Relabelled struct {
	ID   string `json:"id"`
	From string `json:"from"`
	To   string `json:"to"`
}

// RepairLabels gives every requirement of b.LabelClashes the next label of
// its project, as Repair does with numbers.
func (s Store) RepairLabels(b *Board, who Author) ([]Relabelled, error) {
	var done []Relabelled
	of := map[string]*labels{}
	for _, r := range b.LabelClashes() {
		if of[r.Project] == nil {
			of[r.Project] = b.labels(r.Project)
		}
		label := of[r.Project].next()
		if err := s.ChangeRequirement(r, &RequirementFields{Label: &label}, "", who); err != nil {
			return done, err
		}
		done = append(done, Relabelled{ID: r.ID, From: r.Label, To: label})
	}
	return done, nil
}

// next writes the change after every one this machine holds of a record
// below dir, the first of one that has none.
func (s Store) next(dir string, r *Record, c *Change, who Author) error {
	if r.seq >= MaxSeq || r.changes >= MaxChanges {
		return ErrFull
	}
	c.Item, c.Seq, c.By, c.ByID, c.WaitingID, c.Session = r.ID, r.seq+1, who.Member, who.ID, who.WaitingID, who.Session
	return s.write(c, dir, r.ID)
}
