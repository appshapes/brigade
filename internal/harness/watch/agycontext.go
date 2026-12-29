package watch

import (
	"encoding/json/jsontext"
	"encoding/json/v2"
	"math"
	"os"
	"path/filepath"
)

// readAgyTranscript brings the context in use up to date from the
// conversation's transcript (work item 534, ADR 0117), a file of JSON lines
// that agy appends to.
func (r *hostFactsReader) readAgyTranscript(root *os.File) {
	r.path = filepath.Join("brain", r.id, ".system_generated", "logs", "transcript.jsonl")
	r.refreshLog(root, nil, r.applyAgy)
}

// applyAgy takes the two input counts of a model's response and no other
// member of the line. input_tokens leaves out what came from the cache, so
// the context is the sum. A CHECKPOINT record has counts too, those of the
// call that compacted the conversation: the next response has the context
// after it. A response with no counts (an older agy) leaves the last value.
func (r *hostFactsReader) applyAgy(line []byte) {
	var rec struct {
		Type      string         `json:"type"`
		Input     jsontext.Value `json:"input_tokens"`
		CacheRead jsontext.Value `json:"cache_read_tokens"`
	}
	if json.Unmarshal(line, &rec, hostJSON) != nil || rec.Type != "PLANNER_RESPONSE" {
		return
	}
	input, ok := hostTokenCount(rec.Input)
	cached, cachedOK := hostTokenCount(rec.CacheRead)
	if !ok || !cachedOK {
		return
	}
	if input > math.MaxInt-cached {
		input, cached = math.MaxInt, 0
	}
	r.facts.tokens, r.facts.hasContext = input+cached, true
}
