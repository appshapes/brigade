//go:build !windows

package inbound

import (
	"fmt"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"testing"
	"testing/synctest"
	"time"

	"github.com/appshapes/brigade/internal/harness/frame"
	"github.com/appshapes/brigade/internal/harness/policy"
)

// These are the ways of a message on a host whose record says what its model
// was given (handover.go, work item 730), each on the bubble's fake clock. The
// record itself is the test: it says Queued, Held, Left and Read.

// a session is a pipeline with a record and what its host was handed.
type recorded struct {
	p     *Pipeline
	given []string
	acks  []string
	// still says that the record does not grow.
	still bool
}

func newRecorded(t *testing.T, over OverStore, seen SeenStore) *recorded {
	t.Helper()
	return &recorded{p: newPipeline(t, Config{Record: true, Wrap: true, Over: over, Seen: seen})}
}

// drain hands over whatever may be handed over.
func (r *recorded) drain() {
	defer r.p.Keep()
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
		r.decided(r.p.Overdue(state, !r.still)...)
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
		r.p.Queued("m1", time.Now())
		// A long turn: it waits with the host for an hour, and once is enough.
		r.passes(time.Hour, RecordThere)
		if d := r.p.Offer(msg("m1", senderA, "one")); d.Outcome != OutcomePending || d.Ack {
			t.Errorf("a redelivery while it waits: %+v", d)
		}
		r.want(t, []string{"m1"}, nil)
		if ids := seen.IDs(); len(ids) != 0 {
			t.Errorf("remembered as read before it was: %q", ids)
		}
		r.p.Left("m1", time.Now())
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
				r.p.Queued(id, time.Now())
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
		r.p.Queued("m1", time.Now())
		r.passes(9*time.Second, RecordThere)
		r.want(t, []string{"m1", "m2", "m3"}, nil)
		r.p.Offer(msg("m4", senderA, "m4"))
		r.drain()
		r.passes(2*time.Second, RecordThere)
		if r.p.Taking() != TakingAll {
			t.Errorf("taking %q while a message waits with the host", r.p.Taking())
		}
		r.p.Queued("m4", time.Now())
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
		r.p.Queued("m2", time.Now())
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
		r.p.Held("m1", time.Now())
		r.passes(24*time.Hour, RecordThere)
		if r.p.Taking() != TakingHeld {
			t.Errorf("taking %q, want %q", r.p.Taking(), TakingHeld)
		}
		r.want(t, []string{"m1"}, nil)
		r.p.Queued("m1", time.Now())
		r.decided(r.p.Read("m1"))
		r.want(t, []string{"m1"}, []string{"m1"})
		if r.p.Taking() != TakingAll {
			t.Errorf("taking %q after it was let through", r.p.Taking())
		}
	})
}

// A held message that was released and handed over is with the host. That the
// server has let go of it by then takes nothing back: the record still settles
// it, and it is off the held list then.
func TestForgetLeavesWhatIsHandedOver(t *testing.T) {
	t.Parallel()
	synctest.Test(t, func(t *testing.T) {
		store := &MemoryPendingStore{}
		r := &recorded{p: newPipeline(t, Config{Record: true, Policy: policy.Hold, SessionID: holdSession, Pending: store})}
		r.p.Offer(msg("m1", senderA, "one"))
		r.p.Offer(msg("m2", senderA, "two"))
		r.p.Release([]string{"m1"})
		r.drain()
		r.want(t, []string{"m1"}, nil)
		if n := r.p.Forget([]string{"m1", "m2"}); n != 1 {
			t.Fatalf("took %d off the list, want m2 alone", n)
		}
		time.Sleep(time.Second)
		r.decided(r.p.Read("m1"))
		r.want(t, []string{"m1"}, []string{"m1"})
		if left := r.p.Pending(); len(left) != 0 {
			t.Fatalf("still held: %+v", left)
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
					r.p.Queued("m1", time.Now())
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
	first.p.Queued("m1", time.Now())
	first.p.Keep()
	// In this order: the later process writes the file as its own.
	for _, tc := range []struct {
		process string
		given   []string
	}{{"7 start", nil}, {"7 later", []string{"m1", "m2"}}} {
		process, given := tc.process, tc.given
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
		r.p.Tell(frame.BoardAnswer{Ask: "d-1", Version: "3ea79cd7", Body: "yes"}, func(err error) { told = append(told, err) })
		id := "board-d-1-3ea79cd7"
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

// The record of a session that was killed and runs again still says that the
// message waits, or is held: in a queue that is gone. Its new process has the
// message to be given.
func TestALineFromBeforeTheHandOverIsNoneOfIts(t *testing.T) {
	t.Parallel()
	for name, say := range map[string]func(*Pipeline, time.Time){
		"queued": func(p *Pipeline, at time.Time) { p.Queued("m1", at) },
		"held":   func(p *Pipeline, at time.Time) { p.Held("m1", at) },
		"left":   func(p *Pipeline, at time.Time) { p.Left("m1", at) },
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			synctest.Test(t, func(t *testing.T) {
				r := newRecorded(t, nil, nil)
				before := time.Now()
				time.Sleep(time.Minute)
				r.p.Offer(msg("m1", senderA, "one"))
				say(r.p, before)
				say(r.p, time.Time{}) // a line that does not say when
				r.drain()
				say(r.p, before)
				if r.p.Taking() != TakingAll {
					t.Errorf("taking %q", r.p.Taking())
				}
				r.passes(20*time.Second, RecordThere)
				if len(r.given) != 1 || r.p.Taking() != TakingNone {
					t.Fatalf("handed over %d times, taking %q: the old line counted", len(r.given), r.p.Taking())
				}
				say(r.p, time.Now())
				r.decided(r.p.Read("m1"))
				r.passes(time.Hour, RecordThere)
				r.want(t, []string{"m1"}, []string{"m1"})
			})
		})
	}
}

// Thirty that the host never takes do not stand in the way of the next.
func TestMessagesThatWereTriedOftenEnoughTakeNoPlace(t *testing.T) {
	t.Parallel()
	synctest.Test(t, func(t *testing.T) {
		r := newRecorded(t, nil, nil)
		for i := range HandOverWindow {
			r.p.Offer(msg(fmt.Sprintf("m%02d", i), fmt.Sprintf("sender-%d", i%10), strconv.Itoa(i)))
		}
		r.drain()
		r.passes(2*time.Hour, RecordThere)
		if want := HandOverWindow * HandOverTries; len(r.given) != want {
			t.Fatalf("handed over %d times, want %d", len(r.given), want)
		}
		r.p.Offer(msg("new", senderB, "new"))
		r.passes(11*time.Minute, RecordThere)
		if r.given[len(r.given)-1] != "new" {
			t.Fatal("a new message is never handed over")
		}
		r.p.Queued("new", time.Now())
		r.given = nil
		r.drain()
		if len(r.given) != 0 {
			t.Errorf("%d went out before the look was through with the record", len(r.given))
		}
		r.passes(time.Second, RecordThere)
		if len(r.given) != HandOverWindow-1 {
			t.Errorf("%d of the others went out when the host took one, want %d", len(r.given), HandOverWindow-1)
		}
	})
}

// A host that is suspended takes a post without a word and reads it, and every
// copy, when it goes on. Its record does not grow, so there is no copy.
func TestAHostThatHangsGetsNoSecondCopy(t *testing.T) {
	t.Parallel()
	synctest.Test(t, func(t *testing.T) {
		r := newRecorded(t, nil, nil)
		r.p.Offer(msg("m1", senderA, "one"))
		r.drain()
		r.still = true
		r.passes(24*time.Hour, RecordThere)
		if len(r.given) != 1 || r.p.Taking() != TakingNone {
			t.Fatalf("handed over %d times, taking %q", len(r.given), r.p.Taking())
		}
		r.still = false
		r.passes(3*time.Second, RecordThere) // it goes on, and comes to its inbox
		r.p.Queued("m1", time.Now())
		r.decided(r.p.Read("m1"))
		r.passes(time.Hour, RecordThere)
		r.want(t, []string{"m1"}, []string{"m1"})
	})
}

// A hook of the user's holds the turn up after the message left the queue.
func TestAMessageOnItsWayToTheModelHasTime(t *testing.T) {
	t.Parallel()
	synctest.Test(t, func(t *testing.T) {
		r := newRecorded(t, nil, nil)
		r.p.Offer(msg("m1", senderA, "one"))
		r.drain()
		r.p.Queued("m1", time.Now())
		r.p.Left("m1", time.Now())
		r.passes(4*time.Minute, RecordThere)
		r.want(t, []string{"m1"}, nil)
		// In the end it counts as lost: its user threw it out of the queue.
		r.passes(80*time.Second, RecordThere)
		r.want(t, []string{"m1", "m1"}, nil)
	})
}

// The record is faster than the answer of the post, and one is read though the
// last try was over.
func TestARecordThatIsFastOrVeryLate(t *testing.T) {
	t.Parallel()
	synctest.Test(t, func(t *testing.T) {
		for _, read := range []bool{false, true} {
			r := newRecorded(t, nil, nil)
			r.p.Offer(msg("m1", senderA, "one"))
			it, _ := r.p.Next()
			r.given = append(r.given, it.MessageID)
			r.p.Queued("m1", time.Now())
			if read {
				r.decided(r.p.Read("m1"))
			}
			r.p.Done(it, nil)
			r.passes(time.Hour, RecordThere)
			r.decided(r.p.Read("m1"))
			r.passes(time.Hour, RecordThere)
			r.want(t, []string{"m1"}, []string{"m1"})
		}
		r := newRecorded(t, nil, nil)
		r.p.Offer(msg("m1", senderA, "one"))
		r.drain()
		r.passes(time.Hour, RecordThere)
		tries := len(r.given)
		r.decided(r.p.Read("m1"))
		r.passes(time.Hour, RecordThere)
		if len(r.given) != tries || !slices.Equal(r.acks, []string{"m1"}) {
			t.Errorf("handed over %d times more after it was read, acknowledged %q", len(r.given)-tries, r.acks)
		}
	})
}

// A post that failed is no hand-over.
func TestAPostThatFailedIsNoHandOver(t *testing.T) {
	t.Parallel()
	r := newRecorded(t, nil, nil)
	r.p.Offer(msg("m1", senderA, "one"))
	it, _ := r.p.Next()
	if n := r.p.Outstanding(); n != 1 {
		t.Errorf("%d outstanding while it is posted", n)
	}
	if d := r.p.Done(it, ErrNotInjected); d.Outcome != OutcomeNotInjected || r.p.Outstanding() != 0 {
		t.Errorf("%+v, %d outstanding", d, r.p.Outstanding())
	}
}

// A record that cannot be read any more says nothing against what it said.
func TestWhatTheRecordSaidStillWaitsIsNotAcknowledgedWithoutIt(t *testing.T) {
	t.Parallel()
	synctest.Test(t, func(t *testing.T) {
		r := newRecorded(t, nil, nil)
		for _, id := range []string{"m1", "m2", "m3"} {
			r.p.Offer(msg(id, senderA, id))
		}
		r.drain()
		r.p.Queued("m1", time.Now())
		r.p.Held("m2", time.Now())
		r.passes(time.Minute, RecordNone)
		r.want(t, []string{"m1", "m2", "m3"}, []string{"m3"})
	})
}

// The watcher is replaced after it handed over an answer of the board.
func TestAnAnswerOfTheBoardOutlivesTheWatcher(t *testing.T) {
	t.Parallel()
	id := "board-d-1-3ea79cd7"
	for _, read := range []bool{false, true} {
		path := filepath.Join(t.TempDir(), "one.json")
		first := newRecorded(t, FileOverStore{Path: path, Process: "7"}, nil)
		first.p.Tell(frame.BoardAnswer{Ask: "d-1", Version: "3ea79cd7", Body: "yes"}, func(error) {})
		first.drain()
		next := newRecorded(t, FileOverStore{Path: path, Process: "7"}, nil)
		if read {
			next.decided(next.p.Read(id))
		}
		told := 0
		next.p.Tell(frame.BoardAnswer{Ask: "d-1", Version: "3ea79cd7", Body: "yes"}, func(error) { told++ })
		next.drain()
		if !read {
			next.decided(next.p.Read(id))
			next.p.Keep()
		}
		if len(next.given) != 0 || told != 1 || len(next.acks) != 0 {
			t.Errorf("read before it was told again %v: handed over %q, told %d times, acknowledged %q", read, next.given, told, next.acks)
		}
	}
}

// One answer on the board can settle two questions of the session, and is told
// for each.
func TestOneAnswerToTwoAsksIsToldForEach(t *testing.T) {
	t.Parallel()
	r := newRecorded(t, nil, nil)
	told := 0
	for i, ask := range []string{"d-1", "d-2"} {
		r.p.Tell(frame.BoardAnswer{Ask: ask, Version: "3ea79cd7", Body: "yes"}, func(error) { told++ })
		r.drain()
		r.decided(r.p.Read("board-" + ask + "-3ea79cd7"))
		r.p.Keep()
		if len(r.given) != i+1 || told != i+1 {
			t.Errorf("%s: handed over %q, told %d times", ask, r.given, told)
		}
	}
}

// What the record says in the pause stops the second hand-over, and a look at
// it comes before.
func TestAPauseEndsWithALookAtTheRecord(t *testing.T) {
	t.Parallel()
	synctest.Test(t, func(t *testing.T) {
		r := newRecorded(t, nil, nil)
		r.p.Offer(msg("m1", senderA, "one"))
		r.drain()
		r.passes(12*time.Second, RecordThere)
		if n := r.p.Outstanding(); n != 1 {
			t.Fatalf("%d outstanding in the pause: nobody would look at the record", n)
		}
		time.Sleep(time.Hour)
		r.drain()
		r.want(t, []string{"m1"}, nil)
		r.decided(r.p.Read("m1"))
		r.passes(time.Hour, RecordThere)
		r.want(t, []string{"m1"}, []string{"m1"})
	})
}

// A look finds the late lines of two messages, and the injector is woken between
// the first and the second.
func TestNothingGoesOutInTheMiddleOfALook(t *testing.T) {
	t.Parallel()
	synctest.Test(t, func(t *testing.T) {
		r := newRecorded(t, nil, nil)
		r.p.Offer(msg("m1", senderA, "one"))
		r.p.Offer(msg("m2", senderA, "two"))
		r.drain()
		r.passes(12*time.Second, RecordThere)
		r.p.Queued("m1", time.Now())
		r.drain()
		r.p.Queued("m2", time.Now())
		r.passes(time.Hour, RecordThere)
		r.want(t, []string{"m1", "m2"}, nil)
	})
}

// The message that a pause is for can be gone when it ends: the queue was full.
func TestAPauseEndsWithoutTheMessageItIsFor(t *testing.T) {
	t.Parallel()
	synctest.Test(t, func(t *testing.T) {
		r := newRecorded(t, nil, nil)
		r.p.Offer(msg("m1", senderA, "one"))
		r.drain()
		r.passes(12*time.Second, RecordThere)
		r.p.queue.items = nil
		if r.p.Outstanding() == 0 {
			t.Fatal("nobody looks at the record any more, so the pause never ends")
		}
		r.passes(2*time.Minute, RecordThere)
		r.p.Offer(msg("m2", senderB, "two"))
		r.drain()
		r.want(t, []string{"m1", "m2"}, nil)
	})
}

// Nobody is told that messages are refused where none was.
func TestWhatIsNotARefusal(t *testing.T) {
	t.Parallel()
	for name, way := range map[string]func(*recorded){
		"a session that keeps no record": func(r *recorded) {
			r.still = true
			r.passes(5*time.Second, RecordNotYet)
			for range 30 { // the model works, and the record may only be late
				r.passes(time.Second, RecordUnsure)
				if taking := r.p.Taking(); taking != TakingAll {
					t.Fatalf("taking %q before it is known whether the session keeps a record", taking)
				}
			}
			r.passes(time.Second, RecordNone)
			if !slices.Equal(r.acks, []string{"m1"}) {
				t.Errorf("acknowledged %q", r.acks)
			}
		},
		"thrown out of the queue": func(r *recorded) {
			r.p.Queued("m1", time.Now())
			r.p.Left("m1", time.Now())
			r.still = true
			r.passes(6*time.Minute, RecordThere)
			r.still = false
			r.passes(10*time.Second, RecordThere)
		},
		"dropped just before the others were read": func(r *recorded) {
			r.p.Offer(msg("m2", senderA, "two"))
			r.drain()
			r.p.Queued("m1", time.Now())
			r.passes(5*time.Second, RecordThere)
			r.decided(r.p.Read("m1"))
			r.passes(20*time.Second, RecordThere)
		},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			synctest.Test(t, func(t *testing.T) {
				r := newRecorded(t, nil, nil)
				r.p.Offer(msg("m1", senderA, "one"))
				r.drain()
				way(r)
				if r.p.Taking() != TakingAll {
					t.Errorf("taking %q", r.p.Taking())
				}
			})
		})
	}
}

func writePrivate(t *testing.T, path, data string) {
	t.Helper()
	if err := os.WriteFile(path, []byte(data), 0o600); err != nil {
		t.Fatal(err)
	}
}
