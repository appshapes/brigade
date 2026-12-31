//go:build !windows

package rest

import (
	"bytes"
	"crypto/sha256"
	"encoding/hex"
	"net/http"
	"os"
	"path/filepath"
	"strconv"
	"sync/atomic"
	"testing"

	"github.com/appshapes/brigade/internal/protocol"
)

func fileOf(t *testing.T, size int) (path string, content []byte) {
	t.Helper()
	content = bytes.Repeat([]byte("0123456789abcde\n"), size/16+1)[:size]
	path = filepath.Join(t.TempDir(), "from")
	if err := os.WriteFile(path, content, 0o600); err != nil {
		t.Fatal(err)
	}
	return path, content
}

// TestAFileGoesOnWhereItBrokeOff loses the answer to one piece and has a proxy
// refuse another, in both directions: the file is whole all the same, and the
// first request has none of its bytes.
func TestAFileGoesOnWhereItBrokeOff(t *testing.T) {
	t.Parallel()
	b := newBackend(t)
	p := newPair(t, b)
	from, content := fileOf(t, 700_000)
	var asked atomic.Int32
	b.loseAnswers(func(r *seenRequest) loss {
		if (r.Path == pathFilePush || r.Path == pathFileRead) && asked.Add(1) == 2 {
			return behindAProxy
		}
		return answered
	})
	given := p.alice.ok(`{"path":`+strconv.Quote(from)+`}`, "file", "push")
	is, _ := given["file"].(map[string]any)
	sum := sha256.Sum256(content)
	if is["print"] != "sha256:"+hex.EncodeToString(sum[:]) {
		t.Errorf("the server's file is %v", is)
	}
	pushes := b.seen(pathFilePush)
	if pushes[0].Body["bytes"] != "" || len(pushes) < 4 {
		t.Errorf("%d requests, the first with %v", len(pushes), pushes[0].Body["bytes"])
	}
	for _, one := range pushes[1:] {
		if one.Body["upload"] != pushes[0].Body["upload"] {
			t.Error("a piece went under another name")
		}
	}

	id, _ := is["id"].(string)
	p.alice.ok(pushDoc(t, 1, `{"files":[{"id":"`+id+`"}]}`), "board", "push")
	asked.Store(0)
	to := filepath.Join(t.TempDir(), "to")
	p.bob.ok(`{"file_id":"`+id+`","path":`+strconv.Quote(to)+`}`, "file", "read")
	if came, err := os.ReadFile(to); err != nil || !bytes.Equal(came, content) {
		t.Errorf("%d bytes came, of %d: %v", len(came), len(content), err)
	}
}

// TestAFileThatIsNotWhatTheServerSays is not written: what was at its path stays.
func TestAFileThatIsNotWhatTheServerSays(t *testing.T) {
	t.Parallel()
	b := newBackend(t)
	p := newPair(t, b)
	const id = "0123456789abcdef"
	for _, body := range []string{
		`{"file":{"id":"` + id + `","size":2,"print":"sha256:` + hex.EncodeToString(make([]byte, 32)) + `"},"at":0,"bytes":"aGk="}`,
		`{"file":{"id":"` + id + `","size":3,"print":"sha256:` + hex.EncodeToString(make([]byte, 32)) + `"},"at":0,"bytes":""}`,
		`{"file":{"id":"` + id + `","size":1,"print":"sha256:` + hex.EncodeToString(make([]byte, 32)) + `"},"at":0,"bytes":"aGk="}`,
		`{"file":{"id":"fedcba9876543210","size":2,"print":"sha256:` + hex.EncodeToString(make([]byte, 32)) + `"},"at":0,"bytes":"aGk="}`,
	} {
		b.answerWith(func(r *seenRequest) *canned {
			if r.Path != pathFileRead {
				return nil
			}
			return &canned{status: http.StatusOK, body: `{"ok":true,"protocol_version":"1","result":` + body + `}`}
		})
		to := filepath.Join(t.TempDir(), "to")
		if err := os.WriteFile(to, []byte("mine"), 0o600); err != nil {
			t.Fatal(err)
		}
		p.alice.fails(protocol.CodeInternal, `{"file_id":"`+id+`","path":`+strconv.Quote(to)+`}`, "file", "read")
		left, err := os.ReadDir(filepath.Dir(to))
		if kept, rerr := os.ReadFile(to); err != nil || rerr != nil || string(kept) != "mine" || len(left) != 1 {
			t.Errorf("%s: %q is at the path, and %d files beside it", body, kept, len(left)-1)
		}
	}
}

// TestAServerWithoutFiles: an older one knows neither path, and one with files
// says that the team has them not on.
func TestAServerWithoutFiles(t *testing.T) {
	t.Parallel()
	b := newBackend(t)
	p := newPair(t, b)
	from, _ := fileOf(t, 10)
	for reason, answer := range map[string]*canned{
		protocol.ReasonServerLacksFiles: {status: http.StatusNotFound, body: `{"ok":false,"protocol_version":"1","error":{"code":"not_found","message":"no such path","retryable":false}}`},
		protocol.ReasonFilesNotOn:       {status: http.StatusConflict, body: `{"ok":false,"protocol_version":"1","error":{"code":"conflict","message":"not on","retryable":false,"details":{"reason":"files_not_on"}}}`},
	} {
		b.forget()
		b.answerWith(func(*seenRequest) *canned { return answer })
		for verb, input := range map[string]string{
			"push": `{"path":` + strconv.Quote(from) + `}`,
			"read": `{"file_id":"0123456789abcdef","path":` + strconv.Quote(filepath.Join(t.TempDir(), "to")) + `}`,
		} {
			got := p.alice.fails(protocol.CodeConfig, input, "file", verb)
			if details(t, got.stdout)["reason"] != reason {
				t.Errorf("file %s: %s", verb, got.stdout)
			}
		}
		if n := len(b.seen(pathFilePush)); n != 1 {
			t.Errorf("a refused file took %d requests", n)
		}
	}
}
