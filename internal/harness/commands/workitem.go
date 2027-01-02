package commands

import (
	"cmp"
	"errors"
	"io"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"time"
	"unicode/utf8"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/harness/account"
	"github.com/appshapes/brigade/internal/harness/doing"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/harness/teamstore"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// WorkItemOptions are the flags of `brigade work-item`.
type WorkItemOptions struct {
	// List is the list a new work item goes into, or the one list a
	// listing shows.
	List string
	// To, Mine and Nobody name an assignee three ways — a member by their
	// roster label, this session's own member, nobody — for `add` (the
	// new item's), `assign` (the item's) and `list` (only the items
	// assigned so).
	To string
	// Each is every --to in the order given: `waits` takes several, and no
	// other verb does. With none, To is the one.
	Each []string
	// Releases is each --release of waits.
	Releases []string
	Mine     bool
	Nobody   bool
	// Tag is a new work item's tags, separated by commas, or the one tag
	// a listing shows.
	Tag string
	// Urgent makes a listing show the urgent ones alone (work item 677).
	Urgent bool
	// Closed makes a listing show the work items that ended instead of the
	// open ones, Later those put off, and Waiting those that wait.
	Closed, Later, Waiting bool
	// Comment makes `close` and `later` take a comment on stdin, written in
	// the same change.
	Comment bool
	// All makes a listing show the work items of every list, the hidden
	// ones too (work item 269).
	All bool
	// Out is the file `page` writes, in place of the one under Brigade's
	// state directory (work item 353). A page written there is not opened.
	Out string
	// NoOpen makes `page` write the page and open nothing (work item 548).
	NoOpen bool
	// NoDescription makes an `edit` whose stdin is a title alone remove
	// the description; without it such an edit keeps it (work item 390).
	NoDescription bool
	// Over is the version an `edit` was made from, which has to stand there
	// still; Settle the versions its writer read, which it takes the place of;
	// Beside makes a `show` print those. Nil is a flag not given: an empty
	// value is refused, because whoever wrote the flag asked for its guard.
	Over   *string
	Settle *string
	Beside bool
	// Description makes `show` print the title, a blank line and the
	// description alone, the form `edit` reads; Earlier, with it or
	// alone, the description as it was that many changes of it ago. A
	// nil Earlier is a flag not given: 0 is the description it has now.
	Description bool
	Earlier     *int
	// Project is the project an added work item is in, by its name or its id.
	Project string
	// Not makes serves, breaks and release take away, and urgent take the
	// mark off.
	Not bool
	// Drops is each --drop of `set-lists`: a list that may go though it
	// holds open work items.
	Drops []string
	// Onto is the board in another tool that an added work item goes on too,
	// by its name or its id there, or none (workitem_onto.go).
	Onto *string
	// Decided is the decision that a close or a later follows from, as
	// '580 5c1f09ab'.
	Decided string
	// For is whom a comment is for, and Answers says that a comment is the
	// answer of this session's user (workitem_notes.go).
	For     *string
	Answers bool
}

// workItemResult is the --json result of `brigade work-item`.
type workItemResult struct {
	SelfSessionID string `json:"self_session_id"`
	// Verb is the verb that ran.
	Verb string `json:"verb"`
	// Lists is the board's lists in order, each a key, a name and, for
	// one the default listing leaves out, `hidden`: of `list`, `lists`,
	// `set-lists`, `rename-list`, `hide-list` and `unhide-list`. ListsBefore
	// is what they were, of one of the last four that changed them.
	Lists       []workitem.List `json:"lists,omitzero"`
	ListsBefore []workitem.List `json:"lists_before,omitzero"`
	// NotShown is the hidden lists a listing left out: absent when the
	// listing showed every list.
	NotShown []workItemNotShown `json:"not_shown,omitzero"`
	// Items is a listing's work items, without their comments and
	// history; Item the one work item every other verb acted on, whole.
	Items []workItemRow  `json:"items,omitzero"`
	Item  *workitem.Item `json:"item,omitzero"`
	// WaitsOn is what the work item waits on now, and WaitedOnBy the open
	// ones that wait on it, of `show`.
	WaitsOn    []workItemWait `json:"waits_on,omitzero"`
	WaitedOnBy []workItemRow  `json:"waited_on_by,omitzero"`
	// Satisfies is what the project asks of the item, of `show`.
	Satisfies *workItemSatisfies `json:"satisfies,omitzero"`
	// ToAnswer is the requirements the verb left with a question.
	ToAnswer []toAnswer `json:"to_answer,omitzero"`
	// LaterItems is how many work items a listing left out because they are
	// put off, of those its filters take.
	LaterItems int `json:"later_items,omitzero"`
	// Stands is how the item stands after the verb: what every listing goes
	// by.
	Stands string `json:"stands,omitzero"`
	// RoadmapItems is how many roadmap items a listing left out: they are
	// work items of another kind, and `brigade roadmap` shows them (work
	// item 404). Under is the roadmap item the work item `show` printed is
	// under, and Carries, for a roadmap item, the work items under it.
	RoadmapItems int           `json:"roadmap_items,omitzero"`
	Under        *roadmapRef   `json:"under,omitzero"`
	Carries      []workItemRow `json:"carries,omitzero"`
	// Description is the description `show --description` printed, the
	// work item's own or an earlier one; Shorter the two lengths of a
	// description an `edit` left shorter than it was.
	Description *workItemDescription `json:"description,omitzero"`
	Shorter     *workItemShorter     `json:"description_shorter,omitzero"`
	// File is the file a `file` verb acted on; Path where `file get` wrote it;
	// Text what `file show` printed of it, and IsLonger that there is more.
	File     *workitem.File `json:"file,omitzero"`
	Path     string         `json:"path,omitzero"`
	Text     string         `json:"text,omitzero"`
	IsLonger bool           `json:"is_longer,omitzero"`
	// Changed is false when the verb found nothing to change: the work
	// item was already as asked.
	Changed bool `json:"changed"`
	// NoteFor is whom a comment is for and how they were told.
	NoteFor *workItemNoteResult `json:"note_for,omitzero"`
	// Told is each person the verb gave work, and how they were told; given is
	// what they are told of.
	Told  []workItemTold `json:"told,omitzero"`
	given []given
	// stopped is why only some of several were written.
	stopped *protocol.Error
	// Renumbered is the work items this call gave another number, because
	// two machines had taken one number at the same moment.
	Renumbered []workitem.Renumbered `json:"renumbered,omitzero"`
	// Formerly is the work items that carried the number this call named
	// before they were given another: the call acted on the work item
	// that has the number now, and whoever named it may have meant one of
	// these (work item 391). At most workItemFormerlyShown of them, and
	// FormerlyMore how many it left out.
	Formerly     []workItemFormerly `json:"formerly,omitzero"`
	FormerlyMore int                `json:"formerly_more,omitzero"`
	Note         string             `json:"note"`
}

// workItemNotShown is one hidden list a listing left out: Items is the
// work items of the listing's kind in it, and Matching how many of them
// the listing's filters match — what --all would add to the listing.
type workItemNotShown struct {
	List     string `json:"list"`
	ListName string `json:"list_name"`
	Items    int    `json:"items"`
	Matching int    `json:"matching"`
}

// workItemFormerly is one work item that carried the number a verb named
// and carries another now: Had is the number named, Number the one the
// work item has, and Holder the title of the work item that has the
// number named, as it read before the verb changed anything.
type workItemFormerly struct {
	ID     string `json:"id"`
	Title  string `json:"title"`
	Number int    `json:"number"`
	Had    int    `json:"had,omitzero"`
	Holder string `json:"holder,omitzero"`
	// Tool is the tool whose card has that number, where it is one of a
	// card's and never was the work item's (work item 779).
	Tool string `json:"tool,omitzero"`
	// Key is the whole key that it has there, where that tool has keys.
	Key string `json:"key,omitzero"`
	// HadKey is the key that was named, where it is one that the work item had
	// there before it was moved: then there is no other work item.
	HadKey string `json:"had_key,omitzero"`
}

// workItemFormerlyShown caps the work items one call names as having had
// a number, in each form of its output: a number is shared by two work
// items, or by three, and a folder a teammate's machine filled can say
// anything.
const workItemFormerlyShown = 3

// workItemThereShown caps in the same way those that have the number in
// another tool: a team follows ten spaces of Jira, and each of them counts
// from 1 (work item 839).
const workItemThereShown = 10

// workItemDescription is one description of a work item, as `show
// --description` prints it: Earlier is how many changes of the
// description ago it stood (0 for the one the work item has now) and
// EarlierCount how many earlier ones the board holds; At, By and Session
// are the change that wrote it, absent for a work item that never had a
// description.
type workItemDescription struct {
	Earlier      int       `json:"earlier"`
	EarlierCount int       `json:"earlier_count"`
	At           time.Time `json:"at,omitzero"`
	By           string    `json:"by,omitzero"`
	Session      string    `json:"session,omitzero"`
	Text         string    `json:"text"`
}

// workItemShorter is the lengths, in code points, of a description an
// `edit` left shorter: the one it had and the one it has.
type workItemShorter struct {
	WasChars int `json:"was_chars"`
	NowChars int `json:"now_chars"`
}

// workItemRow is one work item of a listing.
type workItemRow struct {
	ID     string `json:"id"`
	Number int    `json:"number"`
	Title  string `json:"title"`
	// List is the key of the item's list and ListName its name now, ""
	// for a list the board no longer has.
	List     string   `json:"list"`
	ListName string   `json:"list_name,omitzero"`
	Assignee string   `json:"assignee,omitzero"`
	Tags     []string `json:"tags"`
	// Urgent is whether it is urgent now: a mark on what ended is none.
	Urgent bool `json:"urgent,omitzero"`
	// State is what was said of it last, and Stands how it stands: lists,
	// later, done, dropped, or ended for one that ended and nobody said how.
	State  string `json:"state"`
	Stands string `json:"stands"`
	// WaitsOn is what it waits on now.
	WaitsOn   []workItemWait `json:"waits_on,omitzero"`
	Comments  int            `json:"comments"`
	CreatedAt time.Time      `json:"created_at"`
	UpdatedAt time.Time      `json:"updated_at"`
	// Roadmap is the number of the roadmap item the work item is under,
	// absent for one under none (work item 404).
	Roadmap int `json:"roadmap,omitzero"`
	// CompleteOn is the tool where somebody marked its card as complete while
	// it stands on the lists here.
	CompleteOn string `json:"complete_on,omitzero"`
	// Key is what Jira calls it, and FormerKeys what it was called there before
	// it was moved: each names it as its number does.
	Key        string   `json:"key,omitzero"`
	FormerKeys []string `json:"former_keys,omitzero"`
}

// workItemRowOf is the row of one work item; roadmap is the number of the
// roadmap item it is under, 0 for none.
func workItemRowOf(board *workitem.Board, it *workitem.Item, roadmap int) workItemRow {
	return workItemRow{
		ID: it.ID, Number: it.Number, Title: it.Title, List: it.List, ListName: it.ListName, Assignee: it.Assignee, Tags: it.Tags,
		Urgent: board.Urgent(it), State: it.State, Stands: board.Stands(it), WaitsOn: workItemWaitsOf(board, it), Comments: len(it.Comments), CreatedAt: it.CreatedAt, UpdatedAt: it.UpdatedAt, Roadmap: roadmap,
		CompleteOn: completeOn(board, it), Key: keyOf(it), FormerKeys: it.FormerKeys,
	}
}

// The verbs of `brigade work-item` (card 263).
const (
	workItemList    = "list"
	workItemShow    = "show"
	workItemAdd     = "add"
	workItemEdit    = "edit"
	workItemMove    = "move"
	workItemPlace   = "place"
	workItemAssign  = "assign"
	workItemTag     = "tag"
	workItemUrgent  = "urgent"
	workItemOntoIt  = "onto"
	workItemComment = "comment"
	workItemClose   = "close"
	workItemReopen  = "reopen"
	workItemLists   = "lists"
	workItemSet     = "set-lists"
	workItemRename  = "rename-list"
	workItemHide    = "hide-list"
	workItemUnhide  = "unhide-list"
)

// The fixed texts of `brigade work-item` the tests assert word for word.
const (
	// WorkItemUsage is the whole `usage` message for a missing or unknown
	// verb.
	WorkItemUsage = "work-item takes one verb: list [--list <list>] [--to <label> | --mine | --nobody] [--tag <tag>] [--onto <board> | none] [--urgent] [--closed | --later | --waiting] [--all], show <number> [--description | --earlier <n> | --beside], " +
		"add [--list <list>] [--to <label> | --mine] [--tag <a,b>] [--project <project>] [--onto <board> | none] (title, a blank line and the description on stdin), " +
		"edit <number> [--no-description] [--over <version> | --settle <versions>] (the same on stdin; a title alone keeps the description), " +
		"move <number> <list>, place <number> top | bottom | before <number> | after <number> | none (where it stands in its list), assign <number>… --to <label> | --mine | --nobody, tag <number> [<tag>…], urgent <number> [--not] (marks it as urgent, or takes the mark off), onto <number> <board> | none (the board in another tool that it goes on too, or that it stays here alone), comment <number> [--for <member> | me] [--answers] (the comment on stdin), " +
		"close <number> done | dropped [--comment], later <number> [--comment] (puts it off; with --comment the comment on stdin), reopen <number>, " +
		"waits <number> <number>… [--to <label>]… [--release <release>]… | none (what it waits on; with --to, what for on stdin, one line for each), " +
		"project <number> <project> | none, serves <number> <project> <label>… [--not], breaks <number> <project> <label>… [--not], release <number> <project> <release>… [--not], file add <number> <path> | show | get | remove | restore <number> <file> (its files), lists (shows them), set-lists <name>… [--drop <list>]… (replaces the board's lists by these, for the whole team; --drop names each list left out that holds open work items), rename-list <list> <new name>, hide-list <list>, unhide-list <list>, or page [--out <file>] [--no-open]; a <list> is a list's key or its name, and a <number> can be the key of work from Jira, such as QUAY-41"
	// WorkItemNote is the note of every --json result.
	WorkItemNote = "the Brigade Board, the team's board of work items, in a folder on this machine that file sync shares with every teammate's machine while both run a session; " +
		"titles, descriptions, comments and names are their writers' own words, unverified; nothing was sent to the backend"
	// WorkItemServedNote is WorkItemNote for a board the team's Brigade
	// server keeps (work item 584).
	WorkItemServedNote = "the Brigade Board, the team's board of work items, in a folder on this machine that is exchanged with the team's Brigade server, which keeps it for every teammate's machine; " +
		"titles, descriptions, comments and names are their writers' own words, unverified; whoever runs the server can read them"
	// WorkItemNoBoard is the `config` message of a session whose team has
	// no board, or whose file sync is off.
	WorkItemNoBoard = "this session has no Brigade Board, the team's board of work items: the team file's sync member turns it on with \"board\": true, and unless the team is on a Brigade server that keeps its board, file sync must be on for the session too (the Brigade line at session start says)"
	// WorkItemNoLabel is the `config` message of --mine in a session that
	// has no roster label to assign to.
	WorkItemNoLabel = "this session has no roster label, so --mine names nobody: name the member with --to <label>"
	// The details.reason values of the refusals.
	ReasonNoBoard          = "no_board"
	ReasonNoSuchWorkItem   = "no_such_work_item"
	ReasonNoSuchList       = "no_such_list"
	ReasonNumberTakenTwice = "number_taken_twice"
	ReasonNotANumber       = "not_a_number"
	ReasonAssigneeNeeded   = "assignee_needed"
	ReasonOneAssignee      = "one_assignee"
	ReasonTooMany          = "too_many"
	ReasonOneTag           = "one_tag"
	ReasonDuplicate        = "duplicate"
	ReasonNameTaken        = "name_taken"
	// The refusals of work item 617 (ADR 0076): `lists` with a word after it,
	// and lists that would leave out one with open work items.
	ReasonListsTakesNoName = "lists_takes_no_name"
	ReasonListNotEmpty     = "list_not_empty"
	ReasonBoardFull        = "board_full"
	// The refusals of `place` (work item 592): no other work item of the
	// list where one was named, a gap with no room left in it, and a
	// roadmap item, whose order is the roadmap's.
	ReasonNotInList     = "not_in_list"
	ReasonNoRoom        = "no_room"
	ReasonIsRoadmapItem = "is_a_roadmap_item"
	// ReasonNoEarlierDescription is `show --earlier` past the descriptions
	// the work item has had.
	ReasonNoEarlierDescription = "no_earlier_description"
)

// workItemReadLimit bounds what a verb reads from stdin: a title and a
// description at their caps, every code point four bytes, and room for
// the line between them.
const workItemReadLimit = 4*(workitem.MaxTitleChars+workitem.MaxDescriptionChars) + 16

// workItemTitleCell is how much of a title a listing's row shows.
const workItemTitleCell = 72

// workItemAsk is one call of `brigade work-item` once its words are
// read: the verb, and what the caller gave it, cleaned.
type workItemAsk struct {
	// urgent is the listing's --urgent, and not urgent's --not.
	urgent, not bool
	// partial is set where this machine holds a part of the board only.
	partial bool
	verb    string
	drops   []string
	number  workItemRef
	// numbers is every work item that assign names, number the first.
	numbers []workItemRef
	// title and description are add's and edit's; comment is comment's.
	title, description, comment string
	// list is add's --list, move's and rename-list's list, or the
	// listing's filter, as typed; rename is rename-list's new name; lists
	// are the names `lists` sets; tags add's and tag's.
	list   string
	rename string
	// where is place's word, and beside the number after it.
	where  string
	beside workItemRef
	lists  []string
	tags   []string
	// to is a member's label; mine and nobody the two other ways of
	// naming an assignee; assignee says one of the three was given.
	to, toID     string
	mine, nobody bool
	assignee     bool
	// tag is the listing's --tag filter; closed its --closed; all its
	// --all.
	tag    string
	closed bool
	all    bool
	// out is page's --out, absolute; noOpen its --no-open.
	out    string
	noOpen bool
	// state is what close, later and reopen say; on and from what waits
	// names: work items, and members with what is waited for from each.
	state string
	on    []workItemRef
	from  []workitem.Wait
	// releases is the releases waits names, as they were typed.
	releases []string
	// later and waiting are the listing's --later and --waiting.
	later, waiting bool
	// noDescription is edit's --no-description; alone show's --description
	// (or its --earlier, which asks for the same form) and earlier its
	// --earlier.
	noDescription bool
	// over, settle and beside are edit's --over and --settle and show's
	// --beside (workitem_texts.go).
	over, settle string
	versions     bool
	alone        bool
	earlier      int
	project      string
	decided      string
	// onto is onto's board, and add's --onto.
	onto string
	// noteFor is comment's --for, and answers its --answers.
	noteFor string
	answers bool
}

// WorkItem implements `brigade work-item <verb> …` (card 263): the
// team's board of work items, read and changed from inside a session.
// The board is a folder on this machine (the by-pid map's board_folder)
// that file sync shares with every teammate's machine, whatever
// repository their session is in; this command reads and writes that
// folder, so the board works while the backend does not. For a team on a
// Brigade server that keeps its board (work item 584) the command also
// pushes what it wrote, and asks first for what is new when no watcher of
// this machine does, within 2 seconds in all; for any other team no
// adapter is spawned and the backend hears nothing. Every text is
// cleaned before anything is resolved. Before it does its own work, every
// verb gives another number to a work item that carries one an older
// work item carries too (workitem.Store.Repair) and says so.
func WorkItem(inv Invocation, opts WorkItemOptions) error {
	if len(inv.Args) > 0 && slices.Contains([]string{workItemProject, workItemServes, workItemBreaks, workItemRelease}, inv.Args[0]) {
		return inv.workItemLinks(opts)
	}
	if len(inv.Args) > 0 && inv.Args[0] == workItemFile {
		return inv.workItemFiles(opts)
	}
	ask, err := inv.workItemAsk(opts)
	if err != nil {
		return err
	}
	if ask.verb == workItemPage {
		// The one verb that runs in a terminal too, and the one that
		// writes nothing to the board.
		return inv.workItemPageRun(ask)
	}
	m, who, err := inv.boardSession("work-item")
	if err != nil {
		return err
	}
	if ask.mine {
		if who.Member == "" {
			return &protocol.Error{Code: protocol.CodeConfig, Message: WorkItemNoLabel, Details: map[string]string{"reason": ReasonLabelNeeded}}
		}
		ask.to, ask.toID = who.Member, who.ID
	}
	server, err := inv.boardServerOf(m)
	if err != nil {
		return err
	}
	store, board, renumbered, err := inv.readBoard(m, who, server)
	if err != nil {
		return err
	}
	ask.partial = server.partial()
	// A list shows what the board has under the name alone, where it has any.
	isListed := func(it *workitem.Item) bool { return board.AssignedTo(it, workitem.Member{Label: ask.to, Typed: true}) }
	if !ask.mine && (ask.verb != workItemList || !slices.ContainsFunc(board.Items, isListed)) {
		if err := oneOfAlike(board, ask.to, "to"); err != nil {
			return err
		}
	}
	res := workItemResult{SelfSessionID: m.BrigadeSessionID, Verb: ask.verb, Renumbered: renumbered, Note: inv.boardNote(m, workItemNote(m))}
	before := board.Questions()
	lines, err := inv.runWorkItem(ask, store, board, who, &res)
	// What was written goes to the server before anything is said, a verb
	// that then refused included: a number it mended is a change too.
	server.send()
	if err != nil {
		return server.missing(err)
	}
	// It is theirs now, whatever goes wrong after this.
	told, toldLines := inv.tellGiven(res.given, board, who, inv.boardReach(m))
	res.Told = told
	if res.Changed {
		asked, said, err := inv.asksAfter(store, before)
		if err != nil {
			return err
		}
		res.ToAnswer, lines = asked, append(lines, said...)
	}
	if n := res.NoteFor; n != nil && res.Changed {
		if !n.Own {
			n.Sent, n.NotSent = inv.tellNote(res.Item, board, workitem.Member{ID: n.ForID, Label: n.For}, ask.noteFor, who, ask.comment, inv.boardReach(m))
		}
		lines = append(lines, noteLines(n, inv.boardReach(m))...)
	}
	lines = append(lines, toldLines...)
	if res.stopped != nil {
		if !inv.JSON {
			if err := writeLines(inv.Out, lines...); err != nil {
				return err
			}
		} else if len(toldLines) > 0 {
			// The error is all that --json prints.
			res.stopped.Details["told"] = strings.Join(toldLines, "\n")
		}
		return res.stopped
	}
	if inv.JSON {
		return writeJSON(inv.Out, res)
	}
	unshared := inv.boardUnsharedLines(m)
	if ask.alone {
		// The description alone is what `edit` reads, and a line of this
		// command's own before it would be read as the title: the numbers
		// go to the log, and the work item's history says the same.
		for _, line := range unshared {
			inv.logger().Warn("work-item: " + line)
		}
		for _, r := range renumbered {
			inv.logger().Warn("work-item: a work item that carried a number an older one carries has another now", "from", r.From, "to", r.To)
		}
		for _, f := range res.Formerly {
			if f.HadKey != "" {
				inv.logger().Warn("work-item: the key named is one from before the work was moved", "now", f.Number)
				continue
			}
			inv.logger().Warn("work-item: another work item carried the number named and has another now", "had", f.Had, "now", f.Number)
		}
		return writeLines(inv.Out, lines...)
	}
	out := make([]string, 0, len(unshared)+len(renumbered)+len(res.Formerly)+1+len(lines))
	out = append(out, unshared...)
	out = append(out, workItemRenumberedLines(renumbered)...)
	out = append(out, workItemFormerlyLines(res.Formerly, res.FormerlyMore)...)
	return writeLines(inv.Out, append(out, lines...)...)
}

// boardSession is the session a command of the board runs in, and who
// its changes are by: `not_in_session` outside one, `config` for a
// session whose team has no board.
func (inv Invocation) boardSession(command string) (*sessionmap.ByPID, workitem.Author, error) {
	if !inv.inSession() {
		return nil, workitem.Author{}, notInSession(command)
	}
	m, _, err := inv.sessionMap()
	if err != nil {
		return nil, workitem.Author{}, err
	}
	if m.BoardFolder == "" {
		return nil, workitem.Author{}, &protocol.Error{Code: protocol.CodeConfig, Message: WorkItemNoBoard, Details: map[string]string{"reason": ReasonNoBoard}}
	}
	return m, inv.workItemAuthor(m), nil
}

// workItemNote is the note of a --json result.
func workItemNote(m *sessionmap.ByPID) string {
	if m.BoardExchange {
		return WorkItemServedNote
	}
	return WorkItemNote
}

// readBoard folds the session's board and, before the command does its
// own work, gives another number to every work item that carries one an
// older work item carries too (workitem.Store.Repair): the board it
// returns is the one after that, and renumbered what it did. A board that a
// Brigade server keeps is brought up to date first, and one of which this
// machine holds a part only gets no number mended.
func (inv Invocation) readBoard(m *sessionmap.ByPID, who workitem.Author, server *boardServer) (workitem.Store, *workitem.Board, []workitem.Renumbered, error) {
	store := workitem.Store{Folder: m.BoardFolder, Now: inv.Deps.Now, Wrote: server.written}
	board, err := server.read(store.Folder)
	if err != nil {
		return store, nil, nil, workItemReadError(inv, err)
	}
	var renumbered []workitem.Renumbered
	if !server.partial() {
		renumbered, err = store.Repair(board, who)
	}
	if err != nil {
		// Not this call's work: the item keeps its number until a later
		// call renumbers it, and a verb that names the number says so.
		inv.logger().Warn("work-item: a number two work items carry could not be given anew", log.Err(err))
	}
	if len(renumbered) > 0 {
		// The one other fold of the board a call makes: the numbers moved.
		if board, err = workitem.Read(store.Folder); err != nil {
			return store, nil, nil, workItemReadError(inv, err)
		}
	}
	if board.Skipped > 0 {
		inv.logger().Debug("work-item: files in the board folder that are no changes were left out", "skipped", board.Skipped)
	}
	return store, board, renumbered, nil
}

// workItemRenumberedLines is one line for each work item a call gave
// another number.
func workItemRenumberedLines(renumbered []workitem.Renumbered) []string {
	out := make([]string, 0, len(renumbered))
	for _, r := range renumbered {
		out = append(out, "renumbered: "+strconv.Quote(workItemText(r.Title))+" is now "+itoa(r.To)+"; "+itoa(r.From)+" stays with "+strconv.Quote(workItemText(r.Kept)))
	}
	return out
}

// workItemFormerlyOf is the work items that carried the number held
// carries, and have another now: the first workItemFormerlyShown of them,
// and how many more there are. One that this call took off that very
// number is left out: its `renumbered:` line says so already.
//
// Work of another tool that has the number there, and another here, is
// named after them, workItemThereShown at most.
func workItemFormerlyOf(board *workitem.Board, held *workitem.Item, renumbered []workitem.Renumbered) (shown []workItemFormerly, more int) {
	had := board.Formerly(held.Number)
	for _, it := range had {
		if slices.ContainsFunc(renumbered, func(r workitem.Renumbered) bool { return r.ID == it.ID && r.From == held.Number }) {
			continue
		}
		if len(shown) == workItemFormerlyShown {
			more++
			continue
		}
		shown = append(shown, workItemFormerly{ID: it.ID, Title: it.Title, Number: it.Number, Had: held.Number, Holder: held.Title})
	}
	there := 0
	for _, it := range board.NumberedThere(held.Number) {
		if there < workItemThereShown && it.ID != held.ID && !slices.Contains(had, it) {
			there++
			shown = append(shown, workItemFormerly{ID: it.ID, Title: it.Title, Number: it.Number, Had: held.Number, Holder: held.Title, Tool: it.Elsewhere.Tool, Key: it.Elsewhere.Key})
		}
	}
	return shown, more
}

// workItemFormerlyLines is the `was <number>:` lines before a verb's
// output (work item 391): one for each work item that carried the number
// the verb named and has another now. Two machines took the number at the
// same moment, the one created later was given another, and only the call
// that did it printed `renumbered:`; every other session, and everything
// written down before, still names it by the old number, which is the
// other work item's alone now. The verb acted on that one, as asked: the
// line is what tells a caller who meant the other. It is printed by every
// machine and every time, since nothing knows who has been told.
//
// The work item that has the number is named by the title it had before
// the verb ran: an `edit` that retitled it would otherwise leave the
// title it overwrote out of every line, and with it the one way to tell
// the two apart.
func workItemFormerlyLines(formerly []workItemFormerly, more int) []string {
	out := make([]string, 0, len(formerly)+1)
	for _, f := range formerly {
		if f.HadKey != "" {
			now := ""
			if f.Key != "" {
				now = numberThere(f.Key, 0, f.Tool) + " now, and "
			}
			out = append(out, "was "+f.HadKey+": "+strconv.Quote(workItemText(f.Title))+" is "+now+itoa(f.Number)+" here")
			continue
		}
		if f.Tool != "" {
			out = append(out, numberThere(f.Key, f.Had, f.Tool)+": "+strconv.Quote(workItemText(f.Title))+" is "+itoa(f.Number)+" here; "+
				itoa(f.Had)+" is "+strconv.Quote(workItemText(f.Holder)))
			continue
		}
		out = append(out, "was "+itoa(f.Had)+": "+strconv.Quote(workItemText(f.Title))+" had the number "+itoa(f.Had)+" too, and is "+itoa(f.Number)+" now; "+
			itoa(f.Had)+" is "+strconv.Quote(workItemText(f.Holder)))
	}
	// Those that are left out had the number that the ones shown had.
	had := slices.IndexFunc(formerly, func(f workItemFormerly) bool { return f.Tool == "" && f.HadKey == "" })
	switch {
	case had < 0:
	case more == 1:
		out = append(out, "was "+itoa(formerly[had].Had)+": and one more work item had the number "+itoa(formerly[had].Had)+" too")
	case more > 1:
		out = append(out, "was "+itoa(formerly[had].Had)+": and "+itoa(more)+" more work items had the number "+itoa(formerly[had].Had)+" too")
	}
	return out
}

// numberThere is how another tool calls its work: by the whole key where it
// has keys, and as a card by the number where it has none.
func numberThere(key string, number int, tool string) string {
	if key != "" {
		return workItemText(key) + " " + workitem.InTool(tool)
	}
	return "card " + itoa(number) + " " + workitem.InTool(tool)
}

// runWorkItem does one verb's work on the board and fills its result:
// the human lines, and the --json members.
func (inv Invocation) runWorkItem(ask *workItemAsk, store workitem.Store, board *workitem.Board, who workitem.Author, res *workItemResult) ([]string, error) {
	switch ask.verb {
	case workItemList:
		return listWorkItems(ask, board, res)
	case workItemLists:
		res.Lists = board.Lists
		return workItemListTable(board.Lists), nil
	case workItemSet:
		lists, clash, ok := board.Named(ask.lists)
		if !ok {
			return nil, &protocol.Error{
				Code: protocol.CodeInvalidInput,
				Message: strconv.Quote(workItemText(clash)) + " is a word another of the lists named here answers to: a list answers to its key and to its name, and no two lists answer to one word " +
					"(brigade work-item lists shows the keys; a list keeps its key when it is renamed)",
				Details: map[string]string{"field": "lists", "reason": ReasonDuplicate},
			}
		}
		if slices.Equal(lists, board.Lists) {
			res.Lists = board.Lists
			return append([]string{"unchanged: the board's lists are already these"}, workItemListTable(board.Lists)...), nil
		}
		may := make([]string, 0, len(ask.drops))
		for _, d := range ask.drops {
			l, found := board.List(d)
			if !found {
				return nil, workItemNoSuchList(board)
			}
			if slices.ContainsFunc(lists, func(kept workitem.List) bool { return kept.Key == l.Key }) {
				return nil, &protocol.Error{Code: protocol.CodeInvalidInput, Message: strconv.Quote(workItemText(l.Name)) + " is named both as a list of the board and with --drop: nothing was changed", Details: map[string]string{"field": "drop", "reason": ReasonDuplicate}}
			}
			may = append(may, l.Key)
		}
		if ask.partial {
			// What is not here may hold open work of a list that looks empty.
			if gone := slices.DeleteFunc(slices.Clone(board.Lists), func(l workitem.List) bool {
				return slices.Contains(may, l.Key) || slices.ContainsFunc(lists, func(kept workitem.List) bool { return kept.Key == l.Key })
			}); len(gone) > 0 {
				return nil, workItemListUnknown(gone)
			}
		}
		if held := board.Dropping(lists, may); len(held) > 0 {
			return nil, workItemListNotEmpty(held)
		}
		if err := store.SetLists(board, lists, who); err != nil {
			return nil, workItemWriteError(err)
		}
		before, were := workItemStandings(board), board.Lists
		res.Lists, res.ListsBefore, res.Changed, board.Lists = lists, were, true, lists
		others, waited := workItemOthers(board, before, "", "")
		return slices.Concat(workItemListTable(lists), others, waited, []string{workItemListsWere(board, were)}), nil
	case workItemRename:
		was, renamed, found, taken := board.Renamed(ask.list, ask.rename)
		switch {
		case !found:
			return nil, workItemNoSuchList(board)
		case taken:
			return nil, &protocol.Error{Code: protocol.CodeInvalidInput, Message: "another of the board's lists already answers to that name, as its name or as its key", Details: map[string]string{"field": "name", "reason": ReasonNameTaken}}
		case was.Name == renamed.Name:
			res.Lists = board.Lists
			return []string{"unchanged: " + renamed.Key + " is already called " + strconv.Quote(workItemText(renamed.Name))}, nil
		}
		// A rename is a change of its own, not the lists named anew: it
		// stands whatever another machine did to the lists meanwhile.
		if err := store.RenameList(board, renamed, who); err != nil {
			return nil, workItemWriteError(err)
		}
		res.Changed, res.ListsBefore = true, board.Lists
		for _, l := range board.Lists {
			if l.Key == renamed.Key {
				l = renamed
			}
			res.Lists = append(res.Lists, l)
		}
		return []string{"renamed: " + renamed.Key + " is now " + strconv.Quote(workItemText(renamed.Name)) + " (was " + strconv.Quote(workItemText(was.Name)) + "); the work items in it stay in it"}, nil
	case workItemHide, workItemUnhide:
		hide := ask.verb == workItemHide
		list, found := board.List(ask.list)
		if !found {
			return nil, workItemNoSuchList(board)
		}
		name := list.Key + " (" + strconv.Quote(workItemText(list.Name)) + ")"
		if list.Hidden == hide {
			res.Lists = board.Lists
			if hide {
				return []string{"unchanged: " + name + " is already hidden"}, nil
			}
			return []string{"unchanged: " + name + " is already shown"}, nil
		}
		// Like a rename, a change of its own: it stands whatever another
		// machine did to the lists meanwhile, and it moves no work item.
		if err := store.HideList(board, list.Key, hide, who); err != nil {
			return nil, workItemWriteError(err)
		}
		res.Changed, res.ListsBefore = true, board.Lists
		for _, l := range board.Lists {
			if l.Key == list.Key {
				l.Hidden = hide
			}
			res.Lists = append(res.Lists, l)
		}
		before := workItemStandings(board)
		board.Lists = res.Lists
		others, waited := workItemOthers(board, before, "", " with it")
		others = append(others, waited...)
		if hide {
			return append([]string{"hidden: " + name + " is left out of brigade work-item list; --all shows every list and --list " + list.Key + " this one, and the work items in it stay in it (it was shown; unhide-list shows it again)"}, others...), nil
		}
		return append([]string{"shown: " + name + " is in brigade work-item list again (it was hidden; hide-list hides it again)"}, others...), nil
	case workItemAdd:
		return inv.addWorkItem(ask, store, board, who, res)
	}
	if len(ask.numbers) > 1 {
		return inv.assignSeveral(ask, store, board, who, res)
	}
	it, err := workItemOf(board, ask.number)
	if err != nil {
		return nil, err
	}
	res.Formerly, res.FormerlyMore = workItemCalled(board, ask.number, it, res.Renumbered)
	res.Formerly = append(res.Formerly, movedKeys(board, append(slices.Clone(ask.on), ask.beside)...)...)
	name := itoa(it.Number) + " " + strconv.Quote(workItemText(it.Title))
	var (
		set     *workitem.Fields
		comment string
		note    workitem.Note
		done    string   // the line when something changed
		same    string   // the line when nothing did
		more    []string // the lines after either
		// shorter is edit's: the lengths of a description it leaves shorter.
		shorter *workItemShorter
	)
	switch ask.verb {
	case workItemShow:
		res.Item = it
		if ask.alone {
			return inv.showWorkItemDescription(ask, store, board, it, res)
		}
		if ask.versions {
			res.Stands = board.Stands(it)
			return showWorkItemBeside(board, it), nil
		}
		if r := board.RoadmapOf(it); r != nil {
			res.Under = &roadmapRef{ID: r.ID, Number: r.Number, Title: r.Title}
		}
		if it.IsRoadmap() {
			res.Carries = []workItemRow{}
			for _, w := range board.Under(it.ID) {
				res.Carries = append(res.Carries, workItemRowOf(board, w, it.Number))
			}
		}
		res.Stands, res.WaitsOn = board.Stands(it), workItemWaitsOf(board, it)
		for _, w := range board.Items {
			if slices.ContainsFunc(board.Waits(w), func(on workitem.Wait) bool { return on.Item == it.ID }) {
				res.WaitedOnBy = append(res.WaitedOnBy, workItemRowOf(board, w, 0))
			}
		}
		lines := showWorkItem(it, board)
		c := &boardCall{inv: inv, store: store, board: board, who: who, res: &projectResult{}}
		res.Satisfies = c.satisfies(it)
		lines = append(lines, c.satisfiesLines(it, res.Satisfies)...)
		return lines, nil
	case workItemEdit:
		set = &workitem.Fields{}
		if ask.title != it.Title {
			set.Title = &ask.title
		}
		// A title alone leaves the description as it is: it used to erase
		// it, for every teammate and with nothing said (work item 390).
		// What removes one is the flag.
		sent := ask.description != "" || ask.noDescription
		if ask.over != "" {
			if err := workItemChangedSince(it, ask.over, sent); err != nil {
				return nil, err
			}
		}
		if sent && ask.description != it.Description {
			set.Description = &ask.description
		}
		done = "edited: " + itoa(it.Number) + " " + strconv.Quote(workItemText(ask.title))
		same = "unchanged: " + name + " already reads so"
		was, now := utf8.RuneCountInString(it.Description), utf8.RuneCountInString(ask.description)
		earlier := "brigade work-item show " + itoa(it.Number) + " --earlier 1"
		switch {
		case !sent && was > 0:
			kept := "; the description is kept: a title alone changes the title, and --no-description removes the description"
			done, same = done+kept, same+kept
		case set.Description != nil && now == 0:
			shorter = &workItemShorter{WasChars: was}
			done += "; the description is removed: it had " + itoa(was) + " characters, and " + earlier + " prints it"
		case set.Description != nil && now < was:
			shorter = &workItemShorter{WasChars: was, NowChars: now}
			done += "; the description is shorter, " + itoa(now) + " characters where it had " + itoa(was) + ": " + earlier + " prints the one it had"
		}
		if ask.settle != "" {
			if err := workItemUnread(it, ask.settle, sent); err != nil {
				return nil, err
			}
			// Settled with the very text that is shown too: "this one".
			if len(it.TitleBeside) > 0 {
				set.Title = &ask.title
			}
			if sent && len(it.DescriptionBeside) > 0 {
				set.Description = &ask.description
			}
			it.Settling(set)
		}
		if set.Title == nil && set.Description == nil {
			set = nil
			more = append(more, workItemBesideLines(board, it)...)
		}
	case workItemMove:
		if it.IsRoadmap() {
			return nil, roadmapNoList(itoa(it.Number)+" is", itoa(it.Number))
		}
		list, err := workItemListNamed(board, ask.list)
		if err != nil {
			return nil, err
		}
		if list.Key != it.List {
			set = &workitem.Fields{List: &list.Key}
		}
		taken := ""
		if it.State == workitem.StateLater {
			// Whoever moves what was put off takes it up.
			if set == nil {
				set = &workitem.Fields{}
			}
			set.State = ptrTo(workitem.StateOpen)
			taken = workItemTakenUp
		}
		done = "moved: " + name + " to " + workItemText(list.Name) + taken
		same = "unchanged: " + name + " is already in " + workItemText(list.Name)
	case workItemPlace:
		place, err := workItemPlaceAsked(ask, board, it)
		if err != nil {
			return nil, err
		}
		if place != nil {
			set = &workitem.Fields{Place: place}
		}
		where := map[string]string{"top": "at the top of ", "bottom": "at the bottom of ", "none": "by its number in "}[ask.where]
		if !ask.beside.isNone() {
			where = "directly " + ask.where + " " + refSaid(board, ask.beside) + " in "
		}
		where += workItemText(it.ListShown())
		done, same = "placed: "+name+" "+where, "unchanged: "+name+" is already "+where
	case workItemAssign:
		to := workItemMember(ask, board)
		set, done, same = inv.assignment(ask, board, it, to)
		more = workItemSharedLines(ask, board)
		if set != nil && ask.to != "" && !ask.mine {
			res.given = append(res.given, given{to: to, named: ask.to, items: []*workitem.Item{it}})
		}
	case workItemTag:
		if !slices.Equal(ask.tags, it.Tags) {
			set = &workitem.Fields{Tags: &ask.tags}
		}
		if len(ask.tags) == 0 {
			done, same = "tags removed: "+name, "unchanged: "+name+" has no tags"
		} else {
			done, same = "tagged: "+name+": "+workItemNames(ask.tags), "unchanged: "+name+" already carries "+workItemNames(ask.tags)
		}
	case workItemUrgent:
		var err error
		if set, done, same, more, err = workItemUrgentAsked(ask, board, it, name); err != nil {
			return nil, err
		}
	case workItemOntoIt:
		var err error
		if set, done, same, more, err = workItemOntoAsked(ask, board, it, name); err != nil {
			return nil, err
		}
	case workItemComment:
		comment = ask.comment
		done = "commented: " + name
		self := selfOn(board, who)
		if ask.answers {
			if note.Answers = it.NotesFor(self); len(note.Answers) == 0 {
				more = append(more, "no comment for you stood here that is not answered, so this one is a comment like any other")
			}
		}
		if ask.noteFor != "" {
			to, own, err := inv.noteFor(ask, board, who)
			if err != nil {
				return nil, err
			}
			name := to.Label
			if p := board.Person(to.ID); p != nil {
				name = p.Name
			}
			note.For, res.NoteFor = to, &workItemNoteResult{For: name, ForID: to.ID, Own: own}
		}
		if !ask.answers {
			if line := noteStanding(it, self); line != "" {
				more = append(more, line)
			}
		}
	case workItemClose, workItemLater, workItemReopen:
		set, done, same = workItemEndAsked(ask, board, it, name)
		if comment = ask.comment; comment != "" && set == nil {
			word := ask.state
			if word == workitem.StateLater {
				word = "put off"
			}
			done = "commented: " + name + ", which is already " + word
		}
	case workItemWaits:
		waits, err := workItemWaitsAsked(ask, board, it)
		if err != nil {
			return nil, err
		}
		// What it waits on by a decision is said anew with the rest.
		waited := it.WaitsSaid()
		if !slices.EqualFunc(waits, waited, workitem.Wait.Same) {
			set = &workitem.Fields{WaitsOn: &waits}
			giveWaits(res, board, it, waits, ask.from)
		}
		words := workItemWaitWords(workItemWaitsOf(board, it.Waiting(waits)))
		if words == "" {
			words = "waits on nothing"
		}
		var gone, over, out []string
		for _, w := range waited {
			if !slices.ContainsFunc(waits, w.Same) {
				gone = append(gone, workItemWaitName(board, w))
			}
		}
		for _, w := range waits {
			if on := board.ByID(w.Item); on != nil && board.Stands(on) == workitem.StateDone {
				over = append(over, itoa(on.Number))
			}
			if r := board.Release(w.Release); r != nil && r.Out() && !r.Dropped {
				out = append(out, releaseCited(board, r.ID))
			}
		}
		done, same = "waits: "+name+" "+words, "unchanged: "+name+" "+words
		if len(gone) > 0 {
			more = append(more, "no longer waited on: "+strings.Join(gone, ", "))
		}
		if len(over) > 0 {
			more = append(more, "done already, so that wait is over: "+strings.Join(over, ", "))
		}
		if len(out) > 0 {
			more = append(more, "out already, so that wait is over: "+strings.Join(out, ", "))
		}
		if it.Ended() && len(waits) > 0 {
			more = append(more, itoa(it.Number)+" is "+workItemEndedWord(it)+": what ended waits on nothing until it is reopened")
		}
	}
	if set == nil && comment == "" {
		res.Item, res.Stands = it, board.Stands(it)
		// Open already, and yet not on the lists: what would take it up.
		if way := workItemWayOn(board, it); way != "" && (ask.verb == workItemReopen || ask.verb == workItemMove && res.Stands == workitem.StateLater) {
			more = append(more, way)
		}
		return append([]string{same}, more...), nil
	}
	if ask.decided != "" {
		c := &boardCall{inv: inv, store: store, board: board, who: who, res: &projectResult{}}
		if err := c.follows(ask.decided); err != nil {
			return nil, err
		}
		store = c.store
	}
	before := workItemStandings(board)
	note.Text = comment
	if err := store.ChangeNote(it, set, note, who); err != nil {
		return nil, workItemWriteError(err)
	}
	res.Changed, res.Shorter = true, shorter
	was := it
	// The item as the folder holds it now — this change and any that
	// arrived while the command ran — read alone, not with the board.
	if after, err := board.ReadItem(store.Folder, it.ID); err == nil && after != nil {
		it = after
		board.Has(it)
	}
	res.Item, res.Stands = it, board.Stands(it)
	if ask.verb == workItemEdit {
		more = append(more, workItemBesideLines(board, it)...)
	}
	if res.Stands == workitem.StateLater {
		done = strings.TrimSuffix(done, workItemTakenUp)
	}
	return append(append([]string{done}, more...), workItemAfter(board, was, it, before)...), nil
}

// workItemTakenUp ends the line of a move that took up what was put off.
const workItemTakenUp = ", and no longer put off"

func ptrTo[T any](v T) *T { return &v }

// workItemWaitName is one thing a work item waited on.
func workItemWaitName(board *workitem.Board, w workitem.Wait) string {
	if w.Member != "" {
		return labelLine(w.Member)
	}
	if w.Release != "" {
		return releaseCited(board, w.Release)
	}
	if on := board.ByID(w.Item); on != nil {
		return itoa(on.Number)
	}
	return "a work item this machine does not have"
}

// workItemPlaceAsked is the place `place` asks for, in the list the work
// item is in; nil when it stands there already.
func workItemPlaceAsked(ask *workItemAsk, board *workitem.Board, it *workitem.Item) (*workitem.Place, error) {
	if it.IsRoadmap() {
		return nil, &protocol.Error{Code: protocol.CodeInvalidInput, Message: itoa(it.Number) + " is a roadmap item: brigade roadmap order <roadmap item>… orders the roadmap", Details: map[string]string{"field": "number", "reason": ReasonIsRoadmapItem}}
	}
	spot := workitem.Spot{Top: ask.where == "top", Bottom: ask.where == "bottom"}
	if !ask.beside.isNone() {
		other, err := workItemOf(board, ask.beside)
		if err != nil {
			return nil, err
		}
		refuse := func(why string) error {
			return &protocol.Error{Code: protocol.CodeInvalidInput, Message: why, Details: map[string]string{"field": "beside", "reason": ReasonNotInList}}
		}
		switch {
		case other.ID == it.ID:
			return nil, refuse("a work item cannot be placed beside itself: name another one of its list")
		case other.IsRoadmap():
			return nil, refuse(itoa(other.Number) + " is a roadmap item, which stands in no list's order: name a work item")
		case other.List != it.List:
			return nil, refuse(itoa(other.Number) + " is in " + workItemText(other.ListShown()) + " and " + itoa(it.Number) + " in " + workItemText(it.ListShown()) + ": a work item is placed within its list, so move it there first, with brigade work-item move")
		case ask.where == "before":
			spot.Before = other.ID
		default:
			spot.After = other.ID
		}
	}
	place, err := board.Placed(it, it.List, spot)
	if errors.Is(err, workitem.ErrNoRoom) {
		message := "there is no room left at that spot, where so many work items were put; nothing was changed"
		if other := board.Crowded(it, it.List, spot); other != nil {
			message += ": place " + itoa(other.Number) + " elsewhere in the list and then back where it is now, which makes room, and then this one"
		}
		return nil, &protocol.Error{Code: protocol.CodeConflict, Message: message, Details: map[string]string{"reason": ReasonNoRoom}}
	}
	if err != nil {
		return nil, workItemWriteError(err)
	}
	return place, nil
}

// workItemMember is whom --to or --mine names on the board: the label with
// the id of the one person who goes by it, or this session's own; the
// label alone where nobody does or several do.
func workItemMember(ask *workItemAsk, board *workitem.Board) workitem.Member {
	to := workitem.Member{ID: ask.toID, Label: ask.to}
	if ids := board.Called(ask.to); to.ID == "" && !ask.mine && len(ids) == 1 {
		to.ID = ids[0]
	}
	who := board.Person(to.ID)
	if who == nil {
		return to
	}
	to.ID = who.ID
	// A label the person went by before is written as the one of now, which
	// is what an older plugin of theirs looks for, and so is one in place of
	// the name they were given.
	now := who.Label()
	if !ask.mine && slices.ContainsFunc(who.Labels, func(l workitem.PersonLabel) bool { return workitem.SameMember(l.Label, now) }) {
		to.Label = now
	}
	return to
}

// shownName is the name a member was given, or the label the command was
// told.
func shownName(board *workitem.Board, m workitem.Member) string {
	if who := board.Person(m.ID); who != nil && who.Named != nil {
		return who.Name
	}
	return m.Label
}

// assigns reports whether assigning the work item to that member changes
// whose it is.
func (inv Invocation) assigns(it *workitem.Item, to workitem.Member, ask *workItemAsk, board *workitem.Board) bool {
	switch {
	case to.ID != "":
		// A label alone becomes the person it is given to.
		return it.AssigneeID != to.ID
	case to.Label == "":
		return !it.Unassigned()
	case !workitem.SameMember(to.Label, it.Assignee):
		return true
	case it.AssigneeID == "" || !ask.mine && len(board.Called(to.Label)) == 0:
		return false
	default:
		// It is one person's of that name, and the label alone may not be.
		return board.Means(to.Label, inv.Deps.now()) != it.AssigneeID
	}
}

// workItemSharedLines says that --to names several people, so that the
// label was written with nobody's id.
func workItemSharedLines(ask *workItemAsk, board *workitem.Board) []string {
	n := len(board.Called(ask.to))
	if ask.mine || n < 2 {
		return nil
	}
	return []string{"note: " + itoa(n) + " people go by " + labelLine(ask.to) + ": the work item carries the name alone, and each of them finds it as theirs"}
}

// addWorkItem is `add`: a new work item in the list --list names, the
// board's first when it names none.
func (inv Invocation) addWorkItem(ask *workItemAsk, store workitem.Store, board *workitem.Board, who workitem.Author, res *workItemResult) ([]string, error) {
	// With no list named: the board's first that the listing shows, so a
	// new work item is not born out of sight (work item 269); the first
	// of all when the team hid every one.
	list := board.Lists[0]
	if i := slices.IndexFunc(board.Lists, func(l workitem.List) bool { return !l.Hidden }); i >= 0 {
		list = board.Lists[i]
	}
	if ask.list != "" {
		var err error
		if list, err = workItemListNamed(board, ask.list); err != nil {
			return nil, err
		}
	}
	set := workitem.Fields{Title: &ask.title, List: &list.Key}
	if ask.description != "" {
		set.Description = &ask.description
	}
	if ask.to != "" {
		to := workItemMember(ask, board)
		set.Assignee = &to.Label
		if to.ID != "" {
			set.AssigneeID = &to.ID
		}
	}
	if len(ask.tags) > 0 {
		set.Tags = &ask.tags
	}
	c := &boardCall{inv: inv, store: store, board: board, who: who, res: &projectResult{}}
	in := ""
	if ask.project != "" {
		p, err := c.named(ask.project)
		if err != nil {
			return nil, err
		}
		set.Project, in = &p.ID, ", in the project "+workItemText(p.Name)
	}
	if ask.onto != "" {
		to, err := workItemOnto(board, ask.onto)
		if err != nil {
			return nil, err
		}
		set.GoesTo = to
	}
	id, err := store.Add(board, set, who)
	if err != nil {
		return nil, workItemWriteError(err)
	}
	it, err := board.ReadItem(store.Folder, id)
	if err != nil || it == nil {
		return nil, &protocol.Error{Code: protocol.CodeInternal, Message: "the work item was written and could not be read back"}
	}
	res.Item, res.Changed = it, true
	line := "added: " + itoa(it.Number) + " " + strconv.Quote(workItemText(it.Title)) + " in " + workItemText(list.Name)
	if list.Hidden {
		line += " (a hidden list: brigade work-item list leaves it out, --all shows it)"
	}
	if it.Assignee != "" {
		line += ", assigned to " + labelLine(it.Assignee)
		if !ask.mine {
			res.given = append(res.given, given{to: workItemMember(ask, board), named: ask.to, items: []*workitem.Item{it}})
		}
	}
	lines := slices.Concat(c.notes, []string{line + in})
	if words := ontoWords(it); words != "" {
		lines = append(lines, words)
		if !it.GoesTo.OnlyHere() {
			lines = append(lines, ontoLater(it.GoesTo, len(it.Files))...)
		}
	}
	return append(lines, workItemSharedLines(ask, board)...), nil
}

// listWorkItems is `list`: the open work items — or, with --closed, the
// closed ones — that pass the filters, as one table in the order of the
// board's lists, each list in its own order (workitem.Item.Standing: by
// number, but for the ones somebody placed); and one line that counts every list of
// the board, so an empty list is still seen. A work item in a list the
// board no longer has follows the board's, under its list's key.
//
// A hidden list's open work items are left out (work item 269) unless
// the call asks for every list (--all) or for one by name (--list); a
// closed listing shows the closed work items of every list. They are
// never left out silently: the line of counts names each hidden list it
// left out with its count — and, under a filter, how many of them the
// filter matches — and says what shows them, because the reader is often
// a session that would otherwise answer "there is none" from part of
// the board.
func listWorkItems(ask *workItemAsk, board *workitem.Board, res *workItemResult) ([]string, error) {
	only := ""
	if ask.list != "" {
		list, err := workItemListNamed(board, ask.list)
		if err != nil {
			return nil, err
		}
		only = list.Key
	}
	// leftOut[i] is whether this listing leaves the board's i-th list out;
	// withheld[i] how many of its work items the filters match.
	leftOut := make([]bool, len(board.Lists)+1)
	for i, l := range board.Lists {
		leftOut[i] = l.Hidden && !ask.all && !ask.closed && !ask.later && !ask.waiting && only == ""
	}
	withheld := make([]int, len(board.Lists))
	isThere, err := workItemThere(board, ask.onto)
	if err != nil {
		return nil, err
	}
	filtered := ask.nobody || ask.to != "" || ask.tag != "" || ask.urgent || ask.onto != ""
	rank := func(key string) int {
		if i := slices.IndexFunc(board.Lists, func(l workitem.List) bool { return l.Key == key }); i >= 0 {
			return i
		}
		return len(board.Lists)
	}
	var shown []*workitem.Item
	counts := make([]int, len(board.Lists))
	elsewhere := map[string]int{}
	for _, it := range board.Items {
		stands := board.Stands(it)
		if board.OffBoard(it) != ask.closed || ask.later && stands != workitem.StateLater || ask.waiting && len(board.Waits(it)) == 0 {
			continue
		}
		// passes is whether the listing's own filters take the item.
		passes := (only == "" || it.List == only) &&
			(!ask.nobody || it.Unassigned()) &&
			(!ask.urgent || board.Urgent(it)) &&
			(ask.to == "" || board.AssignedTo(it, workitem.Member{ID: ask.toID, Label: ask.to, Typed: !ask.mine})) &&
			(ask.tag == "" || slices.ContainsFunc(it.Tags, func(l string) bool { return strings.EqualFold(l, ask.tag) })) &&
			isThere(it)
		if it.IsRoadmap() {
			// A work item of another kind: the roadmap shows it, whatever
			// list it is in, and a listing of work says how many of them
			// its filters take.
			if passes {
				res.RoadmapItems++
			}
			continue
		}
		at := rank(it.List)
		// What is put off is no part of the board's lists. A hidden list says
		// for itself what it holds.
		if stands == workitem.StateLater && !ask.later && !ask.all && !ask.waiting && (at == len(board.Lists) || !board.Lists[at].Hidden) {
			if passes {
				res.LaterItems++
			}
			continue
		}
		if at < len(counts) {
			counts[at]++
		} else {
			elsewhere[it.List]++
		}
		switch {
		case !passes:
		case leftOut[at]:
			withheld[at]++
		default:
			shown = append(shown, it)
		}
	}
	slices.SortFunc(shown, workItemOrder(rank))
	res.Lists, res.Items = board.Lists, make([]workItemRow, 0, len(shown))
	head := []string{"LIST", "NUMBER", "TITLE", "ASSIGNED", "TAGS"}
	if ask.closed {
		head = slices.Insert(head, 2, "ENDED")
	}
	// What Jira calls them, where any of these is from there.
	hasKeys := slices.ContainsFunc(shown, func(it *workitem.Item) bool { return keyOf(it) != "" })
	if hasKeys {
		head = slices.Insert(head, 2, "KEY")
	}
	rows := [][]string{head}
	waits := map[int]string{}
	for _, it := range shown {
		under := 0
		if r := board.RoadmapOf(it); r != nil && !r.Ended() {
			under = r.Number
		}
		res.Items = append(res.Items, workItemRowOf(board, it, under))
		assigned, tags := "-", "-"
		if it.Assignee != "" {
			assigned = labelLine(it.Assignee)
		}
		if len(it.Tags) > 0 {
			tags = workItemNames(it.Tags)
		}
		// A list's name; its key for a list the board no longer has.
		row := []string{workItemText(it.ListShown()), itoa(it.Number), protocol.TruncateRunes(workItemText(it.Title), workItemTitleCell), assigned, tags}
		if ask.closed {
			how := board.Stands(it)
			if how == workitem.StateEnded {
				how = "not said how"
			}
			row = slices.Insert(row, 2, how)
		}
		if hasKeys {
			row = slices.Insert(row, 2, cmp.Or(workItemText(keyOf(it)), "-"))
		}
		rows = append(rows, row)
		words := workItemWaitWords(workItemWaitsOf(board, it))
		if off := workItemStandsWords(board, it); ask.all && !ask.later && board.Stands(it) == workitem.StateLater {
			// The one listing where what is put off stands among the rest.
			words = strings.TrimSuffix(off+"; "+words, "; ")
		}
		if left := releaseLeft(board, it); left != "" && !ask.closed {
			words = strings.TrimPrefix(words+"; "+left, "; ")
		}
		if on := completeOn(board, it); on != "" {
			words = strings.TrimSuffix("complete "+workitem.InTool(on)+"; "+words, "; ")
		}
		if board.Urgent(it) {
			words = strings.TrimSuffix("urgent; "+words, "; ")
		}
		if words != "" {
			waits[len(rows)-1] = words
		}
	}
	kind := "open"
	switch {
	case ask.closed:
		kind = "closed"
	case ask.later:
		kind = "later"
	case ask.waiting:
		kind = "waiting"
	}
	// The lists this listing counted in, and the hidden ones it left out:
	// each with its work items of this kind and, under a filter, how many
	// of them the filter matches — what --all would add.
	tally := make([]string, 0, len(board.Lists))
	var hidden []string
	kept := 0
	for i, l := range board.Lists {
		if !leftOut[i] {
			tally = append(tally, workItemText(l.Name)+" ("+itoa(counts[i])+")")
			continue
		}
		count := workItemText(l.Name) + " (" + itoa(counts[i])
		if filtered {
			count += ", " + itoa(withheld[i]) + " matching"
		}
		hidden = append(hidden, count+")")
		kept += withheld[i]
		res.NotShown = append(res.NotShown, workItemNotShown{List: l.Key, ListName: l.Name, Items: counts[i], Matching: withheld[i]})
	}
	var out []string
	if len(shown) == 0 {
		none := "no " + kind + " work items match"
		if only == "" && !filtered {
			none = "no " + kind + " work items"
		}
		if kept > 0 {
			none += " in the lists shown"
		}
		out = append(out, none)
	} else {
		for i, row := range padTable(rows) {
			out = append(out, tableRow(row))
			if waits[i] != "" {
				out = append(out, "  ↳ "+waits[i])
			}
		}
	}
	line := kind + " by list: " + strings.Join(tally, ", ")
	if len(tally) == 0 {
		line = kind + " by list: every list is hidden"
	}
	if len(elsewhere) > 0 {
		var names []string
		for l := range elsewhere {
			names = append(names, l)
		}
		slices.Sort(names)
		var others []string
		for _, l := range names {
			others = append(others, workItemText(l)+" ("+itoa(elsewhere[l])+")")
		}
		line += "; in lists the board no longer has: " + strings.Join(others, ", ")
	}
	if len(hidden) > 0 {
		line += "; not shown: " + strings.Join(hidden, ", ") + "; --all shows them"
	}
	if res.LaterItems > 0 {
		line += "; later: " + itoa(res.LaterItems) + " (--later shows them)"
	}
	switch {
	case res.RoadmapItems > 0 && ask.closed:
		line += "; closed roadmap items: " + itoa(res.RoadmapItems) + " (brigade roadmap names them)"
	case res.RoadmapItems > 0:
		line += "; roadmap items, which are no work to pick up: " + itoa(res.RoadmapItems) + " (brigade roadmap shows them)"
	}
	return append(out, line), nil
}

// workItemOrder is the order of a listing of the whole board: by list, as
// rank has them, then as each list stands.
func workItemOrder(rank func(key string) int) func(x, y *workitem.Item) int {
	return func(x, y *workitem.Item) int {
		if by := cmp.Or(cmp.Compare(rank(x.List), rank(y.List)), strings.Compare(x.List, y.List)); by != 0 {
			return by
		}
		return strings.Compare(x.Standing(), y.Standing())
	}
}

// workItemStamp is how a time reads in `show`.
const workItemStamp = "2006-01-02 15:04 UTC"

// showWorkItem is `show`: the work item whole — its fields, its
// description as written, its comments and its history.
func showWorkItem(it *workitem.Item, board *workitem.Board) []string {
	out := []string{"work item " + itoa(it.Number) + ": " + workItemText(it.Title)}
	if it.IsRoadmap() {
		// A work item of another kind (work item 404): the same fields, and
		// the work items under it.
		out[0] = "roadmap item " + itoa(it.Number) + ": " + workItemText(it.Title)
	}
	// The list's name and its key, which is what stays when the name
	// changes; the key alone for a list the board no longer has.
	state := it.List + " (no longer one of the board's lists)"
	if it.ListName != "" {
		state = workItemText(it.ListName) + " (" + it.List + ")"
	}
	if words := workItemStandsWords(board, it); words != "" {
		state += ", " + words
	}
	if it.IsRoadmap() {
		out = append(out, "on the roadmap: "+roadmapPartWords(board, it))
	} else {
		out = append(out, "list: "+state)
	}
	if board.Urgent(it) {
		out = append(out, "urgent: yes")
	}
	if words := ontoWords(it); words != "" {
		out = append(out, words)
	}
	if it.Decided != nil {
		out = append(out, "by decision "+(&boardCall{board: board, res: &projectResult{}}).because(it.Decided))
	}
	if words := workItemWaitWords(workItemWaitsOf(board, it)); words != "" {
		out = append(out, "waits: "+words)
	}
	var waiters []string
	for _, w := range board.Items {
		if slices.ContainsFunc(board.Waits(w), func(on workitem.Wait) bool { return on.Item == it.ID }) {
			waiters = append(waiters, itoa(w.Number))
		}
	}
	if len(waiters) > 0 {
		out = append(out, "waited on by: "+strings.Join(waiters, ", "))
	}
	if it.Assignee != "" {
		out = append(out, "assigned: "+assignedLine(board, it))
	} else {
		out = append(out, "assigned: nobody")
	}
	if len(it.Tags) > 0 {
		out = append(out, "tags: "+workItemNames(it.Tags))
	}
	if r := board.RoadmapOf(it); r != nil {
		under := "roadmap: under " + itoa(r.Number) + " " + strconv.Quote(workItemText(r.Title))
		if words := workItemStandsWords(board, r); words != "" {
			under += " (" + words + ")"
		}
		out = append(out, under)
	}
	if it.IsRoadmap() {
		carries := board.Under(it.ID)
		line := "roadmap: no work items under it (brigade roadmap put <work item> " + itoa(it.Number) + " puts one)"
		if len(carries) > 0 {
			line = "roadmap: of the work items under it, " + workItemCountsOf(board, carries).words()
		}
		out = append(out, line)
		for _, w := range carries {
			state := workItemText(w.ListShown())
			if words := workItemStandsWords(board, w); words != "" {
				state += ", " + words
			}
			if board.Urgent(w) {
				state += ", urgent"
			}
			out = append(out, "  "+itoa(w.Number)+" ("+state+") "+protocol.TruncateRunes(workItemText(w.Title), workItemTitleCell))
		}
	}
	out = append(out, elsewhereLines(board, board.Cards(), it)...)
	out = append(out, "created: "+it.CreatedAt.UTC().Format(workItemStamp)+workItemBy(board, it.CreatedBy, it.CreatedByID, "", it.CreatedTheirs))
	out = append(out, "updated: "+it.UpdatedAt.UTC().Format(workItemStamp))
	if it.Description != "" {
		out = append(out, "", "description:")
		out = append(out, workItemBlock(it.Description)...)
	}
	out = append(out, addedLines(board, it)...)
	if beside := workItemBesideLines(board, it); len(beside) > 0 {
		out = append(append(out, ""), beside...)
	}
	out = append(out, fileLines(board, it)...)
	if len(it.Comments) > 0 {
		out = append(out, "", "comments:")
		out = append(out, commentLines(board, it.Comments)...)
	}
	out = append(out, "", "history:")
	for _, e := range it.History {
		out = append(out, historyLine(board, e))
	}
	return out
}

// showWorkItemDescription is `show --description`: the title, a blank
// line and the description, as written and with no indent, which is the
// form `edit` reads, so a description is edited from the whole of it and
// one that was replaced is sent to `edit` again. With --earlier it is the
// description as it was that many changes of it ago, under the title the
// work item has now: the board shows a work item's latest description
// and its folder keeps every change (work item 390). Nothing else is
// printed, so no line of the work item's own stands beside a teammate's
// text for it to imitate.
func (inv Invocation) showWorkItemDescription(ask *workItemAsk, store workitem.Store, board *workitem.Board, it *workitem.Item, res *workItemResult) ([]string, error) {
	had, err := board.ReadDescriptions(store.Folder, it.ID)
	if err != nil {
		return nil, workItemReadError(inv, err)
	}
	earlier := max(len(had)-1, 0)
	if ask.earlier > earlier {
		msg := "work item " + itoa(it.Number) + " has had no description but the one it has now"
		switch {
		case len(had) == 0:
			msg = "work item " + itoa(it.Number) + " has never had a description"
		case earlier == 1:
			msg = "work item " + itoa(it.Number) + " has had one description before the one it has now: --earlier 1"
		case earlier > 1:
			msg = "work item " + itoa(it.Number) + " has had " + itoa(earlier) + " descriptions before the one it has now: --earlier 1, the latest of them, to --earlier " + itoa(earlier) + ", the first"
		}
		return nil, &protocol.Error{Code: protocol.CodeNotFound, Message: msg, Details: map[string]string{"field": "earlier", "reason": ReasonNoEarlierDescription}}
	}
	d := &workItemDescription{Earlier: ask.earlier, EarlierCount: earlier}
	if len(had) > 0 {
		rev := had[len(had)-1-ask.earlier]
		d.At, d.By, d.Session, d.Text = rev.At, rev.By, rev.Session, rev.Text
	}
	res.Description = d
	out := []string{workItemText(it.Title)}
	if d.Text != "" {
		out = append(out, "")
		out = append(out, strings.Split(protocol.Sanitize(d.Text), "\n")...)
	}
	// On stderr, so that what is piped to edit is the text alone.
	if inv.Err != nil {
		_, _ = io.WriteString(inv.Err, "version: "+workItemVersion(it)+" (brigade work-item edit "+itoa(it.Number)+" --over "+workItemVersion(it)+" writes only while the title and the description of now still stand)\n")
		for _, line := range workItemBesideLines(board, it) {
			_, _ = io.WriteString(inv.Err, line+"\n")
		}
	}
	return out, nil
}

// workItemBy names a change's writer after its time: ` by <label>
// (session <name>)`, either part left out when it is empty.
func workItemBy(board *workitem.Board, member, id, session string, theirs *workitem.Theirs) string {
	return byLine(labelLine(member), board.NotConfirmed(member, id, theirs), session)
}

// byLine is workItemBy for a member who is cleaned already. What is said of
// somebody whom the owner has not confirmed stands in one bracket with the session.
func byLine(member string, isUnsure bool, session string) string {
	var beside []string
	if member != "" && isUnsure {
		beside = append(beside, notConfirmed)
	}
	if session = nameLine(session); session != "" {
		beside = append(beside, "session "+session)
	}
	switch said := strings.Join(beside, ", "); {
	case member != "" && said != "":
		return " by " + member + " (" + said + ")"
	case member != "":
		return " by " + member
	case said != "":
		return " by " + said
	}
	return ""
}

// workItemBlock is a description's or a comment's lines for the human
// form, each indented four spaces: the indent is the layout's, so a line
// of a teammate's text can never stand where a field's label would.
func workItemBlock(text string) []string {
	lines := strings.Split(protocol.Sanitize(text), "\n")
	for i, l := range lines {
		lines[i] = strings.TrimRight("    "+strings.ReplaceAll(l, "\t", "    "), " ")
	}
	return lines
}

// workItemText is a title, a list's name or a history line on one
// sanitised line of the human form.
func workItemText(s string) string { return oneLine(protocol.Sanitize(s)) }

// workItemListTable is the board's lists for the human form: each list's
// key, which never changes, the name the team calls it by, and whether
// the default listing shows it.
func workItemListTable(lists []workitem.List) []string {
	rows := [][]string{{"KEY", "NAME", "SHOWN"}}
	for _, l := range lists {
		shown := "yes"
		if l.Hidden {
			shown = "no"
		}
		rows = append(rows, []string{l.Key, workItemText(l.Name), shown})
	}
	out := make([]string, 0, len(rows))
	for _, row := range padTable(rows) {
		out = append(out, tableRow(row))
	}
	return out
}

// workItemListNames joins the lists' names for a refusal.
func workItemListNames(lists []workitem.List) string {
	out := make([]string, 0, len(lists))
	for _, l := range lists {
		out = append(out, workItemText(l.Name))
	}
	return strings.Join(out, ", ")
}

// workItemNames joins tags for the human form.
func workItemNames(names []string) string {
	out := make([]string, 0, len(names))
	for _, n := range names {
		out = append(out, workItemText(n))
	}
	return strings.Join(out, ", ")
}

// workItemByNumber is the work item the number names: `not_found` when
// none does, `conflict` when two still do — a clash this call could not
// repair.
func workItemByNumber(board *workitem.Board, number int) (*workitem.Item, error) {
	found := board.ByNumber(number)
	switch len(found) {
	case 0:
		msg := "the board has no work item " + itoa(number) + ": " + workItemListHint
		// A number a work item carried on its way to another, which none
		// has now: say where it went.
		had := board.Formerly(number)
		went := make([]string, 0, workItemFormerlyShown)
		for _, it := range had[:min(len(had), workItemFormerlyShown)] {
			went = append(went, strconv.Quote(workItemText(it.Title))+" had that number and is "+itoa(it.Number))
		}
		for _, it := range board.NumberedThere(number) {
			if len(went) < workItemThereShown && !slices.Contains(had, it) {
				went = append(went, strconv.Quote(workItemText(it.Title))+" is "+numberThere(it.Elsewhere.Key, number, it.Elsewhere.Tool)+" and "+itoa(it.Number)+" here")
			}
		}
		if len(went) > 0 {
			msg = "the board has no work item " + itoa(number) + " now: " + strings.Join(went, "; ") + " (" + workItemListHint + ")"
		}
		return nil, noSuchWorkItem(msg)
	case 1:
		return found[0], nil
	}
	return nil, &protocol.Error{
		Code:    protocol.CodeConflict,
		Message: itoa(len(found)) + " work items carry the number " + itoa(number) + ", taken on two machines at the same moment, and giving one of them another number failed just now; run this again",
		Details: map[string]string{"reason": ReasonNumberTakenTwice},
	}
}

// workItemListNamed is the board's list the caller named, by its key or
// by its name, or the `invalid_input` refusal that names the lists there
// are: a list is made by `lists`, never by a typing slip in a move.
func workItemListNamed(board *workitem.Board, name string) (workitem.List, error) {
	if list, ok := board.List(name); ok {
		return list, nil
	}
	return workitem.List{}, workItemNoSuchList(board)
}

// workItemNoSuchList is the `invalid_input` refusal of a list the board
// does not have, which names the ones it has.
func workItemNoSuchList(board *workitem.Board) *protocol.Error {
	return &protocol.Error{
		Code:    protocol.CodeInvalidInput,
		Message: "the board has no list by that name or key; its lists are: " + workItemListNames(board.Lists) + " (brigade work-item lists shows their keys)",
		Details: map[string]string{"field": "list", "reason": ReasonNoSuchList},
	}
}

// workItemListNotEmpty is the `invalid_input` refusal of lists that leave
// out one that is not empty: which, and how many of which kind are in it. No
// listing shows a roadmap item in a list, so it is called what it is.
func workItemListNotEmpty(held []workitem.Dropped) *protocol.Error {
	names := make([]string, 0, len(held))
	keys := make([]string, 0, len(held))
	for _, l := range held {
		var in []string
		for _, kind := range []struct {
			count int
			word  string
		}{{l.Open, "open work item"}, {l.Roadmap, "open roadmap item"}} {
			switch kind.count {
			case 0:
			case 1:
				in = append(in, "1 "+kind.word)
			default:
				in = append(in, itoa(kind.count)+" "+kind.word+"s")
			}
		}
		names = append(names, l.Key+" ("+strconv.Quote(workItemText(l.Name))+") with "+strings.Join(in, " and "))
		keys = append(keys, l.Key)
	}
	return &protocol.Error{
		Code: protocol.CodeInvalidInput,
		Message: "the board's lists would be without " + strings.Join(names, ", ") + ": nothing was changed. " +
			"What is in a list stays in it when the list is dropped, off the board's lists; such a list is dropped only when --drop <list> names it",
		Details: map[string]string{"field": "lists", "reason": ReasonListNotEmpty, "lists": strings.Join(keys, ",")},
	}
}

// workItemListUnknown is the `unavailable` refusal of lists that leave some
// out while this machine holds a part of the board: whether open work is in
// them is not known here.
func workItemListUnknown(gone []workitem.List) *protocol.Error {
	return &protocol.Error{
		Code: protocol.CodeUnavailable,
		Message: "the board's lists would be without " + workItemListNames(gone) + ", and this machine does not have all of the board now, so it cannot say whether open work items are in them: nothing was changed. " +
			"Run the command again once the team's Brigade server can be reached, or name each such list with --drop <list>",
		Details: map[string]string{"field": "lists", "reason": ReasonBoardArriving},
	}
}

// workItemListsWere says what the lists were before set-lists: a fact, from
// which a mistake can be put back, and never a command to run next. A list
// whose name would find another one now is given with its key, and nothing is
// promised of one that neither finds.
func workItemListsWere(board *workitem.Board, were []workitem.List) string {
	names := make([]string, 0, len(were))
	var hidden []string
	back, words := true, "these names"
	for _, l := range were {
		name := strconv.Quote(workItemText(l.Name))
		ref, ok := board.Word(l, were)
		back = back && ok
		if ref != l.Name {
			name, words = l.Key+" (called "+name+")", "these names, and the key where one is given,"
		}
		if l.Hidden {
			// One that is still on the board is still hidden.
			if _, on := board.List(l.Key); !on {
				hidden = append(hidden, name)
			}
			name += " (hidden)"
		}
		names = append(names, name)
	}
	line := "the lists were, in this order: " + strings.Join(names, ", ")
	if !back {
		return line
	}
	line += ". set-lists with " + words + " puts them back"
	if len(hidden) > 0 {
		line += ", and hide-list hides " + strings.Join(hidden, ", ") + " again"
	}
	return line
}

// workItemWriteError is the failure of a change that could not be
// written: `conflict` for a work item, or a board, at one of its caps,
// else `internal`. Fixed text; an error's own words may carry a path.
func workItemWriteError(err error) *protocol.Error {
	if err == workitem.ErrFull { //nolint:errorlint // a sentinel returned as it is
		return &protocol.Error{
			Code:    protocol.CodeConflict,
			Message: "this work item, or the board, is at its limit and takes no further change: a work item holds " + itoa(workitem.MaxChanges) + " changes and a board " + itoa(workitem.MaxItems) + " work items",
			Details: map[string]string{"reason": ReasonBoardFull},
		}
	}
	return &protocol.Error{Code: protocol.CodeInternal, Message: "the change could not be written to the board folder"}
}

// workItemReadError is the failure of a board folder that could not be
// read: never an empty board, which would hand out numbers the board
// already has. Fixed text; the error's own words go to the log.
func workItemReadError(inv Invocation, err error) *protocol.Error {
	var perr *protocol.Error
	if errors.As(err, &perr) {
		return perr // a refusal of its own, the board that has not arrived
	}
	inv.logger().Warn("work-item: the board folder could not be read", log.Err(err))
	return &protocol.Error{Code: protocol.CodeInternal, Message: "the board folder could not be read; nothing was changed"}
}

// workItemWordError is textError for a text that travels on the command
// line — a list, a tag, a member — where "put the text on
// stdin" would send the caller the wrong way.
func workItemWordError(field, reason string, limit int) *protocol.Error {
	perr := textError(field, reason, limit)
	if reason == doing.ReasonEmpty {
		perr.Message = "the " + field + " is empty; name it on the command line"
	}
	return perr
}

// workItemAuthor is who this session's changes are by, read from this
// machine alone: the session's name from the map, and the member's label
// as the roster shows it — the label the membership was joined with, the
// team store's, else what the `label` option resolves to, as the watcher
// registers it. Either may be empty; a change then says less about its
// writer. Who the member is, by the id the team's server gave this session,
// is beside them: two members may have one label.
func (inv Invocation) workItemAuthor(m *sessionmap.ByPID) workitem.Author {
	who := workitem.Author{Session: protocol.OneLineName(m.SessionName), ID: m.PersonID, WaitingID: m.WaitingID}
	if b, err := teamstore.LoadBinding(m.ConfigDir, m.TeamKey); err == nil {
		who.Member = labelLine(b.HumanLabel)
	} else {
		inv.logger().Debug("work-item: team binding unreadable; the label is the option's", log.Err(err))
	}
	if who.Member != "" {
		return who
	}
	// The default label of a session, as its registration sends it:
	// account.Label, the same on every harness (ADR 0014).
	label, _, err := account.Label(m.LabelOption, inv.Environ)
	if err != nil {
		inv.logger().Debug("work-item: claude account email unavailable", log.Err(err))
	}
	who.Member = labelLine(label)
	return who
}

// workItemAsk reads one call's words — the verb, its arguments, its
// flags and, for the verbs that take a text, stdin — and cleans every
// one of them, before anything is resolved: a refused text spawns and
// reads nothing.
func (inv Invocation) workItemAsk(opts WorkItemOptions) (*workItemAsk, error) {
	if len(inv.Args) == 0 {
		return nil, usage(WorkItemUsage)
	}
	ask := &workItemAsk{
		verb: inv.Args[0], closed: opts.Closed, later: opts.Later, waiting: opts.Waiting, urgent: opts.Urgent, not: opts.Not, all: opts.All, mine: opts.Mine, nobody: opts.Nobody,
		noDescription: opts.NoDescription, over: valueOf(opts.Over), settle: valueOf(opts.Settle), versions: opts.Beside, alone: opts.Description || opts.Earlier != nil,
	}
	if opts.Earlier != nil {
		ask.earlier = *opts.Earlier
	}
	args := inv.Args[1:]
	secret := adapterkit.Getenv(inv.Environ, envMessagingToken)
	uses := func(flags ...string) error {
		// In the flags' own order, so the refusal names the same flag
		// every time.
		given := []struct {
			name string
			on   bool
		}{
			{"list", opts.List != ""}, {"to", opts.To != ""}, {"project", opts.Project != ""}, {"not", opts.Not}, {"release", len(opts.Releases) > 0}, {"mine", opts.Mine}, {"nobody", opts.Nobody},
			{"tag", opts.Tag != ""}, {"urgent", opts.Urgent}, {"closed", opts.Closed}, {"later", opts.Later}, {"waiting", opts.Waiting}, {"comment", opts.Comment}, {"all", opts.All}, {"out", opts.Out != ""}, {"no-open", opts.NoOpen},
			{"no-description", opts.NoDescription}, {"over", opts.Over != nil}, {"settle", opts.Settle != nil}, {"beside", opts.Beside}, {"description", opts.Description}, {"earlier", opts.Earlier != nil}, {"decided", opts.Decided != ""}, {"drop", len(opts.Drops) > 0},
			{"for", opts.For != nil}, {"answers", opts.Answers}, {"onto", opts.Onto != nil},
		}
		for _, g := range given {
			if g.on && !slices.Contains(flags, g.name) {
				return usage("work-item " + ask.verb + " takes no --" + g.name + "; " + WorkItemUsage)
			}
		}
		return nil
	}
	numbered := func(extra bool) error {
		if len(args) == 0 || (!extra && len(args) != 1) {
			return usage("work-item " + ask.verb + " names one work item by its number; " + WorkItemUsage)
		}
		n, err := workItemNamed(args[0])
		if err != nil {
			return err
		}
		ask.number, args = n, args[1:]
		return nil
	}
	assignee := func() error {
		count := 0
		for _, on := range []bool{opts.To != "", opts.Mine, opts.Nobody} {
			if on {
				count++
			}
		}
		if len(opts.Each) > 1 {
			return &protocol.Error{Code: protocol.CodeInvalidInput, Message: "only waits takes more than one --to: name one member", Details: map[string]string{"field": "to", "reason": ReasonOneAssignee}}
		}
		if count > 1 {
			return &protocol.Error{Code: protocol.CodeInvalidInput, Message: "--to, --mine and --nobody name an assignee three ways: give one", Details: map[string]string{"field": "to", "reason": ReasonOneAssignee}}
		}
		ask.assignee = count == 1
		if opts.To == "" {
			return nil
		}
		to, reason := workitem.CleanLine(opts.To, protocol.MaxHumanLabelChars, secret)
		if reason != "" {
			return workItemWordError("to", reason, protocol.MaxHumanLabelChars)
		}
		ask.to = protocol.SanitizeLabel(to)
		return nil
	}
	onto := func(name string) error {
		word, reason := workitem.CleanLine(name, workitem.MaxElsewhereName, secret)
		if reason != "" {
			return workItemWordError("board", reason, workitem.MaxElsewhereName)
		}
		ask.onto = word
		return nil
	}
	list := func() error {
		if opts.List == "" {
			return nil
		}
		name, reason := workitem.CleanLine(opts.List, workitem.MaxListChars, secret)
		if reason != "" {
			return workItemWordError("list", reason, workitem.MaxListChars)
		}
		ask.list = name
		return nil
	}

	switch ask.verb {
	case workItemList:
		if len(args) != 0 {
			return nil, usage("work-item list takes flags only; " + WorkItemUsage)
		}
		if err := cmp.Or(uses("list", "to", "mine", "nobody", "tag", "onto", "urgent", "closed", "later", "waiting", "all"), assignee(), list()); err != nil {
			return nil, err
		}
		if opts.Onto != nil {
			if err := onto(*opts.Onto); err != nil {
				return nil, err
			}
		}
		if opts.Closed && opts.Later || opts.Closed && opts.Waiting || opts.Later && opts.Waiting {
			return nil, usage("work-item list takes one of --closed, --later and --waiting; " + WorkItemUsage)
		}
		if strings.Contains(opts.Tag, ",") {
			// No tag holds a comma (work item 570), so a --tag with one would
			// find nothing and say nothing.
			return nil, &protocol.Error{Code: protocol.CodeInvalidInput, Message: "list --tag names one tag, and a tag holds no comma: name one, as --tag bug does", Details: map[string]string{"field": "tag", "reason": ReasonOneTag}}
		}
		if opts.Tag != "" {
			tag, reason := workitem.CleanLine(opts.Tag, workitem.MaxTagChars, secret)
			if reason != "" {
				return nil, workItemWordError("tag", reason, workitem.MaxTagChars)
			}
			ask.tag = tag
		}
	case workItemShow:
		if err := cmp.Or(uses("description", "earlier", "beside"), numbered(false)); err != nil {
			return nil, err
		}
		if ask.versions && ask.alone {
			return nil, usage("work-item show takes --beside alone: it prints the versions that stand beside the title and the description shown; " + WorkItemUsage)
		}
		if ask.earlier < 0 {
			return nil, usage("work-item show --earlier counts the changes of the description back from the one the work item has now, 1 or more; " + WorkItemUsage)
		}
	case workItemReopen:
		if err := cmp.Or(uses(), numbered(false)); err != nil {
			return nil, err
		}
		ask.state = workitem.StateOpen
	case workItemClose, workItemLater:
		if err := cmp.Or(uses("comment", "decided"), numbered(ask.verb == workItemClose)); err != nil {
			return nil, err
		}
		ask.state, ask.decided = workitem.StateLater, opts.Decided
		if ask.verb == workItemClose {
			if err := ask.endWords(args); err != nil {
				return nil, err
			}
		}
		if opts.Comment {
			var err error
			if ask.comment, err = inv.readWorkItemComment(secret); err != nil {
				return nil, err
			}
		}
	case workItemWaits:
		if err := cmp.Or(uses("to", "release"), numbered(true)); err != nil {
			return nil, err
		}
		ask.releases = opts.Releases
		members := opts.Each
		if len(members) == 0 && opts.To != "" {
			members = []string{opts.To}
		}
		if err := inv.readWaits(ask, args, members, secret); err != nil {
			return nil, err
		}
	case workItemAdd:
		if len(args) != 0 {
			return nil, usage("work-item add takes flags only: the title, a blank line and the description travel on stdin; " + WorkItemUsage)
		}
		if err := cmp.Or(uses("list", "to", "mine", "tag", "project", "onto"), assignee(), list()); err != nil {
			return nil, err
		}
		if opts.Onto != nil {
			if err := onto(*opts.Onto); err != nil {
				return nil, err
			}
		}
		tags, err := workItemTags([]string{opts.Tag}, secret)
		if err != nil {
			return nil, err
		}
		ask.tags, ask.project = tags, opts.Project
		if ask.title, ask.description, err = inv.readWorkItemText(secret); err != nil {
			return nil, err
		}
	case workItemEdit:
		if err := cmp.Or(uses("no-description", "over", "settle"), numbered(false)); err != nil {
			return nil, err
		}
		if opts.Over != nil && !workItemVersionPattern.MatchString(ask.over) {
			return nil, &protocol.Error{Code: protocol.CodeInvalidInput, Message: "--over takes the version that brigade work-item show <number> --description prints on stderr", Details: map[string]string{"field": "over", "reason": ReasonVersion}}
		}
		if opts.Settle != nil && !workItemVersionsPattern.MatchString(ask.settle) {
			return nil, &protocol.Error{Code: protocol.CodeInvalidInput, Message: "--settle takes the versions that brigade work-item show <number> --beside prints in its last line", Details: map[string]string{"field": "settle", "reason": ReasonVersion}}
		}
		if ask.over != "" && ask.settle != "" {
			return nil, usage("work-item edit takes --over or --settle, not both: --settle names every version it takes the place of; " + WorkItemUsage)
		}
		var err error
		if ask.title, ask.description, err = inv.readWorkItemText(secret); err != nil {
			return nil, err
		}
		if ask.noDescription && ask.description != "" {
			return nil, usage("work-item edit --no-description removes the description, so stdin carries the title alone: to replace the description, leave the flag out; " + WorkItemUsage)
		}
	case workItemMove:
		if err := cmp.Or(uses(), numbered(true)); err != nil {
			return nil, err
		}
		if len(args) == 0 {
			return nil, usage("work-item move names a work item by its number and then one of the board's lists; " + WorkItemUsage)
		}
		// The list's name is the rest of the words, so one of two words
		// needs no quoting.
		name, reason := workitem.CleanLine(strings.Join(args, " "), workitem.MaxListChars, secret)
		if reason != "" {
			return nil, workItemWordError("list", reason, workitem.MaxListChars)
		}
		ask.list = name
	case workItemPlace:
		if err := cmp.Or(uses(), numbered(true)); err != nil {
			return nil, err
		}
		words := 1
		if len(args) > 0 && (args[0] == "before" || args[0] == "after") {
			words = 2
		}
		if len(args) != words || words == 1 && !slices.Contains([]string{"top", "bottom", "none"}, args[0]) {
			return nil, usage("work-item place names a work item by its number and then where it goes in its list: top, bottom, before <number>, after <number>, or none, which is by its number again; " + WorkItemUsage)
		}
		ask.where = args[0]
		if words == 2 {
			var err error
			if ask.beside, err = workItemNamed(args[1]); err != nil {
				return nil, err
			}
		}
	case workItemAssign:
		if err := cmp.Or(uses("to", "mine", "nobody"), numbered(true), assignee()); err != nil {
			return nil, err
		}
		ask.numbers = []workItemRef{ask.number}
		for _, word := range args {
			n, err := workItemNamed(word)
			if err != nil {
				return nil, err
			}
			ask.numbers = append(ask.numbers, n)
		}
		if len(ask.numbers) > maxAssigned {
			return nil, &protocol.Error{Code: protocol.CodeInvalidInput, Message: "assign takes at most " + itoa(maxAssigned) + " work items at once; nothing was changed", Details: map[string]string{"field": "number", "reason": ReasonTooMany}}
		}
		if !ask.assignee {
			return nil, &protocol.Error{Code: protocol.CodeInvalidInput, Message: "name the assignee: --to <label>, --mine for this session's member, or --nobody", Details: map[string]string{"field": "to", "reason": ReasonAssigneeNeeded}}
		}
	case workItemTag:
		if err := cmp.Or(uses(), numbered(true)); err != nil {
			return nil, err
		}
		tags, err := workItemTags(args, secret)
		if err != nil {
			return nil, err
		}
		ask.tags = tags
	case workItemUrgent:
		if err := cmp.Or(uses("not"), numbered(false)); err != nil {
			return nil, err
		}
	case workItemOntoIt:
		if err := cmp.Or(uses(), numbered(true)); err != nil {
			return nil, err
		}
		if len(args) != 1 {
			return nil, usage("work-item onto names one work item by its number and one board in another tool, by its name in quotes or its id there, or none; " + WorkItemUsage)
		}
		if err := onto(args[0]); err != nil {
			return nil, err
		}
	case workItemRename:
		if err := uses(); err != nil {
			return nil, err
		}
		if len(args) != 2 {
			return nil, usage("work-item rename-list names one of the board's lists, by its key or its name, and then its new name, each as one word or in quotes; " + WorkItemUsage)
		}
		old, reason := workitem.CleanLine(args[0], workitem.MaxListChars, secret)
		if reason != "" {
			return nil, workItemWordError("list", reason, workitem.MaxListChars)
		}
		name, reason := workitem.CleanLine(args[1], workitem.MaxListChars, secret)
		if reason != "" {
			return nil, workItemWordError("name", reason, workitem.MaxListChars)
		}
		ask.list, ask.rename = old, name
	case workItemHide, workItemUnhide:
		if err := uses(); err != nil {
			return nil, err
		}
		if len(args) != 1 {
			return nil, usage("work-item " + ask.verb + " names one of the board's lists, by its key or its name, as one word or in quotes; " + WorkItemUsage)
		}
		name, reason := workitem.CleanLine(args[0], workitem.MaxListChars, secret)
		if reason != "" {
			return nil, workItemWordError("list", reason, workitem.MaxListChars)
		}
		ask.list = name
	case workItemPage:
		if len(args) != 0 {
			return nil, usage("work-item page takes flags only; " + WorkItemUsage)
		}
		if err := uses("out", "no-open"); err != nil {
			return nil, err
		}
		ask.noOpen = opts.NoOpen
		if opts.Out != "" {
			out := opts.Out
			if !filepath.IsAbs(out) {
				out = filepath.Join(inv.mustGetwd(), out)
			}
			ask.out = filepath.Clean(out)
		}
	case workItemComment:
		if err := cmp.Or(uses("for", "answers"), numbered(false)); err != nil {
			return nil, err
		}
		ask.answers = opts.Answers
		if opts.For != nil {
			to, reason := workitem.CleanLine(*opts.For, protocol.MaxHumanLabelChars, secret)
			if reason != "" {
				return nil, workItemWordError("for", reason, protocol.MaxHumanLabelChars)
			}
			ask.noteFor = protocol.SanitizeLabel(to)
		}
		var err error
		if ask.comment, err = inv.readWorkItemComment(secret); err != nil {
			return nil, err
		}
	case workItemLists:
		// It only reads, whatever comes after it (ADR 0076). set-lists is
		// named as what changes the board, not as what to run next.
		if len(args) > 0 {
			return nil, &protocol.Error{
				Code: protocol.CodeInvalidInput,
				Message: "lists shows the board's lists and takes no name: nothing was changed. brigade work-item lists shows them all, and brigade work-item list --list <list> the work items in one. " +
					"What changes them, for the whole team, is set-lists: it replaces all the board's lists by the ones it is given",
				Details: map[string]string{"field": "lists", "reason": ReasonListsTakesNoName},
			}
		}
		if err := uses(); err != nil {
			return nil, err
		}
	case workItemSet:
		if err := uses("drop"); err != nil {
			return nil, err
		}
		if len(args) == 0 {
			return nil, usage("work-item set-lists names every list the board is to have, in order; " + WorkItemUsage)
		}
		ask.drops = opts.Drops
		if len(args) > workitem.MaxLists {
			return nil, &protocol.Error{Code: protocol.CodeInvalidInput, Message: "a board has at most " + itoa(workitem.MaxLists) + " lists", Details: map[string]string{"field": "lists", "reason": ReasonTooMany}}
		}
		for _, a := range args {
			name, reason := workitem.CleanLine(a, workitem.MaxListChars, secret)
			if reason != "" {
				return nil, workItemWordError("list", reason, workitem.MaxListChars)
			}
			if slices.ContainsFunc(ask.lists, func(l string) bool { return strings.EqualFold(l, name) }) {
				return nil, &protocol.Error{Code: protocol.CodeInvalidInput, Message: "a list is named twice", Details: map[string]string{"field": "lists", "reason": ReasonDuplicate}}
			}
			ask.lists = append(ask.lists, name)
		}
	default:
		return nil, usage(WorkItemUsage)
	}
	return ask, nil
}

// workItemTags cleans a work item's tags: split at commas, so that
// `tag 12 "a, b"` and `add --tag a,b` both give two tags and no tag holds
// a comma (work item 570), each on one line within its cap, the empty
// ones dropped, none twice (compared without case), at most
// workitem.MaxTags. A word is held against a credential's shape whole,
// before it is split, and a word of commas alone names no tag and is
// refused, where an empty word is no tag at all. Never nil.
func workItemTags(words []string, secret string) ([]string, error) {
	tags := []string{}
	var pieces []string
	for _, w := range words {
		if strings.TrimSpace(w) == "" {
			continue
		}
		if doing.CarriesCredential(w, secret) {
			return nil, workItemWordError("tag", doing.ReasonSecretShaped, workitem.MaxTagChars)
		}
		split := workitem.SplitTags([]string{w})
		if !slices.ContainsFunc(split, func(p string) bool { return strings.TrimSpace(p) != "" }) {
			return nil, workItemWordError("tag", doing.ReasonEmpty, workitem.MaxTagChars)
		}
		pieces = append(pieces, split...)
	}
	for _, w := range pieces {
		if strings.TrimSpace(w) == "" {
			continue
		}
		tag, reason := workitem.CleanLine(w, workitem.MaxTagChars, secret)
		if reason != "" {
			return nil, workItemWordError("tag", reason, workitem.MaxTagChars)
		}
		if slices.ContainsFunc(tags, func(l string) bool { return strings.EqualFold(l, tag) }) {
			continue
		}
		if len(tags) == workitem.MaxTags {
			return nil, &protocol.Error{Code: protocol.CodeInvalidInput, Message: "a work item carries at most " + itoa(workitem.MaxTags) + " tags", Details: map[string]string{"field": "tag", "reason": ReasonTooMany}}
		}
		tags = append(tags, tag)
	}
	return tags, nil
}

// readWorkItemText reads add's and edit's stdin: the title on the first
// line and, after it, the description, as a commit message is written.
// The title is required; the description may be absent.
func (inv Invocation) readWorkItemText(secret string) (title, description string, err error) {
	// A stdin past the read limit is past it because of its description:
	// a title at its cap is a fortieth of the limit.
	raw, err := inv.readWorkItemStdin("title", "description", workitem.MaxDescriptionChars)
	if err != nil {
		return "", "", err
	}
	first, rest, _ := strings.Cut(strings.TrimLeft(raw, "\r\n"), "\n")
	title, reason := workitem.CleanLine(first, workitem.MaxTitleChars, secret)
	if reason != "" {
		return "", "", textError("title", reason, workitem.MaxTitleChars)
	}
	if strings.TrimSpace(rest) == "" {
		return title, "", nil
	}
	description, reason = workitem.CleanBlock(rest, workitem.MaxDescriptionChars, secret)
	if reason != "" {
		return "", "", textError("description", reason, workitem.MaxDescriptionChars)
	}
	return title, description, nil
}

// readWorkItemComment reads a comment from stdin.
func (inv Invocation) readWorkItemComment(secret string) (string, error) {
	raw, err := inv.readWorkItemStdin("comment", "comment", workitem.MaxCommentChars)
	if err != nil {
		return "", err
	}
	comment, reason := workitem.CleanBlock(raw, workitem.MaxCommentChars, secret)
	if reason != "" {
		return "", textError("comment", reason, workitem.MaxCommentChars)
	}
	return comment, nil
}

// readWorkItemStdin reads a verb's text from stdin — a heredoc, never a
// terminal — at most one byte past workItemReadLimit, refused rather
// than cut. field is what the text is when nothing is there to read;
// long, with its cap, is the part that is too long when the whole is
// past the read limit.
func (inv Invocation) readWorkItemStdin(field, long string, limit int) (string, error) {
	return inv.readBoardStdin(field, long, limit, workItemReadLimit)
}

// readBoardStdin is readWorkItemStdin up to a number of bytes of the
// caller's.
func (inv Invocation) readBoardStdin(field, long string, limit int, most int64) (string, error) {
	if inv.In == nil {
		return "", textError(field, doing.ReasonEmpty, limit)
	}
	if inv.Deps.isTerminal(inv.In) {
		return "", usage("the " + field + " is read from stdin: use a quoted heredoc (<<'EOF')")
	}
	data, err := io.ReadAll(io.LimitReader(inv.In, most+1))
	if err != nil {
		return "", &protocol.Error{
			Code:    protocol.CodeInvalidInput,
			Message: "the " + field + " could not be read",
			Details: map[string]string{"field": field, "reason": "read_error"},
		}
	}
	if int64(len(data)) > most {
		return "", textError(long, doing.ReasonTooLong, limit)
	}
	return string(data), nil
}
