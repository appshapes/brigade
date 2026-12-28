package watch

import (
	"log/slog"
	"path/filepath"

	adlog "github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/inbound"
)

// followedSink is a delivery into a sink file (card 88): the watcher appends
// each frame to a file under the session's inbox directory. The hook names the
// file (`--sink`), so everything here is the plain form: an append to a file
// that grows. As it stands it is Antigravity CLI's (config.DeliverNextCall,
// work item 532), whose own hook reads the file at the next model call
// (inbound.DrainNew).
type followedSink struct{ socket }

// monitoredSink is Muse Code's (config.DeliverFollowedSink): the same file,
// which the model's monitor follows with `brigade inbox follow`. The follower
// reads the newest file alone and keeps no note of what it printed, so the
// watcher puts what an ended one left unread at the head of its own (work item
// 733, ADR 0104): Muse's journal says which messages went to the model.
type monitoredSink struct{ followedSink }

func (monitoredSink) prepare(w *watcher) {
	if filepath.Dir(w.rc.sink) != inbound.SinkDir(w.rc.env.StateDir, w.sessionID) {
		return
	}
	now := w.state.snapshot()
	if !w.carried && now.inbound == string(config.InboundAccept) {
		n, err := inbound.CarryOver(w.rc.sink, now.nativeID, w.museGiven)
		if err != nil {
			w.log.Warn("what an earlier watcher left unread was not carried over; it is tried again", adlog.Err(err))
			return
		}
		w.carried, w.conversation = true, now.nativeID
		if n > 0 {
			w.log.Info("what an earlier watcher left unread was carried over", slog.Int("messages", n))
		}
		return
	}
	if w.conversation == now.nativeID {
		return
	}
	// A session that holds or refuses is given nothing, also of what waited
	// before: that comes when it accepts again.
	if !w.carried {
		if err := inbound.HideOldSinks(w.rc.sink); err != nil {
			w.log.Warn("sink file not created", adlog.Err(err))
			return
		}
	}
	if err := inbound.NoteConversation(w.rc.sink, now.nativeID); err != nil {
		w.log.Warn("the sink's conversation was not written down", adlog.Err(err))
		return
	}
	w.conversation = now.nativeID
}

// ready writes down a conversation that began since (/clear) before its first
// message is written.
func (m monitoredSink) ready(w *watcher) error {
	m.prepare(w)
	return nil
}
