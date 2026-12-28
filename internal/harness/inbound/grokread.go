package inbound

import (
	"encoding/json/v2"
	"errors"
	"io"
	"io/fs"
	"os"
	"path/filepath"
	"strings"

	"github.com/appshapes/brigade/internal/adapterkit"
)

// How far a Grok Build session has read (work item 733, ADR 0104). The model
// takes its messages in pages and gives each page's cursor back to get the
// next one, which shows that it had the page. `brigade inbox read` writes down
// here how far each sink is read, one file for the whole Brigade session, so
// that a reading that begins again with no cursor goes on from there: after a
// resume, in the same process or in another, what waited is read.

const (
	grokReadsName     = "grok-read.json"
	maxGrokReadsBytes = 4 << 20
	grokDirPrefix     = "grok-"
)

// GrokReads says of each of a session's sinks, by its name, up to where it is
// read. A sink that is not named is not read at all.
type GrokReads struct {
	Files map[string]int64 `json:"files"`
}

// ReadGrokReads is what was written down for the session, and whether anything
// was. A file that cannot be understood says that nothing is read: a message
// that comes twice is better than one that never does.
func ReadGrokReads(stateDir, sessionID string) (GrokReads, bool) {
	none := GrokReads{Files: map[string]int64{}}
	f, err := adapterkit.OpenNoFollow(filepath.Join(SinkDir(stateDir, sessionID), grokReadsName), os.O_RDONLY, 0)
	if err != nil {
		return none, !errors.Is(err, fs.ErrNotExist)
	}
	defer func() { _ = f.Close() }()
	var r GrokReads
	data, err := io.ReadAll(io.LimitReader(f, maxGrokReadsBytes))
	if err != nil || json.Unmarshal(data, &r) != nil || r.Files == nil {
		return none, true
	}
	return r, true
}

// FirstGrokReads is what holds for a session that an older Brigade began and
// that has nothing written down: nothing says what of its other incarnations'
// folders was read, so they are left alone.
func FirstGrokReads(stateDir, sessionID, incarnation string) GrokReads {
	r := GrokReads{Files: map[string]int64{}}
	for _, from := range grokIncarnations(stateDir, sessionID) {
		if from == incarnation {
			continue
		}
		for name, size := range grokSinkSizes(GrokSinkDir(stateDir, sessionID, from)) {
			r.Files[name] = size
		}
	}
	return r
}

// Write writes r down.
func (r GrokReads) Write(stateDir, sessionID string) error {
	data, err := json.Marshal(r, json.Deterministic(true))
	if err != nil {
		return err
	}
	return adapterkit.WriteAtomicMode(filepath.Join(SinkDir(stateDir, sessionID), grokReadsName), append(data, '\n'), 0o600)
}

// TakeOverGrokSinks moves into incarnation's folder the sinks of the session's
// other incarnations that are not read to their end. Their processes have
// ended: a native session that another live process holds is refused before.
//
// A sink that cannot be moved stays and is still not read, so the next start
// tries it again; whatever else lies in a folder is left there.
func TakeOverGrokSinks(stateDir, sessionID, incarnation string) error {
	reads, known := ReadGrokReads(stateDir, sessionID)
	if !known {
		if err := adapterkit.MkdirPrivate(SinkDir(stateDir, sessionID)); err != nil {
			return err
		}
		return FirstGrokReads(stateDir, sessionID, incarnation).Write(stateDir, sessionID)
	}
	own := GrokSinkDir(stateDir, sessionID, incarnation)
	var failed error
	for _, from := range grokIncarnations(stateDir, sessionID) {
		if from == incarnation {
			continue
		}
		dir := GrokSinkDir(stateDir, sessionID, from)
		for name, size := range grokSinkSizes(dir) {
			if size > reads.Files[name] {
				failed = errors.Join(failed, moveGrokSink(dir, own, name))
			}
		}
	}
	return failed
}

func moveGrokSink(from, to, name string) error {
	info, err := os.Lstat(filepath.Join(from, name))
	if err != nil {
		return err
	}
	if err := privateRegular(info); err != nil {
		return err
	}
	if err := adapterkit.MkdirPrivate(to); err != nil {
		return err
	}
	target, err := uniqueSinkName(to, name)
	if err != nil {
		return err
	}
	return os.Rename(filepath.Join(from, name), filepath.Join(to, target))
}

// grokIncarnations are the incarnations that have a folder of sinks.
func grokIncarnations(stateDir, sessionID string) []string {
	entries, _ := os.ReadDir(SinkDir(stateDir, sessionID))
	var out []string
	for _, e := range entries {
		if one, ok := strings.CutPrefix(e.Name(), grokDirPrefix); ok && e.IsDir() && hexIncarnation(one) {
			out = append(out, one)
		}
	}
	return out
}

// grokSinkSizes are the sinks of a folder, with those that a move had to
// rename, and their sizes.
func grokSinkSizes(dir string) map[string]int64 {
	entries, _ := os.ReadDir(dir)
	out := map[string]int64{}
	for _, e := range entries {
		if info, err := e.Info(); err == nil && info.Mode().IsRegular() && strings.HasSuffix(e.Name(), sinkSuffix) {
			out[e.Name()] = info.Size()
		}
	}
	return out
}
