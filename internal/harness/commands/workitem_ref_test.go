package commands

import (
	"errors"
	"slices"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

func keyed(number int, key, stands string, former ...string) *workitem.Item {
	return &workitem.Item{ID: "item" + itoa(number), Number: number, Title: "T" + itoa(number), FormerKeys: former, Elsewhere: &workitem.Elsewhere{Tool: "jira", Key: key, Stands: stands}}
}

// TestWorkItemOfAKey (work item 933): which work item a key names, where more
// than one could be meant or none is.
func TestWorkItemOfAKey(t *testing.T) {
	t.Parallel()
	open, gone := workitem.ElsewhereOpen, workitem.ElsewhereLetGo
	plain := &workitem.Item{ID: "plain", Number: 7, Title: "Made here"}
	board := &workitem.Board{Items: []*workitem.Item{
		plain, keyed(50, "DUP-1", gone), keyed(51, "DUP-1", open), keyed(52, "TWO-1", open), keyed(53, "TWO-1", open),
		keyed(54, "QUAY-2", open, "FERRY-2"), keyed(55, "FERRY-2", open), keyed(56, "QUAY-3", open, "FERRY-3"), keyed(57, "", open, "FERRY-4"),
	}}
	for key, want := range map[string]int{"DUP-1": 51, "FERRY-2": 55, "FERRY-3": 56, "FERRY-4": 57, "QUAY-2": 54} {
		if it, err := workItemOf(board, workItemRef{key: key}); err != nil || it.Number != want {
			t.Errorf("%s names %v (%v), not %d", key, it, err, want)
		}
	}
	refused := func(b *workitem.Board, key, reason, words string) {
		t.Helper()
		_, err := workItemOf(b, workItemRef{key: key})
		var said *protocol.Error
		if !errors.As(err, &said) || said.Details["reason"] != reason || !strings.Contains(said.Message, words) {
			t.Errorf("%s is refused with %v", key, err)
		}
	}
	refused(board, "TWO-1", ReasonKeyOfSeveral, `by its number: 52 "T52", 53 "T53"`)
	refused(board, "TIDE-4", ReasonNoSuchWorkItem, "the board has no work item TIDE-4: ")
	refused(board, "QUAY-99", ReasonNoSuchWorkItem, "the board has no work item QUAY-99: ")
	// A board without Jira knows no keys: such a word is no number there, as it was.
	without := &workitem.Board{Items: []*workitem.Item{plain}}
	refused(without, "QUAY-99", ReasonNotANumber, "a work item is named by its number")

	// Where a project or a member can be meant too, a key is work where its space is here.
	for key, want := range map[string]bool{"QUAY-99": true, "FERRY-3": true, "TIDE-4": false, "LANTERN-2": false} {
		if got := (workItemRef{key: key}).isWork(board); got != want {
			t.Errorf("%s is taken for work: %t", key, got)
		}
	}
	if (workItemRef{key: "QUAY-1"}).isWork(without) || !(workItemRef{number: 999}).isWork(without) {
		t.Error("without Jira a key is work, or a number is none")
	}

	refs := []workItemRef{{key: "FERRY-3"}, {key: "QUAY-3"}, {number: 56}, {}, {key: "FERRY-3"}, {key: "FERRY-4"}}
	lines := workItemFormerlyLines(append(movedKeys(board, refs...), workItemFormerly{Title: "Old", Number: 9, Had: 7, Holder: "Made here"}), 2)
	if want := []string{
		`was FERRY-3: "T56" is QUAY-3 in Jira now, and 56 here`, `was FERRY-4: "T57" is 57 here`,
		`was 7: "Old" had the number 7 too, and is 9 now; 7 is "Made here"`, "was 7: and 2 more work items had the number 7 too",
	}; !slices.Equal(lines, want) {
		t.Errorf("the lines read\n%s", strings.Join(lines, "\n"))
	}
}
