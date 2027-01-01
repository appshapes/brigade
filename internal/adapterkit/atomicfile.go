package adapterkit

import (
	"crypto/rand"
	"encoding/hex"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"strings"

	"github.com/appshapes/brigade/internal/limits"
	"github.com/appshapes/brigade/internal/protocol"
)

// MkdirPrivate creates dir and any missing parents with mode 0700, the
// only directory mode Brigade state and profile trees use (3.2; gosec
// G301 is configured to the same value). Like os.MkdirAll it leaves the
// modes of already-existing directories alone.
func MkdirPrivate(dir string) error {
	return os.MkdirAll(dir, 0o700)
}

// WriteAtomic writes data to path with mode 0600, atomically: a 0600
// temporary file in path's own directory, write, fsync, rename over path,
// fsync the directory (5.1). Two concurrent writers therefore leave ONE
// file carrying one writer's complete content — the later rename wins —
// and a reader can never observe a truncated or interleaved file. A crash
// leaves either the old content or the new, never a partial write.
//
// The temporary file is created by os.CreateTemp (0600 before any byte is
// written) and chmodded to exactly 0600 so an unusual umask cannot narrow
// the mode; a pre-existing world-readable file at path is REPLACED by the
// 0600 result, because the rename swaps the inode.
func WriteAtomic(path string, data []byte) error {
	return WriteAtomicMode(path, data, 0o600)
}

// WriteAtomicMode is WriteAtomic with the final mode a parameter. It
// exists for the one public file Brigade ever writes — the 0644
// `.brigade.json` a team's administrator commits to the repository —
// and everything private stays on WriteAtomic's fixed 0600. The mode is
// applied to the temporary file before any byte lands, so no reader ever
// observes the destination path with a mode other than the one asked for.
func WriteAtomicMode(path string, data []byte, mode os.FileMode) error {
	return writeAtomic(path, data, mode, true)
}

// WriteUnsynced is WriteAtomic without the two fsyncs, for many files at
// once whose caller can tell afterwards that one is lost, and has it from
// elsewhere: a reader still never sees half a file, and a crash of the
// machine may leave one missing or empty.
func WriteUnsynced(path string, data []byte) error {
	return writeAtomic(path, data, 0o600, false)
}

func writeAtomic(path string, data []byte, mode os.FileMode, sync bool) error {
	dir := filepath.Dir(path)
	f, err := os.CreateTemp(dir, "."+filepath.Base(path)+".tmp-")
	if err != nil {
		return fmt.Errorf("adapterkit: create temp for atomic write: %w", err)
	}
	tmp := f.Name()
	fail := func(step string, err error) error {
		_ = f.Close()
		_ = os.Remove(tmp)
		return fmt.Errorf("adapterkit: atomic write %s: %w", step, err)
	}
	if err := f.Chmod(mode); err != nil {
		return fail("chmod", err)
	}
	if _, err := f.Write(data); err != nil {
		return fail("write", err)
	}
	if sync {
		if err := limits.Flush(f); err != nil {
			return fail("fsync", err)
		}
	}
	if err := f.Close(); err != nil {
		_ = os.Remove(tmp)
		return fmt.Errorf("adapterkit: atomic write close: %w", err)
	}
	if err := renameInto(tmp, path); err != nil {
		_ = os.Remove(tmp)
		return fmt.Errorf("adapterkit: atomic write rename: %w", err)
	}
	if !sync {
		return nil
	}
	// fsync the directory so the rename itself is durable (5.1). The file
	// is already in place; a failure here is reported because the write's
	// durability claim would otherwise be silently weaker than documented.
	// (fsync_unix.go; on Windows the directory cannot be flushed and the
	// step is a no-op, fsync_windows.go.)
	return syncDir(dir)
}

// probeBytes is how much CanWriteAtomic writes: more than the longest file
// it stands in for, a join secret or a move ticket on one line, so a disk
// with no room for that file has none for the probe either.
const probeBytes = 4096

// CanWriteAtomic reports whether WriteAtomic could put a file at path now,
// by doing it beside path: it makes a file of its own in path's directory,
// writes it by WriteAtomic itself (a temporary file, the write, the sync
// and the rename over a name that exists) and removes it. path itself is
// not opened, not changed and not followed, so what is there stays as it
// is, a symbolic link included. A path that names a directory is refused:
// the rename onto it would fail. The probe's name is as long as path's own
// (probeName), so the temporary file WriteAtomic makes for the probe is as
// long as the one it makes for path: a name the file system has room for
// passes, and one it has none for is refused, as the write would be.
//
// A caller asks before it does something that cannot be undone and whose
// answer it then has to write to path: the request that opens a move puts a
// new ticket in the place of the live one, and the one that rotates a join
// secret ends the secret before it. A directory that takes no file, a disk
// with no room and a path that names a directory are told here, while they
// cost nothing. It says what held a moment ago and no more: a directory
// that is taken away afterwards still fails the write.
func CanWriteAtomic(path string) error {
	if info, err := os.Lstat(path); err == nil && info.IsDir() {
		return fmt.Errorf("adapterkit: %s is a directory", path)
	}
	name, err := probeName(filepath.Base(path))
	if err != nil {
		return fmt.Errorf("adapterkit: name a probe for an atomic write: %w", err)
	}
	// O_EXCL: the probe is a file of this call's making, and never one that
	// was there.
	f, err := os.OpenFile(filepath.Join(filepath.Dir(path), name), os.O_WRONLY|os.O_CREATE|os.O_EXCL, 0o600)
	if err != nil {
		return fmt.Errorf("adapterkit: create a probe for an atomic write: %w", err)
	}
	probe := f.Name()
	if err := f.Close(); err != nil {
		_ = os.Remove(probe)
		return fmt.Errorf("adapterkit: close the probe for an atomic write: %w", err)
	}
	if err := WriteAtomic(probe, make([]byte, probeBytes)); err != nil {
		_ = os.Remove(probe)
		return err
	}
	if err := os.Remove(probe); err != nil {
		return fmt.Errorf("adapterkit: remove the probe of an atomic write: %w", err)
	}
	return nil
}

// probeName is a name for CanWriteAtomic's file beside one named base: 64
// random bits after a prefix no ticket file and no secret file has, and
// filled out to the length of base when base is longer. WriteAtomic names
// its temporary file after the file it writes, with a suffix of its own,
// and a file system takes a name of so many bytes and no more. A probe
// that was named after base with a suffix more, as it once was, had a
// longer temporary file than the write it stood in for, and was refused
// for names the write takes; one that is shorter than base would pass for
// names the write is refused for.
func probeName(base string) (string, error) {
	var random [8]byte
	if _, err := rand.Read(random[:]); err != nil {
		return "", err
	}
	name := ".probe-" + hex.EncodeToString(random[:])
	return name + strings.Repeat("-", max(0, len(base)-len(name))), nil
}

// MaxStrictBytes caps what ReadStrict will read: every private file it
// serves — a profile, a credential, the adapter sidecar and registry, a
// seen file, a pidfile — is a few KiB at most, so anything past 1 MiB is
// not one of them and is refused rather than buffered.
const MaxStrictBytes = 1 << 20

// ReadStrict reads a file that must be private: a regular file, opened
// without following a symlink and without blocking on a FIFO, whose mode
// grants nothing to group or other, owned by the current uid, and no
// larger than MaxStrictBytes. Every check runs on the OPEN descriptor, so
// the file cannot be swapped between the check and the read. A file that
// fails a check is REFUSED with the `config` code (exit 11) and its
// content is never read — a group- or world-readable credential is
// treated as already leaked (U-10, E0-1), and reading it anyway would let
// a misconfigured install keep working silently. details.reason names the
// failed check: symlink, not_regular, insecure_mode, foreign_owner or
// too_large.
//
// A missing file is returned as the underlying *fs.PathError (so
// errors.Is(err, fs.ErrNotExist) holds): whether "missing" means `config`
// (team.json, 4.6) or `unauthenticated` (session.json, 5.1) is the
// caller's mapping, not this helper's.
func ReadStrict(path string) ([]byte, error) {
	f, err := openStrict(path)
	if err != nil {
		if isSymlinkRefusal(err) {
			return nil, strictRefusal(path, "symlink", "expected a regular file, not a symbolic link")
		}
		return nil, err
	}
	defer func() { _ = f.Close() }()
	fi, err := f.Stat()
	if err != nil {
		return nil, err
	}
	if !fi.Mode().IsRegular() {
		return nil, strictRefusal(path, "not_regular", "expected a regular file")
	}
	if InsecureMode(fi) {
		return nil, strictRefusal(path, "insecure_mode",
			"file mode grants group or other access; it must be 0600 (chmod 600 it, and check what else read it)")
	}
	if ForeignOwner(fi) {
		return nil, strictRefusal(path, "foreign_owner", "file is not owned by the current user; refusing to trust it")
	}
	data, err := io.ReadAll(io.LimitReader(f, MaxStrictBytes+1))
	if err != nil {
		return nil, fmt.Errorf("adapterkit: read %s: %w", path, err)
	}
	if len(data) > MaxStrictBytes {
		return nil, strictRefusal(path, "too_large", "file is larger than the 1 MiB a private state file can be")
	}
	return data, nil
}

// strictRefusal is the `config` failure of a ReadStrict check. The
// message is fixed text; reason names the check for callers and tests.
func strictRefusal(path, reason, message string) *protocol.Error {
	return &protocol.Error{
		Code:    protocol.CodeConfig,
		Message: message,
		Details: map[string]string{"path": path, "reason": reason},
	}
}

// RenameInto puts a file that is whole, synced and closed in path's place,
// as WriteAtomic does with the one it wrote: for a file too large to hold.
// The two are in one directory.
func RenameInto(tmp, path string) error {
	if err := renameInto(tmp, path); err != nil {
		return err
	}
	return syncDir(filepath.Dir(path))
}
