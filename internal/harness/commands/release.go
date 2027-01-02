package commands

import (
	"io"
	"os"
	"regexp"
	"slices"
	"strconv"
	"strings"

	"github.com/appshapes/brigade/internal/harness/doing"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// The releases of a project (work item 579): what each is to carry, what it
// carried when it came out, and what was said ahead of it.

// The verbs of `brigade release` beside those it shares with `project`.
const (
	releasePublish = "publish"
	releaseConfirm = "confirm"
	releaseCarried = "carried"
	releaseNotes   = "notes"
)

// ReleaseUsage is the `usage` message of `brigade release`.
const ReleaseUsage = "release <project> prints its releases; or it takes one verb: show <project> <release> [--beside], add <project> <name> [--line <line>] [--published <day>], " +
	"rename <project> <release> <new name>, publish <project> <release> [--published <day>] [--unfinished <release> | none] [--notes-file <path>], " +
	"notes <project> <release> [--over <version> | --settle <versions>] (its notes on stdin, in Markdown: who must act, and what changed; --none removes them, and show prints them), " +
	"confirm <project> <release> <label>… | --all (only what your user, or whoever knows, has told you is so now, never your own reading of the work or of the release), carried <project> <release> <number>… [--not], or drop <project> <release> [--back]; " +
	"a <release> is its name, with its line's before it where two lines have one of that name, or its id"

// The details.reason values of the refusals.
const (
	ReasonNoSuchRelease = "no_such_release"
	ReasonWhichRelease  = "which_release"
	ReasonUnfinished    = "unfinished"
	ReasonNotOut        = "not_out"
	ReasonNotDone       = "not_done"
	ReasonDayAhead      = "day_ahead"
	ReasonDayForm       = "day_form"
)

// dayForm is what is meant as a day, whether or not there is one.
var dayForm = regexp.MustCompile(`^[0-9]{4}-[0-9]{2}-[0-9]{2}$`)

// releaseShown is a release and the work in it. A release that is out has none
// that is planned.
type releaseShown struct {
	*workitem.Release `json:",inline"`
	// HasNotes is all that the listing says of the notes: show has them whole.
	HasNotes bool `json:"has_notes,omitzero"`

	Planned []projectWork `json:"planned,omitzero"`
	Carried []projectWork `json:"carried,omitzero"`
	Without []projectWork `json:"without,omitzero"`
	// Unsaid is the work that names it while nobody has said whether it was
	// in it, and Again what it carried that was opened again since.
	Unsaid []projectWork `json:"unsaid,omitzero"`
	Again  []projectWork `json:"again,omitzero"`
	// Roadmap is the roadmap items of Planned, or of Carried once it is out.
	Roadmap []releaseGoal `json:"roadmap,omitzero"`
	// ToConfirm is the marks said ahead of it.
	ToConfirm []markAhead `json:"to_confirm,omitzero"`
}

// releaseGoal is a roadmap item as a release has it: how its work in the release
// stands, and how much more under it is still to go out and is not in this one.
type releaseGoal struct {
	roadmapRef `json:",inline"`
	Work       int `json:"work"`
	Done       int `json:"done"`
	More       int `json:"more,omitzero"`
	Unsaid     int `json:"unsaid,omitzero"`
	// Under is how many work items are under it, however they stand.
	Under int `json:"under"`
}

// markAhead is one mark that was said ahead of a release.
type markAhead struct {
	Requirement string        `json:"requirement"`
	Named       string        `json:"named"`
	Mark        workitem.Mark `json:"mark"`
}

// Release implements `brigade release`.
func Release(inv Invocation, opts ProjectOptions) error {
	ask, err := inv.releaseAsk(opts)
	if err != nil {
		return err
	}
	return inv.runProject(ask)
}

// releaseAsk reads a call of `brigade release`.
func (inv Invocation) releaseAsk(opts ProjectOptions) (*projectAsk, error) {
	if len(inv.Args) == 0 {
		return nil, usage(ReleaseUsage)
	}
	ask := &projectAsk{command: "release", verb: inv.Args[0], opts: opts}
	verbs := []string{projectList, projectShow, projectAdd, projectRename, releasePublish, releaseConfirm, releaseCarried, releaseNotes, projectDrop}
	if !slices.Contains(verbs, ask.verb) {
		// The project alone.
		ask.verb = projectList
		inv.Args = append([]string{projectList}, inv.Args...)
	}
	words := func(least, most int, flags ...string) ([]string, error) {
		return inv.projectWords(ask, ReleaseUsage, least, most, flags...)
	}
	var args []string
	var err error
	many := 2 + workitem.MaxSaid
	switch ask.verb {
	case projectList:
		if args, err = words(1, 1); err == nil {
			ask.project = args[0]
		}
		return ask, err
	case projectShow:
		args, err = words(2, 2, "beside")
	case projectAdd:
		if args, err = words(2, 2, "line", "published"); err == nil {
			ask.name, err = inv.releaseName("name", args[1])
		}
	case projectRename:
		if args, err = words(3, 3); err == nil {
			ask.name, err = inv.releaseName("name", args[2])
		}
	case releasePublish:
		if args, err = words(2, 2, "published", "unfinished", "notes-file"); err == nil && opts.NotesFile != nil {
			ask.text, err = inv.readNotesFile(*opts.NotesFile)
		}
	case releaseNotes:
		if args, err = words(2, 2, "over", "settle", "none"); err != nil {
			return nil, err
		}
		if err = ask.checkVersions(projectVersionPattern); err == nil && !opts.None {
			ask.text, err = inv.readProjectText(workitem.MaxNotesChars)
		}
	case releaseConfirm:
		if args, err = words(2, many, "all"); err == nil {
			ask.labels = args[2:]
			if opts.All == (len(ask.labels) > 0) {
				err = usage("release confirm takes the labels of what is so, or --all; " + ReleaseUsage)
			} else {
				err = inv.noWords(ask.verb)
			}
		}
	case releaseCarried:
		if args, err = words(3, many, "not"); err != nil {
			return nil, err
		}
		for _, a := range args[2:] {
			n, err := workItemNamed(a)
			if err != nil {
				return nil, err
			}
			ask.numbers = append(ask.numbers, n)
		}
	case projectDrop:
		args, err = words(2, 2, "back")
	}
	if err != nil {
		return nil, err
	}
	if l := opts.Line; l != nil && strings.TrimSpace(*l) != "" {
		line, err := inv.releaseName("line", *l)
		if err != nil {
			return nil, err
		}
		ask.opts.Line = &line
	} else if l != nil {
		ask.opts.Line = new(string)
	}
	if day := opts.Published; day != nil {
		if !workitem.ValidDay(*day) {
			return nil, markRefused("published", ReasonDayForm, "--published takes the day it came out, as 2026-12-24")
		}
		if !workitem.HasCome(*day, inv.Deps.now()) {
			return nil, markRefused("published", ReasonDayAhead, "that day has not come: a release is out when it is out")
		}
	}
	ask.project, ask.label = args[0], args[1]
	return ask, nil
}

// releaseName cleans the name of a release, or of a line. One that would read
// as something else where a release is named is refused.
func (inv Invocation) releaseName(field, word string) (string, error) {
	name, reason := workitem.CleanLine(word, workitem.MaxReleaseChars, inv.secret())
	if reason != "" {
		return "", workItemWordError(field, reason, workitem.MaxReleaseChars)
	}
	if workitem.ValidID(name) || dayForm.MatchString(name) || strings.Contains(name, ",") || strings.EqualFold(name, roadmapNone) || strings.EqualFold(name, "before") {
		return "", markRefused(field, ReasonNameForm, "a release, or a line, cannot be called that: an id, a day, none and before mean something else where a release is named, and a comma stands between two of them")
	}
	return name, nil
}

// readNotesFile reads the notes that publish is given beside the release.
func (inv Invocation) readNotesFile(path string) (string, error) {
	unread := &protocol.Error{Code: protocol.CodeInvalidInput, Message: "the --notes-file could not be read; nothing was changed", Details: map[string]string{"field": "notes-file", "reason": "unreadable_file"}}
	f, err := os.Open(path) //nolint:gosec // the caller's own file, named on their own argv
	if err != nil {
		return "", unread
	}
	defer func() { _ = f.Close() }()
	raw, err := io.ReadAll(io.LimitReader(f, projectReadLimit+1))
	if err != nil {
		return "", unread
	}
	if len(raw) > projectReadLimit {
		return "", textError("notes-file", doing.ReasonTooLong, workitem.MaxNotesChars)
	}
	text, reason := workitem.CleanBlock(string(raw), workitem.MaxNotesChars, inv.secret())
	switch reason {
	case "":
		return text, nil
	case doing.ReasonEmpty:
		return "", &protocol.Error{Code: protocol.CodeInvalidInput, Message: "the --notes-file is empty; nothing was changed", Details: map[string]string{"field": "notes-file", "reason": reason}}
	}
	return "", textError("notes-file", reason, workitem.MaxNotesChars)
}

// citeRelease is a release as people name it, with its project's name.
func (c *boardCall) citeRelease(r *workitem.Release) string { return releaseCited(c.board, r.ID) }

func releaseCited(board *workitem.Board, id string) string {
	r := board.Release(id)
	if r == nil {
		return "a release that this machine does not have yet"
	}
	name := workItemText(r.Full())
	if p := board.Project(r.Project); p != nil {
		name = workItemText(p.Name) + " " + name
	}
	return name
}

// release is the project's release that the caller names.
func (c *boardCall) release(p *workitem.Project, word string) (*workitem.Release, error) {
	if r := c.board.Release(word); r != nil && r.Project == p.ID {
		return r, nil
	}
	of := c.board.ReleasesNamed(p.ID, workitem.Line(word))
	if len(of) == 0 {
		return nil, &protocol.Error{
			Code:    protocol.CodeNotFound,
			Message: workItemText(p.Name) + " has no release of that name: brigade release " + c.word(p) + " prints them, and release add adds one",
			Details: map[string]string{"field": "release", "reason": ReasonNoSuchRelease},
		}
	}
	for _, other := range of[1:] {
		if !strings.EqualFold(other.Line, of[0].Line) {
			one, two := of[0], other
			if one.Line > two.Line {
				one, two = two, one
			}
			return nil, markRefused("release", ReasonWhichRelease, "two lines of "+workItemText(p.Name)+" have a release of that name: name it with its line before it, "+
				strconv.Quote(workItemText(one.Full()))+" or "+strconv.Quote(workItemText(two.Full()))+", or by its id, "+one.ID+" or "+two.ID)
		}
		c.notes = append(c.notes, "note: another release is called "+strconv.Quote(workItemText(other.Full()))+" too, added later: "+other.ID+". This is the first, "+of[0].ID+
			"; name either by its id, and give one another name (release rename)")
	}
	return of[0], nil
}

// droppedRelease refuses to put something in a release that was dropped, which
// only its id names.
func (c *boardCall) droppedRelease(r *workitem.Release) error {
	word := r.ID
	if p := c.board.Project(r.Project); p != nil {
		word = c.word(p) + " " + word
	}
	return &protocol.Error{
		Code:    protocol.CodeNotFound,
		Message: strconv.Quote(c.citeRelease(r)) + " was dropped: release drop " + word + " --back takes it back",
		Details: map[string]string{"field": "release", "reason": ReasonNoSuchRelease, detailFound: "1"},
	}
}

// anyRelease is the release that one word names: its id, the project's name
// and then its own, or its own alone when one project has it.
func (c *boardCall) anyRelease(word string) (*workitem.Release, error) {
	if r := c.board.Release(word); r != nil {
		return r, nil
	}
	word = workitem.Line(word)
	var found []*workitem.Release
	for _, p := range c.board.Projects() {
		if p.Dropped {
			continue
		}
		if n := len(p.Name); len(word) > n && strings.EqualFold(word[:n], p.Name) && word[n] == ' ' && len(c.board.ReleasesNamed(p.ID, word[n+1:])) > 0 {
			return c.release(p, word[n+1:])
		}
		found = append(found, c.board.ReleasesNamed(p.ID, word)...)
	}
	if len(found) == 0 {
		return nil, &protocol.Error{Code: protocol.CodeNotFound, Message: "no project has a release of that name: name it as \"<project> <release>\"", Details: map[string]string{"field": "release", "reason": ReasonNoSuchRelease}}
	}
	if slices.ContainsFunc(found, func(r *workitem.Release) bool { return r.Project != found[0].Project }) {
		return nil, markRefused("release", ReasonWhichRelease, "more than one project has a release of that name: name it as \"<project> <release>\"")
	}
	return c.release(c.board.Project(found[0].Project), word)
}

// freeRelease refuses a name that another release of its line has.
func (c *boardCall) freeRelease(project, line, name, but string) error {
	for _, r := range c.board.Releases(project) {
		if !r.Dropped && r.ID != but && strings.EqualFold(r.Line, line) && strings.EqualFold(r.Name, name) {
			return markRefused("name", ReasonNameTaken, "another release is called "+strconv.Quote(workItemText(r.Full()))+" already")
		}
	}
	return nil
}

// showsRelease is the release with the work in it.
func (c *boardCall) showsRelease(r *workitem.Release) *releaseShown {
	out := &releaseShown{Release: r, HasNotes: r.HasNotes(), ToConfirm: c.meant(c.ahead(r))}
	for _, it := range c.board.Within(r.ID) {
		one := c.releaseWork(r, it)
		switch c.board.InRelease(it, r.ID) {
		case workitem.InPlanned:
			out.Planned = append(out.Planned, one...)
		case workitem.InUnsaid:
			out.Unsaid = append(out.Unsaid, one...)
		case workitem.InEarlier:
			out.Again = append(out.Again, one...)
		}
	}
	if r.Out() {
		carried, without := c.board.Carried(r)
		out.Carried, out.Without = c.releaseWork(r, carried...), c.releaseWork(r, without...)
	}
	in := c.board.GoesOut(r)
	for _, goal := range c.board.Goals(r) {
		one := releaseGoal{roadmapRef: roadmapRef{ID: goal.Item.ID, Number: goal.Item.Number, Title: goal.Item.Title, Stands: c.board.Stands(goal.Item)}, More: goal.More, Unsaid: goal.Unsaid, Under: len(c.board.Under(goal.Item.ID))}
		for _, it := range in {
			if c.board.RoadmapOf(it) == goal.Item {
				one.Work++
				// What it carried was done then, also when it was opened again since.
				if r.Out() || c.board.Stands(it) == workitem.StateDone {
					one.Done++
				}
			}
		}
		out.Roadmap = append(out.Roadmap, one)
	}
	return out
}

// releaseWork is work with what a release says of it as well.
func (c *boardCall) releaseWork(r *workitem.Release, items ...*workitem.Item) []projectWork {
	out := c.work(items)
	for i, it := range items {
		out[i].Kind = it.Kind
		if above := c.board.RoadmapOf(it); above != nil {
			out[i].Roadmap = above.ID
		}
		out[i].WithRoadmap = slices.Contains(c.board.WithRoadmap(it), r.ID)
	}
	return out
}

// workItems is how many of them are work items, and no roadmap items.
func workItems(all []projectWork) int {
	n := 0
	for _, w := range all {
		if w.Kind != workitem.KindRoadmap {
			n++
		}
	}
	return n
}

// ahead is the last mark that was said of each requirement ahead of the release
// and that nobody has confirmed, in the page's order.
func (c *boardCall) ahead(r *workitem.Release) []markAhead {
	var out []markAhead
	for _, of := range c.board.AllRequirements() {
		if !slices.ContainsFunc(of.Marks, func(m workitem.Mark) bool {
			return !m.Confirmed && m.Since != nil && slices.Contains(m.Since.Releases, r.ID)
		}) {
			continue
		}
		if p := c.board.Project(of.Project); p == nil || p.Dropped {
			continue
		}
		// Of several that name it the last one said is what is meant now.
		coming := c.board.Reading(of).Coming
		slices.Reverse(coming)
		if i := slices.IndexFunc(coming, func(m workitem.Mark) bool { return m.Since != nil && slices.Contains(m.Since.Releases, r.ID) }); i >= 0 {
			out = append(out, markAhead{Requirement: of.ID, Named: c.cite(of), Mark: coming[i]})
		}
	}
	return out
}

// meant leaves out what was said of a requirement that was dropped or replaced
// since: to confirm it would take the requirement up again, which nobody meant.
// Whoever does names it.
func (c *boardCall) meant(ahead []markAhead) []markAhead {
	return slices.DeleteFunc(ahead, func(m markAhead) bool {
		reads := c.board.Reading(c.board.Requirement(m.Requirement)).Reads
		return reads == workitem.ReadsDropped || reads == workitem.ReadsReplaced
	})
}

func (c *boardCall) releaseState(r *workitem.Release) string {
	switch {
	case r.Dropped:
		return "dropped"
	case r.Out():
		return "out since " + workitem.DayOf(r.Published)
	}
	return "not out"
}

func (c *boardCall) releaseLines(shown *releaseShown) []string {
	r := shown.Release
	out := []string{"release " + strconv.Quote(c.citeRelease(r)) + ": " + c.releaseState(r) + " (" + r.ID + ")"}
	if r.Elsewhere != nil {
		out = append(out, releaseElsewhereLine(r.Elsewhere))
	}
	if r.Notes.Text != "" {
		out = append(append(append(out, ""), workItemBlock(r.Notes.Text)...), "version of the notes: "+r.Notes.Version)
	}
	if beside := c.releaseBesides(r); len(beside) > 0 {
		out = append(append(out, ""), beside...)
	}
	for _, part := range []struct {
		word  string
		all   []projectWork
		goals bool
	}{
		{"to go out in it", shown.Planned, true}, {"it carried", shown.Carried, true}, {"it came out without", shown.Without, false},
		{"nobody has said whether it carried (release carried says it, with --not when it did not)", shown.Unsaid, false},
		{"opened again since it carried them", shown.Again, false},
	} {
		if len(part.all) == 0 {
			continue
		}
		out = append(out, "", part.word+":")
		if part.goals {
			out = append(out, c.goalLines(shown.Roadmap, part.all)...)
			continue
		}
		for _, w := range part.all {
			out = append(out, "  "+c.workLine(w))
		}
	}
	return append(append(out, c.aheadLines(r, shown.ToConfirm)...), saidLines(c.board, r.Comments, r.History)...)
}

// goalLines is the work by the roadmap item it is under, and what is under none
// last; as one list where no roadmap item is in it.
func (c *boardCall) goalLines(goals []releaseGoal, all []projectWork) []string {
	var out []string
	under := func(id, indent string) {
		for _, w := range all {
			if w.Roadmap == id && w.Kind != workitem.KindRoadmap {
				out = append(out, indent+c.workLine(w))
			}
		}
	}
	if len(goals) == 0 {
		under("", "  ")
		return out
	}
	for _, goal := range goals {
		words := "nothing under it"
		if left := goal.Work - goal.Done; goal.Work > 0 {
			words = itoa(goal.Done) + " done"
			if left > 0 {
				words += ", " + itoa(left) + " on the lists"
			}
		}
		switch {
		case goal.Work == 0:
			if goal.Under > 0 {
				words = "none of its work is in this release"
			}
		case goal.More == 1:
			words += "; 1 more under it is not in this release"
		case goal.More > 1:
			words += "; " + itoa(goal.More) + " more under it are not in this release"
		}
		switch were := map[bool]string{true: "it was", false: "they were"}[goal.Unsaid == 1]; {
		case goal.Unsaid == 0:
		case goal.Work == 0:
			words = "nobody has said whether its finished work was in this release"
		case goal.More > 0:
			words += "; nobody has said of " + itoa(goal.Unsaid) + " more whether " + were
		default:
			words += "; nobody has said of " + itoa(goal.Unsaid) + " more whether " + were + " in this release"
		}
		out = append(out, "  "+itoa(goal.Number)+" "+strconv.Quote(protocol.TruncateRunes(workItemText(goal.Title), workItemTitleCell))+": "+words)
		under(goal.ID, "      ")
	}
	if slices.ContainsFunc(all, func(w projectWork) bool { return w.Roadmap == "" && w.Kind != workitem.KindRoadmap }) {
		out = append(out, "  under no roadmap item:")
		under("", "      ")
	}
	return out
}

func (c *boardCall) releaseBesides(r *workitem.Release) []string {
	p := c.board.Project(r.Project)
	if p == nil {
		return nil
	}
	return besideNote(c.board, strconv.Quote(c.citeRelease(r)), "release show "+c.word(p)+" "+c.releaseWord(r), textBeside{"text of its notes", &r.Notes})
}

func (c *boardCall) workLine(w projectWork) string {
	line := itoa(w.Number) + " " + strconv.Quote(protocol.TruncateRunes(workItemText(w.Title), workItemTitleCell))
	if w.Stands != workitem.StateDone {
		line += " (" + c.stands(w.ID) + ")"
	}
	return line
}

func (c *boardCall) aheadLines(r *workitem.Release, ahead []markAhead) []string {
	if len(ahead) == 0 {
		return nil
	}
	word := "said ahead of it, for your user, or whoever knows, to say once it is out whether each is so:"
	if r.Out() {
		word = "said ahead of it, and confirmed by nobody. Is each so now? Ask your user, or whoever knows: that the release is out, or its work done, does not show it."
	}
	out := []string{"", word}
	for i := range ahead {
		m := &ahead[i].Mark
		of := c.board.Requirement(ahead[i].Requirement)
		out = append(out, "  "+ahead[i].Named+" "+strconv.Quote(protocol.TruncateRunes(workItemText(of.Title.Text), workItemTitleCell))+": "+markSays[m.Is]+" (said "+c.saidBy(m.Said)+")")
		for _, l := range inPartLines(m) {
			out = append(out, "  "+l)
		}
	}
	if r.Out() {
		p := c.board.Project(r.Project)
		out = append(out, "  of those they say are so: brigade release confirm "+c.word(p)+" "+c.releaseWord(r)+" <label>… (--all when they said it of every one); of the others, requirement mark says what they say")
	}
	return out
}

// releaseWord names the release in a command.
func (c *boardCall) releaseWord(r *workitem.Release) string {
	for _, name := range []string{r.Name, r.Full()} {
		if of := c.board.ReleasesNamed(r.Project, name); len(of) == 1 && of[0].ID == r.ID {
			return shellName(name)
		}
	}
	return r.ID
}

// releases prints a project's releases, line by line.
func (c *boardCall) releases(p *workitem.Project) []string {
	c.res.Releases = []*releaseShown{}
	rows := [][]string{{"RELEASE", "OUT", "WORK ITEMS", "TO CONFIRM"}}
	for _, r := range c.board.Releases(p.ID) {
		if r.Dropped {
			continue
		}
		shown := c.showsRelease(r)
		// Of every release at once, that there are notes and not what they say.
		bare := *r
		bare.Notes, shown.Release = workitem.Text{}, &bare
		c.res.Releases = append(c.res.Releases, shown)
		out, work := "no", itoa(workItems(shown.Planned))+" to go out"
		if r.Out() {
			out, work = workitem.DayOf(r.Published), itoa(workItems(shown.Carried))+" carried"
			if n := workItems(shown.Without); n > 0 {
				work += ", " + itoa(n) + " not"
			}
			if n := workItems(shown.Unsaid); n > 0 {
				work += ", " + itoa(n) + " unsaid"
			}
		} else {
			done := 0
			for _, w := range shown.Planned {
				if w.Stands == workitem.StateDone && w.Kind != workitem.KindRoadmap {
					done++
				}
			}
			work += ", " + itoa(done) + " done"
		}
		confirm := "-"
		if n := len(shown.ToConfirm); n > 0 {
			confirm = itoa(n)
		}
		rows = append(rows, []string{workItemText(r.Full()), out, work, confirm})
	}
	if len(rows) == 1 {
		return []string{workItemText(p.Name) + " has no release: brigade release add " + c.word(p) + " <name> adds one"}
	}
	var out []string
	for _, row := range padTable(rows) {
		out = append(out, tableRow(row))
	}
	return out
}

// releaseVerb does one verb of `brigade release`.
func (c *boardCall) releaseVerb(ask *projectAsk) ([]string, error) {
	p, err := c.named(ask.project)
	if err != nil {
		return nil, err
	}
	switch ask.verb {
	case projectList:
		return c.releases(p), nil
	case projectAdd:
		return c.addRelease(ask, p)
	}
	r, err := c.release(p, ask.label)
	if err != nil {
		return nil, err
	}
	name := strconv.Quote(c.citeRelease(r))
	set, done, same := workitem.ReleaseFields{}, "", ""
	change := false
	var planned []*workitem.Item
	switch ask.verb {
	case projectShow:
		c.res.Release = c.showsRelease(r)
		if ask.opts.Beside {
			return besideLines(c.board, "release "+name, "release "+releaseNotes+" "+c.word(p)+" "+c.releaseWord(r)+" --settle", textBeside{"text of its notes", &r.Notes}), nil
		}
		return c.releaseLines(c.res.Release), nil
	case releaseNotes:
		if r.Dropped {
			return nil, c.droppedRelease(r)
		}
		if err := ask.over("the text of the notes of "+name, &r.Notes); err != nil {
			return nil, err
		}
		write, over, err := ask.change(&r.Notes, ask.text, "the text of the notes of "+name)
		if err != nil {
			return nil, err
		}
		done, same = "written: the notes of "+name, "unchanged: the notes of "+name+" already read so"
		if ask.opts.None {
			done, same = "removed: the notes of "+name, "unchanged: "+name+" has no notes"
		}
		set.Notes, change = &ask.text, write
		if over != nil {
			set.Over = &workitem.ReleaseOver{Notes: over}
		}
	case releasePublish:
		return c.publish(ask, p, r)
	case releaseConfirm:
		return c.confirm(ask, p, r)
	case releaseCarried:
		return c.carried(ask, r)
	case projectRename:
		if err := c.freeRelease(p.ID, r.Line, ask.name, r.ID); err != nil {
			return nil, err
		}
		done, same = "renamed: "+name+" is now "+strconv.Quote(workItemText(ask.name)), "unchanged: it is called "+name+" already"
		set.Name, change = &ask.name, ask.name != r.Name
	case projectDrop:
		drop := !ask.opts.Back
		done, same = "dropped: "+name+" is in no list, and its name is free; release drop "+c.word(p)+" "+r.ID+" --back takes it back", "unchanged: "+name+" is dropped already"
		if !drop {
			done, same = "taken back: "+name, "unchanged: "+name+" is not dropped"
			if err := c.freeRelease(p.ID, r.Line, r.Name, r.ID); r.Dropped && err != nil {
				return nil, err
			}
		}
		set.Dropped, change = &drop, drop != r.Dropped
		if drop && change {
			planned = c.board.GoesOut(r)
		}
	}
	if !change {
		c.res.Release = c.showsRelease(r)
		if ask.verb == releaseNotes {
			return append([]string{same}, c.releaseBesides(r)...), nil
		}
		return []string{same}, nil
	}
	if err := c.store.ChangeRelease(r, set, c.who); err != nil {
		return nil, projectWriteError(err)
	}
	lines, err := c.wroteRelease(r.ID, strings.Split(done, "\n")...)
	if ask.verb == projectDrop && err == nil {
		lines = append(append(lines, c.leftBy(planned)...), c.waitedFor(r.ID)...)
	}
	if ask.verb == releaseNotes && err == nil {
		lines = append(lines, c.releaseBesides(c.board.Release(r.ID))...)
	}
	return lines, err
}

// leftBy says where the work goes that was to go out in a release that is
// dropped now.
func (c *boardCall) leftBy(planned []*workitem.Item) []string {
	var none, lines []string
	for _, had := range planned {
		it := c.board.ByID(had.ID)
		if it == nil {
			continue
		}
		var words []string
		for _, id := range c.board.Unreleased(it) {
			words = append(words, releaseCited(c.board, id))
		}
		if with := c.board.WithRoadmap(it); len(with) > 0 {
			for _, id := range with {
				words = append(words, releaseCited(c.board, id))
			}
			words[len(words)-1] += ", as its roadmap item"
		}
		if len(words) == 0 {
			none = append(none, itoa(it.Number))
			continue
		}
		lines = append(lines, "goes on: "+itoa(it.Number)+", to go out in "+strings.Join(words, " and "))
	}
	if len(none) > 0 {
		lines = append([]string{"was to go out in it, and goes out in none now: " + strings.Join(none, ", ")}, lines...)
	}
	return lines
}

func (c *boardCall) wroteRelease(id string, lines ...string) ([]string, error) {
	c.res.Changed = true
	if err := c.again(); err != nil {
		return nil, err
	}
	r := c.board.Release(id)
	if r == nil {
		return nil, &protocol.Error{Code: protocol.CodeInternal, Message: "the release was written and could not be read back"}
	}
	c.res.Release = c.showsRelease(r)
	return lines, nil
}

func (c *boardCall) addRelease(ask *projectAsk, p *workitem.Project) ([]string, error) {
	line := ""
	if ask.opts.Line != nil {
		line = *ask.opts.Line
	}
	if err := c.freeRelease(p.ID, line, ask.name, ""); err != nil {
		return nil, err
	}
	set := workitem.ReleaseFields{Project: &p.ID, Name: &ask.name, Published: ask.opts.Published}
	if line != "" {
		set.Line = &line
	}
	id, err := c.store.AddRelease(c.board, set, c.who)
	if err != nil {
		return nil, projectWriteError(err)
	}
	said, err := c.wroteRelease(id, "")
	if err != nil {
		return nil, err
	}
	said[0] = "added: the release " + strconv.Quote(c.citeRelease(c.res.Release.Release)) + ", " + c.releaseState(c.res.Release.Release)
	return said, nil
}

// goalOf is the number of the first roadmap item among them.
func goalOf(items []*workitem.Item) int {
	return items[slices.IndexFunc(items, (*workitem.Item).IsRoadmap)].Number
}

// unfinished is where what a release comes out without goes: the release
// named, or none.
func (c *boardCall) unfinished(ask *projectAsk, p *workitem.Project, r *workitem.Release, left []*workitem.Item) (*workitem.Release, error) {
	if ask.opts.Unfinished == nil {
		if len(left) == 0 {
			return nil, nil
		}
		in, says := strconv.Quote(c.citeRelease(r)), []string{}
		var goals, named []string
		for _, it := range left {
			name := itoa(it.Number) + " " + strconv.Quote(protocol.TruncateRunes(workItemText(it.Title), workItemTitleCell))
			if it.IsRoadmap() {
				goals = append(goals, name)
			} else {
				named = append(named, name+" ("+c.stands(it.ID)+")")
			}
		}
		if len(named) > 0 {
			says = append(says, "work that is to go out in "+in+" is not done: "+strings.Join(named, "; ")+". Say where it goes: --unfinished <release> puts all of it in another, --unfinished none in none, and "+
				"brigade work-item release <number> "+c.word(p)+" <release> one of them")
		}
		switch {
		case len(goals) == 1:
			says = append(says, "roadmap item "+goals[0]+" is to go out in "+in+" and nobody has said that it ended: close it if it has (brigade work-item close "+itoa(goalOf(left))+" done), or say where it goes on with --unfinished <release> or --unfinished none; "+
				"either way its finished work goes out now, and the rest goes where it goes")
		case len(goals) > 1:
			says = append(says, "roadmap items are to go out in "+in+" and nobody has said that they ended: "+strings.Join(goals, "; ")+". Close each that has (brigade work-item close <number> done), and say where the others go on with --unfinished <release> or --unfinished none; "+
				"either way their finished work goes out now, and the rest goes where they go")
		}
		return nil, &protocol.Error{
			Code:    protocol.CodeConflict,
			Message: strings.Join(says, ". And ") + "; nothing was changed",
			Details: map[string]string{"field": "unfinished", "reason": ReasonUnfinished},
		}
	}
	if strings.EqualFold(*ask.opts.Unfinished, roadmapNone) {
		return nil, nil
	}
	next, err := c.release(p, *ask.opts.Unfinished)
	switch {
	case err != nil:
		return nil, err
	case next.ID == r.ID || next.Out() || next.Dropped:
		return nil, markRefused("unfinished", ReasonNotOut, strconv.Quote(c.citeRelease(next))+" cannot take what is unfinished: name a release that is still to come out")
	}
	return next, nil
}

// publish says that a release is out, and what it carried: every item that is
// done and names it, or is in it because its roadmap item is. What is not done
// goes where the caller says before that, so a call that stops half way is sent
// again; and what goes out with a roadmap item that goes on is written down
// first, because it would go on with it otherwise.
func (c *boardCall) publish(ask *projectAsk, p *workitem.Project, r *workitem.Release) ([]string, error) {
	name := strconv.Quote(c.citeRelease(r))
	now := c.board.NextOut(p.ID, c.inv.Deps.now())
	when := &now
	if ask.opts.Published != nil {
		when = ask.opts.Published
	}
	var notes *string
	if ask.opts.NotesFile != nil && ask.text != r.Notes.Text {
		notes = &ask.text
	}
	// wrote says the notes that were given, and what stands beside them.
	wrote := func(lines []string, err error) ([]string, error) {
		if err != nil || ask.opts.NotesFile == nil {
			return lines, err
		}
		if notes != nil {
			lines = append(lines, "written: its notes")
		}
		return append(lines, c.releaseBesides(c.board.Release(r.ID))...), nil
	}
	switch {
	case r.Dropped:
		return nil, c.droppedRelease(r)
	case r.Out() && (ask.opts.Published == nil || r.Published == *when) && notes != nil:
		// Published before, and its notes came afterwards.
		if err := c.store.ChangeRelease(r, workitem.ReleaseFields{Notes: notes}, c.who); err != nil {
			return nil, projectWriteError(err)
		}
		return wrote(c.wroteRelease(r.ID, "unchanged: "+name+" is "+c.releaseState(r)))
	case r.Out() && (ask.opts.Published == nil || r.Published == *when):
		c.res.Release = c.showsRelease(r)
		return wrote([]string{"unchanged: " + name + " is " + c.releaseState(r) + "; release carried says what it came out with"}, nil)
	case r.Out():
		if err := c.store.ChangeRelease(r, workitem.ReleaseFields{Published: when, Notes: notes}, c.who); err != nil {
			return nil, projectWriteError(err)
		}
		return wrote(c.wroteRelease(r.ID, "published: "+name+" came out on "+*when))
	}
	set := workitem.ReleaseFields{Published: when, Notes: notes, Carried: map[string]string{}}
	var left, goesOn, along []*workitem.Item
	withRoadmap := false
	for _, it := range c.board.Within(r.ID) {
		names := slices.Contains(it.Releases, r.ID)
		switch by := c.board.DoneBy(it); {
		case by != "":
			set.Carried[it.ID] = by
			withRoadmap = withRoadmap || !names
		case names && it.IsRoadmap() && len(c.board.Unreleased(it)) > 1:
			// Its work is spread over several releases, so it goes on in the others.
			goesOn = append(goesOn, it)
		case names:
			left = append(left, it)
		case c.board.DoneBy(c.board.RoadmapOf(it)) == "":
			along = append(along, it)
		case len(c.board.WithRoadmap(it)) == 1:
			// Its roadmap item has ended, and takes it nowhere.
			left = append(left, it)
		}
	}
	next, err := c.unfinished(ask, p, r, left)
	if err != nil {
		return nil, err
	}
	ahead, count := c.board.SaidAhead(r), 0
	for _, it := range c.board.Items {
		if !it.IsRoadmap() && (set.Carried[it.ID] != "" || slices.Contains(ahead, it)) {
			count++
		}
	}
	if withRoadmap && len(left)+len(goesOn) > 0 {
		if err := c.store.ChangeRelease(r, workitem.ReleaseFields{Carried: set.Carried}, c.who); err != nil {
			return nil, projectWriteError(err)
		}
		if err := c.again(); err != nil {
			return nil, err
		}
		if r = c.board.Release(r.ID); r == nil {
			return nil, &protocol.Error{Code: protocol.CodeInternal, Message: "the release was written and could not be read back"}
		}
		set.Carried = map[string]string{}
	}
	for _, it := range goesOn {
		if err := c.store.Change(it, &workitem.Fields{Releases: &workitem.Links{Drop: []string{r.ID}}}, "", c.who); err != nil {
			return nil, workItemWriteError(err)
		}
	}
	var moved []string
	for _, it := range left {
		links := &workitem.Links{}
		if slices.Contains(it.Releases, r.ID) {
			links.Drop = []string{r.ID}
		}
		if next != nil && !slices.Contains(it.Releases, next.ID) {
			links.Add = []string{next.ID}
		}
		if len(links.Add)+len(links.Drop) == 0 {
			continue
		}
		if err := c.store.Change(it, &workitem.Fields{Releases: links}, "", c.who); err != nil {
			return nil, workItemWriteError(err)
		}
		moved = append(moved, itoa(it.Number))
	}
	if err := c.store.ChangeRelease(r, set, c.who); err != nil {
		return nil, projectWriteError(err)
	}
	lines, err := wrote(c.wroteRelease(r.ID, "published: "+name+", with "+counted(count, "work item", "work items")))
	if err != nil {
		return nil, err
	}
	if len(moved) > 0 {
		where := "in no release now: "
		if next != nil {
			where = "to go out in " + strconv.Quote(c.citeRelease(next)) + " now: "
		}
		lines = append(lines, where+strings.Join(moved, ", "))
	}
	for _, it := range goesOn {
		lines = append(lines, "goes on: "+itoa(it.Number)+", "+strings.Join(releaseWords(c.board, c.board.ByID(it.ID)), "; "))
	}
	if len(along) > 0 {
		var with []string
		for _, it := range along {
			with = append(with, itoa(it.Number))
		}
		lines = append(lines, "not done, and goes where its roadmap item does: "+strings.Join(with, ", "))
	}
	return append(append(lines, c.waitedFor(r.ID)...), c.aheadLines(c.board.Release(r.ID), c.res.Release.ToConfirm)...), nil
}

// waitedFor says of each item that waits on a release what its coming out, or
// its being dropped, means for it.
func (c *boardCall) waitedFor(release string) []string {
	var out []string
	for _, it := range c.board.Items {
		if !slices.ContainsFunc(it.WaitsSaid(), workitem.Wait{Release: release}.Same) || it.Ended() || c.board.Stands(it) == workitem.StateDone {
			continue
		}
		if c.board.Release(release).Dropped {
			n := itoa(it.Number)
			out = append(out, n+" waited on it: ask whether it is still needed (brigade work-item waits "+n+" none, or what it waits on in its place)")
			continue
		}
		if !c.board.Release(release).Out() {
			out = append(out, itoa(it.Number)+" waits on it again")
			continue
		}
		rest := "waits on nothing now"
		if waits := workItemWaitsOf(c.board, it); len(waits) > 0 {
			rest = workItemWaitWords(waits) + " still"
		}
		out = append(out, itoa(it.Number)+" waited on it and "+rest)
	}
	return out
}

// confirm says again, now that the release is out, what was said ahead of it.
func (c *boardCall) confirm(ask *projectAsk, p *workitem.Project, r *workitem.Release) ([]string, error) {
	name := strconv.Quote(c.citeRelease(r))
	if !r.Out() || r.Dropped {
		return nil, markRefused("release", ReasonNotOut, name+" is not out, so nothing that was said ahead of it is so yet: release publish says that it is")
	}
	ahead := c.ahead(r)
	if ask.opts.All {
		ahead = c.meant(ahead)
	} else {
		var named []markAhead
		for _, label := range ask.labels {
			of, err := c.labelled(p, label)
			if err != nil {
				return nil, err
			}
			i := slices.IndexFunc(ahead, func(m markAhead) bool { return m.Requirement == of.ID })
			if i < 0 {
				return nil, &protocol.Error{Code: protocol.CodeNotFound, Message: "nothing was said of " + c.cite(of) + " ahead of " + name + " that is still to confirm; nothing was changed", Details: map[string]string{"field": "label", "reason": ReasonNoSuchMark}}
			}
			if !slices.ContainsFunc(named, func(m markAhead) bool { return m.Requirement == of.ID }) {
				named = append(named, ahead[i])
			}
		}
		ahead = named
	}
	var lines []string
	at := map[int][2]string{}
	for _, one := range ahead {
		if !c.board.IsSo(one.Mark.Since, c.inv.Deps.now()) {
			why := " once every release it was said of is out"
			if i := slices.IndexFunc(one.Mark.Since.Releases, func(id string) bool { r := c.board.Release(id); return r != nil && r.Dropped }); i >= 0 {
				why = " was said of " + strconv.Quote(releaseCited(c.board, one.Mark.Since.Releases[i])) + " too, which was dropped: requirement mark says it without that"
			}
			lines = append(lines, "left: "+one.Named+" "+markSays[one.Mark.Is]+why)
			continue
		}
		of := c.board.Requirement(one.Requirement)
		m := workitem.MarkFields{Is: one.Mark.Is, Does: one.Mark.Does, DoesNot: one.Mark.DoesNot, Since: one.Mark.Since}
		version, err := c.store.Mark(c.board, of, m, "", c.who)
		if err != nil {
			return nil, projectWriteError(err)
		}
		c.res.Changed = true
		at[len(lines)] = [2]string{one.Requirement, version}
		lines = append(lines, "confirmed: "+one.Named+" "+markSays[m.Is]+", since "+sinceWords(c.board, m.Since))
	}
	if !c.res.Changed {
		c.res.Release = c.showsRelease(r)
		return append(lines, "unchanged: nothing that was said ahead of "+name+" is left to confirm"), nil
	}
	if err := c.again(); err != nil {
		return nil, err
	}
	for i, wrote := range at {
		lines[i] += c.todayWords(c.board.Requirement(wrote[0])) + versionWords(wrote[1])
	}
	return c.wroteRelease(r.ID, lines...)
}

// carried says of items, after a release came out, whether it carried them.
func (c *boardCall) carried(ask *projectAsk, r *workitem.Release) ([]string, error) {
	name := strconv.Quote(c.citeRelease(r))
	if r.Dropped {
		return nil, c.droppedRelease(r)
	}
	if !r.Out() {
		return nil, markRefused("release", ReasonNotOut, name+" is not out: brigade work-item release says what is to go out in it, and release publish what it came out with")
	}
	set := workitem.ReleaseFields{Carried: map[string]string{}}
	var said, unnamed []string
	for _, n := range ask.numbers {
		it, err := workItemOf(c.board, n)
		if err != nil {
			return nil, err
		}
		c.notes = append(c.notes, workItemFormerlyLines(movedKeys(c.board, n), 0)...)
		in := c.board.InRelease(it, r.ID)
		if ask.opts.Not {
			if in == workitem.InWithout || slices.Contains(set.Without, it.ID) {
				continue
			}
			set.Without = append(set.Without, it.ID)
		} else {
			by := c.board.DoneBy(it)
			if by == "" {
				return nil, markRefused("number", ReasonNotDone, itoa(it.Number)+" is not done, so no release carried it; nothing was changed")
			}
			if in == workitem.InCarried && slices.Contains(it.Releases, r.ID) || set.Carried[it.ID] != "" {
				continue
			}
			set.Carried[it.ID] = by
			if !slices.Contains(it.Releases, r.ID) && len(it.Releases) < workitem.MaxReleasesNamed {
				unnamed = append(unnamed, it.ID)
			}
		}
		said = append(said, itoa(it.Number))
	}
	if len(said) == 0 {
		c.res.Release = c.showsRelease(r)
		return []string{"unchanged: that was said of " + name + " already"}, nil
	}
	// What it carried names it from now on, so that the item says so too.
	for _, id := range unnamed {
		if err := c.store.Change(c.board.ByID(id), &workitem.Fields{Releases: &workitem.Links{Add: []string{r.ID}}}, "", c.who); err != nil {
			return nil, workItemWriteError(err)
		}
	}
	if err := c.store.ChangeRelease(r, set, c.who); err != nil {
		return nil, projectWriteError(err)
	}
	word := " carried "
	if ask.opts.Not {
		word = " came out without "
	}
	return c.wroteRelease(r.ID, "said: "+name+word+strings.Join(said, ", "))
}

// releaseWords is how the item is in each release that it names, and in each
// that it is in because its roadmap item is.
func releaseWords(board *workitem.Board, it *workitem.Item) []string {
	var out []string
	for _, id := range it.Releases {
		name := releaseCited(board, id)
		words := map[string]string{
			workitem.InPlanned: "to go out in " + name,
			workitem.InCarried: "out in " + name,
			workitem.InWithout: name + " came out without it",
			workitem.InUnsaid:  "nobody has said whether " + name + " came out with it",
			workitem.InEarlier: name + " came out with it before it was opened again",
			"":                 name + " was dropped",
		}[board.InRelease(it, id)]
		out = append(out, words)
	}
	for _, id := range board.CarriedBy(it) {
		words := releaseCited(board, id) + " came out with it already, though it does not name that"
		if board.RoadmapOf(it) != nil && len(it.Releases) == 0 {
			words = "out in " + releaseCited(board, id)
		}
		out = append(out, words)
	}
	for _, id := range board.WithRoadmap(it) {
		words := "to go out in " + releaseCited(board, id) + ", as its roadmap item"
		if board.InRelease(it, id) == workitem.InUnsaid {
			words = "nobody has said whether " + releaseCited(board, id) + " came out with it, as with its roadmap item"
		}
		out = append(out, words)
	}
	return out
}

// releaseLeft is what keeps finished work on the board though a release it
// names is out: that one came out without it, or nobody has said, or it was
// opened again and names no other. "" for any other.
func releaseLeft(board *workitem.Board, it *workitem.Item) string {
	with := board.WithRoadmap(it)
	if len(it.Releases)+len(with) == 0 || board.Stands(it) != workitem.StateDone || board.Shipped(it) {
		return ""
	}
	words, asks, over := releaseWords(board, it), []string{}, []string{}
	if len(with) > 0 {
		// None of its own counts: it goes out with its roadmap item, or did.
		for i, id := range with {
			if board.InRelease(it, id) == workitem.InUnsaid {
				asks = append(asks, words[len(words)-len(with)+i])
			}
		}
		return strings.Join(asks, "; ")
	}
	for i, id := range it.Releases {
		switch board.InRelease(it, id) {
		case workitem.InWithout, workitem.InUnsaid:
			asks = append(asks, words[i])
		case workitem.InEarlier, "":
			over = append(over, words[i])
		}
	}
	if len(over) == len(it.Releases) {
		asks = over
	}
	return strings.Join(asks, "; ")
}

// leavesReleases is the releases that are not out and that the item names: work
// that is put off or dropped is in none of them any more.
func leavesReleases(board *workitem.Board, it *workitem.Item) *workitem.Links {
	if drop := board.Unreleased(it); len(drop) > 0 {
		return &workitem.Links{Drop: drop[:min(len(drop), workitem.MaxReleasesNamed)]}
	}
	return nil
}
