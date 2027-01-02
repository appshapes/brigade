package commands

import (
	"context"
	"errors"
	"io/fs"
	"log/slog"
	"slices"
	"strconv"
	"strings"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/harness/adapterclient"
	"github.com/appshapes/brigade/internal/harness/digest"
	"github.com/appshapes/brigade/internal/harness/doing"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/harness/state"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// DecisionOptions are the flags of `brigade decision`.
type DecisionOptions struct {
	// To is the person the decision is for, by their roster label
	// (required for an ask); Options are the answers offered, separated
	// by `|`; Default the one taken when they say nothing; By the date an
	// answer is needed by (YYYY-MM-DD); Card the card the question
	// belongs to.
	To      string
	Options string
	Default string
	By      string
	Card    int
	// CardKey is --card as it was written, where that is no plain number: a key of Jira.
	CardKey string
	// Close is the id of a decision to close, with the outcome on stdin.
	Close string
	// The flags of the verbs on the board (decision_board.go), of which --close
	// takes the first two and Over too, and DefaultTaken and NotNeeded for a
	// question that nobody answered.
	GivenBy      string
	BySession    bool
	Given        string
	Over         string
	Replaces     []string
	Open         bool
	Since        string
	DefaultTaken bool
	NotNeeded    bool
}

// given is the flags of one call: their names and whether each was typed.
func (o DecisionOptions) given() []struct {
	name string
	on   bool
} {
	return []struct {
		name string
		on   bool
	}{
		{"to", o.To != ""}, {"options", o.Options != ""}, {"default", o.Default != ""}, {"by", o.By != ""}, {"card", o.Card != 0 || o.CardKey != ""}, {"close", o.Close != ""},
		{"given-by", o.GivenBy != ""}, {"by-this-session", o.BySession}, {"given", o.Given != ""}, {"over", o.Over != ""}, {"replaces", len(o.Replaces) > 0},
		{"open", o.Open}, {"since", o.Since != ""}, {"default-taken", o.DefaultTaken}, {"not-needed", o.NotNeeded},
	}
}

// decisionResult is the --json result of `brigade decision`.
type decisionResult struct {
	SelfSessionID string          `json:"self_session_id"`
	Decision      *state.Decision `json:"decision"`
	// Sent says how the ask went out: through which gateway or session,
	// to whom, and the message id; absent for a close and when nothing
	// went out.
	Sent *decisionSent `json:"sent,omitzero"`
	// NotSent says why nothing went out, "" otherwise.
	NotSent string `json:"not_sent,omitzero"`
	// Board is where the question, or the answer, is on the board, and
	// NotOnBoard why an ask that names a work item is not there.
	Board      *decisionOnBoard `json:"board,omitzero"`
	NotOnBoard string           `json:"not_on_board,omitzero"`
	// Held is set for an ask held for the session's own user (card 236).
	Held *decisionHeld `json:"held,omitzero"`
	Note string        `json:"note"`
}

// decisionSent is the --json account of the ask's delivery.
type decisionSent struct {
	How       string `json:"how"`
	To        string `json:"to"`
	SessionID string `json:"session_id"`
	MessageID string `json:"message_id"`
}

// The fixed texts of `brigade decision` (card 162, plan §5.2).
const (
	// DecisionUsage is the whole `usage` message for positional arguments.
	DecisionUsage = "decision takes no arguments: the question travels on stdin in a quoted heredoc (<<'EOF'); --to names the person it is for by their roster label; --options, --default, --by and --card describe it; --close <id> closes one with the outcome on stdin"
	// DecisionNote is the note of a --json result for an ask;
	// DecisionClosedNote for a close.
	DecisionNote       = "recorded in the project's state folder and sent to the person it is for: through the first gateway of their subscription's recipients that is on the roster, else to their best session as a team message; they answer however they wish, and brigade decision --close records the outcome"
	DecisionClosedNote = "closed in the project's state folder; the next digest lists it under the decisions closed"
	// DecisionNoTo is the `invalid_input` message of an ask with no --to
	// (owner ruling 2026-10-29: an error, not a guess).
	DecisionNoTo   = "--to names the person the decision is for, by their label as the roster shows it: brigade decision --to <label> <<'EOF' … EOF"
	ReasonToNeeded = "to_needed"
	// DecisionNotSentSuffix closes the line of an ask that was recorded
	// but reached nobody.
	DecisionNotSentSuffix = "; the next digest carries it"
	// The details.reason values of the flag refusals.
	ReasonTooManyOptions   = "too_many_options"
	ReasonDefaultNotOption = "default_not_an_option"
	ReasonByNotADate       = "by_not_a_date"
	ReasonCardNegative     = "card_negative"
	ReasonAlreadyClosed    = "already_closed"
	ReasonNotTheAsker      = "not_the_asker"
)

// Decision implements `brigade decision --to <label> [--options <a | b>]
// [--default <option>] [--by <date>] [--card <n>] [--json]` and `brigade
// decision --close <id> [--json]` (card 162, plan §5.2; card 167, the
// addressee). An ask writes `decisions/<id>.json` — the canonical copy
// under the state directory, the projection in the folder — and sends it
// at once, as the question, its options and the date an answer is needed
// by (state.Decision.Ask), to the person --to names: through the first
// gateway of their subscription's recipients that is on the roster (Slack
// before email whatever the shape); with no subscription or no gateway
// there, to their own best session as a team message; with neither, it
// is recorded and the line says so, and the next digest carries it. No --to is an error, never a guess (owner
// ruling 2026-10-29). A close records the outcome and who closed it: the
// asking session, or another session of the member who asked. Every text
// is cleaned as a doing line is, before anything is resolved.
func Decision(inv Invocation, opts DecisionOptions) error {
	if len(inv.Args) != 0 {
		return inv.boardDecision(opts)
	}
	if opts.Close != "" {
		if err := opts.closeFlags(); err != nil {
			return err
		}
		return closeDecision(inv, opts)
	}
	for _, f := range opts.given() {
		if f.on && !slices.Contains([]string{"to", "options", "default", "by", "card"}, f.name) {
			return usage("decision --to takes no --" + f.name + ": it is a flag of decision with a verb; " + DecisionBoardUsage)
		}
	}
	home, token := adapterkit.HomeDir(inv.Environ), adapterkit.Getenv(inv.Environ, envMessagingToken)
	to, reason := doing.CleanText(opts.To, home, protocol.MaxHumanLabelChars, token)
	if reason == doing.ReasonEmpty {
		return &protocol.Error{Code: protocol.CodeInvalidInput, Message: DecisionNoTo, Details: map[string]string{"field": "to", "reason": ReasonToNeeded}}
	}
	if reason != "" {
		return textError("to", reason, protocol.MaxHumanLabelChars)
	}
	to = protocol.SanitizeLabel(to)
	options, err := decisionOptions(opts.Options, home, token)
	if err != nil {
		return err
	}
	def := ""
	if strings.TrimSpace(opts.Default) != "" {
		if def, _ = doing.CleanText(opts.Default, home, state.MaxOptionChars, token); def == "" || !containsString(options, def) {
			return &protocol.Error{Code: protocol.CodeInvalidInput, Message: "--default must be one of the --options", Details: map[string]string{"field": "default", "reason": ReasonDefaultNotOption}}
		}
	}
	by := strings.TrimSpace(opts.By)
	if by != "" && !state.ValidDate(by) {
		return &protocol.Error{Code: protocol.CodeInvalidInput, Message: "--by must be a date, YYYY-MM-DD", Details: map[string]string{"field": "by", "reason": ReasonByNotADate}}
	}
	if opts.Card < 0 {
		return &protocol.Error{Code: protocol.CodeInvalidInput, Message: "--card must be a card number", Details: map[string]string{"field": "card", "reason": ReasonCardNegative}}
	}
	card := workItemRef{number: opts.Card}
	if opts.CardKey != "" {
		if card, err = workItemNamed(opts.CardKey); err != nil {
			return err
		}
	}
	raw, err := inv.readLine("question", state.MaxQuestionChars)
	if err != nil {
		return err
	}
	question, reason := doing.CleanText(raw, home, state.MaxQuestionChars, token)
	if reason != "" {
		return textError("question", reason, state.MaxQuestionChars)
	}

	if !inv.inSession() {
		return notInSession("decision")
	}
	t, err := inv.resolveSession("")
	if err != nil {
		return err
	}
	m := t.session
	s, err := stateStoreOf(m, t.stateDir)
	if err != nil {
		return err
	}
	reports, err := state.ReadReports(m.StateFolder)
	if err != nil && !errors.Is(err, fs.ErrNotExist) {
		inv.logger().Warn("decision: reports.json unreadable; the ask goes to the person's session", log.Err(err))
	}
	if to, err = inv.askedOf(m, to); err != nil {
		return err
	}
	var moved []string
	if card.key != "" {
		if card, moved, err = inv.cardKeyed(m, card); err != nil {
			return err
		}
	}
	var sub *state.Subscriber
	if reports != nil {
		sub = reports.Subscriber(to)
	}
	now := inv.Deps.now()
	id, err := state.NewDecisionID(now)
	if err != nil {
		return &protocol.Error{Code: protocol.CodeInternal, Message: "a decision id could not be made"}
	}
	d := &state.Decision{
		Version: state.Version, ID: id, Question: question, To: to, Options: options, Default: def, By: by, Card: card.number,
		SessionName: m.SessionName, SessionID: m.BrigadeSessionID, Repository: m.SyncScope,
		CreatedAt: now, UpdatedAt: now,
	}
	if d.Repository == "" {
		d.Repository = m.WorkspaceLabel
	}
	// The asker's label is the one the team holds (work item 414), as the
	// roster shows it.
	if label, _, lerr := inv.ownLabels(s, m); lerr == nil {
		d.Member = label
	}
	// The roster is read once, for the hold and for the send.
	var sessions []protocol.SessionRecord
	list, rosterErr := call(func(ctx context.Context) (*adapterclient.ListResult, error) {
		return t.client.ListSessions(ctx, false)
	})
	if rosterErr == nil {
		sessions = list.Sessions
	}
	// Two people of another tool have that name, and nobody of the team does.
	if !slices.ContainsFunc(sessions, func(s protocol.SessionRecord) bool { return workitem.SameMember(s.HumanLabel, to) }) && sub == nil {
		if err := inv.oneOfAlikeOn(m, to); err != nil {
			return err
		}
	}
	// Card 236: an ask for this session's own user is held — asked in the
	// conversation, sent by the watcher only after their wait.
	wait := inv.holdFor(t, sub, to, d.Member, sessions)
	if wait > 0 {
		d.Hold(now.Add(wait))
	}
	if err := s.SaveDecision(d); err != nil {
		return &protocol.Error{Code: protocol.CodeInternal, Message: "the decision could not be written to the state folder"}
	}
	on, boardLines, notOn := inv.askOnBoard(m, d)
	boardLines = append(moved, boardLines...)
	if wait > 0 {
		inv.logger().Debug("decision held for the session's own user")
		if inv.JSON {
			return writeJSON(inv.Out, decisionResult{SelfSessionID: m.BrigadeSessionID, Decision: d, Held: &decisionHeld{Until: d.HeldUntil, Wait: wait.String()}, Board: on, NotOnBoard: notOn, Note: DecisionHeldNote})
		}
		return writeLines(inv.Out, append([]string{"recorded: decision " + d.ID, heldAskLine(d, wait)}, boardLines...)...)
	}

	sent, notSent := inv.sendDecision(t, sub, d, sessions, rosterErr)
	if sent != nil {
		d.Sent, d.SentTo, d.UpdatedAt = sent.How, sent.To, inv.Deps.now()
		if err := s.SaveDecision(d); err != nil {
			inv.logger().Warn("decision: the sent way was not recorded", log.Err(err))
		}
	}
	if inv.JSON {
		return writeJSON(inv.Out, decisionResult{SelfSessionID: m.BrigadeSessionID, Decision: d, Sent: sent, NotSent: notSent, Board: on, NotOnBoard: notOn, Note: DecisionNote})
	}
	lines := []string{"recorded: decision " + d.ID}
	switch {
	case sent != nil && sent.How == state.SentSession:
		lines = append(lines, "sent: to "+d.To+" at their session "+shortSession(sent.SessionID)+" as a team message (not subscribed, or no gateway of their recipients on the roster), message "+idLine(sent.MessageID))
	case sent != nil:
		lines = append(lines, "sent: to "+d.To+" at "+sent.To+" through the "+state.RoadName(sent.How)+" gateway, message "+idLine(sent.MessageID))
	default:
		lines = append(lines, "not sent: "+notSent+DecisionNotSentSuffix)
	}
	return writeLines(inv.Out, append(lines, boardLines...)...)
}

// askedOf is the label of the one person on the board who was given that
// name (work item 674), or the word itself: subscriptions and the roster know
// a member by the label alone. Somebody who is not here yet is asked nothing.
func (inv Invocation) askedOf(m *sessionmap.ByPID, word string) (string, error) {
	if m.BoardFolder == "" {
		return word, nil
	}
	board, err := workitem.Read(m.BoardFolder)
	if err != nil {
		inv.logger().Info("decision: the board could not be read for the name", log.Err(err))
		return word, nil
	}
	if err := askable(board, workitem.Member{Label: word}, "to"); err != nil {
		return "", err
	}
	return board.LabelFor(word), nil
}

// oneOfAlikeOn is oneOfAlike on the session's board, as it is on this machine.
func (inv Invocation) oneOfAlikeOn(m *sessionmap.ByPID, word string) error {
	if m.BoardFolder == "" {
		return nil
	}
	board, err := workitem.Read(m.BoardFolder)
	if err != nil {
		return nil //nolint:nilerr // askedOf has said it, and the ask goes on by the word alone
	}
	return oneOfAlike(board, word, "to")
}

// decisionOptions parses `--options "a | b | c"`: split on `|`, each
// cleaned as a line, empty ones dropped, at most state.MaxOptions.
func decisionOptions(raw, home, token string) ([]string, error) {
	options := []string{}
	if strings.TrimSpace(raw) == "" {
		return options, nil
	}
	for part := range strings.SplitSeq(raw, "|") {
		if strings.TrimSpace(part) == "" {
			continue
		}
		o, reason := doing.CleanText(part, home, state.MaxOptionChars, token)
		if reason != "" {
			return nil, textError("option", reason, state.MaxOptionChars)
		}
		options = append(options, o)
	}
	if len(options) > state.MaxOptions {
		return nil, &protocol.Error{Code: protocol.CodeInvalidInput, Message: "at most " + strconv.Itoa(state.MaxOptions) + " options can be offered", Details: map[string]string{"field": "options", "reason": ReasonTooManyOptions, "limit": strconv.Itoa(state.MaxOptions)}}
	}
	return options, nil
}

func containsString(list []string, s string) bool {
	for _, x := range list {
		if x == s {
			return true
		}
	}
	return false
}

// sendDecision sends the ask to the person it is for, on the roster the
// caller read: with a subscription, the first gateway of its recipients that is
// on the roster takes the ask under a `to:` first line (the gateway's own
// convention); with none, their best session as a plain team message
// (resolveMember, the gateways left out; a label two members share is
// ambiguous and reaches nobody). It answers what was
// sent, or why nothing was — the roster unreadable, no gateway and no
// session of theirs, the send refused — in one sentence for the line. A
// failed send is never an error of the command: the decision is
// recorded, and the digest lists it.
func (inv Invocation) sendDecision(t *target, sub *state.Subscriber, d *state.Decision, sessions []protocol.SessionRecord, rosterErr error) (*decisionSent, string) {
	if rosterErr != nil {
		inv.logger().Warn("decision: the roster could not be read", log.Err(rosterErr))
		return nil, "the roster could not be read (" + string(codeOf(rosterErr)) + ")"
	}
	var recipients []string
	if sub != nil {
		recipients = sub.Recipients
	}
	// The road and the text are the ones a held ask takes when the watcher
	// sends it later (digest.PickRoute, digest.AskMessage; card 236).
	route, ok := digest.PickRoute(recipients, "", sessions)
	if !ok {
		pick, merr := resolveMember(d.To, sessions)
		if merr != nil {
			inv.logger().Info("decision: no gateway of the recipients on the roster and no session of the person", log.Err(merr))
			why := "no gateway of their recipients is on the roster, and they have no session that can receive a message"
			if isReason(merr, "ambiguous") {
				why = "the label names more than one member, and nobody was picked"
			}
			return nil, why
		}
		route, _ = digest.PickRoute(nil, pick.session.SessionID, sessions)
	}
	body, summary := digest.AskMessage(d, route)
	return inv.sendAlong(t, route, body, summary)
}

// sendAlong sends a message for a person over the route that was picked, once
// more after a pause when the backend was away, and answers what was sent or
// why nothing was.
func (inv Invocation) sendAlong(t *target, route digest.Delivery, body, summary string) (*decisionSent, string) {
	sent := decisionSent{How: route.How, To: route.To, SessionID: route.SessionID}
	req := &protocol.SendRequest{SenderSessionID: t.selfSessionID(), RecipientSessionID: sent.SessionID, Body: body, Summary: summary}
	req.IdempotencyKey = IdempotencyKey(req, inv.Deps.now())
	resp, err := call(func(ctx context.Context) (*protocol.SendResponse, error) { return t.client.Send(ctx, req) })
	if err != nil && isCode(err, protocol.CodeUnavailable) && !isTimeUsedUp(err) {
		inv.Deps.sleep(RetryPause)
		resp, err = call(func(ctx context.Context) (*protocol.SendResponse, error) { return t.client.Send(ctx, req) })
	}
	if err != nil {
		inv.logger().Warn("a message for a person was not sent", log.Err(err), slog.String("how", sent.How))
		return nil, "the send failed (" + string(codeOf(err)) + ")"
	}
	sent.MessageID = sanitizeID(resp.MessageID)
	return &sent, ""
}

// codeOf is the protocol code of an error, `internal` for any other.
func codeOf(err error) protocol.Code {
	var perr *protocol.Error
	if errors.As(err, &perr) {
		return perr.Code
	}
	return protocol.CodeInternal
}

// closeDecision is `brigade decision --close <id>`: the outcome on stdin,
// the decision read from the canonical copy — the asking session's — or
// the folder — another session of the member's — closed by the asking
// session or another of its member's, never by someone else.
func closeDecision(inv Invocation, opts DecisionOptions) error {
	id := opts.Close
	if err := state.CheckID(id); err != nil {
		return &protocol.Error{Code: protocol.CodeInvalidInput, Message: "--close takes a decision id as brigade decision printed it", Details: map[string]string{"field": "close", "reason": "invalid_id"}}
	}
	raw, err := inv.readBoardStdin("outcome", "outcome", state.MaxOutcomeChars, decisionReadLimit)
	if err != nil {
		return err
	}
	line := func(raw string) (string, error) {
		text, reason := doing.CleanText(raw, adapterkit.HomeDir(inv.Environ), state.MaxOutcomeChars, inv.secret())
		if reason != "" {
			return "", textError("outcome", reason, state.MaxOutcomeChars)
		}
		return text, nil
	}
	// What the board takes can be longer than the line of an ask, and what no
	// text may have is refused before anything is read.
	outcome, lineErr := line(raw)
	if lineErr != nil && !isReason(lineErr, doing.ReasonTooLong) && !isReason(lineErr, doing.ReasonLocalPath) && (!isReason(lineErr, doing.ReasonEmpty) || !opts.DefaultTaken && !opts.NotNeeded) {
		return lineErr
	}
	if !inv.inSession() {
		return notInSession("decision")
	}
	m, stateDir, err := inv.sessionMap()
	if err != nil {
		return err
	}
	s, err := stateStoreOf(m, stateDir)
	if err != nil {
		return err
	}
	d, err := s.LoadDecision(id)
	if errors.Is(err, fs.ErrNotExist) {
		d, err = state.ReadDecision(m.StateFolder, id)
	}
	if err != nil {
		if errors.Is(err, fs.ErrNotExist) {
			return &protocol.Error{Code: protocol.CodeNotFound, Message: "no decision has that id in the project's state folder", Details: map[string]string{"field": "close", "reason": "no_match"}}
		}
		return err
	}
	if !d.Open() {
		return &protocol.Error{Code: protocol.CodeConflict, Message: "decision " + d.ID + " is already closed", Details: map[string]string{"reason": ReasonAlreadyClosed}}
	}
	// The asker's member is this session's when it carries the label the
	// team holds for it, or one its sessions were under before work item
	// 414: a decision asked before then is still its member's to close.
	sameMember, member := false, ""
	if label, former, lerr := inv.ownLabels(s, m); lerr == nil {
		member = label
		sameMember = d.Member != "" && slices.ContainsFunc(append([]string{label}, former...), func(l string) bool { return strings.EqualFold(d.Member, l) })
	}
	if d.SessionID != m.BrigadeSessionID && !sameMember {
		return &protocol.Error{Code: protocol.CodeUnauthorized, Message: "decision " + d.ID + " was asked by another member; only the asking session, or another session of that member, closes it", Details: map[string]string{"reason": ReasonNotTheAsker}}
	}
	on, says, lines, server, err := inv.closeOnBoard(m, d, opts, raw)
	if server != nil {
		defer server.send()
	}
	if err != nil {
		return err
	}
	if on != nil {
		d.ClosedOn = on.Version
		if d.SessionID == m.BrigadeSessionID {
			d.Tell(on.Version)
		}
		outcome, lineErr = line(says)
		if lineErr != nil {
			// The board has the words; this line is of them.
			outcome, lineErr = "see "+on.Place+", "+on.Version+" on the board", nil
		}
	} else if isReason(lineErr, doing.ReasonEmpty) {
		outcome, lineErr = map[bool]string{true: "needed no longer", false: "nobody answered, and what was to be done then was done"}[opts.NotNeeded], nil
	}
	if lineErr != nil {
		return lineErr
	}
	now := inv.Deps.now()
	d.ClosedAt, d.Outcome, d.UpdatedAt = now, outcome, now
	d.ClosedBy = &state.Closer{Member: member, SessionName: m.SessionName, SessionID: m.BrigadeSessionID}
	if err := s.SaveDecision(d); err != nil {
		why := "the decision could not be written to the state folder"
		if on != nil {
			why += ", where decision " + d.ID + " is still open; the board has its answer, on " + on.Place + " as " + on.Version + ", and the same command again writes only what is missing"
		}
		return &protocol.Error{Code: protocol.CodeInternal, Message: why}
	}
	inv.logger().Debug("decision closed")
	if on != nil && len(on.given) > 0 {
		// The board has it before anybody hears of it.
		server.send()
		var said []string
		on.Told, said = inv.tellGiven(on.given, on.board, inv.workItemAuthor(m), inv.boardReach(m))
		lines = append(lines, said...)
	}
	if inv.JSON {
		return writeJSON(inv.Out, decisionResult{SelfSessionID: m.BrigadeSessionID, Decision: d, Board: on, Note: DecisionClosedNote})
	}
	return writeLines(inv.Out, append(lines, "closed: decision "+d.ID+" ("+outcome+")")...)
}
