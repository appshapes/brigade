package watch

import (
	"bufio"
	"bytes"
	"context"
	"encoding/json/jsontext"
	"encoding/json/v2"
	"errors"
	"io"
	"os"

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

// museLineBytes bounds one line that museGiven decodes: a run's messages come
// in one line when several waited.
const museLineBytes = 32 << 20

// drainedKind is the event of Muse's journal that a monitor's output was given
// to the model, with the text itself (measured on 1.5.5, work item 733). The
// event that it was queued says less: a session can be killed between the two.
const drainedKind = "inbox_item_drained"

var drainedMark = []byte(`"` + drainedKind + `"`)

// museGiven is the ids of the messages that the journals of these conversations
// show whole with the model, as a frame writes them, and which conversations
// have a journal. A journal is read whole, once, and only a line of that one
// event is decoded; nothing but the ids of Brigade's own frames leaves it.
//
// Muse makes an event of each line that the monitor prints, so a message can be
// given in part. It counts when the line after its last one was given too. That
// line alone does not count, because a teammate can write one like it in a text;
// nobody can write a frame's tag.
func (w *watcher) museGiven(ctx context.Context, conversations []string) (ids, found map[string]bool, err error) {
	ids, found = map[string]bool{}, map[string]bool{}
	root, _ := openHostRoot(hostHistoryRoot(config.Host(w.harness), w.environ))
	if root == nil {
		return ids, found, nil
	}
	defer func() { _ = root.Close() }()
	begun, ended := map[string]bool{}, map[string]bool{}
	for _, id := range conversations {
		if !hostSessionID(id) {
			continue
		}
		path := findDatedLog(root, id, true)
		if path == "" {
			continue
		}
		f, _ := openHostPath(root, path, false)
		if f == nil {
			continue
		}
		err := drainedIn(ctx, f, id, begun, ended)
		_ = f.Close()
		if err != nil {
			return nil, nil, err
		}
		found[id] = true
	}
	for id := range begun {
		if ended[id] {
			ids[id] = true
		}
	}
	return ids, found, nil
}

func drainedIn(ctx context.Context, f io.Reader, id string, begun, ended map[string]bool) error {
	r := bufio.NewReaderSize(f, 1<<20)
	var line []byte
	over := false
	for {
		if err := ctx.Err(); err != nil {
			return err
		}
		chunk, err := r.ReadSlice('\n')
		if over = over || len(line)+len(chunk) > museLineBytes; !over {
			line = append(line, chunk...)
		}
		if errors.Is(err, bufio.ErrBufferFull) {
			continue
		}
		if !over && bytes.Contains(line, drainedMark) {
			for _, text := range drainedTexts(line, id) {
				for _, one := range frame.WrittenIDs(text) {
					begun[one] = true
				}
				for _, one := range inbound.EndedIDs(text) {
					ended[one] = true
				}
			}
		}
		if errors.Is(err, io.EOF) {
			return nil
		}
		if err != nil {
			return err
		}
		line, over = line[:0], false
	}
}

func drainedTexts(line []byte, id string) []string {
	var rec struct {
		Stream struct {
			ID string `json:"id"`
		} `json:"stream"`
		Payload struct {
			Event struct {
				Kind     string `json:"kind"`
				Snapshot struct {
					Body     string `json:"body"`
					Segments []struct {
						Text string `json:"text"`
					} `json:"delivery_segments"`
				} `json:"delivery_snapshot"`
			} `json:"event"`
		} `json:"payload"`
	}
	if json.Unmarshal(line, &rec, hostJSON) != nil || rec.Stream.ID != id || rec.Payload.Event.Kind != drainedKind {
		return nil
	}
	texts := []string{rec.Payload.Event.Snapshot.Body}
	for _, s := range rec.Payload.Event.Snapshot.Segments {
		texts = append(texts, s.Text)
	}
	return texts
}
