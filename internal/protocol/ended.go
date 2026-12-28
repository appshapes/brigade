package protocol

import (
	"strconv"
	"time"
)

// MaxEndedUnread is the most messages one `ended_unread` event names. A
// backend that holds more says the last that ended.
const MaxEndedUnread = 100

// EndedUnread is what is left of a message whose recipient never
// acknowledged it in the time an unread one is kept (4.4.9, 4.5.9): what
// the member that sent it is told, and never the text or the summary.
type EndedUnread struct {
	MessageID            string    `json:"message_id"`
	SenderSessionID      string    `json:"sender_session_id"`
	SenderSessionName    string    `json:"sender_session_name,omitzero"`
	RecipientSessionID   string    `json:"recipient_session_id"`
	RecipientSessionName string    `json:"recipient_session_name,omitzero"`
	RecipientHumanLabel  string    `json:"recipient_human_label,omitzero"`
	CreatedAt            time.Time `json:"created_at"`
}

// Validate implements Validator.
func (e *EndedUnread) Validate() error { return e.validate("") }

func (e *EndedUnread) validate(prefix string) error {
	for _, m := range []struct{ name, value string }{
		{"message_id", e.MessageID},
		{"sender_session_id", e.SenderSessionID},
		{"recipient_session_id", e.RecipientSessionID},
	} {
		if err := requireString(prefix+m.name, m.value); err != nil {
			return err
		}
	}
	return requireTime(prefix+"created_at", e.CreatedAt)
}

// WatchEndedUnread is the `ended_unread` event of `message watch` (4.4.9):
// every message of the member's that ended unread and that this session is
// to tell its user of. It says the whole list each time, so an empty one
// says that nothing is left to tell. The session acknowledges the ids once
// its user was told.
type WatchEndedUnread struct {
	Event    string        `json:"event"`
	Messages []EndedUnread `json:"messages"`
}

// Validate implements Validator.
func (w *WatchEndedUnread) Validate() error {
	if err := oneOf("event", w.Event, EventEndedUnread); err != nil {
		return err
	}
	for i := range w.Messages {
		if err := w.Messages[i].validate("messages[" + strconv.Itoa(i) + "]."); err != nil {
			return err
		}
	}
	return nil
}
