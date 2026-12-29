//go:build !windows

package e2e

import (
	"slices"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/testutil"
)

// board runs one command of the board in words, as a session reads it.
func (b *boardTeam) board(s session, stdin string, args ...string) string {
	b.t.Helper()
	res := b.run(b.restEnv(s), stdin, args...)
	if res.exit != 0 {
		b.t.Fatalf("%v: exit %d\nstdout: %s\nstderr: %s", args, res.exit, res.stdout, res.stderr)
	}
	return res.stdout
}

// TestAProjectOnTwoMachinesThroughTheRealBinary: alice brings in a PRD and
// publishes a release, bob works for a requirement and is asked of it (work
// item 579, ADR 0070).
func TestAProjectOnTwoMachinesThroughTheRealBinary(t *testing.T) {
	t.Parallel()
	b := newBoardTeam(t, startRestBackend(t), map[string]any{"board": true}, true)
	b.startAlice()
	b.startBob()
	b.arrives(b.alice)
	b.arrives(b.bob)
	has := func(got string, want ...string) {
		t.Helper()
		for _, w := range want {
			if !strings.Contains(got, w) {
				t.Errorf("no %q in\n%s", w, got)
			}
		}
	}
	// reaches waits until s reads that in what the command prints.
	reaches := func(s session, want string, args ...string) {
		t.Helper()
		var got string
		testutil.Await(t, waitLong, pollEvery, want, func() bool {
			res := b.run(b.restEnv(s), "", args...)
			got = res.stdout + res.stderr
			return res.exit == 0 && strings.Contains(got, want)
		}, func() string { return got + b.boardState() })
	}

	// A team with no project reads nothing of them.
	b.board(b.alice, "Send the changes", "work-item", "add")
	if got := b.board(b.alice, "", "work-item", "close", "1", "done"); got != "done: 1 \"Send the changes\"\n" {
		t.Errorf("a close with no project on the board:\n%s", got)
	}
	b.board(b.alice, "", "work-item", "reopen", "1")

	b.board(b.alice, "", "project", "add", "Lantern")
	has(b.board(b.alice, "# Lantern\n\nWhy.\n\n## Notes\n\n### A note is on every machine\n\nWithin a minute.\n\n### A note can be found\n\n## Out of scope\n\nMail.\n", "project", "import", "Lantern"), "2 requirements")
	has(b.board(b.alice, "Notes everywhere", "roadmap", "add", "--serves", "Lantern R1"), "and serves Lantern R1")
	b.board(b.alice, "", "roadmap", "put", "1", "2")
	b.board(b.alice, "", "requirement", "mark", "Lantern", "R1", "holds")

	// Bob reads what the work has to satisfy, takes it, and gives it up.
	reaches(b.bob, "holds (said ", "requirement", "show", "Lantern", "R1")
	has(b.board(b.bob, "", "work-item", "show", "1"), "what it has to satisfy:", "serves Lantern R1: A note is on every machine", "Mail.")
	b.board(b.bob, "", "work-item", "move", "1", "doing")
	has(b.board(b.bob, "", "roadmap"), "now, work on it is in progress:\n  1. 2 \"Notes everywhere\"")
	has(b.board(b.bob, "", "work-item", "close", "1", "dropped"), "in doubt: Lantern R1", "brigade requirement mark Lantern R1 still-so | holds", "nothing under 2 is left on the lists")
	b.board(b.bob, "", "requirement", "mark", "Lantern", "R1", "still-so")
	reaches(b.alice, "nothing changed", "requirement", "show", "Lantern", "R1")

	// A release takes what it carried off the lists of both.
	b.board(b.alice, "Index the words", "work-item", "add")
	b.board(b.alice, "", "work-item", "serves", "3", "Lantern", "R2")
	b.board(b.alice, "", "release", "add", "Lantern", "1.0")
	b.board(b.alice, "", "work-item", "release", "3", "Lantern", "1.0")
	b.board(b.alice, "", "requirement", "mark", "Lantern", "R2", "holds", "--since", "1.0")
	if res := b.run(b.restEnv(b.alice), "", "release", "publish", "Lantern", "1.0"); res.exit == 0 || !strings.Contains(res.stdout+res.stderr, "3") {
		t.Errorf("publish over unfinished work: exit %d\n%s%s", res.exit, res.stdout, res.stderr)
	}
	b.board(b.alice, "", "work-item", "move", "3", "done")
	has(b.board(b.alice, "", "release", "publish", "Lantern", "1.0"), `published: "Lantern 1.0", with 1 work item`, "Lantern R2")
	// Its notes reach the other machine through any server: one from before
	// them hands each file on as it came (work item 745).
	b.board(b.alice, "## New\n\n- The words are found.\n", "release", "notes", "Lantern", "1.0")
	reaches(b.bob, "- The words are found.", "release", "show", "Lantern", "1.0")
	has(b.board(b.alice, "", "release", "confirm", "Lantern", "1.0", "--all"), "confirmed: Lantern R2 holds")
	reaches(b.bob, "R2 \"A note can be found\" was marked holds", "project", "show", "Lantern", "--since", "2026-01-01")
	// The mark says nothing of the files that take the work off his lists: they
	// arrive by themselves.
	var on []string
	testutil.Await(t, waitLong, pollEvery, "released work is off bob's lists", func() bool {
		on = b.titles(b.bob)
		return !slices.Contains(on, "3 Index the words")
	}, func() string { return strings.Join(on, "\n") + b.boardState() })
}
