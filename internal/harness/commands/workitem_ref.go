package commands

import (
	"regexp"
	"strconv"
	"strings"

	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// workItemRef is a work item as a person names it: by its number here, or by
// the key that Jira calls it by or called it by before it was moved there
// (work item 933). One of the two is set.
type workItemRef struct {
	number int
	key    string
}

func (r workItemRef) String() string {
	if r.key != "" {
		return r.key
	}
	return itoa(r.number)
}

// isNone is whether nothing was named.
func (r workItemRef) isNone() bool { return r == workItemRef{} }

// workItemKey is a key as Jira makes them, in either case: the letters of a
// space and a number. Longer ones are no key that a space can have.
var workItemKey = regexp.MustCompile(`^[A-Za-z][A-Za-z0-9_]{0,63}-[1-9][0-9]{0,9}$`)

// workItemNamed reads what names a work item as a person writes it: `41`,
// `#41` or `QUAY-41`. Whether the board has it is for whoever has the board.
func workItemNamed(word string) (workItemRef, error) {
	if workItemKey.MatchString(word) {
		return workItemRef{key: strings.ToUpper(word)}, nil
	}
	n, err := strconv.Atoi(strings.TrimPrefix(word, "#"))
	if err != nil || n < 1 || n > workitem.MaxNumber {
		return workItemRef{}, &protocol.Error{Code: protocol.CodeInvalidInput, Message: "a work item is named by its number, as brigade work-item list shows it, or by its key if it is from Jira", Details: map[string]string{"field": "number", "reason": ReasonNotANumber}}
	}
	return workItemRef{number: n}, nil
}

// workItemOf is the work item that is named. A key that no work here has is
// refused like a number that none has: nothing says whether Jira has it.
func workItemOf(board *workitem.Board, ref workItemRef) (*workitem.Item, error) {
	if ref.key == "" {
		return workItemByNumber(board, ref.number)
	}
	if it := board.Keyed(ref.key); it != nil {
		return it, nil
	}
	return nil, noSuchWorkItem("the board has no work item " + ref.key + ": " + workItemListHint)
}

const workItemListHint = "brigade work-item list shows the open ones, and --closed the closed"

func noSuchWorkItem(message string) *protocol.Error {
	return &protocol.Error{Code: protocol.CodeNotFound, Message: message, Details: map[string]string{"reason": ReasonNoSuchWorkItem}}
}

// andOf is several names as a sentence has them: `a, b and c`.
func andOf(names []string) string {
	last := len(names) - 1
	if last < 1 {
		return workItemNames(names)
	}
	return workItemNames(names[:last]) + " and " + workItemText(names[last])
}

// keyOf is the key that another tool calls the work item by, "" for none.
func keyOf(it *workitem.Item) string {
	if it.Elsewhere == nil {
		return ""
	}
	return it.Elsewhere.Key
}

// workItemCalled is what a caller who named held may have meant or has to
// know: of a number, the other work that it can name (workItemFormerlyOf); of
// a key that it had before it was moved, the one that it has now.
func workItemCalled(board *workitem.Board, ref workItemRef, held *workitem.Item, renumbered []workitem.Renumbered) (shown []workItemFormerly, more int) {
	switch now := keyOf(held); {
	case ref.key == "":
		return workItemFormerlyOf(board, held, renumbered)
	case strings.EqualFold(ref.key, now):
		return nil, 0
	default:
		return []workItemFormerly{{ID: held.ID, Title: held.Title, Number: held.Number, HadKey: ref.key, Tool: held.Elsewhere.Tool, Key: now}}, 0
	}
}
