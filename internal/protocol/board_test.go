package protocol

import (
	"strings"
	"testing"
)

const aBoardPath = "items/00000000000000aa/000000001-1767225600000-00000001.json"

// TestBoardPaths: a change file's path has one form, and none of it leads
// out of the folder it is joined to.
func TestBoardPaths(t *testing.T) {
	t.Parallel()
	const name = "000000001-1767225600000-00000001.json"
	for _, path := range []string{aBoardPath, "lists/" + name, "roadmap/" + name, "con-1/" + name, "a/b/" + name} {
		if !ValidBoardPath(path) {
			t.Errorf("%q is refused", path)
		}
	}
	for _, path := range []string{
		"", name, "/lists/" + name, "../lists/" + name, "lists/../" + name, "./" + name, "lists//" + name,
		"a/b/c/" + name, `lists\` + name, "Lists/" + name, "li sts/" + name, "lists./" + name, "lists/" + name + "\n",
		"lists/" + name + ".tmp", "lists/." + name, "lists/00000001-1767225600000-00000001.json", "lists/000000001-1767225600000-0000000G.json",
		"con/" + name, "items/nul/" + name, "com1/" + name, "lpt0/a/" + name, strings.Repeat("a", 33) + "/" + name,
	} {
		if ValidBoardPath(path) {
			t.Errorf("%q is accepted", path)
		}
	}
	for dir, want := range map[string]bool{"items": true, "00000000000000aa": true, "": false, ".": false, "..": false, ".stfolder": false, "aux": false, "a/b": false} {
		if got := ValidBoardDir(dir); got != want {
			t.Errorf("the directory %q: %v, want %v", dir, got, want)
		}
	}
}

func TestBoardDocuments(t *testing.T) {
	t.Parallel()
	change := func(size int) BoardChange {
		return BoardChange{Path: aBoardPath, Content: strings.Repeat("x", size)}
	}
	for name, c := range map[string]struct {
		field string // "" when it is valid
		v     Validator
	}{
		"a push of nothing":                       {"changes", &BoardPush{}},
		"a push of one too long, answered itself": {"", &BoardPush{Changes: []BoardChange{change(MaxBoardChangeBytes + 1)}}},
		"a push of a full 1 MiB":                  {"", &BoardPush{Changes: []BoardChange{change(MaxBoardChangeBytes - 1), change(1)}}},
		"a push of more":                          {"changes", &BoardPush{Changes: []BoardChange{change(MaxBoardChangeBytes), change(1)}}},
		"a push of 501":                           {"changes", &BoardPush{Changes: make([]BoardChange, MaxBoardChanges+1)}},
		"a push of a path that is none":           {"", &BoardPush{Changes: []BoardChange{{Path: "../x", Content: "{}"}}}},

		"an answer with nothing":       {"", &BoardPushResult{}},
		"an answer that leads outside": {"differs", &BoardPushResult{Differs: []BoardChange{{Path: "../x", Content: "{}"}}}},
		"from the beginning":           {"", &BoardChangesRequest{}},
		"a limit of none":              {"limit", &BoardChangesRequest{Limit: intptr(0)}},
		"a limit of 501":               {"limit", &BoardChangesRequest{Limit: intptr(MaxBoardChanges + 1)}},
		"a cursor too long":            {"after", &BoardChangesRequest{After: strings.Repeat("c", MaxBoardCursorChars+1)}},
		"changes":                      {"", &BoardChangesResult{Cursor: "c", Changes: []BoardChange{change(MaxBoardChangeBytes)}}},
		"changes without a cursor":     {"cursor", &BoardChangesResult{}},
		"changes that lead outside":    {"changes", &BoardChangesResult{Cursor: "c", Changes: []BoardChange{{Path: "/etc/x", Content: "{}"}}}},
		"a change too long":            {"changes", &BoardChangesResult{Cursor: "c", Changes: []BoardChange{change(MaxBoardChangeBytes + 1)}}},
		"a change that is not UTF-8":   {"changes", &BoardChangesResult{Cursor: "c", Changes: []BoardChange{{Path: aBoardPath, Content: "\xff"}}}},
		"an event":                     {"", &WatchBoard{Event: EventBoard, Cursor: "c"}},
		"an event left to its reader":  {"", &WatchBoard{Event: EventBoard, More: true}},
		"an event that says no cursor": {"cursor", &WatchBoard{Event: EventBoard}},
		"an event of another kind":     {"event", &WatchBoard{Event: EventStatus, Cursor: "c"}},
		"an event that leads outside":  {"changes", &WatchBoard{Event: EventBoard, Cursor: "c", Changes: []BoardChange{{Path: "con/x", Content: "{}"}}}},
		"a follow":                     {"", &WatchCommand{Type: CommandBoardFollow}},
		"a follow with a long cursor":  {"after", &WatchCommand{Type: CommandBoardFollow, After: strings.Repeat("c", MaxBoardCursorChars+1)}},
	} {
		err := c.v.Validate()
		if c.field == "" {
			if err != nil {
				t.Errorf("%s: %v", name, err)
			}
			continue
		}
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			requireInvalidInput(t, err, c.field)
		})
	}
}
