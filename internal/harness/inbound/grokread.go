package inbound

import (
	"encoding/json/v2"
	"errors"
	"io"
	"io/fs"
	"os"
	"path/filepath"
	"strings"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit"
)

// How far a Grok Build session has read (work item 733, ADR 0104). The model
// takes its messages in pages and gives each page's cursor back to get the
// next one, which shows that it had the page. `brigade inbox read` writes the
// place down here, one file for the whole Brigade session, so that a reading
// that begins again with no cursor goes on from it: after a resume, in the same
// process or in another, what waited is read and nothing is read twice.

const (
	grokPlaceName     = "grok-read.json"
	maxGrokPlaceBytes = 4 << 10
	grokDirPrefix     = "grok-"
)

// A GrokPlace is a place in a session's sinks: everything in the files that
// sort before File is read, and File itself up to End. The zero value is the
// beginning.
type GrokPlace struct {
	File string `json:"file"`
	End  int64  `json:"end"`
}

// Before says whether p comes before q.
func (p GrokPlace) Before(q GrokPlace) bool {
	return p.File < q.File || p.File == q.File && p.End < q.End
}

// ReadGrokPlace is the place written down for the session, and whether one is.
func ReadGrokPlace(stateDir, sessionID string) (GrokPlace, bool) {
	f, err := adapterkit.OpenNoFollow(filepath.Join(SinkDir(stateDir, sessionID), grokPlaceName), os.O_RDONLY, 0)
	if err != nil {
		return GrokPlace{}, false
	}
	defer func() { _ = f.Close() }()
	var p GrokPlace
	data, err := io.ReadAll(io.LimitReader(f, maxGrokPlaceBytes))
	if err != nil || json.Unmarshal(data, &p) != nil || p.End < 0 || filepath.Base(p.File) != p.File || !strings.HasSuffix(p.File, sinkSuffix) {
		return GrokPlace{}, false
	}
	return p, true
}

// WriteGrokPlace writes p down.
func WriteGrokPlace(stateDir, sessionID string, p GrokPlace) error {
	data, err := json.Marshal(p)
	if err != nil {
		return err
	}
	return adapterkit.WriteAtomicMode(filepath.Join(SinkDir(stateDir, sessionID), grokPlaceName), append(data, '\n'), 0o600)
}

// TakeOverGrokSinks moves into incarnation's folder what the folders of the
// session's other incarnations hold and nobody has read. Their processes have
// ended: a native session that another live process holds is refused before.
//
// A session of an older Brigade has no place written down, so nothing says what
// of its folders was read. They are left alone, and the place written down now
// is after them and before whatever incarnation's own folder holds already.
//
// A file that cannot be moved stays, and the next start tries it again.
func TakeOverGrokSinks(stateDir, sessionID, incarnation string, now time.Time) error {
	own := GrokSinkDir(stateDir, sessionID, incarnation)
	place, ok := ReadGrokPlace(stateDir, sessionID)
	if !ok {
		place = GrokPlace{File: filepath.Base(NewSinkPath(stateDir, sessionID, now))}
		if names := grokSinkNames(own); len(names) > 0 {
			place.File = min(place.File, names[0])
		}
		if err := adapterkit.MkdirPrivate(SinkDir(stateDir, sessionID)); err != nil {
			return err
		}
		return WriteGrokPlace(stateDir, sessionID, place)
	}
	entries, err := os.ReadDir(SinkDir(stateDir, sessionID))
	if errors.Is(err, fs.ErrNotExist) {
		return nil
	}
	if err != nil {
		return err
	}
	var failed error
	for _, e := range entries {
		from, ok := strings.CutPrefix(e.Name(), grokDirPrefix)
		if !ok || !e.IsDir() || !hexIncarnation(from) || from == incarnation {
			continue
		}
		names := grokSinkNames(filepath.Join(SinkDir(stateDir, sessionID), e.Name()))
		if len(names) == 0 || names[len(names)-1] < place.File {
			continue // all of it is read
		}
		failed = errors.Join(failed, AdoptGrokSink(stateDir, sessionID, from, incarnation))
	}
	return failed
}

// grokSinkNames are a folder's sinks, oldest first, with those that a move had
// to rename.
func grokSinkNames(dir string) []string {
	entries, err := os.ReadDir(dir)
	if err != nil {
		return nil
	}
	var names []string
	for _, e := range entries {
		if e.Type().IsRegular() && strings.HasSuffix(e.Name(), sinkSuffix) {
			names = append(names, e.Name())
		}
	}
	return names
}
