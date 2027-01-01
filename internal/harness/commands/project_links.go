package commands

import (
	"slices"
	"strconv"
	"strings"

	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// The verbs of `brigade work-item` that put an item in a project and say
// what it serves and breaks there, and which release it is to go out in (work
// item 579).
const (
	workItemProject = "project"
	workItemServes  = "serves"
	workItemBreaks  = "breaks"
	workItemRelease = "release"
)

// WorkItemLinksUsage is the `usage` message of the four.
const WorkItemLinksUsage = "work-item project <number> <project> | none puts an item in a project; serves <number> <project> <label>… says which requirements it serves, " +
	"breaks <number> <project> <label>… which it breaks, and release <number> <project> <release>… which releases it is to go out in; with --not they say that it does not"

// ReasonNotOnTheLists is a release named for work that is dropped or put off.
const ReasonNotOnTheLists = "not_on_the_lists"

// ReasonTooManyLinks is an item that would serve, or break, more
// requirements than workitem.MaxLinks.
const ReasonTooManyLinks = "too_many_links"

// workItemLinks does one of the four verbs. It is a call of its own beside
// runWorkItem because it names projects and labels, which the board gives.
func (inv Invocation) workItemLinks(opts WorkItemOptions) error {
	verb, args := inv.Args[0], inv.Args[1:]
	least := 3
	if verb == workItemProject {
		least = 2
	}
	if len(args) < least || verb == workItemProject && (len(args) > 2 || opts.Not) || bareFlags(opts) {
		return usage(WorkItemLinksUsage)
	}
	number, err := workItemNumber(args[0])
	if err != nil {
		return err
	}
	m, who, err := inv.boardSession("work-item")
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
	res := workItemResult{SelfSessionID: m.BrigadeSessionID, Verb: verb, Renumbered: c.res.Renumbered, Note: inv.boardNote(m, workItemNote(m))}
	before := c.board.Questions()
	line, err := c.link(verb, number, args[1:], opts.Not, &res)
	server.send()
	if err != nil {
		return server.missing(err)
	}
	lines := []string{line}
	if res.Changed {
		if err := c.again(); err != nil {
			return err
		}
		asked, said := c.askAgain(before)
		res.ToAnswer, lines = asked, append(lines, said...)
	}
	if inv.JSON {
		return writeJSON(inv.Out, res)
	}
	return writeLines(inv.Out, slices.Concat(inv.boardUnsharedLines(m), workItemRenumberedLines(res.Renumbered), workItemFormerlyLines(res.Formerly, res.FormerlyMore), c.notes, lines)...)
}

// bareFlags reports whether any flag of the other verbs was given.
func bareFlags(o WorkItemOptions) bool {
	return o.List != "" || o.Project != "" || o.To != "" || o.Mine || o.Nobody || o.Tag != "" || o.Closed || o.Later || o.Waiting || o.Comment || o.All || o.Out != "" || o.NoOpen ||
		len(o.Releases) > 0 || o.NoDescription || o.Over != nil || o.Settle != nil || o.Beside || o.Description || o.Earlier != nil
}

func (c *boardCall) link(verb string, number int, args []string, not bool, res *workItemResult) (string, error) {
	it, err := workItemByNumber(c.board, number)
	if err != nil {
		return "", err
	}
	res.Item, res.Stands = it, c.board.Stands(it)
	res.Formerly, res.FormerlyMore = workItemFormerlyOf(c.board, it, res.Renumbered)
	name := itoa(it.Number) + " " + strconv.Quote(workItemText(it.Title))
	set, line := &workitem.Fields{}, ""
	if verb == workItemProject {
		id := ""
		line = "taken out: " + name + " is in no project of its own"
		if args[0] != roadmapNone {
			p, err := c.named(args[0])
			if err != nil {
				return "", err
			}
			id, line = p.ID, "put: "+name+" is in "+workItemText(p.Name)
		}
		if id == it.Project {
			return "unchanged: " + name + " is there already", nil
		}
		set.Project = &id
	} else {
		fields := c.linkFields
		if verb == workItemRelease {
			fields = c.releaseFields
		}
		if line, err = fields(verb, it, args, not, set); err != nil || *set == (workitem.Fields{}) {
			return line, err
		}
	}
	if err := c.store.Change(it, set, "", c.who); err != nil {
		return "", workItemWriteError(err)
	}
	res.Changed = true
	if after, err := c.board.ReadItem(c.store.Folder, it.ID); err == nil && after != nil {
		c.board.Has(after)
		res.Item, res.Stands = after, c.board.Stands(after)
		if p := c.board.ProjectOf(after); verb == workItemProject && after.Project == "" && p != nil {
			line += ", and in " + workItemText(p.Name) + " through its roadmap item"
		}
	}
	return line, nil
}

// requirements is each requirement named as one word, its project's name and
// its label, for a flag.
func (c *boardCall) requirements(words []string) ([]*workitem.Requirement, error) {
	var out []*workitem.Requirement
	for _, word := range words {
		word = strings.TrimSpace(word)
		i := strings.LastIndexByte(word, ' ')
		if i < 0 {
			return nil, &protocol.Error{Code: protocol.CodeInvalidInput, Message: "--serves names a requirement by its project and its label in one word, as 'Lantern R17'", Details: map[string]string{"field": "label", "reason": ReasonNoSuchRequirement}}
		}
		p, err := c.named(strings.TrimSpace(word[:i]))
		if err != nil {
			return nil, err
		}
		r, err := c.labelled(p, word[i+1:])
		if err != nil {
			return nil, err
		}
		if !slices.Contains(out, r) {
			out = append(out, r)
		}
	}
	if len(out) > workitem.MaxLinks {
		return nil, &protocol.Error{Code: protocol.CodeInvalidInput, Message: "an item serves at most " + itoa(workitem.MaxLinks) + " requirements", Details: map[string]string{"field": "label", "reason": ReasonTooManyLinks}}
	}
	return out, nil
}

// linkFields is what serves and breaks change, and the line that says it.
func (c *boardCall) linkFields(verb string, it *workitem.Item, args []string, not bool, set *workitem.Fields) (string, error) {
	p, err := c.named(args[0])
	if err != nil {
		return "", err
	}
	had := it.Serves
	if verb == workItemBreaks {
		had = it.Breaks
	}
	var ids, cited []string
	for _, label := range args[1:] {
		r, err := c.labelled(p, label)
		if err != nil {
			return "", err
		}
		if slices.Contains(had, r.ID) == not && !slices.Contains(ids, r.ID) {
			ids, cited = append(ids, r.ID), append(cited, c.cite(r))
		}
	}
	name := itoa(it.Number) + " " + strconv.Quote(workItemText(it.Title))
	if len(ids) == 0 {
		return "unchanged: " + name + " already reads so", nil
	}
	if len(ids) > workitem.MaxLinks {
		return "", &protocol.Error{Code: protocol.CodeInvalidInput, Message: "one command names at most " + itoa(workitem.MaxLinks) + " requirements: send it in parts", Details: map[string]string{"field": "label", "reason": ReasonTooManyLinks}}
	}
	links := &workitem.Links{Add: ids}
	line := verb + ": " + name + " " + verb + " " + strings.Join(cited, ", ")
	if not {
		links = &workitem.Links{Drop: ids}
		line = verb + ": " + name + " no longer " + verb + " " + strings.Join(cited, ", ")
	} else if len(had)+len(ids) > workitem.MaxLinks {
		return "", &protocol.Error{Code: protocol.CodeInvalidInput, Message: "an item " + verb + " at most " + itoa(workitem.MaxLinks) + " requirements, and " + itoa(it.Number) + " has " + itoa(len(had)), Details: map[string]string{"field": "label", "reason": ReasonTooManyLinks}}
	}
	if verb == workItemBreaks {
		set.Breaks = links
	} else {
		set.Serves = links
	}
	if verb == workItemServes && !not && c.board.ProjectOf(it) == nil {
		// What it is for says which project it is in, as when a roadmap item is
		// added: it is read there, with what is out of scope.
		set.Project = &p.ID
		line += ", and is in " + workItemText(p.Name)
	}
	return line, nil
}

// releaseFields is linkFields for the releases an item is to go out in.
func (c *boardCall) releaseFields(verb string, it *workitem.Item, args []string, not bool, set *workitem.Fields) (string, error) {
	p, err := c.named(args[0])
	if err != nil {
		return "", err
	}
	var ids, cited []string
	for _, word := range args[1:] {
		r, err := c.release(p, word)
		if err != nil {
			return "", err
		}
		if slices.Contains(it.Releases, r.ID) != not || slices.Contains(ids, r.ID) {
			continue
		}
		if r.Dropped && !not {
			return "", c.droppedRelease(r)
		}
		name := c.citeRelease(r)
		if r.Out() && !not {
			return "", markRefused("release", ReasonNotOut, strconv.Quote(name)+" is out already: brigade release carried "+c.word(p)+" "+c.releaseWord(r)+" "+itoa(it.Number)+" says that it came out with it")
		}
		if stands := c.board.Stands(it); !not && (stands == workitem.StateDropped || stands == workitem.StateLater) {
			return "", markRefused("release", ReasonNotOnTheLists, itoa(it.Number)+" goes out in no release: it "+map[string]string{workitem.StateDropped: "was dropped", workitem.StateLater: "is put off"}[stands])
		}
		ids, cited = append(ids, r.ID), append(cited, name)
	}
	name := itoa(it.Number) + " " + strconv.Quote(workItemText(it.Title))
	switch {
	case len(ids) == 0:
		return "unchanged: " + name + " already reads so", nil
	case len(ids) > workitem.MaxReleasesNamed, !not && len(ids)+len(it.Releases) > workitem.MaxReleasesNamed:
		return "", markRefused("release", ReasonTooManyLinks, "an item goes out in at most "+itoa(workitem.MaxReleasesNamed)+" releases, and "+itoa(it.Number)+" has "+itoa(len(it.Releases)))
	case not:
		set.Releases = &workitem.Links{Drop: ids}
		return verb + ": " + name + " no longer goes out in " + strings.Join(cited, ", "), nil
	}
	set.Releases = &workitem.Links{Add: ids}
	return verb + ": " + name + " goes out in " + strings.Join(cited, ", "), nil
}

// workItemSatisfies is what an item has to satisfy, for whoever works on it:
// what is out of the project's scope, the text of its roadmap item, and the
// requirements that the two serve and that it breaks. Unknown is the ids of
// requirements that are not on this machine yet.
type workItemSatisfies struct {
	Project    *projectRef        `json:"project,omitzero"`
	OutOfScope string             `json:"out_of_scope,omitzero"`
	Roadmap    *workItemDelivery  `json:"roadmap,omitzero"`
	Serves     []requirementShown `json:"serves,omitzero"`
	Breaks     []requirementShown `json:"breaks,omitzero"`
	Unknown    []string           `json:"unknown,omitzero"`
}

// workItemDelivery is the roadmap item with its text.
type workItemDelivery struct {
	roadmapRef  `json:",inline"`
	Description string `json:"description,omitzero"`
}

// satisfies is nil for an item that no project has anything to say of.
func (c *boardCall) satisfies(it *workitem.Item) *workItemSatisfies {
	out := &workItemSatisfies{}
	above := c.board.RoadmapOf(it)
	serves := slices.Clone(it.Serves)
	if above != nil {
		for _, id := range above.Serves {
			if !slices.Contains(serves, id) {
				serves = append(serves, id)
			}
		}
	}
	p := c.board.ProjectOf(it)
	if len(it.Releases)+len(c.board.WithRoadmap(it)) == 0 && p == nil && it.Project == "" && (above == nil || above.Project == "") && len(serves)+len(it.Breaks) == 0 {
		return nil
	}
	if p != nil {
		out.Project, out.OutOfScope = &projectRef{ID: p.ID, Name: p.Name}, p.OutOfScope.Text
	}
	if above != nil {
		out.Roadmap = &workItemDelivery{roadmapRef: roadmapRef{ID: above.ID, Number: above.Number, Title: above.Title, Stands: c.board.Stands(above)}, Description: above.Description}
	}
	take := func(ids []string) (found []requirementShown) {
		for _, id := range ids {
			if r := c.board.Requirement(id); r != nil {
				found = append(found, c.shown(r))
			} else {
				out.Unknown = append(out.Unknown, id)
			}
		}
		return found
	}
	out.Serves, out.Breaks = take(serves), take(it.Breaks)
	return out
}

func (c *boardCall) satisfiesLines(it *workitem.Item, s *workItemSatisfies) []string {
	if s == nil {
		return nil
	}
	out := []string{"", "what it has to satisfy:"}
	project, page := "", ""
	if p := c.board.ProjectOf(it); p != nil {
		project, page = workItemText(p.Name), "(brigade project show "+c.word(p)+" prints the page)"
		if p.Dropped {
			project += " (dropped)"
		}
	}
	switch {
	case s.Project != nil && it.Project == "":
		out = append(out, "  project: "+project+", its roadmap item's "+page)
	case s.Project != nil:
		out = append(out, "  project: "+project+" "+page)
	case it.Project != "":
		out = append(out, "  project: one that this machine does not have yet ("+it.Project+")")
	case s.Roadmap != nil && c.board.RoadmapOf(it).Project != "":
		out = append(out, "  project: its roadmap item's, which this machine does not have yet ("+c.board.RoadmapOf(it).Project+")")
	}
	for _, words := range releaseWords(c.board, it) {
		out = append(out, "  release: "+words)
	}
	if s.Roadmap != nil && s.Roadmap.Description != "" {
		out = append(append(out, "  "+itoa(s.Roadmap.Number)+" "+workItemText(s.Roadmap.Title)+", the roadmap item it is under:"), workItemBlock(s.Roadmap.Description)...)
	}
	for _, part := range []struct {
		word string
		all  []requirementShown
	}{{"serves", s.Serves}, {"breaks", s.Breaks}} {
		for _, r := range part.all {
			out = append(out, "  "+part.word+" "+c.cite(r.Requirement)+": "+workItemText(r.Title.Text))
			if r.Text.Text != "" {
				out = append(out, workItemBlock(r.Text.Text)...)
			}
			for _, line := range c.readingLines(r) {
				out = append(out, "    "+line)
			}
		}
	}
	for _, id := range s.Unknown {
		out = append(out, "  names a requirement that this machine does not have yet ("+id+")")
	}
	if s.OutOfScope != "" {
		out = append(append(out, "  out of scope:"), workItemBlock(s.OutOfScope)...)
	}
	return out
}
