// Package endedunread is what a session's watcher and its prompt hook share
// of the messages that ended unread (work item 731, ADR 0104): messages of
// this member's that nobody acknowledged in the time the backend keeps an
// unread one, and that its user is told of once.
//
// Two kinds of files, both under ${stateDir}/state, mode 0600:
//
//   - <pid>.ended-unread is the list the backend last said for the session,
//     written by its watcher and read by its prompt hook;
//   - ended-unread/<hash of the message id> says that a prompt has shown that
//     message. It is made with O_EXCL and shared by every session of this
//     machine's member, so two of them that were both told of a third one's
//     message show it once between them.
//
// The watcher acknowledges to the backend what a prompt has shown, and only
// that: a session that ends before its next prompt loses nothing, because the
// backend goes on naming the message to the member's other sessions.
package endedunread

import (
	"crypto/sha256"
	"encoding/hex"
	"encoding/json/v2"
	"errors"
	"fmt"
	"io/fs"
	"os"
	"path/filepath"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/protocol"
)

const (
	// FileVersion is the list's version.
	FileVersion = 1
	// ShownFor is how long the mark of a shown message is kept: longer than
	// the week a backend goes on naming one.
	ShownFor = 8 * 24 * time.Hour

	shownDir = "ended-unread"
)

type document struct {
	Version int `json:"version"`
	// SessionID is the Brigade session the list was said to: a process id is
	// used again, and another session's list is not this one's to show.
	SessionID string                 `json:"session_id"`
	Messages  []protocol.EndedUnread `json:"messages"`
}

// Path is ${stateDir}/state/<pid>.ended-unread.
func Path(stateDir string, pid int) string {
	return filepath.Join(stateDir, "state", fmt.Sprintf("%d.ended-unread", pid))
}

// Write replaces the session's list with what the backend says now; an empty
// one removes the file.
func Write(stateDir string, pid int, sessionID string, messages []protocol.EndedUnread) error {
	path := Path(stateDir, pid)
	messages = messages[max(0, len(messages)-protocol.MaxEndedUnread):]
	if len(messages) == 0 {
		if err := os.Remove(path); err != nil && !errors.Is(err, fs.ErrNotExist) {
			return err
		}
		return nil
	}
	data, err := json.Marshal(document{Version: FileVersion, SessionID: sessionID, Messages: messages})
	if err != nil {
		return err
	}
	if err := adapterkit.MkdirPrivate(filepath.Dir(path)); err != nil {
		return err
	}
	return adapterkit.WriteAtomic(path, append(data, '\n'))
}

// Take returns the messages of the session's list that no prompt has shown,
// oldest first, and marks each as shown. The list stays where it is, for the
// watcher to replace. A message whose mark cannot be made is left out: it is
// said at a later prompt rather than at every one. A missing list, or one
// that was said to another session, is no messages and no error.
func Take(stateDir string, pid int, sessionID string) ([]protocol.EndedUnread, error) {
	data, err := adapterkit.ReadStrict(Path(stateDir, pid))
	if errors.Is(err, fs.ErrNotExist) {
		return nil, nil
	}
	if err != nil {
		return nil, err
	}
	var d document
	if err := json.Unmarshal(data, &d); err != nil || d.Version != FileVersion {
		return nil, errors.New("ended unread: the list is not one this version reads")
	}
	if d.SessionID != sessionID {
		return nil, nil
	}
	if err := adapterkit.MkdirPrivate(filepath.Join(stateDir, "state", shownDir)); err != nil {
		return nil, err
	}
	var out []protocol.EndedUnread
	for i := range d.Messages {
		if d.Messages[i].Validate() != nil {
			continue
		}
		f, err := os.OpenFile(mark(stateDir, d.Messages[i].MessageID), os.O_WRONLY|os.O_CREATE|os.O_EXCL, 0o600)
		if err != nil {
			continue
		}
		_ = f.Close()
		out = append(out, d.Messages[i])
	}
	return out, nil
}

// PutBack takes back the marks of messages that Take gave and that no prompt
// could show after all, so that a later one says them.
func PutBack(stateDir string, messages []protocol.EndedUnread) {
	for i := range messages {
		_ = os.Remove(mark(stateDir, messages[i].MessageID))
	}
}

// Shown reports whether a prompt of this machine's has shown the message.
func Shown(stateDir, messageID string) bool {
	_, err := os.Lstat(mark(stateDir, messageID))
	return err == nil
}

// Prune removes the marks older than ShownFor. Best effort.
func Prune(stateDir string, now time.Time) {
	dir := filepath.Join(stateDir, "state", shownDir)
	entries, err := os.ReadDir(dir)
	if err != nil {
		return
	}
	for _, e := range entries {
		if fi, err := e.Info(); err == nil && fi.Mode().IsRegular() && now.Sub(fi.ModTime()) > ShownFor {
			_ = os.Remove(filepath.Join(dir, e.Name()))
		}
	}
}

// mark is the file that says a message was shown. The id is the backend's
// text, so its hash names the file.
func mark(stateDir, messageID string) string {
	sum := sha256.Sum256([]byte(messageID))
	return filepath.Join(stateDir, "state", shownDir, hex.EncodeToString(sum[:16]))
}
