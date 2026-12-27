package boardexchange

import (
	"bufio"
	"bytes"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"io"
	"io/fs"
	"os"
	"strconv"
	"strings"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/protocol"
)

// The list of the files the server has is one file of lines, added to and
// never written again but to start over:
//
//	brigade board exchange 1
//	<32 hex digits> <path>
//	cursor <a quoted string> [more]
//
// The digits are the first half of the content's SHA-256. A cursor stands
// for every line above it, and ends in `more` when the server had more
// behind it. A last line that a crash cut short is cut off, and what it
// said is read from the server again.
const listHeader = "brigade board exchange 1"

// A hash is the first half of a content's SHA-256.
type hash [16]byte

func hashOf(content string) hash {
	sum := sha256.Sum256([]byte(content))
	return hash(sum[:16])
}

// list is the file, open for more, and what it says. whole says that the
// server's board was read to its end.
type list struct {
	f      *os.File
	has    map[string]hash
	cursor string
	whole  bool
	size   int64        // where the next line goes
	buf    bytes.Buffer // what add has said and save has not written
}

// readList reads a list without holding the lock: another process may be
// adding to it.
func readList(path string) (*list, error) {
	f, err := adapterkit.OpenNoFollow(path, os.O_RDONLY, 0)
	if err != nil {
		return nil, err
	}
	defer func() { _ = f.Close() }()
	l := &list{}
	_, err = l.load(f)
	return l, err
}

// openList opens the list, or starts one.
func openList(path string) (*list, error) {
	f, err := adapterkit.OpenNoFollow(path, os.O_RDWR|os.O_CREATE, 0o600)
	if err != nil {
		return nil, err
	}
	l := &list{f: f}
	if err := l.reopen(); err != nil {
		_ = f.Close()
		return nil, err
	}
	return l, nil
}

// reopen reads the file again and cuts off what a crash or a full disk
// left of a last line, so that the next line begins one.
func (l *list) reopen() error {
	if _, err := l.f.Seek(0, io.SeekStart); err != nil {
		return err
	}
	good, err := l.load(l.f)
	if err != nil {
		return err
	}
	if good == 0 {
		return l.reset()
	}
	l.size = good
	return l.f.Truncate(good)
}

// load reads the lines up to the first that is not one, and answers where
// the last good one ends: 0 for a file that is no list.
func (l *list) load(r io.Reader) (good int64, err error) {
	l.has, l.cursor, l.whole = map[string]hash{}, "", false
	br := bufio.NewReaderSize(r, 64<<10)
	for first := true; ; first = false {
		line, err := br.ReadString('\n')
		if errors.Is(err, io.EOF) {
			return good, nil
		}
		if err != nil {
			return 0, err
		}
		text := strings.TrimSuffix(line, "\n")
		if first {
			if text != listHeader {
				return 0, nil
			}
		} else if !l.line(text) {
			return good, nil
		}
		good += int64(len(line))
	}
}

func (l *list) line(text string) bool {
	word, rest, ok := strings.Cut(text, " ")
	if !ok {
		return false
	}
	if word == "cursor" {
		quoted, more := strings.CutSuffix(rest, " more")
		cursor, err := strconv.Unquote(quoted)
		if err != nil || cursor == "" {
			return false
		}
		l.cursor, l.whole = cursor, !more
		return true
	}
	var h hash
	if len(word) != 2*len(h) || !protocol.ValidBoardPath(rest) {
		return false
	}
	if _, err := hex.Decode(h[:], []byte(word)); err != nil {
		return false
	}
	l.has[rest] = h
	return true
}

// add says that the server has a file; save writes it.
func (l *list) add(path string, h hash) {
	if l.has[path] == h {
		return
	}
	l.has[path] = h
	l.buf.WriteString(hex.EncodeToString(h[:]) + " " + path + "\n")
}

// save writes what add said and the cursor behind it.
func (l *list) save(cursor string, whole bool) error {
	if cursor == l.cursor && whole == l.whole && l.buf.Len() == 0 || cursor == "" && l.buf.Len() == 0 {
		return nil
	}
	if cursor != "" {
		l.buf.WriteString("cursor " + strconv.Quote(cursor))
		if !whole {
			l.buf.WriteString(" more")
		}
		l.buf.WriteString("\n")
	}
	n, err := l.f.WriteAt(l.buf.Bytes(), l.size)
	l.buf.Reset()
	if err != nil {
		// What is known is what the file says.
		return errors.Join(err, l.reopen())
	}
	l.size += int64(n)
	l.cursor, l.whole = cursor, whole && cursor != ""
	return nil
}

// reset starts the list over.
func (l *list) reset() error {
	l.has, l.cursor, l.whole = map[string]hash{}, "", false
	l.buf.Reset()
	if err := l.f.Truncate(0); err != nil {
		return err
	}
	n, err := l.f.WriteAt([]byte(listHeader+"\n"), 0)
	l.size = int64(n)
	return err
}

func (l *list) close() { _ = l.f.Close() }

// readFull is io.ReadFull with a file that shrank while it was read as one
// that is gone.
func readFull(r io.Reader, data []byte) (int, error) {
	n, err := io.ReadFull(r, data)
	if errors.Is(err, io.ErrUnexpectedEOF) || errors.Is(err, io.EOF) && len(data) > 0 {
		return n, fs.ErrNotExist
	}
	return n, err
}
