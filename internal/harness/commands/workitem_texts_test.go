package commands

import (
	"bytes"
	"errors"
	"strings"
	"testing"
	"time"

	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// Two members change one description on two machines at once: neither text is
// lost, and it is settled only by somebody who says so.
func TestWorkItemEditKeepsWhatItsWriterDidNotSee(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	f.workItem(t, WorkItemOptions{}, "One\n\nA.", "add")
	// Both write over A: the second from the board as it was before the first.
	store, stale := workitem.Store{Folder: folder}, readBoard(t, folder).Items[0]
	at := func(title, text, who string) {
		t.Helper()
		set := workitem.Fields{Description: &text}
		if title != "" {
			set.Title = &title
		}
		if err := store.Change(stale, &set, "", workitem.Author{Member: who}); err != nil {
			t.Fatal(err)
		}
	}
	at("One, as Dana says", "Dana's.", "dana@example.com")
	at("One, as Sam says", "Sam's.", "sam@example.com")
	one := func() *workitem.Item { return readBoard(t, folder).Items[0] }
	it := one()
	other := map[string]string{"Dana's.": "dana@example.com", "Sam's.": "sam@example.com"}
	if len(it.DescriptionBeside) != 1 || len(it.TitleBeside) != 1 || it.Description == it.DescriptionBeside[0].Text {
		t.Fatalf("two at once: %+v", it)
	}
	lost := it.DescriptionBeside[0].Text
	if got := f.workItem(t, WorkItemOptions{}, "", "show", "1"); !strings.Contains(got, "1 has another description too, written at the same time by "+other[lost]+": brigade work-item show 1 --beside prints it") {
		t.Errorf("show =\n%s", got)
	}
	if got := f.workItem(t, WorkItemOptions{Beside: true}, "", "show", "1"); !strings.Contains(got, lost) || !strings.Contains(got, it.Description) || !strings.Contains(got, "another title, ") || !strings.HasSuffix(got, "brigade work-item edit 1 --settle "+strings.Join(it.Versions(), ",")+" keeps the title and the description it is sent, and none of these\n") {
		t.Errorf("show --beside =\n%s", got)
	}

	if got := boardPageFrom(readBoard(t, folder), "ops", time.Now()).Items[0].Beside; !strings.Contains(got, "It has another title too, written at the same time by ") || !strings.Contains(got, ", and another description too, ") {
		t.Errorf("the page says %q", got)
	}

	// Kim is shown one of the two and writes over that: the other stands on,
	// and so do both titles, which the edit sends as it was shown one.
	got := f.workItem(t, WorkItemOptions{}, it.Title+"\n\nKim's.", "edit", "1")
	if !strings.Contains(got, "1 has another description too, written at the same time by "+other[lost]) || !strings.Contains(got, "1 has another title too") {
		t.Errorf("edit =\n%s", got)
	}
	if now := one(); now.Description != "Kim's." || len(now.DescriptionBeside) != 1 || now.DescriptionBeside[0].Text != lost || len(now.TitleBeside) != 1 {
		t.Errorf("after the edit: %+v", now)
	}
	// The same text again changes nothing, and settles nothing.
	if got := f.workItem(t, WorkItemOptions{}, it.Title+"\n\nKim's.", "edit", "1"); !strings.HasPrefix(got, "unchanged: ") || !strings.Contains(got, "has another description too") {
		t.Errorf("the same edit again =\n%s", got)
	}
	// With the word it does: this one.
	if got := f.workItem(t, WorkItemOptions{Settle: ptrTo(strings.Join(one().Versions(), ","))}, it.Title+"\n\nKim's.", "edit", "1"); !strings.HasPrefix(got, "edited: ") || strings.Contains(got, "too, written at the same time") {
		t.Errorf("edit --settle =\n%s", got)
	}
	now := one()
	if now.Description != "Kim's." || now.DescriptionBeside != nil || now.TitleBeside != nil {
		t.Errorf("settled: %+v", now)
	}
	if last := now.History[len(now.History)-1].What; last != "title settled; description settled" {
		t.Errorf("the history says %q", last)
	}
	if got := f.workItem(t, WorkItemOptions{Beside: true}, "", "show", "1"); !strings.Contains(got, "no other title and no other description") {
		t.Errorf("show --beside of a settled one =\n%s", got)
	}
}

// An edit that says which version it was made from is refused once another
// stands there.
func TestWorkItemEditOverAVersion(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	f.workItem(t, WorkItemOptions{}, "One\n\nA.", "add")
	inv := f.inv(f.sessionEnv(), "", "show", "1")
	var stderr bytes.Buffer
	inv.Err = &stderr
	if err := WorkItem(inv, WorkItemOptions{Description: true}); err != nil {
		t.Fatal(err)
	}
	version, _, _ := strings.Cut(strings.TrimPrefix(stderr.String(), "version: "), " ")
	if it := readBoard(t, folder).Items[0]; version != workItemVersion(it) || len(version) != 17 {
		t.Fatalf("show --description says on stderr %q", stderr.String())
	}
	f.workItem(t, WorkItemOptions{Over: &version}, "One\n\nB.", "edit", "1")
	refused := func(over, stdin, reason, field string) {
		t.Helper()
		var perr *protocol.Error
		if err := WorkItem(f.inv(f.sessionEnv(), stdin, "edit", "1"), WorkItemOptions{Over: &over}); !errors.As(err, &perr) || perr.Details["reason"] != reason || perr.Details["field"] != field {
			t.Errorf("--over %s: %v", over, err)
		}
	}
	refused(version, "One\n\nC.", ReasonTextChanged, "description")
	refused("nonsense", "One\n\nC.", ReasonVersion, "over")
	// A script whose show failed sends nothing, and still asked for the guard.
	refused("", "One\n\nC.", ReasonVersion, "over")
	// A title alone sends no description, so another one there is no matter.
	f.workItem(t, WorkItemOptions{Over: &version}, "Two", "edit", "1")
	refused(version, "Three", ReasonTextChanged, "title")
	if it := readBoard(t, folder).Items[0]; it.Title != "Two" || it.Description != "B." {
		t.Errorf("a refused edit changed something: %+v", it)
	}
}

// Settling names what was read, so nothing that was written since goes from
// sight, wherever it stands: on top, or beside from a machine whose clock is
// behind.
func TestWorkItemEditSettlesOnlyWhatWasRead(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	f.workItem(t, WorkItemOptions{}, "One\n\nA.", "add")
	store, stale := workitem.Store{Folder: folder}, readBoard(t, folder).Items[0]
	one := func() *workitem.Item { return readBoard(t, folder).Items[0] }
	atOnce := func(text string) {
		t.Helper()
		if err := store.Change(stale, &workitem.Fields{Description: &text}, "", workitem.Author{Member: text}); err != nil {
			t.Fatal(err)
		}
	}
	refused := func(opts WorkItemOptions, stdin, reason string) {
		t.Helper()
		var perr *protocol.Error
		if err := WorkItem(f.inv(f.sessionEnv(), stdin, "edit", "1"), opts); !errors.As(err, &perr) || perr.Details["reason"] != reason {
			t.Errorf("edit %+v: %v, want %s", opts, err, reason)
		}
	}
	atOnce("Dana's.")
	atOnce("Sam's.")
	read := strings.Join(one().Versions(), ",")
	atOnce("Lee's.")
	refused(WorkItemOptions{Settle: &read}, "One\n\nMine.", ReasonTextChanged)
	if it := one(); len(it.DescriptionBeside) != 2 {
		t.Fatalf("a refused settle changed something: %+v", it)
	}
	read = strings.Join(one().Versions(), ",")
	refused(WorkItemOptions{Settle: &read}, "One", ReasonTextNeeded)
	refused(WorkItemOptions{Settle: ptrTo("all")}, "One\n\nMine.", ReasonVersion)
	refused(WorkItemOptions{Settle: ptrTo("")}, "One\n\nMine.", ReasonVersion)
	if err := WorkItem(f.inv(f.sessionEnv(), "One\n\nMine.", "edit", "1"), WorkItemOptions{Settle: &read, Over: &read}); err == nil {
		t.Error("--over and --settle were taken together")
	}
	f.workItem(t, WorkItemOptions{Settle: &read}, "One\n\nMine.", "edit", "1")
	if it := one(); it.Description != "Mine." || it.DescriptionBeside != nil || it.Title != "One" {
		t.Errorf("settled: %+v", it)
	}
}

// The very words that were read count as read, whoever wrote them last.
func TestWorkItemEditOverTheSameWords(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	f.workItem(t, WorkItemOptions{}, "One\n\nA.", "add")
	store, stale := workitem.Store{Folder: folder}, readBoard(t, folder).Items[0]
	same := "Same."
	var versions []string
	for range 2 {
		if err := store.Change(stale, &workitem.Fields{Description: &same}, "", workitem.Author{Member: "dana@example.com"}); err != nil {
			t.Fatal(err)
		}
		versions = append(versions, workItemVersion(readBoard(t, folder).Items[0]))
	}
	// The first of the two is the one read; which of them is shown now is
	// their names' to say.
	f.workItem(t, WorkItemOptions{Over: &versions[0]}, "One\n\nB.", "edit", "1")
	if it := readBoard(t, folder).Items[0]; it.Description != "B." || it.DescriptionBeside != nil {
		t.Errorf("over the same words: %+v", it)
	}
}
