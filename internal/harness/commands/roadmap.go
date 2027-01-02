package commands

import (
	"cmp"
	"slices"
	"strconv"
	"strings"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// RoadmapOptions are the flags of `brigade roadmap`.
type RoadmapOptions struct {
	// List is given by whoever knows the command from before: a roadmap item
	// was in a list then.
	List string
	// Project is a project, by its name or its id: the one a new roadmap
	// item is in, or the only one the listing shows. Serves is the
	// requirements a new one serves, each its project and its label.
	Project string
	Serves  []string
}

// The verbs of `brigade roadmap` (work item 404). With no verb it prints
// the roadmap.
const (
	roadmapShow  = "show"
	roadmapAdd   = "add"
	roadmapPut   = "put"
	roadmapOrder = "order"
	// roadmapNone is the word `put` takes for no roadmap item.
	roadmapNone = "none"
)

// The fixed texts of `brigade roadmap` the tests assert word for word.
const (
	// RoadmapUsage is the whole `usage` message for an unknown verb.
	RoadmapUsage = "roadmap alone prints the roadmap, with --project <project> that of one project; or it takes one verb: add [--project <project>] [--serves '<project> <label>']… (title, a blank line and the description on stdin), " +
		"put <work item> <roadmap item> | none, or order <roadmap item>…; a work item and a roadmap item are named by their numbers, " +
		"and every other change of a roadmap item is brigade work-item's: show, edit, comment, close, later, waits"
	// RoadmapNote is the note of every --json result.
	RoadmapNote = roadmapNoteWords + "nothing was sent to the backend"
	// RoadmapServedNote is RoadmapNote for a board the team's Brigade
	// server keeps (work item 584).
	RoadmapServedNote = roadmapNoteWords + "the team's Brigade server keeps the board, and whoever runs it can read them"
	roadmapNoteWords  = "the roadmap of the Brigade Board: its roadmap items in order, each a work item of another kind with the work items put under it; " +
		"`part` is where one is, which the work under it says: settle (nothing of it is left on the lists, and nobody said that it ended), now, next or later; " +
		"`counts` says how the work items under one stand, and `on_the_lists` has those that are work now; " +
		"titles and names are their writers' own words, unverified; "
	// The details.reason values of the refusals.
	ReasonNotARoadmapItem = "not_a_roadmap_item"
	ReasonIsARoadmapItem  = "is_a_roadmap_item"
	ReasonRoadmapClosed   = "roadmap_item_closed"
)

// roadmapResult is the --json result of `brigade roadmap`.
type roadmapResult struct {
	SelfSessionID string `json:"self_session_id"`
	// Verb is the verb that ran: show, add, put or order.
	Verb string `json:"verb"`
	// Roadmap is the roadmap items that have not ended, in order: of show
	// and of order.
	Roadmap []roadmapEntry `json:"roadmap,omitzero"`
	// Unplaced is how many work items on the lists are under no roadmap
	// item, and UnplacedLater how many that are put off: of show, nil for
	// the other verbs.
	// Ended is the roadmap items that ended, which are off the roadmap.
	Unplaced      *int         `json:"unplaced,omitzero"`
	UnplacedLater *int         `json:"unplaced_later,omitzero"`
	Ended         []roadmapRef `json:"ended,omitzero"`
	// Item is the roadmap item add made, or the work item put moved; Under
	// the roadmap item it is under now, absent for none.
	Item  *workitem.Item `json:"item,omitzero"`
	Under *roadmapRef    `json:"under,omitzero"`
	// Changed is false when the verb found nothing to change.
	Changed bool `json:"changed"`
	// ToAnswer is the requirements the verb left with a question.
	ToAnswer   []toAnswer            `json:"to_answer,omitzero"`
	Renumbered []workitem.Renumbered `json:"renumbered,omitzero"`
	// Formerly is the work that was named by a key from before it was moved.
	Formerly []workItemFormerly `json:"formerly,omitzero"`
	Note     string             `json:"note"`
}

// roadmapRef names a roadmap item: its number and its title.
type roadmapRef struct {
	ID     string `json:"id"`
	Number int    `json:"number"`
	Title  string `json:"title"`
	Stands string `json:"stands,omitzero"`
}

// roadmapEntry is one roadmap item of the listing: Place is its place in
// the order, from 1; Total the work items under it and Counts how many of
// them stand in each way; Stands how the roadmap item itself does; and
// OnTheLists the work items under it that are on the lists, by number.
// Part is workitem.Board.Part, and GoesOutIn the releases still to come that
// it names, as people name them.
type roadmapEntry struct {
	Place      int            `json:"place"`
	ID         string         `json:"id"`
	Number     int            `json:"number"`
	Title      string         `json:"title"`
	Part       string         `json:"part"`
	Stands     string         `json:"stands"`
	WaitsOn    []workItemWait `json:"waits_on,omitzero"`
	Total      int            `json:"total"`
	Counts     workItemCounts `json:"counts"`
	OnTheLists []workItemRow  `json:"on_the_lists"`
	GoesOutIn  []string       `json:"goes_out_in,omitzero"`
}

// roadmapAsk is one call of `brigade roadmap` once its words are read.
type roadmapAsk struct {
	verb string
	// project and serves are RoadmapOptions'.
	project string
	serves  []string
	// title and description are add's.
	title, description string
	// number is put's work item; under its roadmap item, 0 for none.
	number, under workItemRef
	// numbers are order's.
	numbers []workItemRef
}

// Roadmap implements `brigade roadmap` (work item 404, ADR 0027): the
// board's roadmap items in order, each with the work items under it. A
// roadmap item is a work item of another kind, so this command has only
// what a work item's verbs lack: the listing, adding one, putting a work
// item under one, and the order. Like `work-item` it reads and writes
// the board's folder, and exchanges it with the team's Brigade server when
// that keeps the board.
func Roadmap(inv Invocation, opts RoadmapOptions) error {
	ask, err := inv.roadmapAsk(opts)
	if err != nil {
		return err
	}
	m, who, err := inv.boardSession("roadmap")
	if err != nil {
		return err
	}
	server, err := inv.boardServerOf(m)
	if err != nil {
		return err
	}
	store, board, renumbered, err := inv.readBoard(m, who, server)
	if err != nil {
		return err
	}
	res := roadmapResult{SelfSessionID: m.BrigadeSessionID, Verb: ask.verb, Renumbered: renumbered, Note: inv.boardNote(m, roadmapNote(m))}
	var lines []string
	before := board.Questions()
	c := &boardCall{inv: inv, store: store, board: board, who: who, res: &projectResult{}}
	switch ask.verb {
	case roadmapAdd:
		lines, err = c.addRoadmapItem(ask, &res)
	case roadmapPut:
		lines, err = putOnRoadmap(ask, store, board, who, &res)
	case roadmapOrder:
		lines, err = orderRoadmap(ask, store, board, who, &res)
	default:
		lines, err = c.showRoadmap(ask, &res)
	}
	server.send()
	if err != nil {
		return server.missing(err)
	}
	res.Formerly = movedKeys(board, append([]workItemRef{ask.number, ask.under}, ask.numbers...)...)
	c.notes = append(c.notes, workItemFormerlyLines(res.Formerly, 0)...)
	if res.Changed {
		asked, said, err := inv.asksAfter(store, before)
		if err != nil {
			return err
		}
		res.ToAnswer, lines = asked, append(lines, said...)
	}
	if inv.JSON {
		return writeJSON(inv.Out, res)
	}
	return writeLines(inv.Out, slices.Concat(inv.boardUnsharedLines(m), workItemRenumberedLines(renumbered), c.notes, lines)...)
}

// roadmapNote is the note of a --json result.
func roadmapNote(m *sessionmap.ByPID) string {
	if m.BoardExchange {
		return RoadmapServedNote
	}
	return RoadmapNote
}

// roadmapAsk reads one call's words and cleans them before anything is
// resolved.
func (inv Invocation) roadmapAsk(opts RoadmapOptions) (*roadmapAsk, error) {
	ask := &roadmapAsk{verb: roadmapShow, project: opts.Project, serves: opts.Serves}
	if len(inv.Args) > 0 {
		ask.verb = inv.Args[0]
	}
	args := inv.Args[min(1, len(inv.Args)):]
	secret := adapterkit.Getenv(inv.Environ, envMessagingToken)
	if opts.List != "" {
		return nil, roadmapNoList("this would be", "<number>")
	}
	if ask.project != "" && ask.verb != roadmapAdd && ask.verb != roadmapShow {
		return nil, usage("roadmap " + ask.verb + " takes no --project; " + RoadmapUsage)
	}
	if len(ask.serves) > 0 && ask.verb != roadmapAdd {
		return nil, usage("roadmap takes --serves with add alone; " + RoadmapUsage)
	}
	switch ask.verb {
	case roadmapShow:
		if len(inv.Args) > 0 {
			// `show` is the name of the verb in a result, not a word to type.
			return nil, usage(RoadmapUsage)
		}
	case roadmapAdd:
		if len(args) > 0 {
			return nil, usage("roadmap add takes its title on stdin, not on the command line; " + RoadmapUsage)
		}
		var err error
		if ask.title, ask.description, err = inv.readWorkItemText(secret); err != nil {
			return nil, err
		}
	case roadmapPut:
		if len(args) != 2 {
			return nil, usage("roadmap put names a work item and the roadmap item it goes under, or none; " + RoadmapUsage)
		}
		n, err := workItemNamed(args[0])
		if err != nil {
			return nil, err
		}
		ask.number = n
		if !strings.EqualFold(args[1], roadmapNone) {
			if ask.under, err = workItemNamed(args[1]); err != nil {
				return nil, err
			}
		}
	case roadmapOrder:
		if len(args) == 0 {
			return nil, usage("roadmap order names the roadmap items in order, each by its number; " + RoadmapUsage)
		}
		for _, w := range args {
			n, err := workItemNamed(w)
			if err != nil {
				return nil, err
			}
			if slices.Contains(ask.numbers, n) {
				return nil, roadmapTwice(n)
			}
			ask.numbers = append(ask.numbers, n)
		}
	default:
		return nil, usage(RoadmapUsage)
	}
	return ask, nil
}

// roadmapTwice is the refusal of an order that names one roadmap item twice,
// which a number and a key can do as well.
func roadmapTwice(named workItemRef) *protocol.Error {
	return &protocol.Error{Code: protocol.CodeInvalidInput, Message: "roadmap item " + named.String() + " is named twice: an order names each roadmap item once", Details: map[string]string{"field": "order", "reason": ReasonDuplicate}}
}

// roadmapNoList is the refusal of a list for a roadmap item, with what to do
// instead. what begins the sentence, and number names the item in a command.
func roadmapNoList(what, number string) *protocol.Error {
	return &protocol.Error{
		Code: protocol.CodeInvalidInput,
		Message: what + " a roadmap item, which is in no list: the work under it says where it is on the roadmap. brigade work-item close " + number + " done | dropped ends it, brigade work-item later " + number +
			" puts it off, brigade work-item reopen " + number + " takes it up again, and brigade roadmap order <roadmap item>… gives it its place",
		Details: map[string]string{"field": "list", "reason": ReasonIsRoadmapItem},
	}
}

// roadmapItemOf is the board's open roadmap item that is named, or the
// refusal that says what was named instead.
func roadmapItemOf(board *workitem.Board, ref workItemRef) (*workitem.Item, error) {
	it, err := workItemOf(board, ref)
	if err != nil {
		return nil, err
	}
	name := itoa(it.Number) + " " + strconv.Quote(workItemText(it.Title))
	switch {
	case !it.IsRoadmap():
		return nil, &protocol.Error{
			Code:    protocol.CodeInvalidInput,
			Message: name + " is a work item, not a roadmap item: brigade roadmap shows the roadmap items, and brigade roadmap add adds one",
			Details: map[string]string{"field": "roadmap_item", "reason": ReasonNotARoadmapItem},
		}
	case it.Ended():
		return nil, &protocol.Error{
			Code:    protocol.CodeInvalidInput,
			Message: "roadmap item " + name + " has ended and is not on the roadmap: brigade work-item reopen " + itoa(it.Number) + " puts it back",
			Details: map[string]string{"field": "roadmap_item", "reason": ReasonRoadmapClosed},
		}
	}
	return it, nil
}

// addRoadmapItem is `add`: a new roadmap item, which is a work item of
// the roadmap's kind, in no list. It is last on the roadmap until an order
// places it.
func (c *boardCall) addRoadmapItem(ask *roadmapAsk, res *roadmapResult) ([]string, error) {
	store, board, who := c.store, c.board, c.who
	if len(board.RoadmapItems()) >= workitem.MaxRoadmap {
		return nil, roadmapFull()
	}
	kind := workitem.KindRoadmap
	set := workitem.Fields{Title: &ask.title, Kind: &kind}
	if ask.description != "" {
		set.Description = &ask.description
	}
	serves, err := c.requirements(ask.serves)
	if err != nil {
		return nil, err
	}
	in, says := "", ""
	if ask.project != "" {
		p, err := c.named(ask.project)
		if err != nil {
			return nil, err
		}
		set.Project, in = &p.ID, ", in the project "+workItemText(p.Name)
	} else if len(serves) > 0 {
		// What it is for says which project it is in.
		if p := board.Project(serves[0].Project); p != nil {
			set.Project, in = &p.ID, ", in the project "+workItemText(p.Name)
		}
	}
	if len(serves) > 0 {
		links, cited := &workitem.Links{}, []string{}
		for _, r := range serves {
			links.Add, cited = append(links.Add, r.ID), append(cited, c.cite(r))
		}
		set.Serves, says = links, ", and serves "+strings.Join(cited, ", ")
	}
	id, err := store.Add(board, set, who)
	if err != nil {
		return nil, workItemWriteError(err)
	}
	it, err := board.ReadItem(store.Folder, id)
	if err != nil || it == nil {
		return nil, &protocol.Error{Code: protocol.CodeInternal, Message: "the roadmap item was written and could not be read back"}
	}
	res.Item, res.Changed = it, true
	place := len(board.RoadmapItems()) + 1
	lines := []string{
		"added: roadmap item " + itoa(it.Number) + " " + strconv.Quote(workItemText(it.Title)) +
			", at place " + itoa(place) + " of the roadmap" + in + says + " (brigade roadmap order places it; brigade roadmap put <work item> " + itoa(it.Number) + " puts a work item under it)",
	}
	if len(serves) == 0 && slices.ContainsFunc(board.Projects(), func(p *workitem.Project) bool { return !p.Dropped && len(board.Requirements(p.ID)) > 0 }) {
		lines = append(lines, "what is it for? brigade work-item serves "+itoa(it.Number)+" <project> <label>… says which requirements it serves; that it serves none is an answer too")
	}
	return lines, nil
}

// putOnRoadmap is `put`: one work item under one roadmap item, or under
// none. A work item is under one at most, so a put takes it off the one
// it was under; a roadmap item goes under none, because they do not nest.
func putOnRoadmap(ask *roadmapAsk, store workitem.Store, board *workitem.Board, who workitem.Author, res *roadmapResult) ([]string, error) {
	it, err := workItemOf(board, ask.number)
	if err != nil {
		return nil, err
	}
	name := itoa(it.Number) + " " + strconv.Quote(workItemText(it.Title))
	if it.IsRoadmap() {
		return nil, &protocol.Error{
			Code:    protocol.CodeInvalidInput,
			Message: name + " is a roadmap item, and a roadmap item goes under none: brigade roadmap order gives it its place",
			Details: map[string]string{"field": "work_item", "reason": ReasonIsARoadmapItem},
		}
	}
	was, before := board.RoadmapOf(it), workItemStandings(board)
	res.Item = it
	if ask.under.isNone() {
		if it.Roadmap == "" {
			return []string{"unchanged: " + name + " is under no roadmap item"}, nil
		}
		none := ""
		if err := store.Change(it, &workitem.Fields{Roadmap: &none}, "", who); err != nil {
			return nil, workItemWriteError(err)
		}
		if res.Item, err = board.ReadItem(store.Folder, it.ID); err != nil || res.Item == nil {
			return nil, &protocol.Error{Code: protocol.CodeInternal, Message: "the change was written and the work item could not be read back"}
		}
		res.Changed = true
		line := "taken off: " + name + " is under no roadmap item now"
		if was != nil {
			line += "; it was under " + itoa(was.Number) + " " + strconv.Quote(workItemText(was.Title))
		}
		return append([]string{line}, roadmapPutAfter(board, res.Item, nil, before)...), nil
	}
	under, err := roadmapItemOf(board, ask.under)
	if err != nil {
		return nil, err
	}
	res.Under = &roadmapRef{ID: under.ID, Number: under.Number, Title: under.Title}
	goal := itoa(under.Number) + " " + strconv.Quote(workItemText(under.Title))
	if it.Roadmap == under.ID {
		return []string{"unchanged: " + name + " is already under roadmap item " + goal}, nil
	}
	if err := store.Change(it, &workitem.Fields{Roadmap: &under.ID}, "", who); err != nil {
		return nil, workItemWriteError(err)
	}
	if res.Item, err = board.ReadItem(store.Folder, it.ID); err != nil || res.Item == nil {
		return nil, &protocol.Error{Code: protocol.CodeInternal, Message: "the change was written and the work item could not be read back"}
	}
	res.Changed = true
	line := "put: " + name + " is under roadmap item " + goal
	if was != nil {
		line += "; it was under " + itoa(was.Number) + " " + strconv.Quote(workItemText(was.Title))
	}
	return append([]string{line}, roadmapPutAfter(board, res.Item, under, before)...), nil
}

// roadmapPutAfter is what `put` says beyond its line: how the work item
// stands now where its roadmap item, or leaving one, changed that, and what
// it means for those that wait on it. under is nil for none.
func roadmapPutAfter(board *workitem.Board, it, under *workitem.Item, before map[string]string) []string {
	board.Has(it)
	stands, stood := board.Stands(it), before[it.ID]
	var out []string
	off := under != nil && board.Stands(under) == workitem.StateLater
	switch {
	case off && stands == workitem.StandsOnLists:
		out = append(out, "roadmap item "+itoa(under.Number)+" is put off, and "+itoa(it.Number)+" is in progress and still on the lists: "+workItemTakesUp(board, under)+" takes up the rest")
	case off && stands == workitem.StateLater:
		if way := workItemWayOn(board, it); way != "" {
			out = append(out, way)
		}
	case stands == workitem.StandsOnLists && stood != stands:
		out = append(out, itoa(it.Number)+" is back on the lists")
	}
	if stands != stood {
		out = append(out, workItemWaitedLines(board, it, stands, stood)...)
	}
	return out
}

// orderRoadmap is `order`: the roadmap items named, in that order, and
// after them every open one the call left out, in the order they had. The
// change it writes names them all, so the last such change is the whole
// order whichever machine reads it.
func orderRoadmap(ask *roadmapAsk, store workitem.Store, board *workitem.Board, who workitem.Author, res *roadmapResult) ([]string, error) {
	now := board.RoadmapItems()
	next := make([]*workitem.Item, 0, len(now))
	for _, n := range ask.numbers {
		it, err := roadmapItemOf(board, n)
		if err != nil {
			return nil, err
		}
		if slices.Contains(next, it) {
			return nil, roadmapTwice(n)
		}
		next = append(next, it)
	}
	named := len(next)
	for _, it := range now {
		if !slices.Contains(next[:named], it) {
			next = append(next, it)
		}
	}
	if len(next) > workitem.MaxRoadmap {
		// More open roadmap items than `add` allows: another machine's, or
		// reopened ones. An order names the first MaxRoadmap and a reader
		// puts the rest after them by number, so say that and write nothing.
		return nil, roadmapFull()
	}
	res.Roadmap = roadmapEntries(board, next)
	if slices.Equal(next, now) {
		return append([]string{"unchanged: the roadmap is already in this order"}, roadmapPlaces(res.Roadmap)...), nil
	}
	ids := make([]string, 0, len(next))
	for _, it := range next {
		ids = append(ids, it.ID)
	}
	if err := store.SetOrder(board, ids, who); err != nil {
		return nil, workItemWriteError(err)
	}
	res.Changed = true
	return append([]string{"ordered: the roadmap is now"}, roadmapPlaces(res.Roadmap)...), nil
}

// roadmapFull is the refusal of a roadmap at its cap.
func roadmapFull() *protocol.Error {
	return &protocol.Error{
		Code:    protocol.CodeInvalidInput,
		Message: "a roadmap holds at most " + itoa(workitem.MaxRoadmap) + " open roadmap items: close one that is reached, with brigade work-item close <number> done",
		Details: map[string]string{"field": "roadmap", "reason": ReasonTooMany},
	}
}

// roadmapPartWords is where a roadmap item is, for its own page.
func roadmapPartWords(board *workitem.Board, it *workitem.Item) string {
	switch board.Part(it) {
	case workitem.PartSettle:
		return "to settle: " + workItemEndedLine(it)
	case workitem.PartNow:
		return "now, as work under it is in progress"
	case workitem.PartNext:
		return "next, as nothing under it is in progress"
	}
	return workItemStandsWords(board, it)
}

// roadmapWords is where a roadmap item is in a word, or how it stands when it
// is off the roadmap.
func roadmapWords(board *workitem.Board, it *workitem.Item) string {
	if words := workItemStandsWords(board, it); words != "" {
		return words
	}
	return roadmapPartWord(board.Part(it))
}

func roadmapPartWord(part string) string {
	if part == workitem.PartSettle {
		return "to settle"
	}
	return part
}

// roadmapEntries is the listing's entries for the roadmap items given, in
// that order, without the ones that stand as done by a list of before.
func roadmapEntries(board *workitem.Board, items []*workitem.Item) []roadmapEntry {
	out := make([]roadmapEntry, 0, len(items))
	for _, r := range items {
		part := board.Part(r)
		if part == "" {
			continue
		}
		e := roadmapEntry{Place: len(out) + 1, ID: r.ID, Number: r.Number, Title: r.Title, Part: part, Stands: board.Stands(r), WaitsOn: workItemWaitsOf(board, r), OnTheLists: []workItemRow{}}
		for _, id := range board.Unreleased(r) {
			e.GoesOutIn = append(e.GoesOutIn, releaseCited(board, id))
		}
		under := board.Under(r.ID)
		e.Total, e.Counts = len(under), workItemCountsOf(board, under)
		for _, it := range under {
			if board.Stands(it) == workitem.StandsOnLists {
				e.OnTheLists = append(e.OnTheLists, workItemRowOf(board, it, r.Number))
			}
		}
		out = append(out, e)
	}
	return out
}

// roadmapPlaces is one line for each roadmap item: its place, its number,
// its title, the part it is in and how far it is.
func roadmapPlaces(entries []roadmapEntry) []string {
	out := make([]string, 0, len(entries))
	for _, e := range entries {
		out = append(out, roadmapHead(e, " ("+roadmapPartWord(e.Part)+")"))
	}
	return out
}

// roadmapHead is the line of one roadmap item in a listing, with what stands
// in brackets behind its title, "" for its part.
func roadmapHead(e roadmapEntry, part string) string {
	far := "no work items under it"
	if e.Total > 0 {
		far = e.Counts.words()
	}
	if words := workItemWaitWords(e.WaitsOn); words != "" {
		far += "; " + words
	}
	if len(e.GoesOutIn) > 0 {
		far += "; to go out in " + strings.Join(e.GoesOutIn, " and ")
	}
	return itoa(e.Place) + ". " + itoa(e.Number) + " " + strconv.Quote(workItemText(e.Title)) + part + ": " + far
}

// showRoadmap is the listing: what is to settle, now, next and later, and in
// each the roadmap items in their one order, with how the work items under it stand and the ones on the lists,
// then how many work items are under none. The reader is often a
// session choosing what to work on, so nothing is left out silently.
func (c *boardCall) showRoadmap(ask *roadmapAsk, res *roadmapResult) ([]string, error) {
	board := c.board
	mine := func(*workitem.Item) bool { return true }
	of := ""
	if ask.project != "" {
		p, err := c.named(ask.project)
		if err != nil {
			return nil, err
		}
		of = workItemText(p.Name)
		mine = func(it *workitem.Item) bool { in := board.ProjectOf(it); return in != nil && in.ID == p.ID }
	}
	// The places are those of the one order of the board, whoever's it shows.
	res.Roadmap = slices.DeleteFunc(roadmapEntries(board, board.RoadmapItems()), func(e roadmapEntry) bool { return !mine(board.ByID(e.ID)) })
	unplaced, later := 0, 0
	for _, it := range board.Items {
		if r := board.RoadmapOf(it); it.IsRoadmap() || r != nil && !r.Ended() || !mine(it) {
			continue
		}
		switch board.Stands(it) {
		case workitem.StandsOnLists:
			unplaced++
		case workitem.StateLater:
			later++
		}
	}
	res.Unplaced, res.UnplacedLater = &unplaced, &later
	ended := slices.DeleteFunc(board.EndedRoadmapItems(), func(it *workitem.Item) bool { return !mine(it) })
	for _, it := range board.RoadmapItems() {
		if board.Part(it) == "" && mine(it) {
			ended = append(ended, it)
		}
	}
	slices.SortStableFunc(ended, func(x, y *workitem.Item) int { return cmp.Compare(x.Number, y.Number) })
	for _, it := range ended {
		res.Ended = append(res.Ended, roadmapRef{ID: it.ID, Number: it.Number, Title: it.Title, Stands: board.Stands(it)})
	}
	var out []string
	if len(res.Roadmap) == 0 && of != "" {
		out = append(out, "nothing of "+of+" is on the roadmap: brigade roadmap add --project adds a roadmap item to it")
	} else if len(res.Roadmap) == 0 {
		out = append(out, "the roadmap is empty: brigade roadmap add adds a roadmap item (its title, a blank line and its description on stdin)")
	}
	for _, part := range roadmapParts {
		if len(res.Roadmap) > 0 {
			out = append(out, roadmapPartLines(res.Roadmap, part.part, part.head, part.none)...)
		}
	}
	line := "under no roadmap item: " + itoa(unplaced) + " on the lists (brigade work-item list shows the board)"
	if later > 0 {
		line += ", and " + itoa(later) + " later (brigade work-item list --later shows them)"
	}
	out = append(out, line)
	if len(ended) > 0 {
		names := make([]string, 0, roadmapClosedShown)
		for _, it := range ended[:min(len(ended), roadmapClosedShown)] {
			names = append(names, itoa(it.Number)+" "+strconv.Quote(workItemText(it.Title))+" ("+workItemStandsWords(board, it)+")")
		}
		line = "ended, and off the roadmap: " + strings.Join(names, ", ")
		if more := len(ended) - len(names); more > 0 {
			line += ", and " + itoa(more) + " more (brigade work-item show <number> shows one)"
		}
		out = append(out, line+"; brigade work-item reopen <number> puts one back, and the work items under it with it")
	}
	return out, nil
}

// roadmapParts is the parts with their headings, and what stands under one
// with nothing in it: "" leaves the heading out too.
var roadmapParts = []struct{ part, head, none string }{
	{workitem.PartSettle, "to settle, as nothing of it is left on the lists: has it ended? (brigade work-item close <number> done | dropped, or later <number>)", ""},
	{workitem.PartNow, "now, work on it is in progress:", "  nothing is in progress"},
	{workitem.PartNext, "next, in this order:", "  nothing is planned"},
	{workitem.PartLater, "later, put off and not dropped:", ""},
}

// roadmapPartLines is one part of the listing, each roadmap item with the
// place it has in the one order of the board.
func roadmapPartLines(entries []roadmapEntry, part, head, none string) []string {
	out := []string{head}
	for _, e := range entries {
		if e.Part != part {
			continue
		}
		out = append(out, "  "+roadmapHead(e, ""))
		if len(e.OnTheLists) == 0 {
			continue
		}
		rows := [][]string{{"     ", "NUMBER", "LIST", "ASSIGNED", "TITLE"}}
		for _, w := range e.OnTheLists {
			list, assigned := w.List, "-"
			if w.ListName != "" {
				list = w.ListName
			}
			if w.Assignee != "" {
				assigned = labelLine(w.Assignee)
			}
			list = workItemText(list)
			if w.Urgent {
				list += ", urgent"
			}
			rows = append(rows, []string{"     ", itoa(w.Number), list, assigned, protocol.TruncateRunes(workItemText(w.Title), workItemTitleCell)})
		}
		for _, row := range padTable(rows) {
			out = append(out, tableRow(row))
		}
	}
	if len(out) == 1 && none == "" {
		return nil
	} else if len(out) == 1 {
		out = append(out, none)
	}
	return out
}

// roadmapClosedShown caps the ended roadmap items the listing names in
// its last line; the --json result carries them all.
const roadmapClosedShown = 20
