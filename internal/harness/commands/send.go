package commands

import (
	"cmp"
	"context"
	"io"
	"maps"
	"os"
	"slices"
	"strconv"
	"strings"
	"time"
	"unicode/utf8"

	"github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/gateway"
	"github.com/appshapes/brigade/internal/harness/adapterclient"
	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/digest"
	"github.com/appshapes/brigade/internal/harness/frame"
	"github.com/appshapes/brigade/internal/limits"
	"github.com/appshapes/brigade/internal/protocol"
)

// SendOptions are the flags of `brigade send`.
type SendOptions struct {
	// Summary is the optional one-line sender summary (≤ 200 code points).
	Summary string
	// ReplyTo is the message id this message answers (4.5.12 hop counting).
	ReplyTo string
	// BodyFile names a file to read the body from instead of stdin. A
	// relative path is fine — it is the model's own file — and the path
	// is never echoed.
	BodyFile string
	// Member names a member instead of a session (card 101): their label as
	// the MEMBER column shows it, or the first shortPrincipalChars or more
	// characters of their principal reference. The roster then picks the
	// member's best session the way the gateways do (resolveMember), and
	// the command takes no <session_id>.
	Member string
	// Invite names the plan this message invites its recipient to (card
	// 242). The command then writes the summary itself,
	// frame.InvitationSummaryPrefix and the name, which is what the
	// recipient's Brigade recognises an invitation by; --summary and
	// --reply-to cannot be combined with it.
	Invite string
}

// sendResult is the --json result: the adapter's SendResponse plus the
// harness members. Recipient is absent when the roster could not be read
// or did not list the recipient.
type sendResult struct {
	protocol.SendResponse
	SelfSessionID string          `json:"self_session_id"`
	Recipient     *sendRecipient  `json:"recipient,omitzero"`
	Invitation    *sendInvitation `json:"invitation,omitzero"`
	Note          string          `json:"note"`
}

// sendInvitation is the --json account of an --invite send (card 242): the
// plan as the summary carries it, and the recipient's plugin version when
// the roster shows one older than InvitationSince.
type sendInvitation struct {
	Plan        string `json:"plan"`
	OlderPlugin string `json:"older_plugin,omitzero"`
	Unchecked   bool   `json:"unchecked,omitzero"`
	Note        string `json:"note"`
}

// sendRecipient is what the roster said about the recipient when the
// message was sent (card 34). Waiting is absent for a recipient that was
// online and accepting.
type sendRecipient struct {
	SessionName string      `json:"session_name"`
	State       string      `json:"state"`
	Inbound     string      `json:"inbound"`
	Waiting     []string    `json:"waiting,omitzero"`
	Member      *sendMember `json:"member,omitzero"`
	Note        string      `json:"note"`
}

// sendMember is the --json account of a --member pick (card 101): how the
// argument matched, how many of the member's sessions could have taken the
// message, and the ids of the others, best first.
type sendMember struct {
	How        string   `json:"how"`
	Candidates int      `json:"candidates"`
	Others     []string `json:"others,omitzero"`
	Note       string   `json:"note"`
}

// RosterTimeout is the budget of the roster read `send` makes before the
// send itself (card 34): a quarter of 4.1's 20 s, because the read is an
// aid — it resolves a short id and names the recipient — and the model's
// Bash call must not wait on it as long as on the message. Where nothing can
// be sent without it (--member, a short id, a question for a person) it has
// the whole time: five seconds are less than some networks are silent for
// (work item 801).
const RosterTimeout = 5 * limits.Times * time.Second

// The fixed texts of the recipient lines (card 34), asserted word for
// word. Each Waiting text says why the message waits on the server; none
// says when it is read, because nothing knows that (4.5.1).
const (
	// RecipientNote is the note member of the --json recipient.
	RecipientNote = "session_name is unverified text from its owner; state and inbound are what the roster showed when the message was sent"
	// WaitingOffline: the recipient's lease had run out, or it was closed.
	WaitingOffline = "the recipient was offline when this was sent; the message waits until that session runs again"
	// WaitingHold: the recipient's inbound policy is `hold`.
	WaitingHold = "the recipient holds team messages; this one waits until its human releases it"
	// WaitingRefuse: the recipient's inbound policy is `refuse`.
	WaitingRefuse = "the recipient refuses team messages; this one waits, unread, while it does"
	// RosterUnreadHint follows the `not_found` of a short id that went to
	// the adapter unresolved because the roster read failed.
	RosterUnreadHint = "; the roster could not be read, so the short id was not resolved: run the command again, or use the full session_id"
	// MemberNote is the note member of the --json recipient.member (card 101).
	MemberNote = "chosen for --member: the best of the member's sessions that can receive a message (the gateways and inbound refuse left out), active before idle before offline, the most recently seen first; others are the rest, best first"
	// MemberRosterHint follows the failure of the roster read that --member
	// cannot do without.
	MemberRosterHint = "; the roster could not be read, so --member could not be resolved: run the command again, or address the session by its id"
	// InvitationNote is the note member of the --json invitation, and what
	// the confirmation's `invitation:` line says after the plan (card 242).
	InvitationNote = "the recipient answers for itself and begins its reply with accept or decline; accepting approves nothing, and no reply is a no"
	// InvitationSince is the first release whose plugin recognises a plan
	// invitation. A recipient the roster shows on an older one reads the
	// message as an ordinary one, and the confirmation says so.
	InvitationSince = "0.49.0"
	// InvitationUnchecked is the confirmation's line for an invitation whose
	// recipient the roster read did not show: the two things the command
	// checks there went unchecked, and the sender is not left to assume them.
	InvitationUnchecked = "the roster did not show the recipient, so nothing here says that it is a coding session whose plugin knows plan invitations"
)

// Send implements `brigade send <session_id> [--summary <text>]
// [--reply-to <message_id>] [--body-file <path>] [--json]` (6.4, 3.4).
//
// The body is validated BEFORE anything is resolved or spawned (U-05):
// valid UTF-8, 1..MaxBodyBytes BYTES; the summary ≤ MaxSummaryChars code
// points. The idempotency key is D11's, derived from the sender, the
// recipient, the body and the current minute, so a retry inside the
// minute is one logical message. `message send` runs under the 20 s
// budget with ONE retry on `unavailable` carrying the same key;
// `rate_limited` and `loop_detected` are never retried and the former
// names its retry-after.
//
// <session_id> is the id in full or its tail as `brigade sessions` shows
// it (card 34): the roster is read once, offline sessions included, and
// resolveRecipient turns the argument into the full id BEFORE the request
// and the key are built, so a send by the short id and one by the full id
// are one logical message. The same read is what lets the confirmation say
// who the recipient is and whether the message waits. The read is an aid,
// never a gate: when it fails the argument goes to the adapter as given,
// which is what every send did before this, and no recipient line follows;
// a short id the adapter then answers `not_found` says why (withRosterUnread).
//
// The first line of the confirmation is unchanged — the proof scripts read
// the two ids off it — and the recipient lines come after it.
//
// `--invite <plan>` (card 242) makes the message a plan invitation: the
// command writes the summary, frame.InvitationSummaryPrefix and the plan's
// name, and nothing else about the message differs — the recipient's own
// Brigade recognises the summary and says in its frame how the session
// answers. It is refused with --summary or --reply-to before anything is
// spawned, and for a recipient the roster shows to be a gateway; an
// `invitation:` line closes the confirmation.
func Send(inv Invocation, opts SendOptions) error {
	member := oneLine(opts.Member)
	var recipient string
	switch {
	case member != "" && len(inv.Args) != 0:
		return usage("send takes either <session_id> or --member <who>, not both")
	case member == "" && len(inv.Args) != 1:
		return usage("send takes exactly one <session_id>, or --member <who>; the body travels on stdin or through --body-file")
	case member == "":
		recipient = inv.Args[0]
		if recipient == "" {
			return usage("the recipient session id must not be empty")
		}
	}
	// The plan's name is judged, and sent, in the form the recipient's frame
	// reads it in: sanitised and on one line. A name that is nothing in that
	// form would be confirmed here and be no invitation there.
	invite := oneLine(protocol.Sanitize(opts.Invite))
	if opts.Invite != "" {
		limit := protocol.MaxSummaryChars - utf8.RuneCountInString(frame.InvitationSummaryPrefix)
		switch n := utf8.RuneCountInString(invite); {
		case opts.Summary != "":
			return usage("--invite writes the summary itself: give --invite or --summary, not both")
		case opts.ReplyTo != "":
			return usage("an invitation answers nothing: --invite and --reply-to cannot be combined")
		case invite == "":
			return usage("--invite names the plan, on one line")
		case n > limit:
			return &protocol.Error{
				Code:    protocol.CodeInvalidInput,
				Message: "the plan's name is longer than the summary can carry after \"" + frame.InvitationSummaryPrefix + "\"",
				Details: map[string]string{
					"field": "invite", "reason": "too_long",
					"limit": strconv.Itoa(limit), "actual": strconv.Itoa(n), "unit": "codepoints",
				},
			}
		}
		opts.Summary = frame.InvitationSummaryPrefix + invite
	}
	if n := utf8.RuneCountInString(opts.Summary); n > protocol.MaxSummaryChars {
		return &protocol.Error{
			Code:    protocol.CodeInvalidInput,
			Message: "the summary is longer than the protocol allows",
			Details: map[string]string{
				"field": "summary", "reason": "too_long",
				"limit": strconv.Itoa(protocol.MaxSummaryChars), "actual": strconv.Itoa(n), "unit": "codepoints",
			},
		}
	}
	body, err := inv.readBody(opts.BodyFile)
	if err != nil {
		return err
	}
	if invite != "" && gateway.IsRelayed(protocol.SanitizeBody(body)) {
		return &protocol.Error{
			Code: protocol.CodeInvalidInput,
			Message: "the body opens the way a gateway opens a message it relays (\"Email from \", \"Slack message from \", \"Microsoft Teams message from \", " +
				"\"Message from \" and a quotation mark or \"a webhook caller\"), and the recipient's Brigade would not read " +
				"that as an invitation: begin the body another way",
			Details: map[string]string{"field": "body", "reason": "relayed_opening"},
		}
	}

	if !inv.inSession() {
		return notInSession("send")
	}
	t, err := inv.resolveSession("")
	if err != nil {
		return err
	}
	self := t.selfSessionID()

	var to *protocol.SessionRecord
	// pick is set for --member (card 101): the roster is then not an aid but
	// the one place the recipient can come from, so a roster that cannot be
	// read fails the send instead of letting it go as given.
	var pick *memberPick
	// unresolved is true for a short id that goes to the adapter as it was
	// given. "Short" is "shorter than this session's own id": an adapter's
	// ids are one shape, and nothing else here knows what that shape is.
	unresolved := false
	short := member == "" && utf8.RuneCountInString(recipient) < utf8.RuneCountInString(self)
	within := RosterTimeout
	if member != "" || short {
		within = adapterclient.DefaultTimeout
	}
	list, rosterErr := callWithin(within, func(ctx context.Context) (*adapterclient.ListResult, error) {
		return t.client.ListSessions(ctx, true)
	})
	switch {
	case member != "":
		if rosterErr != nil {
			return memberNeedsRoster(rosterErr)
		}
		p, merr := resolveMember(member, list.Sessions)
		if merr != nil {
			return merr
		}
		pick, to, recipient = &p, &p.session, p.session.SessionID
	case short && isTimeUsedUp(rosterErr):
		// The time is used up, and the short id would be refused anyway.
		return rosterErr
	case rosterErr != nil:
		inv.logger().Debug("send: no roster; the recipient goes as given", log.Err(rosterErr))
		unresolved = short
	default:
		found, ok, rerr := resolveRecipient(recipient, list.Sessions)
		if rerr != nil {
			return rerr
		}
		if ok {
			to, recipient = &found, found.SessionID
		}
	}
	if invite != "" && to != nil && isGatewayHarness(to.Harness) {
		return &protocol.Error{
			Code:    protocol.CodeInvalidInput,
			Message: "a gateway cannot be invited to a plan: it forwards to people or to an outside service, and only a coding session answers an invitation",
			Details: map[string]string{"field": "invite", "reason": "gateway"},
		}
	}

	req := &protocol.SendRequest{
		SenderSessionID:    self,
		RecipientSessionID: recipient,
		Body:               body,
		Summary:            opts.Summary,
		ReplyTo:            opts.ReplyTo,
	}
	req.IdempotencyKey = IdempotencyKey(req, inv.Deps.now())

	resp, err := call(func(ctx context.Context) (*protocol.SendResponse, error) { return t.client.Send(ctx, req) })
	// One retry on `unavailable` (6.4), except when the first attempt spent
	// the whole 20 s: a hung adapter will not answer a second one, and the
	// model's Bash call would block for ~41 s instead of 20 (verifier
	// finding, P3-3).
	if err != nil && isCode(err, protocol.CodeUnavailable) && !isTimeUsedUp(err) {
		inv.Deps.sleep(RetryPause)
		resp, err = call(func(ctx context.Context) (*protocol.SendResponse, error) { return t.client.Send(ctx, req) })
	}
	if err != nil {
		return withRosterUnread(withInboxFull(withRetryAfter(err), func() *protocol.Limits {
			d, derr := call(func(ctx context.Context) (*protocol.DescribeResult, error) { return t.client.Describe(ctx) })
			if derr != nil {
				return nil
			}
			return &d.Limits
		}), unresolved)
	}

	if inv.JSON {
		out := sendResult{SendResponse: *resp, SelfSessionID: self, Note: AcceptedNote}
		out.MessageID = sanitizeID(out.MessageID)
		out.RecipientSessionID = sanitizeID(out.RecipientSessionID)
		if to != nil {
			out.Recipient = &sendRecipient{
				SessionName: protocol.SanitizeName(to.SessionName),
				State:       protocol.SanitizeAttribute(to.State),
				Inbound:     protocol.SanitizeAttribute(to.Inbound),
				Waiting:     waiting(to),
				Note:        RecipientNote,
			}
			if pick != nil {
				out.Recipient.Member = pick.json()
			}
		}
		if invite != "" {
			out.Invitation = &sendInvitation{Plan: invite, OlderPlugin: olderPlugin(to), Unchecked: to == nil, Note: InvitationNote}
		}
		return writeJSON(inv.Out, out)
	}
	line := "accepted: message " + idLine(resp.MessageID) + " to " + idLine(resp.RecipientSessionID)
	if resp.Duplicate {
		line += ", duplicate of an earlier send"
	}
	line += ". " + AcceptedNote
	lines := []string{line}
	if to != nil {
		rl := recipientLine(to)
		if pick != nil {
			rl += pickLine(pick)
		}
		lines = append(lines, rl)
		for _, w := range waiting(to) {
			lines = append(lines, "waiting: "+w)
		}
	}
	if invite != "" {
		lines = append(lines, "invitation: plan \""+invite+"\"; "+InvitationNote)
		if to == nil {
			lines = append(lines, "invitation: "+InvitationUnchecked)
		}
		if v := olderPlugin(to); v != "" {
			lines = append(lines, "invitation: the recipient's plugin reports "+v+", older than "+InvitationSince+
				", the first with plan invitations; it reads this as an ordinary message")
		}
	}
	return writeLines(inv.Out, lines...)
}

// olderPlugin is the Brigade version the roster shows for the recipient
// when that version is a release older than InvitationSince, "" otherwise:
// no roster row, no version reported, a version that is not three numbers
// (a development build), or one new enough. The version is what the
// recipient's harness said about itself, unverified like its name, so this
// is a hint for the sender and never a gate.
func olderPlugin(r *protocol.SessionRecord) string {
	if r == nil || r.BrigadeVersion == nil {
		return ""
	}
	v := attrLine(*r.BrigadeVersion)
	have, ok := releaseNumbers(v)
	if !ok {
		return ""
	}
	since, _ := releaseNumbers(InvitationSince)
	if slices.Compare(have[:], since[:]) < 0 {
		return v
	}
	return ""
}

// releaseNumbers reads a release version, MAJOR.MINOR.PATCH with nothing
// after it. Anything else is not a release this command compares.
func releaseNumbers(v string) (n [3]int, ok bool) {
	parts := strings.Split(v, ".")
	if len(parts) != 3 {
		return n, false
	}
	for i, p := range parts {
		x, err := strconv.Atoi(p)
		if err != nil || x < 0 || strconv.Itoa(x) != p {
			return n, false
		}
		n[i] = x
	}
	return n, true
}

// resolveRecipient finds the session arg addresses in the roster: the
// record whose id is arg byte for byte, else the ONE record whose id, as
// the roster shows it, ends with arg — the SESSION column's
// shortSessionChars characters, or any longer tail. ok is false when no
// record matches, and the caller then sends arg as given: a roster the
// adapter capped can lack a session the adapter still knows, and the
// adapter is the one authority on which ids exist.
//
// A tail that ends more than one id is refused, never guessed: the
// default table hides offline sessions and this read includes them, so
// the second match can be a row the reader never saw. Only ids are
// matched, never names or labels — an id is the adapter's to assign (a
// uuid from the Supabase backend, 16 random bytes from the fs adapter),
// and a name is whatever its owner typed, so a match on it would let any
// member take another's mail by copying a name.
func resolveRecipient(arg string, sessions []protocol.SessionRecord) (found protocol.SessionRecord, ok bool, err error) {
	for i := range sessions {
		if sessions[i].SessionID == arg {
			return sessions[i], true, nil
		}
	}
	if utf8.RuneCountInString(arg) < shortSessionChars {
		return protocol.SessionRecord{}, false, nil
	}
	var matches []protocol.SessionRecord
	for i := range sessions {
		if strings.HasSuffix(idLine(sessions[i].SessionID), arg) {
			matches = append(matches, sessions[i])
		}
	}
	switch len(matches) {
	case 0:
		return protocol.SessionRecord{}, false, nil
	case 1:
		return matches[0], true, nil
	default:
		return protocol.SessionRecord{}, false, ambiguousRecipient(matches)
	}
}

// ambiguousShown is how many matching ids an ambiguous-recipient refusal
// lists before it counts the rest.
const ambiguousShown = 5

// ambiguousRecipient is the invalid_input refusal of a tail that ends more
// than one session id. It lists the ids in full with each session's state,
// which are the adapter's own facts, and no name: a name is its owner's
// text, and in a list of candidates it could forge one. The argument is
// never echoed (4.5.14); the ids come from the roster.
func ambiguousRecipient(matches []protocol.SessionRecord) *protocol.Error {
	shown := make([]string, 0, ambiguousShown)
	for _, m := range matches[:min(len(matches), ambiguousShown)] {
		shown = append(shown, idLine(m.SessionID)+" ("+enumLine(m.State)+")")
	}
	msg := "these characters end " + itoa(len(matches)) + " session ids: " + strings.Join(shown, ", ")
	if more := len(matches) - len(shown); more > 0 {
		msg += " and " + itoa(more) + " more"
	}
	return &protocol.Error{
		Code:    protocol.CodeInvalidInput,
		Message: msg + "; address one by its full session_id",
		Details: map[string]string{"field": "session_id", "reason": "ambiguous", "matches": itoa(len(matches))},
	}
}

// Gateways register under a harness name starting "gateway-": the two
// hosted ones (docs/project-owner/configure/mail-gateway.md,
// docs/project-owner/configure/slack-gateway.md, "gateway-email" and
// "gateway-slack") and the self-hosted webhook gateway
// (docs/project-owner/configure/webhook-gateway.md, "gateway-webhook"). A
// --member message never goes to one: a gateway forwards to people or to
// an outside service, and --member addresses a teammate's session. A
// gateway run under a member's own identity would otherwise often be that
// member's freshest session and take messages meant for their harness.
// The prefix itself is spelled once, in gateway.HarnessPrefix (internal/gateway).

// How a --member argument matched, in the --json `how` member.
const (
	matchedByLabel     = "label"
	matchedByPrincipal = "principal"
)

// isGatewayHarness reports whether a roster row is one of the gateways.
func isGatewayHarness(h string) bool { return gateway.IsHarness(h) }

// memberPick is what --member resolved to (card 101): the session chosen,
// how the argument matched, how many of the member's sessions could have
// received the message, and the others, best first.
type memberPick struct {
	session    protocol.SessionRecord
	how        string
	candidates int
	others     []protocol.SessionRecord
}

// resolveMember picks a member's best session the way the gateways do
// (resolveRecipient in supabase/functions/_shared/gateway.ts, card 99):
// the member is the one whose sessions carry the label `who`, compared
// case-insensitively and whole as the MEMBER column shows it; failing that,
// the one whose principal reference begins with `who` (brackets stripped,
// at least shortPrincipalChars long, as `sessions --member` reads it). A
// label two members share is refused, both named by principal prefix — a
// label is unverified text anyone can pick — and so is a prefix two
// references share. Among the member's sessions the gateways and the ones
// that refuse messages are left out; the rest are ordered active before
// idle before offline, the most recently seen first. The argument is never
// echoed (4.5.14); the refusals carry the roster's own facts.
func resolveMember(who string, sessions []protocol.SessionRecord) (memberPick, error) {
	var mine []protocol.SessionRecord
	for i := range sessions {
		if l := oneLine(protocol.SanitizeLabel(sessions[i].HumanLabel)); l != "" && strings.EqualFold(l, who) {
			mine = append(mine, sessions[i])
		}
	}
	how := matchedByLabel
	prefix := who
	if inner, ok := strings.CutPrefix(prefix, "["); ok && strings.HasSuffix(inner, "]") {
		prefix = strings.TrimSuffix(inner, "]")
	}
	longEnough := utf8.RuneCountInString(prefix) >= shortPrincipalChars
	if len(mine) == 0 && longEnough {
		how = matchedByPrincipal
		for i := range sessions {
			if ref := idLine(sessions[i].PrincipalRef); ref != "" && strings.HasPrefix(ref, prefix) {
				mine = append(mine, sessions[i])
			}
		}
	}
	if len(mine) == 0 {
		msg := "no member has that label, and no principal reference begins with those characters"
		if !longEnough {
			msg = "no member has that label; a principal reference is named by its first " + itoa(shortPrincipalChars) + " characters or more"
		}
		return memberPick{}, &protocol.Error{
			Code:    protocol.CodeNotFound,
			Message: msg,
			Details: map[string]string{"field": "member", "reason": "no_match"},
		}
	}
	var principals []string
	for i := range mine {
		if !slices.Contains(principals, mine[i].PrincipalRef) {
			principals = append(principals, mine[i].PrincipalRef)
		}
	}
	if len(principals) > 1 {
		return memberPick{}, ambiguousMember(how, principals)
	}
	var eligible []protocol.SessionRecord
	for i := range mine {
		if !isGatewayHarness(mine[i].Harness) && mine[i].Inbound != protocol.InboundRefuse {
			eligible = append(eligible, mine[i])
		}
	}
	if len(eligible) == 0 {
		return memberPick{}, &protocol.Error{
			Code:    protocol.CodeNotFound,
			Message: "none of the member's " + itoa(len(mine)) + " sessions can receive a message: the gateways and the sessions that refuse messages are left out",
			Details: map[string]string{"field": "member", "reason": "no_receiving_session", "sessions": itoa(len(mine))},
		}
	}
	slices.SortStableFunc(eligible, func(a, b protocol.SessionRecord) int {
		if r := cmp.Compare(stateRank(a.State), stateRank(b.State)); r != 0 {
			return r
		}
		return b.LastSeenAt.Compare(a.LastSeenAt)
	})
	return memberPick{session: eligible[0], how: how, candidates: len(eligible), others: eligible[1:]}, nil
}

// ambiguousMember is the invalid_input refusal of a label two members
// share, or of a prefix two principal references share. It names the
// members by the roster's own facts — principal prefixes for a label, the
// references in full for a prefix that was not enough — and never the
// argument.
func ambiguousMember(how string, principals []string) *protocol.Error {
	shown := make([]string, 0, ambiguousShown)
	for _, p := range principals[:min(len(principals), ambiguousShown)] {
		if how == matchedByLabel {
			shown = append(shown, shortPrincipal(p))
		} else {
			shown = append(shown, idLine(p))
		}
	}
	var msg string
	if how == matchedByLabel {
		msg = "that label is shared by " + itoa(len(principals)) + " members (a label is unverified text anyone can pick); name one by the first " +
			itoa(shortPrincipalChars) + " characters of their principal reference: " + strings.Join(shown, ", ")
	} else {
		msg = "those characters begin the principal references of " + itoa(len(principals)) + " members: " + strings.Join(shown, ", ")
	}
	if more := len(principals) - len(shown); more > 0 {
		msg += " and " + itoa(more) + " more"
	}
	if how != matchedByLabel {
		msg += "; give more of one"
	}
	return &protocol.Error{
		Code:    protocol.CodeInvalidInput,
		Message: msg,
		Details: map[string]string{"field": "member", "reason": "ambiguous", "matches": itoa(len(principals))},
	}
}

// pickLine is what --member adds to the recipient line (card 101): which
// of the member's sessions was chosen and why, in the roster's terms. The
// order is sessions.go's stateRank, the roster's own "active first".
func pickLine(p *memberPick) string {
	how := "matched by label"
	if p.how == matchedByPrincipal {
		how = "matched by principal reference"
	}
	if p.candidates == 1 {
		return "; the one session of the member that can receive a message, " + how
	}
	shown := make([]string, 0, ambiguousShown)
	for _, o := range p.others[:min(len(p.others), ambiguousShown)] {
		shown = append(shown, shortSession(o.SessionID)+" ("+enumLine(o.State)+")")
	}
	line := "; the best of " + itoa(p.candidates) + " sessions of the member that can receive a message (active before idle before offline, the most recently seen first), " +
		how + "; the others: " + strings.Join(shown, ", ")
	if more := len(p.others) - len(shown); more > 0 {
		line += " and " + itoa(more) + " more"
	}
	return line
}

// json is the --json form of the pick.
func (p *memberPick) json() *sendMember {
	ids := make([]string, 0, len(p.others))
	for _, o := range p.others {
		ids = append(ids, o.SessionID)
	}
	return &sendMember{How: p.how, Candidates: p.candidates, Others: sanitizeIDs(ids), Note: MemberNote}
}

// memberNeedsRoster is the failure of a --member send whose roster read
// failed: the error as it came, with the hint that names the way out.
func memberNeedsRoster(err error) error {
	perr, ok := err.(*protocol.Error) //nolint:errorlint // the adapterclient returns the value itself
	if !ok {
		return &protocol.Error{
			Code:    protocol.CodeUnavailable,
			Message: "the roster could not be read" + MemberRosterHint,
			Details: map[string]string{"field": "member", "roster": "unread"},
		}
	}
	out := *perr
	out.Message = perr.Message + MemberRosterHint
	out.Details = maps.Clone(perr.Details)
	if out.Details == nil {
		out.Details = map[string]string{}
	}
	out.Details["roster"] = "unread"
	return &out
}

// recipientLine is the confirmation's second line: the short id, the state
// and the inbound policy first — the adapter's facts — and the name last,
// marked unverified, so that a name written to look like a state has
// nothing after it to pass for one.
func recipientLine(r *protocol.SessionRecord) string {
	return "recipient: " + shortSession(r.SessionID) + ", " + enumLine(r.State) +
		", inbound " + enumLine(r.Inbound) + ", name \"" + nameLine(r.SessionName) + "\"" + UnverifiedSuffix
}

// waiting lists why a message to r waits on the server instead of being
// read now, nil when r was online and accepting. A message to such a
// session was always `accepted` like any other (C-31; a held or refused
// message is never acknowledged, 4.5.3), and the sender had no way to
// tell.
func waiting(r *protocol.SessionRecord) []string {
	var out []string
	for _, why := range r.Waits() {
		switch why {
		case protocol.SessionStateOffline:
			out = append(out, WaitingOffline)
		case protocol.InboundHold:
			out = append(out, WaitingHold)
		case protocol.InboundRefuse:
			out = append(out, WaitingRefuse)
		}
	}
	return out
}

// withRosterUnread adds RosterUnreadHint to the `not_found` of a short id
// that reached the adapter unresolved: the session may well exist, and "no
// such session" alone would be the wrong thing to tell its sender.
func withRosterUnread(err error, unresolved bool) error {
	perr, ok := err.(*protocol.Error) //nolint:errorlint // the adapterclient returns the value itself
	if !ok || !unresolved || perr.Code != protocol.CodeNotFound {
		return err
	}
	out := *perr
	out.Message = perr.Message + RosterUnreadHint
	out.Details = maps.Clone(perr.Details)
	if out.Details == nil {
		out.Details = map[string]string{}
	}
	out.Details["roster"] = "unread"
	return &out
}

// inSession reports whether CLAUDE_PID is set (config.InSession).
func (inv Invocation) inSession() bool { return config.InSession(inv.Environ) }

// readBody reads the body from the file or from stdin and applies the
// byte-length and UTF-8 rules, reading at most one byte past the cap so
// an oversize body costs bounded memory and is refused, never buffered.
func (inv Invocation) readBody(path string) (string, error) {
	var r io.Reader
	if path != "" {
		f, err := os.Open(path) //nolint:gosec // the model's own body file, named on its own argv (6.4)
		if err != nil {
			return "", &protocol.Error{
				Code:    protocol.CodeInvalidInput,
				Message: "the --body-file could not be opened",
				Details: map[string]string{"field": "body", "reason": "unreadable_file"},
			}
		}
		defer func() { _ = f.Close() }()
		r = f
	} else {
		if inv.In == nil {
			return "", bodyError("empty", 0)
		}
		if inv.Deps.isTerminal(inv.In) {
			return "", usage("the body is read from stdin: use a quoted heredoc (<<'EOF') or --body-file <path>")
		}
		r = inv.In
	}
	data, err := io.ReadAll(io.LimitReader(r, protocol.MaxBodyBytes+1))
	if err != nil {
		return "", &protocol.Error{
			Code:    protocol.CodeInvalidInput,
			Message: "the body could not be read",
			Details: map[string]string{"field": "body", "reason": "read_error"},
		}
	}
	switch {
	case len(data) == 0:
		return "", bodyError("empty", 0)
	case len(data) > protocol.MaxBodyBytes:
		return "", bodyError("too_long", len(data))
	case !utf8.Valid(data):
		return "", bodyError("not_utf8", len(data))
	}
	return string(data), nil
}

// bodyError is the invalid_input failure of a body rule (4.3.1 details).
func bodyError(reason string, actual int) *protocol.Error {
	msg := map[string]string{
		"empty":    "the body is empty; put the message text on stdin or in --body-file",
		"too_long": "the body is longer than the protocol allows",
		"not_utf8": "the body is not valid UTF-8",
	}[reason]
	details := map[string]string{"field": "body", "reason": reason, "limit": strconv.Itoa(protocol.MaxBodyBytes), "unit": "bytes"}
	if reason != "empty" {
		// An oversize body was read only one byte past the cap: the actual
		// size reported is the cap plus one, which is what was measured.
		details["actual"] = strconv.Itoa(actual)
	} else {
		details["actual"] = "0"
	}
	return &protocol.Error{Code: protocol.CodeInvalidInput, Message: msg, Details: details}
}

// IdempotencyKey derives the key of the send req makes at now: D11's key
// as ADR 0013 has it since work item 392, over the message it answers and
// its summary as well as its sender, recipient and body. Stable within a
// minute, different across minutes. The derivation lives in
// internal/harness/digest, whose producer sends with the same key (card
// 162).
func IdempotencyKey(req *protocol.SendRequest, now time.Time) string {
	return digest.IdempotencyKey(req, now)
}

// inboxFullRetryMS is the shortest wait that withInboxFull names.
const inboxFullRetryMS = 60_000

// withInboxFull says of a message that was refused because too many wait unread
// at the recipient what that means and what to do (work item 730). A message
// waits there until the session's model has it, which in a long turn can take a
// while, so a number of seconds alone would send the caller round in circles.
func withInboxFull(err error, limits func() *protocol.Limits) error {
	perr, ok := err.(*protocol.Error) //nolint:errorlint // as in withRetryAfter
	if !ok || perr.Code != protocol.CodeRateLimited {
		return err
	}
	var most func(*protocol.Limits) int
	var whose string
	switch perr.Details["reason"] {
	case "sender_quota_for_recipient":
		most, whose = func(l *protocol.Limits) int { return l.MaxUnackedPerSenderRecipient }, "of your messages"
	case "recipient_inbox_full":
		most, whose = func(l *protocol.Limits) int { return l.MaxUnackedPerRecipient }, "messages, yours and others',"
	default:
		return err
	}
	many := "As many " + whose
	if l := limits(); l != nil && most(l) > 0 {
		many = strconv.Itoa(most(l)) + " " + whose
	}
	out := *perr
	// A program that goes by the number shall not ask every few seconds either.
	out.RetryAfterMS = max(out.RetryAfterMS, inboxFullRetryMS)
	out.Message = many + " wait unread at that session, the most that may wait there; this one was not sent. " +
		"Nothing is lost: send it again when the session has taken them, which it does when its turn ends, or when it runs again"
	return &out
}

// withRetryAfter appends "retry after <n> s" to a rate_limited failure so
// the human line carries it; the --json envelope carries retry_after_ms
// already.
func withRetryAfter(err error) error {
	perr, ok := err.(*protocol.Error) //nolint:errorlint // the adapterclient returns the value itself
	if !ok || perr.Code != protocol.CodeRateLimited || perr.RetryAfterMS <= 0 {
		return err
	}
	secs := (perr.RetryAfterMS + 999) / 1000
	out := *perr
	out.Message = perr.Message + "; retry after " + strconv.Itoa(secs) + " s"
	return &out
}
