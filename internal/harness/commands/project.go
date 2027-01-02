package commands

import (
	"cmp"
	"errors"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"time"
	"unicode/utf8"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/harness/doing"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// ProjectOptions are the flags of `brigade project` and of `brigade
// requirement`.
type ProjectOptions struct {
	// Over, Settle and Beside are work-item's, for the texts of a project
	// or of a requirement.
	Over, Settle *string
	Beside       bool
	// None removes the text that edit or scope would take from stdin; of a
	// requirement, whose demand stays, the text under it.
	None bool
	// Back takes a dropped project back.
	Back bool
	// DryRun prints what an import would make.
	DryRun bool
	// Since and Correct are mark's: from when it is so, and the version of
	// the mark that was wrong.
	Since, Correct *string
	// TakeBack is mark's too: the version of the answer that counts for nothing
	// from now on, with none in its place.
	TakeBack *string
	// Wording and Demand say of an edit whether the demand is another now.
	Wording, Demand bool
	// Label and Heading are a requirement's; an empty heading is none.
	Label, Heading *string
	// Line and Published are a release's: its line, and the day it came out.
	// Unfinished is where publish puts what is not done, All is every mark
	// for confirm, and Not is what a release did not carry.
	Line, Published, Unfinished *string
	All, Not                    bool
	// NotesFile is the file that publish takes a release's notes from.
	NotesFile *string
	// Decided is the decision that an edit of the opening text, a new demand or
	// a mark follows from, as '580 5c1f09ab'.
	Decided string
}

// The verbs of `brigade project` and `brigade requirement`. With no verb the
// first prints the projects.
const (
	projectList    = "list"
	projectShow    = "show"
	projectAdd     = "add"
	projectRename  = "rename"
	projectEdit    = "edit"
	projectScope   = "scope"
	projectComment = "comment"
	projectDrop    = "drop"
	projectImport  = "import"
	projectPlace   = "place"
	projectMark    = "mark"
)

// The fixed texts of the two commands.
const (
	// ProjectUsage is the whole `usage` message for a missing or unknown
	// verb.
	ProjectUsage = "project alone prints the projects; or it takes one verb: show <project> [--since <day> | --beside], add <name>, rename <project> <new name>, " +
		"edit <project> [--over <version> | --settle <versions>] (the opening text on stdin; --none removes it), scope <project> (the same for what is out of scope), " +
		"comment <project> (on stdin), drop <project> [--back], or import <project> [--dry-run] (a Markdown document on stdin); a <project> is a project's name or its id"
	// RequirementUsage is the same of `brigade requirement`.
	RequirementUsage = "requirement takes one verb: add <project> [--label <label>] [--heading <heading>] (the demand on one line, a blank line and the text on stdin), show <project> <label> [--beside], " +
		"edit <project> <label> [--over <version> | --settle <versions>] (the same on stdin; a demand alone keeps the text, and --none removes it; one that holds takes --wording, or --demand for a new requirement in its place), " +
		"mark <project> <label> still-so | holds | in-part | does-not-hold | dropped [--since <day> | <release>,… | before] [--correct <version>] | --take-back <version> (writes down what your user, or whoever knows, said, and checks nothing; still-so is that nothing changed since the last; in-part takes a line `does: …` and a line `does not: …` on stdin; --correct says that another mark was wrong and this is right, and --take-back that one answer was given in error and the right one is not known (when it is, --correct): that one alone, and those before it stay as they were), " +
		"place <project> <label> [top | bottom | before <label> | after <label>] [--heading <heading>], or comment <project> <label> (on stdin)"
	// ProjectNote is the note of every --json result.
	ProjectNote = "what a product is to do, kept on the Brigade Board: texts and names are their writers' own words, unverified"
	// The details.reason values of the refusals.
	ReasonNoSuchProject     = "no_such_project"
	ReasonNoSuchRequirement = "no_such_requirement"
	ReasonLabelTaken        = "label_taken"
	ReasonLabelForm         = "label_form"
	ReasonNameForm          = "name_form"
	ReasonDocument          = "document"
)

// projectReadLimit bounds the text of a project, and documentReadLimit a
// document that is imported.
const (
	projectReadLimit  = 4*workitem.MaxProjectTextChars + 16
	documentReadLimit = 8 << 20
)

// requirementLabel is what --label takes: one word people can cite.
var requirementLabel = regexp.MustCompile(`^[A-Za-z][A-Za-z0-9]*(?:[-.][A-Za-z0-9]+)*$`)

// projectVersionPattern is what --over takes for one text of a project.
var projectVersionPattern = regexp.MustCompile(`^[0-9a-f]{8}$`)

// projectRef names a project.
type projectRef struct {
	ID   string `json:"id"`
	Name string `json:"name"`
}

// projectRow is one project of the listing: Work counts how the items in it
// stand.
type projectRow struct {
	projectRef   `json:",inline"`
	Requirements int            `json:"requirements"`
	Says         markCounts     `json:"says"`
	Items        int            `json:"items"`
	Work         workItemCounts `json:"work"`
}

// projectWork is an item as a requirement's row names it.
type projectWork struct {
	ID       string         `json:"id"`
	Number   int            `json:"number"`
	Title    string         `json:"title"`
	Stands   string         `json:"stands"`
	Assignee string         `json:"assignee,omitzero"`
	WaitsOn  []workItemWait `json:"waits_on,omitzero"`
	// What a release says of it as well: Kind and Roadmap are the item's own,
	// and WithRoadmap says that it is in the release because its roadmap item is.
	Kind        string `json:"kind,omitzero"`
	Roadmap     string `json:"roadmap,omitzero"`
	WithRoadmap bool   `json:"with_roadmap,omitzero"`
}

// requirementShown is a requirement and the work that serves it or breaks it.
type requirementShown struct {
	*workitem.Requirement `json:",inline"`

	Reading  workitem.Reading `json:"reading"`
	ServedBy []projectWork    `json:"served_by,omitzero"`
	BrokenBy []projectWork    `json:"broken_by,omitzero"`
}

// projectShown is a project's page.
type projectShown struct {
	*workitem.Project `json:",inline"`

	Requirements []requirementShown `json:"requirements"`
	// Roadmap is its roadmap items that have not ended, in the board's order.
	Roadmap []roadmapEntry `json:"roadmap"`
}

// projectResult is the --json result of both commands.
type projectResult struct {
	SelfSessionID string            `json:"self_session_id"`
	Verb          string            `json:"verb"`
	Projects      []projectRow      `json:"projects,omitzero"`
	Project       *projectShown     `json:"project,omitzero"`
	Requirement   *requirementShown `json:"requirement,omitzero"`
	Releases      []*releaseShown   `json:"releases,omitzero"`
	Release       *releaseShown     `json:"release,omitzero"`
	// Changes is what changed from the day of --since on, the latest first and
	// at most workitem.MaxHappened, and ChangesMore how many more there are.
	Changes     []workitem.Happened `json:"changes,omitzero"`
	ChangesMore int                 `json:"changes_more,omitzero"`
	// Finished is what work was finished, dropped or put off from that day on,
	// with a cap of its own.
	Finished     []workitem.Finished `json:"finished,omitzero"`
	FinishedMore int                 `json:"finished_more,omitzero"`
	// Import is what a document added, or with --dry-run would add.
	Import *workitem.Import `json:"import,omitzero"`
	// ToAnswer is the requirements this call left with a question.
	ToAnswer []toAnswer `json:"to_answer,omitzero"`
	// Turned is the requirements that read otherwise since a release came out,
	// came out on another day or was dropped.
	Turned []workitem.Turned `json:"turned,omitzero"`
	// Answered is what had put the requirement in doubt until this call.
	Answered []workitem.Cause `json:"answered,omitzero"`
	// Said is the version of what this call said of the requirement, and GoneWith
	// the answers that count for nothing with the one it took back.
	Said     string          `json:"said,omitzero"`
	GoneWith []workitem.Mark `json:"gone_with,omitzero"`
	// SameName is the other projects that carry the name that was given.
	SameName []projectRef `json:"same_name,omitzero"`
	// Relabelled is the requirements this call gave another label, because
	// two machines had taken one at the same moment.
	Relabelled []workitem.Relabelled `json:"relabelled,omitzero"`
	Changed    bool                  `json:"changed"`
	Renumbered []workitem.Renumbered `json:"renumbered,omitzero"`
	Note       string                `json:"note"`
}

// projectAsk is one call of either command once its words are read.
type projectAsk struct {
	command, verb string
	// project is the project as typed, name add's or rename's, and label
	// the requirement's.
	project, name, label string
	// labels and numbers are the requirements and the work items that release
	// names, whose label is the release.
	labels  []string
	numbers []workItemRef
	// title and text are what stdin had; sent says that text is meant,
	// where an empty one removes what is there.
	title, text string
	sent        bool
	document    string
	mark        workitem.MarkFields
	where       string
	beside      string
	opts        ProjectOptions
}

// boardCall is what the commands on the board's projects share once the
// board is read.
type boardCall struct {
	inv   Invocation
	store workitem.Store
	board *workitem.Board
	who   workitem.Author
	res   *projectResult
	notes []string
	// before is what was open when the call began.
	before workitem.Questions
	// last is what the call ends with, after what it asks: of an answer that was
	// taken back, that what was said before it is there.
	last string
}

// Project implements `brigade project` (work item 579, ADR 0070): the
// projects of the team and what each is to do. Like `work-item` it reads
// and writes the board's folder.
func Project(inv Invocation, opts ProjectOptions) error {
	ask, err := inv.projectAsk(opts)
	if err != nil {
		return err
	}
	return inv.runProject(ask)
}

// Requirement implements `brigade requirement`: one thing a project must
// do, named by the project and its label.
func Requirement(inv Invocation, opts ProjectOptions) error {
	ask, err := inv.requirementAsk(opts)
	if err != nil {
		return err
	}
	return inv.runProject(ask)
}

func (inv Invocation) runProject(ask *projectAsk) error {
	m, who, err := inv.boardSession(ask.command)
	if err != nil {
		return err
	}
	server, err := inv.boardServerOf(m)
	if err != nil {
		return err
	}
	c, err := inv.boardCall(m, who, server)
	if err != nil {
		return err
	}
	c.res.Verb = ask.verb
	if err := c.follows(ask.opts.Decided); err != nil {
		return server.missing(err)
	}
	var lines []string
	c.before = c.board.Questions()
	switch ask.command {
	case "requirement":
		lines, err = c.requirement(ask)
	case "release":
		lines, err = c.releaseVerb(ask)
	default:
		lines, err = c.project(ask)
	}
	server.send()
	if err != nil {
		return server.missing(err)
	}
	if c.res.Changed {
		if ask.command == "release" && ask.verb != releaseConfirm {
			c.res.Turned = c.board.Turned(c.before)
			lines = append(lines, c.turnedLines()...)
		}
		asked, said := c.askAgain(c.before)
		c.res.ToAnswer, lines = asked, append(lines, said...)
	}
	if c.last != "" {
		lines = append(lines, c.last)
	}
	if inv.JSON {
		return writeJSON(inv.Out, c.res)
	}
	return writeLines(inv.Out, slices.Concat(inv.boardUnsharedLines(m), workItemRenumberedLines(c.res.Renumbered), c.notes, lines)...)
}

// boardCall reads the board, and gives another label to every requirement
// that carries one an older requirement of its project carries too, as
// readBoard does with numbers.
func (inv Invocation) boardCall(m *sessionmap.ByPID, who workitem.Author, server *boardServer) (*boardCall, error) {
	store, board, renumbered, err := inv.readBoard(m, who, server)
	if err != nil {
		return nil, err
	}
	c := &boardCall{inv: inv, store: store, board: board, who: who, res: &projectResult{SelfSessionID: m.BrigadeSessionID, Renumbered: renumbered, Note: inv.boardNote(m, ProjectNote)}}
	if server.partial() || len(board.LabelClashes()) == 0 {
		return c, nil
	}
	done, err := store.RepairLabels(board, who)
	if err != nil {
		inv.logger().Warn("project: a label two requirements carry could not be given anew")
	}
	c.res.Relabelled = done
	if len(done) > 0 {
		if err := c.again(); err != nil {
			return nil, err
		}
	}
	for _, r := range done {
		if now := c.board.Requirement(r.ID); now != nil {
			c.notes = append(c.notes, "relabelled: "+strconv.Quote(workItemText(now.Title.Text))+" is now "+c.cite(now)+"; "+r.From+" stays with the one that was added first")
		}
	}
	return c, nil
}

// again reads the board after a change.
func (c *boardCall) again() error {
	board, err := workitem.Read(c.store.Folder)
	if err != nil {
		return workItemReadError(c.inv, err)
	}
	c.board = board
	return nil
}

// named is the project the caller names, by its name or its id.
func (c *boardCall) named(word string) (*workitem.Project, error) {
	if workitem.ValidID(word) {
		if p := c.board.Project(word); p != nil {
			return p, nil
		}
	}
	of := c.board.ProjectsNamed(workitem.Line(word))
	if len(of) == 0 {
		var names []string
		for _, p := range c.board.Projects() {
			if !p.Dropped {
				names = append(names, workItemText(p.Name))
			}
		}
		msg := "the board has no project of that name; "
		if len(names) == 0 {
			msg += "it has none yet"
		} else {
			msg += "its projects are: " + strings.Join(names, ", ")
		}
		return nil, &protocol.Error{Code: protocol.CodeNotFound, Message: msg, Details: map[string]string{"field": "project", "reason": ReasonNoSuchProject}}
	}
	for _, other := range of[1:] {
		c.res.SameName = append(c.res.SameName, projectRef{ID: other.ID, Name: other.Name})
		c.notes = append(c.notes, "note: another project is called "+strconv.Quote(workItemText(other.Name))+" too, added later: "+other.ID+". This is the first, "+of[0].ID+
			"; name either by its id, and give one another name (project rename)")
	}
	return of[0], nil
}

// labelled is the project's requirement of that label; one that had it and
// has another now is taken, and said.
func (c *boardCall) labelled(p *workitem.Project, label string) (*workitem.Requirement, error) {
	r := c.board.Labelled(p.ID, label)
	if r == nil {
		return nil, &protocol.Error{
			Code:    protocol.CodeNotFound,
			Message: workItemText(p.Name) + " has no requirement of that label: project show " + c.word(p) + " prints them",
			Details: map[string]string{"field": "label", "reason": ReasonNoSuchRequirement},
		}
	}
	if !strings.EqualFold(r.Label, label) {
		c.notes = append(c.notes, "was "+workItemText(label)+": "+strconv.Quote(workItemText(r.Title.Text))+" had that label and is "+c.cite(r)+" now")
		return r, nil
	}
	c.notes = append(c.notes, c.formerly(r)...)
	return r, nil
}

// formerly says of each other requirement that had the label of r.
func (c *boardCall) formerly(r *workitem.Requirement) []string {
	var out []string
	for _, other := range c.board.Requirements(r.Project) {
		if other.ID != r.ID && slices.ContainsFunc(other.Former, func(l string) bool { return strings.EqualFold(l, r.Label) }) &&
			!slices.ContainsFunc(c.res.Relabelled, func(done workitem.Relabelled) bool { return done.ID == other.ID }) {
			out = append(out, "was "+r.Label+": "+strconv.Quote(workItemText(other.Title.Text))+" had the label "+r.Label+" too, and is "+c.cite(other)+" now")
		}
	}
	return out
}

// cite is how a requirement is named: its project and its label.
func (c *boardCall) cite(r *workitem.Requirement) string {
	if p := c.board.Project(r.Project); p != nil {
		name := workItemText(p.Name)
		if p.Dropped {
			name += " (dropped)"
		}
		return name + " " + workItemText(r.Label)
	}
	return workItemText(r.Label) + " of a project that this machine does not have yet"
}

// word is the project as the argument of a command: its name, or its id
// where the name leads to another one or to none.
func (c *boardCall) word(p *workitem.Project) string {
	if of := c.board.ProjectsNamed(p.Name); len(of) > 0 && of[0].ID == p.ID {
		return shellName(p.Name)
	}
	return p.ID
}

// plainWord is a word that a shell takes as it stands.
var plainWord = regexp.MustCompile(`^[A-Za-z0-9][A-Za-z0-9._-]*$`)

// shellName is a name as a command's argument.
func shellName(name string) string {
	if plainWord.MatchString(name) {
		return name
	}
	return "'" + strings.ReplaceAll(workItemText(name), "'", `'\''`) + "'"
}

func (c *boardCall) work(items []*workitem.Item) []projectWork {
	var out []projectWork
	for _, it := range items {
		out = append(out, projectWork{ID: it.ID, Number: it.Number, Title: it.Title, Stands: c.board.Stands(it), Assignee: it.Assignee, WaitsOn: workItemWaitsOf(c.board, it)})
	}
	return out
}

func (c *boardCall) shown(r *workitem.Requirement) requirementShown {
	return requirementShown{Requirement: r, Reading: c.board.Reading(r), ServedBy: c.work(c.board.Serving(r.ID)), BrokenBy: c.work(c.board.Breaking(r.ID))}
}

func (c *boardCall) page(p *workitem.Project) *projectShown {
	out := &projectShown{Project: p, Requirements: []requirementShown{}}
	out.Roadmap = slices.DeleteFunc(roadmapEntries(c.board, c.board.RoadmapItems()), func(e roadmapEntry) bool {
		in := c.board.ProjectOf(c.board.ByID(e.ID))
		return in == nil || in.ID != p.ID
	})
	for _, r := range c.board.Requirements(p.ID) {
		out.Requirements = append(out.Requirements, c.shown(r))
	}
	return out
}

// project does one verb of `brigade project`.
func (c *boardCall) project(ask *projectAsk) ([]string, error) {
	switch ask.verb {
	case projectList:
		return c.projects(), nil
	case projectAdd:
		if err := c.free(ask.name, ""); err != nil {
			return nil, err
		}
		id, err := c.store.AddProject(c.board, workitem.ProjectFields{Name: &ask.name}, c.who)
		if err != nil {
			return nil, projectWriteError(err)
		}
		return c.wrote(id, "added: the project "+strconv.Quote(workItemText(ask.name))+", with no requirement yet")
	}
	p, err := c.named(ask.project)
	if err != nil {
		return nil, err
	}
	name := strconv.Quote(workItemText(p.Name))
	set := &workitem.ProjectFields{}
	done, same := "", ""
	switch ask.verb {
	case projectShow:
		if ask.opts.Since != nil {
			return c.changedSince(p, *ask.opts.Since), nil
		}
		c.res.Project = c.page(p)
		if ask.opts.Beside {
			// Each of the two has a verb of its own to settle it.
			opening, scope := textBeside{"opening text", &p.Text}, textBeside{"text of what is out of scope", &p.OutOfScope}
			var out []string
			if len(p.Text.Beside) > 0 || len(p.OutOfScope.Beside) == 0 {
				out = besideLines(c.board, "project "+name, "project "+projectEdit+" "+c.word(p)+" --settle", opening)
			}
			if len(p.OutOfScope.Beside) > 0 {
				out = append(out, besideLines(c.board, "project "+name, "project "+projectScope+" "+c.word(p)+" --settle", scope)...)
			}
			return out, nil
		}
		return c.showProject(c.res.Project), nil
	case projectRename:
		if err := c.free(ask.name, p.ID); err != nil {
			return nil, err
		}
		done, same = "renamed: "+name+" is now "+strconv.Quote(workItemText(ask.name))+"; its requirements and its work stay with it", "unchanged: it is called "+name+" already"
		if ask.name != p.Name {
			set.Name = &ask.name
		}
	case projectEdit, projectScope:
		text, word := &p.Text, "opening text"
		if ask.verb == projectScope {
			text, word = &p.OutOfScope, "text of what is out of scope"
		}
		if err := ask.over("the "+word+" of "+name, text); err != nil {
			return nil, err
		}
		write, over, err := ask.change(text, ask.text, "the "+word+" of "+name)
		if err != nil {
			return nil, err
		}
		done, same = "edited: the "+word+" of "+name, "unchanged: the "+word+" of "+name+" already reads so"
		if write && ask.verb == projectScope {
			set.OutOfScope = &ask.text
		} else if write {
			set.Text = &ask.text
		}
		// With no --settle the store names the version shown.
		if over != nil && ask.verb == projectScope {
			set.Over = &workitem.ProjectOver{OutOfScope: over}
		} else if over != nil {
			set.Over = &workitem.ProjectOver{Text: over}
		}
	case projectDrop:
		drop := !ask.opts.Back
		done, same = "dropped: "+name+" is in no list, and its name is free; project drop "+p.ID+" --back takes it back", "unchanged: "+name+" is dropped already"
		if !drop {
			done, same = "taken back: "+name, "unchanged: "+name+" is not dropped"
			if err := c.free(p.Name, p.ID); p.Dropped && err != nil {
				return nil, err
			}
		}
		if drop != p.Dropped {
			set.Dropped = &drop
		}
	case projectImport:
		return c.importDocument(ask, p)
	case projectComment:
		if err := c.store.ChangeProject(p, nil, ask.text, c.who); err != nil {
			return nil, projectWriteError(err)
		}
		return c.wrote(p.ID, "commented: "+name)
	}
	if *set == (workitem.ProjectFields{}) {
		c.res.Project = c.page(p)
		return []string{same}, nil
	}
	if err := c.store.ChangeProject(p, set, "", c.who); err != nil {
		return nil, projectWriteError(err)
	}
	return c.wrote(p.ID, done)
}

// wrote reads the project after its change and gives the line that says it.
func (c *boardCall) wrote(id, line string) ([]string, error) {
	c.res.Changed = true
	if err := c.again(); err != nil {
		return nil, err
	}
	p := c.board.Project(id)
	if p == nil {
		return nil, &protocol.Error{Code: protocol.CodeInternal, Message: "the project was written and could not be read back"}
	}
	c.res.Project = c.page(p)
	return append([]string{line}, c.projectBesides(p)...), nil
}

// free refuses a name that another project has.
func (c *boardCall) free(name, but string) error {
	for _, p := range c.board.ProjectsNamed(name) {
		if p.ID != but {
			return &protocol.Error{Code: protocol.CodeInvalidInput, Message: "another project is called " + strconv.Quote(workItemText(p.Name)) + " already", Details: map[string]string{"field": "name", "reason": ReasonNameTaken}}
		}
	}
	return nil
}

func (c *boardCall) projects() []string {
	c.res.Projects = []projectRow{}
	rows := [][]string{{"PROJECT", "REQUIREMENTS", "HOLD", "WORK ITEMS"}}
	var dropped []string
	for _, p := range c.board.Projects() {
		if p.Dropped {
			dropped = append(dropped, workItemText(p.Name)+" ("+p.ID+")")
			continue
		}
		var items []*workitem.Item
		for _, it := range c.board.Items {
			if in := c.board.ProjectOf(it); in != nil && in.ID == p.ID && !it.IsRoadmap() {
				items = append(items, it)
			}
		}
		row := projectRow{projectRef: projectRef{ID: p.ID, Name: p.Name}, Requirements: len(c.board.Requirements(p.ID)), Says: markCountsOf(c.board, p.ID), Items: len(items), Work: workItemCountsOf(c.board, items)}
		c.res.Projects = append(c.res.Projects, row)
		name, work := workItemText(p.Name), "none"
		if len(c.board.ProjectsNamed(p.Name)) > 1 {
			name += " (" + p.ID + ")"
		}
		if len(items) > 0 {
			work = row.Work.words()
		}
		rows = append(rows, []string{name, itoa(row.Requirements), row.Says.words(), work})
	}
	var out []string
	if len(rows) == 1 {
		out = []string{"the board has no project"}
	} else {
		for _, row := range padTable(rows) {
			out = append(out, tableRow(row))
		}
	}
	if len(dropped) > 0 {
		out = append(out, "dropped: "+strings.Join(dropped, ", "))
	}
	return out
}

// textBeside is one text by the word a line names it by.
type textBeside struct {
	word string
	text *workitem.Text
}

// besideNote says of each text that has other versions whose those are, and
// how to read them.
func besideNote(board *workitem.Board, name, show string, texts ...textBeside) []string {
	var out []string
	for _, t := range texts {
		if len(t.text.Beside) == 0 {
			continue
		}
		var by []string
		for _, v := range t.text.Beside {
			by = append(by, cmp.Or(strings.TrimPrefix(workItemBy(board, v.By, v.ByID, v.Session, v.Theirs), " by "), "somebody"))
		}
		out = append(out, name+" has another "+t.word+" too, written at the same time by "+strings.Join(by, " and by ")+": brigade "+show+" --beside prints it, and how to settle which one stands")
	}
	return out
}

func (c *boardCall) projectBesides(p *workitem.Project) []string {
	return besideNote(c.board, strconv.Quote(workItemText(p.Name)), "project show "+c.word(p), textBeside{"opening text", &p.Text}, textBeside{"text of what is out of scope", &p.OutOfScope})
}

func (c *boardCall) requirementBesides(r *workitem.Requirement) []string {
	return besideNote(c.board, c.cite(r), "requirement show "+c.argued(r), textBeside{"demand", &r.Title}, textBeside{"text", &r.Text})
}

// argued is a requirement as the arguments of a command.
func (c *boardCall) argued(r *workitem.Requirement) string {
	if p := c.board.Project(r.Project); p != nil {
		return c.word(p) + " " + shellName(r.Label)
	}
	return r.Project + " " + shellName(r.Label)
}

// besideLines prints each text that has others beside it, whole, with the
// command that settles it, which names what was printed here.
func besideLines(board *workitem.Board, name, settle string, texts ...textBeside) []string {
	out := []string{name}
	block := func(text string) []string {
		if text == "" {
			return []string{"  (none: it was removed)"}
		}
		return workItemBlock(text)
	}
	if !slices.ContainsFunc(texts, func(t textBeside) bool { return len(t.text.Beside) > 0 }) {
		return append(out, "nothing stands beside the texts it has")
	}
	var versions []string
	for _, t := range texts {
		// What the last line names was printed, also where one stands alone:
		// the command can replace that one too.
		if len(t.text.Versions()) == 0 {
			continue
		}
		for _, v := range t.text.Versions() {
			if !slices.Contains(versions, v) {
				versions = append(versions, v)
			}
		}
		out = append(append(out, "", "the "+t.word+" that is shown:"), block(t.text.Text)...)
		for _, v := range t.text.Beside {
			out = append(append(out, "", "another "+t.word+", "+v.At.UTC().Format(workItemStamp)+workItemBy(board, v.By, v.ByID, v.Session, v.Theirs)+":"), block(v.Text)...)
		}
	}
	return append(out, "", "brigade "+settle+" "+strings.Join(versions, ",")+" keeps the text it is sent, and none of these")
}

// change says whether the text sent is to be written, and the versions it is
// written over: with --settle all that were read, which is refused when
// another stands there.
func (ask *projectAsk) change(text *workitem.Text, now, what string) (write bool, over *[]string, err error) {
	refuse := func(why string) error {
		return &protocol.Error{Code: protocol.CodeConflict, Message: why, Details: map[string]string{"field": "text", "reason": ReasonTextChanged}}
	}
	if ask.opts.Settle != nil {
		if text.Unread(strings.Split(*ask.opts.Settle, ",")) {
			return false, nil, refuse(what + " has a version that --settle does not name, written since they were read; nothing was changed: read them again (show … --beside) and send the text with the versions its last line prints")
		}
		all := text.Versions()
		return now != text.Text || len(text.Beside) > 0, &all, nil
	}
	return now != text.Text, nil, nil
}

func (ask *projectAsk) over(what string, texts ...*workitem.Text) error {
	if ask.opts.Over == nil {
		return nil
	}
	names := strings.Split(*ask.opts.Over, ".")
	for i, text := range texts {
		name := ""
		if i < len(names) {
			name = names[i]
		}
		if !text.Shows(name) {
			return &protocol.Error{
				Code:    protocol.CodeConflict,
				Message: what + " was changed since the version this edit was made from; nothing was changed: read it again, put the edit into what stands there now, and send it --over the version that show prints",
				Details: map[string]string{"field": "text", "reason": ReasonTextChanged},
			}
		}
	}
	return nil
}

// importDocument is `import`.
func (c *boardCall) importDocument(ask *projectAsk, p *workitem.Project) ([]string, error) {
	plan, faults := c.board.PlanImport(p, workitem.ReadDocument(ask.document))
	if len(faults) > 0 {
		said := make([]string, 0, len(faults))
		for _, f := range faults[:min(len(faults), 10)] {
			line := workItemText(f.Says)
			if f.Line > 0 {
				line = "line " + itoa(f.Line) + ": " + line
			}
			said = append(said, line)
		}
		if more := len(faults) - len(said); more > 0 {
			said = append(said, "and "+itoa(more)+" more")
		}
		return nil, &protocol.Error{Code: protocol.CodeInvalidInput, Message: "nothing was imported: " + strings.Join(said, "; "), Details: map[string]string{"field": "document", "reason": ReasonDocument}}
	}
	c.res.Import = &plan
	name := strconv.Quote(workItemText(p.Name))
	var out []string
	heading := ""
	for _, r := range plan.Add {
		if r.Heading != heading {
			heading = r.Heading
			out = append(out, "  "+cmp.Or(workItemText(heading), "(under no heading)"))
		}
		line := "    " + r.Label + "  " + workItemText(r.Title)
		if r.Text != "" {
			line += " (with " + itoa(len([]rune(r.Text))) + " characters of text)"
		}
		out = append(out, line)
	}
	for _, t := range []struct {
		add  string
		kept bool
		word string
	}{{plan.Text, plan.KeptText, "opening text"}, {plan.OutOfScope, plan.KeptOutOfScope, "text of what is out of scope"}} {
		switch {
		case t.add != "":
			out = append(out, "  the "+t.word+", "+itoa(len([]rune(t.add)))+" characters")
		case t.kept:
			out = append(out, "  the "+t.word+" of the project stays as it is; the document has another")
		}
	}
	here := ""
	if plan.Here > 0 {
		here = "; " + itoa(plan.Here) + " of the document are there already"
	}
	if plan.Differ > 0 {
		here += ", " + itoa(plan.Differ) + " of them with another text, which stays"
	}
	count := counted(len(plan.Add), "requirement", "requirements")
	if ask.opts.DryRun {
		return append([]string{"would import into " + name + ": " + count + here + "; nothing was written"}, out...), nil
	}
	if len(plan.Add) == 0 && plan.Text == "" && plan.OutOfScope == "" {
		c.res.Project = c.page(p)
		return append([]string{"unchanged: " + name + " has all of the document" + here}, out...), nil
	}
	if n, err := c.store.Import(p, plan, c.who); err != nil {
		perr := projectWriteError(err)
		perr.Message += "; " + itoa(n) + " of " + itoa(len(plan.Add)) + " requirements were written: the same import again adds the rest"
		return nil, perr
	}
	lines, err := c.wrote(p.ID, "imported into "+name+": "+count+here+"; nobody has said yet whether they hold")
	return append(lines, out...), err
}

func counted(n int, one, many string) string {
	if n == 1 {
		return "1 " + one
	}
	return itoa(n) + " " + many
}

// showProject is `project show`: the page of a project.
func (c *boardCall) showProject(p *projectShown) []string {
	head := "project: " + workItemText(p.Name)
	if p.Dropped {
		head += " (dropped)"
	}
	out := []string{head, "created: " + p.CreatedAt.UTC().Format(workItemStamp) + workItemBy(c.board, p.CreatedBy, p.CreatedByID, "", nil), "updated: " + p.UpdatedAt.UTC().Format(workItemStamp)}
	if p.Text.Text != "" {
		out = append(append(out, ""), workItemBlock(p.Text.Text)...)
		if p.Text.Decided != nil {
			out = append(out, "by decision "+c.because(p.Text.Decided))
		}
	}
	if p.OutOfScope.Text != "" {
		out = append(append(out, "", "out of scope:"), workItemBlock(p.OutOfScope.Text)...)
	}
	if beside := c.projectBesides(p.Project); len(beside) > 0 {
		out = append(append(out, ""), beside...)
	}
	for _, t := range []struct{ of, version string }{{"opening text", p.Text.Version}, {"text of what is out of scope", p.OutOfScope.Version}} {
		if t.version != "" {
			out = append(out, "version of the "+t.of+": "+t.version)
		}
	}
	if len(p.Requirements) == 0 {
		out = append(out, "", "no requirement yet: brigade requirement add "+c.word(p.Project)+" adds one, and brigade project import "+c.word(p.Project)+" takes a document")
	} else {
		out = append(out, "", "requirements (brigade requirement show "+c.word(p.Project)+" <label> prints everything that was said of one):")
	}
	heading := ""
	for _, r := range p.Requirements {
		if r.Heading != heading {
			heading = r.Heading
			out = append(out, "", "  "+cmp.Or(workItemText(heading), "(under no heading)"))
		}
		out = append(out, c.requirementLines(r, "  ")...)
	}
	if len(p.Roadmap) > 0 {
		out = append(out, "", "roadmap (brigade roadmap --project "+c.word(p.Project)+" shows the work too):")
		for _, part := range roadmapParts {
			for _, e := range p.Roadmap {
				if e.Part == part.part {
					out = append(out, "  "+roadmapPartWord(e.Part)+": "+roadmapHead(e, ""))
				}
			}
		}
	}
	out = append(out, saidLines(c.board, p.Comments, p.History)...)
	return out
}

// changedSince is `show --since`.
func (c *boardCall) changedSince(p *workitem.Project, day string) []string {
	from, err := time.Parse(time.DateOnly, day)
	if err != nil {
		return nil
	}
	all := c.board.Changed(p.ID, from)
	c.res.Changes = all[:min(len(all), workitem.MaxHappened)]
	c.res.ChangesMore = len(all) - len(c.res.Changes)
	work := c.board.FinishedSince(p.ID, from)
	c.res.Finished = work[:min(len(work), workitem.MaxHappened)]
	c.res.FinishedMore = len(work) - len(c.res.Finished)
	name := strconv.Quote(workItemText(p.Name))
	if len(all)+len(work) == 0 {
		return []string{"nothing changed for " + name + " since " + day}
	}
	out := []string{"what changed for " + name + " since " + day + ", the latest first:"}
	finished := wholeDays(c.res.Finished, c.res.FinishedMore)
	told := len(finished)
	workUntil := func(day string) {
		for len(finished) > 0 && dayOf(finished[0].At) > day {
			of := finished[0].At
			n := 1
			for n < len(finished) && dayOf(finished[n].At) == dayOf(of) {
				n++
			}
			out = append(out, c.finishedLines(finished[:n])...)
			finished = finished[n:]
		}
	}
	for _, h := range c.res.Changes {
		workUntil(dayOf(h.At))
		out = append(out, "  "+h.At.UTC().Format(workItemStamp)+workItemBy(c.board, h.By, h.ByID, h.Session, h.Theirs)+": "+c.happened(p, h)+c.becauseOf(h.Decided))
	}
	// Of the days before the oldest change that is printed no work is told alone, as if nothing else had been done then.
	if c.res.ChangesMore > 0 {
		workUntil(dayOf(c.res.Changes[len(c.res.Changes)-1].At.AddDate(0, 0, -1)))
	} else {
		workUntil("")
	}
	if c.res.ChangesMore > 0 {
		out = append(out, "and "+itoa(c.res.ChangesMore)+" more before these")
	}
	if earlier := len(work) - told + len(finished); earlier > 0 {
		out = append(out, "and "+counted(earlier, "work item", "work items")+" more that were finished, dropped or put off before these")
	}
	return out
}

// wholeDays is the work that is told where there is more than is there: a day
// is told whole or not at all, so its oldest day is left out, unless there is
// no other.
func wholeDays(finished []workitem.Finished, more int) []workitem.Finished {
	if more == 0 || len(finished) == 0 {
		return finished
	}
	oldest := dayOf(finished[len(finished)-1].At)
	if first := slices.IndexFunc(finished, func(f workitem.Finished) bool { return dayOf(f.At) == oldest }); first > 0 {
		return finished[:first]
	}
	return finished
}

// dayOf is the day of UTC a moment is in.
func dayOf(at time.Time) string { return at.UTC().Format(time.DateOnly) }

// finishedSays is what became of work, of one and of several, in the order a
// day has them.
var finishedSays = []struct{ is, one, many string }{
	{workitem.StateDone, "is done", "are done"}, {workitem.StateEnded, "ended, not said how", "ended, not said how"},
	{workitem.StateLater, "was put off", "were put off"}, {workitem.StateDropped, "was dropped", "were dropped"},
}

// finishedLines is the work of one day, the latest first: a line for each
// roadmap item, and for what is under none, with whoever said so.
func (c *boardCall) finishedLines(day []workitem.Finished) []string {
	var out []string
	for _, says := range finishedSays {
		var order []string
		under := map[string][]workitem.Finished{}
		for _, one := range day {
			if one.Is != says.is {
				continue
			}
			if under[one.Under] == nil {
				order = append(order, one.Under)
			}
			under[one.Under] = append(under[one.Under], one)
		}
		for _, id := range order {
			all := under[id]
			if one := all[0]; len(all) == 1 {
				it := c.board.ByID(one.Item)
				out = append(out, "  "+one.At.UTC().Format(workItemStamp)+workItemBy(c.board, one.By, one.ByID, one.Session, one.Theirs)+": "+itoa(it.Number)+" "+strconv.Quote(protocol.TruncateRunes(workItemText(it.Title), workItemTitleCell))+" "+says.one)
				continue
			}
			var who, numbers []string
			for _, one := range all {
				if by := nameOn(c.board, one.By, one.ByID, one.Theirs); by != "" && !slices.Contains(who, by) {
					who = append(who, by)
				}
				numbers = append(numbers, itoa(c.board.ByID(one.Item).Number))
			}
			head, place := "  "+dayOf(all[0].At), " under no roadmap item"
			if len(who) > 0 {
				head += " by " + strings.Join(who, ", ")
			}
			if above := c.board.ByID(id); above != nil {
				place = " under " + itoa(above.Number) + " " + strconv.Quote(protocol.TruncateRunes(workItemText(above.Title), workItemTitleCell))
			}
			out = append(out, head+": "+itoa(len(all))+" work items"+place+" "+says.many+": "+strings.Join(numbers, ", "))
		}
	}
	return out
}

// projectSays is what became of the project itself, in words.
var projectSays = map[string]string{
	workitem.HappenedNew: "the project is new", "renamed": "the project has another name", "text": "the opening text was changed",
	"out_of_scope": "what is out of scope was changed", "dropped": "the project was dropped", "taken_back": "the project was taken up again",
}

// happened is one thing that changed, in words.
func (c *boardCall) happened(p *workitem.Project, h workitem.Happened) string {
	item, release, demand := "", "", ""
	if it := c.board.ByID(h.Item); it != nil {
		item = itoa(it.Number) + " " + strconv.Quote(protocol.TruncateRunes(workItemText(it.Title), workItemTitleCell))
		if h.What == workitem.HappenedEnded || h.What == workitem.HappenedPutOff {
			item = "roadmap item " + item
		}
	}
	if h.Release != "" {
		release = releaseCited(c.board, h.Release)
	}
	if r := c.board.Requirement(h.Requirement); r != nil {
		demand = workItemText(r.Label) + " " + strconv.Quote(protocol.TruncateRunes(workItemText(r.Title.Text), workItemTitleCell))
	}
	switch h.What {
	case workitem.HappenedProject:
		return projectSays[h.Is]
	case workitem.HappenedDecided:
		return c.decidedWords(p, h, item, demand)
	case workitem.HappenedMarked:
		if h.Is == workitem.MarkTakenBack {
			return "an answer on " + demand + " was taken back"
		}
		if h.Is == workitem.MarkSame {
			return demand + " is still so, as it was marked"
		}
		return demand + " was marked " + map[string]string{workitem.MarkHolds: "holds", workitem.MarkInPart: "in part", workitem.MarkNot: "does not hold", workitem.MarkDropped: "dropped"}[h.Is] + map[bool]string{true: c.inPlaceOf(c.board.Requirement(h.Requirement), ", and takes the place of ")}[h.Is == workitem.MarkHolds]
	case workitem.HappenedDemanded:
		if h.Is == workitem.HappenedNew {
			return demand + " is new" + c.inPlaceOf(c.board.Requirement(h.Requirement), ", and takes the place of ")
		}
		return demand + " asks for something else than it did"
	case workitem.HappenedCommented:
		return "a comment on " + demand
	case workitem.HappenedEnded:
		return item + " ended: " + workItemStandsWords(c.board, c.board.ByID(h.Item))
	case workitem.HappenedPutOff:
		return item + " was put off"
	case workitem.HappenedSlipped:
		if r := c.board.Release(h.Release); r != nil && !r.Out() {
			return item + " is not to go out in " + release + " any more"
		}
		return item + " did not go out in " + release
	case workitem.HappenedPublished:
		return release + " came out"
	case workitem.HappenedNotOut:
		return release + " is not out after all"
	case workitem.HappenedInDoubt:
		return demand + " is in doubt: " + c.causeWords(workitem.Cause{Cause: h.Is, Item: h.Item, Release: h.Release})
	default:
		return item + " breaks " + demand
	}
}

// requirementLines are a requirement within a page: its demand, its text and
// its work.
func (c *boardCall) requirementLines(r requirementShown, indent string) []string {
	head := indent + workItemText(r.Label) + "  " + workItemText(r.Title.Text)
	if len(r.Former) > 0 {
		head += " (was " + workItemNames(r.Former) + ")"
	}
	out := []string{head}
	if r.Text.Text != "" {
		for _, line := range workItemBlock(r.Text.Text) {
			out = append(out, strings.TrimRight(indent+line, " "))
		}
	}
	for _, line := range c.readingLines(r) {
		out = append(out, indent+"    "+line)
	}
	for _, line := range c.decisionsFor(r) {
		out = append(out, indent+"    "+line)
	}
	for _, work := range []struct {
		word  string
		items []projectWork
	}{{"served by ", r.ServedBy}, {"broken by ", r.BrokenBy}} {
		if len(work.items) == 0 {
			continue
		}
		var said []string
		for _, w := range work.items {
			said = append(said, itoa(w.Number)+" ("+c.stands(w.ID)+") "+protocol.TruncateRunes(workItemText(w.Title), workItemTitleCell))
		}
		out = append(out, indent+"    "+work.word+strings.Join(said, "; "))
	}
	if place := c.inPlaceOf(r.Requirement, "replaces "); place != "" {
		out = append(out, indent+"    "+place)
	}
	for _, line := range c.requirementBesides(r.Requirement) {
		out = append(out, indent+"    "+line)
	}
	return out
}

// inPlaceOf is which demand one takes the place of, after the words for it;
// empty when there is none.
func (c *boardCall) inPlaceOf(r *workitem.Requirement, words string) string {
	if r.Replaces == "" || c.board.Reading(r).Reads == workitem.ReadsDropped {
		return ""
	}
	other := c.board.Requirement(r.Replaces)
	if other == nil {
		return ""
	}
	if c.board.Reading(other).Reads == workitem.ReadsReplaced {
		return words + c.cite(other)
	}
	return words + c.cite(other) + " once it holds"
}

// stands is how an item stands, in the words of a listing.
func (c *boardCall) stands(id string) string {
	it := c.board.ByID(id)
	if words := workItemStandsWords(c.board, it); words != "" {
		return words
	}
	if it.IsRoadmap() {
		return roadmapPartWord(c.board.Part(it))
	}
	return workItemText(it.ListShown())
}

func saidLines(board *workitem.Board, comments []workitem.Comment, history []workitem.Event) []string {
	var out []string
	if len(comments) > 0 {
		out = append(out, "", "comments:")
		out = append(out, commentLines(board, comments)...)
	}
	out = append(out, "", "history:")
	for _, e := range history {
		out = append(out, historyLine(board, e))
	}
	return out
}

// historyLine is one line of a history, with the decision that it follows
// from.
func historyLine(board *workitem.Board, e workitem.Event) string {
	if said := numberSaid(board, e); said != "" {
		return "  " + e.At.UTC().Format(workItemStamp) + " " + said
	}
	line := "  " + e.At.UTC().Format(workItemStamp) + workItemBy(board, e.By, e.ByID, e.Session, e.Theirs) + ": " + workItemText(e.What)
	if e.Decided != nil {
		line += ", by decision " + (&boardCall{board: board, res: &projectResult{}}).because(e.Decided)
	}
	return line
}

// requirement does one verb of `brigade requirement`.
func (c *boardCall) requirement(ask *projectAsk) ([]string, error) {
	p, err := c.named(ask.project)
	if err != nil {
		return nil, err
	}
	if ask.verb == projectAdd {
		return c.addRequirement(ask, p)
	}
	r, err := c.labelled(p, ask.label)
	if err != nil {
		return nil, err
	}
	name := c.cite(r)
	set, comment, done, same := &workitem.RequirementFields{}, "", "", ""
	switch ask.verb {
	case projectShow:
		shown := c.shown(r)
		c.res.Requirement = &shown
		if ask.opts.Beside {
			return besideLines(c.board, "requirement "+name, "requirement edit "+c.argued(r)+" --settle", textBeside{"demand", &r.Title}, textBeside{"text", &r.Text}), nil
		}
		of := "requirement of " + workItemText(p.Name)
		if p.Dropped {
			of += " (dropped)"
		}
		out := append([]string{of}, c.requirementLines(shown, "")...)
		if r.Heading != "" {
			out = append(out, "heading: "+workItemText(r.Heading))
		}
		out = append(append(out, "version: "+requirementVersion(r)), c.markLines(r)...)
		return append(out, saidLines(c.board, r.Comments, r.History)...), nil
	case projectEdit:
		done, same = "edited: "+name+" "+strconv.Quote(workItemText(ask.title)), "unchanged: "+name+" already reads so"
		if err := c.editRequirement(ask, r, set); err != nil {
			return nil, err
		}
		if *set != (workitem.RequirementFields{}) {
			if ask.opts.Demand {
				return c.demandAnew(ask, p, r)
			}
			if reads := c.board.Reading(r).Reads; !ask.opts.Wording && (reads == workitem.ReadsHolds || reads == workitem.ReadsInPart) {
				return nil, &protocol.Error{
					Code: protocol.CodeInvalidInput,
					Message: "somebody said that " + name + " " + markSays[reads] + ", so say what this edit is; nothing was changed: with --wording it asks for what it asked for before, and what was said stays; " +
						"with --demand it asks for something else, and becomes a requirement of its own that takes this one's place once it holds",
					Details: map[string]string{"field": "demand", "reason": ReasonWordingOrDemand},
				}
			}
			set.Wording = ask.opts.Wording
		}
		if !ask.sent && r.Text.Text != "" {
			kept := "; the text under it is kept: a demand alone changes the demand, and --none removes the text"
			done, same = done+kept, same+kept
		}
	case projectPlace:
		if ask.opts.Heading != nil && *ask.opts.Heading != r.Heading {
			set.Heading = ask.opts.Heading
		}
		if ask.where != "" {
			at, err := c.placeAsked(ask, p, r)
			if err != nil {
				return nil, err
			}
			if at != "" {
				set.Place = &at
			}
		}
		done, same = "placed: "+name, "unchanged: "+name+" stands there already"
	case projectComment:
		comment, done = ask.text, "commented: "+name
	case projectMark:
		if back := ask.opts.TakeBack; back != nil {
			return c.takeBack(r, *back)
		}
		return c.mark(ask, r)
	}
	if *set == (workitem.RequirementFields{}) {
		if set = nil; comment == "" {
			shown := c.shown(r)
			c.res.Requirement = &shown
			return append([]string{same}, c.requirementBesides(r)...), nil
		}
	}
	if err := c.store.ChangeRequirement(r, set, comment, c.who); err != nil {
		return nil, projectWriteError(err)
	}
	return c.wroteRequirement(r.ID, func(*workitem.Requirement) string { return done })
}

func (c *boardCall) wroteRequirement(id string, line func(r *workitem.Requirement) string) ([]string, error) {
	c.res.Changed = true
	if err := c.again(); err != nil {
		return nil, err
	}
	r := c.board.Requirement(id)
	if r == nil {
		return nil, &protocol.Error{Code: protocol.CodeInternal, Message: "the requirement was written and could not be read back"}
	}
	shown := c.shown(r)
	c.res.Requirement = &shown
	return append([]string{line(r)}, c.requirementBesides(r)...), nil
}

// requirementVersion names the demand and the text shown, as --over takes it.
func requirementVersion(r *workitem.Requirement) string {
	if r.Text.Version == "" {
		return r.Title.Version
	}
	return r.Title.Version + "." + r.Text.Version
}

func (c *boardCall) editRequirement(ask *projectAsk, r *workitem.Requirement, set *workitem.RequirementFields) error {
	texts := []*workitem.Text{&r.Title}
	if ask.sent {
		texts = append(texts, &r.Text)
	}
	if err := ask.over(c.cite(r), texts...); err != nil {
		return err
	}
	over := &workitem.RequirementOver{}
	write, named, err := ask.change(&r.Title, ask.title, "the demand of "+c.cite(r))
	if err != nil {
		return err
	}
	if write {
		set.Title, over.Title = &ask.title, named
	}
	if ask.sent {
		if write, named, err = ask.change(&r.Text, ask.text, "the text of "+c.cite(r)); err != nil {
			return err
		}
		if write {
			set.Text, over.Text = &ask.text, named
		}
	}
	if *over != (workitem.RequirementOver{}) {
		set.Over = over
	}
	return nil
}

func (c *boardCall) addRequirement(ask *projectAsk, p *workitem.Project) ([]string, error) {
	set := workitem.RequirementFields{Project: &p.ID, Title: &ask.title, Label: ask.opts.Label}
	if h := ask.opts.Heading; h != nil && *h != "" {
		set.Heading = h
	}
	if ask.text != "" {
		set.Text = &ask.text
	}
	if ask.opts.Label != nil {
		if had := c.board.Labelled(p.ID, *ask.opts.Label); had != nil {
			return nil, &protocol.Error{
				Code:    protocol.CodeInvalidInput,
				Message: workItemText(p.Name) + " has given the label " + workItemText(*ask.opts.Label) + " already, to " + strconv.Quote(workItemText(had.Title.Text)) + ": a label is given once, because people cite it",
				Details: map[string]string{"field": "label", "reason": ReasonLabelTaken},
			}
		}
	}
	id, err := c.store.AddRequirement(c.board, set, c.who)
	if err != nil {
		return nil, projectWriteError(err)
	}
	return c.wroteRequirement(id, func(r *workitem.Requirement) string {
		return "added: " + c.cite(r) + " " + strconv.Quote(workItemText(r.Title.Text))
	})
}

// placeAsked is the point `place` asks for, "" when it stands there already.
func (c *boardCall) placeAsked(ask *projectAsk, p *workitem.Project, r *workitem.Requirement) (string, error) {
	spot := workitem.Spot{Top: ask.where == "top", Bottom: ask.where == "bottom"}
	if ask.beside != "" {
		other, err := c.labelled(p, ask.beside)
		if err != nil {
			return "", err
		}
		if other.ID == r.ID {
			return "", &protocol.Error{Code: protocol.CodeInvalidInput, Message: "a requirement cannot be placed beside itself: name another one of its project", Details: map[string]string{"field": "beside", "reason": ReasonNotInList}}
		}
		if ask.where == "before" {
			spot.Before = other.ID
		} else {
			spot.After = other.ID
		}
	}
	at, err := c.board.PlaceOf(r, p.ID, spot)
	if err != nil {
		return "", projectWriteError(err)
	}
	return at, nil
}

// projectWriteError is workItemWriteError for a project or a requirement.
func projectWriteError(err error) *protocol.Error {
	switch {
	case errors.Is(err, workitem.ErrFull):
		return &protocol.Error{
			Code: protocol.CodeConflict,
			Message: "it, or the board, is at its limit and takes no further change: a project, a requirement or a release holds " + itoa(workitem.MaxChanges) + " changes, and a board " +
				itoa(workitem.MaxProjects) + " projects, " + itoa(workitem.MaxRequirements) + " requirements and " + itoa(workitem.MaxReleases) + " releases",
			Details: map[string]string{"reason": ReasonBoardFull},
		}
	case errors.Is(err, workitem.ErrNoRoom):
		return &protocol.Error{Code: protocol.CodeConflict, Message: "there is no room left at that spot, where so many requirements were put; nothing was changed: place one of the two beside it elsewhere and back", Details: map[string]string{"reason": ReasonNoRoom}}
	}
	return workItemWriteError(err)
}

// given is the flags of one call: their names and whether each was typed.
func (o ProjectOptions) given() []struct {
	name string
	on   bool
} {
	return []struct {
		name string
		on   bool
	}{
		{"over", o.Over != nil}, {"settle", o.Settle != nil}, {"beside", o.Beside}, {"none", o.None}, {"back", o.Back}, {"dry-run", o.DryRun}, {"label", o.Label != nil}, {"heading", o.Heading != nil},
		{"since", o.Since != nil}, {"correct", o.Correct != nil}, {"take-back", o.TakeBack != nil}, {"wording", o.Wording}, {"demand", o.Demand}, {"decided", o.Decided != ""}, {"line", o.Line != nil}, {"published", o.Published != nil}, {"unfinished", o.Unfinished != nil}, {"all", o.All}, {"not", o.Not}, {"notes-file", o.NotesFile != nil},
	}
}

// projectWords is what both commands read of a call: the words after the
// verb, of which there must be as many as the verb has, and its flags.
func (inv Invocation) projectWords(ask *projectAsk, use string, least, most int, flags ...string) ([]string, error) {
	args := inv.Args[1:]
	if len(args) < least || len(args) > most {
		return nil, usage(ask.command + " " + ask.verb + " does not take these words; " + use)
	}
	for _, g := range ask.opts.given() {
		if g.on && !slices.Contains(flags, g.name) {
			return nil, usage(ask.command + " " + ask.verb + " takes no --" + g.name + "; " + use)
		}
	}
	return args, nil
}

// checkVersions holds --over and --settle to their form.
func (ask *projectAsk) checkVersions(over *regexp.Regexp) error {
	o := ask.opts
	refuse := func(flag, why string) error {
		return &protocol.Error{Code: protocol.CodeInvalidInput, Message: "--" + flag + " takes " + why, Details: map[string]string{"field": flag, "reason": ReasonVersion}}
	}
	switch {
	case o.Over != nil && o.Settle != nil:
		return usage("--over and --settle are two different edits: give one")
	case o.Over != nil && !over.MatchString(*o.Over):
		return refuse("over", "the version that show prints")
	case o.Settle != nil && !workItemVersionsPattern.MatchString(*o.Settle):
		return refuse("settle", "the versions that show --beside prints in its last line, with commas between them")
	}
	return nil
}

func (inv Invocation) secret() string { return adapterkit.Getenv(inv.Environ, envMessagingToken) }

// projectAsk reads a call of `brigade project`.
func (inv Invocation) projectAsk(opts ProjectOptions) (*projectAsk, error) {
	ask := &projectAsk{command: "project", verb: projectList, opts: opts}
	if len(inv.Args) == 0 {
		inv.Args = []string{projectList}
	}
	ask.verb = inv.Args[0]
	words := func(n int, flags ...string) ([]string, error) {
		return inv.projectWords(ask, ProjectUsage, n, n, flags...)
	}
	var args []string
	var err error
	switch ask.verb {
	case projectList:
		_, err = words(0)
		return ask, err
	case projectAdd:
		if args, err = words(1); err != nil {
			return nil, err
		}
		ask.name, err = inv.projectName(args[0])
		return ask, err
	case projectRename:
		if args, err = words(2); err != nil {
			return nil, err
		}
		ask.name, err = inv.projectName(args[1])
	case projectShow:
		if args, err = words(1, "beside", "since"); err == nil && opts.Since != nil {
			switch {
			case opts.Beside:
				err = usage("project show takes --since or --beside; " + ProjectUsage)
			case !workitem.ValidDay(*opts.Since):
				err = markRefused("since", ReasonDayForm, "--since takes a day, as 2026-12-24")
			case !workitem.HasCome(*opts.Since, inv.Deps.now()):
				err = markRefused("since", ReasonDayAhead, "that day has not come")
			}
		}
	case projectDrop:
		args, err = words(1, "back")
	case projectComment:
		if args, err = words(1); err == nil {
			ask.text, err = inv.readWorkItemComment(inv.secret())
		}
	case projectImport:
		if args, err = words(1, "dry-run"); err == nil {
			ask.document, err = inv.readDocument()
		}
	case projectEdit, projectScope:
		if args, err = words(1, "over", "settle", "none", "decided"); err != nil {
			return nil, err
		}
		if opts.Decided != "" && ask.verb == projectScope {
			return nil, usage("project scope takes no --decided; " + ProjectUsage)
		}
		if err = ask.checkVersions(projectVersionPattern); err == nil && !opts.None {
			limit := workitem.MaxProjectTextChars
			if ask.verb == projectScope {
				limit = workitem.MaxOutOfScopeChars
			}
			ask.text, err = inv.readProjectText(limit)
		}
	default:
		return nil, usage(ProjectUsage)
	}
	if err != nil {
		return nil, err
	}
	ask.project = args[0]
	return ask, nil
}

// requirementAsk reads a call of `brigade requirement`.
func (inv Invocation) requirementAsk(opts ProjectOptions) (*projectAsk, error) {
	if len(inv.Args) == 0 {
		return nil, usage(RequirementUsage)
	}
	ask := &projectAsk{command: "requirement", verb: inv.Args[0], opts: opts}
	words := func(least, most int, flags ...string) ([]string, error) {
		return inv.projectWords(ask, RequirementUsage, least, most, flags...)
	}
	if err := inv.cleanRequirementFlags(ask); err != nil {
		return nil, err
	}
	var args []string
	var err error
	switch ask.verb {
	case projectAdd:
		if args, err = words(1, 1, "label", "heading"); err != nil {
			return nil, err
		}
		ask.project = args[0]
		ask.title, ask.text, err = inv.readRequirement()
		return ask, err
	case projectShow:
		args, err = words(2, 2, "beside")
	case projectComment:
		if args, err = words(2, 2); err == nil {
			ask.text, err = inv.readWorkItemComment(inv.secret())
		}
	case projectEdit:
		if args, err = words(2, 2, "over", "settle", "none", "wording", "demand", "decided"); err != nil {
			return nil, err
		}
		if err = ask.checkVersions(workItemVersionPattern); err != nil {
			return nil, err
		}
		switch {
		case opts.Wording && opts.Demand:
			return nil, usage("--wording and --demand are the two answers to one question: give one")
		case opts.Decided != "" && !opts.Demand:
			return nil, usage("--decided names the decision that asks for something else: it goes with --demand")
		case opts.Demand && opts.Settle != nil:
			return nil, usage("--settle says which of two texts stands, and --demand writes another requirement: settle it first, with --wording")
		}
		if ask.title, ask.text, err = inv.readRequirement(); err == nil && opts.None && ask.text != "" {
			err = usage("--none removes the text under the demand: send the demand alone")
		}
		ask.sent = ask.text != "" || opts.None
	case projectMark:
		if opts.TakeBack != nil {
			if args, err = words(2, 2, "take-back"); err == nil {
				err = inv.noWords("--take-back")
			}
			if err == nil && !workitem.ValidVersion(*opts.TakeBack) {
				err = markRefused("take-back", ReasonVersion, "--take-back takes the version of an answer, as requirement show prints it")
			}
			break
		}
		if args, err = words(3, 3, "since", "correct", "decided"); err != nil {
			return nil, err
		}
		ask.mark, err = inv.markAsked(args[2], opts)
	case projectPlace:
		if args, err = words(2, 4, "heading"); err != nil {
			return nil, err
		}
		switch {
		case len(args) == 2 && opts.Heading != nil:
		case len(args) == 3 && (args[2] == "top" || args[2] == "bottom"):
			ask.where = args[2]
		case len(args) == 4 && (args[2] == "before" || args[2] == "after"):
			ask.where, ask.beside = args[2], args[3]
		default:
			err = usage("requirement place takes top, bottom, before <label> or after <label>, or --heading; " + RequirementUsage)
		}
	default:
		return nil, usage(RequirementUsage)
	}
	if err != nil {
		return nil, err
	}
	ask.project, ask.label = args[0], args[1]
	return ask, nil
}

func (inv Invocation) cleanRequirementFlags(ask *projectAsk) error {
	if ask.opts.Label != nil && (!requirementLabel.MatchString(*ask.opts.Label) || len(*ask.opts.Label) > workitem.MaxLabelChars) {
		return &protocol.Error{Code: protocol.CodeInvalidInput, Message: "a label is one word of letters, digits, hyphens and dots that begins with a letter, such as R17 or AUTH-3, of at most " + itoa(workitem.MaxLabelChars) + " characters", Details: map[string]string{"field": "label", "reason": ReasonLabelForm}}
	}
	if h := ask.opts.Heading; h != nil && strings.TrimSpace(*h) != "" {
		clean, reason := workitem.CleanLine(*h, workitem.MaxHeadingChars, inv.secret())
		if reason != "" {
			return workItemWordError("heading", reason, workitem.MaxHeadingChars)
		}
		ask.opts.Heading = &clean
	} else if h != nil {
		ask.opts.Heading = new(string)
	}
	return nil
}

// projectName cleans a project's name. One that has an id's form, or is the
// word for no project, would name something else.
func (inv Invocation) projectName(word string) (string, error) {
	name, reason := workitem.CleanLine(word, workitem.MaxProjectNameChars, inv.secret())
	if reason != "" {
		return "", workItemWordError("name", reason, workitem.MaxProjectNameChars)
	}
	if workitem.ValidID(name) || strings.EqualFold(name, roadmapNone) {
		return "", &protocol.Error{Code: protocol.CodeInvalidInput, Message: "a project cannot be called that: sixteen hexadecimal digits are an id, and none is no project", Details: map[string]string{"field": "name", "reason": ReasonNameForm}}
	}
	return name, nil
}

func (inv Invocation) readProjectText(limit int) (string, error) {
	raw, err := inv.readBoardStdin("text", "text", limit, projectReadLimit)
	if err != nil {
		return "", err
	}
	return inv.projectText(raw, limit)
}

func (inv Invocation) projectText(raw string, limit int) (string, error) {
	text, reason := workitem.CleanBlock(raw, limit, inv.secret())
	if reason == doing.ReasonEmpty {
		return "", &protocol.Error{Code: protocol.CodeInvalidInput, Message: "the text is empty; put it on stdin, or give --none to remove the one that is there", Details: map[string]string{"field": "text", "reason": reason}}
	}
	if reason != "" {
		return "", textError("text", reason, limit)
	}
	return text, nil
}

// readRequirement reads a demand and the text under it, as add and edit of a
// work item read a title and a description.
func (inv Invocation) readRequirement() (title, text string, err error) {
	raw, err := inv.readWorkItemStdin("demand", "text", workitem.MaxRequirementTextChars)
	if err != nil {
		return "", "", err
	}
	first, rest, _ := strings.Cut(strings.TrimLeft(raw, "\r\n"), "\n")
	title, reason := workitem.CleanLine(first, workitem.MaxTitleChars, inv.secret())
	if reason != "" {
		return "", "", textError("demand", reason, workitem.MaxTitleChars)
	}
	if strings.TrimSpace(rest) == "" {
		return title, "", nil
	}
	text, reason = workitem.CleanBlock(rest, workitem.MaxRequirementTextChars, inv.secret())
	if reason != "" {
		return "", "", textError("text", reason, workitem.MaxRequirementTextChars)
	}
	return title, text, nil
}

func (inv Invocation) readDocument() (string, error) {
	raw, err := inv.readBoardStdin("document", "document", documentReadLimit, documentReadLimit)
	if err != nil {
		return "", err
	}
	if strings.TrimSpace(raw) == "" {
		return "", textError("document", doing.ReasonEmpty, 0)
	}
	if !utf8.ValidString(raw) {
		return "", textError("document", doing.ReasonNotUTF8, 0)
	}
	if doing.CarriesCredential(raw, inv.secret()) {
		return "", textError("document", doing.ReasonSecretShaped, 0)
	}
	return raw, nil
}
