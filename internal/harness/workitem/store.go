// store.go is the board's writer: every act — adding a work item,
// changing one, commenting, naming the lists, renumbering — is one new
// change file, and nothing is ever rewritten or removed.

package workitem

import (
	"crypto/rand"
	"encoding/hex"
	"encoding/json/v2"
	"errors"
	"fmt"
	"io"
	"io/fs"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"time"
	"unicode/utf8"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/harness/doing"
)

// An Author is who a change is by: the member's label as the roster
// shows it and the session's name. Either may be empty; the writer's own
// words to every reader.
type Author struct {
	Member  string
	Session string
	// ID is the id of the member's person, "" while it has none.
	ID string
	// WaitingID is what a change carries in its place while the member waits
	// for the owner's word.
	WaitingID string
}

// A Store writes changes into one board folder. Now and Rand are the
// clock and the randomness of a file's name; nil is the real thing.
type Store struct {
	Folder string
	Now    func() time.Time
	Rand   io.Reader
	// Wrote, when set, is told each change file written: its path in the
	// folder, with "/" between its parts, which is the change's name on the
	// team's server too (work item 584).
	Wrote func(rel string)
	// Decided, when set, is the decision that what this store writes follows
	// from (decisions.go).
	Decided *DecisionRef
}

// ErrFull is a board at a cap: a work item, or the lists, with MaxChanges
// changes or at MaxSeq, a board with MaxItems work items, or one whose
// highest number is MaxNumber. The writer refuses there, because a reader
// would not read what it wrote.
var ErrFull = errors.New("workitem: the board is at a cap; no further change can follow")

// errNotADirectory is a directory of the board that is something else:
// a symlink a teammate's machine put where `items`, `lists` or a work
// item's directory belongs. Nothing is written through it.
var errNotADirectory = errors.New("workitem: a directory of the board is not a directory")

// Add writes a new work item's first change: a fresh id, the board's
// next number, sequence one, and the fields set gives it — a title and a
// list at least, which the caller checked. It returns the id.
func (s Store) Add(b *Board, set Fields, who Author) (string, error) {
	return s.AddNumbered(b, b.NextNumber(), set, who)
}

// ErrNumberTaken is AddNumbered asked for a number a work item of the
// board already has, or one no work item can have.
var ErrNumberTaken = errors.New("workitem: that number is taken, or is not one a work item can have")

// AddNumbered is Add under a number the caller chose: a work item that is
// carried over from elsewhere keeps the number it had there (work item
// 272). The number must be one no work item of b has, from 1 to
// MaxNumber; nothing is written otherwise.
func (s Store) AddNumbered(b *Board, number int, set Fields, who Author) (string, error) {
	if len(b.Items) >= MaxItems || number > MaxNumber && number == b.NextNumber() {
		return "", ErrFull
	}
	if number < 1 || number > MaxNumber || len(b.ByNumber(number)) > 0 {
		return "", ErrNumberTaken
	}
	id, err := s.newID()
	if err != nil {
		return "", err
	}
	set.Number = &number
	c := &Change{Item: id, Seq: 1, By: who.Member, ByID: who.ID, WaitingID: who.WaitingID, Session: who.Session, Set: &set}
	return id, s.write(c, ItemsDir, id)
}

// newID makes the id of a new directory.
func (s Store) newID() (string, error) {
	var raw [8]byte
	if _, err := io.ReadFull(s.random(), raw[:]); err != nil {
		return "", err
	}
	return hex.EncodeToString(raw[:]), nil
}

// Change writes one change of an existing work item, after every change
// of it this machine holds: the fields set gives it, the comment, or
// both.
func (s Store) Change(it *Item, set *Fields, comment string, who Author) error {
	return s.ChangeNote(it, set, Note{Text: comment}, who)
}

// A Note is a comment with whom it is for, and the notes for its member that
// it answers.
type Note struct {
	Text    string
	For     Member
	Answers []Comment
}

// ChangeNote is Change with a comment that is for somebody, or an answer.
func (s Store) ChangeNote(it *Item, set *Fields, note Note, who Author) error {
	if it.seq >= MaxSeq || it.changes >= MaxChanges {
		return ErrFull
	}
	if set != nil && set.Over == nil {
		set.Over = it.over(set, false)
	}
	var answers []string
	for i := range note.Answers {
		answers = append(answers, note.Answers[i].Version)
	}
	c := &Change{
		Item: it.ID, Seq: it.seq + 1, By: who.Member, ByID: who.ID, WaitingID: who.WaitingID, Session: who.Session, Set: set,
		Comment: note.Text, For: note.For.Label, ForID: note.For.ID, Answers: named(answers, maxNotesAnswered),
	}
	return s.write(c, ItemsDir, it.ID)
}

// Place puts the work item at spot in the list with that key, which is
// another than its own when it moves there: one change with the list, the
// place or both. It reports whether there was anything to write.
func (s Store) Place(b *Board, it *Item, list string, spot Spot, who Author) (bool, error) {
	place, err := b.Placed(it, list, spot)
	if err != nil {
		return false, err
	}
	set := Fields{Place: place}
	if list != it.List {
		set.List = &list
	}
	if set == (Fields{}) {
		return false, nil
	}
	return true, s.Change(it, &set, "", who)
}

// SetLists writes the board's lists, in order: the whole list, which
// replaces the one before (Board.Named makes one from the lists there
// are). It says which lists the board has; a list the board knew keeps
// the name it has, whatever this change calls it. A work item in a list
// the new ones leave out stays where it is, and shows under that list's
// key.
func (s Store) SetLists(b *Board, lists []List, who Author) error {
	if b.listsSeq >= MaxSeq || b.listsChanges >= MaxChanges {
		return ErrFull
	}
	named := make([]ListName, 0, len(lists))
	for _, l := range lists {
		named = append(named, ListName{Key: l.Key, Name: l.Name})
	}
	c := &Change{Seq: b.listsSeq + 1, By: who.Member, ByID: who.ID, WaitingID: who.WaitingID, Session: who.Session, Lists: named}
	return s.write(c, ListsDir)
}

// RenameList writes a list's new name: the one list whose key renamed
// carries, and nothing else of the board's lists (Board.Renamed makes it).
// It is a change of its own, so it stands whatever another machine did to
// the lists at the same moment.
func (s Store) RenameList(b *Board, renamed List, who Author) error {
	if b.listsSeq >= MaxSeq || b.listsChanges >= MaxChanges {
		return ErrFull
	}
	c := &Change{Seq: b.listsSeq + 1, By: who.Member, ByID: who.ID, WaitingID: who.WaitingID, Session: who.Session, Rename: &ListName{Key: renamed.Key, Name: renamed.Name}}
	return s.write(c, ListsDir)
}

// HideList writes whether the list with that key is left out of the
// default listing (work item 269): the one list, and nothing else of the
// board's lists. Like a rename it is a change of its own, so it stands
// whatever another machine did to the lists at the same moment; the work
// items in the list are not touched.
func (s Store) HideList(b *Board, key string, hidden bool, who Author) error {
	if b.listsSeq >= MaxSeq || b.listsChanges >= MaxChanges {
		return ErrFull
	}
	c := &Change{Seq: b.listsSeq + 1, By: who.Member, ByID: who.ID, WaitingID: who.WaitingID, Session: who.Session, Hide: &Hide{Key: key, Hidden: hidden}}
	return s.write(c, ListsDir)
}

// Begin writes a change with nothing in it. A board that has nothing on it
// has no file, and a team's server knows of a board by its files (work item
// 722). It says nothing whatever stands before or after it: files of the
// same board may come from another machine later.
func (s Store) Begin(who Author) error {
	return s.write(&Change{Seq: 1, By: who.Member, ByID: who.ID, WaitingID: who.WaitingID, Session: who.Session}, ListsDir)
}

// SetOrder writes the order of the roadmap items: every id of ids, in
// that order, which replaces the order before (Board.RoadmapItems says
// what a reader makes of it). The caller checked that each is an open
// roadmap item of b and that none is there twice.
func (s Store) SetOrder(b *Board, ids []string, who Author) error {
	if b.orderSeq >= MaxSeq || b.orderChanges >= MaxChanges {
		return ErrFull
	}
	c := &Change{Seq: b.orderSeq + 1, By: who.Member, ByID: who.ID, WaitingID: who.WaitingID, Session: who.Session, Order: ids}
	return s.write(c, RoadmapDir)
}

// A Renumbered is one work item Repair gave another number: the item as
// it was, the number it has now, and the title of the item that kept the
// number both had taken.
type Renumbered struct {
	ID    string `json:"id"`
	Title string `json:"title"`
	From  int    `json:"from"`
	To    int    `json:"to"`
	Kept  string `json:"kept"`
}

// Repair gives every work item of b.Clashes the next free number, one
// change each, and reports them. Two machines that repair the same board
// write the same numbers; two that hold different boards may not, and the
// later change wins until the next repair finds what is left. The first
// failure stops it and is returned with what was done.
func (s Store) Repair(b *Board, who Author) ([]Renumbered, error) {
	next := b.NextNumber()
	var done []Renumbered
	for _, it := range b.Clashes() {
		if next > MaxNumber {
			return done, ErrFull
		}
		number := next
		if err := s.Change(it, &Fields{Number: &number}, "", who); err != nil {
			return done, err
		}
		kept := ""
		if first := b.ByNumber(it.Number); len(first) > 0 {
			kept = first[0].Title
		}
		done = append(done, Renumbered{ID: it.ID, Title: it.Title, From: it.Number, To: number, Kept: kept})
		next++
	}
	return done, nil
}

// write stamps a change and writes it once into the directory parts
// name under the folder, under a name no other writer picks: the
// sequence, this machine's clock in milliseconds and eight random hex
// digits. The directories are Brigade's own, 0700 like the state
// directory they are under, and each one that is already there must be a
// real directory: a symlink where one belongs is a teammate's, and
// nothing is written through it. The file is written whole and renamed
// into place, so a reader — the sync engine included — never sees half
// of one.
func (s Store) write(c *Change, parts ...string) error {
	c.Decided = s.Decided
	if !filepath.IsAbs(s.Folder) {
		return errors.New("workitem: the board folder must be an absolute path")
	}
	dir := s.Folder
	for _, part := range parts {
		dir = filepath.Join(dir, part)
		fi, err := os.Lstat(dir)
		if err == nil && !fi.IsDir() {
			return errNotADirectory
		}
		if err != nil && !errors.Is(err, fs.ErrNotExist) {
			return err
		}
	}
	c.Version, c.At = Version, s.now().UTC()
	data, err := json.Marshal(c, json.Deterministic(true))
	if err != nil {
		return err
	}
	data = append(data, '\n')
	if len(data) > MaxChangeBytes {
		return errors.New("workitem: the change is larger than a change can be")
	}
	var raw [4]byte
	if _, err := io.ReadFull(s.random(), raw[:]); err != nil {
		return err
	}
	name := fmt.Sprintf("%09d-%013d-%s.json", c.Seq, c.At.UnixMilli(), hex.EncodeToString(raw[:]))
	if err := os.MkdirAll(dir, 0o700); err != nil {
		return err
	}
	if err := adapterkit.WriteAtomic(filepath.Join(dir, name), data); err != nil {
		return err
	}
	c.name = name
	if s.Wrote != nil {
		s.Wrote(strings.Join(append(slices.Clone(parts), name), "/"))
	}
	return nil
}

func (s Store) now() time.Time {
	if s.Now != nil {
		return s.Now()
	}
	return time.Now()
}

func (s Store) random() io.Reader {
	if s.Rand != nil {
		return s.Rand
	}
	return rand.Reader
}

// CleanLine turns what a caller typed for a one-line field — a title, a
// list's name, a tag — into the text a change may carry, or answers
// the reason it is refused for, in package doing's words: not valid
// UTF-8, empty once sanitised and folded onto one line, longer than
// maxChars code points, or carrying a credential (doing.CarriesCredential,
// with secrets). Nothing is cut: a text past its cap is refused. Unlike a
// doing line, a work item may name a path.
func CleanLine(raw string, maxChars int, secrets ...string) (text, reason string) {
	if !utf8.ValidString(raw) {
		return "", doing.ReasonNotUTF8
	}
	return checked(Line(raw), maxChars, secrets)
}

// CleanBlock is CleanLine for a text that keeps its line breaks: a
// description, a comment.
func CleanBlock(raw string, maxChars int, secrets ...string) (text, reason string) {
	if !utf8.ValidString(raw) {
		return "", doing.ReasonNotUTF8
	}
	return checked(Block(raw), maxChars, secrets)
}

// checked applies the rules after the sanitising: not empty, within the
// cap, no credential.
func checked(text string, maxChars int, secrets []string) (string, string) {
	switch {
	case text == "":
		return "", doing.ReasonEmpty
	case utf8.RuneCountInString(text) > maxChars:
		return "", doing.ReasonTooLong
	case doing.CarriesCredential(text, secrets...):
		return "", doing.ReasonSecretShaped
	}
	return text, ""
}
