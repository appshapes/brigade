package transcript

import (
	"bytes"
	"encoding/json/jsontext"
	"encoding/json/v2"
	"strings"
	"time"

	"github.com/appshapes/brigade/internal/harness/frame"
)

// This file is the second thing the reader looks for (work item 730, ADR
// 0103): what the record says of the messages Brigade itself handed to the
// session. It looks at a line only when the line carries Brigade's own frame,
// and takes the frame's message id out of it and nothing else.
//
// Measured on Claude Code 2.1.358 (docs/experiments/E23-accepted-messages.md):
//
//   - `queue-operation` with operation "enqueue": Claude Code took the message
//     and it waits. It is within a fifth of a second of the hand-over.
//   - `queue-operation` with another operation: it waits no more. One that went
//     to the model has its own line right after.
//   - `attachment` of type "queued_command", or `user` with the text itself: the
//     message went to the model. This is what "it stands there" means.
//   - `system` that begins "Held peer message": Claude Code keeps it from the
//     model until its user's setting lets it through; the preview has the id.
//
// A message that Claude Code drops because too many wait has no line with its
// id, and one that a refuse setting turns away has none at all.

// A Stage is how far one message of Brigade came, as a line of the record says.
type Stage int

// The stages.
const (
	// StageQueued: Claude Code has it waiting.
	StageQueued Stage = iota + 1
	// StageLeft: it waits there no more, and this line does not say that the
	// model got it.
	StageLeft
	// StageHeld: Claude Code's own setting keeps it from the model.
	StageHeld
	// StageRead: it went to the model.
	StageRead
)

// A Mark is one stage of one message. ID is the id as the frame writes it
// (frame.WrittenID).
type Mark struct {
	ID    string
	Stage Stage
	// At is when the line was written; zero when it does not say.
	At time.Time
}

const (
	typeQueueOperation = "queue-operation"
	typeUser           = "user"
	typeSystem         = "system"
	operationEnqueue   = "enqueue"
	attachmentQueued   = "queued_command"
	heldPrefix         = "Held peer message"
)

var frameTag = []byte(frame.OpenTag[1:])

// A markRecord is what is decoded of a line that carries the frame's tag.
type markRecord struct {
	Type        string         `json:"type"`
	Timestamp   string         `json:"timestamp"`
	IsSidechain bool           `json:"isSidechain"`
	IsSummary   bool           `json:"isCompactSummary"`
	Operation   string         `json:"operation"`
	Content     jsontext.Value `json:"content"`
	Message     *struct {
		Content jsontext.Value `json:"content"`
	} `json:"message"`
	Attachment *struct {
		Type   string         `json:"type"`
		Prompt jsontext.Value `json:"prompt"`
	} `json:"attachment"`
}

// marksOf reads the marks of one line; nil for nearly every line there is.
func marksOf(line []byte) []Mark {
	if !bytes.Contains(line, frameTag) {
		return nil
	}
	var rec markRecord
	if err := json.Unmarshal(line, &rec, lenient); err != nil || rec.IsSidechain || rec.IsSummary {
		return nil
	}
	at, _ := time.Parse(time.RFC3339, rec.Timestamp)
	marks := func(stage Stage, text string) []Mark { return marksIn(text, stage, at) }
	switch rec.Type {
	case typeQueueOperation:
		if rec.Operation == operationEnqueue {
			return marks(StageQueued, texts(rec.Content))
		}
		return marks(StageLeft, texts(rec.Content))
	case typeAttachment:
		if rec.Attachment != nil && rec.Attachment.Type == attachmentQueued {
			return marks(StageRead, texts(rec.Attachment.Prompt))
		}
	case typeUser:
		if rec.Message != nil {
			return marks(StageRead, texts(rec.Message.Content))
		}
	case typeSystem:
		if t := texts(rec.Content); strings.HasPrefix(t, heldPrefix) {
			return marks(StageHeld, t)
		}
	}
	return nil
}

// texts is the text of a content member: the string it is, or its text blocks.
// The block of a tool's result is left out: a command that prints a frame has
// not given the model a message.
func texts(v jsontext.Value) string {
	if v.Kind() == '"' {
		var s string
		_ = json.Unmarshal(v, &s, lenient)
		return s
	}
	var blocks []struct {
		Type string `json:"type"`
		Text string `json:"text"`
	}
	if v.Kind() != '[' || json.Unmarshal(v, &blocks, lenient) != nil {
		return ""
	}
	var b strings.Builder
	for _, one := range blocks {
		if one.Type == "text" {
			b.WriteString(one.Text)
			b.WriteByte('\n')
		}
	}
	return b.String()
}

// marksIn names every frame in text. A body cannot carry a frame of its own: the
// sanitiser has taken the tag out of it.
func marksIn(text string, stage Stage, at time.Time) []Mark {
	var out []Mark
	for _, id := range frame.WrittenIDs(text) {
		out = append(out, Mark{ID: id, Stage: stage, At: at})
	}
	return out
}

// TakeMarks returns the marks read since the last call, in the record's order,
// and forgets them.
func (r *Reader) TakeMarks() []Mark {
	out := r.marks
	r.marks = nil
	return out
}
