package watch

import (
	"log/slog"

	adlog "github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/harness/endedunread"
	"github.com/appshapes/brigade/internal/protocol"
)

// endedUnread takes what the backend says of this member's messages that
// ended unread (4.4.9): what a prompt has shown since is acknowledged, and the
// rest is the list the next prompt shows from. The event comes with every
// drain while any is left, so an acknowledgement that was lost is sent again.
func (w *watcher) endedUnread(messages []protocol.EndedUnread) {
	dir := w.rc.env.StateDir
	left := make([]protocol.EndedUnread, 0, len(messages))
	for i := range messages {
		if endedunread.Shown(dir, messages[i].MessageID) {
			w.injector.queueAck(messages[i].MessageID)
			continue
		}
		left = append(left, messages[i])
	}
	if err := endedunread.Write(dir, w.rc.env.ClaudePID, left); err != nil {
		w.log.Warn("the messages that ended unread were not written down", adlog.Err(err))
		return
	}
	endedunread.Prune(dir, w.deps.Clock())
	w.log.Debug("messages that ended unread", slog.Int("shown", len(messages)-len(left)), slog.Int("left", len(left)))
}
