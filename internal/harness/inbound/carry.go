package inbound

import (
	"bufio"
	"encoding/json/v2"
	"errors"
	"io"
	"io/fs"
	"maps"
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
// each sink that a watcher of this kind wrote, the conversations that the session
// went through since, in order, until all it holds was read or carried over. A
// sink it does not name was written by an older Brigade: what of it was read
// cannot be told, so it is left alone.

const (
	conversationsName     = "conversations.json"
	maxConversationsBytes = 4 << 20
	// maxConversations bounds the conversations of one sink, and maxNamedSinks
	// the sinks: the newest stay.
	maxConversations = 64
	maxNamedSinks    = 256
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
	names := slices.Sorted(maps.Keys(c.Sinks))
	for _, n := range names[:max(0, len(names)-maxNamedSinks)] {
		delete(c.Sinks, n)
	}
	data, err := json.Marshal(c, json.Deterministic(true))
	if err != nil {
		return err
	}
	return adapterkit.WriteAtomicMode(filepath.Join(dir, conversationsName), append(data, '\n'), 0o600)
}

// goOn says that the session is in conversation from now on, and writes sink.
// Every sink that is named still learns of it. One that the session comes back
// to is named again.
func (c conversations) goOn(sink, conversation string) {
	if conversation == "" {
		return
	}
	if c.Sinks[sink] == nil {
		c.Sinks[sink] = []string{}
	}
	for name, ids := range c.Sinks {
		if len(ids) == 0 || ids[len(ids)-1] != conversation {
			ids = append(ids, conversation)
			c.Sinks[name] = ids[max(0, len(ids)-maxConversations):]
		}
	}
}

// stayedIn says that the session has not left conversation since it came to it,
// as far as the sink's names go back.
func (c conversations) stayedIn(sink, conversation string) bool {
	ids := c.Sinks[sink]
	return len(ids) > 0 && slices.Index(ids, conversation) == len(ids)-1
}

// NoteConversation writes down that sink is written for conversation from now
// on, beside those it was written for before.
func NoteConversation(sink, conversation string) error {
	dir, name := filepath.Split(sink)
	if !validSinkName(name) {
		return nil
	}
	c := readConversations(dir)
	c.goOn(name, conversation)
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

// Journals are the host's own records of its conversations. Found says which of
// these have one, and Given the ids of the messages that they show with the
// model, as a frame writes them. waiting is those that the model did not have
// yet and that stand in the host's own queue of the conversation resumed: the
// host itself gives them, as long as that conversation goes on.
type Journals interface {
	Found(conversations []string) map[string]bool
	Given(conversations []string, resumed string) (given, waiting map[string]bool, err error)
}

// CarryOver appends to sink, a new watcher's, what the session's older sinks
// hold that the model was not given, oldest first, each message once, and says
// how many it was. The journals are those of the conversations that the sinks
// were written for. sink is there before they are read, so that a follower that
// begins meanwhile does not print an old one from its beginning.
//
// What waits in the host's own queue is not carried, or it would be read twice,
// and its sink stays named: when the conversation is cleared before the host gave
// it, a later watcher carries it. A queue counts only where the session has not left
// the conversation since. Whether a host still gives it after that is not known,
// and a message that comes twice is better than one that never does.
//
// left is how many sinks were left as they are: the journal of one of their
// conversations was not found, so nothing says what of them was read, or the
// sink itself cannot be read. They stay named, so that a later watcher carries
// them when it can. When
// all are left so, sink is not made, and a follower reads the newest old one as
// it always did. A notice, which has no id, is not carried.
func CarryOver(sink, conversation string, journals Journals) (carried, left int, err error) {
	dir, name := filepath.Split(sink)
	if !validSinkName(name) {
		return 0, 0, nil
	}
	c := readConversations(dir)
	var old, asked []string
	for _, n := range sinkNames(dir) {
		if ids, ok := c.Sinks[n]; ok && n != name {
			old = append(old, n)
			asked = append(asked, ids...)
		}
	}
	if len(old) == 0 {
		return 0, 0, NoteConversation(sink, conversation)
	}
	slices.Sort(asked)
	found := journals.Found(slices.Compact(asked))
	all := len(old)
	old = slices.DeleteFunc(old, func(o string) bool {
		return slices.ContainsFunc(c.Sinks[o], func(id string) bool { return !found[id] })
	})
	left = all - len(old)
	if len(old) == 0 {
		return 0, left, NoteConversation(sink, conversation)
	}
	if err := appendToSink(sink, nil); err != nil {
		return 0, left, err
	}
	asked = slices.DeleteFunc(slices.Collect(maps.Keys(found)), func(id string) bool { return !found[id] })
	slices.Sort(asked)
	done, waiting, err := journals.Given(asked, conversation)
	if err != nil {
		return 0, left, err
	}
	// A run that ended half way left some here already.
	if _, _, err := unreadIn(sink, done, nil); err != nil {
		return 0, left, err
	}
	var lines []byte
	var gone []string
	for _, o := range old {
		queued := waiting
		if !c.stayedIn(o, conversation) {
			queued = nil
		}
		more, waits, err := unreadIn(filepath.Join(dir, o), done, queued)
		if err != nil {
			// It stays named, and keeps nothing of the others back.
			left++
			continue
		}
		if !waits {
			gone = append(gone, o)
		}
		for _, line := range more {
			lines = append(lines, line...)
			carried++
		}
	}
	if err := appendToSink(sink, lines); err != nil {
		return 0, left, err
	}
	// Read again: another watcher may have written it meanwhile.
	c = readConversations(dir)
	for _, o := range gone {
		delete(c.Sinks, o)
	}
	c.goOn(name, conversation)
	return carried, left, writeConversations(dir, c)
}

// unreadIn is each message's line of one sink that neither done nor queued has,
// and puts it into done once the whole sink is read. waits says that one of the
// sink's messages is in queued and not in done.
func unreadIn(path string, done, queued map[string]bool) (out [][]byte, waits bool, err error) {
	f, err := adapterkit.OpenNoFollow(path, os.O_RDONLY, 0)
	if errors.Is(err, fs.ErrNotExist) {
		return nil, false, nil
	}
	if err != nil {
		return nil, false, err
	}
	defer func() { _ = f.Close() }()
	info, err := f.Stat()
	if err != nil || !info.Mode().IsRegular() {
		return nil, false, errors.New("inbound: the sink is not a regular file")
	}
	seen := map[string]bool{}
	r := bufio.NewReaderSize(f, 64<<10)
	for {
		line, whole, _, err := readLine(r)
		if !whole {
			if err != nil && !errors.Is(err, io.EOF) {
				return nil, false, err
			}
			maps.Copy(done, seen)
			return out, waits, nil
		}
		var rec SinkRecord
		if len(line) == 0 || json.Unmarshal(line, &rec) != nil || rec.MessageID == "" {
			continue
		}
		id := frame.WrittenID(rec.MessageID)
		if done[id] || seen[id] {
			continue
		}
		if queued[id] {
			waits = true
			continue
		}
		seen[id] = true
		out = append(out, append(slices.Clone(line), '\n'))
	}
}

// appendToSink appends whole lines to a sink, 0600, and makes it when it is not
// there. A line that an earlier write did not finish is closed first, so that
// it takes none of these with it.
func appendToSink(path string, lines []byte) error {
	f, err := adapterkit.OpenNoFollow(path, os.O_CREATE|os.O_RDWR|os.O_APPEND, 0o600)
	if err != nil {
		return err
	}
	if len(lines) > 0 {
		if err = closeTornLine(f, &lines); err == nil {
			_, err = f.Write(lines)
		}
		if err == nil {
			err = f.Sync()
		}
	}
	return errors.Join(err, f.Close())
}

func closeTornLine(f *os.File, lines *[]byte) error {
	info, err := f.Stat()
	if err != nil || info.Size() == 0 {
		return err
	}
	last := make([]byte, 1)
	if _, err := f.ReadAt(last, info.Size()-1); err != nil {
		return err
	}
	if last[0] != '\n' {
		*lines = append([]byte{'\n'}, *lines...)
	}
	return nil
}
