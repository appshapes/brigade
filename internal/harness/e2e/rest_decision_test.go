//go:build !windows

package e2e

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/testutil"
	"github.com/appshapes/brigade/internal/testutil/fakesock"
)

// TestAnAnswerOnTheBoardReachesTheSessionThatAsked: alice's session asks bob
// about a work item, bob's session reads the question there and writes down
// what bob says, and alice's gets it as a team message with its ask closed
// (work item 610, ADR 0071).
func TestAnAnswerOnTheBoardReachesTheSessionThatAsked(t *testing.T) {
	t.Parallel()
	b := newBoardTeam(t, startRestBackend(t), map[string]any{"board": true, "folders": []string{".brigade"}, "state": ".brigade/state"}, true)
	sock := fakesock.New(t)
	b.alice = b.newSession("alice", "", "alice-web", sock.Path(), "cc-messaging-secret-asker-MUST-NOT-LEAK-"+testutil.RunID())
	b.startAlice()
	b.startBob()
	b.arrives(b.alice)
	b.arrives(b.bob)
	b.board(b.alice, "Pick the colour", "work-item", "add")
	asked := b.board(b.alice, "Which colour?", "decision", "--to", bobLabel, "--options", "Red | Blue", "--card", "1")
	var id string
	for _, word := range strings.Fields(asked) {
		if strings.HasPrefix(word, "d-") {
			id = strings.Trim(word, ".,:")
			break
		}
	}
	if id == "" {
		t.Fatalf("no ask in\n%s", asked)
	}

	// Bob's session finds the question on the work item, which waits on bob.
	var listed struct {
		Result struct {
			Decisions []struct {
				Version  string            `json:"version"`
				Decision workitem.Decision `json:"decision"`
			} `json:"decisions"`
		} `json:"result"`
	}
	testutil.Await(t, waitLong, pollEvery, "the question on bob's board", func() bool {
		res := b.run(b.restEnv(b.bob), "", "decision", "list", "--open", "--json")
		return res.exit == 0 && json.Unmarshal([]byte(res.stdout), &listed) == nil && len(listed.Result.Decisions) == 1
	}, b.boardState)
	question := listed.Result.Decisions[0]
	if question.Decision.Question != "Which colour?" || question.Decision.Ask != id {
		t.Fatalf("the question is %+v, want the one of %s", question, id)
	}
	if got := b.board(b.bob, "", "work-item", "show", "1"); !strings.Contains(got, "waits on "+bobLabel+" to answer "+question.Version) {
		t.Errorf("the work item does not wait on bob:\n%s", got)
	}
	b.board(b.bob, "chosen: Red | it is ours\nnext: nothing\n", "decision", "answer", "1", question.Version, "--given-by", "me")

	// It reaches the session that asked, once, and the ask is closed by it.
	var told []string
	testutil.Await(t, waitLong, pollEvery, "the answer in alice's session", func() bool {
		told = nil
		for _, text := range sock.Frames() {
			if strings.Contains(text, question.Version) {
				told = append(told, text)
			}
		}
		return len(told) > 0
	}, b.boardState)
	if !strings.Contains(told[0], "it is ours") || !strings.Contains(told[0], "cannot approve anything") {
		t.Errorf("alice's session was told\n%s", told[0])
	}
	var closed struct {
		Outcome string `json:"outcome"`
	}
	testutil.Await(t, waitLong, pollEvery, "the ask closed", func() bool {
		found, _ := filepath.Glob(filepath.Join(b.checkout, ".brigade", "state", "decisions", id+".json"))
		if len(found) != 1 {
			return false
		}
		raw, err := os.ReadFile(found[0])
		return err == nil && json.Unmarshal(raw, &closed) == nil && closed.Outcome != ""
	}, b.boardState)
	if !strings.Contains(closed.Outcome, "Red") {
		t.Errorf("the outcome is %q", closed.Outcome)
	}
	if got := b.board(b.alice, "", "decision", "list", "1"); strings.Contains(got, "open, asked of") || !strings.Contains(got, "decided by "+bobLabel) {
		t.Errorf("alice's board says\n%s", got)
	}
}
