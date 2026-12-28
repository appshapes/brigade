// decisions.go is a decision with a form of its own (work item 610, ADR 0071):
// the question as it was put, what each option became, the answer in the words
// it was given in, whose word it is, and what is waited on next.
//
// It is a change of what it stands on, an item, a requirement or a project, and
// is read among the comments there. Nothing in a file is ever changed, so what
// settles, replaces, withdraws or takes back a decision is a change of its own
// that names it by its version. All that a decision reads as is worked out
// here from those names, and written nowhere.
//
// One rule does most of it: what somebody wrote takes the place of what they
// say they had before them, and of nothing else. What was taken back is left
// out before anything is worked out, so that the board reads as if nobody had
// written it.

package workitem

import (
	"cmp"
	"errors"
	"regexp"
	"slices"
	"strings"

	"github.com/appshapes/brigade/internal/protocol"
)

// The caps of a decision, in code points where they are a text's.
const (
	MaxDecisionChars    = 4096
	MaxDecisionOptions  = 8
	MaxOptionChars      = 1024
	MaxDecisionLinks    = 8
	MaxDecisionLink     = 512
	maxDecisionsNamed   = 200
	maxDecisionAskChars = 80

	decisionFits = 12*(2*MaxDecisionChars+2*MaxDecisionOptions*MaxOptionChars+MaxDecisionLinks*MaxDecisionLink+MaxWaits*(MaxWaitChars+protocol.MaxHumanLabelChars)) + 80*maxDecisionsNamed + 16<<10

	_ = uint(MaxChangeBytes - decisionFits)
)

// The kinds of a decision's changes.
const (
	// DecisionQuestion is a question that waits for its answer, DecisionAnswer
	// that answer, and DecisionMade a decision with its question, which was never
	// asked on the board.
	DecisionQuestion = "question"
	DecisionAnswer   = "answer"
	DecisionMade     = "decision"
	// DecisionWithdrawn takes a question away, DecisionEnded ends one that
	// nobody answered, and DecisionTakenBack takes back any of these but a
	// question.
	DecisionWithdrawn = "withdrawn"
	DecisionEnded     = "ended"
	DecisionTakenBack = "taken_back"
)

// How a question ended that nobody answered.
const (
	EndedDefault   = "default"
	EndedNotNeeded = "not_needed"
)

// What a decision reads as: a question the first five, anything else the
// others. ReadsApart is also what each of the answers reads as that were given
// apart and are not alike.
const (
	ReadsOpen      = "open"
	ReadsAnswered  = "answered"
	ReadsApart     = "apart"
	ReadsWithdrawn = "withdrawn"
	ReadsEnded     = "ended"
	ReadsStands    = "stands"
	ReadsSettled   = "settled"
	ReadsTakenBack = "taken_back"
)

// ErrNoDecision is a decision that says nothing, or stands on nothing that the
// board has.
var ErrNoDecision = errors.New("workitem: no decision to write there")

// A DecisionRef names a decision: where it stands, as items/<id>,
// requirements/<id> or projects/<id>, and its version.
type DecisionRef struct {
	In      string `json:"in"`
	Version string `json:"version"`
}

// A DecisionOption is one thing that could be decided, and what became of it.
type DecisionOption struct {
	Text        string `json:"text"`
	Recommended bool   `json:"recommended,omitzero"`
	Chosen      bool   `json:"chosen,omitzero"`
	Why         string `json:"why,omitzero"`
}

// DecisionFields is a decision as a change carries it. Which members it has
// says which kind it is (kind).
type DecisionFields struct {
	Question string           `json:"question,omitzero"`
	Options  []DecisionOption `json:"options,omitempty"`
	// Of is who is asked, By the day an answer is needed by, and Ask the id
	// that `brigade decision` gave.
	Of   string `json:"of,omitzero"`
	OfID string `json:"of_id,omitzero"`
	By   string `json:"by,omitzero"`
	Ask  string `json:"ask,omitzero"`
	// Answers is the version of the question, and then of each answer that the
	// writer had.
	Answers []string `json:"answers,omitempty"`
	Answer  string   `json:"answer,omitzero"`
	// GivenBy is the person who said it; BySession that a session decided it,
	// and no person said it.
	GivenBy   string `json:"given_by,omitzero"`
	GivenByID string `json:"given_by_id,omitzero"`
	// GivenByWaitingID is a change's waiting_id for them: they are its writer.
	GivenByWaitingID string `json:"given_by_waiting_id,omitzero"`
	BySession        bool   `json:"by_session,omitzero"`
	Given            string `json:"given,omitzero"`
	// Links is where it can be read: addresses, or paths in a repository.
	Links []string `json:"links,omitempty"`
	// Next is what is waited on once it is decided: empty for nothing, and nil
	// when nobody said.
	Next      *[]Wait       `json:"next,omitzero"`
	Replaces  []DecisionRef `json:"replaces,omitempty"`
	Withdrawn string        `json:"withdrawn,omitzero"`
	Ended     string        `json:"ended,omitzero"`
	How       string        `json:"how,omitzero"`
	Why       string        `json:"why,omitzero"`
	TakenBack string        `json:"taken_back,omitzero"`
}

// A Decision is one of them as it is read, among the comments of what it
// stands on.
type Decision struct {
	Version  string           `json:"version"`
	Kind     string           `json:"kind"`
	Question string           `json:"question,omitzero"`
	Options  []DecisionOption `json:"options,omitempty"`
	Of       string           `json:"of,omitzero"`
	OfID     string           `json:"of_id,omitzero"`
	By       string           `json:"by,omitzero"`
	Ask      string           `json:"ask,omitzero"`
	// To is the version that an answer, a withdrawal, an end or a taking back
	// is of.
	To        string        `json:"to,omitzero"`
	Answer    string        `json:"answer,omitzero"`
	GivenBy   string        `json:"given_by,omitzero"`
	GivenByID string        `json:"given_by_id,omitzero"`
	BySession bool          `json:"by_session,omitzero"`
	Given     string        `json:"given,omitzero"`
	Links     []string      `json:"links,omitempty"`
	Next      *[]Wait       `json:"next,omitzero"`
	Replaces  []DecisionRef `json:"replaces,omitempty"`
	How       string        `json:"how,omitzero"`
	Why       string        `json:"why,omitzero"`
	// Reads is what it reads as; empty for a taking back of nothing that is here.
	Reads string `json:"reads,omitzero"`
	// Settled is what settles a question now: one, or several that were given
	// apart. ReplacedBy is what took the place of a decision.
	Settled    []DecisionRef `json:"settled,omitempty"`
	ReplacedBy []DecisionRef `json:"replaced_by,omitempty"`
	// Apart is what this one was decided apart from, and is not alike.
	Apart []DecisionRef `json:"apart,omitempty"`

	// in is where it stands, knew the answers its writer had, and said who
	// wrote it.
	in   string
	knew []string
	said Said
}

// Ref names the decision.
func (d *Decision) Ref() DecisionRef { return DecisionRef{In: d.in, Version: d.Version} }

// Said is who wrote it down, and when.
func (d *Decision) Said() Said { return d.said }

// Chosen is the options that were chosen.
func (d *Decision) Chosen() []DecisionOption {
	return slices.DeleteFunc(slices.Clone(d.Options), func(o DecisionOption) bool { return !o.Chosen })
}

var decisionAskPattern = regexp.MustCompile(`^[A-Za-z0-9_-]+$`)

// ValidDecisionAsk reports whether s can be the id of an ask.
func ValidDecisionAsk(s string) bool {
	return len(s) <= maxDecisionAskChars && decisionAskPattern.MatchString(s)
}

// decisionPlace is the directory and the id that a ref's In names.
func decisionPlace(in string) (dir, id string, ok bool) {
	dir, id, ok = strings.Cut(in, "/")
	return dir, id, ok && ValidID(id) && (dir == ItemsDir || dir == RequirementsDir || dir == ProjectsDir)
}

// Valid reports whether the ref can name a decision.
func (r DecisionRef) Valid() bool {
	_, _, ok := decisionPlace(r.In)
	return ok && ValidVersion(r.Version)
}

// cited is the ref when it can name a decision.
func cited(r *DecisionRef) *DecisionRef {
	if r == nil || !r.Valid() {
		return nil
	}
	return r
}

// kind is which change of a decision this is, by the first of these that it
// says; empty for one that says none.
func (d *DecisionFields) kind() string {
	answered := d.Answer != "" || slices.ContainsFunc(d.Options, func(o DecisionOption) bool { return o.Chosen })
	switch {
	case d.TakenBack != "":
		return DecisionTakenBack
	case d.Withdrawn != "":
		return DecisionWithdrawn
	case d.Ended != "" && d.How != "":
		return DecisionEnded
	case len(d.Answers) > 0 && answered:
		return DecisionAnswer
	case d.Question != "" && answered:
		return DecisionMade
	case d.Question != "":
		return DecisionQuestion
	}
	return ""
}

// clean caps and sanitises what a file says of a decision and gives back what
// its kind has, and nothing else of it; nil for one of no kind.
func (d *DecisionFields) clean() *DecisionFields {
	if d == nil {
		return nil
	}
	line := func(s string, chars int) string { return protocol.TruncateRunes(Line(s), chars) }
	block := func(s string) string { return protocol.TruncateRunes(Block(s), MaxDecisionChars) }
	version := func(s string) string {
		if ValidVersion(s) {
			return s
		}
		return ""
	}
	day := func(s string) string {
		if ValidDay(s) {
			return s
		}
		return ""
	}
	all := DecisionFields{
		Question: block(d.Question), Answer: block(d.Answer), Why: protocol.TruncateRunes(Block(d.Why), MaxOptionChars),
		TakenBack: version(d.TakenBack), Withdrawn: version(d.Withdrawn), Ended: version(d.Ended),
	}
	if d.How == EndedDefault || d.How == EndedNotNeeded {
		all.How = d.How
	}
	for _, o := range d.Options {
		o.Text, o.Why = protocol.TruncateRunes(Block(o.Text), MaxOptionChars), protocol.TruncateRunes(Block(o.Why), MaxOptionChars)
		if o.Text != "" && len(all.Options) < MaxDecisionOptions {
			all.Options = append(all.Options, o)
		}
	}
	for _, v := range d.Answers {
		if ValidVersion(v) && !slices.Contains(all.Answers, v) && len(all.Answers) < maxDecisionsNamed {
			all.Answers = append(all.Answers, v)
		}
	}
	out := &DecisionFields{}
	kind := all.kind()
	switch kind {
	case DecisionTakenBack:
		out.TakenBack = all.TakenBack
		return out
	case DecisionWithdrawn:
		out.Withdrawn, out.Why = all.Withdrawn, all.Why
		return out
	case DecisionEnded:
		out.Ended, out.How, out.Answer = all.Ended, all.How, all.Answer
		return out
	case "":
		return nil
	}
	out.Options = all.Options
	if kind != DecisionAnswer {
		out.Question = all.Question
	}
	if kind == DecisionQuestion {
		out.Of, out.OfID, out.By = protocol.SanitizeLabel(Line(d.Of)), personID(d.OfID), day(d.By)
		if ValidDecisionAsk(d.Ask) {
			out.Ask = d.Ask
		}
		return out
	}
	out.Answer, out.Given = all.Answer, day(d.Given)
	out.GivenBy, out.GivenByID, out.BySession = protocol.SanitizeLabel(Line(d.GivenBy)), personID(d.GivenByID), d.BySession
	out.GivenByWaitingID = personID(d.GivenByWaitingID)
	if (out.GivenBy == "") != out.BySession {
		// Nobody's word is made of a doubt.
		out.GivenBy, out.GivenByID, out.GivenByWaitingID, out.BySession = "", "", "", true
	}
	for _, l := range d.Links {
		if l = line(l, MaxDecisionLink); l != "" && !slices.Contains(out.Links, l) && len(out.Links) < MaxDecisionLinks {
			out.Links = append(out.Links, l)
		}
	}
	if d.Next != nil {
		next := cleanWaits(*d.Next)
		out.Next = &next
	}
	if kind == DecisionAnswer {
		out.Answers = all.Answers
		return out
	}
	for _, r := range d.Replaces {
		if r.Valid() && !slices.Contains(out.Replaces, r) && len(out.Replaces) < maxDecisionsNamed {
			out.Replaces = append(out.Replaces, r)
		}
	}
	return out
}

// decision is the decision that a change carries, as it is read, and the words
// of the history; nil when it carries none.
func (b *Board) decision(c *Change, in string) (*Decision, string) {
	f := c.Decision
	if f == nil {
		return nil, ""
	}
	d := &Decision{
		Version: c.version(), Kind: f.kind(), Question: f.Question, Options: f.Options, Of: f.Of, OfID: f.OfID, By: f.By, Ask: f.Ask,
		Answer: f.Answer, GivenBy: f.GivenBy, GivenByID: f.GivenByID, BySession: f.BySession, Given: f.Given, Links: f.Links,
		Replaces: f.Replaces, How: f.How, Why: f.Why, in: in, said: b.said(c),
	}
	if b.people != nil {
		if d.Of != "" {
			d.Of, d.OfID, _ = b.people.who(d.Of, d.OfID, c.At)
		}
		if d.GivenBy != "" {
			d.GivenBy, d.GivenByID = b.people.writer(d.GivenBy, f.GivenByID, f.GivenByWaitingID, c.At)
		}
	}
	if f.Next != nil {
		next := slices.Clone(*f.Next)
		b.nameEach(next, c.At)
		d.Next = &next
	}
	switch d.Kind {
	case DecisionQuestion:
		return d, "asked for a decision"
	case DecisionAnswer:
		d.To, d.knew = f.Answers[0], f.Answers[1:]
		return d, "answered a question"
	case DecisionWithdrawn:
		d.To = f.Withdrawn
		return d, "withdrew a question"
	case DecisionEnded:
		d.To = f.Ended
		if d.How == EndedDefault {
			return d, "ended a question that nobody answered"
		}
		return d, "ended a question that is needed no longer"
	case DecisionTakenBack:
		d.To = f.TakenBack
		return d, "took back a decision"
	}
	return d, "wrote down a decision"
}

// Decisions is the decisions among some comments, in their order.
func Decisions(comments []Comment) []*Decision {
	var out []*Decision
	for _, c := range comments {
		if c.Decision != nil {
			out = append(out, c.Decision)
		}
	}
	return out
}

// Decision is the decision that the ref names, or nil.
func (b *Board) Decision(ref DecisionRef) *Decision {
	for _, d := range Decisions(b.commentsAt(ref.In)) {
		if d.Version == ref.Version {
			return d
		}
	}
	return nil
}

// commentsAt is the comments of what a ref's In names.
func (b *Board) commentsAt(in string) []Comment {
	dir, id, _ := decisionPlace(in)
	switch dir {
	case ItemsDir:
		if it := b.ByID(id); it != nil {
			return it.Comments
		}
	case RequirementsDir:
		if r := b.Requirement(id); r != nil {
			return r.Comments
		}
	case ProjectsDir:
		if p := b.Project(id); p != nil {
			return p.Comments
		}
	}
	return nil
}

// decide works out what every decision of the board reads as.
func (b *Board) decide() {
	var all []*Decision
	for _, p := range b.projects {
		all = append(all, Decisions(p.Comments)...)
	}
	for _, r := range b.requirements {
		all = append(all, Decisions(r.Comments)...)
	}
	for _, it := range b.Items {
		all = append(all, Decisions(it.Comments)...)
	}
	readDecisions(all)
}

// readDecisions sets what each of these reads as, when the board has no others.
func readDecisions(all []*Decision) {
	if len(all) == 0 {
		return
	}
	slices.SortFunc(all, func(x, y *Decision) int {
		return cmp.Or(x.said.At.Compare(y.said.At), strings.Compare(x.Version, y.Version), strings.Compare(x.in, y.in))
	})
	at := make(map[DecisionRef]*Decision, len(all))
	for _, d := range all {
		at[d.Ref()] = d
		d.Reads, d.Settled, d.ReplacedBy, d.Apart = "", nil, nil, nil
	}
	for _, d := range all {
		if d.Kind != DecisionTakenBack {
			continue
		}
		if of := at[DecisionRef{In: d.in, Version: d.To}]; of != nil && of.Kind != DecisionQuestion && of.Kind != DecisionTakenBack {
			of.Reads, d.Reads = ReadsTakenBack, ReadsStands
		}
	}
	// counts is what was neither taken back nor takes back; over what each of
	// these takes the place of, and by what takes the place of each.
	counts := slices.DeleteFunc(slices.Clone(all), func(d *Decision) bool { return d.Kind == DecisionTakenBack || d.Reads == ReadsTakenBack })
	over, by := map[*Decision][]*Decision{}, map[*Decision][]*Decision{}
	names := func(d *Decision, ref DecisionRef) {
		if of := at[ref]; of != nil && of != d && of.Kind != DecisionTakenBack && of.Reads != ReadsTakenBack && !slices.Contains(over[d], of) {
			over[d], by[of] = append(over[d], of), append(by[of], d)
		}
	}
	for _, d := range counts {
		if d.To != "" {
			if of := at[DecisionRef{In: d.in, Version: d.To}]; of != nil && of.Kind == DecisionQuestion {
				names(d, of.Ref())
			}
		}
		for _, v := range d.knew {
			names(d, DecisionRef{In: d.in, Version: v})
		}
		for _, ref := range d.Replaces {
			names(d, ref)
		}
	}
	// reaches is what one takes the place of, directly or through others.
	reaches := func(from *Decision, along map[*Decision][]*Decision) map[*Decision]bool {
		seen, next := map[*Decision]bool{}, slices.Clone(along[from])
		for len(next) > 0 {
			d := next[0]
			next = next[1:]
			if !seen[d] {
				seen[d] = true
				next = append(next, along[d]...)
			}
		}
		return seen
	}
	// gone is what takes the place of one, but for what stands in a circle with
	// it: that is shown, and not followed.
	gone := func(d *Decision) []*Decision {
		if len(by[d]) == 0 {
			return nil
		}
		under := reaches(d, over)
		return slices.DeleteFunc(slices.Clone(by[d]), func(o *Decision) bool { return under[o] })
	}
	for _, d := range counts {
		if d.Kind == DecisionQuestion {
			continue
		}
		d.Reads = ReadsStands
		for _, o := range gone(d) {
			if o.Kind == DecisionMade {
				d.ReplacedBy = append(d.ReplacedBy, o.Ref())
			} else {
				d.Reads = ReadsSettled
			}
		}
		if len(d.ReplacedBy) > 0 {
			d.Reads = ReadsReplaced
		}
	}
	for _, q := range counts {
		if len(by[q]) == 0 && q.Kind != DecisionQuestion {
			continue
		}
		settles, under := reaches(q, by), reaches(q, over)
		// Those that stand, the earliest first, and none in a circle with it.
		stand := slices.DeleteFunc(slices.Clone(counts), func(d *Decision) bool {
			return !settles[d] || under[d] || d.Kind == DecisionQuestion || d.Reads == ReadsSettled || d.Reads == ReadsReplaced
		})
		reads := readQuestion(stand)
		if q.Kind == DecisionQuestion {
			q.Reads = reads
			for _, d := range stand {
				q.Settled = append(q.Settled, d.Ref())
			}
		}
		// Two that took the place of one decision apart are no more than two
		// answers to one question.
		if reads != ReadsApart {
			continue
		}
		for _, d := range stand {
			d.Reads = ReadsApart
			for _, o := range stand {
				if o != d && !slices.Contains(d.Apart, o.Ref()) {
					d.Apart = append(d.Apart, o.Ref())
				}
			}
		}
	}
}

// readQuestion is what a question reads as that those settle now.
func readQuestion(by []*Decision) string {
	answers := slices.DeleteFunc(slices.Clone(by), func(d *Decision) bool { return d.Kind == DecisionWithdrawn || d.Kind == DecisionEnded })
	switch {
	case len(by) == 0:
		return ReadsOpen
	case len(answers) == 0 && by[len(by)-1].Kind == DecisionWithdrawn:
		return ReadsWithdrawn
	case len(answers) == 0:
		return ReadsEnded
	case len(answers) < len(by) || slices.ContainsFunc(answers[1:], func(d *Decision) bool { return !d.alike(answers[0]) }):
		return ReadsApart
	}
	return ReadsAnswered
}

// alike reports whether two answers that did not know each other are one: they
// chose the same, or where neither chose, one and the same gave them.
func (d *Decision) alike(o *Decision) bool {
	mine, theirs := d.Chosen(), o.Chosen()
	if len(mine)+len(theirs) == 0 {
		return d.hasGiverOf(o)
	}
	in := func(some, of []DecisionOption) bool {
		return !slices.ContainsFunc(some, func(c DecisionOption) bool {
			return !slices.ContainsFunc(of, func(had DecisionOption) bool { return strings.EqualFold(Line(had.Text), Line(c.Text)) })
		})
	}
	return in(mine, theirs) && in(theirs, mine)
}

// hasGiverOf reports whether both are the word of one: of a person, or of a
// session's of one writer.
func (d *Decision) hasGiverOf(o *Decision) bool {
	giver := func(d *Decision) (id, name string) {
		if d.BySession {
			return d.said.ByID, d.said.By
		}
		return d.GivenByID, d.GivenBy
	}
	mine, myName := giver(d)
	theirs, theirName := giver(o)
	return d.BySession == o.BySession && mine == theirs && (mine != "" || strings.EqualFold(myName, theirName))
}

// Asked reports whether the member is whom the question asks.
func (b *Board) Asked(q *Decision, m Member) bool {
	return q.Of != "" && b.AssignedTo(&Item{Assignee: q.Of, AssigneeID: q.OfID}, m)
}

// nextWaits is what the decisions on the item left waiting that stand, but
// those whose next somebody settled who said anew what the item waits on.
func (it *Item) nextWaits() []Wait {
	var out []Wait
	for _, d := range Decisions(it.Comments) {
		if d.Next == nil || d.Reads != ReadsStands || slices.Contains(it.settledNext, d.Version) {
			continue
		}
		for _, w := range *d.Next {
			w.Decision = d.Version
			out = append(out, w)
		}
	}
	return out
}

// WaitsSaid is all that the item waits on by anybody's word, over or not: its
// own list, and what the decisions on it left waiting.
func (it *Item) WaitsSaid() []Wait {
	out := slices.Clone(it.WaitsOn)
	for _, w := range it.nextWaits() {
		if !slices.ContainsFunc(out, w.Same) {
			out = append(out, w)
		}
	}
	return out
}

// NextSettled is the versions of the decisions whose next a new list of what
// the item waits on takes the place of.
func (it *Item) NextSettled() []string {
	var out []string
	for _, w := range it.nextWaits() {
		if !slices.Contains(out, w.Decision) {
			out = append(out, w.Decision)
		}
	}
	return out
}

// Waiting is the item as it would be if it was said anew to wait on these.
func (it *Item) Waiting(waits []Wait) *Item {
	out := *it
	out.WaitsOn, out.settledNext = waits, slices.Concat(it.settledNext, it.NextSettled())
	return &out
}

// questionWaits is whom the open questions on the item ask.
func (it *Item) questionWaits() []Wait {
	var out []Wait
	for _, d := range Decisions(it.Comments) {
		if (d.Reads == ReadsOpen || d.Reads == ReadsApart) && d.Kind == DecisionQuestion && d.Of != "" {
			out = append(out, Wait{Member: d.Of, MemberID: d.OfID, Question: d.Version, Apart: d.Reads == ReadsApart})
		}
	}
	return out
}

// Decide writes one change of a decision on what in names, and gives back its
// version.
func (s Store) Decide(b *Board, in string, d DecisionFields, who Author) (string, error) {
	dir, id, ok := decisionPlace(in)
	if !ok || d.kind() == "" {
		return "", ErrNoDecision
	}
	c := &Change{Decision: &d}
	var rec *Record
	switch dir {
	case ItemsDir:
		if it := b.ByID(id); it != nil {
			rec = &Record{ID: it.ID, seq: it.seq, changes: it.changes}
		}
	case RequirementsDir:
		if r := b.Requirement(id); r != nil {
			rec = &r.Record
		}
	case ProjectsDir:
		if p := b.Project(id); p != nil {
			rec = &p.Record
		}
	}
	if rec == nil {
		return "", ErrNoDecision
	}
	if err := s.next(dir, rec, c, who); err != nil {
		return "", err
	}
	return c.version(), nil
}
