//go:build !windows

package watch_test

import (
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/harness/endedunread"
	"github.com/appshapes/brigade/internal/protocol"
	"github.com/appshapes/brigade/internal/testutil"
	"github.com/appshapes/brigade/internal/testutil/fakeadapter"
)

// TestTheWatcherAcknowledgesWhatAPromptHasShown: of the messages that ended
// unread, one that a prompt has shown is acknowledged, and one that none has
// is written down for the next prompt (work item 731).
func TestTheWatcherAcknowledgesWhatAPromptHasShown(t *testing.T) {
	t.Parallel()
	fx := newFixture(t, fixtureOptions{})
	ended := func(id string) protocol.EndedUnread {
		return protocol.EndedUnread{
			MessageID: id, SenderSessionID: "sender", RecipientSessionID: "recipient",
			CreatedAt: time.Date(2026, 12, 21, 14, 2, 0, 0, time.UTC),
		}
	}
	// A prompt of another session on this machine has shown the first one.
	const other = 1
	if err := endedunread.Write(fx.dirs.BrigadeState, other, "another", []protocol.EndedUnread{ended("shown")}); err != nil {
		t.Fatal(err)
	}
	if shown, err := endedunread.Take(fx.dirs.BrigadeState, other, "another"); err != nil || len(shown) != 1 {
		t.Fatalf("shown: %v %v", shown, err)
	}
	fx.useFake(fakeadapter.Script{Describe: describeWith("message.watch.stdin_commands"), Watch: &fakeadapter.WatchScript{Lines: []fakeadapter.WatchLine{readyLine(t), {
		Raw: rawLine(t, &protocol.WatchEndedUnread{
			Event: protocol.EventEndedUnread, Messages: []protocol.EndedUnread{ended("shown"), ended("not shown")},
		}),
	}}}})
	fx.writeMap()
	r := fx.start(fx.deps())
	fx.waitLog("ack sent", map[string]any{"ids": 1})
	var left []protocol.EndedUnread
	testutil.Eventually(t, waitShort, pollEvery, func() bool {
		left, _ = endedunread.Take(fx.dirs.BrigadeState, fx.claudePID, fx.sessionID)
		return len(left) > 0
	})
	if len(left) != 1 || left[0].MessageID != "not shown" {
		t.Errorf("the next prompt is left with %v", left)
	}
	if code := r.stopAndWait(); code != 0 {
		t.Errorf("exit %d", code)
	}
}
