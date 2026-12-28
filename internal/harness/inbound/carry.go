package inbound

import (
	"bufio"
	"encoding/json/v2"
	"errors"
	"io"
	"io/fs"
	"os"
	"path/filepath"
	"slices"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/harness/frame"
)

// What an ended watcher's sink still holds (work item 733, ADR 0104). On a
// host whose follower reads the newest sink from its beginning, a message that
// was written there and never read (the session was killed) would stay in the
// file that nobody reads any more. So a new watcher begins its own sink with
// the messages of the ones before it that the model was not given. The host's
// own journal says which it was given; the follower cannot, because the shell
// it runs in may write nothing.
//
// A Brigade session can go through several conversations of its host (/clear),
// each with a journal of its own. A file beside the sinks therefore names, for
// each sink that a watcher of this kind wrote, the conversations it was written
// for. A sink it does not name was written by an older Brigade: what of it was
// read cannot be told, so it is left alone.

const (
	conversationsName     = "conversations.json"
	maxConversationsBytes = 64 << 10
	// maxConversations bounds the conversations of one sink: the newest stay.
	maxConversations = 64
)

// conversations is what conversationsName holds.
type conversations struct {
	Sinks map[string][]string `json:"sinks"`
}

func readConversations(dir string) conversations {
	c := conversations{}
	if f, err := adapterkit.OpenNoFollow(filepath.Join(dir, conversationsName), os.O_RDONLY, 0); err == nil {
		data, rerr := io.ReadAll(io.LimitReader(f, maxConversationsBytes))
		_ = f.Close()
		if rerr != nil || json.Unmarshal(data, &c) != nil {
			c = conversations{}
		}
	}
	if c.Sinks == nil {
		c.Sinks = map[string][]string{}
	}
	return c
}

func writeConversations(dir string, c conversations) error {
	data, err := json.Marshal(c, json.Deterministic(true))
	if err != nil {
		return err
	}
	return adapterkit.WriteAtomicMode(filepath.Join(dir, conversationsName), append(data, '\n'), 0o600)
}

func (c conversations) add(sink, conversation string) {
	ids := c.Sinks[sink]
	if conversation == "" || slices.Contains(ids, conversation) {
		return
	}
	ids = append(ids, conversation)
	c.Sinks[sink] = ids[max(0, len(ids)-maxConversations):]
}

// NoteConversation writes down that sink is written for conversation from now
// on, beside those it was written for before.
func NoteConversation(sink, conversation string) error {
	dir, name := filepath.Split(sink)
	if !validSinkName(name) {
		return nil
	}
	c := readConversations(dir)
	c.add(name, conversation)
	return writeConversations(dir, c)
}

// HideOldSinks makes sink exist where an older one does, so that a follower
// does not read an older one from its beginning again.
func HideOldSinks(sink string) error {
	dir, name := filepath.Split(sink)
	if !validSinkName(name) || !slices.ContainsFunc(sinkNames(dir), func(n string) bool { return n < name }) {
		return nil
	}
	return appendToSink(sink, nil)
}

// CarryOver appends to sink, a new watcher's, what the session's older sinks
// hold that the model was not given, oldest first, each message once, and says
// how many it was. given is asked once, for all the conversations those sinks
// were written for, and answers the ids of the messages that the host's
// journals show with the model, as a frame writes them. A notice, which has no
// id, is not carried. What it carried it does not carry again.
func CarryOver(sink, conversation string, given func(conversations []string) map[string]bool) (int, error) {
	dir, name := filepath.Split(sink)
	if !validSinkName(name) {
		return 0, nil
	}
	c := readConversations(dir)
	var old, asked []string
	for _, n := range sinkNames(dir) {
		if ids, ok := c.Sinks[n]; ok && n != name {
			old = append(old, n)
			asked = append(asked, ids...)
		}
	}
	c.add(name, conversation)
	if len(old) == 0 {
		return 0, writeConversations(dir, c)
	}
	if conversation != "" {
		asked = append(asked, conversation)
	}
	slices.Sort(asked)
	done := given(slices.Compact(asked))
	if done == nil {
		done = map[string]bool{}
	}
	// A run that ended half way left some here already.
	if _, err := unreadIn(sink, done); err != nil {
		return 0, err
	}
	var lines []byte
	n := 0
	for _, o := range old {
		more, err := unreadIn(filepath.Join(dir, o), done)
		if err != nil {
			return 0, err
		}
		for _, line := range more {
			lines = append(lines, line...)
			n++
		}
	}
	if err := appendToSink(sink, lines); err != nil {
		return 0, err
	}
	c.Sinks = map[string][]string{name: c.Sinks[name]}
	return n, writeConversations(dir, c)
}

// unreadIn is each message's line of one sink that done does not have, and puts
// it there.
func unreadIn(path string, done map[string]bool) ([][]byte, error) {
	f, err := adapterkit.OpenNoFollow(path, os.O_RDONLY, 0)
	if errors.Is(err, fs.ErrNotExist) {
		return nil, nil
	}
	if err != nil {
		return nil, err
	}
	defer func() { _ = f.Close() }()
	info, err := f.Stat()
	if err != nil || !info.Mode().IsRegular() {
		return nil, errors.New("inbound: the sink is not a regular file")
	}
	var out [][]byte
	r := bufio.NewReaderSize(f, 64<<10)
	for {
		line, whole, _, err := readLine(r)
		if !whole {
			if err != nil && !errors.Is(err, io.EOF) {
				return nil, err
			}
			return out, nil
		}
		var rec SinkRecord
		if len(line) == 0 || json.Unmarshal(line, &rec) != nil || rec.MessageID == "" || done[frame.WrittenID(rec.MessageID)] {
			continue
		}
		done[frame.WrittenID(rec.MessageID)] = true
		out = append(out, append(slices.Clone(line), '\n'))
	}
}

// appendToSink appends whole lines to a sink, 0600, and makes it when it is not
// there.
func appendToSink(path string, lines []byte) error {
	f, err := adapterkit.OpenNoFollow(path, os.O_CREATE|os.O_WRONLY|os.O_APPEND, 0o600)
	if err != nil {
		return err
	}
	if len(lines) > 0 {
		n, werr := f.Write(lines)
		if werr == nil && n != len(lines) {
			werr = io.ErrShortWrite
		}
		if werr == nil {
			werr = f.Sync()
		}
		if werr != nil {
			_ = f.Close()
			return werr
		}
	}
	return f.Close()
}
