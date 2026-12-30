package commands

import (
	"cmp"
	"regexp"
	"strings"

	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// workitem_texts.go is what the commands say of a title and a description
// that two people changed at the same moment (work item 579;
// internal/harness/workitem/texts.go has the rule).

// The details.reason values of the refusals.
const (
	ReasonTextChanged = "text_changed"
	ReasonVersion     = "version"
	ReasonTextNeeded  = "description_needed"
)

// workItemVersionPattern is what --over takes: the title's version, and the
// description's after a dot when there is one.
var workItemVersionPattern = regexp.MustCompile(`^[0-9a-f]{8}(\.[0-9a-f]{8})?$`)

// workItemVersionsPattern is what --settle takes: every version that was read.
var workItemVersionsPattern = regexp.MustCompile(`^[0-9a-f]{8}(,[0-9a-f]{8})*$`)

// valueOf is a flag's value, "" for one not given.
func valueOf(s *string) string {
	if s == nil {
		return ""
	}
	return *s
}

// workItemVersion names the title and the description of an item as they are
// shown now, in the form --over takes.
func workItemVersion(it *workitem.Item) string {
	if it.DescriptionVersion == "" {
		return it.TitleVersion
	}
	return it.TitleVersion + "." + it.DescriptionVersion
}

// workItemChangedSince refuses an edit whose writer had another text than
// the one that stands there now. The description counts when the edit sends
// one.
func workItemChangedSince(it *workitem.Item, over string, description bool) error {
	title, had, _ := strings.Cut(over, ".")
	what := ""
	switch {
	case !it.Shows(false, title):
		what = "title"
	case description && !it.Shows(true, had):
		what = "description"
	default:
		return nil
	}
	n := itoa(it.Number)
	return &protocol.Error{
		Code: protocol.CodeConflict,
		Message: "the " + what + " of " + n + " was changed since the version this edit was made from; nothing was changed: read it again " +
			"(brigade work-item show " + n + " --description), put the edit into what stands there now, and send it --over the version that prints",
		Details: map[string]string{"field": what, "reason": ReasonTextChanged},
	}
}

// workItemUnread refuses to settle what its writer has not read: a version
// that --settle does not name, or a description that is not sent.
func workItemUnread(it *workitem.Item, versions string, description bool) error {
	names, n := strings.Split(versions, ","), itoa(it.Number)
	what := ""
	switch {
	case it.Unread(false, names):
		what = "title"
	case description && it.Unread(true, names):
		what = "description"
	case !description && len(it.TitleBeside) == 0 && len(it.DescriptionBeside) > 0:
		return &protocol.Error{
			Code: protocol.CodeInvalidInput,
			Message: "it is the description of " + n + " that has another beside it, and a title alone settles none; nothing was changed: " +
				"send the description that is to stand too, after the title and a blank line, or --no-description",
			Details: map[string]string{"field": "description", "reason": ReasonTextNeeded},
		}
	default:
		return nil
	}
	return &protocol.Error{
		Code: protocol.CodeConflict,
		Message: "the " + what + " of " + n + " has a version that --settle does not name, written since they were read; nothing was changed: " +
			"read them again (brigade work-item show " + n + " --beside) and send the text with the versions its last line prints",
		Details: map[string]string{"field": what, "reason": ReasonTextChanged},
	}
}

// workItemBesides says of each text that has other versions whose those are.
func workItemBesides(board *workitem.Board, it *workitem.Item) []string {
	var out []string
	for _, text := range []struct {
		word   string
		beside []workitem.TextVersion
	}{{"title", it.TitleBeside}, {"description", it.DescriptionBeside}} {
		if len(text.beside) == 0 {
			continue
		}
		var by []string
		for _, v := range text.beside {
			by = append(by, cmp.Or(strings.TrimPrefix(workItemBy(board, v.By, v.ByID, v.Session, v.Theirs), " by "), "somebody"))
		}
		out = append(out, "another "+text.word+" too, written at the same time by "+strings.Join(by, " and by "))
	}
	return out
}

// workItemBesideLines are the lines a command prints of them: how to read the
// others and how to settle it; nil when none stands beside.
func workItemBesideLines(board *workitem.Board, it *workitem.Item) []string {
	n := itoa(it.Number)
	out := workItemBesides(board, it)
	for i, words := range out {
		out[i] = n + " has " + words + ": brigade work-item show " + n + " --beside prints it, and how to settle which one stands"
	}
	return out
}

// workItemBesideWords is the page's line of them.
func workItemBesideWords(board *workitem.Board, it *workitem.Item) string {
	if out := workItemBesides(board, it); len(out) > 0 {
		return "It has " + strings.Join(out, ", and ") + ": brigade work-item show " + itoa(it.Number) + " --beside prints it."
	}
	return ""
}

// showWorkItemBeside is `show --beside`: the title and the description shown
// and each version that stands beside them, whole, and the command that
// settles them, which names what was printed here and nothing that came since.
func showWorkItemBeside(board *workitem.Board, it *workitem.Item) []string {
	n := itoa(it.Number)
	name := "work item " + n + ": " + workItemText(it.Title)
	if len(it.TitleBeside)+len(it.DescriptionBeside) == 0 {
		return []string{name, "no other title and no other description stands beside the ones it has"}
	}
	block := func(text string) []string {
		if text == "" {
			return []string{"  (none: it was removed)"}
		}
		return workItemBlock(text)
	}
	out := []string{name}
	for _, v := range it.TitleBeside {
		out = append(out, "", "another title, "+v.At.UTC().Format(workItemStamp)+workItemBy(board, v.By, v.ByID, v.Session, v.Theirs)+":", "  "+workItemText(v.Text))
	}
	if it.DescriptionVersion != "" {
		out = append(append(out, "", "the description that is shown:"), block(it.Description)...)
	}
	for _, v := range it.DescriptionBeside {
		out = append(append(out, "", "another description, "+v.At.UTC().Format(workItemStamp)+workItemBy(board, v.By, v.ByID, v.Session, v.Theirs)+":"), block(v.Text)...)
	}
	return append(out, "", "brigade work-item edit "+n+" --settle "+strings.Join(it.Versions(), ",")+" keeps the title and the description it is sent, and none of these")
}
