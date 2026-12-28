package watch

import (
	"bufio"
	"bytes"
	"context"
	"encoding/json/jsontext"
	"encoding/json/v2"
	"errors"
	"io"
	"maps"
	"os"
	"slices"

	"github.com/appshapes/brigade/internal/harness/config"
	"github.com/appshapes/brigade/internal/harness/frame"
	"github.com/appshapes/brigade/internal/harness/inbound"
)

// datedStore is Muse Code's history (config.HistoryDatedStore; card 117):
// sessions/YYYY/MM/DD/<id>/session.jsonl, a log of envelopes that each
// repeat the stream's id, so every fact is checked for itself.
type datedStore struct{}

func (datedStore) filedUnder(*watcher) string { return "" }

func (datedStore) findLog(root *os.File, id string) string { return findDatedLog(root, id, true) }

func (h datedStore) refresh(r *hostFactsReader) localHostFacts {
	return r.refreshPinned(func(root *os.File) {
		if r.path == "" {
			r.path = h.findLog(root, r.id)
		}
		if r.path != "" {
			r.refreshLog(root, func(line []byte) {
				// The head is read at the log's first read alone, and again
				// after a log that was replaced: refreshLog has cleared
				// logInfo by then.
				if r.logInfo == nil {
					r.applyMuse(line)
				}
			}, r.applyMuse)
		}
	})
}

func (r *hostFactsReader) applyMuse(line []byte) {
	var rec struct {
		Type   string `json:"payload_type"`
		Stream struct {
			Kind string `json:"kind"`
			ID   string `json:"id"`
		} `json:"stream"`
		Payload struct {
			Kind      string `json:"kind"`
			RunID     string `json:"run_id"`
			SessionID string `json:"session_id"`
			Name      string `json:"new_name"`
			Record    struct {
				Provider  string `json:"provider_id"`
				RunStream struct {
					ID string `json:"id"`
				} `json:"run_stream"`
			} `json:"record"`
			Event struct {
				Kind  string `json:"kind"`
				Usage *struct {
					Input  jsontext.Value `json:"input_tokens"`
					Prompt jsontext.Value `json:"prompt_tokens"`
				} `json:"usage"`
			} `json:"event"`
		} `json:"payload"`
	}
	if json.Unmarshal(line, &rec, hostJSON) != nil || rec.Stream.Kind != "session" || rec.Stream.ID != r.id {
		return
	}
	switch rec.Type {
	case "session.name.changed":
		if rec.Payload.SessionID == r.id {
			if name := oneLineName(rec.Payload.Name); name != "" {
				r.facts.name = name
			}
		}
	case "run.model.configured":
		r.runID, r.provider = rec.Payload.Record.RunStream.ID, rec.Payload.Record.Provider
	case "runtime.session":
		p := rec.Payload
		if p.Kind != "run" || p.Event.Kind != "model_completed" || p.Event.Usage == nil {
			return
		}
		u := p.Event.Usage
		if len(u.Prompt) > 0 && string(u.Prompt) != "null" {
			r.setTokens(u.Prompt)
		} else if p.RunID != "" && p.RunID == r.runID && r.provider == "meta" {
			r.setTokens(u.Input)
		}
	}
}

// museLineBytes bounds one line that museJournals decodes: a run's messages come
// in one line when several waited.
const museLineBytes = 32 << 20

// The events of Muse's journal about a monitor's output, each with the text
// itself (measured on 1.5.5, work item 733): it was put into the conversation's
// queue, and it was given to the model. The queue outlives a kill, and Muse
// gives what is in it once that conversation is resumed. A /clear empties it:
// Muse writes an anomaly with that reason for each item, and gives none of them
// when the session comes back.
const (
	queuedKind    = "inbox_item_queued"
	drainedKind   = "inbox_item_drained"
	discardedKind = "discarded_by_session_switch"
)

// discardedMark is that reason as a whole string of a line, wherever Muse puts it.
// A teammate's text of just these words is the body of one of the two events
// above, which are looked at first.
var (
	itemMark      = []byte(`"inbox_`)
	discardedMark = []byte(`"` + discardedKind + `"`)
)

// museJournals is inbound.Journals over Muse's own files.
type museJournals struct {
	ctx context.Context //nolint:containedctx // one call of CarryOver long
	w   *watcher
}

func (j museJournals) open(id string) *os.File { return openMuseJournal(j.w.environ, id) }

func openMuseJournal(environ []string, id string) *os.File {
	if !hostSessionID(id) {
		return nil
	}
	root, _ := openHostRoot(config.HistoryDatedStore.Root(environ))
	if root == nil {
		return nil
	}
	defer func() { _ = root.Close() }()
	path := findDatedLog(root, id, true)
	if path == "" {
		return nil
	}
	f, _ := openHostPath(root, path, false)
	return f
}

func (j museJournals) Found(conversations []string) map[string]bool {
	found := map[string]bool{}
	for _, id := range conversations {
		if f := j.open(id); f != nil {
			_ = f.Close()
			found[id] = true
		}
	}
	return found
}

// Given is the messages that these conversations' journals show whole with the
// model, and waiting those that it did not have yet and that stand whole in the
// queue of the one that is resumed. A journal is read whole, and
// only a line about that queue is decoded; nothing but the ids of Brigade's own
// frames leaves it.
//
// Muse makes an event of each line that the monitor prints, so a message can be
// given in part. It counts when the line after its last one was given too. That
// line alone does not count, because a teammate can write one like it in a text;
// nobody can write a frame's tag.
func (j museJournals) Given(conversations []string, resumed string) (given, waiting map[string]bool, err error) {
	drained, queued := newMuseFrames(), newMuseFrames()
	for _, id := range conversations {
		f := j.open(id)
		if f == nil {
			return nil, nil, errors.New("watch: a journal of Muse's could not be opened again")
		}
		inQueue, err := givenIn(j.ctx, f, id, drained)
		_ = f.Close()
		if err != nil {
			return nil, nil, err
		}
		if id == resumed {
			queued = inQueue
		}
	}
	// Of one message the model can have the first lines while the last wait.
	maps.Copy(queued.begun, drained.begun)
	maps.Copy(queued.ended, drained.ended)
	given, waiting = drained.whole(), queued.whole()
	for id := range given {
		delete(waiting, id)
	}
	return given, waiting, nil
}

// museFrames is the messages whose tag, and whose line after the last one, were
// seen in some texts.
type museFrames struct{ begun, ended map[string]bool }

func newMuseFrames() museFrames { return museFrames{map[string]bool{}, map[string]bool{}} }

func (m museFrames) add(texts ...string) {
	for _, text := range texts {
		for _, one := range frame.WrittenIDs(text) {
			m.begun[one] = true
		}
		for _, one := range inbound.EndedIDs(text) {
			m.ended[one] = true
		}
	}
}

func (m museFrames) whole() map[string]bool {
	ids := map[string]bool{}
	for id := range m.begun {
		if m.ended[id] {
			ids[id] = true
		}
	}
	return ids
}

// givenIn adds to drained what one journal shows with the model, and says what was
// put into the conversation's queue since Muse last emptied it.
func givenIn(ctx context.Context, f io.Reader, id string, drained museFrames) (queued museFrames, err error) {
	queued = newMuseFrames()
	r := bufio.NewReaderSize(f, 1<<20)
	var line []byte
	over := false
	for {
		if err := ctx.Err(); err != nil {
			return queued, err
		}
		chunk, err := r.ReadSlice('\n')
		if over = over || len(line)+len(chunk) > museLineBytes; !over {
			line = append(line, chunk...)
		}
		if errors.Is(err, bufio.ErrBufferFull) {
			continue
		}
		if !over && bytes.Contains(line, itemMark) {
			kind, texts := itemTexts(line, id)
			switch kind {
			case discardedKind:
				// One line comes for each item, and none names its item as the
				// line does that put it there. A switch empties the queue whole.
				queued = newMuseFrames()
			case drainedKind:
				drained.add(texts...)
			case queuedKind:
				queued.add(texts...)
			}
		}
		if errors.Is(err, io.EOF) {
			return queued, nil
		}
		if err != nil {
			return queued, err
		}
		line, over = line[:0], false
	}
}

// itemTexts is the kind and the texts of a line about an event that was queued or
// went to the model, in the journal of the conversation id. The line that says
// that a switch emptied the queue has no text.
func itemTexts(line []byte, id string) (string, []string) {
	type item struct {
		Body     string `json:"body"`
		Segments []struct {
			Text string `json:"text"`
		} `json:"delivery_segments"`
	}
	var rec struct {
		Stream struct {
			ID string `json:"id"`
		} `json:"stream"`
		Payload struct {
			Event struct {
				item
				Kind     string `json:"kind"`
				Snapshot item   `json:"delivery_snapshot"`
			} `json:"event"`
		} `json:"payload"`
	}
	if json.Unmarshal(line, &rec, hostJSON) != nil || rec.Stream.ID != id {
		return "", nil
	}
	var is item
	switch rec.Payload.Event.Kind {
	case drainedKind:
		is = rec.Payload.Event.Snapshot
	case queuedKind:
		is = rec.Payload.Event.item
	default:
		if bytes.Contains(line, discardedMark) {
			return discardedKind, nil
		}
		return "", nil
	}
	texts := []string{is.Body}
	for _, s := range is.Segments {
		texts = append(texts, s.Text)
	}
	return rec.Payload.Event.Kind, texts
}

// MuseConversationsBefore is the conversations that a Muse Code process was in
// before id, the last one first, as the first lines of each one's journal name the one
// before it: a /clear begins a new one. Nothing else of them is read here.
func MuseConversationsBefore(environ []string, id string) []string {
	var before []string
	for range museBeforeLimit {
		if id = museBefore(environ, id); id == "" || slices.Contains(before, id) {
			break
		}
		before = append(before, id)
	}
	return before
}

const museBeforeLimit = 16

func museBefore(environ []string, id string) string {
	f := openMuseJournal(environ, id)
	if f == nil {
		return ""
	}
	defer func() { _ = f.Close() }()
	before := ""
	r := bufio.NewReaderSize(io.LimitReader(f, hostHeadBytes), 64<<10)
	for {
		line, err := r.ReadBytes('\n')
		var rec struct {
			Type   string `json:"payload_type"`
			Stream struct {
				ID string `json:"id"`
			} `json:"stream"`
			Payload struct {
				Previous struct {
					Kind string `json:"kind"`
					ID   string `json:"id"`
				} `json:"previous_session_stream"`
			} `json:"payload"`
		}
		if json.Unmarshal(line, &rec, hostJSON) == nil && rec.Type == "session.started" && rec.Stream.ID == id {
			// One comes at each start, and names none in a process's first conversation.
			if p := rec.Payload.Previous; p.Kind == "session" && p.ID != id && hostSessionID(p.ID) {
				before = p.ID
			}
		}
		if err != nil {
			return before
		}
	}
}
