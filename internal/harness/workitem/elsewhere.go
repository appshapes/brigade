package workitem

import (
	"cmp"
	"slices"
	"strings"
	"time"
	"unicode/utf8"

	"github.com/appshapes/brigade/internal/protocol"
)

// elsewhere.go is what the board holds of another tool, such as Trello (work
// item 757): where a work item comes from, what was written there and by whom,
// and the people who are known from there and not here yet.
//
// The team's Brigade server alone writes it. Like all of the folder it is
// anyone's text, so it proves nothing: a change that says it came from
// elsewhere counts for less than one of its writer's own, never for more.

// How the card of a work item stands in the tool it is from. StandsLetGo is
// one the board follows no more. StandsDone is one that is finished there and
// has left the lists here, and that can still be written to there: a reader from
// before work item 832 takes it for open.
const (
	ElsewhereOpen     = "open"
	ElsewhereArchived = "archived"
	ElsewhereDeleted  = "deleted"
	ElsewhereMoved    = "moved"
	ElsewhereLetGo    = "let go"
	ElsewhereDone     = "done"
)

// Which of two ways a card went that stands as ElsewhereDeleted without having
// been deleted: the tool shows it to some people alone now, or it cannot be
// read any more and the tool does not say why.
const (
	GoneForSome    = "for some"
	GoneUnreadable = "unreadable"
)

// Why work that is finished in the other tool ended here, or is back: what it
// is part of there, a version or an epic, came out or is not out now, or it
// has been finished for as many days as such work stays on the lists.
const (
	WhyVersion = "version"
	WhyEpic    = "epic"
	WhyDays    = "days"
)

// What a change can carry of another tool, at most.
const (
	MaxElsewhereID     = 64
	MaxElsewhereLink   = 512
	MaxElsewhereName   = 200
	MaxElsewherePeople = 50
	MaxElsewhereTitle  = 16384
	MaxTickLists       = 50
	MaxTicks           = 200
	MaxTickChars       = 1000
	MaxPersonElsewhere = 8
	// MaxFormerKeys is how many keys that it had there a work item keeps.
	MaxFormerKeys     = 20
	MaxElsewhereLinks = 50
	MaxWebLink        = 2048
	MaxElsewhereLines = 50
	MaxLineChars      = 1000
)

// An Elsewhere says where a work item comes from: a card, or whatever the
// tool calls it, and what is told of it there.
type Elsewhere struct {
	// Tool is the tool's word, "trello", and Connection the id of the team's
	// connection to it.
	Tool       string `json:"tool"`
	Connection string `json:"connection,omitzero"`
	// ID, Number and Link are the card's there, and Key is the whole of what
	// people call it by, such as FERRY-41, where that is more than a number.
	ID     string `json:"id"`
	Number int    `json:"number,omitzero"`
	Key    string `json:"key,omitzero"`
	Link   string `json:"link,omitzero"`
	// BoardID and Board are its board there and List the list it is in
	// there, which is not always the one it is in here.
	BoardID string `json:"board_id,omitzero"`
	Board   string `json:"board,omitzero"`
	List    string `json:"list,omitzero"`
	// ListKey is the key of the list here that the list there goes to. It
	// is written also when the work item stays in another one.
	ListKey string `json:"list_key,omitzero"`
	// Tags are the tags that its labels there come to, whatever tags the
	// work item has here.
	Tags   []string `json:"tags,omitzero"`
	Stands string   `json:"stands"`
	// Gone is GoneForSome or GoneUnreadable, and empty for a card that was
	// deleted and for every other Stands. It stands beside Stands and is no
	// word of it, because a reader that does not know a word there takes it for
	// open: one from before work item 832 says deleted of both.
	Gone string `json:"gone,omitzero"`
	// People are those on the card, whoever it was assigned to when it came
	// among them.
	People []ElsewherePerson `json:"people,omitzero"`
	// Links are the links that are attached to the card.
	Links []WebLink `json:"links,omitempty"`
	// Files is how many files stayed on the card there, and CommentsLeft how
	// many comments.
	Files        int `json:"files,omitzero"`
	CommentsLeft int `json:"comments_left,omitzero"`
	// Added is what the card says that has no place in a work item.
	Added *ElsewhereAdded `json:"added,omitzero"`
}

// A WebLink is a link on a card, with its name there.
type WebLink struct {
	Name string `json:"name,omitzero"`
	Link string `json:"link"`
}

// An ElsewherePerson is somebody on a card, with the id of their person here.
type ElsewherePerson struct {
	ID       string `json:"id,omitzero"`
	Name     string `json:"name"`
	PersonID string `json:"person_id,omitzero"`
}

// ElsewhereAdded stands beside the description and is no part of it, so
// whoever writes the description anew leaves it as it is.
type ElsewhereAdded struct {
	// Title is the whole title, where it is longer than one here can be.
	Title    string     `json:"title,omitzero"`
	Ticks    []TickList `json:"ticks,omitzero"`
	Due      time.Time  `json:"due,omitzero"`
	Complete bool       `json:"complete,omitzero"`
	// Lines are what the tool has a field of its own for and the board has
	// none, such as a priority.
	Lines []AddedLine `json:"lines,omitempty"`
}

// An AddedLine is the name of such a field and what stands in it: a text, or
// another work item there by its Key and its Link, with the words before it in
// Text. Two lines of one name are two of one kind.
type AddedLine struct {
	Name string `json:"name"`
	Text string `json:"text,omitzero"`
	Key  string `json:"key,omitzero"`
	Link string `json:"link,omitzero"`
}

// LineEndedAs is the line with the tool's own word for how it ended, which
// stands with how it stands there and not with the others.
const LineEndedAs = "Resolution"

// What a release can be in another tool.
const (
	ElsewhereVersion = "version"
	ElsewhereEpic    = "epic"
)

// A ReleaseElsewhere says what a release is in another tool.
type ReleaseElsewhere struct {
	Tool       string `json:"tool"`
	Connection string `json:"connection,omitzero"`
	ID         string `json:"id"`
	// Is is the tool's word for it: ElsewhereVersion or ElsewhereEpic.
	Is  string `json:"is,omitzero"`
	Key string `json:"key,omitzero"`
	// Name is its whole name there, where the one here is another.
	Name string `json:"name,omitzero"`
	Link string `json:"link,omitzero"`
}

// Word is what people call it there.
func (e *ReleaseElsewhere) Word() string {
	if e.Is == "" {
		return "release"
	}
	return e.Is
}

// clean is what can be used of e: nil without a tool or without an id.
func (e *ReleaseElsewhere) clean() *ReleaseElsewhere {
	if e == nil || !ValidListKey(e.Tool) || !validElsewhereID(e.ID) {
		return nil
	}
	e.Connection, e.Key, e.Link = personID(e.Connection), elsewhereID(e.Key), elsewhereLink(e.Link)
	e.Name = protocol.TruncateRunes(Line(e.Name), MaxLineChars)
	if e.Is != ElsewhereVersion && e.Is != ElsewhereEpic {
		e.Is = ""
	}
	return e
}

// fromElsewhere sets what the release is in another tool, and says what that
// changed.
func (r *Release) fromElsewhere(e *ReleaseElsewhere) []string {
	if e == nil {
		return nil
	}
	was := r.Elsewhere
	r.Elsewhere = e
	switch {
	case was == nil || was.Tool != e.Tool || was.ID != e.ID:
		return []string{"joined to its " + e.Word() + " " + InTool(e.Tool)}
	case was.Key != e.Key || was.Name != e.Name || was.Is != e.Is:
		return []string{"changed " + InTool(e.Tool)}
	}
	return nil
}

// A TickList is a list of things to tick off, and a Tick one of them.
type TickList struct {
	Name  string `json:"name,omitzero"`
	Items []Tick `json:"items,omitzero"`
}

type Tick struct {
	Text string `json:"text"`
	Done bool   `json:"done,omitzero"`
}

// Theirs says of a change that it was made in another tool: by whom, by their
// id there, and which comment there it writes, changes or takes away. Two
// comments of one work item with one Tool and ID are one, the later text of
// which is shown. An Old one was there before the board there was followed, and
// is no news to anybody. Why is there where nobody there did it, and a reader
// that does not know a word there says what was done without it.
type Theirs struct {
	Tool    string `json:"tool"`
	ID      string `json:"id,omitzero"`
	By      string `json:"by,omitzero"`
	Deleted bool   `json:"deleted,omitzero"`
	Old     bool   `json:"old,omitzero"`
	Why     string `json:"why,omitzero"`
}

// A PersonElsewhere is what a person is in another tool: their id there, the
// name they sign in with and the one they are shown by.
type PersonElsewhere struct {
	Tool  string `json:"tool"`
	ID    string `json:"id"`
	Name  string `json:"name,omitzero"`
	Shown string `json:"shown,omitzero"`
}

// ToolName is a tool's name for people.
func ToolName(tool string) string {
	switch tool {
	case "trello":
		return "Trello"
	case "jira":
		return "Jira"
	}
	return tool
}

// InTool is a tool's name after the word that says that something is there:
// people say "on Trello" and "in Jira".
func InTool(tool string) string {
	if tool == "jira" {
		return "in " + ToolName(tool)
	}
	return "on " + ToolName(tool)
}

// BoardIn is what a tool calls that which its work is on.
func BoardIn(tool string) string {
	if tool == "jira" {
		return "space"
	}
	return "board"
}

// validElsewhereID reports whether id can be another tool's id of something.
func validElsewhereID(id string) bool {
	return id != "" && len(id) <= MaxElsewhereID && !strings.ContainsFunc(id, func(c rune) bool {
		return (c < '0' || c > '9') && (c < 'a' || c > 'z') && (c < 'A' || c > 'Z') && !strings.ContainsRune("-_.:", c)
	})
}

func elsewhereID(id string) string {
	if !validElsewhereID(id) {
		return ""
	}
	return id
}

// elsewhereLink is a link to another tool, or none for what a page or a
// terminal could take for more than one.
func elsewhereLink(link string) string {
	if !strings.HasPrefix(link, "https://") || len(link) > MaxElsewhereLink || !validWebLink(link) {
		return ""
	}
	return link
}

// validWebLink reports whether link leads to a page, and to one alone wherever
// it is shown.
func validWebLink(link string) bool {
	rest, ok := strings.CutPrefix(link, "https://")
	if !ok {
		rest, ok = strings.CutPrefix(link, "http://")
	}
	return ok && rest != "" && len(link) <= MaxWebLink &&
		!strings.ContainsFunc(link, func(c rune) bool { return c <= ' ' || c > '~' || strings.ContainsRune("<>\"'`\\", c) })
}

// leadsTo is what of a link says which page it leads to, so that two that lead
// to one card are the same: Trello writes the card's title behind its code.
// Empty when it says none.
func leadsTo(link string) string {
	_, page, _ := strings.Cut(link, "://")
	const card = "trello.com/c/"
	if code, ok := strings.CutPrefix(page, card); ok {
		if i := strings.IndexAny(code, "/?#"); i >= 0 {
			code = code[:i]
		}
		if code == "" {
			return ""
		}
		return card + code
	}
	return strings.TrimRight(page, "/")
}

// Cards is a board's work items by the page of their card in another tool.
type Cards map[string]*Item

// Cards is made once for all links that are looked up: a board can have many
// of both.
func (b *Board) Cards() Cards {
	all := Cards{}
	for _, it := range b.Items {
		if e := it.Elsewhere; e != nil {
			if page := leadsTo(e.Link); page != "" && all[page] == nil {
				all[page] = it
			}
		}
	}
	return all
}

// Keyed is the work item that another tool calls by that key, or called by it
// before: nil for none.
func (b *Board) Keyed(key string) *Item {
	if key == "" {
		return nil
	}
	for _, it := range b.Items {
		if it.Elsewhere != nil && strings.EqualFold(it.Elsewhere.Key, key) {
			return it
		}
	}
	for _, it := range b.Items {
		if slices.ContainsFunc(it.FormerKeys, func(had string) bool { return strings.EqualFold(had, key) }) {
			return it
		}
	}
	return nil
}

// AllKeyed is every work item that another tool calls by that key, or where
// none is called so now, every one that it called so before. There is one,
// unless a space was let go of and another took its key there.
func (b *Board) AllKeyed(key string) []*Item {
	var now, before []*Item
	for _, it := range b.Items {
		switch {
		case key == "":
		case it.Elsewhere != nil && strings.EqualFold(it.Elsewhere.Key, key):
			now = append(now, it)
		case slices.ContainsFunc(it.FormerKeys, func(had string) bool { return strings.EqualFold(had, key) }):
			before = append(before, it)
		}
	}
	if len(now) > 0 {
		return now
	}
	return before
}

// LinkedTo is the work item whose card the link leads to: nil for any other
// page.
func (c Cards) LinkedTo(link string) *Item { return c[leadsTo(link)] }

func elsewhereName(name string) string { return protocol.TruncateRunes(Line(name), MaxElsewhereName) }

func elsewhereCount(n int) int { return min(max(n, 0), MaxNumber) }

// clean is what can be used of e: nil without a tool or without an id.
func (e *Elsewhere) clean() *Elsewhere {
	if e == nil || !ValidListKey(e.Tool) || !validElsewhereID(e.ID) {
		return nil
	}
	e.Connection, e.BoardID, e.Link = personID(e.Connection), elsewhereID(e.BoardID), elsewhereLink(e.Link)
	e.Key = elsewhereID(e.Key)
	e.Board, e.List = elsewhereName(e.Board), elsewhereName(e.List)
	if !ValidListKey(e.ListKey) {
		e.ListKey = ""
	}
	if e.Tags = cleanTags(e.Tags); len(e.Tags) == 0 {
		e.Tags = nil
	}
	e.Number, e.Files, e.CommentsLeft = elsewhereCount(e.Number), elsewhereCount(e.Files), elsewhereCount(e.CommentsLeft)
	if !slices.Contains([]string{ElsewhereArchived, ElsewhereDeleted, ElsewhereMoved, ElsewhereLetGo, ElsewhereDone}, e.Stands) {
		e.Stands = ElsewhereOpen
	}
	if e.Stands != ElsewhereDeleted || e.Gone != GoneForSome && e.Gone != GoneUnreadable {
		e.Gone = ""
	}
	var people []ElsewherePerson
	for _, p := range e.People {
		p.ID, p.Name, p.PersonID = elsewhereID(p.ID), protocol.SanitizeLabel(Line(p.Name)), personID(p.PersonID)
		if p.Name != "" && len(people) < MaxElsewherePeople {
			people = append(people, p)
		}
	}
	e.People = people
	var links []WebLink
	for _, l := range e.Links {
		if validWebLink(l.Link) && len(links) < MaxElsewhereLinks {
			links = append(links, WebLink{Name: elsewhereName(l.Name), Link: l.Link})
		}
	}
	e.Links = links
	e.Added = e.Added.clean()
	return e
}

func (a *ElsewhereAdded) clean() *ElsewhereAdded {
	if a == nil {
		return nil
	}
	a.Title = protocol.TruncateRunes(Line(a.Title), MaxElsewhereTitle)
	var lists []TickList
	for _, l := range a.Ticks {
		var items []Tick
		for _, one := range l.Items {
			one.Text = protocol.TruncateRunes(Line(one.Text), MaxTickChars)
			if one.Text != "" && len(items) < MaxTicks {
				items = append(items, one)
			}
		}
		if len(items) > 0 && len(lists) < MaxTickLists {
			lists = append(lists, TickList{Name: elsewhereName(l.Name), Items: items})
		}
	}
	a.Ticks = lists
	var rows []AddedLine
	for _, one := range a.Lines {
		one.Name, one.Text = elsewhereName(one.Name), protocol.TruncateRunes(Line(one.Text), MaxLineChars)
		if one.Key = elsewhereID(one.Key); one.Key == "" {
			one.Link = ""
		}
		one.Link = elsewhereLink(one.Link)
		if one.Name != "" && one.Text+one.Key != "" && len(rows) < MaxElsewhereLines {
			rows = append(rows, one)
		}
	}
	a.Lines = rows
	if a.Title == "" && len(a.Ticks) == 0 && len(a.Lines) == 0 && a.Due.IsZero() && !a.Complete {
		return nil
	}
	return a
}

// IsComplete reports whether somebody marked the card as complete there,
// which ends nothing here by itself.
func (e *Elsewhere) IsComplete() bool {
	return e != nil && e.Added != nil && e.Added.Complete
}

// same reports whether two say the same, but for whether the card is
// complete, which is said by itself.
func (a *ElsewhereAdded) same(o *ElsewhereAdded) bool {
	if a == nil {
		a = &ElsewhereAdded{}
	}
	if o == nil {
		o = &ElsewhereAdded{}
	}
	return a.Title == o.Title && a.Due.Equal(o.Due) && slices.Equal(a.Lines, o.Lines) &&
		slices.EqualFunc(a.Ticks, o.Ticks, func(x, y TickList) bool { return x.Name == y.Name && slices.Equal(x.Items, y.Items) })
}

// sanitizeTheirs brings what a change says of another tool into the forms the
// board holds. The name on such a change proves nothing, so it is nobody's
// here: it is for nobody, answers nothing, decides nothing, marks nothing and
// changes nothing that a work item waits on, whoever wrote it. The name ends in
// where it is from, also when the file does not say so: every reader leaves out
// "(name not confirmed)" for that ending.
func (c *Change) sanitizeTheirs() {
	t := c.Theirs
	if t == nil {
		return
	}
	if !ValidListKey(t.Tool) {
		c.Theirs = nil
		return
	}
	t.ID, t.By = elsewhereID(t.ID), elsewhereID(t.By)
	if t.Why != WhyVersion && t.Why != WhyEpic && t.Why != WhyDays {
		t.Why = ""
	}
	if on := ", on " + ToolName(t.Tool); c.By != "" && !strings.HasSuffix(c.By, on) {
		c.By = protocol.TruncateRunes(c.By, protocol.MaxHumanLabelChars-utf8.RuneCountInString(on)) + on
	}
	t.Deleted = t.Deleted && t.ID != ""
	if t.Deleted {
		c.Comment = ""
	}
	c.ByID, c.WaitingID, c.Session = "", "", ""
	c.For, c.ForID, c.Answers = "", "", nil
	c.Decision, c.Decided, c.Mark = nil, nil, nil
	if c.Set != nil {
		c.Set.WaitsOn, c.Set.GoesTo = nil, nil
		if c.Set.Over != nil {
			c.Set.Over.Next = nil
		}
	}
}

// fromElsewhere sets what the item is in another tool, and says what that
// changed. isSaid: whether the change says by itself how the work stands now,
// and why: what the tool says of that.
func (it *Item) fromElsewhere(e *Elsewhere, isSaid bool, why string) []string {
	if e == nil {
		return nil
	}
	was, on := it.Elsewhere, " "+InTool(e.Tool)
	it.Elsewhere = e
	if was == nil {
		return []string{"joined to its card" + on}
	}
	var what []string
	// That the team let go of the board, or follows it again, is said of
	// the board once, and is nothing that the card did.
	isTheBoards := e.Stands == ElsewhereLetGo || was.Stands == ElsewhereLetGo && e.Stands == ElsewhereOpen
	if (was.Stands != e.Stands || was.Gone != e.Gone) && !isTheBoards {
		// It was never closed there, and can come back as something else than open.
		isBack := was.Gone != "" && e.Stands != ElsewhereDeleted
		if isBack {
			what = append(what, "comes from "+ToolName(e.Tool)+" again")
		}
		reason := whyItStands(e.Stands, why)
		switch {
		case reason != "":
			what = append(what, reason+on)
		case e.Stands == ElsewhereOpen && isBack:
		// What had ended by what it is part of there can come back by that
		// too, and is then finished there as before.
		case e.Stands == ElsewhereOpen && isSaid && was.Stands == ElsewhereDone:
		case e.Stands == ElsewhereOpen:
			what = append(what, "is open again"+on)
		case e.Stands == ElsewhereDone && isSaid:
		case e.Stands == ElsewhereDone:
			what = append(what, "finished"+on)
		case e.Stands == ElsewhereMoved:
			what = append(what, "moved to a "+BoardIn(e.Tool)+" that is not followed"+on)
		case e.Gone == GoneForSome:
			what = append(what, "is shown only to some people"+on)
		case e.Gone == GoneUnreadable:
			what = append(what, "cannot be read"+on+" any more")
		default:
			what = append(what, e.Stands+on)
		}
	}
	if was.BoardID != e.BoardID && e.Board != "" && e.Stands == ElsewhereOpen {
		what = append(what, "moved to the "+BoardIn(e.Tool)+" "+e.Board+on)
	}
	if was.Key != e.Key && was.Key != "" && e.Key != "" {
		what = append(what, "is "+e.Key+on+" now")
		it.FormerKeys = slices.DeleteFunc(it.FormerKeys, func(had string) bool { return had == e.Key || had == was.Key })
		it.FormerKeys = append(it.FormerKeys, was.Key)
		it.FormerKeys = it.FormerKeys[max(0, len(it.FormerKeys)-MaxFormerKeys):]
	}
	if was.IsComplete() != e.IsComplete() {
		if e.IsComplete() {
			what = append(what, "marked complete"+on)
		} else {
			what = append(what, "no longer marked complete"+on)
		}
	}
	if !was.Added.same(e.Added) || !slices.Equal(was.Links, e.Links) {
		what = append(what, "changed"+on)
	}
	return what
}

// whyItStands is the words for a Why, by how the work stands there now; empty
// where the two do not go together.
func whyItStands(stands, why string) string {
	switch {
	case stands == ElsewhereOpen && why == WhyVersion:
		return "its version is not out now"
	case stands == ElsewhereOpen && why == WhyEpic:
		return "its epic is not done now"
	case stands == ElsewhereDone && why == WhyVersion:
		return "its version is out"
	case stands == ElsewhereDone && why == WhyEpic:
		return "its epic is done"
	case stands == ElsewhereDone && why == WhyDays:
		return "finished for 14 days"
	}
	return ""
}

// putRight says of whom on the card an owner of the team said that they are
// somebody else than they were taken for (work item 769). Nobody signs that:
// nothing in the file proves who said it.
func (b *Board) putRight(it *Item, e *Elsewhere) []string {
	if b.people == nil || e == nil || it.Elsewhere == nil || it.Elsewhere.Tool != e.Tool {
		return nil
	}
	var what []string
	for _, one := range e.People {
		i := slices.IndexFunc(it.Elsewhere.People, func(had ElsewherePerson) bool { return had.ID == one.ID })
		if one.ID == "" || i < 0 {
			continue
		}
		was, now := b.Person(it.Elsewhere.People[i].PersonID), b.Person(one.PersonID)
		if was == nil || now == nil || was.ID == now.ID {
			continue
		}
		is := "is " + now.Name
		if now.NotHere {
			is = "is not in the team"
		}
		// What follows after "; " in a line of the history is another thing
		// that was done.
		said := "an owner of the team said that " + b.shownThere(e.Tool, one) + " on " + ToolName(e.Tool) + " " + is
		what = append(what, strings.ReplaceAll(said, ";", ","))
	}
	return what
}

// shownThere is the name that somebody on a card has in the other tool, as
// far as the board knows it.
func (b *Board) shownThere(tool string, one ElsewherePerson) string {
	for _, p := range b.People() {
		for _, there := range p.Elsewhere {
			if there.Tool == tool && there.ID == one.ID {
				return cmp.Or(there.Shown, there.Name, one.Name)
			}
		}
	}
	return one.Name
}

// theirs puts a comment that was changed or deleted in another tool in the
// place of the one it was, which keeps its time and its writer, and says
// what was done. One the item does not have yet is no comment of the past:
// a text is a new comment, and a deletion leaves nothing.
func (it *Item) theirs(c *Change) (what string, done bool) {
	t := c.Theirs
	if t == nil || t.ID == "" || c.Comment == "" && !t.Deleted {
		return "", false
	}
	i := slices.IndexFunc(it.Comments, func(had Comment) bool {
		return had.Theirs != nil && had.Theirs.Tool == t.Tool && had.Theirs.ID == t.ID
	})
	if i < 0 {
		return "", t.Deleted
	}
	had := &it.Comments[i]
	if had.Text == c.Comment && had.Theirs.Deleted == t.Deleted {
		return "", true
	}
	// A copy, because the one there is the first change's own.
	now := *had.Theirs
	now.Deleted = t.Deleted
	had.Theirs, had.Text, had.ChangedAt = &now, c.Comment, c.At
	switch {
	case t.Deleted && t.Tool == "jira":
		// Jira answers for both as if there were none.
		return "deleted a comment, or let only some read it", true
	case t.Deleted:
		return "comment deleted " + InTool(t.Tool), true
	}
	return "comment changed " + InTool(t.Tool), true
}

// clean is Change.sanitize for what a person is in other tools.
func cleanPersonElsewhere(all []PersonElsewhere) []PersonElsewhere {
	var out []PersonElsewhere
	for _, e := range all {
		e.Name, e.Shown = protocol.SanitizeLabel(Line(e.Name)), protocol.SanitizeLabel(Line(e.Shown))
		if ValidListKey(e.Tool) && validElsewhereID(e.ID) && len(out) < MaxPersonElsewhere &&
			!slices.ContainsFunc(out, func(had PersonElsewhere) bool { return had.Tool == e.Tool && had.ID == e.ID }) {
			out = append(out, e)
		}
	}
	return out
}

// AlikeThere is the people whom another tool shows by that word, where it
// names nobody here: of several who have one name there, each who is not in
// the team is shown with what they sign in with behind it. None where nobody of
// them is one of those. Whoever has the tool behind the name is none: they
// share it with somebody of the team, who can be one that the board knows
// nothing of, and that one is meant.
func (b *Board) AlikeThere(word string) []*Person {
	if word == "" || len(b.Called(word)) > 0 {
		return nil
	}
	ids := b.which(func(who *Person) bool {
		return slices.ContainsFunc(who.Elsewhere, func(there PersonElsewhere) bool { return SameMember(there.Shown, word) })
	})
	out := make([]*Person, 0, len(ids))
	isApart := false
	for _, id := range ids {
		who := b.Person(id)
		out, isApart = append(out, who), isApart || who.NotHere && slices.ContainsFunc(who.Elsewhere, func(there PersonElsewhere) bool {
			return there.Name != "" && strings.HasSuffix(who.Name, " ("+there.Name+")")
		})
	}
	if !isApart {
		return nil
	}
	return out
}

// NotHereYet is the person with that id, or the one person that a word names,
// when they are known from another tool and nobody has let them in: they read
// nothing here, so nothing is asked of them.
func (b *Board) NotHereYet(m Member) *Person {
	who := b.Person(m.ID)
	if m.ID == "" && m.Label != "" {
		if ids := b.Called(m.Label); len(ids) == 1 {
			who = b.Person(ids[0])
		}
	}
	if who == nil || !who.NotHere {
		return nil
	}
	return who
}
