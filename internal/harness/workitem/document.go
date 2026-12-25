// document.go brings a document into a project (work item 579): Markdown,
// whose headings become the project's requirements.
//
// Everything is checked before the first file is written, and the same
// document again adds only what is missing: the id of an imported
// requirement is made of the project's id and the demand's words, so a
// second run, after one that stopped half way or on another machine at the
// same moment, writes into the same directories.

package workitem

import (
	"cmp"
	"crypto/sha256"
	"encoding/hex"
	"fmt"
	"regexp"
	"slices"
	"strings"
	"unicode/utf8"
)

// A Document is what a project's import reads out of a text.
type Document struct {
	Text         string
	OutOfScope   string
	Requirements []DocumentRequirement
}

// A DocumentRequirement is one heading that is a requirement.
type DocumentRequirement struct {
	// Line is the heading's, from 1.
	Line int
	// Label is the one at its front, or empty.
	Label   string
	Title   string
	Text    string
	Heading string
}

// A DocumentFault is why a document is not taken: the line it is at, 0 for
// the whole, and the reason in words that follow it.
type DocumentFault struct {
	Line int    `json:"line,omitzero"`
	Says string `json:"says"`
}

var (
	headingPattern = regexp.MustCompile(`^ {0,3}(#{1,6})[ \t]+(.*?)(?:[ \t]+#+)?[ \t]*$`)
	fencePattern   = regexp.MustCompile("^ {0,3}(`{3,}|~{3,})(.*)$")
	// A label at the front of a heading: the board's own form, or another
	// with a hyphen that something sets apart from the words, so that
	// "UTF-8 is read" has none.
	labelPatterns = []*regexp.Regexp{
		regexp.MustCompile(`^(R[0-9]{1,9}(?:\.[0-9]{1,9})*)(?:[ \t]*[.:)][ \t]+|[ \t]+[-–—][ \t]+|[ \t]+)(\S.*)$`),
		regexp.MustCompile(`^(R[0-9]{1,9}(?:\.[0-9]{1,9})*)[.:)]([^\s0-9].*)$`),
		regexp.MustCompile(`^([A-Z][A-Z0-9]*-[0-9]+)(?:[ \t]*[.:)][ \t]+|[ \t]+[-–—][ \t]+)(\S.*)$`),
	}
	// markedLabel is a label in brackets, a link or emphasis, which sets it
	// apart by itself, and wholeEmphasis a heading that is emphasised whole.
	markedLabel = regexp.MustCompile("^(?:\\*\\*|__|[*_`])?(\\[?)(R[0-9]{1,9}(?:\\.[0-9]{1,9})*|[A-Z][A-Z0-9]*-[0-9]+)" +
		"(?:\\](\\([^)]*\\))?)?[.:)]?(?:\\*\\*|__|[*_`])?(?:[ \t]*[.:)]|[ \t]+[-–—])?[ \t]+(\\S.*)$")
	wholeEmphasis = regexp.MustCompile(`^(?:\*\*([^*]+)\*\*|__([^_]+)__|\*([^*]+)\*|_([^_]+)_)$`)
	outOfScope    = regexp.MustCompile(`(?i)^(?:[0-9]+(?:\.[0-9]+)*[.)]?[ \t]+)?(?:out[- ]of[- ]scope|non[- ]?goals|not in scope)[ \t]*:?$`)
	// settings is how the first line of the block of settings reads that a
	// document can begin with, between two lines of hyphens.
	settings = regexp.MustCompile(`^[A-Za-z_][\w-]*[ \t]*:`)
	// What underlines a heading, and the lines that are no words of one: a
	// list's, a quotation's, a table's and a code block's.
	underPattern = regexp.MustCompile(`^ {0,3}(=+|-+)[ \t]*$`)
	rulePattern  = regexp.MustCompile(`^ {0,3}(?:(?:-[ \t]*){3,}|(?:\*[ \t]*){3,}|(?:_[ \t]*){3,})$`)
	noWords      = regexp.MustCompile(`^(?: {4}|\t| {0,3}(?:[>|]|[-+*][ \t]|[0-9]{1,9}[.)][ \t]|:?-+:?[ \t]*\|))`)
)

// A section is one heading of a document and the lines under it, up to the
// next heading.
type section struct {
	line, level  int
	words, label string
	raw          string
	body         []string
}

// newSection is a heading, its label apart from its words.
func newSection(line, level int, words, raw string) *section {
	s := &section{line: line, level: level, words: words, raw: raw}
	if m := wholeEmphasis.FindStringSubmatch(words); m != nil {
		s.words = Line(cmp.Or(m[1], m[2], m[3], m[4]))
	}
	for _, p := range labelPatterns {
		if m := p.FindStringSubmatch(s.words); m != nil {
			s.label, s.words = m[1], m[2]
			return s
		}
	}
	if m := markedLabel.FindStringSubmatch(s.words); m != nil && m[0] != m[2]+" "+m[4] {
		s.label, s.words = m[2], m[4]
		if m[3] != "" {
			// Where the label led to stays in the text.
			s.body = append(s.body, "["+m[2]+"]"+m[3], "")
		}
	}
	return s
}

func sections(text string) (before []string, all []*section) {
	head := func(line, level int, words, raw string) { all = append(all, newSection(line, level, words, raw)) }
	lines := strings.Split(strings.ReplaceAll(strings.TrimPrefix(text, "\ufeff"), "\r\n", "\n"), "\n")
	fence := ""
	// words is how many of the last lines are a paragraph's, which an
	// underline makes a heading, and matter the end of the block of settings
	// that a document can begin with.
	words, matter := 0, 0
	// other says that the lines up to the next empty one go on with a list, a
	// quotation or a table: a line of hyphens after them is a rule.
	other := false
	// comment is the line that ends the comment one is in: what is commented
	// out is text and no heading.
	comment := -1
	if strings.TrimRight(lines[0], " \t") == "---" && len(lines) > 1 && settings.MatchString(lines[1]) {
		matter = 1 + slices.IndexFunc(lines[1:], func(l string) bool { return strings.TrimRight(l, " \t") == "---" })
	}
	for i, line := range lines {
		had := words
		words = 0
		if strings.TrimSpace(line) == "" {
			other = false
		}
		if i <= matter && matter > 0 {
			before = append(before, line)
			continue
		}
		if at := strings.LastIndex(line, "<!--"); fence == "" && i > comment && at >= 0 && !strings.Contains(line[at:], "-->") {
			comment = i + 1 + slices.IndexFunc(lines[i+1:], func(l string) bool { return strings.Contains(l, "-->") })
		}
		if i <= comment {
			other = true
		} else if m := fencePattern.FindStringSubmatch(line); m != nil && (fence != "" || m[1][0] == '~' || !strings.Contains(m[2], "`")) {
			switch {
			case fence == "":
				fence = m[1]
			case m[1][0] == fence[0] && len(m[1]) >= len(fence) && strings.TrimSpace(m[2]) == "":
				fence = ""
			}
		} else if m := headingPattern.FindStringSubmatch(line); fence == "" && m != nil && Line(m[2]) != "" {
			head(i+1, len(m[1]), Line(m[2]), line)
			continue
		} else if m := underPattern.FindStringSubmatch(line); fence == "" && m != nil && had > 0 {
			level := 1
			if m[1][0] == '-' {
				level = 2
			}
			if len(all) == 0 {
				before = before[:len(before)-had]
			} else {
				last := all[len(all)-1]
				last.body = last.body[:len(last.body)-had]
			}
			head(i+1-had, level, Line(strings.Join(lines[i-had:i], " ")), strings.Join(lines[i-had:i+1], "\n"))
			continue
		} else if fence == "" && rulePattern.MatchString(line) {
			other = false
		} else if fence == "" && strings.TrimSpace(line) != "" {
			if other = other || noWords.MatchString(line); !other {
				words = had + 1
			}
		}
		if len(all) == 0 {
			before = append(before, line)
		} else {
			last := all[len(all)-1]
			last.body = append(last.body, line)
		}
	}
	return before, all
}

// ReadDocument reads the text. A heading is a requirement with what is under
// it. One with a label keeps deeper headings as its text. One without a
// label that has headings under it is no requirement: it stands over them,
// and its own text goes to the opening text.
func ReadDocument(text string) Document {
	before, all := sections(text)
	d := Document{}
	opening := []string{strings.Join(before, "\n")}
	var over []*section
	for i := 0; i < len(all); i++ {
		s := all[i]
		for len(over) > 0 && over[len(over)-1].level >= s.level {
			over = over[:len(over)-1]
		}
		// under takes the deeper sections that belong to this one's text.
		under := func(stop func(*section) bool) string {
			lines := slices.Clone(s.body)
			for i+1 < len(all) && all[i+1].level > s.level && !stop(all[i+1]) {
				i++
				lines = append(append(lines, all[i].raw), all[i].body...)
			}
			return Block(strings.Join(lines, "\n"))
		}
		if s.label == "" && outOfScope.MatchString(s.words) {
			// One of a part says which.
			own := under(func(*section) bool { return false })
			if len(over) > 0 && !isTitle(all, slices.Index(all, over[len(over)-1])) && own != "" {
				own = over[len(over)-1].words + ":\n\n" + own
			}
			d.OutOfScope = Block(d.OutOfScope + "\n\n" + own)
			continue
		}
		if s.label == "" && isPart(all, i) {
			if own := Block(strings.Join(s.body, "\n")); own != "" {
				if !isTitle(all, i) {
					own = s.raw + "\n\n" + own
				}
				opening = append(opening, own)
			}
			over = append(over, s)
			continue
		}
		r := DocumentRequirement{Line: s.line, Label: s.label, Title: s.words}
		var parts []string
		for _, o := range over {
			if !isTitle(all, slices.Index(all, o)) {
				parts = append(parts, o.words)
			}
		}
		r.Heading = strings.Join(parts, " / ")
		r.Text = under(func(below *section) bool { return below.label != "" })
		d.Requirements = append(d.Requirements, r)
	}
	d.Text = Block(strings.Join(opening, "\n\n"))
	return d
}

// isTitle says whether the section is the document's title: its first
// heading, with every other below it.
func isTitle(all []*section, i int) bool {
	return i == 0 && !slices.ContainsFunc(all[1:], func(s *section) bool { return s.level <= all[0].level })
}

// isPart says whether the heading stands over others that are requirements
// or parts: one that has nothing under it but what is out of its scope is a
// requirement itself.
func isPart(all []*section, i int) bool {
	scope := 0
	for _, s := range all[i+1:] {
		if s.level <= all[i].level {
			return false
		}
		if scope > 0 && s.level > scope {
			continue
		}
		if s.label != "" || !outOfScope.MatchString(s.words) {
			return true
		}
		scope = s.level
	}
	return false
}

// importedID is the id of the requirement with those words that an import
// makes in the project.
func importedID(project, title string) string {
	sum := sha256.Sum256([]byte("brigade requirement\x00" + project + "\x00" + title))
	return hex.EncodeToString(sum[:8])
}

// An Import is what a document adds to a project: Text and OutOfScope where
// the project has none yet, and the requirements it has not, in the
// document's order. Here counts those that it has, and Differ those of them
// that have another text there, which stays.
type Import struct {
	Text       string              `json:"text,omitzero"`
	OutOfScope string              `json:"out_of_scope,omitzero"`
	Add        []ImportRequirement `json:"add"`
	Here       int                 `json:"here"`
	Differ     int                 `json:"differ,omitzero"`
	// Kept says that the document has an opening text, or what is out of
	// scope, and the project another, which stays.
	KeptText       bool `json:"kept_text,omitzero"`
	KeptOutOfScope bool `json:"kept_out_of_scope,omitzero"`
}

// An ImportRequirement is one requirement an import makes.
type ImportRequirement struct {
	ID string `json:"id"`
	// Line is its heading's in the document.
	Line    int    `json:"line"`
	Label   string `json:"label"`
	Title   string `json:"title"`
	Text    string `json:"text,omitzero"`
	Heading string `json:"heading,omitzero"`
	Place   string `json:"place"`
}

// PlanImport says what the document adds to the project, and writes nothing;
// with a fault, it is not to be imported.
func (b *Board) PlanImport(p *Project, d Document) (Import, []DocumentFault) {
	plan := Import{Add: []ImportRequirement{}}
	faults := documentFaults(d)
	take := func(has Text, text string) (add string, kept bool) {
		switch {
		case text == "" || has.Text == text:
			return "", false
		case has.Text != "":
			return "", true
		}
		return text, false
	}
	plan.Text, plan.KeptText = take(p.Text, d.Text)
	plan.OutOfScope, plan.KeptOutOfScope = take(p.OutOfScope, d.OutOfScope)

	labels := b.labels(p.ID)
	for _, r := range d.Requirements {
		labels.take(r.Label)
	}
	// The points go on after the one before it in the document, so that what
	// a second run adds stands where the document has it.
	standing := []string{}
	for _, r := range b.Requirements(p.ID) {
		standing = append(standing, r.standing())
	}
	// Whoever typed a demand by hand gave it another id.
	worded := map[string]*Requirement{}
	for _, r := range b.Requirements(p.ID) {
		worded[r.Title.Text] = r
	}
	here := func(r DocumentRequirement) *Requirement {
		return cmp.Or(worded[r.Title], b.Requirement(importedID(p.ID, r.Title)))
	}
	// What is new to the project goes after its last, and what is before one
	// that the project has goes before that one.
	after := ""
	if len(standing) > 0 {
		after = standing[len(standing)-1]
	}
	if i := slices.IndexFunc(d.Requirements, func(r DocumentRequirement) bool { had := here(r); return had != nil && had.Project == p.ID }); i >= 0 {
		after = ""
		if at := slices.Index(standing, here(d.Requirements[i]).standing()); at > 0 {
			after = standing[at-1]
		}
	}
	for _, r := range d.Requirements {
		id := importedID(p.ID, r.Title)
		if had := here(r); had != nil {
			plan.Here++
			if had.Text.Text != r.Text {
				plan.Differ++
			}
			if had.Project == p.ID {
				after = had.standing()
			}
			continue
		}
		if had := b.Labelled(p.ID, r.Label); r.Label != "" && had != nil {
			faults = append(faults, DocumentFault{Line: r.Line, Says: fmt.Sprintf("%s is another requirement of the project: %q", r.Label, had.Title.Text)})
			continue
		}
		add := ImportRequirement{ID: id, Line: r.Line, Label: r.Label, Title: r.Title, Text: r.Text, Heading: r.Heading}
		if add.Label == "" {
			add.Label = labels.next()
		}
		at, _ := slices.BinarySearch(standing, after+"\x00")
		hi := ""
		if at < len(standing) {
			hi = standing[at]
		}
		if add.Place = pointBetween(after, hi); add.Place == "" {
			faults = append(faults, DocumentFault{Line: r.Line, Says: "there is no room for it between its neighbours in the project"})
			continue
		}
		after = add.Place + id
		standing = slices.Insert(standing, at, after)
		plan.Add = append(plan.Add, add)
	}
	if len(b.requirements)+len(plan.Add) > MaxRequirements {
		faults = append(faults, DocumentFault{Says: fmt.Sprintf("the board has room for %d requirements in all", MaxRequirements)})
	}
	slices.SortStableFunc(faults, func(x, y DocumentFault) int { return cmp.Compare(x.Line, y.Line) })
	return plan, faults
}

// documentFaults is what is wrong with a document whatever the project has.
func documentFaults(d Document) []DocumentFault {
	var faults []DocumentFault
	long := func(line int, what, text string, most int) {
		if n := utf8.RuneCountInString(text); n > most {
			faults = append(faults, DocumentFault{Line: line, Says: fmt.Sprintf("%s has %d characters, at most %d", what, n, most)})
		}
	}
	long(0, "the opening text", d.Text, MaxProjectTextChars)
	long(0, "what is out of scope", d.OutOfScope, MaxOutOfScopeChars)
	if len(d.Requirements) == 0 {
		faults = append(faults, DocumentFault{Says: "no heading of the document is a requirement; the opening text alone is written with project edit"})
	}
	titles, labels := map[string]int{}, map[string]int{}
	twice := func(seen map[string]int, line int, key, what string) {
		if was, ok := seen[key]; ok && key != "" {
			faults = append(faults, DocumentFault{Line: line, Says: fmt.Sprintf("%s is that of line %d too", what, was)})
			return
		}
		seen[key] = line
	}
	for _, r := range d.Requirements {
		long(r.Line, "the demand", r.Title, MaxTitleChars)
		long(r.Line, "the text under it", r.Text, MaxRequirementTextChars)
		long(r.Line, "the headings over it", r.Heading, MaxHeadingChars)
		long(r.Line, "the label", r.Label, MaxLabelChars)
		twice(titles, r.Line, r.Title, "the demand")
		twice(labels, r.Line, strings.ToLower(r.Label), "the label "+r.Label)
	}
	return faults
}

// Import writes what the plan adds: first the requirements, in order, and
// the project's texts last, so that a run that stops leaves what the same
// document again goes on from. It gives back how many it wrote.
func (s Store) Import(p *Project, plan Import, who Author) (int, error) {
	for i, r := range plan.Add {
		// Another machine may import the same demand at this moment into the
		// same directory: over nothing, neither's texts take the other's place.
		set := RequirementFields{Project: &p.ID, Label: &r.Label, Title: &r.Title, Place: &r.Place, Over: &RequirementOver{Title: &[]string{}}}
		if r.Text != "" {
			set.Text, set.Over.Text = &r.Text, &[]string{}
		}
		if r.Heading != "" {
			set.Heading = &r.Heading
		}
		if err := s.next(RequirementsDir, &Record{ID: r.ID}, &Change{Requirement: &set}, who); err != nil {
			return i, err
		}
	}
	set := ProjectFields{}
	if plan.Text != "" {
		set.Text = &plan.Text
	}
	if plan.OutOfScope != "" {
		set.OutOfScope = &plan.OutOfScope
	}
	if set == (ProjectFields{}) {
		return len(plan.Add), nil
	}
	return len(plan.Add), s.ChangeProject(p, &set, "", who)
}
