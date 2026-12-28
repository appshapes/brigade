package inbound

import (
	"log/slog"
	"slices"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit/log"
	"github.com/appshapes/brigade/internal/harness/frame"
	"github.com/appshapes/brigade/internal/protocol"
)

// This file is the way of a message whose host keeps a record of what its
// model was given (work item 730, ADR 0103): Config.Record. There a hand-over
// that did not fail is not the end. The host may drop the message because too
// many wait, may be told by its own user to hold or refuse it, or may be killed
// while it waits; so the message stays unacknowledged, and is Brigade's to
// bring, until the record shows that the model got it.
//
// The caller tells what the record says (Queued, Left, Held, Read, for an id)
// and, after each look at it, asks Overdue what to do about a message of which
// it says nothing.

const (
	// HandOverWindow is how many messages may be with the host and not yet
	// with the model. Claude Code drops what comes when about 46 wait (it
	// documents 50); the rest of a burst waits here, where nothing drops it.
	HandOverWindow = 30
	// HandOverSettle is how long after a hand-over the record may say nothing
	// of a message before it counts as not taken. Claude Code writes the line
	// within a fifth of a second.
	HandOverSettle = 10 * time.Second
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
	overHeld   overStage = "held"
)

// An overEntry is one message, or one answer of the board, that is with the
// host and not known to be with its model.
type overEntry struct {
	id    string // as Brigade has it; an answer's is its frame's
	stage overStage
	at    time.Time
	looks int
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
	dirty  bool
	// settled are the answers of the board that arrived and whose teller was
	// not told yet: that is done without the lock (Keep).
	settled []*toldAnswer
}

func newOver() *over {
	return &over{entries: newOrderedMap[string, *overEntry](4 * HandOverWindow), tries: map[string]int{}}
}

// room says whether Next may hand over another message now.
func (o *over) room(now time.Time) bool {
	return o.entries.size() < HandOverWindow && !now.Before(o.until)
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
	p.over.silent, p.over.until = 0, time.Time{}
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

// handOver records a hand-over that did not fail; p.mu is held.
func (p *Pipeline) handOver(id string, q *queued, told *toldAnswer) {
	p.over.entries.put(frame.WrittenID(id), &overEntry{id: id, stage: overHanded, at: p.cfg.Clock.Now(), q: q, told: told})
	p.over.dirty = true
}

// Queued, Left and Held note what the record says of the message whose frame
// writes id. One that is not handed over is none of theirs.
func (p *Pipeline) Queued(id string) { p.stage(id, overQueued) }

// Left notes that the host's queue has the message no more. When the model got
// it the record says so at once; when not, it is overdue after the usual time.
func (p *Pipeline) Left(id string) { p.stage(id, overHanded) }

// Held notes that the host keeps the message from its model.
func (p *Pipeline) Held(id string) { p.stage(id, overHeld) }

func (p *Pipeline) stage(id string, s overStage) {
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.over == nil {
		return
	}
	if s == overQueued {
		p.takes()
	}
	e, ok := p.over.entries.get(id)
	if !ok {
		e, ok = p.recall(id)
	}
	if !ok || e.stage == s {
		return
	}
	e.stage, e.at, e.looks = s, p.cfg.Clock.Now(), 0
	p.over.dirty = true
}

// recall takes a message, or an answer, that waits to be handed over again out
// of the queue, because the record shows it after all; p.mu is held.
func (p *Pipeline) recall(id string) (*overEntry, bool) {
	if q, ok := p.queue.take(func(q *queued) bool { return frame.WrittenID(q.env.MessageID) == id }); ok {
		q.handed = true
		p.handOver(q.env.MessageID, q, nil)
	} else if at := slices.IndexFunc(p.told, func(t *toldAnswer) bool {
		return !t.handed && frame.WrittenID(frame.AnswerIDPrefix+t.answer.Version) == id
	}); at >= 0 {
		p.told[at].handed = true
		p.handOver(frame.AnswerIDPrefix+p.told[at].answer.Version, nil, p.told[at])
	}
	return p.over.entries.get(id)
}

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
		e, ok = p.recall(id)
	}
	if !ok {
		if !p.seen.has(id) {
			p.seen.put(id, struct{}{})
			p.over.dirty = true
		}
		return Decision{Outcome: OutcomeUnknown, MessageID: id, Reason: "not_handed_out"}
	}
	p.takes()
	return p.arrived(id, e)
}

// arrived ends a hand-over whose message the model has; p.mu is held.
func (p *Pipeline) arrived(key string, e *overEntry) Decision {
	p.over.entries.delete(key)
	p.over.dirty = true
	if e.told != nil {
		p.told = slices.DeleteFunc(p.told, func(t *toldAnswer) bool { return t == e.told })
		p.over.settled = append(p.over.settled, e.told)
		return Decision{Outcome: OutcomeInjected, MessageID: e.id, Reason: ItemBoardAnswer.String()}
	}
	return p.injected(e.id)
}

// Overdue is asked after each look at the record: which messages the record
// says nothing of, though it has had the time to. They go back in front of the
// queue, to be handed over again, or wait for the next process when that was
// tried often enough. With no record to be had nothing can be known: a hand-over
// that did not fail counts, as it did before there was a record to read, and the
// messages are acknowledged. While there is none yet, nothing is handed over a
// second time.
func (p *Pipeline) Overdue(record RecordState) []Decision {
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.over == nil {
		return nil
	}
	now, waits := p.cfg.Clock.Now(), p.over.waitsWithHost()
	var out []Decision
	var back []*queued
	lost := false
	for _, key := range p.over.entries.keys() {
		e, _ := p.over.entries.get(key)
		if record == RecordNone {
			p.log.Info("the session keeps no record; the hand-over counts", slog.String("message_id", e.id))
			out = append(out, p.arrived(key, e))
			continue
		}
		if e.stage != overHanded {
			continue
		}
		if e.looks++; e.looks < handOverLooks || now.Sub(e.at) < HandOverSettle {
			continue
		}
		if record == RecordNotYet {
			p.over.silent = max(p.over.silent, 1)
			continue
		}
		if e.q == nil && e.told == nil {
			// An earlier watcher's: the server delivers the message again.
			continue
		}
		if p.over.tries[key] >= HandOverTries {
			continue
		}
		lost = true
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
		// With others in the host's queue it dropped these for want of room,
		// and room comes when its turn ends. With none, it takes nothing.
		pause := handOverPauses[0] / 4
		if !waits {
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

// Outstanding is how many messages are with the host and not with its model.
func (p *Pipeline) Outstanding() int {
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.over == nil {
		return 0
	}
	return p.over.entries.size()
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
		if e, _ := p.over.entries.get(key); e.told == nil {
			kept = append(kept, OverRecord{MessageID: e.id, Stage: string(e.stage), At: e.at.UTC()})
		}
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
		if stage != overQueued && stage != overHeld {
			stage = overHanded
		}
		q := &queued{handed: true}
		q.env.MessageID = r.MessageID
		p.pending[r.MessageID] = q
		p.over.entries.put(frame.WrittenID(r.MessageID), &overEntry{id: r.MessageID, stage: stage, at: p.cfg.Clock.Now()})
	}
}
