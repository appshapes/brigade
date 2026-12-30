package commands

import (
	"context"
	"errors"
	"io/fs"
	"slices"
	"strconv"
	"strings"

	"github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/harness/adapterclient"
	"github.com/appshapes/brigade/internal/harness/digest"
	"github.com/appshapes/brigade/internal/harness/state"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// Whoever is given a work item, or is waited for, hears of it (work item 640,
// ADR 0089): the way a question reaches them, once for one command, and never
// of what they did themselves.

const (
	// maxAssigned is how many work items one `assign` names.
	maxAssigned = 100
	// toldTitles is how many of them the message names; it says how many more
	// there are.
	toldTitles = 20

	// ReasonStopped is an assign of several that could not write one of them.
	ReasonStopped = "stopped_on_the_way"
)

// A given is what one command gave a person: work items that are theirs now,
// or one that waits on them.
type given struct {
	to workitem.Member
	// named is the name the command was given for them.
	named string
	items []*workitem.Item
	// waits is whether it waits on them, and words what for.
	waits bool
	words []string
	// by is who decided so, where a decision left it waiting: they know.
	by workitem.Member
}

// workItemTold is what the --json result says of a person who was given work:
// how they were told, or why they were not.
type workItemTold struct {
	Member   string `json:"member"`
	MemberID string `json:"member_id,omitzero"`
	Numbers  []int  `json:"numbers"`
	// Ended is those of them they are told nothing of.
	Ended   []int         `json:"ended,omitzero"`
	Sent    *decisionSent `json:"sent,omitzero"`
	NotSent string        `json:"not_sent,omitzero"`
}

// A teller sends messages to people of the board. It reads the roster and the
// team's subscriptions once, however many people one command has to tell.
type teller struct {
	inv      Invocation
	board    *workitem.Board
	t        *target
	sessions []protocol.SessionRecord
	reports  *state.Reports
	// why is why nobody can be told, "" when they can; hasRead that it is known.
	why     string
	hasRead bool
}

func (inv Invocation) teller(board *workitem.Board) *teller { return &teller{inv: inv, board: board} }

// read reads the roster and the subscriptions, the first time.
func (r *teller) read() {
	if r.hasRead {
		return
	}
	r.hasRead = true
	inv := r.inv
	t, err := inv.resolveSession("")
	if err != nil {
		inv.logger().Warn("work-item: nothing was sent", log.Err(err))
		r.why = "the send failed (" + string(codeOf(err)) + ")"
		return
	}
	list, err := callWithin(RosterTimeout, func(ctx context.Context) (*adapterclient.ListResult, error) { return t.client.ListSessions(ctx, false) })
	if err != nil {
		inv.logger().Warn("work-item: the roster could not be read", log.Err(err))
		r.why = "the roster could not be read (" + string(codeOf(err)) + ")"
		return
	}
	r.t, r.sessions = t, list.Sessions
	if t.session.StateFolder != "" {
		if r.reports, err = state.ReadReports(t.session.StateFolder); err != nil && !errors.Is(err, fs.ErrNotExist) {
			inv.logger().Warn("work-item: reports.json unreadable; it goes to the person's session", log.Err(err))
		}
	}
}

// tell sends a person what message says for the route that is found: their own
// recipients through a gateway, or else a session of theirs. It says how, or
// why nobody was told.
func (r *teller) tell(to workitem.Member, named string, message func(digest.Delivery) (body, summary string)) (*decisionSent, string) {
	names, why := r.names(to, named)
	if why != "" {
		return nil, why
	}
	if r.read(); r.why != "" {
		return nil, r.why
	}
	var recipients []string
	for _, name := range names {
		if r.reports == nil || recipients != nil {
			break
		}
		if sub := r.reports.Subscriber(name); sub != nil {
			recipients = sub.Recipients
		}
	}
	route, ok := digest.PickRoute(recipients, "", r.sessions)
	why = "they have not subscribed, and have no session that can receive a message"
	for _, name := range names {
		if ok {
			break
		}
		pick, err := resolveMember(name, r.sessions)
		if err == nil {
			route, ok = digest.PickRoute(nil, pick.session.SessionID, r.sessions)
		} else if isReason(err, "ambiguous") {
			why = "the label names more than one member, and nobody was picked"
		}
	}
	if !ok {
		return nil, why
	}
	body, summary := message(route)
	return r.inv.sendAlong(r.t, route, body, summary)
}

// names is what a person's subscription and sessions may go by: each label that
// is theirs alone, and the words the command named them with where nobody else on
// the board goes by those. The name they are shown by, where they were given one, is
// none of these: whoever has it as a label is somebody else. Or why nobody can
// be picked.
func (r *teller) names(to workitem.Member, named string) (names []string, why string) {
	if who := r.board.NotHereYet(workitem.Member{ID: to.ID}); who != nil {
		return nil, "they came with " + toolOf(who) + " and cannot read this board yet; it waits for them until the team's owner lets them in"
	}
	if n := len(r.board.GoBy(to.Label)); to.ID == "" && n > 1 {
		return nil, itoa(n) + " people go by " + labelLine(to.Label) + ", and nobody was picked"
	}
	names = r.board.LabelsOf(to.ID)
	for _, name := range []string{named, to.Label} {
		is := r.board.GoBy(name)
		others := slices.DeleteFunc(slices.Clone(is), func(id string) bool { return id == to.ID })
		if len(others) == 0 && (len(is) > 0 || len(r.board.Called(name)) == 0) {
			names = append(names, name)
		}
	}
	return names, ""
}

// giveWaits is whom a work item waits on now and did not before.
func giveWaits(res *workItemResult, board *workitem.Board, it *workitem.Item, waits []workitem.Wait, asked []workitem.Wait) {
	said := it.WaitsSaid()
	for _, w := range waits {
		if w.Member == "" || slices.ContainsFunc(said, w.Same) {
			continue
		}
		named := w.Member
		for _, a := range asked {
			// As it was typed: a session goes by its label and not by a name.
			if one := workItemMember(&workItemAsk{to: a.Member}, board); a.For == w.For && one.ID == w.MemberID && (one.ID != "" || workitem.SameMember(one.Label, w.Member)) {
				named = a.Member
			}
		}
		res.given = append(res.given, given{to: workitem.Member{ID: w.MemberID, Label: w.Member}, named: named, items: []*workitem.Item{it}, waits: true, words: []string{w.For}})
	}
}

// tellGiven tells each person what the command gave them, and says how in a
// line for each. Nobody is told of what their own session did.
func (inv Invocation) tellGiven(all []given, board *workitem.Board, who workitem.Author, goes boardReach) (tells []workItemTold, lines []string) {
	reach := inv.teller(board)
	self := selfOn(board, who)
	all = slices.DeleteFunc(together(all), func(g given) bool { return isMember(board, g.to, self) || isMember(board, g.to, g.by) })
	for _, g := range all {
		told, label := workItemTold{Member: g.to.Label, MemberID: g.to.ID}, g.to.Label
		if p := board.Person(g.to.ID); p != nil {
			told.Member, label = p.Name, p.Label()
		}
		var open []*workitem.Item
		for _, it := range g.items {
			if s := board.Stands(it); s == workitem.StateDone || s == workitem.StateDropped || it.Ended() {
				told.Ended = append(told.Ended, it.Number)
				continue
			}
			open, told.Numbers = append(open, it), append(told.Numbers, it.Number)
		}
		if len(open) == 0 {
			told.NotSent = "there is nothing left to do on what has ended"
		} else {
			g.items = open
			onHome := goes.home && !slices.ContainsFunc(open, func(it *workitem.Item) bool { return it.IsRoadmap() || board.Stands(it) == workitem.StateLater })
			told.Sent, told.NotSent = reach.tell(workitem.Member{ID: g.to.ID, Label: label}, g.named, func(route digest.Delivery) (string, string) {
				return givenMessage(g, who, route, boardReach{home: onHome, alone: goes.alone})
			})
		}
		tells = append(tells, told)
		line := toldLine(labelLine(told.Member), told.Sent, told.NotSent)
		if told.Sent == nil && len(all) > 1 {
			line = "not told: " + labelLine(told.Member) + ": " + told.NotSent
		}
		lines = append(lines, line)
		if told.Ended != nil && open != nil {
			lines = append(lines, "not in it, because there is nothing left to do on what has ended: "+numberList(told.Ended))
		}
	}
	return tells, lines
}

// together is what each person was given, all of it in one: they hear of it
// once.
func together(all []given) []given {
	var out []given
	for _, g := range all {
		at := slices.IndexFunc(out, func(had given) bool {
			return had.waits == g.waits && had.to.ID == g.to.ID && (g.to.ID != "" || workitem.SameMember(had.to.Label, g.to.Label))
		})
		if at < 0 {
			out = append(out, g)
			continue
		}
		out[at].words = append(out[at].words, g.words...)
	}
	return out
}

func numberList(numbers []int) string {
	words := make([]string, 0, len(numbers))
	for _, n := range numbers {
		words = append(words, itoa(n))
	}
	return strings.Join(words, ", ")
}

// isMember is whether whoever was given something is that other one, who did
// it: by the ids where both have one. An other without an id is whoever goes by
// that label. A label that several people go by is no one of them.
func isMember(board *workitem.Board, to, other workitem.Member) bool {
	switch {
	case to.ID != "" && other.ID != "":
		return to.ID == other.ID
	case other.Label == "":
		return false
	case to.ID != "":
		return slices.Contains(board.GoBy(other.Label), to.ID)
	}
	return len(board.GoBy(to.Label)) < 2 && workitem.SameMember(to.Label, other.Label)
}

// givenMessage is what a person hears of what they were given.
func givenMessage(g given, who workitem.Author, route digest.Delivery, reach boardReach) (body, summary string) {
	name := func(it *workitem.Item) string { return itoa(it.Number) + " " + workItemText(it.Title) }
	by, first := labelLine(who.Member), g.items[0]
	many := len(g.items) > 1
	switch {
	case g.waits:
		summary = "Work item " + name(first) + " waits on you"
		body = by + " said that work item " + name(first) + " waits on you"
		switch words := slices.DeleteFunc(slices.Clone(g.words), func(w string) bool { return w == "" }); len(words) {
		case 0:
			body += "."
		case 1:
			body += ", for: " + words[0]
		default:
			body += ", for:\n\n- " + strings.Join(words, "\n- ")
		}
	case many:
		summary = itoa(len(g.items)) + " work items are yours now"
		lines := []string{by + " assigned " + itoa(len(g.items)) + " work items to you:\n"}
		for _, it := range g.items[:min(len(g.items), toldTitles)] {
			lines = append(lines, "- "+name(it))
		}
		if more := len(g.items) - toldTitles; more > 0 {
			lines = append(lines, "- and "+itoa(more)+" more")
		}
		body = strings.Join(lines, "\n")
	default:
		summary = "Work item " + name(first) + " is yours now"
		body = by + " assigned work item " + name(first) + " to you."
	}
	if reach.home {
		body += "\n\n" + map[bool]string{false: "It stands", true: "They stand"}[many] + " on your Home of the board."
	}
	if route.How == state.SentSession {
		show := "\n\nbrigade work-item show " + itoa(first.Number) + " prints it."
		if many {
			show = "\n\nbrigade work-item list --mine prints what is theirs."
		}
		if reach.alone {
			show = ""
		}
		body = "For the person whose session this is, not for the session: tell them, and start nothing without their word.\n\n" + body + show
	} else {
		body = "to: " + route.To + "\n\n" + body
	}
	return body, protocol.TruncateRunes(summary, protocol.MaxSummaryChars)
}

// assignment is what assigning one work item changes, nil for nothing, and the
// line that says so.
func (inv Invocation) assignment(ask *workItemAsk, board *workitem.Board, it *workitem.Item, to workitem.Member) (set *workitem.Fields, done, same string) {
	name := itoa(it.Number) + " " + strconv.Quote(workItemText(it.Title))
	if inv.assigns(it, to, ask, board) {
		set = &workitem.Fields{Assignee: &to.Label}
		if to.ID != "" {
			set.AssigneeID = &to.ID
		}
	}
	if ask.to == "" {
		return set, "unassigned: " + name, "unchanged: " + name + " is assigned to nobody"
	}
	whose := labelLine(shownName(board, to))
	return set, "assigned: " + name + " to " + whose, "unchanged: " + name + " is already assigned to " + whose
}

// assignSeveral is `assign` of more than one work item: each is a change of its
// own, and the person hears of them once.
func (inv Invocation) assignSeveral(ask *workItemAsk, store workitem.Store, board *workitem.Board, who workitem.Author, res *workItemResult) ([]string, error) {
	items := make([]*workitem.Item, 0, len(ask.numbers))
	for _, n := range ask.numbers {
		it, err := workItemByNumber(board, n)
		if err != nil {
			return nil, err
		}
		if !slices.Contains(items, it) {
			items = append(items, it)
		}
		formerly, more := workItemFormerlyOf(board, it, res.Renumbered)
		res.Formerly, res.FormerlyMore = append(res.Formerly, formerly...), res.FormerlyMore+more
	}
	to := workItemMember(ask, board)
	g := given{to: to, named: ask.to}
	var lines []string
	for _, it := range items {
		set, line, same := inv.assignment(ask, board, it, to)
		if set == nil {
			lines = append(lines, same)
			res.Items = append(res.Items, workItemRowOf(board, it, 0))
			continue
		}
		if err := store.ChangeNote(it, set, workitem.Note{}, who); err != nil {
			err = workItemWriteError(err)
			if len(g.items) == 0 {
				return nil, err
			}
			// Those before it are assigned, and whose they are is told of them.
			done := make([]int, 0, len(g.items))
			for _, was := range g.items {
				done = append(done, was.Number)
			}
			res.stopped = &protocol.Error{Code: codeOf(err), Message: "assigned " + numberList(done) + ", and stopped at " + itoa(it.Number) + ", which could not be written: it and those after it are as they were; the same command again does the rest", Details: map[string]string{"reason": ReasonStopped}}
			break
		}
		res.Changed = true
		if after, err := board.ReadItem(store.Folder, it.ID); err == nil && after != nil {
			it = after
			board.Has(it)
		}
		g.items = append(g.items, it)
		lines = append(lines, line)
		res.Items = append(res.Items, workItemRowOf(board, it, 0))
	}
	if ask.to != "" && !ask.mine && len(g.items) > 0 {
		res.given = append(res.given, g)
	}
	return append(lines, workItemSharedLines(ask, board)...), nil
}

// toldLine says how a person was told, or why nobody was.
func toldLine(name string, sent *decisionSent, notSent string) string {
	switch {
	case sent == nil:
		return "nobody was told: " + notSent
	case sent.How == state.SentSession:
		return "told: " + name + " at their session " + shortSession(sent.SessionID) + " as a team message (not subscribed, or no gateway of their recipients on the roster), message " + idLine(sent.MessageID)
	}
	return strings.Join([]string{"told: " + name, "at " + sent.To, "through the " + state.RoadName(sent.How) + " gateway, message " + idLine(sent.MessageID)}, " ")
}
