package commands

import (
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/adapterkit"
	"github.com/appshapes/brigade/internal/harness/teamfile"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// TestWhatAMoveSaysOfTheFiles: whatever stops a copy, the report says how
// many files are left, whose it is to mend, and to run the same command again.
func TestWhatAMoveSaysOfTheFiles(t *testing.T) {
	t.Parallel()
	m := &serverMove{source: &adapterkit.Profile{URL: "https://old.example"}, dest: &teamfile.File{URL: "https://new.example"}}
	if m.fromHost() != "old.example" || m.toHost() != "new.example" {
		t.Fatal(m.fromHost(), m.toHost())
	}
	for reason, says := range map[string]string{
		protocol.ReasonFilesNotOn:       "Turn Files on",
		protocol.ReasonServerLacksFiles: "keeps no files",
		protocol.ReasonFilesAnHour:      "In an hour",
		protocol.ReasonFilesFull:        "--team-files-bytes",
		protocol.ReasonFilesDiskFull:    "the disk of new.example",
		"":                              "At new.example: it went away",
	} {
		err := &protocol.Error{Code: protocol.CodeUnavailable, Message: "it went away"}
		if reason != "" {
			err.Details = map[string]string{"reason": reason}
		}
		got := strings.Join((&movedFiles{Copied: 1, Bytes: 10, StillThere: 2, Stopped: stoppedBy(err), why: err, at: "new.example"}).lines(m), "\n")
		for _, need := range []string{"copied 1 file, 10 bytes, to new.example", "2 files are still on old.example", says, "run the same command again"} {
			if !strings.Contains(got, need) {
				t.Errorf("%q: %q is not in\n%s", reason, need, got)
			}
		}
	}
	left := make([]leftFile, 12)
	for i := range left {
		left[i] = leftFile{Item: i, Name: "a.pdf", Reason: protocol.ReasonFileTooLarge}
	}
	got := strings.Join((&movedFiles{Left: left}).lines(m), "\n")
	if !strings.Contains(got, "12 files could not be copied:") || strings.Count(got, "a.pdf") != leftShown || !strings.Contains(got, "and 2 more") || strings.Contains(got, "every file") {
		t.Errorf("files that did not come:\n%s", got)
	}
	const over = "what new.example lacked at the move is all there: its limit for an hour holds for you again"
	if got := (&movedFiles{Copied: 1, HourHolds: true}).lines(m); !slices.Contains(got, over) {
		t.Errorf("the end of what the hour's limit does not hold up is not said: %q", got)
	}
	if got := (&movedFiles{Copied: 1}).lines(m); slices.Contains(got, over) {
		t.Errorf("said by a server that did not say it: %q", got)
	}
	if got := (*movedFiles)(nil).lines(m); got != nil {
		t.Errorf("a team with no files: %v", got)
	}
}

// TestTheFilesOfABoard: a file that two work items have is one, and one that
// was removed from one and is on another is not a removed one.
func TestTheFilesOfABoard(t *testing.T) {
	t.Parallel()
	now := time.Now()
	gone := func(id string, days int) workitem.File {
		return workitem.File{ID: id, GoneAt: now.AddDate(0, 0, -days)}
	}
	files, removed := filesOn(&workitem.Board{Items: []*workitem.Item{
		{Number: 1, Files: []workitem.File{{ID: "a"}, {ID: "b"}}, FilesGone: []workitem.File{gone("c", 2), gone("d", 40)}},
		{Number: 2, Files: []workitem.File{{ID: "a"}}, FilesGone: []workitem.File{gone("b", 1), gone("c", 3)}},
	}}, now)
	if len(files) != 2 || removed != 1 {
		t.Errorf("%d files and %d removed, want 2 and 1", len(files), removed)
	}
}
