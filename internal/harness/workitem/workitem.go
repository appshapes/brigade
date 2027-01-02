// Package workitem is the team's board (card 263,
// .context/plans/work-items.md): the work items a team keeps in Brigade
// itself, in lists, the way a kanban board keeps cards in columns. The
// board is one folder per team per machine, under Brigade's state
// directory and outside every checkout, which the sync adapter shares
// with every teammate's machine whatever repository their session is in
// (foldersync.BoardFolder), and which package boardexchange exchanges with
// the team's Brigade server where that keeps boards. This package reads and
// writes the folder, and nothing here reaches the backend.
//
// The folder holds CHANGES, never a work item as a file. A change is one
// small JSON file, written once under a name no other writer can pick
// and never rewritten: `items/<id>/<seq>-<millis>-<random>.json` says
// what one session set on one work item — its number, title, description,
// list, assignee, tags, whether it is closed — or the comment it added,
// `lists/<seq>-<millis>-<random>.json` names the board's lists in
// order, renames one or hides one from the default listing, and
// `roadmap/<seq>-<millis>-<random>.json` names the roadmap items in order
// (roadmap.go), and `people/<id>/<seq>-<millis>-<random>.json` says who a
// person of the team is (people.go). A list is a state a work item can be in: it has a key that never
// changes, which is what a work item carries, and a name the team calls
// it by, which can change without a work item noticing. A work item is the fold of its changes: ordered by sequence,
// then time, then file name, the last change that sets a field wins.
// Two machines therefore never write one file, the sync engine never
// makes a conflict copy, and two members who change one work item at the
// same moment both keep what they wrote.
//
// A sequence is the highest one the writer has seen for the work item,
// plus one, so a change made after reading another always follows it,
// whatever the two machines' clocks say.
//
// A work item's number is the highest number the writer knows plus one.
// With no server to hand numbers out, two machines that add a work item
// before either has the other's can take the same number: then the one
// created first keeps it, and Store.Repair gives every other the next
// free number, as a change of its own that the work item's history shows.
//
// Every file is a teammate's text (docs/security.md: any teammate's
// machine can write anything into a synced folder). The readers here
// take only files whose name, size and shape are a change's, follow no
// symlink, cap and sanitise every string, and skip the rest.
package workitem

import (
	"cmp"
	"encoding/json/v2"
	"errors"
	"io"
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"time"

	"github.com/appshapes/brigade/internal/protocol"
)

// Version is the change shape this package writes and reads.
const Version = 1

// The folder's layout.
const (
	ItemsDir   = "items"
	ListsDir   = "lists"
	RoadmapDir = "roadmap"
)

// The caps a change keeps to, whoever wrote it. The text caps are in code
// points.
const (
	// MaxChangeBytes caps a file a reader will decode. The largest change
	// sets a title, a description and the tags and adds a comment, every
	// one at its cap; written with every code point an escaped surrogate
	// pair (`\uD83D\uDE00`, 12 bytes), which any JSON encoder may do and
	// a reader has to take, it fits (changeFits). Of files beside them,
	// filesFit says what does. Brigade's own writer spends at most 4 bytes
	// on a code point.
	MaxChangeBytes = 1 << 20
	// MaxTitleChars caps a title, MaxDescriptionChars a description and
	// MaxCommentChars a comment (work item 304 raised the last two from
	// 8,000 and 4,000; a reader of 0.50.0 to 0.53.1 still cuts a text at
	// those, and skips a file over 128 KiB).
	MaxTitleChars       = 200
	MaxDescriptionChars = 65536
	MaxCommentChars     = 16384
	// MaxLists caps the board's lists, MaxListChars a list's name and
	// MaxListKeyChars its key; MaxTags a work item's tags and MaxTagChars
	// a tag.
	MaxLists        = 24
	MaxListChars    = 64
	MaxListKeyChars = 32
	MaxTags         = 12
	MaxTagChars     = 48
	// MaxItems caps the work items of a board and MaxChanges the changes
	// of one work item (and of the lists). The writer refuses past either
	// (ErrFull), so a change that is written is a change that is read; a
	// reader folds no more, the first by name, and looks at no more than
	// twice as many names in a directory. Read counts what it left out.
	// The caps bound one file and the count of one work item's changes,
	// not the folder: a read costs time and memory in proportion to what
	// the folder holds. A folder a teammate's machine filled to every cap
	// is MaxChanges files of MaxChangeBytes for each of MaxItems work items
	// (about 2 GiB for one work item, and every comment of it is held
	// after the fold), bounded in the end by the disk and by what sync
	// delivers; that machine can already forge any change (docs/security.md
	// section 19).
	MaxItems   = 20000
	MaxChanges = 2000
	// MaxSeq is the highest sequence, and MaxNumber the highest number, a
	// reader takes: the nine digits a file name gives a sequence.
	MaxSeq    = 999_999_999
	MaxNumber = 999_999_999
)

// changeFits is the largest change a writer can make at the caps, every
// code point 12 bytes, with 16 KiB for its other members (the ids, the
// labels and the session's name at their protocol caps come to under
// 5 KB at 12 bytes a code point). The conversion below stops compiling
// the day MaxChangeBytes falls under it.
const changeFits = 12*(MaxTitleChars+MaxDescriptionChars+MaxCommentChars+MaxTags*MaxTagChars+MaxWaits*(protocol.MaxHumanLabelChars+MaxWaitChars)) + 16<<10

const _ = uint(MaxChangeBytes - changeFits)

// idPattern is a work item's id, its directory's name: 16 hex digits.
// changePattern is a change's file name: the sequence in nine digits, the
// writer's time in milliseconds in thirteen, and eight random hex digits.
// A sync engine's own files — a conflict copy, a temporary, its marker —
// match neither.
var (
	idPattern     = regexp.MustCompile(`^[0-9a-f]{16}$`)
	changePattern = regexp.MustCompile(`^[0-9]{9}-[0-9]{13}-[0-9a-f]{8}\.json$`)
)

// ValidID reports whether id can be a work item's id.
func ValidID(id string) bool { return idPattern.MatchString(id) }

// A Change is one file of the folder: what one session set on one work
// item, or the comment it added, or the board's lists as it named them.
type Change struct {
	Version int `json:"v"`
	// Item is the work item's id, the name of the directory the file is
	// in; absent in a change of the lists.
	Item string `json:"item,omitzero"`
	// Seq orders the changes of one work item (or of the lists): the
	// highest the writer had seen, plus one.
	Seq int `json:"seq"`
	// At is the writer's clock.
	At time.Time `json:"at"`
	// By is the writer's label as the roster shows it and Session its
	// session's name: the writer's own words, like every string here.
	By      string `json:"by,omitzero"`
	Session string `json:"session,omitzero"`
	// ByID is the id of the writer's person, once the writer has one
	// (people.go).
	ByID string `json:"by_id,omitzero"`
	// WaitingID stands in its place while the writer waits for the owner's word
	// on who they are: it leads to nobody until then, and to their person after
	// (work item 692).
	WaitingID string `json:"waiting_id,omitzero"`
	// Set is the fields this change sets; Comment the comment it adds;
	// Lists, in a change of the lists, the board's lists in order;
	// Rename, in another, the new name of the one list whose key it
	// carries; and Hide, in a third, whether the list with that key is
	// left out of the default listing (lists.go says how the three fold).
	Set     *Fields `json:"set,omitzero"`
	Comment string  `json:"comment,omitzero"`
	// For and ForID are whom the comment is for, and Answers the versions of
	// the notes for its member that it answers (notes.go). A reader
	// from before work item 639 shows the comment without them.
	For     string     `json:"for,omitzero"`
	ForID   string     `json:"for_id,omitzero"`
	Answers []string   `json:"answers,omitempty"`
	Lists   []ListName `json:"lists,omitzero"`
	Rename  *ListName  `json:"rename,omitzero"`
	Hide    *Hide      `json:"hide,omitzero"`
	// Order, in a change of the roadmap, is the roadmap items' ids in
	// order (roadmap.go).
	Order []string `json:"order,omitzero"`
	// Person, in a change of a person, is all of that person, whose id is
	// the change's Item (people.go).
	Person *Person `json:"person,omitzero"`
	// Project, in a change of a project, and Requirement, in one of a
	// requirement, are the fields it sets of the one whose id is the
	// change's Item (projects.go).
	Project     *ProjectFields     `json:"project,omitzero"`
	Requirement *RequirementFields `json:"requirement,omitzero"`
	// Release, in a change of a release, is the fields it sets of the one whose
	// id is the change's Item (releases.go).
	Release *ReleaseFields `json:"release,omitzero"`
	// Mark, in a change of a requirement, is what its writer says of it
	// (marks.go).
	Mark *MarkFields `json:"mark,omitzero"`
	// Decision is a decision, in a change of an item, a requirement or a
	// project; Decided names the one that this change follows from
	// (decisions.go).
	Decision *DecisionFields `json:"decision,omitzero"`
	Decided  *DecisionRef    `json:"decided,omitzero"`
	// Theirs says that the change was made in another tool (elsewhere.go).
	Theirs *Theirs `json:"theirs,omitzero"`
	// Files, in a change of an item, is the files that it adds, takes away or
	// puts back (files.go). A reader from before work item 781 shows none.
	Files []FileFields `json:"files,omitempty"`

	// name is the file's name, the last key of the fold's order.
	name string
}

// Fields are the fields of a work item a change can set: a nil member is
// left as it was. List is a list's key. An empty Assignee is nobody; an
// empty Tags is none. Kind is KindRoadmap for a roadmap item and empty
// for a work item; Roadmap is the id of the roadmap item a work item is
// under, empty for none (work item 404, roadmap.go). A reader from before
// the two knows neither and shows a roadmap item as a work item.
type Fields struct {
	Number      *int    `json:"number,omitzero"`
	Title       *string `json:"title,omitzero"`
	Description *string `json:"description,omitzero"`
	List        *string `json:"list,omitzero"`
	Assignee    *string `json:"assignee,omitzero"`
	// AssigneeID is the id of the assignee's person beside its label. It
	// says nothing without Assignee, and an Assignee without it is a label
	// alone.
	AssigneeID *string   `json:"assignee_id,omitzero"`
	Tags       *[]string `json:"tags,omitzero"`
	// State is how the item is said to stand and WaitsOn what it waits on
	// (stands.go). Closed is what a change from before work item 609 says
	// in place of State: read, and written by no command.
	State   *string `json:"state,omitzero"`
	WaitsOn *[]Wait `json:"waits_on,omitzero"`
	Closed  *bool   `json:"closed,omitzero"`
	Kind    *string `json:"kind,omitzero"`
	Roadmap *string `json:"roadmap,omitzero"`
	// Place is where in its list the work item was put by hand (place.go).
	// A reader from before work item 592 does not know it and shows the
	// list by number.
	Place *Place `json:"place,omitzero"`
	// Over is which versions of the title and of the description this change
	// was written over (texts.go).
	Over *Over `json:"over,omitzero"`
	// Project is the id of the project the item is in, empty for none;
	// Serves and Breaks change which requirements it serves and which it
	// breaks (projects.go).
	Project *string `json:"project,omitzero"`
	Serves  *Links  `json:"serves,omitzero"`
	Breaks  *Links  `json:"breaks,omitzero"`
	// Releases changes which releases it is to go out in (releases.go).
	Releases *Links `json:"releases,omitzero"`
	// Urgent marks the work item as urgent, or takes the mark off (urgent.go).
	// A reader from before work item 677 does not know it and shows none.
	Urgent *bool `json:"urgent,omitzero"`
	// Elsewhere is all of where the item comes from in another tool
	// (elsewhere.go). A reader from before work item 757 shows none of it.
	Elsewhere *Elsewhere `json:"elsewhere,omitzero"`
	// GoesTo is the board in another tool that the item is to go on too, or
	// that it stays here alone (goesto.go). A reader from before work item 762
	// does not know it and shows none.
	GoesTo *GoesTo `json:"goes_to,omitzero"`
}

// An Item is one work item, folded from its changes.
type Item struct {
	// ID is the id the item's changes are kept under; Number the number
	// people and commits call it by.
	ID     string `json:"id"`
	Number int    `json:"number"`
	// Former is the numbers the item carried before the one it has, oldest
	// first: after two machines took one number, the item that was given
	// another keeps the one it had here (work item 391). People, commits
	// and plans that named it by that number name the other item now.
	Former []int `json:"former_numbers,omitzero"`
	// FormerKeys is the keys that another tool called it by before the one it
	// has there, oldest first: that tool gives no other work one of them.
	FormerKeys []string `json:"former_keys,omitzero"`
	Title      string   `json:"title"`
	// lifted is the highest round number the item had for a moment, by a
	// change of the server for another tool (roundNumbers).
	lifted int
	// Description is free text, line breaks kept.
	Description string `json:"description,omitzero"`
	// TitleVersion and DescriptionVersion name the version of each that is
	// shown, and the two others are the versions written at the same time,
	// the latest first, which nobody has settled (texts.go).
	TitleVersion       string        `json:"title_version"`
	DescriptionVersion string        `json:"description_version,omitzero"`
	TitleBeside        []TextVersion `json:"title_beside,omitzero"`
	DescriptionBeside  []TextVersion `json:"description_beside,omitzero"`
	// trail is how it stood after each of its changes (marks.go).
	trail []footing
	// written is its changes, in their order.
	written []written
	// titles and descriptions are what those four are read from.
	titles, descriptions versions
	// List is the key of the list the item is in, as its last move
	// wrote it; ListName that list's name on the board now, "" for a list
	// the board no longer has.
	List     string `json:"list"`
	ListName string `json:"list_name,omitzero"`
	// Assignee is the name of the person the item is assigned to, or the
	// roster label where the board has no one person for it; "" for nobody.
	Assignee string `json:"assignee,omitzero"`
	// AssigneeID is that person's id, and AssigneeMayBe the ids of the
	// people a label alone may stand for.
	AssigneeID    string   `json:"assignee_id,omitzero"`
	AssigneeMayBe []string `json:"assignee_may_be,omitzero"`
	Tags          []string `json:"tags"`
	// State is what was said of the item last: StateOpen, StateLater,
	// StateDone, StateDropped or StateEnded. Board.Stands says how it
	// stands. WaitsOn is what it waits on, as its last change wrote it:
	// Board.Waits says which of it is not over.
	State   string `json:"state"`
	WaitsOn []Wait `json:"waits_on,omitzero"`
	// Decided names the decision that the state follows from, when whoever
	// said it last named one.
	Decided *DecisionRef `json:"decided,omitzero"`
	// Kind is KindRoadmap for a roadmap item, empty for a work item.
	// Roadmap is the id of the roadmap item the work item is under, as its
	// last change wrote it: Board.RoadmapOf says whether the board has it.
	Kind    string `json:"kind,omitzero"`
	Roadmap string `json:"roadmap,omitzero"`
	// Project is the id of the project it says it is in: Board.ProjectOf
	// says which it is in. Serves and Breaks are ids of requirements, of any
	// project, and one may not be on this machine yet.
	Project string   `json:"project,omitzero"`
	Serves  []string `json:"serves,omitzero"`
	Breaks  []string `json:"breaks,omitzero"`
	// Releases is the ids of the releases it is to go out in, or did.
	Releases []string `json:"releases,omitzero"`
	// Place is where the work item was last put by hand, which counts in
	// the list it names alone (Standing); zero for one that never was, or
	// that stands by its number again.
	Place Place `json:"place,omitzero"`
	// Urgent is what was said last: Board.Urgent says whether it is urgent now.
	Urgent bool `json:"urgent,omitzero"`
	// Elsewhere is where it comes from in another tool, nil for one that was
	// made here.
	Elsewhere *Elsewhere `json:"elsewhere,omitzero"`
	// GoesTo is what was said last of whether it goes on a board there, nil
	// when nobody said.
	GoesTo *GoesTo `json:"goes_to,omitzero"`
	// Files is the files that it has, in the order they were added, and
	// FilesGone those that were taken away, the last one first (files.go).
	Files     []File `json:"files,omitempty"`
	FilesGone []File `json:"files_gone,omitempty"`
	// CreatedAt and CreatedBy are the first change's time and writer, by
	// name as Assignee is; UpdatedAt the latest change's time.
	CreatedAt   time.Time `json:"created_at"`
	CreatedBy   string    `json:"created_by,omitzero"`
	CreatedByID string    `json:"created_by_id,omitzero"`
	// CreatedTheirs is there for one that somebody made in another tool.
	CreatedTheirs *Theirs   `json:"created_theirs,omitzero"`
	UpdatedAt     time.Time `json:"updated_at"`
	// Comments are the comments, oldest first; History one line per
	// change, oldest first.
	Comments []Comment `json:"comments"`
	History  []Event   `json:"history"`

	// seq is the highest sequence among the item's changes, and changes
	// how many of them were read.
	seq     int
	changes int
	// settledNext is the decisions whose next a later list of what it waits on
	// took the place of (decisions.go).
	settledNext []string
	// files is all that it has or had.
	files []File
}

// A Comment is one comment on a work item, or a decision, which has no text of
// its own.
type Comment struct {
	At       time.Time `json:"at"`
	By       string    `json:"by,omitzero"`
	ByID     string    `json:"by_id,omitzero"`
	Session  string    `json:"session,omitzero"`
	Text     string    `json:"text"`
	Decision *Decision `json:"decision,omitzero"`
	// Version names a comment that is for somebody, For and ForID; Answered
	// says that they have answered it. Answers is the versions of the notes
	// that this comment answers.
	Version  string   `json:"version,omitzero"`
	For      string   `json:"for,omitzero"`
	ForID    string   `json:"for_id,omitzero"`
	Answered bool     `json:"answered,omitzero"`
	Answers  []string `json:"answers,omitempty"`
	// Theirs is there for one that was written in another tool, and says
	// whether it was deleted there. ChangedAt is when it was changed or
	// deleted last.
	Theirs    *Theirs   `json:"theirs,omitzero"`
	ChangedAt time.Time `json:"changed_at,omitzero"`
	// byLabel and forLabel are the labels of By and For, which are the names
	// to show: who somebody is goes by the label where no id says it.
	byLabel, forLabel string
	// forNotHere is there while whom it is for is not here yet.
	forNotHere bool
}

// An Event is one change of a work item, said in a few fixed words.
type Event struct {
	At      time.Time `json:"at"`
	By      string    `json:"by,omitzero"`
	ByID    string    `json:"by_id,omitzero"`
	Session string    `json:"session,omitzero"`
	What    string    `json:"what"`
	// Decided names the decision that the change says it follows from.
	Decided *DecisionRef `json:"decided,omitzero"`
	// Theirs is there for one that was made in another tool.
	Theirs *Theirs `json:"theirs,omitzero"`
	// Files is the ids of the files that it added, took away or put back.
	Files []string `json:"files,omitempty"`
}

// A Board is the team's board as one machine holds it now.
type Board struct {
	// Lists is the board's lists in order: those of the latest change
	// that named them, or DefaultLists when nobody named any, each under
	// the name it has now.
	Lists []List
	// Items is every work item, open and closed, by number.
	Items []*Item
	// Skipped counts what Read left out: a file or a directory in the
	// folder that is not a change or a work item, or is past a cap.
	Skipped int

	// past is the lists the board had once and has no longer, each
	// under its key and the last name it had: naming one again gives it
	// its key back, and with the key the work items left in it.
	past []List
	// listsSeq is the highest sequence among the changes of the lists,
	// and listsChanges how many of them were read.
	listsSeq     int
	listsChanges int
	// order is the ids the latest change of the roadmap names, in its
	// order; orderSeq the highest sequence among those changes and
	// orderChanges how many of them were read.
	order        []string
	orderSeq     int
	orderChanges int
	// projects is every project by name, and requirements every requirement
	// by project and place (projects.go).
	projects     []*Project
	requirements []*Requirement
	releases     []*Release
	release      map[string]*Release
	// hid is when each list was hidden last and by whom, by its key, and
	// behind the items behind the requirements (marks.go).
	hid    map[string]Said
	behind behind
	// saidIn is the releases that say something of an item, by its id.
	saidIn map[string][]*Release
	// parts is where each roadmap item is on the roadmap, by its id.
	parts map[string]string
	// at is where each item is in Items, by its id.
	at map[string]int
	// people is who the board's labels stand for; nil on a Board nobody
	// read.
	people *people
}

// Read folds the board in folder. A folder that does not exist yet — a
// board nobody has written to — is an empty board with the default lists.
// A directory that cannot be read is an error, never an empty board: a
// caller that took one for the other would hand out a number the board
// already has.
func Read(folder string) (*Board, error) {
	return readFrom(disk{}, folder)
}

// readFrom folds the board that src has in folder.
func readFrom(src source, folder string) (*Board, error) {
	b := &Board{Items: []*Item{}}
	who, skipped, err := readPeople(src, folder)
	if err != nil {
		return nil, err
	}
	b.people, b.Skipped = who, skipped
	lists, skipped, err := readChanges(src, filepath.Join(folder, ListsDir), "")
	if err != nil {
		return nil, err
	}
	b.Skipped += skipped
	b.Lists, b.past = foldLists(lists)
	b.listsChanges = len(lists)
	for _, c := range lists {
		b.listsSeq = max(b.listsSeq, c.Seq)
		if c.Hide != nil && c.Hide.Hidden {
			if b.hid == nil {
				b.hid = map[string]Said{}
			}
			b.hid[c.Hide.Key] = b.said(c)
		}
	}
	orders, skipped, err := readChanges(src, filepath.Join(folder, RoadmapDir), "")
	if err != nil {
		return nil, err
	}
	b.Skipped += skipped
	b.orderChanges = len(orders)
	for _, c := range orders {
		b.orderSeq = max(b.orderSeq, c.Seq)
		if len(c.Order) > 0 {
			b.order = c.Order
		}
	}
	if err := b.readProjects(src, folder); err != nil {
		return nil, err
	}
	dir := filepath.Join(folder, ItemsDir)
	entries, skipped, err := src.list(dir)
	if err != nil {
		return nil, err
	}
	b.Skipped += skipped
	for i, d := range entries {
		if i >= 2*MaxItems || len(b.Items) >= MaxItems {
			b.Skipped += len(entries) - i
			break
		}
		// A symlink is not a directory to DirEntry, so none is followed.
		if !d.IsDir() || !ValidID(d.Name()) {
			b.Skipped++
			continue
		}
		changes, skipped, err := readChanges(src, filepath.Join(dir, d.Name()), d.Name())
		if err != nil {
			return nil, err
		}
		b.Skipped += skipped
		if it := b.fold(d.Name(), changes); it != nil {
			b.Items = append(b.Items, it)
		}
	}
	slices.SortFunc(b.Items, func(x, y *Item) int {
		return cmp.Or(cmp.Compare(x.Number, y.Number), older(x, y))
	})
	b.link()
	return b, nil
}

// ReadItem folds the one work item with that id as the folder holds it
// now, without reading the rest of the board: nil when the folder holds
// no such work item. The names of the item's list, its history and its
// people are those b was read with.
func (b *Board) ReadItem(folder, id string) (*Item, error) {
	changes, err := readItemChanges(folder, id)
	if err != nil {
		return nil, err
	}
	return b.fold(id, changes), nil
}

// readItemChanges reads the changes of the one work item with that id, in
// the fold's order: none for an id that is no work item's, or under an
// items directory that is no real directory.
func readItemChanges(folder, id string) ([]*Change, error) {
	if !ValidID(id) {
		return nil, nil
	}
	items := filepath.Join(folder, ItemsDir)
	_, skipped, err := disk{}.list(items)
	if err != nil || skipped > 0 {
		return nil, err
	}
	changes, _, err := readChanges(disk{}, filepath.Join(items, id), id)
	return changes, err
}

// A Revision is one description a work item has had: the text a change
// gave it, and that change's time and writer. An empty Text is a
// description that was removed.
type Revision struct {
	At      time.Time `json:"at"`
	By      string    `json:"by,omitzero"`
	ByID    string    `json:"by_id,omitzero"`
	Session string    `json:"session,omitzero"`
	Text    string    `json:"text"`
	Theirs  *Theirs   `json:"theirs,omitzero"`
}

// ReadDescriptions is every description the work item with that id has
// had, oldest first, the last being the one it has now: one for each
// change that gave it another description than it had, which is each
// `description changed` of its history and the description it was
// created with. None for a work item that never had one. A work item
// shows its latest description only, and the folder keeps every change,
// so this is how a description that was replaced is read back (work item
// 390).
func (b *Board) ReadDescriptions(folder, id string) ([]Revision, error) {
	changes, err := readItemChanges(folder, id)
	if err != nil {
		return nil, err
	}
	var out []Revision
	now := ""
	for _, c := range changes {
		if c.Set == nil || c.Set.Description == nil || *c.Set.Description == now {
			continue
		}
		now = *c.Set.Description
		by, byID := b.writer(c)
		out = append(out, Revision{At: c.At, By: by, ByID: byID, Session: c.Session, Text: now, Theirs: c.Theirs})
	}
	return out, nil
}

// older orders two work items by when they were created, then by id: the
// order that decides which of two keeps a number both took.
func older(x, y *Item) int {
	return cmp.Or(x.CreatedAt.Compare(y.CreatedAt), strings.Compare(x.ID, y.ID))
}

// readChanges reads the changes in dir, the first MaxChanges by name,
// each sanitised: a file whose name is not a change's, that is not a
// regular file, is past MaxChangeBytes, does not decode, is of another
// version, names another work item than id, or carries no usable
// sequence or time, is counted and skipped. A dir that is no real
// directory holds no change (source); one that cannot be listed is an
// error.
func readChanges(src source, dir, id string) (changes []*Change, skipped int, err error) {
	entries, skipped, err := src.list(dir)
	if err != nil {
		return nil, 0, err
	}
	for i, d := range entries {
		if i >= 2*MaxChanges || len(changes) >= MaxChanges {
			skipped += len(entries) - i
			break
		}
		if !isChangeName(d) {
			skipped++
			continue
		}
		c, err := readChange(src, filepath.Join(dir, d.Name()))
		if err != nil || c.Item != id {
			skipped++
			continue
		}
		c.name = d.Name()
		c.sanitize()
		changes = append(changes, c)
	}
	slices.SortStableFunc(changes, func(x, y *Change) int {
		return cmp.Or(cmp.Compare(x.Seq, y.Seq), x.At.Compare(y.At), strings.Compare(x.name, y.name))
	})
	return changes, skipped, nil
}

// isChangeName is the reader's rule for an entry that may hold a
// change: no directory, and a change's name. Anything else in a synced
// folder (file sync's own marker, a file still arriving under a temporary
// name) is no change, here and in State.
func isChangeName(d os.DirEntry) bool {
	return !d.IsDir() && changePattern.MatchString(d.Name())
}

// readChange reads one file as a change, within the rules every read of
// a synced folder keeps: a regular file, no symlink followed, at most
// MaxChangeBytes.
func readChange(src source, path string) (*Change, error) {
	f, err := src.open(path)
	if err != nil {
		return nil, err
	}
	defer func() { _ = f.Close() }()
	fi, err := f.Stat()
	if err != nil {
		return nil, err
	}
	if !fi.Mode().IsRegular() || fi.Size() > MaxChangeBytes {
		return nil, errors.New("workitem: not a change file")
	}
	data, err := io.ReadAll(io.LimitReader(f, MaxChangeBytes+1))
	if err != nil {
		return nil, err
	}
	if len(data) > MaxChangeBytes {
		return nil, errors.New("workitem: the change is larger than a change can be")
	}
	var c Change
	if err := json.Unmarshal(data, &c); err != nil {
		return nil, errors.New("workitem: the change is not a JSON document of the expected shape")
	}
	if c.Version != Version || c.Seq < 1 || c.Seq > MaxSeq || c.At.IsZero() {
		return nil, errors.New("workitem: the change is of another version, or carries no sequence or time")
	}
	return &c, nil
}

// sanitize caps and sanitises every string of a change read from the
// folder, and drops a member that is not usable: a number out of range,
// an empty title or list.
func (c *Change) sanitize() {
	c.By = protocol.SanitizeLabel(Line(c.By))
	c.Session = protocol.OneLineName(c.Session)
	c.Comment = protocol.TruncateRunes(Block(c.Comment), MaxCommentChars)
	c.sanitizeNote()
	c.sanitizeTheirs()
	c.Lists = cleanLists(c.Lists)
	c.Order = cleanOrder(c.Order)
	c.ByID, c.WaitingID = personID(c.ByID), personID(c.WaitingID)
	c.Decision, c.Decided = c.Decision.clean(), cited(c.Decided)
	c.Files = cleanFiles(c.Files)
	if c.Person != nil {
		c.Person.sanitize()
	}
	if c.Project != nil {
		c.Project.sanitize()
	}
	if c.Requirement != nil {
		c.Requirement.sanitize()
	}
	if c.Release != nil {
		c.Release.sanitize()
	}
	if c.Mark != nil {
		c.Mark.sanitize()
		if !validMark(c.Mark.Is) || c.Mark.Is == MarkTakenBack && c.Mark.Of == "" {
			c.Mark = nil
		}
	}
	if r := c.Rename; r != nil {
		r.Name = protocol.TruncateRunes(Line(r.Name), MaxListChars)
		if !ValidListKey(r.Key) || r.Name == "" {
			c.Rename = nil
		}
	}
	if h := c.Hide; h != nil && !ValidListKey(h.Key) {
		c.Hide = nil
	}
	s := c.Set
	if s == nil {
		return
	}
	if s.Number != nil && (*s.Number < 1 || *s.Number > MaxNumber) {
		s.Number = nil
	}
	if s.Title != nil {
		if t := protocol.TruncateRunes(Line(*s.Title), MaxTitleChars); t != "" {
			s.Title = &t
		} else {
			s.Title = nil
		}
	}
	if s.Over != nil {
		s.Over.sanitize()
	}
	if s.Description != nil {
		d := protocol.TruncateRunes(Block(*s.Description), MaxDescriptionChars)
		s.Description = &d
	}
	if s.List != nil && !ValidListKey(*s.List) {
		s.List = nil
	}
	if s.Assignee != nil {
		a := protocol.SanitizeLabel(Line(*s.Assignee))
		s.Assignee = &a
	}
	if s.AssigneeID != nil && !ValidID(*s.AssigneeID) {
		s.AssigneeID = nil
	}
	if s.Tags != nil {
		l := cleanTags(*s.Tags)
		s.Tags = &l
	}
	if s.State != nil && !settable(*s.State) {
		s.State = nil
	}
	if s.WaitsOn != nil {
		w := cleanWaits(*s.WaitsOn)
		s.WaitsOn = &w
	}
	if s.Kind != nil && *s.Kind != "" && *s.Kind != KindRoadmap {
		s.Kind = nil
	}
	if s.Roadmap != nil && *s.Roadmap != "" && !ValidID(*s.Roadmap) {
		s.Roadmap = nil
	}
	s.Elsewhere = s.Elsewhere.clean()
	s.GoesTo = s.GoesTo.clean()
	s.Project = linked(s.Project, true)
	s.Serves.sanitize(MaxLinks)
	s.Breaks.sanitize(MaxLinks)
	s.Releases.sanitize(MaxReleasesNamed)
	if p := s.Place; p != nil && (!ValidListKey(p.List) || p.At != "" && !validPoint(p.At)) {
		s.Place = nil
	}
}

// Line folds s onto one sanitised line: protocol.Sanitize (repair, NFC,
// control characters and the frame's tags), then every run of whitespace
// to one space.
func Line(s string) string {
	return strings.Join(strings.Fields(protocol.Sanitize(s)), " ")
}

// Block sanitises a text that keeps its line breaks (a description, a
// comment): protocol.Sanitize, which also removes a carriage return, then
// the blank lines and spaces around the whole.
func Block(s string) string {
	return strings.TrimSpace(protocol.Sanitize(s))
}

// cleanTags is the tags of a change read from the board: those it held
// before work item 570, then split, with no cap of their own. A read keeps
// what a board holds, and the cap is for what a command takes in.
func cleanTags(tags []string) []string {
	split := SplitTags(cleanNames(tags, MaxTags, MaxTagChars))
	return cleanNames(split, len(split), MaxTagChars)
}

// SplitTags is tags with each one that holds a comma split at its
// commas, in order, so that no tag holds a comma whichever road it came
// by (work item 570): `work-item add --tag a,b` always split its value,
// but `work-item tag` took each argument whole, and one quoted argument
// with a comma in it became one tag that `show` and `list` print exactly
// as they print two, and that `--tag` finds under neither name. A change
// read from the folder goes through it too, so a tag stored that way
// before reads as the tags it was meant to be. The pieces are not
// cleaned: whoever cleans them drops the empty ones.
func SplitTags(tags []string) []string {
	out := make([]string, 0, len(tags))
	for _, t := range tags {
		out = append(out, strings.Split(t, ",")...)
	}
	return out
}

// cleanNames is a list of names — a work item's tags — each on one
// sanitised line of at most chars code points, the
// empty ones and the repeats (compared without case) dropped, at most
// limit of them. Never nil.
func cleanNames(names []string, limit, chars int) []string {
	out := make([]string, 0, min(len(names), limit))
	for _, n := range names {
		n = protocol.TruncateRunes(Line(n), chars)
		if n == "" || len(out) >= limit || slices.ContainsFunc(out, func(o string) bool { return strings.EqualFold(o, n) }) {
			continue
		}
		out = append(out, n)
	}
	return out
}

// fold is the work item its changes make, in the order readChanges gave
// them, or nil while they make none: an item has a number, a title and a
// list, which its first change sets, so one whose first change has not
// reached this machine yet is not shown until it has. lists is the
// board's lists: the item's list and its history read with the names
// they have now, and with the key for a list the board no longer has; its
// people read with theirs.
func (b *Board) fold(id string, changes []*Change) *Item {
	lists := b.Lists
	if len(changes) == 0 {
		return nil
	}
	shown := func(key string) string {
		if l, ok := byKey(lists, key); ok {
			return l.Name
		}
		return key
	}
	it := &Item{ID: id, State: StateOpen, Tags: []string{}, Comments: []Comment{}, History: []Event{}, changes: len(changes)}
	it.CreatedAt = changes[0].At
	it.CreatedBy, it.CreatedByID = b.writer(changes[0])
	it.CreatedTheirs = changes[0].Theirs
	var titles, descriptions versions
	lost := goneForGood(changes)
	for i, c := range changes {
		it.seq = max(it.seq, c.Seq)
		by, byID := b.writer(c)
		b.nameWaits(c)
		var right []string
		if c.Set != nil && c.Theirs != nil {
			right = b.putRight(it, c.Set.Elsewhere)
		}
		what := it.apply(c.Set, shown, b.assignee(c), c.Theirs)
		own := len(right)
		if len(right) > 0 {
			if i := slices.Index(what, "assigned to "+it.Assignee); i >= 0 {
				own++
				what[i] = strings.ReplaceAll(what[i], ";", ",")
				if to := b.Person(it.AssigneeID); to != nil && to.NotHere {
					// Whoever has the name of somebody here has the tool's
					// behind it, and it is not said twice.
					on := ToolName(c.Set.Elsewhere.Tool)
					what[i] = strings.TrimSuffix(what[i], " ("+on+")") + " on " + on
				}
			}
			what = append(right, what...)
		}
		if c.Set != nil {
			write := func(vs versions, text *string, named *[]string, word string) versions {
				if text == nil {
					return vs
				}
				now := vs.write(TextVersion{Version: c.version(), At: c.At, By: by, ByID: byID, Session: c.Session, Text: *text, Theirs: c.Theirs}, named)
				if named != nil && len(vs) > 1 && len(now) == 1 {
					what = append(what, word+" settled")
				}
				return now
			}
			over := cmp.Or(c.Set.Over, &Over{})
			titles = write(titles, c.Set.Title, over.Title, "title")
			descriptions = write(descriptions, c.Set.Description, over.Description, "description")
		}
		if c.Set != nil && c.Set.State != nil {
			it.Decided = c.Decided
		}
		if c.Set != nil && c.Set.WaitsOn != nil && c.Set.Over != nil {
			it.settledNext = append(it.settledNext, c.Set.Over.Next...)
		}
		it.written = append(it.written, newWritten(c))
		it.follow(c, Said{At: c.At, By: by, ByID: byID, Session: c.Session, Theirs: c.Theirs})
		if i == 0 {
			// The first change is the item's creation, whatever it set.
			what = []string{"created"}
			if it.List != "" {
				what = []string{"created in " + shown(it.List)}
			}
			if it.Kind == KindRoadmap {
				what[0] += " as a roadmap item"
			}
			if !it.Unassigned() {
				what = append(what, "assigned to "+it.Assignee)
			}
		}
		filed, files := it.keepFiles(c, by, byID, lost)
		what = append(what, filed...)
		if said, done := it.theirs(c); done {
			if said != "" {
				what = append(what, said)
			}
		} else if c.Comment != "" {
			it.Comments = append(it.Comments, b.comment(c, by, byID))
			what = append(what, "commented")
		}
		if d, said := b.decision(c, ItemsDir+"/"+id); d != nil {
			it.Comments = append(it.Comments, Comment{At: c.At, By: by, ByID: byID, Session: c.Session, Decision: d})
			what = append(what, said)
		}
		// Which card in another tool it is and how that stands is no
		// change of the item where there is nothing to say of it. Nor is
		// that somebody there is somebody else than they were taken for,
		// where the change says nothing else.
		isNews := len(right) == 0 || len(what) > own || !c.Theirs.Old
		if (len(what) > 0 && isNews || c.Theirs == nil) && c.At.After(it.UpdatedAt) {
			it.UpdatedAt = c.At
		}
		if len(what) > 0 {
			it.History = append(it.History, Event{At: c.At, By: by, ByID: byID, Session: c.Session, What: strings.Join(what, "; "), Decided: c.Decided, Theirs: c.Theirs, Files: files})
		}
	}
	if it.Number == 0 || it.Title == "" || it.List == "" && !it.IsRoadmap() {
		return nil
	}
	it.titles, it.descriptions = titles, descriptions
	it.TitleVersion, it.TitleBeside = titles.shown()
	it.DescriptionVersion, it.DescriptionBeside = descriptions.shown()
	if l, ok := byKey(lists, it.List); ok {
		it.ListName = l.Name
	}
	// A number the item carries now, or carried twice, is told once.
	former := it.Former[:0]
	for _, n := range it.Former {
		if n != it.Number && !slices.Contains(former, n) {
			former = append(former, n)
		}
	}
	it.Former = former
	if len(former) == 0 {
		it.Former = nil
	}
	readDecisions(Decisions(it.Comments))
	readNotes(it.Comments)
	it.tellFiles()
	return it
}

// version is the name a text that the change wrote goes by.
func (c *Change) version() string {
	name := strings.TrimSuffix(c.name, ".json")
	return name[max(0, len(name)-8):]
}

// writer is who a change is by: the name to show, and the person's id.
func (b *Board) writer(c *Change) (name, id string) {
	// Whoever wrote it in another tool is nobody here by their name.
	if b.people == nil || c.Theirs != nil {
		return c.By, c.ByID
	}
	return b.people.writer(c.By, c.ByID, c.WaitingID, c.At)
}

// An assignee is what an item says of whom it is assigned to.
type assignee struct {
	name, id string
	mayBe    []string
}

// assignee is whom a change assigns its work item to; nil when it assigns
// it to nobody else.
func (b *Board) assignee(c *Change) *assignee {
	if c.Set == nil || c.Set.Assignee == nil {
		return nil
	}
	a := &assignee{name: *c.Set.Assignee}
	if c.Set.AssigneeID != nil {
		a.id = *c.Set.AssigneeID
	}
	if b.people != nil {
		a.name, a.id, a.mayBe = b.people.who(a.name, a.id, c.At)
	}
	return a
}

// nameWaits gives the members a change says its item waits on the names and
// the ids they have now.
func (b *Board) nameWaits(c *Change) {
	if b.people == nil || c.Set == nil || c.Set.WaitsOn == nil {
		return
	}
	b.nameEach(*c.Set.WaitsOn, c.At)
}

// nameEach gives the members of some waits the names and the ids they have
// now, as said at that moment.
func (b *Board) nameEach(waits []Wait, at time.Time) {
	if b.people == nil {
		return
	}
	for i := range waits {
		if w := &waits[i]; w.Member != "" {
			w.Member, w.MemberID, _ = b.people.who(w.Member, w.MemberID, at)
		}
	}
}

// apply sets on the item the fields s sets, and says what changed, each
// in a few fixed words; a field set to the value it has says nothing.
// shown is a list's name, or its key when the board has no such list, and
// to is whom s assigns the item to. theirs is there when the change came
// from another tool.
func (it *Item) apply(s *Fields, shown func(key string) string, to *assignee, theirs *Theirs) []string {
	if s == nil {
		return nil
	}
	var what []string
	if s.Number != nil && *s.Number != it.Number {
		switch was := it.Number; {
		case was == 0:
		case theirs != nil && was%roundNumbers == 0:
			it.lifted = max(it.lifted, was)
		case theirs != nil && *s.Number%roundNumbers == 0:
			it.Former = append(it.Former, was)
		default:
			what = append(what, "renumbered from "+strconv.Itoa(was)+" to "+strconv.Itoa(*s.Number))
			it.Former = append(it.Former, was)
		}
		it.Number = *s.Number
	}
	if s.Title != nil && *s.Title != it.Title {
		if it.Title != "" {
			what = append(what, "retitled")
		}
		it.Title = *s.Title
	}
	if s.Description != nil && *s.Description != it.Description {
		what = append(what, "description changed")
		it.Description = *s.Description
	}
	moved := s.List != nil && *s.List != it.List
	if moved {
		what = append(what, "moved to "+shown(*s.List))
		it.List = *s.List
	}
	if s.Place != nil {
		place := *s.Place
		if place.At == "" {
			place = Place{}
		}
		if place != it.Place && !moved {
			if place.At == "" {
				what = append(what, "put back by its number in "+shown(s.Place.List))
			} else {
				what = append(what, "placed in "+shown(place.List))
			}
		}
		it.Place = place
	}
	if to != nil {
		// Two ids tell two people of one name apart; a label alone is told
		// by what it shows.
		another := to.name != it.Assignee
		if to.id != "" && it.AssigneeID != "" {
			another = to.id != it.AssigneeID
		}
		it.Assignee, it.AssigneeID, it.AssigneeMayBe = to.name, to.id, to.mayBe
		if another && it.Unassigned() {
			what = append(what, "unassigned")
		} else if another {
			what = append(what, "assigned to "+to.name)
		}
	}
	if s.Tags != nil && !slices.Equal(*s.Tags, it.Tags) {
		if len(*s.Tags) == 0 {
			what = append(what, "tags removed")
		} else {
			what = append(what, "tagged "+strings.Join(*s.Tags, ", "))
		}
		it.Tags = *s.Tags
	}
	what = append(what, s.applyUrgent(it)...)
	what = append(what, s.applyGoesTo(it)...)
	if state := s.stateOf(it.State); state != it.State {
		what = append(what, stateWords(it.State, state))
		it.State = state
	}
	if s.WaitsOn != nil && !slices.Equal(*s.WaitsOn, it.WaitsOn) {
		if len(*s.WaitsOn) == 0 {
			what, *s.WaitsOn = append(what, "said that it waits on nothing now"), nil
		} else {
			what = append(what, "said what it waits on")
		}
		it.WaitsOn = *s.WaitsOn
	}
	if s.Kind != nil && *s.Kind != it.Kind {
		if *s.Kind == KindRoadmap {
			what = append(what, "made a roadmap item")
		} else {
			what = append(what, "made a work item")
		}
		it.Kind = *s.Kind
	}
	if s.Roadmap != nil && *s.Roadmap != it.Roadmap {
		if *s.Roadmap == "" {
			what = append(what, "taken off its roadmap item")
		} else {
			what = append(what, "put under a roadmap item")
		}
		it.Roadmap = *s.Roadmap
	}
	if s.Project != nil && *s.Project != it.Project {
		if *s.Project == "" {
			what = append(what, "taken out of its project")
		} else {
			what = append(what, "put in a project")
		}
		it.Project = *s.Project
	}
	if s.State != nil && s.List == nil && it.IsRoadmap() && it.List != "" {
		// The list of a roadmap item from before counts until somebody says
		// how the item stands (roadmap.go).
		if len(what) == 0 {
			what = append(what, "taken off the lists")
		}
		it.List, it.Place = "", Place{}
	}
	what = append(what, s.Serves.apply(&it.Serves, maxLinksRead, "said what it serves", "said that it serves nothing now")...)
	what = append(what, s.Breaks.apply(&it.Breaks, maxLinksRead, "said what it breaks", "said that it breaks nothing now")...)
	what = append(what, s.Releases.apply(&it.Releases, maxReleasesRead, "said which release it is for", "said that it is for no release now")...)
	why := ""
	if theirs != nil {
		why = theirs.Why
	}
	return append(what, it.fromElsewhere(s.Elsewhere, s.State != nil, why)...)
}

// ListShown is the list a reader is shown the item in: the list's name,
// or its key for a list the board no longer has.
func (it *Item) ListShown() string {
	if it.ListName != "" {
		return it.ListName
	}
	return it.List
}

// ByID is the work item with that id, or nil.
func (b *Board) ByID(id string) *Item {
	if i, ok := b.at[id]; ok && i < len(b.Items) && b.Items[i].ID == id {
		return b.Items[i]
	}
	for _, it := range b.Items {
		if it.ID == id {
			return it
		}
	}
	return nil
}

// ByNumber is every work item that carries the number: one, or several
// between two machines taking it at the same moment and Store.Repair.
func (b *Board) ByNumber(number int) []*Item {
	var out []*Item
	for _, it := range b.Items {
		if it.Number == number {
			out = append(out, it)
		}
	}
	return out
}

// Formerly is every work item that carried the number once and carries
// another now, by the number it has: what Store.Repair leaves behind a
// number two machines took at the same moment. The folder holds it, so
// every machine reads the same, whichever of them repaired.
func (b *Board) Formerly(number int) []*Item {
	var out []*Item
	for _, it := range b.Items {
		if slices.Contains(it.Former, number) {
			out = append(out, it)
		}
	}
	return out
}

// NumberedThere is every work item whose card in another tool carries the
// number while the work item has another here (work item 779).
func (b *Board) NumberedThere(number int) []*Item {
	var out []*Item
	for _, it := range b.Items {
		if it.Elsewhere != nil && it.Elsewhere.Number == number && it.Number != number {
			out = append(out, it)
		}
	}
	return out
}

// roundNumbers is where the numbers of work that is made here can begin on
// a board that a board of another tool is on (work item 779, ADR 0130). The
// server gives one of its cards such a number for a moment, and its own
// again: from then on every reader's NextNumber, the oldest's too, is above
// it, far from the numbers that cards still get there. It was nobody's
// number, so nothing tells of it.
const roundNumbers = 10_000

// NextNumber is the number a new work item takes: the highest on the
// board, closed items included, plus one. The highest a work item ever
// had counts too, so a number that was one work item's is never a new
// one's (Formerly would name the old one under it for good).
func (b *Board) NextNumber() int {
	highest := 0
	for _, it := range b.Items {
		highest = max(highest, it.Number, it.lifted)
		for _, n := range it.Former {
			highest = max(highest, n)
		}
	}
	return highest + 1
}

// Clashes is the work items that carry a number an older work item
// carries too — every item of a number but the one created first — in
// the order Store.Repair renumbers them: by number, then by creation.
// Items is already in that order.
func (b *Board) Clashes() []*Item {
	var out []*Item
	for i, it := range b.Items {
		if i > 0 && b.Items[i-1].Number == it.Number {
			out = append(out, it)
		}
	}
	return out
}

// SameMember reports whether two roster labels name one member: equal
// without case, and not empty.
func SameMember(a, b string) bool {
	return a != "" && strings.EqualFold(a, b)
}
