package commands

import (
	"errors"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/protocol"
)

// TestWorkItemUrgent marks work as urgent and takes the mark off, and reads
// it back wherever a command says it (work item 677).
func TestWorkItemUrgent(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	for _, title := range []string{"One", "Two", "Three"} {
		f.workItem(t, WorkItemOptions{}, title, "add")
	}
	inv := f.inv(f.sessionEnv(), "A goal", "add")
	if err := Roadmap(inv, RoadmapOptions{}); err != nil {
		t.Fatal(err)
	}
	if err := Roadmap(f.inv(f.sessionEnv(), "", "put", "2", "4"), RoadmapOptions{}); err != nil {
		t.Fatal(err)
	}
	for _, step := range []struct {
		opts       WorkItemOptions
		args, want string
	}{
		{WorkItemOptions{}, "urgent 2", "marked as urgent: 2 \"Two\"\n"},
		{WorkItemOptions{}, "urgent 2", "unchanged: 2 \"Two\" is already marked as urgent\n"},
		{WorkItemOptions{Not: true}, "urgent 1", "unchanged: 1 \"One\" is not marked as urgent\n"},
		{WorkItemOptions{}, "urgent 3", "marked as urgent: 3 \"Three\"\n"},
		{WorkItemOptions{Not: true}, "urgent 3", "no longer urgent: 3 \"Three\"\n"},
	} {
		if got := f.workItem(t, step.opts, "", strings.Fields(step.args)...); got != step.want {
			t.Errorf("%s = %q, want %q", step.args, got, step.want)
		}
	}

	// It says so under the row, and moves nothing.
	all := f.workItem(t, WorkItemOptions{}, "", "list")
	if got := numbersListed(all); got != "1 2 3" || strings.Count(all, "\n  ↳ urgent\n") != 1 {
		t.Errorf("the listing is\n%s", all)
	}
	f.workItem(t, WorkItemOptions{}, "", "waits", "2", "1")
	if got := f.workItem(t, WorkItemOptions{Urgent: true}, "", "list"); numbersListed(got) != "2" || !strings.Contains(got, "\n  ↳ urgent; waits on 1\n") {
		t.Errorf("list --urgent is\n%s", got)
	}
	if got := f.workItem(t, WorkItemOptions{}, "", "show", "2"); !strings.Contains(got, "\nurgent: yes\n") || !strings.Contains(got, ": marked this urgent\n") {
		t.Errorf("show is\n%s", got)
	}
	f.out.Reset()
	if err := Roadmap(f.inv(f.sessionEnv(), ""), RoadmapOptions{}); err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(f.out.String(), "Todo, urgent") {
		t.Errorf("the roadmap is\n%s", f.out.String())
	}
	if data := boardPageFrom(readBoard(t, folder), "", fixtureNow); !data.Items[1].Urgent || data.Items[0].Urgent {
		t.Errorf("the page has %+v", data.Items)
	}

	// What ended is not urgent, and is again when it is reopened.
	f.workItem(t, WorkItemOptions{}, "", "close", "2", "done")
	if got := f.workItem(t, WorkItemOptions{}, "", "show", "2"); strings.Contains(got, "urgent: yes") {
		t.Errorf("show of what is done is\n%s", got)
	}
	if got := f.workItem(t, WorkItemOptions{Closed: true}, "", "list"); strings.Contains(got, "urgent") {
		t.Errorf("list --closed is\n%s", got)
	}
	if got := f.workItem(t, WorkItemOptions{Urgent: true}, "", "list"); !strings.HasPrefix(got, "no open work items match\n") {
		t.Errorf("list --urgent with none is\n%s", got)
	}
	f.workItem(t, WorkItemOptions{}, "", "close", "3", "dropped")
	if got := f.workItem(t, WorkItemOptions{}, "", "urgent", "3"); got != "marked as urgent: 3 \"Three\"\n3 is dropped: the mark shows once it is open again\n" {
		t.Errorf("urgent on what was dropped = %q", got)
	}
	f.workItem(t, WorkItemOptions{}, "", "reopen", "2")
	f.workItem(t, WorkItemOptions{}, "", "later", "3")
	if got := f.workItem(t, WorkItemOptions{Urgent: true}, "", "list"); numbersListed(got) != "2" || !strings.Contains(got, "later: 1 (--later shows them)") {
		t.Errorf("list --urgent with one put off is\n%s", got)
	}
	if got := f.workItem(t, WorkItemOptions{Urgent: true, Later: true}, "", "list"); numbersListed(got) != "3" {
		t.Errorf("list --later --urgent is\n%s", got)
	}

	for _, c := range []struct {
		opts   WorkItemOptions
		args   string
		reason string
	}{
		{WorkItemOptions{}, "urgent 4", ReasonIsRoadmapItem},
		{WorkItemOptions{Not: true}, "urgent 4", ReasonIsRoadmapItem},
		{WorkItemOptions{}, "urgent 41", ReasonNoSuchWorkItem},
		{WorkItemOptions{}, "urgent", ""},
		{WorkItemOptions{}, "urgent 1 2", ""},
		{WorkItemOptions{Urgent: true}, "urgent 1", ""},
		{WorkItemOptions{Not: true}, "tag 1 a", ""},
	} {
		var refused *protocol.Error
		err := WorkItem(f.inv(f.sessionEnv(), "", strings.Fields(c.args)...), c.opts)
		if !errors.As(err, &refused) || refused.Details["reason"] != c.reason {
			t.Errorf("%s %+v = %v, want the reason %q", c.args, c.opts, err, c.reason)
		}
	}
}
