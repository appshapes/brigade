package commands

import (
	"fmt"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/harness/workitem"
)

// numbersListed is the NUMBER column of a listing.
func numbersListed(listing string) string {
	var out []string
	for line := range strings.Lines(listing) {
		if cells := strings.Fields(line); len(cells) > 1 && cells[0] == "Todo" {
			out = append(out, cells[1])
		}
	}
	return strings.Join(out, " ")
}

// TestWorkItemPlace orders a list by hand: every word of `place`, what it
// prints, and the order that `list`, its --json form and the page then have.
func TestWorkItemPlace(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	for _, title := range []string{"One", "Two", "Three", "Four"} {
		f.workItem(t, WorkItemOptions{}, title, "add")
	}
	for _, step := range []struct{ args, want, order string }{
		{"3 top", "placed: 3 \"Three\" at the top of Todo", "3 1 2 4"},
		{"#3 top", "unchanged: 3 \"Three\" is already at the top of Todo", "3 1 2 4"},
		{"1 bottom", "placed: 1 \"One\" at the bottom of Todo", "3 2 4 1"},
		{"1 before 4", "placed: 1 \"One\" directly before 4 in Todo", "3 2 1 4"},
		{"3 after #2", "placed: 3 \"Three\" directly after 2 in Todo", "2 3 1 4"},
		{"3 before 1", "unchanged: 3 \"Three\" is already directly before 1 in Todo", "2 3 1 4"},
		{"1 none", "placed: 1 \"One\" by its number in Todo", "1 2 3 4"},
		{"3 none", "placed: 3 \"Three\" by its number in Todo", "1 2 3 4"},
		{"3 none", "unchanged: 3 \"Three\" is already by its number in Todo", "1 2 3 4"},
		{"4 top", "placed: 4 \"Four\" at the top of Todo", "4 1 2 3"},
	} {
		if got := f.workItem(t, WorkItemOptions{}, "", append([]string{"place"}, strings.Fields(step.args)...)...); got != step.want+"\n" {
			t.Errorf("place %s = %q, want %q", step.args, got, step.want)
		}
		if got := numbersListed(f.workItem(t, WorkItemOptions{}, "", "list")); got != step.order {
			t.Fatalf("after place %s the list is %s, want %s", step.args, got, step.order)
		}
		var numbers []string
		inv := f.inv(f.sessionEnv(), "", "list")
		inv.JSON = true
		f.out.Reset()
		if err := WorkItem(inv, WorkItemOptions{}); err != nil {
			t.Fatal(err)
		}
		_, result := envelopeOf(t, f.out.String())
		for _, it := range result["items"].([]any) {
			numbers = append(numbers, fmt.Sprint(it.(map[string]any)["number"]))
		}
		if got := strings.Join(numbers, " "); got != step.order {
			t.Fatalf("after place %s the --json list is %s, want %s", step.args, got, step.order)
		}
	}
	data := boardPageFrom(readBoard(t, folder), "", fixtureNow)
	if len(data.Items) != 4 || data.Items[0].Number != 4 || data.Items[3].Number != 3 {
		t.Errorf("the page has %+v", data.Items)
	}
	// It stands by its number in another list, and where it was once it is
	// back.
	f.workItem(t, WorkItemOptions{}, "", "move", "4", "doing")
	f.workItem(t, WorkItemOptions{}, "", "move", "4", "todo")
	if got := numbersListed(f.workItem(t, WorkItemOptions{}, "", "list")); got != "4 1 2 3" {
		t.Errorf("back in its list the order is %s", got)
	}
}

// TestWorkItemListComparesOneText: the point and the id are one text, so a
// longer point can come before a shorter one that it begins with (ADR 0064).
func TestWorkItemListComparesOneText(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	for _, title := range []string{"One", "Two", "Three"} {
		f.workItem(t, WorkItemOptions{}, title, "add")
	}
	board := readBoard(t, folder)
	for number, at := range map[int]string{2: "4zzzzzzzzz", 3: "4zzzzzzzzz000000"} {
		set := workitem.Fields{Place: &workitem.Place{List: "todo", At: at}}
		if err := (workitem.Store{Folder: folder}).Change(board.Items[number-1], &set, "", workitem.Author{}); err != nil {
			t.Fatal(err)
		}
	}
	if got := numbersListed(f.workItem(t, WorkItemOptions{}, "", "list")); got != "3 2 1" {
		t.Errorf("the list is %s, want 3 2 1", got)
	}
}

// TestWorkItemPlaceWithNoRoom: the refusal names the work item that
// stands at the full gap, and what it says to do makes room.
func TestWorkItemPlaceWithNoRoom(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	for _, title := range []string{"One", "Two", "Three", "Four"} {
		f.workItem(t, WorkItemOptions{}, title, "add")
	}
	board := readBoard(t, folder)
	// The gap directly after 2, as a thousand moves into it leave it.
	for number, at := range map[int]string{2: "5000000002" + strings.Repeat("i", 246), 3: "5000000002" + strings.Repeat("i", 245) + "j"} {
		set := workitem.Fields{Place: &workitem.Place{List: "todo", At: at}}
		if err := (workitem.Store{Folder: folder}).Change(board.Items[number-1], &set, "", workitem.Author{}); err != nil {
			t.Fatal(err)
		}
	}
	place := func(args ...string) error {
		return WorkItem(f.inv(f.sessionEnv(), "", append([]string{"place"}, args...)...), WorkItemOptions{})
	}
	perr := protoErr(t, place("4", "after", "2"))
	if perr.Details["reason"] != ReasonNoRoom || !strings.Contains(perr.Message, ": place 3 elsewhere in the list and then back ") {
		t.Fatalf("a full gap: %v", perr)
	}
	for _, args := range [][]string{{"3", "top"}, {"3", "after", "2"}, {"4", "after", "2"}} {
		if err := place(args...); err != nil {
			t.Fatalf("place %v: %v", args, err)
		}
	}
	if got := numbersListed(f.workItem(t, WorkItemOptions{}, "", "list")); got != "1 2 4 3" {
		t.Errorf("the list is %s", got)
	}
}

// TestWorkItemPlaceRefusals: what cannot be placed says why and writes
// nothing.
func TestWorkItemPlaceRefusals(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	f.workItem(t, WorkItemOptions{}, "One", "add")
	f.workItem(t, WorkItemOptions{List: "doing"}, "Two", "add")
	board := readBoard(t, folder)
	kind, title, list := workitem.KindRoadmap, "A goal", "todo"
	if _, err := (workitem.Store{Folder: folder}).Add(board, workitem.Fields{Title: &title, List: &list, Kind: &kind}, workitem.Author{}); err != nil {
		t.Fatal(err)
	}
	before := readBoard(t, folder)
	for args, want := range map[string]string{
		"1 after 2":    ReasonNotInList,
		"1 before 1":   ReasonNotInList,
		"1 before 3":   ReasonNotInList,
		"3 top":        ReasonIsRoadmapItem,
		"1 after 9":    ReasonNoSuchWorkItem,
		"9 top":        ReasonNoSuchWorkItem,
		"1 after x":    ReasonNotANumber,
		"1":            "",
		"1 up":         "",
		"1 top 2":      "",
		"1 after":      "",
		"1 before 2 3": "",
		"":             "",
	} {
		err := WorkItem(f.inv(f.sessionEnv(), "", append([]string{"place"}, strings.Fields(args)...)...), WorkItemOptions{})
		perr := protoErr(t, err)
		if perr.Details["reason"] != want {
			t.Errorf("place %s: %v, want the reason %q", args, err, want)
		}
	}
	if after := readBoard(t, folder); !after.Items[0].UpdatedAt.Equal(before.Items[0].UpdatedAt) || len(after.Items[0].History) != 1 {
		t.Error("a refused place wrote a change")
	}
}
