package commands

import (
	"regexp"
	"slices"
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
		return workItemRef{}, notNamed()
	}
	return workItemRef{number: n}, nil
}

func notNamed() *protocol.Error {
	return &protocol.Error{Code: protocol.CodeInvalidInput, Message: "a work item is named by its number, as brigade work-item list shows it, or by its key if it is from Jira", Details: map[string]string{"field": "number", "reason": ReasonNotANumber}}
}

// ReasonKeyOfSeveral is the details.reason of a key that several work items
// have, where nothing says which one is meant.
const ReasonKeyOfSeveral = "key_of_several"

// workItemOf is the work item that is named. A key that no work here has is
// refused like a number that none has: nothing says whether Jira has it. On a
// board without keys a word like one names nothing, as before there were any.
func workItemOf(board *workitem.Board, ref workItemRef) (*workitem.Item, error) {
	if ref.key == "" {
		return workItemByNumber(board, ref.number)
	}
	found := board.AllKeyed(ref.key)
	if len(found) > 1 {
		// One that is followed is meant before one of a space that was let go of.
		if live := slices.DeleteFunc(slices.Clone(found), func(it *workitem.Item) bool { return !isFollowed(it) }); len(live) == 1 {
			found = live
		}
	}
	switch {
	case len(found) == 1:
		return found[0], nil
	case len(found) > 1:
		names := make([]string, 0, workItemFormerlyShown)
		for _, it := range found[:min(len(found), workItemFormerlyShown)] {
			names = append(names, itoa(it.Number)+" "+strconv.Quote(workItemText(it.Title)))
		}
		return nil, &protocol.Error{
			Code:    protocol.CodeConflict,
			Message: itoa(len(found)) + " work items have the key " + ref.key + ". Name the one you mean by its number: " + strings.Join(names, ", "),
			Details: map[string]string{"reason": ReasonKeyOfSeveral},
		}
	case !hasKeys(board):
		return nil, notNamed()
	}
	return nil, noSuchWorkItem("the board has no work item " + ref.key + ": " + workItemListHint)
}

// hasKeys is whether work on the board is called by a key in another tool.
func hasKeys(board *workitem.Board) bool {
	return slices.ContainsFunc(board.Items, func(it *workitem.Item) bool { return keyOf(it) != "" })
}

// isFollowed is whether what changes in the other tool still changes here.
func isFollowed(it *workitem.Item) bool {
	return it.Elsewhere != nil && it.Elsewhere.Stands != workitem.ElsewhereLetGo && it.Elsewhere.Stands != workitem.ElsewhereMoved && it.Elsewhere.Gone == ""
}

// isWork is whether a word that can name something else too, as a project or a
// member, is meant for a work item: a number always is, and a key where work
// here has it or is of its space.
func (r workItemRef) isWork(board *workitem.Board) bool {
	space := func(key string) string { return strings.ToUpper(key[:strings.LastIndexByte(key, '-')+1]) }
	return r.key == "" || slices.ContainsFunc(board.Items, func(it *workitem.Item) bool {
		return space(keyOf(it)) == space(r.key) || slices.ContainsFunc(it.FormerKeys, func(had string) bool { return strings.EqualFold(had, r.key) })
	})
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
	if ref.key == "" {
		return workItemFormerlyOf(board, held, renumbered)
	}
	return movedKeys(board, ref), 0
}

// movedKeys is the work items that are named by a key from before they were
// moved, each once: whoever reads the output is told the key of now.
func movedKeys(board *workitem.Board, refs ...workItemRef) []workItemFormerly {
	var out []workItemFormerly
	for _, ref := range refs {
		it, err := workItemOf(board, ref)
		if ref.key == "" || err != nil || strings.EqualFold(ref.key, keyOf(it)) {
			continue
		}
		f := workItemFormerly{ID: it.ID, Title: it.Title, Number: it.Number, HadKey: ref.key, Key: keyOf(it)}
		if it.Elsewhere != nil {
			f.Tool = it.Elsewhere.Tool
		}
		if !slices.Contains(out, f) {
			out = append(out, f)
		}
	}
	return out
}

// refSaid is how an output names the work item that a caller named: by the key
// of now where it was a key.
func refSaid(board *workitem.Board, ref workItemRef) string {
	if it, err := workItemOf(board, ref); err == nil && ref.key != "" && keyOf(it) != "" {
		return workItemText(keyOf(it))
	}
	return ref.String()
}
