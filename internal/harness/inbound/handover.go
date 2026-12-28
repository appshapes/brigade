package inbound

import (
	"log/slog"
	"slices"
	"strings"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/harness/frame"
	"github.com/appshapes/brigade/internal/protocol"
)

// This file is the way of a message whose host keeps a record of what its
// model was given (work item 730, ADR 0105): Config.Record. There a hand-over
// that did not fail is not the end. The host may drop the message because too
// many wait, may be told by its own user to hold or refuse it, or may be killed
// while it waits; so the message stays unacknowledged, and is Brigade's to
// bring, until the record shows that the model got it.
//
// The caller tells what the record says (Queued, Left, Held, Read, for an id)
// and, after each look at it, asks Overdue what to do about a message of which
// it says nothing.
//
// A message counts as handed over from the moment Next hands it out, before it
// is posted, and the caller writes that down first (Keep): what a watcher that
// is stopped just then has posted, the next one must not post again.

const (
	// HandOverWindow is how many messages may be with the host and not yet
	// with the model. Claude Code drops what comes when about 46 wait (it
	// documents 50); the rest of a burst waits here, where nothing drops it.
	HandOverWindow = 30
	// HandOverSettle is how long after a hand-over the record may say nothing
	// of a message before it counts as not taken. Claude Code writes the line
	// within a fifth of a second.
	HandOverSettle = 10 * time.Second
	// handOverLeft is the same for a message that has left the host's queue. It
	// is on its way to the model then, and a prompt hook of the user's may hold
	// it up there for as long as a hook may run.
	handOverLeft = 5 * time.Minute
	// handOverSkew is how much older than the hand-over a line about it may be:
	// the record's clock has milliseconds.
	handOverSkew = time.Second
	// handOverLooks is how often the record must have been looked at in that
	// time as well, so that a machine that slept through it proves nothing.
	handOverLooks = 5
	// HandOverTries is how often one message is handed over to one process
	// that shows no trace of it. After that it waits for the next process, or
	// until another message shows that the host takes them again.
	HandOverTries = 4
)

// handOverPauses is how long nothing is handed over after a host took a message
// without a trace, by how often that happened in a row; the last one repeats.
var handOverPauses = []time.Duration{time.Minute, 2 * time.Minute, 5 * time.Minute, 10 * time.Minute}

// Taking says whether the host takes messages, as far as its record shows.
type Taking string

// A RecordState is what the caller found when it looked for the record.
type RecordState int

// The states of a record.
const (
	// RecordThere: it was read.
	RecordThere RecordState = iota
	// RecordNotYet: nothing has happened in the session that would make one.
	RecordNotYet
	// RecordUnsure: the model works and there is none so far. It may be late, or
	// the session may keep none, so nothing is said of the host yet.
	RecordUnsure
	// RecordNone: the session keeps none, or it cannot be read.
	RecordNone
)

// The answers of Taking.
const (
	// TakingAll: it does, or nothing says otherwise.
	TakingAll Taking = ""
	// TakingHeld: it keeps them from its model until its user lets them through.
	TakingHeld Taking = "hold"
	// TakingNone: what is handed over leaves no trace.
	TakingNone Taking = "refuse"
)

// The stages of a message that is handed over.
type overStage string

const (
	overHanded overStage = "handed"
	overQueued overStage = "queued"
	overLeft   overStage = "left"
	overHeld   overStage = "held"
)

// An overEntry is one message, or one answer of the board, that is with the
// host and not known to be with its model.
type overEntry struct {
	id    string // as Brigade has it; an answer's is its frame's
	stage overStage
	// handed is when it was handed over. A line of the record from before that
	// is about an earlier process, whose queue is gone.
	handed time.Time
	// posted says that the hand-over did not fail; until then none is judged.
	posted bool
	// at, looks and alive tell how long the record has said nothing: since at,
	// and in how many looks, counted from the first in which it had grown.
	at    time.Time
	looks int
	alive bool
	// q is nil for an entry of an earlier watcher of the same process, until
	// the server delivers the message again; told is set for an answer.
	q    *queued
	told *toldAnswer
}

// over is the state of Config.Record.
type over struct {
	entries *orderedMap[string, *overEntry] // by frame.WrittenID
	// tries counts the hand-overs without a trace, by the same id.
	tries map[string]int
	// silent is how many hand-overs in a row left no trace while nothing else
	// waited with the host; until ends the pause after the last of them.
	silent int
	until  time.Time
	// looked is the last look at the record, and took the last that showed that
	// the host takes messages.
	looked, took time.Time
	dirty        bool
	// settled are the answers of the board that arrived and whose teller was
	// not told yet: that is done without the lock (Keep).
	settled []*toldAnswer
}

func newOver() *over {
	return &over{entries: newOrderedMap[string, *overEntry](4 * HandOverWindow), tries: map[string]int{}}
}

// room says whether Next may hand over another message now. One that was tried
// often enough takes no place, nor one of an earlier watcher that the server has
// not delivered again: whether the host has those is not known, and they would
// stand in the way of every other.
func (o *over) room(now time.Time) bool {
	n := 0
	for _, key := range o.entries.keys() {
		e, _ := o.entries.get(key)
		if e.stage != overHanded || o.tries[key] < HandOverTries && (e.q != nil || e.told != nil) {
			n++
		}
	}
	return n < HandOverWindow && !o.paused(now)
}

// paused says whether nothing may be handed over now. A pause ends with a look
// at the record after its time is over: what comes next was handed over before,
// and the record may say by now that the host has it.
func (o *over) paused(now time.Time) bool {
	return !o.until.IsZero() && (now.Before(o.until) || o.looked.Before(o.until))
}

// waitsWithHost says whether the host has a message in its queue.
func (o *over) waitsWithHost() bool {
	return slices.ContainsFunc(o.entries.keys(), func(k string) bool { e, _ := o.entries.get(k); return e.stage == overQueued })
}

// takes notes that the host takes messages: the pause ends, every message may
// be tried anew, and those that were tried often enough go out again; p.mu is
// held.
func (p *Pipeline) takes() {
	var back []*queued
	for _, key := range p.over.entries.keys() {
		if e, _ := p.over.entries.get(key); e.stage == overHanded && p.over.tries[key] >= HandOverTries {
			back = append(back, p.takeBack(key, e)...)
		}
	}
	p.queue.unpop(back)
	p.over.silent, p.over.until, p.over.took = 0, time.Time{}, p.cfg.Clock.Now()
	if p.again() > 0 {
		// Until this look is through with the record: its next line can be about
		// one of those.
		p.over.until, p.over.looked = p.over.took, time.Time{}
	}
	clear(p.over.tries)
}

// takeBack ends a hand-over that came to nothing: an answer of the board waits
// where it is, a message is returned for the front of the queue; p.mu is held.
func (p *Pipeline) takeBack(key string, e *overEntry) []*queued {
	p.over.entries.delete(key)
	p.over.dirty = true
	if e.told != nil {
		e.told.handed = false
		return nil
	}
	e.q.handed = false
	return []*queued{e.q}
}

// handOver records that a message is handed out to be posted; p.mu is held.
func (p *Pipeline) handOver(id string, q *queued, told *toldAnswer) *overEntry {
	now := p.cfg.Clock.Now()
	e := &overEntry{id: id, stage: overHanded, handed: now, at: now, q: q, told: told}
	if q != nil {
		q.handedOver = now
	} else {
		told.handedOver = now
	}
	p.over.entries.put(frame.WrittenID(id), e)
	p.over.dirty = true
	return e
}

// posted reports what became of the post of a message that handOver recorded:
// nothing more is to be done, or, when it failed, it is no hand-over and the
// caller goes on. The record can have been faster than the post's own answer,
// and then there is none any more; p.mu is held.
func (p *Pipeline) posted(id string, err error) {
	key := frame.WrittenID(id)
	e, ok := p.over.entries.get(key)
	if !ok {
		return
	}
	if err != nil {
		p.over.entries.delete(key)
		p.over.dirty = true
		return
	}
	e.posted = true
	if e.stage == overHanded {
		e.at = p.cfg.Clock.Now()
	}
}

// Queued, Left and Held note what the record says of the message whose frame
// writes id, and when it said so; the zero time is a line that does not say. A
// line about one that this process has not been handed, or from before it was,
// is none of theirs: the record of a session that was killed and runs again
// still says that the message waits, in a queue that is gone.
func (p *Pipeline) Queued(id string, at time.Time) { p.stage(id, overQueued, at) }

// Left notes that the host's queue has the message no more. When the model got
// it the record says so soon; when not, it is overdue in the end.
func (p *Pipeline) Left(id string, at time.Time) { p.stage(id, overLeft, at) }

// Held notes that the host keeps the message from its model.
func (p *Pipeline) Held(id string, at time.Time) { p.stage(id, overHeld, at) }

func (p *Pipeline) stage(id string, s overStage, at time.Time) {
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.over == nil {
		return
	}
	fits := func(handed time.Time) bool {
		return !handed.IsZero() && (at.IsZero() || !at.Before(handed.Add(-handOverSkew)))
	}
	e, ok := p.over.entries.get(id)
	if !ok {
		e, ok = p.recall(id, fits)
	}
	if !ok || !fits(e.handed) {
		return
	}
	if s == overQueued {
		p.takes()
	}
	// takes may have taken this very one back.
	if e, ok = p.over.entries.get(id); !ok {
		if e, ok = p.recall(id, fits); !ok {
			return
		}
	}
	if e.stage == s {
		return
	}
	e.stage, e.at, e.looks, e.alive = s, p.cfg.Clock.Now(), 0, false
	p.over.dirty = true
}

// recall takes a message, or an answer, that waits to be handed over again out
// of the queue, because the record shows it after all; p.mu is held. When it was
// handed over before has to fit.
func (p *Pipeline) recall(id string, fits func(time.Time) bool) (*overEntry, bool) {
	var e *overEntry
	if q, ok := p.queue.take(func(q *queued) bool { return frame.WrittenID(q.env.MessageID) == id && fits(q.handedOver) }); ok {
		before := q.handedOver
		q.handed = true
		e = p.handOver(q.env.MessageID, q, nil)
		e.handed, q.handedOver = before, before
	} else if at := slices.IndexFunc(p.told, func(t *toldAnswer) bool {
		return !t.handed && frame.WrittenID(answerID(t)) == id && fits(t.handedOver)
	}); at >= 0 {
		t := p.told[at]
		before := t.handedOver
		t.handed = true
		e = p.handOver(answerID(t), nil, t)
		e.handed, t.handedOver = before, before
	}
	if e == nil {
		return nil, false
	}
	e.posted = true
	return e, true
}

// answerID is the id that the frame of an answer of the board has.
func answerID(t *toldAnswer) string { return frame.AnswerID(t.answer) }

// Read notes that the model got the message whose frame writes id, and decides
// what Done decides elsewhere: it is remembered, and acknowledged when the
// server still has it. An id that was not handed over by this process is
// remembered too, so that the server's redelivery of it is a duplicate: the
// record of the session says that an earlier process handed it over.
func (p *Pipeline) Read(id string) Decision {
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.over == nil {
		return Decision{Outcome: OutcomeUnknown, MessageID: id, Reason: "no_record"}
	}
	e, ok := p.over.entries.get(id)
	if !ok {
		// Whenever it was handed over, and by whom: read is read.
		e, ok = p.recall(id, func(time.Time) bool { return true })
	}
	if !ok {
		if !p.seen.has(id) {
			p.seen.put(id, struct{}{})
			p.over.dirty = true
		}
		return Decision{Outcome: OutcomeUnknown, MessageID: id, Reason: "not_handed_out"}
	}
	d := p.arrived(id, e)
	p.takes()
	return d
}

// arrived ends a hand-over whose message the model has; p.mu is held.
func (p *Pipeline) arrived(key string, e *overEntry) Decision {
	p.over.entries.delete(key)
	p.over.dirty = true
	delete(p.over.tries, key)
	if e.told != nil || strings.HasPrefix(e.id, frame.AnswerIDPrefix) {
		// The server knows no answer of the board, so none is acknowledged; it
		// is remembered, so that it is not told to the session again.
		p.seen.put(e.id, struct{}{})
		p.told = slices.DeleteFunc(p.told, func(t *toldAnswer) bool { return t == e.told })
		if e.told != nil {
			p.over.settled = append(p.over.settled, e.told)
		}
		return Decision{Outcome: OutcomeInjected, MessageID: e.id, Reason: ItemBoardAnswer.String()}
	}
	return p.injected(e.id)
}

// Overdue is asked after each look at the record: which messages the record
// says nothing of, though it has had the time to. They go back in front of the
// queue, to be handed over again, or wait for the next process when that was
// tried often enough. With no record to be had nothing can be known: a hand-over
// that did not fail counts, as it did before there was a record to read, and the
// messages are acknowledged, but for one that the record said was still waiting.
//
// grew says whether the record has something new since the look before. While
// there is no record yet, or it does not grow, nothing is handed over a second
// time: a host that is suspended, or hangs, says nothing either, and reads what
// was posted to it, every copy, when it goes on.
func (p *Pipeline) Overdue(record RecordState, grew bool) []Decision {
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.over == nil {
		return nil
	}
	now, waits := p.cfg.Clock.Now(), p.over.waitsWithHost()
	p.over.looked = now
	var out []Decision
	var back []*queued
	lost, none := false, false
	for _, key := range p.over.entries.keys() {
		e, _ := p.over.entries.get(key)
		if !e.posted {
			continue
		}
		if record == RecordNone && e.stage == overHanded {
			p.log.Info("the session keeps no record; the hand-over counts", slog.String("message_id", e.id))
			out = append(out, p.arrived(key, e))
			p.over.silent, p.over.until = 0, time.Time{}
			continue
		}
		settle := HandOverSettle
		if e.stage == overLeft {
			settle = handOverLeft
		} else if e.stage != overHanded {
			continue
		}
		// What is new in the first look can be from before the hand-over.
		if e.looks++; grew && !e.alive && e.looks > 1 {
			e.alive = true
			if e.stage == overHanded && now.Sub(e.at) >= settle {
				// It hung, or nothing happened. It has the usual time from now.
				e.at, e.looks = now, 1
			}
		}
		if e.looks < handOverLooks || now.Sub(e.at) < settle {
			continue
		}
		if e.q == nil && e.told == nil {
			// An earlier watcher's: the server delivers the message again.
			continue
		}
		// The host took this one, or another since: then it takes messages, and
		// had no room for this one, or its user threw it out.
		takes := waits || e.stage == overLeft || !e.handed.After(p.over.took)
		if record != RecordThere || !e.alive {
			if !takes && record != RecordUnsure {
				p.over.silent = max(p.over.silent, 1)
			}
			continue
		}
		if p.over.tries[key] >= HandOverTries {
			continue
		}
		lost, none = true, none || !takes
		if p.over.tries[key]++; p.over.tries[key] == HandOverTries {
			// It is left with the host as far as this process can tell.
			p.log.Warn("the session's record says nothing of a message, however often it is handed over; it waits",
				slog.String("message_id", e.id))
			continue
		}
		back = append(back, p.takeBack(key, e)...)
		out = append(out, Decision{Outcome: OutcomeNotInjected, MessageID: e.id, Reason: "no_trace"})
		p.log.Warn("the session's record says nothing of a message handed over; it is handed over again",
			slog.String("message_id", e.id), slog.Int("tries", p.over.tries[key]))
	}
	p.queue.unpop(back)
	if lost {
		// A host that takes messages has room again when its turn ends.
		pause := handOverPauses[0] / 4
		if none {
			pause = handOverPauses[min(p.over.silent, len(handOverPauses)-1)]
			p.over.silent++
		}
		p.over.until = now.Add(pause)
	}
	return out
}

// Taking says whether the host takes messages now, for the roster.
func (p *Pipeline) Taking() Taking {
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.over == nil {
		return TakingAll
	}
	for _, key := range p.over.entries.keys() {
		if e, _ := p.over.entries.get(key); e.stage == overHeld {
			return TakingHeld
		}
	}
	if p.over.silent > 0 {
		return TakingNone
	}
	return TakingAll
}

// again counts what was handed over before and waits to be handed over again;
// p.mu is held.
func (p *Pipeline) again() int {
	n := 0
	for _, q := range p.queue.items {
		if !q.handedOver.IsZero() {
			n++
		}
	}
	for _, t := range p.told {
		if !t.handed && !t.handedOver.IsZero() {
			n++
		}
	}
	return n
}

// Outstanding is how many messages are with the host and not with its model, and
// how many that were wait to be handed over again: while there is one, the
// record is to be looked at.
func (p *Pipeline) Outstanding() int {
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.over == nil {
		return 0
	}
	n := p.over.entries.size() + p.again()
	if n == 0 && !p.over.until.IsZero() {
		n++ // a pause, which only a look ends
	}
	return n
}

// Keep writes what changed since the last call to the stores: what is handed
// over, so that the next watcher of the same process hands none of it over a
// second time, and what the record says was read.
func (p *Pipeline) Keep() {
	for _, t := range p.keep() {
		t.done(nil)
	}
}

func (p *Pipeline) keep() []*toldAnswer {
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.over == nil || !p.over.dirty {
		return nil
	}
	settled := p.over.settled
	p.over.settled = nil
	p.over.dirty = false
	p.saveSeen()
	if p.cfg.Over == nil {
		return settled
	}
	var kept []OverRecord
	for _, key := range p.over.entries.keys() {
		e, _ := p.over.entries.get(key)
		kept = append(kept, OverRecord{MessageID: e.id, Stage: string(e.stage), At: e.handed.UTC()})
	}
	if err := p.cfg.Over.Save(kept); err != nil {
		p.log.Warn("the messages handed over were not written down", log.Err(err))
	}
	return settled
}

// met gives an entry that an earlier watcher left its message, which the server
// has delivered again; p.mu is held.
func (p *Pipeline) met(q *queued, m protocol.MessageEnvelope) {
	e, ok := p.over.entries.get(frame.WrittenID(m.MessageID))
	if ok && e.q == nil && e.told == nil {
		q.env, q.key = m, deferralKey(m.Sender.SessionID, m.Body)
		q.handedOver = e.handed
		e.q = q
	}
}

// loadOver takes over what an earlier watcher of the same process handed over.
func (p *Pipeline) loadOver() {
	if p.cfg.Over == nil {
		return
	}
	kept, err := p.cfg.Over.Load()
	if err != nil {
		p.log.Warn("the messages handed over were not read; none is known", log.Err(err))
	}
	for _, r := range kept {
		stage := overStage(r.Stage)
		if stage != overQueued && stage != overHeld && stage != overLeft {
			stage = overHanded
		}
		if !strings.HasPrefix(r.MessageID, frame.AnswerIDPrefix) {
			q := &queued{handed: true}
			q.env.MessageID = r.MessageID
			p.pending[r.MessageID] = q
		}
		p.over.entries.put(frame.WrittenID(r.MessageID), &overEntry{id: r.MessageID, stage: stage, handed: r.At, posted: true, at: p.cfg.Clock.Now()})
	}
}

// tellAgain settles an answer of the board that an earlier watcher handed over,
// and says whether it did; p.mu is held. One that is still with the host waits
// there, and one that the model has is told as soon as Keep is called.
func (p *Pipeline) tellAgain(t *toldAnswer) bool {
	id := answerID(t)
	if p.seen.has(id) || p.seen.has(frame.WrittenID(id)) {
		p.over.settled = append(p.over.settled, t)
		p.over.dirty = true
		return true
	}
	if e, ok := p.over.entries.get(frame.WrittenID(id)); ok && e.told == nil {
		t.handed, t.handedOver, e.told = true, e.handed, t
	}
	return false
}
