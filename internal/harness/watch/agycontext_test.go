package watch

import (
	"math"
	"os"
	"path/filepath"
	"testing"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/harness/config"
)

// TestAgyContextIsTheLastResponsesInput: the two input counts of the last
// response that has both, and nothing of any other record (work item 534).
func TestAgyContextIsTheLastResponsesInput(t *testing.T) {
	t.Parallel()
	const before = `{"type":"PLANNER_RESPONSE","input_tokens":2500,"cache_read_tokens":26500,"output_tokens":120}`
	for name, tc := range map[string]struct {
		line string
		want int
	}{
		"cached":              {`{"type":"PLANNER_RESPONSE","input_tokens":2000,"cache_read_tokens":29000,"output_tokens":9}`, 31000},
		"cold cache":          {`{"type":"PLANNER_RESPONSE","input_tokens":32000,"cache_read_tokens":0}`, 32000},
		"canceled":            {`{"type":"PLANNER_RESPONSE","status":"CANCELED","input_tokens":1,"cache_read_tokens":30000}`, 30001},
		"compaction's call":   {`{"type":"CHECKPOINT","input_tokens":520415,"cache_read_tokens":0}`, 29000},
		"another record":      {`{"type":"GENERIC","input_tokens":1,"cache_read_tokens":1}`, 29000},
		"no counts":           {`{"type":"PLANNER_RESPONSE","model":"m"}`, 29000},
		"no cache count":      {`{"type":"PLANNER_RESPONSE","input_tokens":7}`, 29000},
		"negative":            {`{"type":"PLANNER_RESPONSE","input_tokens":-7,"cache_read_tokens":0}`, 29000},
		"a string":            {`{"type":"PLANNER_RESPONSE","input_tokens":"7","cache_read_tokens":0}`, 29000},
		"nested counts":       {`{"type":"PLANNER_RESPONSE","tool_calls":[{"input_tokens":1,"cache_read_tokens":1}]}`, 29000},
		"not JSON":            {`{"type":"PLANNER_RESPONSE","input_tokens":7`, 29000},
		"a sum past an int":   {`{"type":"PLANNER_RESPONSE","input_tokens":9223372036854775807,"cache_read_tokens":2}`, math.MaxInt},
		"a count past an int": {`{"type":"PLANNER_RESPONSE","input_tokens":0,"cache_read_tokens":99999999999999999999}`, math.MaxInt},
	} {
		var r hostFactsReader
		r.applyAgy([]byte(before))
		r.applyAgy([]byte(tc.line))
		if !r.facts.hasContext || r.facts.tokens != tc.want {
			t.Errorf("%s: %d (%v), want %d", name, r.facts.tokens, r.facts.hasContext, tc.want)
		}
	}
}

// TestTheWatcherReadsAnAgyConversationsContext: the reader as the heartbeat
// asks it, with and without each of the conversation's two files, through a
// line half written, a compaction and a replaced file.
func TestTheWatcherReadsAnAgyConversationsContext(t *testing.T) {
	t.Parallel()
	home := t.TempDir()
	environ := []string{adapterkit.HomeVar + "=" + home}
	const id = "fb2d2cb6-0653-4345-8a87-f6e959887af3"
	path := filepath.Join(home, ".gemini", "antigravity-cli", "brain", id, ".system_generated", "logs", "transcript.jsonl")
	write := func(body string) {
		t.Helper()
		if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(path, []byte(body), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	r := &hostFactsReader{host: config.HostAntigravity, root: config.HostAntigravity.HistoryRoot(environ), id: id}
	expect := func(step, name string, tokens int) {
		t.Helper()
		want := localHostFacts{name: name, tokens: tokens, hasContext: tokens > 0}
		if got := r.refresh(); got != want {
			t.Fatalf("%s: %+v, want %+v", step, got, want)
		}
	}
	const first = `{"type":"PLANNER_RESPONSE","input_tokens":1000,"cache_read_tokens":20000}` + "\n"
	const second = `{"type":"PLANNER_RESPONSE","input_tokens":2000,"cache_read_tokens":21000}` + "\n"

	expect("no file", "", 0)
	writeAnnotation(t, home, id, `title:"a title"`)
	expect("a title and no transcript", "a title", 0)
	write(first + second[:40])
	expect("a line half written", "a title", 21000)
	write(first + second)
	expect("the line whole", "a title", 23000)
	compacted := first + second + `{"type":"CHECKPOINT","input_tokens":23500,"cache_read_tokens":0}` + "\n"
	write(compacted)
	expect("compacted, no response yet", "a title", 23000)
	write(compacted + `{"type":"PLANNER_RESPONSE","input_tokens":5000,"cache_read_tokens":0}` + "\n")
	expect("the response after it", "a title", 5000)
	write(first)
	expect("a shorter file", "a title", 21000)
	if err := os.Remove(path); err != nil {
		t.Fatal(err)
	}
	expect("the transcript gone", "a title", 21000)

	const untitled = "a552ea89-0e74-49fd-9649-3ac8418fb644"
	path = filepath.Join(home, ".gemini", "antigravity-cli", "brain", untitled, ".system_generated", "logs", "transcript.jsonl")
	write(first)
	r = &hostFactsReader{host: config.HostAntigravity, root: config.HostAntigravity.HistoryRoot(environ), id: untitled}
	expect("a transcript and no title", "", 21000)
}
