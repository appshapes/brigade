package commands

import (
	"bytes"
	"errors"
	"slices"
	"strconv"
	"strings"
	"time"

	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// What people say of a requirement and what puts it in doubt (work item
// 579): the verb mark, the lines that print what it wrote, and the question
// every command ends with that left a requirement in doubt.

// The details.reason values of the refusals.
const (
	ReasonWordingOrDemand = "wording_or_demand"
	ReasonMarkForm        = "mark_form"
	ReasonSinceAhead      = "since_ahead"
	ReasonNoSuchMark      = "no_such_mark"
	ReasonMarkGone        = "mark_gone"
	ReasonMarkTakenBack   = "mark_taken_back"
)

// questionsShown is how many of the requirements an act left with a question
// are printed one by one.
const questionsShown = 8

// markWords is what mark takes, by what a change says.
var markWords = map[string]string{
	"still-so": workitem.MarkSame,
	"holds":    workitem.MarkHolds, "in-part": workitem.MarkInPart, "does-not-hold": workitem.MarkNot, "dropped": workitem.MarkDropped,
}

// markSays is how a requirement reads, in words that follow its name.
var markSays = map[string]string{
	workitem.ReadsHolds: "holds", workitem.ReadsInPart: "holds in part", workitem.ReadsNotYet: "does not hold yet", workitem.ReadsNoLonger: "no longer holds",
	workitem.MarkNot: "does not hold", workitem.ReadsDropped: "was dropped", workitem.ReadsReplaced: "was replaced", workitem.ReadsUnsaid: "has no word yet",
}

// markCounts is how the requirements of a project read. One that was dropped
// or replaced is in none.
type markCounts struct {
	Holds       int `json:"holds"`
	InPart      int `json:"in_part"`
	DoesNotHold int `json:"does_not_hold"`
	Unsaid      int `json:"unsaid"`
	InDoubt     int `json:"in_doubt"`
}

func markCountsOf(board *workitem.Board, project string) markCounts {
	var n markCounts
	for _, r := range board.Requirements(project) {
		reading := board.Reading(r)
		switch reading.Reads {
		case workitem.ReadsHolds:
			n.Holds++
		case workitem.ReadsInPart:
			n.InPart++
		case workitem.ReadsNotYet, workitem.ReadsNoLonger:
			n.DoesNotHold++
		case workitem.ReadsUnsaid:
			n.Unsaid++
		}
		if reading.Doubt != nil {
			n.InDoubt++
		}
	}
	return n
}

func (n markCounts) words() string {
	var out []string
	for _, part := range []struct {
		n    int
		word string
	}{{n.InPart, "in part"}, {n.DoesNotHold, "not"}, {n.Unsaid, "unsaid"}, {n.InDoubt, "in doubt"}} {
		if part.n > 0 {
			out = append(out, itoa(part.n)+" "+part.word)
		}
	}
	return strings.Join(append([]string{itoa(n.Holds)}, out...), ", ")
}

func markRefused(field, reason, why string) *protocol.Error {
	return &protocol.Error{Code: protocol.CodeInvalidInput, Message: why, Details: map[string]string{"field": field, "reason": reason}}
}

// markAsked reads what mark is to say.
func (inv Invocation) markAsked(word string, opts ProjectOptions) (workitem.MarkFields, error) {
	m := workitem.MarkFields{Is: markWords[word]}
	if m.Is == "" {
		return m, usage("requirement mark takes still-so, holds, in-part, does-not-hold or dropped; " + RequirementUsage)
	}
	if m.Is == workitem.MarkSame && (opts.Since != nil || opts.Correct != nil) {
		return m, usage("requirement mark still-so says that the last mark stands as it is, so it takes no --since and no --correct")
	}
	if s := opts.Since; s != nil {
		switch {
		case *s == "before":
			m.Since = &workitem.Since{Before: true}
		case !dayForm.MatchString(*s):
			// Releases, which the board gives.
		case !workitem.ValidDay(*s):
			return m, markRefused("since", ReasonMarkForm, "there is no such day: --since takes a day, as 2026-12-24, the names of releases with commas between them, or before, for what was so before this was kept")
		case *s == inv.Deps.now().Format(time.DateOnly):
			// Today, here: from now on, after everything that was said so far. A
			// file says no time zone.
		case !workitem.HasCome(*s, inv.Deps.now()):
			return m, markRefused("since", ReasonSinceAhead, "that day has not come: a mark says what is so, and somebody says it again when it is")
		default:
			m.Since = &workitem.Since{Date: *s}
		}
	}
	if v := opts.Correct; v != nil {
		if !workitem.ValidVersion(*v) {
			return m, markRefused("correct", ReasonVersion, "--correct takes the version of a mark, as requirement show prints it")
		}
		m.Corrects = *v
	}
	if m.Is != workitem.MarkInPart {
		return m, inv.noWords(word)
	}
	raw, err := inv.readBoardStdin("text", "text", 2*workitem.MaxMarkTextChars, 8*workitem.MaxMarkTextChars+64)
	if err != nil {
		return m, err
	}
	does, doesNot, ok := cutInPart(raw)
	if !ok {
		return m, markRefused("text", ReasonMarkForm, "what holds in part needs both on stdin: a line that begins with `does:` and says what holds, and after it one that begins with `does not:` and says what does not")
	}
	for _, t := range []struct {
		raw string
		to  *string
	}{{does, &m.Does}, {doesNot, &m.DoesNot}} {
		text, reason := workitem.CleanBlock(t.raw, workitem.MaxMarkTextChars, inv.secret())
		if reason != "" {
			return m, textError("text", reason, workitem.MaxMarkTextChars)
		}
		*t.to = text
	}
	return m, nil
}

// noWords refuses words that were sent with an answer that takes none: a
// reservation that is dropped unsaid reads as an answer without one.
func (inv Invocation) noWords(answer string) error {
	if !inv.wordsOnStdin() {
		return nil
	}
	return markRefused("text", ReasonMarkForm, answer+" takes no words on stdin, and nothing was marked: requirement mark <project> <label> in-part says what holds and what does not, and requirement comment says anything else")
}

// strayWait is how long a command that takes no words looks for some.
const strayWait = 250 * time.Millisecond

// wordsOnStdin reports whether somebody sent words to a command that takes
// none, so that they are not dropped unsaid. It does not wait for the end: a
// host may hand a command a stdin that nobody writes to and nobody closes.
func (inv Invocation) wordsOnStdin() bool {
	if inv.In == nil || inv.Deps.isTerminal(inv.In) {
		return false
	}
	found := make(chan bool, 1)
	go func() {
		buf := make([]byte, 512)
		for {
			n, err := inv.In.Read(buf)
			if len(bytes.TrimSpace(buf[:n])) > 0 || err != nil {
				found <- n > 0 && len(bytes.TrimSpace(buf[:n])) > 0
				return
			}
		}
	}()
	select {
	case words := <-found:
		return words
	case <-time.After(strayWait):
		return false
	}
}

// cutInPart is the two texts of what holds in part: each begins with its word
// and goes on to the other or to the end.
func cutInPart(raw string) (does, doesNot string, ok bool) {
	after := func(line, word string) (string, bool) {
		line = strings.TrimSpace(line)
		if len(line) < len(word) || !strings.EqualFold(line[:len(word)], word) {
			return "", false
		}
		return strings.TrimSpace(line[len(word):]), true
	}
	var texts [2][]string
	at := -1
	for line := range strings.Lines(raw) {
		if rest, begins := after(line, "does not:"); begins && at == 0 {
			at, line = 1, rest
		} else if rest, begins := after(line, "does:"); begins && at == -1 {
			at, line = 0, rest
		} else if at < 0 {
			if strings.TrimSpace(line) != "" {
				return "", "", false
			}
			continue
		}
		texts[at] = append(texts[at], strings.TrimRight(line, "\r\n"))
	}
	does, doesNot = strings.TrimSpace(strings.Join(texts[0], "\n")), strings.TrimSpace(strings.Join(texts[1], "\n"))
	return does, doesNot, does != "" && doesNot != ""
}

// mark is `mark`.
func (c *boardCall) mark(ask *projectAsk, r *workitem.Requirement) ([]string, error) {
	name, reading := c.cite(r), c.board.Reading(r)
	m, done := ask.mark, ""
	unchanged := func(why string) ([]string, error) {
		shown := c.shown(r)
		c.res.Requirement = &shown
		return []string{"unchanged: " + why}, nil
	}
	if m.Is == workitem.MarkSame {
		switch {
		case reading.Mark == nil:
			return nil, &protocol.Error{
				Code:    protocol.CodeNotFound,
				Message: "nobody has said whether " + name + " holds, so there is nothing that is still so: requirement mark says it",
				Details: map[string]string{"field": "mark", "reason": ReasonNoSuchMark},
			}
		case reading.Doubt == nil && c.board.Seen(r):
			return unchanged(name + " " + markSays[reading.Reads] + ", and nothing puts that in doubt")
		}
		done = "answered: " + name + " " + markSays[reading.Mark.Is] + " still"
	} else {
		if err := c.sinceReleases(ask, r, &m); err != nil {
			return nil, err
		}
		if m.Corrects != "" {
			if wrong := r.MarkNamed(m.Corrects); wrong == nil || !wrong.Says() {
				return nil, &protocol.Error{
					Code:    protocol.CodeNotFound,
					Message: name + " has no mark of that version that still counts: requirement show " + c.argued(r) + " prints them",
					Details: map[string]string{"field": "correct", "reason": ReasonNoSuchMark},
				}
			}
		}
		if had := reading.Mark; had != nil && reading.Doubt == nil && c.board.Seen(r) && m.Since == nil && m.Corrects == "" && had.Is == m.Is && had.Does == m.Does && had.DoesNot == m.DoesNot {
			return unchanged("that " + name + " " + markSays[m.Is] + " was said already, and nothing puts it in doubt")
		}
		done = "marked: " + name + " " + markSays[m.Is]
		if m.Since != nil {
			done += ", since " + sinceWords(c.board, m.Since)
			if !c.board.IsSo(m.Since, c.inv.Deps.now()) {
				done += ", which is not out: said ahead, and asked again when it is"
			}
		}
	}
	version, err := c.store.Mark(c.board, r, m, "", c.who)
	if err != nil {
		return nil, projectWriteError(err)
	}
	c.res.Said = version
	return c.wroteRequirement(r.ID, func(now *workitem.Requirement) string {
		// Whoever answers is told of what: a cause may have come since they read.
		c.res.Answered = c.board.Answered(c.before, r.ID)
		var of []string
		for _, cause := range c.res.Answered {
			of = append(of, c.causeWords(cause))
		}
		if len(of) > 0 {
			done += ", after " + strings.Join(of, "; ")
		}
		if m.Is != workitem.MarkSame {
			done += c.todayWords(now)
		}
		return done + versionWords(version)
	})
}

// versionWords names what a call wrote, as --correct and --take-back take it.
func versionWords(version string) string { return " (version " + version + ")" }

// takeBack is `mark --take-back`: an answer that was given in error counts for
// nothing, and what it had answered is asked again.
func (c *boardCall) takeBack(r *workitem.Requirement, version string) ([]string, error) {
	name := c.cite(r)
	i := slices.IndexFunc(r.Marks, func(m workitem.Mark) bool { return m.Version == version })
	refuse := func(reason, why string) error {
		code := protocol.CodeInvalidInput
		if reason == ReasonNoSuchMark {
			code = protocol.CodeNotFound
		}
		return &protocol.Error{Code: code, Message: why + "; nothing was changed", Details: map[string]string{"field": "take-back", "reason": reason}}
	}
	if i < 0 {
		return nil, refuse(ReasonNoSuchMark, "nobody said anything of "+name+" under that version: requirement show "+c.argued(r)+" prints each answer with its version")
	}
	m := &r.Marks[i]
	switch {
	case m.Is == workitem.MarkTakenBack:
		return nil, refuse(ReasonMarkTakenBack, "that version took an answer back, and cannot be taken back itself: requirement mark gives the answer again")
	case m.TakenBack:
		return nil, refuse(ReasonMarkGone, "that answer was taken back already, and counts for nothing")
	case m.Corrected:
		return nil, refuse(ReasonMarkGone, "that mark was corrected, and counts for nothing: take back each mark that corrected it, and it counts again")
	case m.Gone():
		return nil, refuse(ReasonMarkGone, "the mark that this was still so of was taken back, and it went with it: it counts for nothing")
	}
	with := r.GoesWith(version)
	if err := c.store.TakeBack(r, version, c.who); err != nil {
		return nil, projectWriteError(err)
	}
	c.res.GoneWith = with
	out, err := c.wroteRequirement(r.ID, func(*workitem.Requirement) string {
		return "taken back: that " + name + " " + answerSays(m) + ", said " + c.saidBy(m.Said) + "; it counts for nothing, and stays in the history"
	})
	if err != nil {
		return nil, err
	}
	more := make([]string, 0, len(with))
	for j := range with {
		more = append(more, "with it goes that it "+answerSays(&with[j])+", said "+c.saidBy(with[j].Said)+" over it")
	}
	now := c.board.Requirement(r.ID)
	reads := "nobody has said whether " + name + " holds"
	if reading := c.board.Reading(now); reading.Reads != workitem.ReadsUnsaid {
		reads = name + " " + markSays[reading.Reads]
		if reading.Mark != nil && reading.Reads != workitem.ReadsReplaced {
			reads += ", as said " + c.saidBy(reading.Mark.Said)
		}
	}
	c.last = "what stands now: " + reads
	return slices.Insert(out, 1, more...), nil
}

// answerSays is an answer in words that follow the requirement's name.
func answerSays(m *workitem.Mark) string {
	if m.Is == workitem.MarkSame {
		return "is still so"
	}
	return markSays[m.Is]
}

// sinceReleases puts in the mark the releases that --since names.
func (c *boardCall) sinceReleases(ask *projectAsk, r *workitem.Requirement, m *workitem.MarkFields) error {
	if ask.opts.Since == nil || m.Since != nil || dayForm.MatchString(*ask.opts.Since) {
		return nil
	}
	p, words := c.board.Project(r.Project), strings.Split(*ask.opts.Since, ",")
	if len(words) > workitem.MaxReleasesNamed {
		return markRefused("since", ReasonTooMany, "a mark names at most "+itoa(workitem.MaxReleasesNamed)+" releases")
	}
	m.Since = &workitem.Since{}
	for _, word := range words {
		of, err := c.release(p, word)
		if refused, ok := errors.AsType[*protocol.Error](err); ok && refused.Code == protocol.CodeNotFound {
			refused.Message = "--since takes a day, as 2026-12-24, the names of releases with commas between them, or before; " + refused.Message
		}
		if err != nil {
			return err
		}
		if of.Dropped {
			return c.droppedRelease(of)
		}
		if !slices.Contains(m.Since.Releases, of.ID) {
			m.Since.Releases = append(m.Since.Releases, of.ID)
		}
	}
	return nil
}

// demandAnew writes the edit of a demand that asks for something else: a
// requirement of its own, beside the one whose place it takes once it holds.
func (c *boardCall) demandAnew(ask *projectAsk, p *workitem.Project, r *workitem.Requirement) ([]string, error) {
	at, err := c.board.PlaceOf(nil, p.ID, workitem.Spot{After: r.ID})
	if err != nil {
		return nil, projectWriteError(err)
	}
	set := workitem.RequirementFields{Project: &p.ID, Title: &ask.title, Place: &at, Replaces: &r.ID}
	if r.Heading != "" {
		set.Heading = &r.Heading
	}
	text := ask.text
	if !ask.sent {
		text = r.Text.Text
	}
	if text != "" {
		set.Text = &text
	}
	id, err := c.store.AddRequirement(c.board, set, c.who)
	if err != nil {
		return nil, projectWriteError(err)
	}
	was := c.cite(r)
	return c.wroteRequirement(id, func(now *workitem.Requirement) string {
		return "added: " + c.cite(now) + " " + strconv.Quote(workItemText(now.Title.Text)) + ", which takes the place of " + was + " once it holds; " + was + " stays as it reads until then"
	})
}

// sinceWords is what follows "since".
func sinceWords(board *workitem.Board, s *workitem.Since) string {
	switch {
	case s.Before:
		return "before this was kept"
	case s.Date != "":
		return s.Date
	}
	var names []string
	for _, id := range s.Releases {
		names = append(names, releaseCited(board, id))
	}
	return strings.Join(names, " and ")
}

// saidBy is whose word a mark is, and of when.
func (c *boardCall) saidBy(s workitem.Said) string {
	return s.At.UTC().Format(workItemStamp) + byLine(whose(c.board, s.By, s.ByID), c.board.NotConfirmed(s.By, s.ByID, s.Theirs), s.Session)
}

// readingLines says how a requirement reads, who said so, and what puts it in
// doubt.
func (c *boardCall) readingLines(r requirementShown) []string {
	reading := r.Reading
	var cited []string
	for _, id := range reading.ReplacedBy {
		if by := c.board.Requirement(id); by != nil {
			cited = append(cited, c.cite(by))
		}
	}
	var awaited []string
	if len(cited) > 0 {
		awaited = []string{strings.Join(cited, " and ") + map[bool]string{true: " takes", false: " take"}[len(cited) == 1] + " its place once that holds"}
	}
	if reading.Mark == nil && reading.Reads == workitem.ReadsUnsaid {
		return append(append(c.comingLines(reading), "nobody has said whether it holds"), awaited...)
	}
	var out []string
	if reading.Reads == workitem.ReadsReplaced {
		out = append(out, "replaced by "+strings.Join(cited, " and "))
	} else {
		line := markSays[reading.Reads]
		if reading.Mark.Since != nil {
			line += ", since " + sinceWords(c.board, reading.Mark.Since)
		}
		out = append(out, line+" (said "+c.saidBy(reading.Mark.Said)+")")
		out = append(out, inPartLines(reading.Mark)...)
		if reading.Same != nil {
			out = append(out, "still so (said "+c.saidBy(reading.Same.Said)+")")
		}
		out = append(out, awaited...)
	}
	out = append(out, c.comingLines(reading)...)
	if reading.Doubt != nil {
		out = append(out, "in doubt since "+reading.Doubt.Since.UTC().Format(workItemStamp)+", after:")
		for _, cause := range reading.Doubt.After {
			out = append(out, "  "+c.causeWords(cause)+", "+c.saidBy(cause.Said))
		}
	}
	return out
}

func (c *boardCall) comingLines(reading workitem.Reading) []string {
	var out []string
	for i := range reading.Coming {
		m := &reading.Coming[i]
		line := "said ahead: " + markSays[m.Is]
		if m.Since != nil {
			line += ", since " + sinceWords(c.board, m.Since)
		}
		out = append(out, line+" (said "+c.saidBy(m.Said)+")")
	}
	return out
}

func inPartLines(m *workitem.Mark) []string {
	var out []string
	for _, t := range []struct{ word, text string }{{"does: ", m.Does}, {"does not: ", m.DoesNot}} {
		if t.text == "" {
			continue
		}
		block := workItemBlock(t.text)
		block[0] = "  " + t.word + strings.TrimSpace(block[0])
		out = append(out, block...)
	}
	return out
}

func (c *boardCall) itemWords(id string) string {
	if it := c.board.ByID(id); it != nil {
		return itoa(it.Number) + " " + strconv.Quote(protocol.TruncateRunes(workItemText(it.Title), workItemTitleCell))
	}
	return "an item"
}

// causeWords is what happened.
func (c *boardCall) causeWords(cause workitem.Cause) string {
	release := ""
	if cause.Release != "" {
		release = releaseCited(c.board, cause.Release)
	}
	switch cause.Cause {
	case workitem.CauseDemand:
		return "its demand was changed"
	case workitem.CauseReleased:
		return release + " came out with work for it"
	case workitem.CauseReleaseDropped:
		return "the release " + release + ", which it was said of, was dropped"
	case workitem.CauseSlipped:
		if r := c.board.Release(cause.Release); r != nil && r.CameWithout(cause.Item) {
			return c.itemWords(cause.Item) + " did not go out in " + release
		}
		return c.itemWords(cause.Item) + " is not to go out in " + release + " any more"
	}
	return c.itemWords(cause.Item) + " " + map[string]string{
		workitem.CauseEnded: "ended", workitem.CausePutOff: "was put off", workitem.CauseDropped: "was dropped", workitem.CauseOpenedAgain: "was opened again",
		workitem.CauseBreaks: "breaks it", workitem.CauseUnlinked: "was taken away from it",
	}[cause.Cause]
}

// markLines is everything that was said of a requirement, each with the version
// that --correct and --take-back take.
func (c *boardCall) markLines(r *workitem.Requirement) []string {
	if len(r.Marks) == 0 {
		return nil
	}
	out := []string{"", "marks:"}
	for i := range r.Marks {
		m := &r.Marks[i]
		line := "  " + c.saidBy(m.Said) + ": "
		switch m.Is {
		case workitem.MarkTakenBack:
			out = append(out, line+"took back version "+m.Of)
			continue
		case workitem.MarkSame:
			line += "still so"
			if m.Gone() {
				line += "; " + goneWords(m) + ", and counts for nothing"
			}
			out = append(out, line+versionWords(m.Version))
			continue
		}
		line += markSays[m.Is]
		if m.Since != nil {
			line += ", since " + sinceWords(c.board, m.Since)
		}
		switch {
		case m.TakenBack:
			line += "; taken back, and counts for nothing"
		case m.Corrected:
			line += "; it was wrong, and counts for nothing"
		case !m.Confirmed:
			line += "; said ahead"
		}
		out = append(out, line+versionWords(m.Version))
		for _, l := range inPartLines(m) {
			out = append(out, "  "+l)
		}
	}
	return out
}

// toAnswer is a requirement an act left with a question, and how it reads.
type toAnswer struct {
	workitem.Question `json:",inline"`

	Named string `json:"named"`
	Title string `json:"title"`
	Reads string `json:"reads"`
}

// asksAfter is askAgain for a command whose board is as it was before its
// act.
func (inv Invocation) asksAfter(store workitem.Store, before workitem.Questions) ([]toAnswer, []string, error) {
	c := &boardCall{inv: inv, store: store}
	if err := c.again(); err != nil {
		return nil, nil, err
	}
	asked, lines := c.askAgain(before)
	return asked, lines, nil
}

// askAgain is each requirement the act left with a question, and the lines
// that ask it: whom to ask, and the command that writes the answer down. A
// command beside a bare question was run to find the answer out, which wrote it
// (QA, 2026-12-25).
func (c *boardCall) askAgain(before workitem.Questions) ([]toAnswer, []string) {
	var asked []toAnswer
	var lines []string
	for _, ask := range c.board.ToSay(before) {
		r := c.board.Requirement(ask.Requirement)
		reading := c.board.Reading(r)
		one := toAnswer{Question: ask, Named: c.cite(r), Title: r.Title.Text, Reads: reading.Reads}
		asked = append(asked, one)
		title := " " + strconv.Quote(protocol.TruncateRunes(workItemText(r.Title.Text), workItemTitleCell))
		mark, answers := "What they say is written down, and nothing is checked, by brigade requirement mark "+c.argued(r)+" ", "holds | in-part | does-not-hold | dropped"
		var why []string
		for _, cause := range ask.New {
			why = append(why, c.causeWords(cause))
		}
		for _, id := range ask.Done {
			why = append(why, c.itemWords(id)+" is done")
		}
		if len(ask.New) > 0 {
			lines = append(lines, "in doubt: "+one.Named+title+", of which somebody said that it "+markSays[reading.Mark.Is]+": "+strings.Join(why, "; "),
				"  ask your user, or whoever knows, whether it is still so. "+mark+"still-so | "+answers)
		} else {
			lines = append(lines, "to say: does "+one.Named+title+" hold? "+strings.Join(why, "; "),
				"  ask your user, or whoever knows. "+mark+answers)
		}
	}
	if more := len(asked) - questionsShown; more > 0 {
		lines = append(lines[:2*questionsShown], "and "+itoa(more)+" more with a question: brigade project show prints each on its page")
	}
	return asked, lines
}

// todayWords says what the requirement reads today when that is not the mark
// written last: one of an older day leaves what a newer one says. One said
// ahead of a release is of no older day, and has its own word.
func (c *boardCall) todayWords(now *workitem.Requirement) string {
	after, last := c.board.Reading(now), now.Marks[len(now.Marks)-1]
	if after.Mark == nil || !last.Confirmed || after.Mark.Version == last.Version {
		return ""
	}
	out := "; today it " + markSays[after.Reads] + ", as was said of a later day; without --since it counts from now on"
	if after.Doubt != nil {
		out += ", and that is in doubt still"
	}
	return out
}

// turnedLines names each requirement that reads otherwise after the act.
func (c *boardCall) turnedLines() []string {
	var out []string
	for _, t := range c.res.Turned {
		if r := c.board.Requirement(t.Requirement); r != nil {
			out = append(out, "turned: "+c.cite(r)+" "+markSays[t.Reads]+" now, where it "+markSays[t.Was]+" before: the marks that were said of a release are in the order the releases came out in")
		}
	}
	return out
}

func goneWords(m *workitem.Mark) string {
	if m.TakenBack {
		return "taken back"
	}
	return "it was said over a mark that was taken back"
}
