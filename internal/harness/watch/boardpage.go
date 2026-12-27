package watch

import (
	"log/slog"
	"sync"
	"time"

	adlog "github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/harness/commands"
)

// boardPage writes the board's page again at the watcher's heartbeat when
// the board changed since it was written (work item 501, ADR 0047). It
// runs beside the heartbeat, never on the command writer, one call at a
// time and at most once per heartbeat interval, so a slow write never
// holds a lease renewal. It opens nothing, sends nothing and prints
// nothing; a failure leaves the old page whole, never stops the watcher,
// and is logged once, again only when its reason changes.
type boardPage struct {
	stateDir, folder, team string
	refresh                func(stateDir, folder, team string, now time.Time) (bool, error)

	mu      sync.Mutex
	running bool
	last    time.Time
	failed  string
}

// newBoardPage is the page of the board in folder, or nil for a team with
// no board: then nothing is checked at all.
func newBoardPage(stateDir, folder, team string) *boardPage {
	if folder == "" || stateDir == "" {
		return nil
	}
	return &boardPage{stateDir: stateDir, folder: folder, team: team, refresh: commands.RefreshBoardPage}
}

// due starts a check unless one runs or the last began less than half of
// every ago: heartbeats come about once an interval, a little early or late,
// and a full interval would skip every second one. It returns at once; done, when not nil, is called when a check it
// started has ended (for the tests).
func (p *boardPage) due(now time.Time, every time.Duration, log *slog.Logger, done func()) bool {
	if p == nil {
		return false
	}
	p.mu.Lock()
	if p.running || (!p.last.IsZero() && now.Sub(p.last) < every/2) {
		p.mu.Unlock()
		return false
	}
	p.running, p.last = true, now
	p.mu.Unlock()
	go func() {
		wrote, err := p.refresh(p.stateDir, p.folder, p.team, now)
		p.mu.Lock()
		p.running = false
		switch {
		case err != nil:
			if reason := err.Error(); reason != p.failed {
				p.failed = reason
				log.Warn("the board's page was not written again; the old one stands", adlog.Err(err))
			}
		default:
			p.failed = ""
			if wrote {
				log.Debug("the board's page was written again")
			}
		}
		p.mu.Unlock()
		if done != nil {
			done()
		}
	}()
	return true
}
