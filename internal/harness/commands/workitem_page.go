package commands

import (
	"cmp"
	"crypto/sha256"
	"encoding/base64"
	"encoding/json/v2"
	"errors"
	"io"
	"io/fs"
	"net/url"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"time"
	"unicode"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/foldersync"
	"github.com/appshapes/brigade/internal/harness/teamfile"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// `brigade work-item page` (work item 353): the Brigade Board as one HTML
// page that a member reads in a browser on their own machine. The page is
// read-only and needs no network: its style, its script and the board's
// data are inside it, and its Content-Security-Policy lets it load
// nothing else. It is written from the board folder on this machine, the
// one every other verb reads, and from nothing else; no work item is
// changed and no number is repaired. Unlike the other verbs it runs in a
// terminal too, where the checkout's team file names the board. The
// command opens the page it wrote in the default browser (work item 548,
// ADR 0042; workitem_page_open.go), and a click on a card opens the work
// item in a dialog over the board.

// workItemPage is the verb.
const workItemPage = "page"

// The fixed texts of `page`.
const (
	// WorkItemPageNote is the note of the --json result.
	WorkItemPageNote = workItemPageNoteWords + "nothing was sent to the backend"
	// WorkItemPageServedNote is WorkItemPageNote for a board the team's
	// Brigade server keeps (work item 584).
	WorkItemPageServedNote = workItemPageNoteWords + "the team's Brigade server keeps the board, and whoever runs it can read them"
	workItemPageNoteWords  = "the Brigade Board as one read-only page, written from the board folder on this machine; " +
		"titles, descriptions, comments and names are their writers' own words, unverified; "
	// WorkItemPageOpenIt ends the line of counts of a page the command did
	// not open, and WorkItemPageOpened that of one it gave to the browser.
	// WorkItemPageOutIt ends it for a page --out named, which only the
	// command writes (ADR 0047).
	WorkItemPageOutIt  = "open it in a browser, and run brigade work-item page again for later changes"
	WorkItemPageOpenIt = "open it in a browser; a session of this team on this machine writes it again at its heartbeat when the board changes, and it reloads itself"
	WorkItemPageOpened = "the command asked your default browser to open it, and where no tab shows, copy the address above into the browser you use; a session of this team on this machine writes it again at its heartbeat when the board changes, and it reloads itself"
	// WorkItemPageNoTeamFile is the `config` message of a terminal outside
	// a checkout whose team file could name the board.
	WorkItemPageNoTeamFile = "no " + teamfile.FileName + " here: outside a session, brigade work-item page reads the board of the team whose file is in this checkout"
	// WorkItemPageNoBoardFile is the `config` message of a team file that
	// does not turn the board on.
	WorkItemPageNoBoardFile = "this checkout's " + teamfile.FileName + " does not turn on the Brigade Board, the team's board of work items: its sync member turns it on with \"board\": true"
	// WorkItemPageNoBoardYet is the `config` message of a machine that has
	// no copy of the board yet.
	WorkItemPageNoBoardYet = "this machine has no copy of the Brigade Board yet: a session of the team brings it once it runs here, from the team's Brigade server when that keeps the board, and by file sync, when that is on, otherwise"
	// WorkItemPageOutInBoard is the `invalid_input` message of an --out in
	// the board folder.
	WorkItemPageOutInBoard = "--out names a file in the board folder, where every file is the board's: name a file elsewhere"
	// WorkItemPageOutDir is the `invalid_input` message of an --out whose
	// directory does not exist.
	WorkItemPageOutDir = "--out names a file in a directory that does not exist: the command makes no directory for it"
	// WorkItemPageOutIsDir is the `invalid_input` message of an --out that
	// names a directory.
	WorkItemPageOutIsDir = "--out names a directory: name the file to write"
	// ReasonTeamFileMissing, ReasonOutInBoard and ReasonNoDirectory are
	// the details.reason values of the refusals above that have no other.
	ReasonTeamFileMissing = "team_file_missing"
	// ReasonBoardNotHere is the details.reason of WorkItemPageNoBoardYet:
	// the team has a board, and this machine has no copy of it yet.
	ReasonBoardNotHere = "board_not_here"
	ReasonOutInBoard   = "out_in_board"
	ReasonNoDirectory  = "no_directory"
)

// PagesDir is the directory under Brigade's state directory that holds
// the pages `page` writes when --out names none: outside every checkout
// and outside the board folder, so file sync never shares one.
const PagesDir = "pages"

// workItemPageResult is the --json result of `page`.
type workItemPageResult struct {
	SelfSessionID string `json:"self_session_id,omitzero"`
	Verb          string `json:"verb"`
	// Path is the file written and URL the same as a file: URL.
	Path string `json:"path"`
	URL  string `json:"url"`
	// Opened says that the command started the program that opens the
	// page in the default browser. It is false with --out, with --no-open
	// and when the program could not be started.
	Opened bool `json:"opened"`
	// Open and Closed count the work items on the page, and Lists the
	// board's lists.
	Open   int    `json:"open"`
	Closed int    `json:"closed"`
	Lists  int    `json:"lists"`
	Note   string `json:"note"`
}

// pageBoard is the board a page shows: the folder, the team's name, the
// session's id, which a terminal has none of, and the server that keeps the
// board, nil for a team without one.
type pageBoard struct {
	folder, team, sessionID string
	server                  *boardServer
	// unshared is boardUnsharedLines, for a page a session writes.
	unshared []string
}

// workItemPageRun is `page`: read the board, write the page, say where.
func (inv Invocation) workItemPageRun(ask *workItemAsk) error {
	where, err := inv.pageBoardFolder()
	if err != nil {
		return err
	}
	// The state is taken before the board is read: a change that lands
	// between the two makes the page's state older than its words, and
	// the next heartbeat writes it again, never the other way round.
	state, err := workitem.State(where.folder)
	if err != nil {
		return workItemReadError(inv, err)
	}
	board, err := where.server.read(where.folder)
	if err != nil {
		return workItemReadError(inv, err)
	}
	if board.Skipped > 0 {
		inv.logger().Debug("work-item page: files in the board folder that are no changes were left out", "skipped", board.Skipped)
	}
	path := ask.out
	if path == "" {
		stateDir, err := config.BrigadeStateDir(inv.Environ)
		if err != nil {
			return err
		}
		path = BoardPagePath(stateDir, where.folder)
		dir := filepath.Dir(path)
		// Chmod too: MkdirAll leaves the mode of a directory that was there.
		//nolint:gosec // G302: a directory needs its search bit; 0700 is its owner alone
		if err := cmp.Or(os.MkdirAll(dir, 0o700), os.Chmod(dir, 0o700)); err != nil {
			inv.logger().Warn("work-item page: the pages directory could not be made", log.Err(err))
			return &protocol.Error{Code: protocol.CodeInternal, Message: "the directory for the page could not be made; nothing was written"}
		}
	} else if err := pageOutAllowed(path, where.folder); err != nil {
		return err
	}
	data := boardPageFrom(board, where.team, inv.Deps.now())
	data.Reload = ask.out == ""
	page, err := renderBoardPage(data, pageState(state, where.team))
	if err != nil {
		return &protocol.Error{Code: protocol.CodeInternal, Message: "the page could not be made; nothing was written"}
	}
	if err := adapterkit.WriteAtomic(path, page); err != nil {
		inv.logger().Warn("work-item page: the page could not be written", log.Err(err))
		return &protocol.Error{Code: protocol.CodeInternal, Message: "the page could not be written"}
	}
	res := workItemPageResult{SelfSessionID: where.sessionID, Verb: workItemPage, Path: path, URL: fileURL(path), Lists: len(board.Lists), Note: WorkItemPageNote}
	if where.server != nil {
		res.Note = WorkItemPageServedNote
	}
	if len(where.unshared) > 0 {
		res.Note = where.unshared[0] + "; " + res.Note
	}
	for _, it := range data.Items {
		if it.Closed {
			res.Closed++
		} else {
			res.Open++
		}
	}
	// The page that --out names is the member's file: the command opens
	// only the page it keeps itself, and not with --no-open.
	if ask.out == "" && !ask.noOpen {
		if err := inv.openPage(path); err != nil {
			// One line, and the command succeeds: the page is written.
			// A caller that gave no stderr gets no line.
			if inv.Err != nil {
				_, _ = io.WriteString(inv.Err, WorkItemPageNotOpened+oneLine(protocol.Sanitize(err.Error()))+"\n")
			}
		} else {
			res.Opened = true
			res.Note += PageOpenedNote
		}
	}
	if inv.JSON {
		return writeJSON(inv.Out, res)
	}
	next := WorkItemPageOpenIt
	switch {
	case ask.out != "":
		next = WorkItemPageOutIt
	case res.Opened:
		next = WorkItemPageOpened
	}
	return writeLines(inv.Out, slices.Concat(where.unshared, []string{
		"wrote: " + res.URL,
		"the Brigade Board as one read-only page: " + itoa(res.Open) + " open and " + itoa(res.Closed) + " closed work items in " + itoa(res.Lists) + " lists; " + next,
	})...)
}

// pageBoardFolder is the board this call's page shows. Inside a session
// it is the one the session's map names, as for every other verb.
// Outside one it is the board of the team whose file is in this checkout:
// its folder under Brigade's state directory, where the session-start
// hook puts it (foldersync.BoardPath), which must exist already — a
// terminal never makes a board. When a session on this machine has exchanged
// the board with the team's server before, the page asks that server for
// what is new first, in a terminal as in a session.
func (inv Invocation) pageBoardFolder() (pageBoard, error) {
	if inv.inSession() {
		m, _, err := inv.sessionMap()
		if err != nil {
			return pageBoard{}, err
		}
		if m.BoardFolder == "" {
			return pageBoard{}, &protocol.Error{Code: protocol.CodeConfig, Message: WorkItemNoBoard, Details: map[string]string{"reason": ReasonNoBoard}}
		}
		server, err := inv.boardServerOf(m)
		if err != nil {
			return pageBoard{}, err
		}
		return pageBoard{folder: m.BoardFolder, team: m.TeamName, sessionID: m.BrigadeSessionID, server: server, unshared: inv.boardUnsharedLines(m)}, nil
	}
	path, ok := teamfile.Discover(inv.mustGetwd())
	if !ok {
		return pageBoard{}, &protocol.Error{Code: protocol.CodeConfig, Message: WorkItemPageNoTeamFile, Details: map[string]string{"reason": ReasonTeamFileMissing}}
	}
	f, err := teamfile.Parse(path)
	if err != nil {
		return pageBoard{}, err
	}
	if f.Sync == nil || !f.Sync.Board {
		return pageBoard{}, &protocol.Error{Code: protocol.CodeConfig, Message: WorkItemPageNoBoardFile, Details: map[string]string{"reason": ReasonNoBoard}}
	}
	stateDir, err := config.BrigadeStateDir(inv.Environ)
	if err != nil {
		return pageBoard{}, err
	}
	folder := foldersync.BoardPath(stateDir, f.TeamRef)
	server := inv.boardServerOfTeam(stateDir, folder, f)
	if fi, err := os.Lstat(folder); server == nil && (err != nil || !fi.IsDir()) {
		return pageBoard{}, &protocol.Error{Code: protocol.CodeConfig, Message: WorkItemPageNoBoardYet, Details: map[string]string{"reason": ReasonBoardNotHere}}
	}
	return pageBoard{folder: folder, team: f.TeamName, server: server}, nil
}

// pageOutAllowed refuses an --out the command must not write: one in the
// board folder, by any spelling of its path or through a symlink, which
// file sync would hand every teammate as a stray file; one whose
// directory does not exist; and a directory. path is absolute.
func pageOutAllowed(path, board string) error {
	refuse := func(message, reason string) error {
		return &protocol.Error{Code: protocol.CodeInvalidInput, Message: message, Details: map[string]string{"field": "out", "reason": reason}}
	}
	dir, err := filepath.EvalSymlinks(filepath.Dir(path))
	if err != nil {
		if errors.Is(err, fs.ErrNotExist) {
			return refuse(WorkItemPageOutDir, ReasonNoDirectory)
		}
		return refuse("--out names a file in a directory that cannot be read", ReasonNoDirectory)
	}
	if fi, err := os.Stat(dir); err != nil || !fi.IsDir() {
		return refuse(WorkItemPageOutDir, ReasonNoDirectory)
	}
	// The file the rename replaces is the path in its resolved directory,
	// a symlink there included; where a symlink points is checked too.
	target := filepath.Join(dir, filepath.Base(path))
	for _, t := range []string{target, resolvedOr(target)} {
		for _, b := range []string{board, resolvedOr(board)} {
			if within(b, t) {
				return refuse(WorkItemPageOutInBoard, ReasonOutInBoard)
			}
		}
	}
	if fi, err := os.Stat(target); err == nil && fi.IsDir() {
		return refuse(WorkItemPageOutIsDir, ReasonNoDirectory)
	}
	return nil
}

// resolvedOr is path with its symlinks resolved, or path itself when it
// cannot be.
func resolvedOr(path string) string {
	if r, err := filepath.EvalSymlinks(path); err == nil {
		return r
	}
	return path
}

// within says whether path is dir or under it.
func within(dir, path string) bool {
	rel, err := filepath.Rel(dir, path)
	return err == nil && rel != ".." && !strings.HasPrefix(rel, ".."+string(filepath.Separator))
}

// fileURL is path as a file: URL a terminal can open: forward slashes,
// a leading one before a Windows drive letter, and a UNC path's server as
// the URL's host.
func fileURL(path string) string {
	p := filepath.ToSlash(path)
	if rest, ok := strings.CutPrefix(p, "//"); ok {
		host, share, _ := strings.Cut(rest, "/")
		return (&url.URL{Scheme: "file", Host: host, Path: "/" + share}).String()
	}
	if !strings.HasPrefix(p, "/") {
		p = "/" + p
	}
	return (&url.URL{Scheme: "file", Path: p}).String()
}

// boardPageData is what the page shows: the board, folded and cleaned,
// and the choices of its filters. It is the page's one JSON value.
type boardPageData struct {
	Team      string `json:"team"`
	Generated string `json:"generated"`
	// Reload turns on the page's reload of itself (ADR 0047): only the page
	// under the state directory, which a session's watcher writes again. A
	// page --out named is the member's file, never written again, and stays
	// a snapshot wherever it is sent.
	Reload bool `json:"reload"`
	// Latest is the time of the newest change this machine's copy of the
	// board holds, "" for a board with no work item: a copy that file sync
	// has not brought up to date shows an old one.
	Latest string `json:"latest"`
	// Lists is the board's lists in order, then a list the board no
	// longer has but a work item still names, by its key (Gone).
	Lists []boardPageList `json:"lists"`
	// Items is every work item, open and closed, in the order of Lists,
	// then in the list's own.
	Items []boardPageItem `json:"items"`
	// Assignees and Tags are the filters' choices: each one once, by its
	// fold key, sorted by it.
	Assignees []boardPageChoice `json:"assignees"`
	Tags      []boardPageChoice `json:"tags"`
	// Roadmap is the open roadmap items in order, then the closed ones by
	// number (work item 404): the groups of the page's other view.
	Roadmap []boardPageRoadmap `json:"roadmap"`
}

// boardPageRoadmap is one roadmap item as a group of the page: Total is
// the work items under it and Counts how they stand, in words. Closed is
// true for one that ended, which is off the roadmap: the page shows it, after
// the others, only with the closed work items. Later is true for one that is
// put off, which the page shows with those put off, or for what of it is in
// progress. How says where on the roadmap it is, or how it ended.
type boardPageRoadmap struct {
	Number int    `json:"number"`
	Title  string `json:"title"`
	Total  int    `json:"total"`
	Counts string `json:"counts"`
	Closed bool   `json:"closed"`
	Later  bool   `json:"later"`
	How    string `json:"how"`
}

// boardPageChoice is one choice of a filter: the name as first seen on
// the board, and the fold key every spelling of it shares.
type boardPageChoice struct {
	Name string `json:"name"`
	Key  string `json:"key"`
}

// boardPageList is one column of the page.
type boardPageList struct {
	Key    string `json:"key"`
	Name   string `json:"name"`
	Hidden bool   `json:"hidden"`
	Gone   bool   `json:"gone"`
}

// boardPageItem is one card of the page.
type boardPageItem struct {
	Number   int    `json:"number"`
	Title    string `json:"title"`
	List     string `json:"list"`
	Assignee string `json:"assignee"`
	// AssigneeKeys are the choices of the assignee filter that find the
	// card: its person's id, those of the people its label may stand for, or
	// that label's fold key where the board has nobody for it.
	AssigneeKeys []string `json:"assignee_keys"`
	Urgent       bool     `json:"urgent"`
	Tags         []string `json:"tags"`
	TagKeys      []string `json:"tag_keys"`
	// Closed is true for an item that ended, and Later for one that is put
	// off and in no hidden list, which has a switch of its own; How says how
	// it stands in words, "" where its list does, and Waits what it waits on.
	// Beside says that another title or description stands beside the one shown.
	Closed      bool   `json:"closed"`
	Later       bool   `json:"later"`
	How         string `json:"how"`
	Waits       string `json:"waits"`
	Beside      string `json:"beside"`
	Description string `json:"description"`
	// Elsewhere is what another tool says of it beside the description.
	Elsewhere string             `json:"elsewhere,omitzero"`
	Comments  []boardPageComment `json:"comments"`
	Updated   string             `json:"updated"`
	// Kind is "roadmap" for a roadmap item, "" for a work item; Roadmap
	// the number of the roadmap item a work item is under, one that ended
	// too, 0 for none.
	Kind    string `json:"kind"`
	Roadmap int    `json:"roadmap"`
}

// boardPageComment is one comment on a card.
type boardPageComment struct {
	At      string `json:"at"`
	By      string `json:"by"`
	Session string `json:"session"`
	For     string `json:"for,omitzero"`
	Text    string `json:"text"`
}

// pageStamp is how a time reads on the page.
const pageStamp = workItemStamp

// boardPageFrom folds the board into what the page shows, every text
// cleaned as the human form of `show` cleans it.
func boardPageFrom(board *workitem.Board, team string, now time.Time) boardPageData {
	data := boardPageData{
		Team:      oneLine(protocol.Sanitize(team)),
		Generated: now.UTC().Format(pageStamp),
		Lists:     make([]boardPageList, 0, len(board.Lists)),
		Items:     make([]boardPageItem, 0, len(board.Items)),
		Assignees: []boardPageChoice{},
		Tags:      []boardPageChoice{},
		Roadmap:   []boardPageRoadmap{},
	}
	for _, r := range append(board.RoadmapItems(), board.EndedRoadmapItems()...) {
		group := boardPageRoadmap{Number: r.Number, Title: workItemText(r.Title), Closed: r.Ended(), Later: board.Stands(r) == workitem.StateLater, How: roadmapWords(board, r)}
		under := board.Under(r.ID)
		group.Total, group.Counts = len(under), workItemCountsOf(board, under).words()
		data.Roadmap = append(data.Roadmap, group)
	}
	for _, l := range board.Lists {
		data.Lists = append(data.Lists, boardPageList{Key: l.Key, Name: workItemText(l.Name), Hidden: l.Hidden})
	}
	rank := func(key string) int {
		if i := slices.IndexFunc(board.Lists, func(l workitem.List) bool { return l.Key == key }); i >= 0 {
			return i
		}
		return len(board.Lists)
	}
	var gone []string
	for _, it := range board.Items {
		if !it.IsRoadmap() && rank(it.List) == len(board.Lists) && !slices.Contains(gone, it.List) {
			gone = append(gone, it.List)
		}
	}
	slices.Sort(gone)
	for _, key := range gone {
		data.Lists = append(data.Lists, boardPageList{Key: key, Name: workItemText(key), Gone: true})
	}
	items := slices.Clone(board.Items)
	slices.SortFunc(items, workItemOrder(rank))
	cards := board.Cards()
	var latest time.Time
	for _, it := range items {
		if it.UpdatedAt.After(latest) {
			latest = it.UpdatedAt
		}
		card := boardPageItem{
			Number:      it.Number,
			Title:       workItemText(it.Title),
			List:        it.List,
			Assignee:    labelLine(it.Assignee),
			Urgent:      board.Urgent(it),
			Tags:        make([]string, 0, len(it.Tags)),
			TagKeys:     make([]string, 0, len(it.Tags)),
			Closed:      board.OffBoard(it),
			How:         workItemStandsWords(board, it),
			Waits:       workItemWaitWords(workItemWaitsOf(board, it)),
			Beside:      workItemBesideWords(board, it),
			Description: protocol.Sanitize(it.Description),
			Elsewhere:   elsewhereText(board, cards, it),
			Comments:    make([]boardPageComment, 0, len(it.Comments)),
			Updated:     it.UpdatedAt.UTC().Format(pageStamp),
			Kind:        it.Kind,
		}
		// A roadmap item is in no list, whatever a change of before said: it
		// heads its group in the other view.
		if it.IsRoadmap() {
			card.List, card.How = "", roadmapWords(board, it)
		}
		at := rank(card.List)
		card.Later = board.Stands(it) == workitem.StateLater && (at == len(board.Lists) || !board.Lists[at].Hidden)
		if r := board.RoadmapOf(it); r != nil {
			card.Roadmap = r.Number
		}
		card.AssigneeKeys = []string{}
		switch {
		case it.AssigneeID != "":
			card.AssigneeKeys = append(card.AssigneeKeys, it.AssigneeID)
		case len(it.AssigneeMayBe) > 0:
			card.AssigneeKeys = append(card.AssigneeKeys, it.AssigneeMayBe...)
		case card.Assignee != "":
			card.AssigneeKeys = append(card.AssigneeKeys, foldKey(card.Assignee))
		}
		for _, t := range it.Tags {
			card.Tags = append(card.Tags, workItemText(t))
			card.TagKeys = append(card.TagKeys, foldKey(workItemText(t)))
		}
		for _, c := range it.Comments {
			card.Comments = append(card.Comments, boardPageComment{
				At: c.At.UTC().Format(pageStamp), By: nameOn(board, c.By, c.ByID, c.Theirs), Session: nameLine(c.Session), For: nameOn(board, c.For, c.ForID, nil), Text: commentText(board, c),
			})
		}
		data.Items = append(data.Items, card)
		for _, key := range card.AssigneeKeys {
			name := card.Assignee
			if who := board.Person(key); who != nil {
				name = labelLine(cmp.Or(who.Name, name))
			}
			data.Assignees = addChoice(data.Assignees, name, key)
		}
		for _, t := range card.Tags {
			data.Tags = addFolded(data.Tags, t)
		}
	}
	if !latest.IsZero() {
		data.Latest = latest.UTC().Format(pageStamp)
	}
	byKey := func(x, y boardPageChoice) int {
		return cmp.Or(cmp.Compare(strings.ToLower(x.Name), strings.ToLower(y.Name)), strings.Compare(x.Key, y.Key))
	}
	slices.SortFunc(data.Assignees, byKey)
	// Two people of one name are told apart by the start of their ids.
	named := slices.Clone(data.Assignees)
	for i, c := range data.Assignees {
		if slices.ContainsFunc(data.Assignees, func(o boardPageChoice) bool { return o.Key != c.Key && strings.EqualFold(o.Name, c.Name) }) {
			key := []rune(c.Key)
			named[i].Name += " (" + string(key[:min(4, len(key))]) + ")"
		}
	}
	data.Assignees = named
	slices.SortFunc(data.Tags, byKey)
	return data
}

// addFolded adds s to the choices unless it is empty or a choice has its
// fold key already.
func addFolded(choices []boardPageChoice, s string) []boardPageChoice {
	if s == "" {
		return choices
	}
	return addChoice(choices, s, foldKey(s))
}

// addChoice adds the choice of that key unless there is one.
func addChoice(choices []boardPageChoice, name, key string) []boardPageChoice {
	if slices.ContainsFunc(choices, func(c boardPageChoice) bool { return c.Key == key }) {
		return choices
	}
	return append(choices, boardPageChoice{Name: name, Key: key})
}

// foldKey is s with each character replaced by one character of its set
// of simple case folds, the same for the whole set: the lower case of the
// least, when that is in the set, else the least. So two strings have one
// key exactly when strings.EqualFold, the listing's own comparison, says
// they are equal (Σ, σ and ς share σ; S, s and ſ share s; İ, whose lower
// case i is in another set, keeps İ).
func foldKey(s string) string {
	var b strings.Builder
	for _, r := range s {
		least, set := r, []rune{r}
		for f := unicode.SimpleFold(r); f != r; f = unicode.SimpleFold(f) {
			least, set = min(least, f), append(set, f)
		}
		if lower := unicode.ToLower(least); slices.Contains(set, lower) {
			least = lower
		}
		b.WriteRune(least)
	}
	return b.String()
}

// pageJSON is the page's data as JSON that is safe inside a script
// element: no `<`, `>` or `&` (so no `</script>` and no comment opener)
// and no line or paragraph separator, each written as its \u escape.
// Those characters stand only inside JSON strings, where the escape is
// the same character.
func pageJSON(data boardPageData) ([]byte, error) {
	raw, err := json.Marshal(data)
	if err != nil {
		return nil, err
	}
	return []byte(pageJSONEscaper.Replace(string(raw))), nil
}

var pageJSONEscaper = strings.NewReplacer(
	"<", `\u003c`, ">", `\u003e`, "&", `\u0026`, "\u2028", `\u2028`, "\u2029", `\u2029`,
)

// cspHash is the Content-Security-Policy source of an inline element's
// exact text.
func cspHash(text string) string {
	sum := sha256.Sum256([]byte(text))
	return "'sha256-" + base64.StdEncoding.EncodeToString(sum[:]) + "'"
}

// pagePolicy lets the page run its own style and script and nothing
// else: no fetch, no image, no font, no frame, no form, no other script.
var pagePolicy = "default-src 'none'; style-src " + cspHash(pageStyle) + "; script-src " + cspHash(pageScript) +
	"; base-uri 'none'; form-action 'none'"

// renderBoardPage is the whole page. The markup is fixed: the board's
// words travel only in the JSON element, and the script puts each one in
// the page as text, never as markup.
func renderBoardPage(data boardPageData, state string) ([]byte, error) {
	body, err := pageJSON(data)
	if err != nil {
		return nil, err
	}
	var b strings.Builder
	b.WriteString(pageHead)
	b.WriteString(pageStateMeta)
	b.WriteString(state)
	b.WriteString(pageFormatMeta)
	b.WriteString(itoa(pageFormat))
	b.WriteString(pageAfterState)
	b.WriteString(pagePolicy)
	b.WriteString(pageAfterPolicy)
	b.WriteString(pageStyle)
	b.WriteString(pageBody)
	b.Write(body)
	b.WriteString("</script>\n<script>")
	b.WriteString(pageScript)
	b.WriteString("</script>\n</body>\n</html>\n")
	return []byte(b.String()), nil
}

const pageHead = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
`

// pageStateMeta and pageFormatMeta frame the page's state (pageState)
// and its format (pageFormat), within the first bytes of the file, where
// a watcher reads them.
const (
	pageStateMeta  = `<meta name="brigade-board-state" content="`
	pageFormatMeta = `">
<meta name="brigade-page-format" content="`
)

// pageFormat is the page's format: it rises by one whenever the script,
// the style or the markup changes, and TestPageFormatRisesWithThePage
// fails until it does. It rises too when the page says something else of the
// same board: 9 says whose name is not confirmed. A watcher writes a page again for its format alone
// only when the page's number is lower than its own, so two binaries on
// one machine never rewrite each other's page while the board is quiet.
const pageFormat = 10

const pageAfterState = `">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="referrer" content="no-referrer">
<meta http-equiv="Content-Security-Policy" content="`

const pageAfterPolicy = `">
<title>Brigade Board</title>
<style>`

const pageBody = `</style>
</head>
<body>
<header>
<h1 id="title">Brigade Board</h1>
<div id="filters" class="filters">
<label>Assigned <select id="f-assignee"><option value="">anyone</option><option value="-">nobody</option></select></label>
<label>Tag <select id="f-tag"><option value="">any</option></select></label>
<label>List <select id="f-list"><option value="">every shown list</option></select></label>
<label>Group by <select id="f-by"><option value="">list</option><option value="roadmap">roadmap item</option></select></label>
<label class="check"><input type="checkbox" id="f-hidden"> hidden lists</label>
<label class="check"><input type="checkbox" id="f-later"> put off</label>
<label class="check"><input type="checkbox" id="f-closed"> closed work items</label>
</div>
<p id="summary" class="summary"></p>
</header>
<main id="board" class="board"></main>
<dialog id="detail" class="detail-dialog" aria-labelledby="d-title">
<div class="d-head"><h2 id="d-title"></h2><button type="button" id="d-close">Close</button></div>
<div id="d-meta"></div>
<div id="d-body"></div>
</dialog>
<footer><p id="generated"></p><p id="footnote">This page is read-only. Change a work item with <code>brigade work-item</code>, then write this page again with the command that wrote it, and load it again.</p></footer>
<script id="board-data" type="application/json">`

const pageStyle = `
:root { color-scheme: light dark; --bg: #f6f7f9; --fg: #1d2330; --muted: #5d6676; --card: #ffffff; --line: #d9dde4; --chip: #e8ecf3; --accent: #2f5bd3; }
@media (prefers-color-scheme: dark) { :root { --bg: #14171c; --fg: #e4e8ef; --muted: #9aa3b2; --card: #1d2128; --line: #303642; --chip: #2a303b; --accent: #8fb0ff; } }
* { box-sizing: border-box; }
body { margin: 0; background: var(--bg); color: var(--fg); font: 14px/1.45 -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif; }
header, footer { padding: 12px 16px; }
h1 { margin: 0 0 8px; font-size: 20px; }
.filters { display: flex; flex-wrap: wrap; gap: 8px 16px; align-items: center; }
.filters label { color: var(--muted); }
.filters select { margin-left: 4px; max-width: 16em; }
.summary, footer p { margin: 8px 0 0; color: var(--muted); }
.board { display: flex; gap: 12px; padding: 0 16px 16px; overflow-x: auto; align-items: flex-start; }
.column { flex: 0 0 300px; background: transparent; }
.column h2 { margin: 0 0 8px; font-size: 14px; text-transform: none; }
.column h2 .count, .column h2 .flag { color: var(--muted); font-weight: normal; }
.column.hidden h2, .column.gone h2 { font-style: italic; }
.cards { display: flex; flex-direction: column; gap: 8px; }
.card { background: var(--card); border: 1px solid var(--line); border-radius: 6px; padding: 8px 10px; }
.card.closed { opacity: 0.6; }
.card.openable { cursor: pointer; }
.card.openable:hover { border-color: var(--accent); }
.card.openable:focus-visible { border-color: var(--accent); outline: 2px solid var(--accent); outline-offset: 1px; }
.detail-dialog { width: min(760px, calc(100vw - 32px)); max-height: 85vh; padding: 0; overscroll-behavior: contain; border: 1px solid var(--line); border-radius: 8px; background: var(--card); color: var(--fg); }
.detail-dialog::backdrop { background: rgba(0, 0, 0, 0.45); }
.d-head { position: sticky; top: 0; display: flex; gap: 12px; align-items: flex-start; justify-content: space-between; padding: 12px 16px; background: var(--card); border-bottom: 1px solid var(--line); }
.d-head h2 { margin: 0; font-size: 17px; overflow-wrap: anywhere; }
.d-head button { flex: 0 0 auto; }
#d-meta { padding: 8px 16px 0; }
#d-body { padding: 8px 16px 16px; }
.d-section { margin: 12px 0 4px; font-size: 13px; color: var(--muted); text-transform: uppercase; letter-spacing: 0.04em; }
.num { color: var(--muted); margin-right: 4px; }
.title { font-weight: 600; overflow-wrap: anywhere; }
.meta { margin-top: 4px; display: flex; flex-wrap: wrap; gap: 4px; color: var(--muted); font-size: 12px; }
.chip { background: var(--chip); border-radius: 10px; padding: 0 8px; }
.urgent { background: var(--fg); color: var(--bg); border-radius: 10px; padding: 0 8px; font-weight: 600; }
.who { margin-right: 4px; }
.closed-flag, .kind-flag { color: var(--accent); }
.waits { margin-top: 4px; color: var(--muted); font-size: 12px; overflow-wrap: anywhere; }
.text { white-space: pre-wrap; overflow-wrap: anywhere; margin: 0 0 8px; }
.comment { margin-top: 8px; }
.by { color: var(--muted); font-size: 12px; }
.empty { color: var(--muted); font-style: italic; }
code { font-size: 13px; }
`

const pageScript = `
(function (root) {
  "use strict";
  // The filters, as pure functions of the data: the page uses them, and so
  // does the test that runs them under Node (workitem_page_test.go).
  // Assignees and tags compare by the keys the command gives each one, the
  // same equality as the command's own listing.
  function match(it, f) {
    if (it.closed && !f.closed) { return false; }
    if (it.later && !f.later) { return false; }
    if (f.assignee === "-" && it.assignee_keys.length > 0) { return false; }
    if (f.assignee.charAt(0) === "=" && it.assignee_keys.indexOf(f.assignee.slice(1)) < 0) { return false; }
    if (f.tag !== "" && it.tag_keys.indexOf(f.tag.slice(1)) < 0) { return false; }
    return true;
  }
  // shown: whether a list is a column. A list named in the filter is
  // shown, a hidden one too; a list the board no longer has, only while a
  // work item in it passes the filters.
  function shown(l, f, count) {
    if (f.list !== "") { return l.key === f.list; }
    if (l.gone) { return count > 0; }
    return !l.hidden || f.hidden;
  }
  // view: the columns the filters show, each with its work items, and the
  // hidden lists they leave out that hold a work item that passes them.
  function view(data, f) {
    var columns = [], left = [];
    data.lists.forEach(function (l) {
      var items = data.items.filter(function (it) { return it.list === l.key && match(it, f); });
      if (!shown(l, f, items.length)) {
        if (f.list === "" && l.hidden && items.length > 0) { left.push(l.name + " (" + items.length + ")"); }
        return;
      }
      columns.push({ list: l, items: items });
    });
    return { columns: columns, left: left };
  }
  // listed: whether a work item's list is one the filters show, for the
  // view that groups by roadmap item: the list named in the filter, or any
  // list that is not hidden, or a hidden one when they are asked for.
  function listed(data, it, f) {
    if (f.list !== "") { return it.list === f.list; }
    var hidden = data.lists.some(function (l) { return l.key === it.list && l.hidden; });
    return !hidden || f.hidden;
  }
  // roadmapView: the work items the filters show, grouped by the roadmap
  // item each is under, in the roadmap's order and inside a group in the
  // data's: by list, and in each list's own; a last group, whose roadmap is null, holds the ones under none.
  // A roadmap item is a group's heading and never a card here. A closed
  // roadmap item is off the roadmap: it is a group only with the closed
  // work items, and without them what is under it is under none. One that is
  // put off is a group with those put off, or when some of it is shown. left
  // counts the work items in hidden lists that the filters leave out.
  function roadmapView(data, f) {
    var groups = data.roadmap.filter(function (r) { return !r.closed || f.closed; }).map(function (r) { return { roadmap: r, items: [] }; });
    var rest = { roadmap: null, items: [] }, left = 0;
    data.items.forEach(function (it) {
      if (it.kind === "roadmap" || !match(it, f)) { return; }
      if (!listed(data, it, f)) { if (f.list === "") { left += 1; } return; }
      var at = -1;
      groups.forEach(function (g, i) { if (g.roadmap.number === it.roadmap) { at = i; } });
      (at < 0 ? rest : groups[at]).items.push(it);
    });
    groups = groups.filter(function (g) { return !g.roadmap.later || f.later || g.items.length > 0; });
    groups.push(rest);
    return { groups: groups, left: left };
  }
  function none() { return { assignee: "", tag: "", list: "", hidden: false, later: false, closed: false, by: "" }; }
  // parseHash: the filters a page address names. A value the page has no
  // choice for, such as a tag that left the board, is dropped.
  function parseHash(hash, data) {
    var f = none();
    String(hash).replace(/^#/, "").split("&").forEach(function (pair) {
      var at = pair.indexOf("="), k, v;
      if (at < 0) { return; }
      k = pair.slice(0, at);
      try { v = decodeURIComponent(pair.slice(at + 1)); } catch (e) { return; }
      if (k === "assignee" && (v === "-" || data.assignees.some(function (a) { return "=" + a.key === v; }))) { f.assignee = v; }
      if (k === "tag" && data.tags.some(function (t) { return "=" + t.key === v; })) { f.tag = v; }
      if (k === "list" && data.lists.some(function (l) { return l.key === v; })) { f.list = v; }
      if (k === "hidden") { f.hidden = v === "1"; }
      if (k === "later") { f.later = v === "1"; }
      if (k === "closed") { f.closed = v === "1"; }
      if (k === "by" && v === "roadmap") { f.by = v; }
    });
    return f;
  }
  // toHash: the address that names the filters, "" for none.
  function toHash(f) {
    var h = [];
    if (f.assignee) { h.push("assignee=" + encodeURIComponent(f.assignee)); }
    if (f.tag) { h.push("tag=" + encodeURIComponent(f.tag)); }
    if (f.list) { h.push("list=" + encodeURIComponent(f.list)); }
    if (f.hidden) { h.push("hidden=1"); }
    if (f.later) { h.push("later=1"); }
    if (f.closed) { h.push("closed=1"); }
    if (f.by) { h.push("by=" + encodeURIComponent(f.by)); }
    return h.length ? "#" + h.join("&") : "";
  }
  root.brigadeBoardPage = { match: match, shown: shown, view: view, roadmapView: roadmapView, parseHash: parseHash, toHash: toHash };
  if (typeof document === "undefined") { return; }

  var data = JSON.parse(document.getElementById("board-data").textContent);
  function byId(id) { return document.getElementById(id); }
  function el(tag, cls, text) {
    var e = document.createElement(tag);
    if (cls) { e.className = cls; }
    if (text !== undefined) { e.textContent = text; }
    return e;
  }
  function addOption(select, value, label) {
    var o = el("option", null, label);
    o.value = value;
    select.appendChild(o);
  }
  var fAssignee = byId("f-assignee"), fTag = byId("f-tag"), fList = byId("f-list"), fHidden = byId("f-hidden"), fLater = byId("f-later"), fClosed = byId("f-closed"), fBy = byId("f-by");
  data.assignees.forEach(function (a) { addOption(fAssignee, "=" + a.key, a.name); });
  data.tags.forEach(function (t) { addOption(fTag, "=" + t.key, t.name); });
  data.lists.forEach(function (l) { addOption(fList, l.key, l.name + (l.hidden ? " (hidden)" : "") + (l.gone ? " (no longer a list)" : "")); });
  if (data.team) {
    byId("title").textContent = "Brigade Board: " + data.team;
    document.title = "Brigade Board: " + data.team;
  }
  byId("generated").textContent = "Written " + data.generated + " from the board folder on this machine." +
    (data.latest ? " Its newest change is from " + data.latest + "." : "");

  function filters() {
    return { assignee: fAssignee.value, tag: fTag.value, list: fList.value, hidden: fHidden.checked, later: fLater.checked, closed: fClosed.checked, by: fBy.value };
  }
  function listName(key) {
    var name = key;
    data.lists.forEach(function (l) { if (l.key === key) { name = l.name; } });
    return name;
  }
  // meta: a work item's assignee, list, tags and flags, as a card and the
  // dialog show them.
  function meta(it, inList) {
    var m = el("div", "meta");
    m.appendChild(el("span", "who", it.assignee !== "" ? it.assignee : "nobody"));
    if (inList) { m.appendChild(el("span", "chip", inList)); }
    if (it.urgent) { m.appendChild(el("span", "urgent", "! Urgent")); }
    it.tags.forEach(function (t) { m.appendChild(el("span", "chip", t)); });
    if (it.kind === "roadmap") { m.appendChild(el("span", "kind-flag", "roadmap item")); }
    if (it.how) { m.appendChild(el("span", "closed-flag", it.how)); }
    return m;
  }
  // card: one work item. inList is the name of its list, shown as a chip
  // where the cards are not grouped by list. A card with more to read
  // opens it in the dialog, over the board: a click, Enter or Space.
  function card(it, inList) {
    var c = el("article", "card" + (it.closed ? " closed" : ""));
    var line = el("div");
    line.appendChild(el("span", "num", "#" + it.number));
    line.appendChild(el("span", "title", it.title));
    c.appendChild(line);
    c.appendChild(meta(it, inList));
    if (it.waits) { c.appendChild(el("div", "waits", it.waits)); }
    if (it.description === "" && !it.elsewhere && it.comments.length === 0) { return c; }
    c.className += " openable";
    c.tabIndex = 0;
    c.setAttribute("role", "button");
    c.setAttribute("aria-haspopup", "dialog");
    c.addEventListener("click", function () { openDetail(it, c); });
    c.addEventListener("keydown", function (e) {
      // A key with Alt, Ctrl or the command key is the browser's own.
      if (e.altKey || e.ctrlKey || e.metaKey) { return; }
      if (e.key === "Enter" || e.key === " ") { e.preventDefault(); openDetail(it, c); }
    });
    return c;
  }
  // openDetail: the work item whole in the dialog, at the dialog's full
  // width: its description, then its comments. The dialog is a modal one,
  // so the browser closes it on Escape; Close and a click outside it
  // close it too. The card it came from then has the focus again.
  var dialog = byId("detail");
  var from = null, pressedOutside = false;
  function openDetail(it, c) {
    from = c;
    byId("d-title").textContent = "#" + it.number + " " + it.title;
    var m = byId("d-meta");
    m.textContent = "";
    m.appendChild(meta(it, listName(it.list)));
    if (it.waits) { m.appendChild(el("div", "waits", it.waits)); }
    if (it.beside) { m.appendChild(el("div", "waits", it.beside)); }
    var body = byId("d-body");
    body.textContent = "";
    if (it.description !== "") { body.appendChild(el("p", "text", it.description)); }
    if (it.elsewhere) { body.appendChild(el("p", "text", it.elsewhere)); }
    if (it.comments.length > 0) {
      body.appendChild(el("h3", "d-section", "Comments"));
      it.comments.forEach(function (cm) {
        var w = el("div", "comment");
        w.appendChild(el("div", "by", cm.at + (cm.by ? " by " + cm.by : "") + (cm.session ? " (session " + cm.session + ")" : "") + (cm["for"] ? ", for " + cm["for"] : "")));
        w.appendChild(el("p", "text", cm.text));
        body.appendChild(w);
      });
    }
    body.appendChild(el("div", "by", "updated " + it.updated));
    pressedOutside = false;
    dialog.showModal();
    dialog.scrollTop = 0;
    byId("d-close").focus();
  }
  byId("d-close").addEventListener("click", function () { dialog.close(); });
  // A click outside the dialog is a click on its backdrop, which is the
  // dialog element itself. The dialog is also the target of a click on
  // its own scroll bar and on its border, so the pointer's place decides:
  // outside is outside the dialog's box. The press must be there too: a
  // selection of text that ends outside the dialog does not close it.
  function outsideDialog(e) {
    if (e.target !== dialog) { return false; }
    var r = dialog.getBoundingClientRect();
    return e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom;
  }
  dialog.addEventListener("mousedown", function (e) { pressedOutside = outsideDialog(e); });
  dialog.addEventListener("click", function (e) {
    var out = pressedOutside && outsideDialog(e);
    pressedOutside = false;
    if (out) { dialog.close(); }
  });
  dialog.addEventListener("close", function () { if (from && from.focus) { from.focus(); } });
  // renderRoadmap: one column for each roadmap item, in order, headed by
  // its number, its title and how far it is, then one for the work items
  // under none.
  function renderRoadmap(f) {
    var v = roadmapView(data, f);
    var board = byId("board");
    board.textContent = "";
    var total = 0;
    v.groups.forEach(function (g) {
      total += g.items.length;
      var r = g.roadmap;
      var col = el("section", "column");
      var h = el("h2");
      if (r) {
        h.appendChild(el("span", "num", "#" + r.number));
        h.appendChild(document.createTextNode(r.title + " "));
        h.appendChild(el("span", "count", r.total === 0 ? "(no work items)" : "(" + r.counts + ")"));
        if (r.how) { h.appendChild(el("span", "flag", " " + r.how)); }
      } else {
        h.appendChild(document.createTextNode("Under no roadmap item "));
        h.appendChild(el("span", "count", "(" + g.items.length + ")"));
      }
      col.appendChild(h);
      var cards = el("div", "cards");
      // The heading's own card, when there is more of it to read.
      data.items.forEach(function (it) {
        if (r && it.kind === "roadmap" && it.number === r.number && (it.description !== "" || it.elsewhere || it.comments.length > 0)) { cards.appendChild(card(it)); }
      });
      if (g.items.length === 0) { cards.appendChild(el("p", "empty", "no work items shown")); }
      g.items.forEach(function (it) { cards.appendChild(card(it, listName(it.list))); });
      col.appendChild(cards);
      board.appendChild(col);
    });
    var shownGroups = v.groups.length - 1;
    var under = total - v.groups[shownGroups].items.length;
    var text = total + (total === 1 ? " work item shown: " : " work items shown: ") + under + " under " +
      shownGroups + (shownGroups === 1 ? " roadmap item" : " roadmap items") + ", " + (total - under) + " under none";
    if (data.roadmap.length === 0) { text += ": brigade roadmap add adds one"; }
    if (v.left > 0) { text += "; in hidden lists not shown: " + v.left; }
    byId("summary").textContent = text;
  }
  // hashLost: this browser refused to put the filters in the address, so
  // a reload would lose them; the page's own reload then waits.
  var hashLost = false;
  function render() {
    var f = filters();
    var hash = toHash(f);
    try { history.replaceState(null, "", hash || location.pathname); } catch (e) { hashLost = true; /* a browser that refuses it for a file: page keeps the filters until a reload */ }
    if (f.by === "roadmap") { renderRoadmap(f); return; }
    var v = view(data, f);
    var board = byId("board");
    board.textContent = "";
    var total = 0;
    v.columns.forEach(function (column) {
      var l = column.list, items = column.items;
      total += items.length;
      var col = el("section", "column" + (l.hidden ? " hidden" : "") + (l.gone ? " gone" : ""));
      var h = el("h2");
      h.appendChild(document.createTextNode(l.name + " "));
      h.appendChild(el("span", "count", "(" + items.length + ")"));
      if (l.hidden) { h.appendChild(el("span", "flag", " hidden")); }
      if (l.gone) { h.appendChild(el("span", "flag", " no longer a list")); }
      col.appendChild(h);
      var cards = el("div", "cards");
      if (items.length === 0) { cards.appendChild(el("p", "empty", "no work items")); }
      items.forEach(function (it) { cards.appendChild(card(it)); });
      col.appendChild(cards);
      board.appendChild(col);
    });
    var text = total + (total === 1 ? " work item shown" : " work items shown");
    if (v.left.length > 0) { text += "; in hidden lists not shown: " + v.left.join(", "); }
    byId("summary").textContent = text;
  }
  function restore() {
    var f = parseHash(location.hash, data);
    fAssignee.value = f.assignee; fTag.value = f.tag; fList.value = f.list; fHidden.checked = f.hidden; fLater.checked = f.later; fClosed.checked = f.closed; fBy.value = f.by;
  }
  byId("filters").addEventListener("change", render);
  window.addEventListener("hashchange", function () { restore(); render(); });
  restore();
  render();

  // The page that a session's watcher writes again reloads itself (work
  // item 501, ADR 0047): the page cannot read the board, its policy
  // refusing every fetch, so it loads its own file again. A page --out
  // named has no reload and keeps a snapshot's footer.
  if (!data.reload) { return; }
  var foot = byId("footnote");
  foot.textContent = "This page is read-only. Change a work item with ";
  foot.appendChild(el("code", null, "brigade work-item"));
  foot.appendChild(document.createTextNode(". A session of this team on this machine writes this page again at its heartbeat when the board changes, and the page reloads itself."));
  var every = 30000, loadedAt = Date.now(), timer = null;
  // The scroll position survives a reload through sessionStorage, keyed by
  // the page's path (every file: page may share one storage origin) and
  // holding numbers only. A browser that refuses the storage still
  // reloads; only the position is lost.
  var spot = "brigade-board-page-scroll:" + location.pathname;
  function storage() { try { return window.sessionStorage; } catch (e) { return null; } }
  (function () {
    var s = storage(), v = null;
    try { v = s && JSON.parse(s.getItem(spot) || "null"); if (s) { s.removeItem(spot); } } catch (e) { v = null; }
    if (!v || typeof v.x !== "number" || typeof v.y !== "number" || typeof v.bx !== "number") { return; }
    window.scrollTo(v.x, v.y);
    byId("board").scrollLeft = v.bx;
  })();
  // busy: a moment the member is in the middle of something, which a
  // reload would undo: the dialog open, a filter with the focus that was
  // used lately (a select keeps the focus after a choice, so the focus
  // alone would stop the reload for good), text selected, or filters the
  // address could not take.
  var filterUsed = 0;
  ["pointerdown", "keydown", "change", "focusin"].forEach(function (type) {
    byId("filters").addEventListener(type, function () { filterUsed = Date.now(); });
  });
  function busy() {
    if (dialog.open) { return true; }
    var a = document.activeElement;
    if (a && a !== document.body && byId("filters").contains(a) && Date.now() - filterUsed < 2 * every) { return true; }
    if (hashLost && toHash(filters()) !== location.hash) { return true; }
    var sel = window.getSelection ? window.getSelection() : null;
    return !!(sel && !sel.isCollapsed && String(sel) !== "");
  }
  function reload() {
    if (busy()) { return; }
    var s = storage();
    try { if (s) { s.setItem(spot, JSON.stringify({ x: window.scrollX, y: window.scrollY, bx: byId("board").scrollLeft })); } } catch (e) { /* the position is lost, the reload is not */ }
    location.reload();
  }
  // The timer runs only while the tab is visible. A tab that becomes
  // visible again reloads at once when the page is older than the interval.
  function arm() {
    if (timer !== null) { clearInterval(timer); timer = null; }
    if (document.visibilityState !== "visible") { return; }
    if (Date.now() - loadedAt >= every) { reload(); }
    timer = setInterval(reload, every);
  }
  document.addEventListener("visibilitychange", arm);
  arm();
})(this);
`
