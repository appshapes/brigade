package commands

// How a piece of work ended and what it waits on, as `brigade work-item` and
// `brigade roadmap` change and say it (work item 609, ADR 0068).

import (
	"cmp"
	"slices"
	"strconv"
	"strings"

	"github.com/appshapes/brigade/internal/harness/doing"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

const (
	workItemLater = "later"
	workItemWaits = "waits"
)

// The details.reason values of `close` and `waits`.
const (
	// ReasonHowNeeded is a close that does not say how the work ended.
	ReasonHowNeeded = "how_needed"
	// ReasonWaitsOnItself is a wait that would come back to its own work
	// item, directly or through others.
	ReasonWaitsOnItself = "waits_on_itself"
	// ReasonWordsNeeded is a wait on a member that does not say for what.
	ReasonWordsNeeded = "words_needed"
	// ReasonNoneAlone is `none` beside something to wait on.
	ReasonNoneAlone = "none_alone"
)

// WorkItemHowNeeded is the whole message of a close with no word.
const WorkItemHowNeeded = "say how it ended: brigade work-item close <number> done, or dropped for work that is not going to be done; brigade work-item later <number> puts it off and ends nothing"

// workItemCounts is how many items stand in each way.
type workItemCounts struct {
	Done       int `json:"done"`
	Dropped    int `json:"dropped"`
	Later      int `json:"later"`
	EndedNoHow int `json:"ended_not_said_how"`
	OnTheLists int `json:"on_the_lists"`
}

func workItemCountsOf(board *workitem.Board, items []*workitem.Item) workItemCounts {
	var c workItemCounts
	for _, it := range items {
		switch board.Stands(it) {
		case workitem.StateDone:
			c.Done++
		case workitem.StateDropped:
			c.Dropped++
		case workitem.StateLater:
			c.Later++
		case workitem.StateEnded:
			c.EndedNoHow++
		default:
			c.OnTheLists++
		}
	}
	return c
}

// words is the counts as every listing says them: done and on the lists
// always, the others when there are any.
func (c workItemCounts) words() string {
	out := []string{itoa(c.Done) + " done"}
	for _, n := range []struct {
		n    int
		word string
	}{{c.Dropped, " dropped"}, {c.Later, " later"}, {c.EndedNoHow, " ended, not said how"}} {
		if n.n > 0 {
			out = append(out, itoa(n.n)+n.word)
		}
	}
	return strings.Join(append(out, itoa(c.OnTheLists)+" on the lists"), ", ")
}

// workItemWait is one thing a work item waits on, for the --json result:
// another item, with its number, its title and how it stands, or a member.
// Named is a release as people name it. Asks is true for a wait on what was
// dropped, or ended and nobody said how.
type workItemWait struct {
	Item     string `json:"item,omitzero"`
	Release  string `json:"release,omitzero"`
	Number   int    `json:"number,omitzero"`
	Title    string `json:"title,omitzero"`
	Stands   string `json:"stands,omitzero"`
	Named    string `json:"named,omitzero"`
	Asks     bool   `json:"asks,omitzero"`
	Member   string `json:"member,omitzero"`
	MemberID string `json:"member_id,omitzero"`
	For      string `json:"for,omitzero"`
	// Decision is the decision that left this waiting, Question the open one
	// that the member is asked, and Apart whether it was answered apart.
	Decision string `json:"decision,omitzero"`
	Question string `json:"question,omitzero"`
	Apart    bool   `json:"apart,omitzero"`
}

func workItemWaitsOf(board *workitem.Board, it *workitem.Item) []workItemWait {
	var out []workItemWait
	for _, w := range board.Waits(it) {
		wait := workItemWait{Item: w.Item, Release: w.Release, Asks: board.Asks(w), Member: shownName(board, workitem.Member{ID: w.MemberID, Label: w.Member}), MemberID: w.MemberID, For: w.For, Decision: w.Decision, Question: w.Question, Apart: w.Apart}
		if on := board.ByID(w.Item); on != nil {
			wait.Number, wait.Title, wait.Stands = on.Number, on.Title, board.Stands(on)
		}
		if w.Release != "" {
			wait.Named = releaseCited(board, w.Release)
		}
		out = append(out, wait)
	}
	return out
}

// workItemWaitWords is what an item waits on, in one line: first what it
// waits on, then each thing somebody has to look at again.
func workItemWaitWords(waits []workItemWait) string {
	var on, asks []string
	for _, w := range waits {
		switch {
		case w.Release != "" && !w.Asks:
			on = append(on, w.Named)
		case w.Asks:
			how := "was dropped"
			if w.Stands == workitem.StateEnded {
				how = "ended, not said how"
			}
			name := itoa(w.Number)
			if w.Release != "" {
				name = w.Named
			}
			asks = append(asks, "waited on "+name+", which "+how+": is it still needed?")
		case w.Member != "":
			what := labelLine(w.Member)
			if w.Question != "" {
				what += " to answer " + w.Question
			}
			if w.Apart {
				what += ", which was answered apart and not alike"
			}
			if w.For != "" {
				what += " for: " + workItemText(w.For)
			}
			on = append(on, what)
		case w.Number == 0:
			on = append(on, "a work item this machine does not have")
		case w.Stands == workitem.StateLater:
			on = append(on, itoa(w.Number)+", which was put off")
		default:
			on = append(on, itoa(w.Number))
		}
	}
	if len(on) > 0 {
		asks = append([]string{"waits on " + strings.Join(on, "; ")}, asks...)
	}
	return strings.Join(asks, "; ")
}

// workItemStandsWords is how an item stands beside the name of its list: ""
// where the list says all there is to say.
func workItemStandsWords(board *workitem.Board, it *workitem.Item) string {
	stands, releases := board.Stands(it), strings.Join(releaseWords(board, it), "; ")
	switch stands {
	case workitem.StateEnded:
		return "ended, not said how"
	case workitem.StateDropped:
		return stands
	case workitem.StateDone:
		switch {
		case board.Shipped(it):
			return stands + ", " + releases
		case releases != "" && it.Ended():
			return stands + "; " + releases
		case releases != "":
			return releases
		case it.Ended(), it.IsRoadmap():
			return stands
		}
	case workitem.StateLater:
		return "put off" + workItemWhyLater(board, it)
	}
	return ""
}

// workItemWhyLater says what puts an open item off when nobody said it of
// the item itself.
func workItemWhyLater(board *workitem.Board, it *workitem.Item) string {
	if it.State == workitem.StateLater {
		return ""
	}
	if l, ok := board.List(it.List); ok && l.Key == it.List && l.Hidden {
		if it.IsRoadmap() {
			return ", as the list it was in is hidden"
		}
		return ", as its list is hidden"
	}
	if above := board.RoadmapOf(it); above != nil {
		return " with roadmap item " + itoa(above.Number)
	}
	return ""
}

// workItemEndAsked is the change `close`, `later` and `reopen` ask for, and
// what each says.
func workItemEndAsked(ask *workItemAsk, board *workitem.Board, it *workitem.Item, name string) (set *workitem.Fields, done, same string) {
	state := ask.state
	// A roadmap item from before stands as its list says until a change says
	// a state, which takes it off the lists.
	if state != it.State || it.IsRoadmap() && state == workitem.StateOpen && board.Stands(it) != workitem.StandsOnLists {
		set = &workitem.Fields{State: &state}
	}
	if state == workitem.StateLater || state == workitem.StateDropped {
		if left := leavesReleases(board, it); left != nil {
			set = cmp.Or(set, &workitem.Fields{})
			set.Releases = left
		}
	}
	switch state {
	case workitem.StateLater:
		return set, "put off: " + name, "unchanged: " + name + " is already put off"
	case workitem.StateOpen:
		if it.IsRoadmap() {
			return set, "reopened: " + name + ", which is on the roadmap", "unchanged: " + name + " is on the roadmap already"
		}
		return set, "reopened: " + name + " in " + workItemText(it.ListShown()), "unchanged: " + name + " is already open"
	default:
		return set, state + ": " + name, "unchanged: " + name + " is already " + state
	}
}

// workItemWaitsAsked is what `waits` asks the item to wait on.
func workItemWaitsAsked(ask *workItemAsk, board *workitem.Board, it *workitem.Item) ([]workitem.Wait, error) {
	waits := []workitem.Wait{}
	for _, n := range ask.on {
		on, err := workItemByNumber(board, n)
		if err != nil {
			return nil, err
		}
		if board.WaitsOnItself(it, on) {
			why := itoa(it.Number) + " cannot wait on itself"
			if on.ID != it.ID {
				why = itoa(on.Number) + " waits on " + itoa(it.Number) + " already, directly or through others, or would once what ended is opened again, so neither would ever be done"
			}
			return nil, &protocol.Error{Code: protocol.CodeInvalidInput, Message: why + "; nothing was changed", Details: map[string]string{"field": "waits_on", "reason": ReasonWaitsOnItself}}
		}
		if w := (workitem.Wait{Item: on.ID}); !slices.Contains(waits, w) {
			waits = append(waits, w)
		}
	}
	for _, word := range ask.releases {
		c := &boardCall{board: board}
		r, err := c.anyRelease(word)
		if err != nil {
			return nil, err
		}
		if r.Dropped && !slices.ContainsFunc(it.WaitsSaid(), workitem.Wait{Release: r.ID}.Same) {
			return nil, c.droppedRelease(r)
		}
		if w := (workitem.Wait{Release: r.ID}); !slices.Contains(waits, w) {
			waits = append(waits, w)
		}
	}
	for _, asked := range ask.from {
		one := workItemAsk{to: asked.Member}
		to := workItemMember(&one, board)
		w := workitem.Wait{Member: to.Label, MemberID: to.ID, For: asked.For}
		// What it waits on already stays as the board shows it.
		said := it.WaitsSaid()
		if i := slices.IndexFunc(said, w.Same); i >= 0 {
			w = said[i]
			w.Decision = ""
		} else if err := cmp.Or(askable(board, to, "waits_on"), oneOfAlike(board, asked.Member, "waits_on")); err != nil {
			return nil, err
		}
		if !slices.ContainsFunc(waits, w.Same) {
			waits = append(waits, w)
		}
	}
	return waits, nil
}

// workItemStandings is how every item stands, by its id: taken before a
// change, it is what the board is held against after it.
func workItemStandings(board *workitem.Board) map[string]string {
	out := make(map[string]string, len(board.Items))
	for _, it := range board.Items {
		out[it.ID] = board.Stands(it)
	}
	return out
}

// workItemInHidden reports whether the item's list is one the team hid, and
// not the one for finished work, which says done though it is hidden.
func workItemInHidden(board *workitem.Board, it *workitem.Item) bool {
	l, ok := board.List(it.List)
	finished, has := board.FinishedList()
	return ok && l.Key == it.List && l.Hidden && (!has || finished.Key != l.Key)
}

// workItemTakesUp is the command that takes up an item that is put off. A
// move does all of it, and a hidden list needs one.
func workItemTakesUp(board *workitem.Board, it *workitem.Item) string {
	if workItemInHidden(board, it) && !it.IsRoadmap() {
		return "brigade work-item move " + itoa(it.Number) + " <list>"
	}
	return "brigade work-item reopen " + itoa(it.Number)
}

// workItemWayOn says of an open item that is not on the lists why that is,
// and what puts it there; "" for any other.
func workItemWayOn(board *workitem.Board, it *workitem.Item) string {
	n, above := itoa(it.Number), board.RoadmapOf(it)
	switch stands := board.Stands(it); {
	case it.State != workitem.StateOpen || it.IsRoadmap():
		return ""
	case stands == workitem.StateDone:
		return n + " still stands as done, as " + workItemText(it.ListShown()) + " is the list for finished work: brigade work-item move " + n + " <list> takes it out"
	case stands != workitem.StateLater:
		return ""
	case workItemInHidden(board, it) && above != nil && board.Stands(above) == workitem.StateLater:
		return n + " stands as put off, as its list is hidden and roadmap item " + itoa(above.Number) + " is put off: " + workItemTakesUp(board, it) + " takes it up alone when it names a list for work in progress"
	case workItemInHidden(board, it):
		return n + " stands as put off, as its list is hidden: " + workItemTakesUp(board, it) + " takes it up"
	case above == nil:
		return ""
	}
	return n + " stands as put off" + workItemWhyLater(board, it) + ": " + workItemTakesUp(board, above) + " takes that up, and a list for work in progress takes up " + n + " alone"
}

// workItemAfter is what a change of an item says beyond its own line: how
// the item stands now where that is not what the line says, and what the
// change means for the roadmap item it is under, for the work items under it
// and for those that wait on any of them. was is the item before, and before
// how every item stood; board holds the item as it is now.
func workItemAfter(board *workitem.Board, was, it *workitem.Item, before map[string]string) []string {
	stands, stood := board.Stands(it), before[it.ID]
	number := itoa(it.Number)
	var out []string
	above := board.RoadmapOf(it)
	moved := was.List != it.List
	switch way := workItemWayOn(board, it); {
	case way != "" && (stands == workitem.StateLater && (moved || was.State != it.State) || stands == workitem.StateDone && !moved && was.State != it.State):
		out = append(out, way)
	case it.Ended() && moved:
		out = append(out, number+" stays "+workItemEndedWord(it)+": brigade work-item reopen "+number+" opens it again")
	case above != nil && stands == workitem.StandsOnLists && !above.Ended() && board.Stands(above) == workitem.StateLater && moved:
		out = append(out, "roadmap item "+itoa(above.Number)+" is put off, and "+number+" is taken up alone: "+workItemTakesUp(board, above)+" takes up the rest")
	}
	if stands == stood {
		return out
	}
	if it.Ended() || stands == workitem.StateLater {
		for _, d := range workitem.Decisions(it.Comments) {
			if d.Kind == workitem.DecisionQuestion && (d.Reads == workitem.ReadsOpen || d.Reads == workitem.ReadsApart) {
				line := "left open, and waited for no longer: " + d.Version + " " + strconv.Quote(cutLine(d.Question))
				if d.Of != "" {
					line += ", asked of " + whom(board, d.Of, d.OfID, nil)
				}
				out = append(out, line)
			}
		}
	}
	if above != nil && stands != workitem.StandsOnLists && workItemNothingLeft(board, above) {
		out = append(out, workItemEndedLine(above))
	}
	with := ""
	if stands == workitem.StandsOnLists || stands == workitem.StateLater {
		with = " with it"
	}
	others, waited := workItemOthers(board, before, it.ID, with)
	out = append(out, others...)
	if it.IsRoadmap() {
		out = append(out, workItemOnTheListsUnder(board, it, stands)...)
	}
	return append(append(out, workItemWaitedLines(board, it, stands, stood)...), waited...)
}

// workItemOthers names every item but one that stands another way than
// before, and in waited what that means for those that wait on them. with
// ends each kind's word where one thing took them all along.
func workItemOthers(board *workitem.Board, before map[string]string, but, with string) (others, waited []string) {
	kinds := []struct{ stands, word, roadmap string }{
		{stands: workitem.StateLater, word: "put off" + with},
		// A roadmap item is in no list, and stands so on the roadmap.
		{stands: workitem.StandsOnLists, word: "back on the lists" + with, roadmap: "back on the roadmap" + with},
		{stands: workitem.StateDone, word: "done now, by their list"},
		{stands: workitem.StateEnded, word: "ended, not said how"},
	}
	for _, k := range kinds {
		var numbers, goals []string
		for _, it := range board.Items {
			stood, known := before[it.ID]
			if it.ID == but || !known || stood == k.stands || board.Stands(it) != k.stands {
				continue
			}
			if it.IsRoadmap() && k.roadmap != "" {
				goals = append(goals, itoa(it.Number))
			} else {
				numbers = append(numbers, itoa(it.Number))
			}
			waited = append(waited, workItemWaitedLines(board, it, k.stands, stood)...)
		}
		if len(numbers) > 0 {
			others = append(others, k.word+": "+strings.Join(numbers, ", "))
		}
		if len(goals) > 0 {
			others = append(others, k.roadmap+": "+strings.Join(goals, ", "))
		}
	}
	return others, waited
}

func workItemEndedWord(it *workitem.Item) string {
	if it.State == workitem.StateEnded {
		return "closed"
	}
	return it.State
}

// workItemNothingLeft reports whether the roadmap item is on the roadmap
// and nothing under it is left on the lists, though something was.
func workItemNothingLeft(board *workitem.Board, r *workitem.Item) bool {
	under := board.Under(r.ID)
	return board.Stands(r) == workitem.StandsOnLists && len(under) > 0 && workItemCountsOf(board, under).OnTheLists == 0
}

// workItemEndedLine asks whether such a roadmap item has ended.
func workItemEndedLine(r *workitem.Item) string {
	n := itoa(r.Number)
	return "nothing under " + n + " is left on the lists: has it ended? brigade work-item close " + n + " done | dropped, or later " + n
}

// workItemOnTheListsUnder names the work items that stay on the lists though
// the roadmap item they are under was put off, or ended.
func workItemOnTheListsUnder(board *workitem.Board, r *workitem.Item, stands string) []string {
	var on []string
	for _, w := range board.Under(r.ID) {
		if board.Stands(w) == workitem.StandsOnLists {
			on = append(on, itoa(w.Number))
		}
	}
	switch {
	case len(on) == 0:
		return nil
	case stands == workitem.StateLater:
		return []string{"in progress, and still on the lists: " + strings.Join(on, ", ")}
	case r.Ended():
		return []string{"on the lists, and under no roadmap item now: " + strings.Join(on, ", ")}
	case stands == workitem.StateDone:
		return []string{"on the lists, though " + itoa(r.Number) + " stands as done: " + strings.Join(on, ", ")}
	}
	return nil
}

// workItemWaitedLines says what a change of how an item stands means for
// each item that waits on it.
func workItemWaitedLines(board *workitem.Board, it *workitem.Item, stands, stood string) []string {
	var out []string
	for _, w := range board.Items {
		if !slices.ContainsFunc(w.WaitsSaid(), workitem.Wait{Item: it.ID}.Same) || w.Ended() || board.Stands(w) == workitem.StateDone {
			continue
		}
		name, on := itoa(w.Number), itoa(it.Number)
		switch {
		case stands == workitem.StateDone:
			rest := "waits on nothing now"
			if waits := workItemWaitsOf(board, w); len(waits) > 0 {
				rest = workItemWaitWords(waits) + " still"
			}
			out = append(out, name+" waited on "+on+" and "+rest)
		case stands == workitem.StateDropped || stands == workitem.StateEnded:
			out = append(out, name+" waited on "+on+": ask whether it is still needed (brigade work-item waits "+name+" none, or what it waits on in its place)")
		case stands == workitem.StateLater:
			out = append(out, name+" waits on "+on+", which was put off")
		case stood != workitem.StateLater:
			out = append(out, name+" waits on "+on+" again")
		}
	}
	return out
}

// endWords reads what `close` says of how the work ended.
func (ask *workItemAsk) endWords(args []string) error {
	word := ""
	if len(args) == 1 {
		word = strings.ToLower(args[0])
	}
	if word != workitem.StateDone && word != workitem.StateDropped {
		return &protocol.Error{Code: protocol.CodeInvalidInput, Message: WorkItemHowNeeded, Details: map[string]string{"field": "state", "reason": ReasonHowNeeded}}
	}
	ask.state = word
	return nil
}

// readWaits reads what `waits` names: work items, or `none`, and members,
// each --to with one line on stdin that says what for, in their order.
func (inv Invocation) readWaits(ask *workItemAsk, args, members []string, secret string) error {
	if len(args)+len(members)+len(ask.releases) == 0 {
		return usage("work-item waits names a work item and then what it waits on: work items by their numbers, members with --to <label> each (what for on stdin, one line for each), or none; " + WorkItemUsage)
	}
	if slices.ContainsFunc(args, func(a string) bool { return strings.EqualFold(a, roadmapNone) }) {
		if len(args) > 1 || len(members)+len(ask.releases) > 0 {
			return &protocol.Error{Code: protocol.CodeInvalidInput, Message: "none says that the work item waits on nothing: name it alone", Details: map[string]string{"field": "waits_on", "reason": ReasonNoneAlone}}
		}
		return nil
	}
	for _, a := range args {
		n, err := workItemNumber(a)
		if err != nil {
			return err
		}
		if !slices.Contains(ask.on, n) {
			ask.on = append(ask.on, n)
		}
	}
	if len(ask.on)+len(members)+len(ask.releases) > workitem.MaxWaits {
		return &protocol.Error{Code: protocol.CodeInvalidInput, Message: "a work item waits on at most " + itoa(workitem.MaxWaits) + " things", Details: map[string]string{"field": "waits_on", "reason": ReasonTooMany}}
	}
	if len(members) == 0 {
		return nil
	}
	raw, err := inv.readWorkItemStdin("words", "words", workitem.MaxWaitChars)
	if err != nil {
		return err
	}
	lines := []string{raw}
	if len(members) > 1 {
		lines = slices.DeleteFunc(strings.Split(raw, "\n"), func(l string) bool { return strings.TrimSpace(l) == "" })
	}
	if len(lines) != len(members) {
		return &protocol.Error{Code: protocol.CodeInvalidInput, Message: "say on stdin what the work item waits for from each of the " + itoa(len(members)) + " members, one line for each --to and in their order; there are " + itoa(len(lines)), Details: map[string]string{"field": "words", "reason": ReasonWordsNeeded}}
	}
	for i, m := range members {
		label, reason := workitem.CleanLine(m, protocol.MaxHumanLabelChars, secret)
		if reason != "" {
			return workItemWordError("to", reason, protocol.MaxHumanLabelChars)
		}
		words, reason := workitem.CleanLine(lines[i], workitem.MaxWaitChars, secret)
		if reason == doing.ReasonEmpty {
			return &protocol.Error{Code: protocol.CodeInvalidInput, Message: "say on stdin, in one line, what the work item waits for from " + strconv.Quote(labelLine(label)), Details: map[string]string{"field": "words", "reason": ReasonWordsNeeded}}
		}
		if reason != "" {
			return textError("words", reason, workitem.MaxWaitChars)
		}
		ask.from = append(ask.from, workitem.Wait{Member: protocol.SanitizeLabel(label), For: words})
	}
	return nil
}
