package hook

import (
	"fmt"
	"strings"

	"github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/harness/endedunread"
	"github.com/appshapes/brigade/internal/harness/sessionmap"
	"github.com/appshapes/brigade/internal/protocol"
)

// endedUnreadNamed is how many messages the line names; the rest are a number.
const endedUnreadNamed = 3

// endedUnread says once, in one line, which messages of this session's, or of
// another session of this user's that is off by now, nobody read in the time
// the server keeps an unread one (work item 731). A host that shows the model
// nothing a prompt hook prints says it at its Stop (stopEndedUnread).
func (r *run) endedUnread(f facts, m *sessionmap.ByPID) {
	if f.host.DiscardsPromptOutput() {
		return
	}
	ended := r.takeEndedUnread(f, m)
	line := endedUnreadLine(ended, m.BrigadeSessionID)
	switch {
	case line == "":
	case r.fits(line):
		r.say(line)
	default:
		endedunread.PutBack(f.stateDir, ended)
	}
}

// stopEndedUnread is that line for a host that discards what a prompt hook
// prints: the Stop hook's answer carries it, as it carries the doing line, and
// under the same gates, since it costs a turn there (stopDoingReminder).
func (r *run) stopEndedUnread(f facts, in input, m *sessionmap.ByPID) string {
	if !f.host.DiscardsPromptOutput() || in.stopActive() || m.InboundRequest != "" ||
		(in.StopReason != "" && in.StopReason != "end_turn") {
		return ""
	}
	return endedUnreadLine(r.takeEndedUnread(f, m), m.BrigadeSessionID)
}

// takeEndedUnread is what is left to say, marked as shown. A session with
// nobody at it takes nothing: another one of the user's says it.
func (r *run) takeEndedUnread(f facts, m *sessionmap.ByPID) []protocol.EndedUnread {
	if m.NonInteractive || f.entrypoint == entrypointSDK {
		return nil
	}
	ended, err := endedunread.Take(f.stateDir, f.pid, m.BrigadeSessionID)
	if err != nil {
		r.log.Warn("the messages that ended unread are not readable", log.Err(err))
	}
	return ended
}

// endedUnreadLine is that line; empty for no messages. The names and labels in
// it are text that other people wrote.
func endedUnreadLine(ended []protocol.EndedUnread, self string) string {
	if len(ended) == 0 {
		return ""
	}
	named := make([]string, 0, endedUnreadNamed)
	for i := range ended[:min(len(ended), endedUnreadNamed)] {
		e := &ended[i]
		to := quotedName(e.RecipientSessionName, e.RecipientSessionID)
		if e.RecipientHumanLabel != "" {
			to += " of " + oneLine(e.RecipientHumanLabel, 80)
		}
		from := ""
		if e.SenderSessionID != self {
			from = ", from your user's session " + quotedName(e.SenderSessionName, e.SenderSessionID)
		}
		named = append(named, fmt.Sprintf("%s to %s%s, sent %s", oneLine(e.MessageID, 64), to, from, e.CreatedAt.UTC().Format("2006-01-02 15:04 UTC")))
	}
	what, them := "1 message was", "it"
	if len(ended) > 1 {
		what, them = fmt.Sprintf("%d messages were", len(ended)), "them"
	}
	line := "Brigade: " + what + " never read and ended after 7 days: " + strings.Join(named, "; ")
	if more := len(ended) - len(named); more > 0 {
		line += fmt.Sprintf("; and %d more", more)
	}
	return line + ". Tell your user, and send " + them + " again only if it still matters."
}

// quotedName is a session's name in quotes, or its id when it has none.
func quotedName(name, id string) string {
	if name = oneLine(name, 80); name != "" {
		return `"` + strings.ReplaceAll(name, `"`, "'") + `"`
	}
	return oneLine(id, 64)
}
