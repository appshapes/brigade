package inbound

import (
	"encoding/json/v2"
	"errors"
	"io/fs"
	"path/filepath"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit"
)

// OverFileVersion is the schema version of the file of hand-overs.
const OverFileVersion = 1

// maxOverFileBytes bounds what Load reads: some hundred ids.
const maxOverFileBytes = 256 << 10

// OverPath is ${stateDir}/state/over/<StateName>.json: the messages handed
// over to the session's process of which its record does not yet show that the
// model has them (work item 730). Ids and times only, never a word of one.
func OverPath(stateDir, brigadeSessionID string) string {
	return filepath.Join(stateDir, "state", "over", StateName(brigadeSessionID)+".json")
}

// An OverRecord is one message handed over.
type OverRecord struct {
	MessageID string    `json:"message_id"`
	Stage     string    `json:"stage"`
	At        time.Time `json:"at"`
}

// An OverStore keeps the hand-overs across a watcher's restart.
type OverStore interface {
	Load() ([]OverRecord, error)
	Save(records []OverRecord) error
}

type overFile struct {
	Version int `json:"version"`
	// Process names the process they were handed to. What waited with one
	// that is gone is gone with it, so another process begins with none.
	Process  string       `json:"process"`
	Messages []OverRecord `json:"messages"`
}

// A FileOverStore is an OverStore in one 0600 file, written and read on the
// terms of the seen file: one that another user could write is refused, and
// then nothing counts as handed over.
type FileOverStore struct {
	Path string
	// Process is the host's process, by pid and start.
	Process string
}

var (
	errOverFileTooLarge  = errors.New("inbound: the file of hand-overs exceeds the size cap")
	errOverFileMalformed = errors.New("inbound: the file of hand-overs is not one this version reads")
)

// Load returns what was handed to this process; none when the file is missing
// or names another process.
func (s FileOverStore) Load() ([]OverRecord, error) {
	data, err := adapterkit.ReadStrict(s.Path)
	switch {
	case errors.Is(err, fs.ErrNotExist):
		return nil, nil
	case err != nil:
		return nil, err
	case len(data) > maxOverFileBytes:
		return nil, errOverFileTooLarge
	}
	var f overFile
	if json.Unmarshal(data, &f) != nil || f.Version != OverFileVersion {
		return nil, errOverFileMalformed
	}
	if f.Process != s.Process {
		return nil, nil
	}
	var out []OverRecord
	for _, r := range f.Messages {
		if validID(r.MessageID) && len(out) < 4*HandOverWindow {
			out = append(out, r)
		}
	}
	return out, nil
}

// Save writes records atomically, 0600.
func (s FileOverStore) Save(records []OverRecord) error {
	if records == nil {
		records = []OverRecord{}
	}
	if err := adapterkit.MkdirPrivate(filepath.Dir(s.Path)); err != nil {
		return err
	}
	data, err := json.Marshal(overFile{Version: OverFileVersion, Process: s.Process, Messages: records})
	if err != nil {
		return err
	}
	return adapterkit.WriteAtomic(s.Path, append(data, '\n'))
}
