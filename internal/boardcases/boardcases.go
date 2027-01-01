// Package boardcases holds the two copies of the Brigade Board's rules
// together (work item 582, ADR 0055): package workitem, which every
// member's machine runs, and server/crates/brigade-board, the same rules
// in Rust for a server that keeps a team's board.
//
// A case is a board's files, acts upon that board, and what package
// workitem makes of both: the board, and for each act the file it writes,
// to the byte, or its refusal. The committed cases are in
// internal/harness/workitem/testdata/boards, one rule each. This package's
// test makes every answer again and fails when a committed one differs, so
// a changed rule lands with its cases written again (`make board-cases`);
// the crate's test reads the same files and fails while the Rust rules give
// another answer. `make server-test` holds the crate to random cases too
// (random.go).
package boardcases

import (
	"encoding/base64"
	"encoding/hex"
	"encoding/json/jsontext"
	"encoding/json/v2"
	"errors"
	"fmt"
	"io/fs"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"time"

	"github.com/appshapes/brigade/internal/harness/workitem"
)

// Dir is where the committed cases are, below the repository's root.
const Dir = "internal/harness/workitem/testdata/boards"

// A Case is one board, what is done to it, and what Go makes of both.
type Case struct {
	// Rule says in one sentence what the case holds.
	Rule string `json:"rule"`
	// Files are the board's, and Acts what is done, each on the board as
	// the files make it.
	Files []File `json:"files,omitzero"`
	Acts  []Act  `json:"acts,omitzero"`
	// Counts asks for the board's counts alone: a board at a cap is too
	// long to write down.
	Counts bool `json:"counts,omitzero"`
	// Before is how many of the files were there before the rest came: the
	// board's Asked is what those leave to say.
	Before int `json:"before,omitzero"`
	// Board is the answer, which `make board-cases` writes, as it writes
	// each act's Gives.
	Board Board `json:"board"`
}

// A File is one file of a board, or many that differ in a number.
type File struct {
	Path string `json:"path"`
	// Text is the content; Base64 is it for one that is not UTF-8.
	Text   string `json:"text,omitzero"`
	Base64 string `json:"base64,omitzero"`
	// Fill stands in Text wherever `<fill>` does.
	Fill *Fill `json:"fill,omitzero"`
	// Copies makes that many files: `<n>` in Path and Text is the copy's
	// number from 1, `<n9>` the same in nine digits, and `<n16>` in sixteen
	// hexadecimal ones.
	Copies int `json:"copies,omitzero"`
}

// A Fill is a text said many times over.
type Fill struct {
	With  string `json:"with"`
	Times int    `json:"times"`
}

func (f *Fill) in(text string) string {
	if f == nil {
		return text
	}
	return strings.ReplaceAll(text, "<fill>", strings.Repeat(f.With, f.Times))
}

// An Act is one thing done to a board. Do says which, and which of the
// other members it reads.
type Act struct {
	Do string `json:"do"`
	// By, ByID, Session, At and Random are the writer's label, its
	// person's id, its session's name, its clock and its randomness in hexadecimal, read round and
	// round.
	By      string    `json:"by,omitzero"`
	ByID    string    `json:"by_id,omitzero"`
	Session string    `json:"session,omitzero"`
	At      time.Time `json:"at,omitzero"`
	Random  string    `json:"random,omitzero"`

	Number int `json:"number,omitzero"`
	// Item is what the act changes: a work item, a project, a requirement or a
	// release, by its id. A project's fields are in SetProject, a requirement's
	// in SetRequirement and a release's in SetRelease.
	Item           string                      `json:"item,omitzero"`
	Set            *workitem.Fields            `json:"set,omitzero"`
	SetProject     *workitem.ProjectFields     `json:"set_project,omitzero"`
	SetRequirement *workitem.RequirementFields `json:"set_requirement,omitzero"`
	SetMark        *workitem.MarkFields        `json:"set_mark,omitzero"`
	SetDecision    *workitem.DecisionFields    `json:"set_decision,omitzero"`
	SetRelease     *workitem.ReleaseFields     `json:"set_release,omitzero"`
	Comment        string                      `json:"comment,omitzero"`
	List           string                      `json:"list,omitzero"`
	Hidden         bool                        `json:"hidden,omitzero"`
	// Spot is where a place act puts Item in List, a list's key.
	Spot workitem.Spot `json:"spot,omitzero"`
	// Names are the lists' names, or the ids of an order.
	Names []string `json:"names,omitzero"`
	// Drop is the keys of the lists that set-lists may leave out though they
	// hold open work items.
	Drop []string `json:"drop,omitzero"`
	// Name is a list's new name, and Text a text to clean, of at most Most
	// code points. Fill stands in Text and in Comment.
	Name string `json:"name,omitzero"`
	Text string `json:"text,omitzero"`
	Fill *Fill  `json:"fill,omitzero"`
	Most int    `json:"most,omitzero"`

	Gives Gives `json:"gives"`
}

// Gives is what an act gives: the files it writes, the text it cleans, or
// why it is refused; a repair that stops half way gives files and a refusal.
// In a file the act's Fill is `<fill>` again.
type Gives struct {
	Files   []File `json:"files,omitzero"`
	Text    string `json:"text,omitzero"`
	Refused string `json:"refused,omitzero"`
	// Crowded is the work item that makes room when it is put elsewhere and
	// back, where a place is refused because there is none.
	Crowded string `json:"crowded,omitzero"`
}

// Board is a board as package workitem reads it.
type Board struct {
	Lists []workitem.List `json:"lists,omitzero"`
	Items []Item          `json:"items,omitzero"`
	// Held is how many work items there are, for a case that asks for
	// counts, and HeldRequirements how many requirements.
	Held             int `json:"held,omitzero"`
	HeldRequirements int `json:"held_requirements,omitzero"`

	Skipped int `json:"skipped"`
	// Order is the ids the latest order names, Roadmap the open roadmap
	// items and Clashes the items a repair gives another number, by id.
	Order      []string `json:"order,omitzero"`
	Roadmap    []string `json:"roadmap,omitzero"`
	Clashes    []string `json:"clashes,omitzero"`
	NextNumber int      `json:"next_number"`
	// FinishedList is the key of the list for finished work.
	FinishedList string `json:"finished_list,omitzero"`
	// People are those who are nobody else by now.
	People []workitem.Person `json:"people,omitzero"`
	// Projects and Requirements are all of them, each in the board's order,
	// NextLabels the label each project's next requirement gets, and
	// LabelClashes the requirements a repair gives another, by id.
	Projects     []*workitem.Project     `json:"projects,omitzero"`
	Requirements []*workitem.Requirement `json:"requirements,omitzero"`
	NextLabels   map[string]string       `json:"next_labels,omitzero"`
	LabelClashes []string                `json:"label_clashes,omitzero"`
	// Releases are all of them, by project, line and when they came out.
	Releases []Release `json:"releases,omitzero"`
	// Changed is what changed for each project since it was made.
	Changed map[string][]workitem.Happened `json:"changed,omitempty"`
	// Finished is what work of each project was finished, dropped or put off.
	Finished map[string][]workitem.Finished `json:"finished,omitempty"`
	// Readings is how each requirement reads of which anybody said
	// something.
	Readings []workitem.Reading  `json:"readings,omitzero"`
	Asked    []workitem.Question `json:"asked,omitzero"`
}

// An Item is a work item, how it stands, whether its list is for work in
// progress, what it waits on now with the entries that ask a person among
// them by their place, and the id of the roadmap item it is under when the
// board has that.
type Item struct {
	workitem.Item `json:",inline"`

	Stands     string          `json:"stands"`
	InProgress bool            `json:"in_progress,omitzero"`
	Waits      []workitem.Wait `json:"waits,omitzero"`
	Asks       []int           `json:"asks,omitzero"`
	Under      string          `json:"under,omitzero"`
	// Part is where a roadmap item is on the roadmap.
	Part string `json:"part,omitzero"`
	// InProject is the id of the project it is in, its own or its roadmap
	// item's, when the board has that.
	InProject string `json:"in_project,omitzero"`
	// LinksTo is the ids of the work items that links on its card lead to, by
	// the link.
	LinksTo map[string]string `json:"links_to,omitempty"`
	// Standing is what orders the item within its list, on a board where
	// any item was placed by hand.
	Standing string `json:"standing,omitzero"`
	// InReleases is how it is in each release it names, by the release's id, and
	// Shipped that it is out in all of them. DoneBy is the change after which it
	// stands as done, on a board with a release.
	InReleases map[string]string `json:"in_releases,omitempty"`
	CarriedBy  []string          `json:"carried_by,omitempty"`
	// WithRoadmap is the releases it is in because its roadmap item is.
	WithRoadmap []string `json:"with_roadmap,omitempty"`
	Shipped     bool     `json:"shipped,omitzero"`
	DoneBy      string   `json:"done_by,omitzero"`
}

// A Release is a release, with the items that plan it, those it carried and
// those it came out without, by their ids.
type Release struct {
	workitem.Release `json:",inline"`

	Planning []string `json:"planning,omitempty"`
	Carried  []string `json:"carried,omitempty"`
	Without  []string `json:"without,omitempty"`
	// With is the work that is in it because its roadmap item is, and Goals the
	// roadmap items it is shown by, in their order, each with how much more of
	// its work is still to go out.
	With  []string `json:"with,omitempty"`
	Goals []Goal   `json:"goals,omitempty"`
}

// A Goal is a roadmap item as a release has it.
type Goal struct {
	Item string `json:"item"`
	More int    `json:"more,omitzero"`
	// Unsaid is how much of its work nobody has said of whether it was in it.
	Unsaid int `json:"unsaid,omitzero"`
}

// each hands put every file f stands for.
func (f *File) each(put func(path string, content []byte) error) error {
	for n := 1; n <= max(f.Copies, 1); n++ {
		numbered := strings.NewReplacer("<n>", strconv.Itoa(n), "<n9>", fmt.Sprintf("%09d", n), "<n16>", fmt.Sprintf("%016x", n))
		content := []byte(numbered.Replace(f.Fill.in(f.Text)))
		if f.Base64 != "" {
			raw, err := base64.StdEncoding.DecodeString(f.Base64)
			if err != nil {
				return err
			}
			content = raw
		}
		if err := put(numbered.Replace(f.Path), content); err != nil {
			return err
		}
	}
	return nil
}

// Answer makes the case's board and every act's outcome with package
// workitem, in dir, which is empty.
func (c *Case) Answer(dir string) error {
	b, err := c.read(dir)
	if err != nil {
		return err
	}
	return c.act(b, dir)
}

// inFolder is the most files a case writes. A board at most of the caps has
// thousands, which a busy machine takes minutes to write and to delete, and
// they say nothing about a folder that the ones of another case do not (work
// item 607). The people at their cap are a thousand, and stay in a folder.
const inFolder = 1500

// read makes the case's board and what package workitem reads in it: in a
// folder, or in memory when it is of more files than inFolder.
func (c *Case) read(dir string) (*workitem.Board, error) {
	var b *workitem.Board
	var before workitem.Questions
	var err error
	if c.files() > inFolder {
		b, before, err = c.readMemory()
	} else {
		b, before, err = c.readFolder(filepath.Join(dir, "board"))
	}
	if err != nil {
		return nil, err
	}
	c.Board = c.boardOf(b, before)
	return b, nil
}

// boardOf is the answer, with what the changes from Before on left to say.
func (c *Case) boardOf(b *workitem.Board, before workitem.Questions) Board {
	out := boardOf(b, c.Counts)
	out.Asked = b.ToSay(before)
	for i := range out.Asked {
		out.Asked[i].New = utcCauses(out.Asked[i].New)
	}
	return out
}

func (c *Case) files() int {
	n := 0
	for i := range c.Files {
		n += max(c.Files[i].Copies, 1)
	}
	return n
}

func (c *Case) readMemory() (*workitem.Board, workitem.Questions, error) {
	m := memory{}
	var before workitem.Questions
	for i := range c.Files {
		if i > 0 && i == c.Before {
			b, err := workitem.ReadFS(m)
			if err != nil {
				return nil, before, err
			}
			before = b.Questions()
		}
		if err := c.Files[i].each(m.put); err != nil {
			return nil, before, err
		}
	}
	b, err := workitem.ReadFS(m)
	return b, before, err
}

func (c *Case) readFolder(folder string) (*workitem.Board, workitem.Questions, error) {
	made := map[string]bool{}
	var before workitem.Questions
	for i := range c.Files {
		if i > 0 && i == c.Before {
			b, err := workitem.Read(folder)
			if err != nil {
				return nil, before, err
			}
			before = b.Questions()
		}
		err := c.Files[i].each(func(path string, content []byte) error {
			full := filepath.Join(folder, filepath.FromSlash(path))
			if parent := filepath.Dir(full); !made[parent] {
				if err := os.MkdirAll(parent, 0o700); err != nil {
					return err
				}
				made[parent] = true
			}
			return os.WriteFile(full, content, 0o600)
		})
		if err != nil {
			return nil, before, err
		}
	}
	b, err := workitem.Read(folder)
	return b, before, err
}

// act makes every act's outcome on the board.
func (c *Case) act(b *workitem.Board, dir string) error {
	for i := range c.Acts {
		if err := c.Acts[i].answer(b, filepath.Join(dir, "act"+strconv.Itoa(i))); err != nil {
			return fmt.Errorf("act %d: %w", i, err)
		}
	}
	return nil
}

func boardOf(b *workitem.Board, counts bool) Board {
	out := Board{Skipped: b.Skipped, NextNumber: b.NextNumber()}
	if counts {
		out.Held, out.HeldRequirements = len(b.Items), len(b.AllRequirements())
		return out
	}
	out.Lists, out.Order = b.Lists, b.Order()
	for _, it := range b.RoadmapItems() {
		out.Roadmap = append(out.Roadmap, it.ID)
	}
	for _, it := range b.Clashes() {
		out.Clashes = append(out.Clashes, it.ID)
	}
	if l, ok := b.FinishedList(); ok {
		out.FinishedList = l.Key
	}
	for _, who := range b.People() {
		person := *who
		person.Labels = slices.Clone(who.Labels)
		for i, l := range person.Labels {
			person.Labels[i].From, person.Labels[i].SharedFrom = l.From.UTC(), l.SharedFrom.UTC()
		}
		if who.Named != nil {
			named := *who.Named
			named.At = named.At.UTC()
			person.Named = &named
		}
		out.People = append(out.People, person)
	}
	placed := slices.ContainsFunc(b.Items, func(it *workitem.Item) bool { return it.Place != workitem.Place{} })
	cards := b.Cards()
	for _, it := range b.Items {
		item := Item{Item: *it, Stands: b.Stands(it), InProgress: b.InProgress(it.List), Waits: b.Waits(it), Part: b.Part(it)}
		for i, w := range item.Waits {
			if b.Asks(w) {
				item.Asks = append(item.Asks, i)
			}
		}
		if placed {
			item.Standing = it.Standing()
		}
		if len(b.AllReleases()) > 0 {
			item.DoneBy = b.DoneBy(it)
		}
		item.Shipped, item.CarriedBy, item.WithRoadmap = b.Shipped(it), b.CarriedBy(it), b.WithRoadmap(it)
		for _, id := range it.Releases {
			if item.InReleases == nil {
				item.InReleases = map[string]string{}
			}
			item.InReleases[id] = b.InRelease(it, id)
		}
		if above := b.RoadmapOf(it); above != nil {
			item.Under = above.ID
		}
		if p := b.ProjectOf(it); p != nil {
			item.InProject = p.ID
		}
		// A time is an instant here: the offset a writer gave it says
		// nothing about the board.
		item.CreatedAt, item.UpdatedAt = it.CreatedAt.UTC(), it.UpdatedAt.UTC()
		if e := it.Elsewhere; e != nil {
			if e.Added != nil {
				e.Added.Due = e.Added.Due.UTC()
			}
			for _, l := range e.Links {
				if to := cards.LinkedTo(l.Link); to != nil {
					if item.LinksTo == nil {
						item.LinksTo = map[string]string{}
					}
					item.LinksTo[l.Link] = to.ID
				}
			}
		}
		item.Files, item.FilesGone = utcFiles(it.Files), utcFiles(it.FilesGone)
		item.TitleBeside, item.DescriptionBeside = utcTexts(it.TitleBeside), utcTexts(it.DescriptionBeside)
		item.Comments, item.History = utcSaid(it.Comments, it.History)
		out.Items = append(out.Items, item)
	}
	for _, p := range b.Projects() {
		project := *p
		project.Record = utcRecord(p.Record)
		project.Text.Beside, project.OutOfScope.Beside = utcTexts(p.Text.Beside), utcTexts(p.OutOfScope.Beside)
		out.Projects = append(out.Projects, &project)
		if out.NextLabels == nil {
			out.NextLabels = map[string]string{}
		}
		out.NextLabels[p.ID] = b.NextLabel(p.ID)
		changed := b.Changed(p.ID, time.Time{})
		for i := range changed {
			changed[i].At = changed[i].At.UTC()
		}
		if len(changed) > 0 {
			if out.Changed == nil {
				out.Changed = map[string][]workitem.Happened{}
			}
			out.Changed[p.ID] = changed
		}
		finished := b.FinishedSince(p.ID, time.Time{})
		for i := range finished {
			finished[i].At = finished[i].At.UTC()
		}
		if len(finished) > 0 {
			if out.Finished == nil {
				out.Finished = map[string][]workitem.Finished{}
			}
			out.Finished[p.ID] = finished
		}
	}
	for _, r := range b.AllRequirements() {
		requirement := *r
		requirement.Record = utcRecord(r.Record)
		requirement.Title.Beside, requirement.Text.Beside = utcTexts(r.Title.Beside), utcTexts(r.Text.Beside)
		requirement.Marks = utcMarks(r.Marks)
		out.Requirements = append(out.Requirements, &requirement)
		if reading := b.Reading(r); reading.Reads != workitem.ReadsUnsaid || len(reading.Coming) > 0 || len(reading.ReplacedBy) > 0 {
			out.Readings = append(out.Readings, utcReading(reading))
		}
	}
	for _, r := range b.AllReleases() {
		one := Release{Release: *r, Planning: idsOf(b.Planning(r.ID))}
		one.Record, one.Notes.Beside = utcRecord(r.Record), utcTexts(r.Notes.Beside)
		carried, without := b.Carried(r)
		one.Carried, one.Without, one.With = idsOf(carried), idsOf(without), idsOf(b.With(r.ID))
		for _, goal := range b.Goals(r) {
			one.Goals = append(one.Goals, Goal{Item: goal.Item.ID, More: goal.More, Unsaid: goal.Unsaid})
		}
		out.Releases = append(out.Releases, one)
	}
	for _, r := range b.LabelClashes() {
		out.LabelClashes = append(out.LabelClashes, r.ID)
	}
	return out
}

func idsOf(items []*workitem.Item) []string {
	var ids []string
	for _, it := range items {
		ids = append(ids, it.ID)
	}
	return ids
}

func utcMarks(marks []workitem.Mark) []workitem.Mark {
	marks = slices.Clone(marks)
	for i := range marks {
		marks[i].At = marks[i].At.UTC()
	}
	return marks
}

func utcReading(r workitem.Reading) workitem.Reading {
	if r.Mark != nil {
		r.Mark = &utcMarks([]workitem.Mark{*r.Mark})[0]
	}
	if r.Same != nil {
		same := *r.Same
		same.At = same.At.UTC()
		r.Same = &same
	}
	r.Coming = utcMarks(r.Coming)
	if r.Doubt != nil {
		r.Doubt = &workitem.Doubt{Since: r.Doubt.Since.UTC(), After: utcCauses(r.Doubt.After)}
	}
	return r
}

func utcCauses(causes []workitem.Cause) []workitem.Cause {
	causes = slices.Clone(causes)
	for i := range causes {
		causes[i].At = causes[i].At.UTC()
	}
	return causes
}

func utcRecord(r workitem.Record) workitem.Record {
	r.CreatedAt, r.UpdatedAt = r.CreatedAt.UTC(), r.UpdatedAt.UTC()
	r.Comments, r.History = utcSaid(r.Comments, r.History)
	return r
}

func utcSaid(comments []workitem.Comment, history []workitem.Event) ([]workitem.Comment, []workitem.Event) {
	comments, history = slices.Clone(comments), slices.Clone(history)
	for i := range comments {
		comments[i].At, comments[i].ChangedAt = comments[i].At.UTC(), comments[i].ChangedAt.UTC()
	}
	for i := range history {
		history[i].At = history[i].At.UTC()
	}
	return comments, history
}

func utcFiles(files []workitem.File) []workitem.File {
	files = slices.Clone(files)
	for i := range files {
		files[i].At, files[i].GoneAt = files[i].At.UTC(), files[i].GoneAt.UTC()
	}
	return files
}

func utcTexts(beside []workitem.TextVersion) []workitem.TextVersion {
	beside = slices.Clone(beside)
	for i := range beside {
		beside[i].At = beside[i].At.UTC()
	}
	return beside
}

// round reads its bytes round and round.
type round struct {
	bytes []byte
	at    int
}

func (r *round) Read(p []byte) (int, error) {
	if len(r.bytes) == 0 {
		return 0, errors.New("the act names no random bytes")
	}
	for i := range p {
		p[i] = r.bytes[r.at%len(r.bytes)]
		r.at++
	}
	return len(p), nil
}

// The words for a refusal that package doing has none for.
const (
	refusedFull        = "full"
	refusedNumberTaken = "number_taken"
	refusedTooLarge    = "too_large"
	refusedNoRoom      = "no_room"
	refusedGone        = "neighbours_gone"
	refusedNotItsPlace = "not_its_place"
	refusedOneAtATime  = "one_at_a_time"
	refusedClash       = "clash: "
	refusedNotEmpty    = "list_not_empty:"
)

func (a *Act) answer(b *workitem.Board, folder string) error {
	a.Gives = Gives{}
	clean := map[string]func(string, int, ...string) (string, string){"clean-line": workitem.CleanLine, "clean-block": workitem.CleanBlock}
	if f, ok := clean[a.Do]; ok {
		a.Gives.Text, a.Gives.Refused = f(a.Fill.in(a.Text), a.Most)
		return nil
	}
	random, err := hex.DecodeString(a.Random)
	if err != nil {
		return err
	}
	s := workitem.Store{Folder: folder, Now: func() time.Time { return a.At }, Rand: &round{bytes: random}}
	refused, err := a.do(b, s)
	switch {
	case errors.Is(err, workitem.ErrFull):
		refused = refusedFull
	case errors.Is(err, workitem.ErrNumberTaken):
		refused = refusedNumberTaken
	case errors.Is(err, workitem.ErrNoRoom):
		refused = refusedNoRoom
		if of := b.ByID(a.Item); of != nil {
			if it := b.Crowded(of, a.List, a.Spot); it != nil {
				a.Gives.Crowded = it.ID
			}
		}
	case errors.Is(err, workitem.ErrOneAtATime):
		refused = refusedOneAtATime
	case errors.Is(err, workitem.ErrNeighboursGone):
		refused = refusedGone
	case errors.Is(err, workitem.ErrNotItsPlace):
		refused = refusedNotItsPlace
	case err != nil && strings.Contains(err.Error(), "larger than a change can be"):
		refused = refusedTooLarge
	case err != nil:
		return err
	}
	a.Gives.Refused = refused
	a.Gives.Files, err = written(folder)
	if a.Fill != nil {
		for i, f := range a.Gives.Files {
			a.Gives.Files[i].Text = strings.ReplaceAll(f.Text, a.Fill.in("<fill>"), "<fill>")
		}
	}
	return err
}

// do runs one act of the writer, and says why the lists were not as asked.
func (a *Act) do(b *workitem.Board, s workitem.Store) (refused string, err error) {
	who := workitem.Author{Member: a.By, ID: a.ByID, Session: a.Session}
	var set workitem.Fields
	if a.Set != nil {
		set = *a.Set
	}
	switch a.Do {
	case "add":
		_, err = s.Add(b, set, who)
	case "add-numbered":
		_, err = s.AddNumbered(b, a.Number, set, who)
	case "change":
		it := b.ByID(a.Item)
		if it == nil {
			return "", errors.New("the board has no work item " + a.Item)
		}
		err = s.Change(it, a.Set, a.Fill.in(a.Comment), who)
	case "place":
		it := b.ByID(a.Item)
		if it == nil {
			return "", errors.New("the board has no work item " + a.Item)
		}
		_, err = s.Place(b, it, a.List, a.Spot, who)
	case "set-lists":
		lists, clash, ok := b.Named(a.Names)
		if !ok {
			return refusedClash + clash, nil
		}
		if held := b.Dropping(lists, a.Drop); len(held) > 0 {
			words := []string{refusedNotEmpty}
			for _, l := range held {
				words = append(words, fmt.Sprintf("%s %d+%d", l.Key, l.Open, l.Roadmap))
			}
			return strings.Join(words, " "), nil
		}
		err = s.SetLists(b, lists, who)
	case "rename-list":
		_, renamed, found, taken := b.Renamed(a.List, a.Name)
		switch {
		case !found:
			return "", errors.New("the board has no list " + a.List)
		case taken:
			return refusedClash + workitem.Line(a.Name), nil
		}
		err = s.RenameList(b, renamed, who)
	case "hide-list":
		l, ok := b.List(a.List)
		if !ok {
			return "", errors.New("the board has no list " + a.List)
		}
		err = s.HideList(b, l.Key, a.Hidden, who)
	case "set-order":
		err = s.SetOrder(b, a.Names, who)
	case "repair":
		_, err = s.Repair(b, who)
	case "repair-labels":
		_, err = s.RepairLabels(b, who)
	default:
		return "", a.doProject(b, s, who)
	}
	return "", err
}

// doProject is do for the acts on projects and requirements.
func (a *Act) doProject(b *workitem.Board, s workitem.Store, who workitem.Author) (err error) {
	switch a.Do {
	case "add-project":
		_, err = s.AddProject(b, *a.SetProject, who)
	case "change-project":
		p := b.Project(a.Item)
		if p == nil {
			return errors.New("the board has no project " + a.Item)
		}
		err = s.ChangeProject(p, a.SetProject, a.Fill.in(a.Comment), who)
	case "add-requirement":
		_, err = s.AddRequirement(b, *a.SetRequirement, who)
	case "change-requirement":
		r := b.Requirement(a.Item)
		if r == nil {
			return errors.New("the board has no requirement " + a.Item)
		}
		err = s.ChangeRequirement(r, a.SetRequirement, a.Fill.in(a.Comment), who)
	case "mark":
		r := b.Requirement(a.Item)
		if r == nil {
			return errors.New("the board has no requirement " + a.Item)
		}
		if a.SetMark.Is == workitem.MarkTakenBack {
			return s.TakeBack(r, a.SetMark.Of, who)
		}
		_, err = s.Mark(b, r, *a.SetMark, a.Comment, who)
	case "decide":
		// Item is what it stands on, as items/<id>.
		_, err = s.Decide(b, a.Item, *a.SetDecision, who)
	case "place-requirement":
		r := b.Requirement(a.Item)
		if r == nil {
			return errors.New("the board has no requirement " + a.Item)
		}
		at, err := b.PlaceOf(r, r.Project, a.Spot)
		if err != nil || at == "" {
			return err
		}
		return s.ChangeRequirement(r, &workitem.RequirementFields{Place: &at}, "", who)
	case "add-release":
		_, err = s.AddRelease(b, *a.SetRelease, who)
	case "change-release":
		r := b.Release(a.Item)
		if r == nil {
			return errors.New("the board has no release " + a.Item)
		}
		err = s.ChangeRelease(r, *a.SetRelease, who)
	default:
		return errors.New("no such act: " + a.Do)
	}
	return err
}

// written is every file below folder, by path; none when it was not made.
func written(folder string) ([]File, error) {
	if _, err := os.Stat(folder); errors.Is(err, fs.ErrNotExist) {
		return nil, nil
	}
	below := os.DirFS(folder)
	var out []File
	err := fs.WalkDir(below, ".", func(path string, d fs.DirEntry, err error) error {
		if err != nil || d.IsDir() {
			return err
		}
		content, err := fs.ReadFile(below, path)
		out = append(out, File{Path: path, Text: string(content)})
		return err
	})
	return out, err
}

// Read is the committed case at path.
func Read(path string) (*Case, error) {
	data, err := os.ReadFile(path)
	if err != nil {
		return nil, err
	}
	var c Case
	if err := json.Unmarshal(data, &c, json.RejectUnknownMembers(true)); err != nil {
		return nil, fmt.Errorf("%s: %w", path, err)
	}
	return &c, nil
}

// Paths is every committed case below root, by name.
func Paths(root string) ([]string, error) {
	return filepath.Glob(filepath.Join(root, filepath.FromSlash(Dir), "*.json"))
}

// Bytes is the case as its file holds it.
func (c *Case) Bytes() ([]byte, error) {
	data, err := json.Marshal(c, json.Deterministic(true), jsontext.WithIndent("  "))
	return append(data, '\n'), err
}

// Line is the case on one line.
func (c *Case) Line() ([]byte, error) {
	data, err := json.Marshal(c, json.Deterministic(true))
	return append(data, '\n'), err
}
