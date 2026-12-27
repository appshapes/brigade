package boardcases

import (
	"bytes"
	"os"
	"path/filepath"
	"reflect"
	"strings"
	"testing"
)

const root = "../.."

// The committed cases say what package workitem does: a rule that changes
// lands with its cases written again, and the crate that holds the same
// rules in Rust is tested against those files.
func TestTheCommittedCasesSayWhatTheRulesDo(t *testing.T) {
	t.Parallel()
	paths, err := Paths(root)
	if err != nil || len(paths) == 0 {
		t.Fatalf("the committed cases: %d, %v", len(paths), err)
	}
	for _, path := range paths {
		t.Run(strings.TrimSuffix(filepath.Base(path), ".json"), func(t *testing.T) {
			t.Parallel()
			c, err := Read(path)
			if err != nil {
				t.Fatal(err)
			}
			if err := c.Answer(t.TempDir()); err != nil {
				t.Fatal(err)
			}
			// A board of thousands of files is read from memory alone. Every
			// other one, the people at their cap among them, was read from a
			// folder above: memory gives the same board.
			if b, before, err := c.readMemory(); err != nil {
				t.Fatal(err)
			} else if got := c.boardOf(b, before); !reflect.DeepEqual(got, c.Board) {
				t.Errorf("in memory %+v\nin its folder %+v", got, c.Board)
			}
			got, err := c.Bytes()
			if err != nil {
				t.Fatal(err)
			}
			same(t, path, got)
		})
	}
}

// The Unicode facts are this toolchain's. The Rust tables made from them are
// under server/, which no Go test reads: the crate's own test holds them to
// the same file.
func TestTheCommittedUnicodeFactsAreThisToolchains(t *testing.T) {
	t.Parallel()
	got, err := Unicode()
	if err != nil {
		t.Fatal(err)
	}
	same(t, filepath.Join(root, filepath.FromSlash(UnicodePath)), got)
}

func same(t *testing.T, path string, got []byte) {
	t.Helper()
	want, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	if !bytes.Equal(got, want) {
		at := 0
		for at < min(len(got), len(want)) && got[at] == want[at] {
			at++
		}
		from := max(at-120, 0)
		t.Errorf("%s is not what the rules give now.\ncommitted: …%s\nnow:       …%s\nWhen the change is meant, run `make board-cases`, and change server/crates/brigade-board in the same commit until `cargo test -p brigade-board` passes.",
			path, want[from:min(at+120, len(want))], got[from:min(at+120, len(got))])
	}
}

// A seed and a number name one random case: what `make server-test` prints is
// enough to make a case that failed again.
func TestARandomCaseIsMadeAgainFromItsSeed(t *testing.T) {
	t.Parallel()
	var lines [2][]byte
	for i := range lines {
		c, err := Random(7, 3, t.TempDir())
		if err != nil {
			t.Fatal(err)
		}
		if lines[i], err = c.Line(); err != nil {
			t.Fatal(err)
		}
		if len(c.Files) == 0 || len(c.Acts) != 2 {
			t.Errorf("a random case has %d files and %d acts, want some and 2", len(c.Files), len(c.Acts))
		}
	}
	if !bytes.Equal(lines[0], lines[1]) {
		t.Error("one seed and one number gave two cases")
	}
}
