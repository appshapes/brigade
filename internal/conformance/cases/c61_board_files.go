package cases

import (
	"bytes"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json/v2"
	"os"
	"path/filepath"
	"slices"
	"strings"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/conformance"
	"github.com/appshapes/brigade/internal/protocol"
)

// c61BoardFiles (cap board.files): on a team of the case's own, O its owner
// and M a member. O's registration names board.files in
// server_capabilities. A file of more than one piece is given from a path,
// and the result has its size and the SHA-256 of its bytes. Nobody reads it
// before a work item of the board has it; then M does, whole, at a path that
// only its owner can read, and in the place of what was there; and nobody
// once the work item has it no more. An empty file is a file. What path does
// not name is invalid_input naming path. A principal of another team whose
// profile names this one is unauthorized, byte-identical to its answer for a
// team that does not exist, and leaves no file (4.4.14).
//
// A backend that lacks a file which the board names says so to `file missing`,
// and takes it under the board's id from any member, but no other bytes than
// those the board gives the fingerprint of; then it is read as any other.
//
// At a backend where a team has files only once somebody turned them on, the
// case holds the refusal of both commands and says that it held no more.
func c61BoardFiles() conformance.Case {
	return conformance.Case{
		ID:    "C-61",
		Rule:  "4.4.14 file push and file read",
		Title: "a file is given and read whole from path to path, by the members alone and while a work item has it",
		Tags:  []string{conformance.TagCore, conformance.TagCap(protocol.CapabilityBoardFiles)},
		Run:   runC61,
	}
}

func runC61(t *conformance.T) {
	o, m, created := scratchTeam(t, "c61")
	record, _ := t.Register(o, nameFor(t, "C-61", "owner"), nil)
	if listed, _ := record["server_capabilities"].([]any); !slices.Contains(listed, any(protocol.CapabilityBoardFiles)) {
		t.Errorf("session register: server_capabilities %v, want board.files among them (4.4.2)", record["server_capabilities"])
	}
	const item = "0123456789abcdef"
	boardPush(t, o, boardFile(item, 1, `{"schema":1,"item":"`+item+`","seq":1,"at":"2026-01-01T00:00:00Z","by":"c61","set":{"number":1,"title":"One"}}`))

	dir := filepath.Join(t.RunDir(), "c61-files")
	if err := adapterkit.MkdirPrivate(dir); err != nil {
		t.Fatalf("make a folder for the files: %v", err)
	}
	from, to := filepath.Join(dir, "from.bin"), filepath.Join(dir, "to.bin")
	write := func(path string, content []byte) {
		if err := os.WriteFile(path, content, 0o600); err != nil {
			t.Fatalf("write a file: %v", err)
		}
	}
	push := func(p *conformance.Principal, path string) *conformance.Result {
		return t.Exec(p, mustMarshal(t, &protocol.FilePush{Path: path}), "file", "push")
	}
	read := func(p *conformance.Principal, id string) *conformance.Result {
		return t.Exec(p, mustMarshal(t, &protocol.FileRead{FileID: id, Path: to}), "file", "read")
	}

	// ---- more than one piece of any size a backend takes ----
	content := bytes.Repeat([]byte("Not a word of this is a secret.\n\x00\xff"), 40_000)
	write(from, content)
	given := push(o, from)
	if env := given.Envelope; env != nil && env.Error != nil && env.Error.Details["reason"] == protocol.ReasonFilesNotOn {
		t.Fail(given, protocol.CodeConfig)
		if e := t.Fail(read(m, item), protocol.CodeConfig); e.Details["reason"] != protocol.ReasonFilesNotOn {
			t.Errorf("file read for a team with no files on: details.reason %q, want %s (4.4.14)", e.Details["reason"], protocol.ReasonFilesNotOn)
		}
		t.Note("the backend has files not on for a new team: only the refusal was held")
		return
	}
	var pushed protocol.FilePushResult
	t.OK(given, &pushed)
	sum := sha256.Sum256(content)
	digest := "sha256:" + hex.EncodeToString(sum[:])
	if pushed.File.Size != int64(len(content)) || pushed.File.Print != digest {
		t.Errorf("file push: %d bytes with the print %s; want %d with %s (4.4.14)", pushed.File.Size, pushed.File.Print, len(content), digest)
	}

	// ---- while a work item has it ----
	noFile := func(what string) {
		if e := t.Fail(read(m, pushed.File.ID), protocol.CodeNotFound); e.Details["reason"] != protocol.ReasonNoSuchFile {
			t.Errorf("file read of %s: details.reason %q, want %s (4.4.14)", what, e.Details["reason"], protocol.ReasonNoSuchFile)
		}
	}
	noFile("a file that no work item has")
	if _, err := os.Lstat(to); err == nil {
		t.Errorf("file read that was refused left a file at path (4.4.14)")
	}
	names := func(n int, file any) {
		said, err := json.Marshal(map[string]any{"schema": 1, "item": item, "seq": n, "at": "2026-01-01T00:00:00Z", "by": "c61", "files": []any{file}})
		if err != nil {
			t.Fatalf("marshal: %v", err)
		}
		boardPush(t, o, boardFile(item, n, string(said)))
	}
	names(2, map[string]any{"id": pushed.File.ID, "name": "from.bin", "size": pushed.File.Size, "print": pushed.File.Print})
	write(to, []byte("what was there"))
	var got protocol.FileReadResult
	t.OK(read(m, pushed.File.ID), &got)
	if got.File != pushed.File {
		t.Errorf("file read: the file is %+v, and was %+v when it was given (4.4.14)", got.File, pushed.File)
	}
	if came, err := os.ReadFile(to); err != nil || !bytes.Equal(came, content) {
		t.Errorf("file read: %d bytes at path, want the %d that were given (4.4.14)", len(came), len(content))
	}
	if info, err := os.Lstat(to); err != nil || adapterkit.InsecureMode(info) {
		t.Errorf("file read: others can read the file at path (4.4.14)")
	}
	names(3, map[string]any{"id": pushed.File.ID, "gone": true})
	noFile("a file that its work item has no more")

	// ---- a file that the board names and the backend lacks ----
	const lacking, unnamed = "00000000000000aa", "00000000000000bb"
	bring := func(p *conformance.Principal, id string) *conformance.Result {
		return t.Exec(p, mustMarshal(t, &protocol.FilePush{Path: from, FileID: id}), "file", "push")
	}
	missing := func(p *conformance.Principal, after string) *conformance.Result {
		return t.Exec(p, mustMarshal(t, &protocol.FileMissing{After: after}), "file", "missing")
	}
	lacks := func(want ...string) {
		var said protocol.FileMissingResult
		if t.OK(missing(m, ""), &said); !slices.Equal(said.FileIDs, want) || said.More {
			t.Errorf("file missing: %v and more %t, want %v (4.4.14)", said.FileIDs, said.More, want)
		}
	}
	lacks()
	write(from, content[:1000])
	sum = sha256.Sum256(content[:1000])
	names(4, map[string]any{"id": lacking, "name": "moved.bin", "size": 1000, "print": "sha256:" + hex.EncodeToString(sum[:])})
	lacks(lacking)
	var after protocol.FileMissingResult
	if t.OK(missing(m, lacking), &after); len(after.FileIDs) > 0 {
		t.Errorf("file missing after the last: %v (4.4.14)", after.FileIDs)
	}
	noFile = func(what string) {
		if e := t.Fail(read(m, lacking), protocol.CodeNotFound); e.Details["reason"] != protocol.ReasonNoSuchFile {
			t.Errorf("file read of %s: details.reason %q, want %s (4.4.14)", what, e.Details["reason"], protocol.ReasonNoSuchFile)
		}
	}
	noFile("a file that the backend lacks")
	if e := t.Fail(bring(m, unnamed), protocol.CodeNotFound); e.Details["reason"] != protocol.ReasonNoSuchFile {
		t.Errorf("file push of a file that the board does not name: details.reason %q, want %s (4.4.14)", e.Details["reason"], protocol.ReasonNoSuchFile)
	}
	write(from, content[:999])
	if e := t.Fail(bring(m, lacking), protocol.CodeConflict); e.Details["reason"] != protocol.ReasonAnotherFile {
		t.Errorf("file push of other bytes than the board names: details.reason %q, want %s (4.4.14)", e.Details["reason"], protocol.ReasonAnotherFile)
	}
	write(from, content[:1000])
	for range 2 {
		var brought protocol.FilePushResult
		if t.OK(bring(m, lacking), &brought); brought.File.ID != lacking || brought.File.Size != 1000 {
			t.Errorf("file push of a file that the board names: %+v (4.4.14)", brought.File)
		}
	}
	lacks()
	t.OK(read(o, lacking), &got)
	if came, err := os.ReadFile(to); err != nil || !bytes.Equal(came, content[:1000]) {
		t.Errorf("file read of a file that was brought: %d bytes at path, want 1000 (4.4.14)", len(came))
	}

	// ---- what is no file, and what is an empty one ----
	empty := filepath.Join(dir, "empty")
	write(empty, nil)
	var nothing protocol.FilePushResult
	if t.OK(push(o, empty), &nothing); nothing.File.Size != 0 {
		t.Errorf("file push of an empty file: %d bytes (4.4.14)", nothing.File.Size)
	}
	for what, path := range map[string]string{"a path that names nothing": filepath.Join(dir, "none"), "a folder": dir, "a path that is not absolute": "from.bin"} {
		if e := t.Fail(push(o, path), protocol.CodeInvalidInput); e.Details["field"] != "path" {
			t.Errorf("file push of %s: details.field %q, want path (4.3.1)", what, e.Details["field"])
		}
	}

	// ---- nobody but an active member ----
	c := t.C()
	defer t.Restore(c)
	for _, ask := range []struct {
		command string
		run     func() *conformance.Result
	}{{"file push", func() *conformance.Result { return push(c, from) }}, {"file read", func() *conformance.Result { return read(c, pushed.File.ID) }}, {"file missing", func() *conformance.Result { return missing(c, "") }}} {
		t.Rebind(c, created.TeamRef)
		foreign := ask.run()
		t.Fail(foreign, protocol.CodeUnauthorized)
		t.Rebind(c, strangerLike(created.TeamRef))
		unknown := ask.run()
		t.Fail(unknown, protocol.CodeUnauthorized)
		t.SameBytes(ask.command+" for a team the caller is not a member of vs a team that does not exist (4.5.7)", foreign, unknown)
	}
	if left, err := filepath.Glob(filepath.Join(dir, ".*")); err != nil || len(left) > 0 {
		t.Errorf("file read left %s beside path (4.4.14)", strings.Join(left, ", "))
	}
}
