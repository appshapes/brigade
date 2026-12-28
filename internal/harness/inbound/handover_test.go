//go:build !windows

package inbound

import (
	"fmt"
	"os"
	"path/filepath"
	"slices"
	"testing"
	"testing/synctest"
	"time"

	"github.com/appshapes/brigade/internal/harness/frame"
)

// These are the ways of a message on a host whose record says what its model
// was given (handover.go, work item 730), each on the bubble's fake clock. The
// record itself is the test: it says Queued, Held, Left and Read.

// a session is a pipeline with a record and what its host was handed.
type recorded struct {
	p     *Pipeline
	given []string
	acks  []string
}

func newRecorded(t *testing.T, over OverStore, seen SeenStore) *recorded {
	t.Helper()
	return &recorded{p: newPipeline(t, Config{Record: true, Wrap: true, Over: over, Seen: seen})}
}

// drain hands over whatever may be handed over.
func (r *recorded) drain() {
	r.acks = append(r.acks, r.p.Drain(func(it Item) error { r.given = append(r.given, it.MessageID); return nil })...)
}

func (r *recorded) decided(ds ...Decision) {
	for _, d := range ds {
		if d.Ack {
			r.acks = append(r.acks, d.MessageID)
		}
	}
}

// passes looks at a record that says nothing new, once a second for d.
func (r *recorded) passes(d time.Duration, state RecordState) {
	for range int(d / time.Second) {
		time.Sleep(time.Second)
		r.decided(r.p.Overdue(state)...)
		r.p.Keep()
		r.drain()
	}
}

func (r *recorded) want(t *testing.T, given, acks []string) {
	t.Helper()
	if !slices.Equal(r.given, given) || !slices.Equal(r.acks, acks) {
		t.Fatalf("handed over %q and acknowledged %q, want %q and %q", r.given, r.acks, given, acks)
	}
}

func TestAMessageIsAcknowledgedOnlyWhenTheRecordShowsIt(t *testing.T) {
	t.Parallel()
	synctest.Test(t, func(t *testing.T) {
		seen := &MemorySeenStore{}
		r := newRecorded(t, nil, seen)
		r.p.Offer(msg("m1", senderA, "one"))
		r.drain()
		r.p.Queued("m1")
		// A long turn: it waits with the host for an hour, and once is enough.
		r.passes(time.Hour, RecordThere)
		if d := r.p.Offer(msg("m1", senderA, "one")); d.Outcome != OutcomePending || d.Ack {
			t.Errorf("a redelivery while it waits: %+v", d)
		}
		r.want(t, []string{"m1"}, nil)
		if ids := seen.IDs(); len(ids) != 0 {
			t.Errorf("remembered as read before it was: %q", ids)
		}
		r.p.Left("m1")
		r.decided(r.p.Read("m1"))
		r.p.Keep()
		r.passes(time.Minute, RecordThere)
		r.want(t, []string{"m1"}, []string{"m1"})
		if d := r.p.Offer(msg("m1", senderA, "one")); d.Outcome != OutcomeDuplicate || !d.Ack {
			t.Errorf("a redelivery after it was read: %+v", d)
		}
		if n := r.p.Outstanding(); n != 0 || r.p.Taking() != TakingAll {
			t.Errorf("%d outstanding, taking %q", n, r.p.Taking())
		}
	})
}

func TestABurstNeverHasMoreWithTheHostThanItKeeps(t *testing.T) {
	t.Parallel()
	synctest.Test(t, func(t *testing.T) {
		r := newRecorded(t, nil, nil)
		var all []string
		for i := range 50 {
			id := fmt.Sprintf("m%02d", i)
			all = append(all, id)
			r.p.Offer(msg(id, fmt.Sprintf("sender-%d", i%10), id))
		}
		r.drain()
		if len(r.given) != HandOverWindow {
			t.Fatalf("%d handed over at once, want %d", len(r.given), HandOverWindow)
		}
		for i := 0; len(r.acks) < 50 && i < 200; i++ {
			for _, id := range slices.Clone(r.given) {
				r.p.Queued(id)
			}
			r.decided(r.p.Read(r.given[len(r.acks)]))
			r.drain()
			if n := r.p.Outstanding(); n > HandOverWindow {
				t.Fatalf("%d with the host", n)
			}
		}
		r.want(t, all, all)
	})
}

// The host dropped two for want of room: they come again when there is room, in
// front of what came later, and the session is not said to refuse.
func TestAMessageThatTheHostDroppedIsHandedOverAgain(t *testing.T) {
	t.Parallel()
	synctest.Test(t, func(t *testing.T) {
		r := newRecorded(t, nil, nil)
		for _, id := range []string{"m1", "m2", "m3"} {
			r.p.Offer(msg(id, senderA, id))
		}
		r.drain()
		r.p.Queued("m1")
		r.passes(9*time.Second, RecordThere)
		r.want(t, []string{"m1", "m2", "m3"}, nil)
		r.p.Offer(msg("m4", senderA, "m4"))
		r.drain()
		r.passes(2*time.Second, RecordThere)
		if r.p.Taking() != TakingAll {
			t.Errorf("taking %q while a message waits with the host", r.p.Taking())
		}
		r.p.Queued("m4")
		r.passes(5*time.Second, RecordThere)
		if want := []string{"m1", "m2", "m3", "m4", "m2", "m3"}; !slices.Equal(r.given, want) {
			t.Fatalf("handed over %q, want %q", r.given, want)
		}
	})
}

// The host takes nothing: teammates are told, and it is asked again ever more
// rarely, one message a few times at most, until one is taken.
func TestAHostThatTakesNothingIsAskedRarelyAndSaidToRefuse(t *testing.T) {
	t.Parallel()
	synctest.Test(t, func(t *testing.T) {
		r := newRecorded(t, nil, nil)
		r.p.Offer(msg("m1", senderA, "one"))
		r.drain()
		r.passes(12*time.Second, RecordThere)
		if r.p.Taking() != TakingNone {
			t.Fatalf("taking %q, want %q", r.p.Taking(), TakingNone)
		}
		r.passes(24*time.Hour, RecordThere)
		if len(r.given) != HandOverTries || len(r.acks) != 0 {
			t.Fatalf("handed over %d times and acknowledged %q in a day, want %d and none", len(r.given), r.acks, HandOverTries)
		}
		// The setting is changed: the next message shows it, and the first
		// comes too.
		r.p.Offer(msg("m2", senderA, "two"))
		r.passes(time.Second, RecordThere)
		r.p.Queued("m2")
		r.decided(r.p.Read("m2"))
		if r.p.Taking() != TakingAll {
			t.Errorf("taking %q after a message was read", r.p.Taking())
		}
		r.passes(12*time.Second, RecordThere)
		if r.given[len(r.given)-1] != "m1" {
			t.Fatalf("handed over last: %q, want the message that waited", r.given[len(r.given)-1])
		}
		r.decided(r.p.Read("m1"))
		if !slices.Equal(r.acks, []string{"m2", "m1"}) {
			t.Errorf("acknowledged %q", r.acks)
		}
	})
}

// The host holds it for its user: never a second time, or it is read twice when
// the user lets it through.
func TestAHeldMessageIsNotHandedOverAgain(t *testing.T) {
	t.Parallel()
	synctest.Test(t, func(t *testing.T) {
		r := newRecorded(t, nil, nil)
		r.p.Offer(msg("m1", senderA, "one"))
		r.drain()
		r.p.Held("m1")
		r.passes(24*time.Hour, RecordThere)
		if r.p.Taking() != TakingHeld {
			t.Errorf("taking %q, want %q", r.p.Taking(), TakingHeld)
		}
		r.want(t, []string{"m1"}, nil)
		r.p.Queued("m1")
		r.decided(r.p.Read("m1"))
		r.want(t, []string{"m1"}, []string{"m1"})
		if r.p.Taking() != TakingAll {
			t.Errorf("taking %q after it was let through", r.p.Taking())
		}
	})
}

// The record is late: the message is on its way a second time, and is not sent.
func TestARecordThatIsLateStopsTheSecondHandOver(t *testing.T) {
	t.Parallel()
	for _, late := range []string{"queued", "read"} {
		t.Run(late, func(t *testing.T) {
			t.Parallel()
			synctest.Test(t, func(t *testing.T) {
				r := newRecorded(t, nil, nil)
				r.p.Offer(msg("m1", senderA, "one"))
				r.drain()
				r.passes(11*time.Second, RecordThere) // back in the queue, in the pause
				if late == "queued" {
					r.p.Queued("m1")
					r.passes(time.Hour, RecordThere)
				}
				r.decided(r.p.Read("m1"))
				r.passes(time.Hour, RecordThere)
				r.want(t, []string{"m1"}, []string{"m1"})
			})
		})
	}
}

func TestWithoutARecordAHandOverCounts(t *testing.T) {
	t.Parallel()
	synctest.Test(t, func(t *testing.T) {
		r := newRecorded(t, nil, nil)
		r.p.Offer(msg("m1", senderA, "one"))
		r.drain()
		// Nobody has typed yet, so there is no record: nothing is known.
		r.passes(time.Hour, RecordNotYet)
		r.want(t, []string{"m1"}, nil)
		if r.p.Taking() != TakingNone {
			t.Errorf("taking %q", r.p.Taking())
		}
		// Its model has worked and there is none: this session keeps none.
		r.passes(time.Second, RecordNone)
		r.want(t, []string{"m1"}, []string{"m1"})
	})
}

// The watcher is replaced (/reload-plugins): the same process has the message.
// Another process has it no more.
func TestWhatIsHandedOverOutlivesTheWatcherButNotTheProcess(t *testing.T) {
	t.Parallel()
	path := filepath.Join(t.TempDir(), "over", "one.json")
	m1, m2 := msg("m1", senderA, "one"), msg("m2", senderA, "two")
	first := newRecorded(t, FileOverStore{Path: path, Process: "7 start"}, nil)
	first.p.Offer(m1)
	first.p.Offer(m2)
	first.drain()
	first.p.Queued("m1")
	first.p.Keep()
	for process, given := range map[string][]string{"7 start": nil, "7 later": {"m1", "m2"}} {
		next := newRecorded(t, FileOverStore{Path: path, Process: process}, nil)
		next.p.Read("m0") // from the first look at the record
		if d := next.p.Offer(msg("m0", senderA, "zero")); !d.Ack {
			t.Errorf("%s: what the record shows from before is not a duplicate: %+v", process, d)
		}
		next.p.Offer(m1)
		next.p.Offer(m2)
		next.drain()
		if !slices.Equal(next.given, given) {
			t.Errorf("%s: handed over %q, want %q", process, next.given, given)
		}
	}
}

// What an earlier watcher handed over and the host dropped is handed over again
// once the server has delivered it to this one.
func TestADropBeforeTheWatcherWasReplacedIsMadeGood(t *testing.T) {
	t.Parallel()
	path := filepath.Join(t.TempDir(), "one.json")
	first := newRecorded(t, FileOverStore{Path: path, Process: "7"}, nil)
	first.p.Offer(msg("m1", senderA, "one"))
	first.drain()
	first.p.Keep()
	synctest.Test(t, func(t *testing.T) {
		next := newRecorded(t, nil, nil)
		next.p.cfg.Over = FileOverStore{Path: path, Process: "7"}
		next.p.loadOver()
		next.p.cfg.Over = nil
		next.passes(time.Minute, RecordThere)
		next.want(t, nil, nil)
		next.p.Offer(msg("m1", senderA, "one"))
		next.passes(2*time.Minute, RecordThere)
		if len(next.given) == 0 || next.given[0] != "m1" {
			t.Fatalf("handed over %q", next.given)
		}
	})
}

func TestAnAnswerOfTheBoardIsToldWhenTheRecordShowsIt(t *testing.T) {
	t.Parallel()
	synctest.Test(t, func(t *testing.T) {
		r := newRecorded(t, nil, nil)
		var told []error
		r.p.Tell(frame.BoardAnswer{Version: "3ea79cd7", Body: "yes"}, func(err error) { told = append(told, err) })
		id := frame.AnswerIDPrefix + "3ea79cd7"
		r.drain()
		r.passes(80*time.Second, RecordThere)
		if want := []string{id, id}; !slices.Equal(r.given, want) || len(told) != 0 {
			t.Fatalf("handed over %q and told %v before it was read", r.given, told)
		}
		r.decided(r.p.Read(id))
		r.p.Keep()
		r.passes(time.Hour, RecordThere)
		if len(told) != 1 || told[0] != nil || len(r.given) != 2 || len(r.acks) != 0 {
			t.Errorf("told %v, handed over %d times, acknowledged %q", told, len(r.given), r.acks)
		}
	})
}

func TestTheFileOfHandOversIsReadStrictly(t *testing.T) {
	t.Parallel()
	path := filepath.Join(t.TempDir(), "state", "one.json")
	s := FileOverStore{Path: path, Process: "7"}
	if got, err := s.Load(); err != nil || got != nil {
		t.Fatalf("a missing file: %v, %v", got, err)
	}
	at := time.Date(2026, 12, 28, 12, 0, 0, 0, time.UTC)
	long := string(make([]byte, MaxMessageIDBytes+1))
	if err := s.Save([]OverRecord{{MessageID: "m1", Stage: "queued", At: at}, {MessageID: long}, {}}); err != nil {
		t.Fatal(err)
	}
	if got, err := s.Load(); err != nil || len(got) != 1 || got[0] != (OverRecord{MessageID: "m1", Stage: "queued", At: at}) {
		t.Fatalf("read back %+v, %v", got, err)
	}
	for name, data := range map[string]string{"not JSON": "{", "another version": `{"version":2,"process":"7","messages":[{"message_id":"m1"}]}`} {
		writePrivate(t, path, data)
		if got, err := s.Load(); err == nil || got != nil {
			t.Errorf("%s: %v, %v", name, got, err)
		}
	}
}

func writePrivate(t *testing.T, path, data string) {
	t.Helper()
	if err := os.WriteFile(path, []byte(data), 0o600); err != nil {
		t.Fatal(err)
	}
}
