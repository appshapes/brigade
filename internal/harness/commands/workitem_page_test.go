package commands

import (
	"bytes"
	"encoding/json/v2"
	"errors"
	"io/fs"
	"net/url"
	"os"
	"os/exec"
	"path/filepath"
	"reflect"
	"runtime"
	"slices"
	"strconv"
	"strings"
	"testing"
	"time"
	"unicode"

	"github.com/appshapes/brigade/internal/harness/foldersync"
	"github.com/appshapes/brigade/internal/harness/teamfile"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// The tests of `brigade work-item page` (work item 353). The filters
// themselves run in the browser; these tests pin what the page carries:
// the board's data, the filters' choices, the fixed markup with its
// policy, and the board folder it is read from, in a session and in a
// terminal. The dialog a card opens (work item 548) is held at the end,
// and the page's opener in workitem_page_open_test.go.

// pageParts splits a written page into its JSON data, its style and its
// script, and fails the test when the page is not the fixed markup.
func pageParts(t *testing.T, page string) (data boardPageData, style, script string) {
	t.Helper()
	cut := func(s, from, to string) (string, string) {
		_, rest, ok := strings.Cut(s, from)
		if !ok {
			t.Fatalf("the page has no %q", from)
		}
		in, after, ok := strings.Cut(rest, to)
		if !ok {
			t.Fatalf("the page has no %q after %q", to, from)
		}
		return in, after
	}
	style, _ = cut(page, "<style>", "</style>")
	raw, rest := cut(page, `<script id="board-data" type="application/json">`, "</script>")
	script, _ = cut(rest, "<script>", "</script>")
	if err := json.Unmarshal([]byte(raw), &data); err != nil {
		t.Fatalf("the page's data is no JSON: %v", err)
	}
	return data, style, script
}

// boardFiles lists every file under the board folder, for a check that a
// page wrote nothing there.
func boardFiles(t *testing.T, folder string) []string {
	t.Helper()
	var files []string
	err := filepath.WalkDir(folder, func(p string, d fs.DirEntry, err error) error {
		if err != nil {
			return err
		}
		if !d.IsDir() {
			files = append(files, p)
		}
		return nil
	})
	if err != nil && !errors.Is(err, fs.ErrNotExist) {
		t.Fatal(err)
	}
	return files
}

// TestWorkItemPageCarriesTheBoard writes the page of a board with a
// hidden list, a list the board no longer has, a closed work item, a
// comment, and assignees and tags that differ only in case, and reads
// the page's data back: the lists in the board's order then the one it
// no longer has, the cards in that order then by number, the closed one
// too, and each filter's choices once, sorted without case. The board
// folder is read and not written, and no adapter is spawned.
func TestWorkItemPageCarriesTheBoard(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)

	f.workItem(t, WorkItemOptions{Mine: true, Tag: "bug,web"}, "Fix the login redirect\n\nSteps:\n1. Sign out\n", "add")
	f.workItem(t, WorkItemOptions{List: "doing", To: "Bob@example.com", Tag: "API"}, "Add a board", "add")
	f.workItem(t, WorkItemOptions{List: "doing", To: "bob@example.com", Tag: "api"}, "Old work", "add")
	f.workItem(t, WorkItemOptions{}, "Done on staging.", "comment", "3")
	f.workItem(t, WorkItemOptions{}, "", "close", "3", "done")
	f.workItem(t, WorkItemOptions{}, "Parked idea", "add")
	f.workItem(t, WorkItemOptions{Drops: []string{"doing"}}, "", "set-lists", "Todo", "Done", "Review")
	f.workItem(t, WorkItemOptions{}, "", "move", "4", "review")
	f.workItem(t, WorkItemOptions{}, "", "hide-list", "review")

	before := boardFiles(t, folder)
	out, spawned := filepath.Join(f.dirs.Root, "board.html"), f.rec.count()
	got := f.workItem(t, WorkItemOptions{Out: out}, "", "page")
	want := "wrote: " + fileURL(out) + "\n" +
		"the Brigade Board as one read-only page: 3 open and 1 closed work items in 3 lists; open it in a browser, and run brigade work-item page again for later changes\n"
	if got != want {
		t.Fatalf("page =\n%s\nwant\n%s", got, want)
	}
	if after := boardFiles(t, folder); !slices.Equal(before, after) {
		t.Fatalf("the page changed the board folder:\nbefore %v\nafter  %v", before, after)
	}
	if n := f.rec.count(); n != spawned {
		t.Fatalf("%d adapter spawns, want none", n-spawned)
	}
	page, err := os.ReadFile(out)
	if err != nil {
		t.Fatal(err)
	}
	if runtime.GOOS != "windows" {
		if fi, err := os.Stat(out); err != nil || fi.Mode().Perm() != 0o600 {
			t.Fatalf("the page's mode: %v %v, want 0600", fi.Mode(), err)
		}
	}
	data, _, _ := pageParts(t, string(page))
	// A page --out named is the member's file and stays a snapshot (ADR 0047).
	if data.Reload {
		t.Fatal("a page --out named reloads itself")
	}

	if data.Team != fixtureTeamName || data.Generated != fixtureNow.UTC().Format(pageStamp) || data.Latest != fixtureNow.UTC().Format(pageStamp) {
		t.Fatalf("team %q generated %q latest %q", data.Team, data.Generated, data.Latest)
	}
	wantLists := []boardPageList{
		{Key: "todo", Name: "Todo"}, {Key: "done", Name: "Done"}, {Key: "review", Name: "Review", Hidden: true}, {Key: "doing", Name: "doing", Gone: true},
	}
	if !slices.Equal(data.Lists, wantLists) {
		t.Fatalf("lists = %+v\nwant %+v", data.Lists, wantLists)
	}
	var order []int
	for _, it := range data.Items {
		order = append(order, it.Number)
	}
	if !slices.Equal(order, []int{1, 4, 2, 3}) {
		t.Fatalf("the cards' order = %v, want 1 (Todo), 4 (Review), 2 and 3 (the list the board no longer has)", order)
	}
	first, closed := data.Items[0], data.Items[3]
	if first.Title != "Fix the login redirect" || first.Assignee != "alice@example.com" || !slices.Equal(first.Tags, []string{"bug", "web"}) ||
		first.Description != "Steps:\n1. Sign out" || first.Closed || first.List != "todo" {
		t.Fatalf("card 1 = %+v", first)
	}
	if !closed.Closed || len(closed.Comments) != 1 || closed.Comments[0].Text != "Done on staging." ||
		closed.Comments[0].By != "alice@example.com" || closed.Comments[0].Session != selfSessionName {
		t.Fatalf("card 3 = %+v", closed)
	}
	if !slices.Equal(data.Assignees, []boardPageChoice{{"alice@example.com", foldKey("alice@example.com")}, {"Bob@example.com", foldKey("bob@example.com")}}) {
		t.Fatalf("the assignee choices = %q", data.Assignees)
	}
	if !slices.Equal(data.Tags, []boardPageChoice{{"API", foldKey("api")}, {"bug", foldKey("bug")}, {"web", foldKey("web")}}) {
		t.Fatalf("the tag choices = %q", data.Tags)
	}
	if card := data.Items[2]; !slices.Equal(card.AssigneeKeys, []string{foldKey("bob@example.com")}) || !slices.Equal(card.TagKeys, []string{foldKey("api")}) {
		t.Fatalf("card 2's keys = %q %q", card.AssigneeKeys, card.TagKeys)
	}
}

// TestWorkItemPageDefaultPathAndJSON: with no --out the page goes to
// Brigade's state directory, under pages/, named after the board folder;
// --json says where, as a path and as a file: URL, with the counts.
func TestWorkItemPageDefaultPathAndJSON(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	f.workItem(t, WorkItemOptions{}, "One", "add")

	inv := f.inv(f.sessionEnv(), "", "page")
	inv.JSON = true
	f.out.Reset()
	if err := WorkItem(inv, WorkItemOptions{}); err != nil {
		t.Fatal(err)
	}
	var env struct {
		Result workItemPageResult `json:"result"`
	}
	if err := json.Unmarshal(f.out.Bytes(), &env); err != nil {
		t.Fatalf("--json: %v: %s", err, f.out.String())
	}
	want := filepath.Join(f.stateDir, PagesDir, "board-"+filepath.Base(folder)+".html")
	res := env.Result
	if res.Path != want || res.URL != fileURL(want) || res.Open != 1 || res.Closed != 0 || res.Lists != 3 ||
		res.Verb != "page" || res.SelfSessionID != selfSessionID || res.Note != WorkItemPageNote+PageOpenedNote {
		t.Fatalf("result = %+v\nwant the path %s", res, want)
	}
	raw, err := os.ReadFile(want)
	if err != nil {
		t.Fatalf("the page was not written: %v", err)
	}
	// The page under the state directory reloads itself, and carries the
	// board's state and the page's format, which a watcher reads (ADR 0047).
	if data, _, _ := pageParts(t, string(raw)); !data.Reload {
		t.Fatal("the page under the state directory does not reload itself")
	}
	m, err := pageMarkOf(want)
	if err != nil {
		t.Fatal(err)
	}
	board, err := workitem.State(folder)
	if err != nil {
		t.Fatal(err)
	}
	if m.state != pageState(board, fixtureTeamName) || m.format != pageFormat {
		t.Fatalf("the page's mark = %+v, want the board's state and format %d", m, pageFormat)
	}
	if wrote, err := RefreshBoardPage(f.stateDir, folder, fixtureTeamName, fixtureNow); err != nil || wrote {
		t.Fatalf("a watcher after the command: wrote %v, %v; want the page current", wrote, err)
	}
	if runtime.GOOS != "windows" {
		// A pages directory made open before is made private again.
		//nolint:gosec // G302: the test opens the directory on purpose
		if err := os.Chmod(filepath.Dir(want), 0o755); err != nil {
			t.Fatal(err)
		}
		if err := WorkItem(f.inv(f.sessionEnv(), "", "page"), WorkItemOptions{}); err != nil {
			t.Fatal(err)
		}
		if fi, err := os.Stat(filepath.Dir(want)); err != nil || fi.Mode().Perm() != 0o700 {
			t.Fatalf("the pages directory's mode: %v %v, want 0700", fi.Mode(), err)
		}
	}
}

// TestWorkItemPageFileURL: the URL a terminal opens, for a POSIX path, a
// Windows drive path and a Windows UNC path, as filepath.ToSlash gives
// them.
func TestWorkItemPageFileURL(t *testing.T) {
	t.Parallel()
	for in, want := range map[string]string{
		"/home/a/b c.html":      "file:///home/a/b%20c.html",
		"C:/Users/a/b.html":     "file:///C:/Users/a/b.html",
		"//server/share/b.html": "file://server/share/b.html",
	} {
		if got := fileURL(filepath.FromSlash(in)); got != want {
			t.Errorf("fileURL(%q) = %q, want %q", in, got, want)
		}
	}
}

// TestWorkItemPageMarkupIsFixed: a board's words never become markup. A
// title that tries to end the data element and a description with the
// other characters that matter in a script element travel as \u escapes
// inside the JSON and come back whole; the page carries only its own two
// script elements, and its policy names the exact hashes of its style
// and its script and lets nothing load.
func TestWorkItemPageMarkupIsFixed(t *testing.T) {
	t.Parallel()
	hostile := `</script><script>alert(1)</script><!-- <img src=x onerror=alert(2)>`
	data := boardPageData{
		Generated: "2026-11-16 12:00 UTC",
		Lists:     []boardPageList{{Key: "todo", Name: "Todo"}},
		Items: []boardPageItem{{
			Number: 1, Title: hostile, List: "todo", Tags: []string{"<b>"}, Description: "a & b\u2028c\u2029d >", Comments: []boardPageComment{},
		}},
		Assignees: []boardPageChoice{},
		Tags:      []boardPageChoice{{Name: "<b>", Key: "<b>"}},
	}
	raw, err := renderBoardPage(data, "")
	if err != nil {
		t.Fatal(err)
	}
	page := string(raw)
	if n := strings.Count(page, "<script"); n != 2 {
		t.Fatalf("%d script elements, want the page's own two", n)
	}
	for _, bad := range []string{"<img", "<!--", "alert(1)</script>", "\u2028", "\u2029", "<b>"} {
		if strings.Contains(page, bad) {
			t.Fatalf("the page carries %q outside the escaped data", bad)
		}
	}
	back, style, script := pageParts(t, page)
	if back.Items[0].Title != hostile || back.Items[0].Description != data.Items[0].Description || back.Tags[0].Name != "<b>" {
		t.Fatalf("the data did not come back whole: %+v", back.Items[0])
	}
	if style != pageStyle || script != pageScript {
		t.Fatalf("the page's style or script is not the fixed text")
	}
	policy := "default-src 'none'; style-src " + cspHash(pageStyle) + "; script-src " + cspHash(pageScript) + "; base-uri 'none'; form-action 'none'"
	if !strings.Contains(page, `http-equiv="Content-Security-Policy" content="`+policy+`"`) {
		t.Fatalf("the page's policy is not %q", policy)
	}
	if strings.Contains(pageScript, "innerHTML") || strings.Contains(pageScript, "insertAdjacentHTML") || strings.Contains(pageScript, "document.write") {
		t.Fatalf("the script puts text in the page as markup")
	}
}

// terminalBoard lays out a checkout whose team file carries the given
// sync member and returns its toplevel and the board folder a terminal
// resolves for it.
func terminalBoard(t *testing.T, f *fixture, sync string) (top, folder string) {
	t.Helper()
	top = filepath.Join(f.dirs.Root, "page-checkout")
	//nolint:gosec // G301: an ordinary checkout tree
	if err := os.MkdirAll(filepath.Join(top, ".git"), 0o755); err != nil {
		t.Fatal(err)
	}
	doc := `{"version":1,"adapter":"supabase","url":"https://abc.supabase.co","publishable_key":"sb_publishable_x","team_ref":"` + pageTeamRef + `","team_name":"devs"` + sync + `}`
	//nolint:gosec // G306: a committed team file IS 0644
	if err := os.WriteFile(filepath.Join(top, teamfile.FileName), []byte(doc), 0o644); err != nil {
		t.Fatal(err)
	}
	return top, foldersync.BoardPath(f.dirs.BrigadeState, pageTeamRef)
}

// pageTeamRef is the team of the terminal's checkout.
const pageTeamRef = "t_page"

// reasonOf is a refusal's details.reason, "" for any other error.
func reasonOf(err error) string {
	var perr *protocol.Error
	if errors.As(err, &perr) {
		return perr.Details["reason"]
	}
	return ""
}

// pageInTerminal runs `work-item page` from a human's shell in dir.
func (f *fixture) pageInTerminal(dir string) error {
	inv := f.inv(f.terminalEnv(), "", "page")
	inv.Deps.Getwd = func() (string, error) { return dir, nil }
	f.out.Reset()
	return WorkItem(inv, WorkItemOptions{})
}

// TestWorkItemPageInATerminal: outside a session the page is the board
// of the team whose file is in the checkout, at the folder the
// session-start hook gives it; each way that comes to nothing is refused
// with its own reason, and a terminal never makes a board folder.
func TestWorkItemPageInATerminal(t *testing.T) {
	t.Parallel()
	f := newFixture(t)

	if err := f.pageInTerminal(f.dirs.Root); reasonOf(err) != ReasonTeamFileMissing {
		t.Fatalf("outside a checkout: %v, want %s", err, ReasonTeamFileMissing)
	}
	top, _ := terminalBoard(t, f, "")
	if err := f.pageInTerminal(top); reasonOf(err) != ReasonNoBoard || !strings.Contains(err.Error(), "does not turn on") {
		t.Fatalf("a team file with no board: %v", err)
	}
	top, folder := terminalBoard(t, f, `,"sync":{"board":true}`)
	if err := f.pageInTerminal(top); reasonOf(err) != ReasonBoardNotHere || !strings.Contains(err.Error(), "no copy") {
		t.Fatalf("a board this machine has no copy of: %v", err)
	}
	if _, err := os.Stat(folder); !errors.Is(err, fs.ErrNotExist) {
		t.Fatalf("the refused call made the board folder: %v", err)
	}

	store := workitem.Store{Folder: folder, Now: func() time.Time { return fixtureNow }}
	board, err := workitem.Read(folder)
	if err != nil {
		t.Fatal(err)
	}
	title := "From a terminal"
	if _, err := store.Add(board, workitem.Fields{Title: &title, List: new("todo")}, workitem.Author{Member: "carol@example.com"}); err != nil {
		t.Fatal(err)
	}
	if err := f.pageInTerminal(top); err != nil {
		t.Fatalf("the page from a terminal: %v", err)
	}
	want := filepath.Join(f.dirs.BrigadeState, PagesDir, "board-"+filepath.Base(folder)+".html")
	if !strings.HasPrefix(f.out.String(), "wrote: "+fileURL(want)+"\n") {
		t.Fatalf("page = %q, want it written to %s", f.out.String(), want)
	}
	page, err := os.ReadFile(want)
	if err != nil {
		t.Fatal(err)
	}
	data, _, _ := pageParts(t, string(page))
	if data.Team != "devs" || len(data.Items) != 1 || data.Items[0].Title != title {
		t.Fatalf("the terminal's page = %+v", data)
	}
}

// TestWorkItemPageRefusals: page takes no words and no flag but --out
// and --no-open, and --out may name neither a file in the board folder, which file sync
// would share, nor one in a directory that does not exist. A relative
// --out is the caller's directory's.
func TestWorkItemPageRefusals(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	f.workItem(t, WorkItemOptions{}, "One", "add")
	run := func(opts WorkItemOptions, args ...string) error {
		f.out.Reset()
		inv := f.inv(f.sessionEnv(), "", append([]string{"page"}, args...)...)
		inv.Deps.Getwd = func() (string, error) { return f.dirs.Root, nil }
		return WorkItem(inv, opts)
	}
	for _, c := range []struct {
		name   string
		opts   WorkItemOptions
		args   []string
		code   protocol.Code
		reason string
	}{
		{name: "a word", args: []string{"now"}, code: protocol.CodeUsage},
		{name: "--all", opts: WorkItemOptions{All: true}, code: protocol.CodeUsage},
		{name: "--out in the board folder", opts: WorkItemOptions{Out: filepath.Join(folder, "board.html")}, code: protocol.CodeInvalidInput, reason: ReasonOutInBoard},
		{name: "--out the board folder itself", opts: WorkItemOptions{Out: folder}, code: protocol.CodeInvalidInput, reason: ReasonOutInBoard},
		{name: "--out in no directory", opts: WorkItemOptions{Out: filepath.Join(f.dirs.Root, "nowhere", "board.html")}, code: protocol.CodeInvalidInput, reason: ReasonNoDirectory},
		{name: "--out a directory", opts: WorkItemOptions{Out: f.dirs.Root}, code: protocol.CodeInvalidInput, reason: ReasonNoDirectory},
	} {
		err := run(c.opts, c.args...)
		var perr *protocol.Error
		if !errors.As(err, &perr) || perr.Code != c.code || (c.reason != "" && perr.Details["reason"] != c.reason) {
			t.Errorf("%s: %v, want %s %s", c.name, err, c.code, c.reason)
		}
	}
	if runtime.GOOS != "windows" {
		// A symlink to the board folder is the board folder.
		link := filepath.Join(f.dirs.Root, "board-link")
		if err := os.Symlink(folder, link); err != nil {
			t.Fatal(err)
		}
		if err := run(WorkItemOptions{Out: filepath.Join(link, "board.html")}); reasonOf(err) != ReasonOutInBoard {
			t.Fatalf("--out through a symlink to the board folder: %v, want %s", err, ReasonOutInBoard)
		}
		// A symlink in the board folder that points out of it: the rename
		// would replace the symlink with the page, in the board folder.
		outside := filepath.Join(f.dirs.Root, "outside.html")
		if err := os.WriteFile(outside, []byte("x"), 0o600); err != nil {
			t.Fatal(err)
		}
		inside := filepath.Join(folder, "link.html")
		if err := os.Symlink(outside, inside); err != nil {
			t.Fatal(err)
		}
		if err := run(WorkItemOptions{Out: inside}); reasonOf(err) != ReasonOutInBoard {
			t.Fatalf("--out a symlink in the board folder that points out of it: %v, want %s", err, ReasonOutInBoard)
		}
		if err := os.Remove(inside); err != nil {
			t.Fatal(err)
		}
	}
	if err := run(WorkItemOptions{Out: "relative.html"}); err != nil {
		t.Fatal(err)
	}
	if _, err := os.Stat(filepath.Join(f.dirs.Root, "relative.html")); err != nil {
		t.Fatalf("a relative --out was not written in the caller's directory: %v", err)
	}
}

// TestWorkItemPageFoldKey: one key for the spellings strings.EqualFold
// takes as one, the listing's own comparison, and two keys otherwise.
func TestWorkItemPageFoldKey(t *testing.T) {
	t.Parallel()
	for _, pair := range [][2]string{{"Σigma", "σigma"}, {"Σigma", "ςigma"}, {"σigma", "ςigma"}, {"Bob@Example.com", "bob@example.COM"}, {"K", "\u212a"}} {
		if !strings.EqualFold(pair[0], pair[1]) || foldKey(pair[0]) != foldKey(pair[1]) {
			t.Errorf("%q and %q: EqualFold %v, keys %q and %q", pair[0], pair[1], strings.EqualFold(pair[0], pair[1]), foldKey(pair[0]), foldKey(pair[1]))
		}
	}
	// A key reads as the lower case of an ASCII name, so a page address
	// carries "server", not some other fold of it.
	for in, want := range map[string]string{"Server": "server", "KS": "ks", "Σ": "σ", "ς": "σ"} {
		if got := foldKey(in); got != want {
			t.Errorf("foldKey(%q) = %q, want %q", in, got, want)
		}
	}
	// Every code point: its key is in its own set of simple folds, and so
	// is every member's. The sets do not overlap, so one key for two
	// strings is one set for each pair of their characters, which is what
	// EqualFold compares.
	for r := rune(0); r <= unicode.MaxRune; r++ {
		if r >= 0xd800 && r <= 0xdfff {
			continue
		}
		key := []rune(foldKey(string(r)))[0]
		inSet := key == r
		for f := unicode.SimpleFold(r); f != r; f = unicode.SimpleFold(f) {
			inSet = inSet || key == f
			if other := []rune(foldKey(string(f)))[0]; other != key {
				t.Fatalf("U+%04X and U+%04X fold together and have the keys U+%04X and U+%04X", r, f, key, other)
			}
		}
		if !inSet {
			t.Fatalf("the key of U+%04X is U+%04X, outside its set of folds", r, key)
		}
	}
	// Two names EqualFold tells apart stay two choices.
	at := time.Date(2026, 11, 16, 12, 0, 0, 0, time.UTC)
	board := &workitem.Board{
		Lists: []workitem.List{{Key: "todo", Name: "Todo"}},
		Items: []*workitem.Item{
			{ID: "a", Number: 1, Title: "A", List: "todo", Tags: []string{"İ"}, CreatedAt: at, UpdatedAt: at},
			{ID: "b", Number: 2, Title: "B", List: "todo", Tags: []string{"i"}, CreatedAt: at, UpdatedAt: at},
		},
	}
	if data := boardPageFrom(board, "", at); len(data.Tags) != 2 || data.Items[0].TagKeys[0] == data.Items[1].TagKeys[0] {
		t.Errorf("İ and i: choices %v, keys %q and %q, want two of each", data.Tags, data.Items[0].TagKeys, data.Items[1].TagKeys)
	}
	for _, pair := range [][2]string{{"İ", "i"}, {"ı", "i"}, {"web", "webs"}, {"ss", "\u00df"}, {"api", "apı"}} {
		if strings.EqualFold(pair[0], pair[1]) || foldKey(pair[0]) == foldKey(pair[1]) {
			t.Errorf("%q and %q share a key", pair[0], pair[1])
		}
	}
}

// pageHarness runs the page's script under Node with no document, as a
// browser would run it but for the part that builds the page, and applies
// its pure functions to the cases on stdin: each filter set's view, each
// address's filters, and each address back from its filters.
const pageHarness = `
const vm = require("vm");
const fs = require("fs");
const script = fs.readFileSync(process.argv[2], "utf8");
const input = JSON.parse(fs.readFileSync(0, "utf8"));
const sandbox = {};
vm.runInNewContext(script, sandbox);
const p = sandbox.brigadeBoardPage;
const views = input.filters.map(function (f) {
  const v = p.view(input.data, f);
  return { columns: v.columns.map(function (c) { return { list: c.list.key, numbers: c.items.map(function (it) { return it.number; }) }; }), left: v.left };
});
const parsed = input.hashes.map(function (h) { return p.parseHash(h, input.data); });
const back = parsed.map(function (f) { return p.toHash(f); });
process.stdout.write(JSON.stringify({ views: views, parsed: parsed, back: back }));
`

// pageColumn and pageView are what the harness reports of one view.
type pageColumn struct {
	List    string `json:"list"`
	Numbers []int  `json:"numbers"`
}

type pageView struct {
	Columns []pageColumn `json:"columns"`
	Left    []string     `json:"left"`
}

// pageFilters is the script's filter set.
type pageFilters struct {
	Assignee string `json:"assignee"`
	Tag      string `json:"tag"`
	List     string `json:"list"`
	Hidden   bool   `json:"hidden"`
	Closed   bool   `json:"closed"`
	By       string `json:"by"`
}

// pageNode is the node the page's script runs under: needed in CI on
// Linux; elsewhere a test is skipped without it.
func pageNode(t *testing.T) string {
	t.Helper()
	node, err := exec.LookPath("node")
	if err != nil {
		if os.Getenv("CI") != "" && runtime.GOOS == "linux" {
			t.Fatalf("node is not on PATH, and CI needs it to run the page's script: %v", err)
		}
		t.Skip("node is not on PATH")
	}
	return node
}

// runPageScript runs harness under node with the page's script as its
// argument and input on stdin, and returns what it wrote.
func runPageScript(t *testing.T, node, harness string, input []byte) []byte {
	t.Helper()
	dir := t.TempDir()
	scriptFile, harnessFile := filepath.Join(dir, "page.js"), filepath.Join(dir, "harness.js")
	if err := os.WriteFile(scriptFile, []byte(pageScript), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(harnessFile, []byte(harness), 0o600); err != nil {
		t.Fatal(err)
	}
	cmd := exec.CommandContext(t.Context(), node, harnessFile, scriptFile) //nolint:gosec // G204: the test's own node and files
	cmd.Stdin = bytes.NewReader(input)
	raw, err := cmd.Output()
	if err != nil {
		var exit *exec.ExitError
		if errors.As(err, &exit) {
			t.Fatalf("node: %v: %s", err, exit.Stderr)
		}
		t.Fatalf("node: %v", err)
	}
	return raw
}

// TestWorkItemPageScriptFilters runs the page's own filter functions under
// Node, on a board with a hidden list, a list the board no longer has, a
// closed work item, and an assignee and a tag spelt with three forms of
// sigma: each filter alone and together, the hidden lists' switch, a list
// named in the filter, and addresses that name choices the page has, has
// not, or cannot read. Node is needed in CI on Linux; elsewhere the test
// is skipped without it.
func TestWorkItemPageScriptFilters(t *testing.T) {
	t.Parallel()
	node := pageNode(t)
	at := time.Date(2026, 11, 16, 12, 0, 0, 0, time.UTC)
	item := func(n int, list, assignee string, ended bool, tags ...string) *workitem.Item {
		state := workitem.StateOpen
		if ended {
			state = workitem.StateEnded
		}
		return &workitem.Item{ID: "i" + strconv.Itoa(n), Number: n, Title: "Item " + strconv.Itoa(n), List: list, Assignee: assignee,
			Tags: tags, State: state, CreatedAt: at, UpdatedAt: at}
	}
	board := &workitem.Board{
		Lists: []workitem.List{{Key: "todo", Name: "Todo"}, {Key: "parked", Name: "Parked", Hidden: true}, {Key: "done", Name: "Done"}},
		Items: []*workitem.Item{
			item(1, "todo", "Σam@x", false, "Σigma"),
			item(2, "todo", "ςam@x", false, "σigma", "web"),
			item(3, "parked", "bob", false, "web"),
			item(4, "done", "", true),
			item(5, "old", "bob", false),
			item(6, "done", "", false, "WEB"),
		},
	}
	data := boardPageFrom(board, "ops", at)
	sam, web, bob := "="+foldKey("σam@x"), "="+foldKey("web"), "="+foldKey("bob")
	if len(data.Assignees) != 2 || len(data.Tags) != 2 {
		t.Fatalf("the choices: %v %v, want two assignees and two tags", data.Assignees, data.Tags)
	}
	col := func(list string, numbers ...int) pageColumn {
		return pageColumn{List: list, Numbers: append([]int{}, numbers...)}
	}
	cases := []struct {
		name string
		f    pageFilters
		want pageView
	}{
		{"no filter", pageFilters{}, pageView{[]pageColumn{col("todo", 1, 2), col("done", 6), col("old", 5)}, []string{"Parked (1)"}}},
		{"an assignee spelt two ways", pageFilters{Assignee: sam}, pageView{[]pageColumn{col("todo", 1, 2), col("done")}, []string{}}},
		{"nobody", pageFilters{Assignee: "-"}, pageView{[]pageColumn{col("todo"), col("done", 6)}, []string{}}},
		{"a tag spelt three ways", pageFilters{Tag: "=" + foldKey("Σigma")}, pageView{[]pageColumn{col("todo", 1, 2), col("done")}, []string{}}},
		{"a tag in two cases, one in a hidden list", pageFilters{Tag: web}, pageView{[]pageColumn{col("todo", 2), col("done", 6)}, []string{"Parked (1)"}}},
		{"the hidden lists", pageFilters{Hidden: true}, pageView{[]pageColumn{col("todo", 1, 2), col("parked", 3), col("done", 6), col("old", 5)}, []string{}}},
		{"a hidden list named", pageFilters{List: "parked"}, pageView{[]pageColumn{col("parked", 3)}, []string{}}},
		{"another list named, the hidden ones on", pageFilters{List: "done", Hidden: true}, pageView{[]pageColumn{col("done", 6)}, []string{}}},
		{"the closed ones", pageFilters{List: "done", Closed: true}, pageView{[]pageColumn{col("done", 4, 6)}, []string{}}},
		{"an assignee and the hidden lists", pageFilters{Assignee: bob, Hidden: true}, pageView{[]pageColumn{col("todo"), col("parked", 3), col("done"), col("old", 5)}, []string{}}},
		{"an assignee and a tag", pageFilters{Assignee: sam, Tag: web}, pageView{[]pageColumn{col("todo", 2), col("done")}, []string{}}},
	}
	whole := "#assignee=" + url.QueryEscape(sam) + "&tag=" + url.QueryEscape(web) + "&list=parked&hidden=1&closed=1&by=roadmap"
	whole = strings.ReplaceAll(whole, "+", "%20")
	hashes := []string{whole, "#tag=%3Dgone&list=nolist&assignee=%3Dnobody%40x&hidden=yes&closed=0&by=lists", "#tag=%E0%A4%A&assignee=-", "", "#junk&=1&list"}
	wantParsed := []pageFilters{{Assignee: sam, Tag: web, List: "parked", Hidden: true, Closed: true, By: "roadmap"}, {}, {Assignee: "-"}, {}, {}}

	filters := make([]pageFilters, 0, len(cases))
	for _, c := range cases {
		filters = append(filters, c.f)
	}
	input, err := json.Marshal(map[string]any{"data": data, "filters": filters, "hashes": hashes})
	if err != nil {
		t.Fatal(err)
	}
	raw := runPageScript(t, node, pageHarness, input)
	var got struct {
		Views  []pageView    `json:"views"`
		Parsed []pageFilters `json:"parsed"`
		Back   []string      `json:"back"`
	}
	if err := json.Unmarshal(raw, &got); err != nil {
		t.Fatalf("the harness's output: %v: %s", err, raw)
	}
	for i, c := range cases {
		if !reflect.DeepEqual(got.Views[i], c.want) {
			t.Errorf("%s: %+v\nwant %+v", c.name, got.Views[i], c.want)
		}
	}
	for i, want := range wantParsed {
		if got.Parsed[i] != want {
			t.Errorf("parseHash(%q) = %+v, want %+v", hashes[i], got.Parsed[i], want)
		}
	}
	if got.Back[0] != whole {
		t.Errorf("toHash(parseHash(%q)) = %q", whole, got.Back[0])
	}
}

// roadmapHarness applies the page's roadmapView to each filter set on
// stdin and reports each group's roadmap item and its cards' numbers.
const roadmapHarness = `
const vm = require("vm");
const fs = require("fs");
const script = fs.readFileSync(process.argv[2], "utf8");
const input = JSON.parse(fs.readFileSync(0, "utf8"));
const sandbox = {};
vm.runInNewContext(script, sandbox);
const p = sandbox.brigadeBoardPage;
process.stdout.write(JSON.stringify(input.filters.map(function (f) {
  const v = p.roadmapView(input.data, f);
  return { groups: v.groups.map(function (g) { return { roadmap: g.roadmap ? g.roadmap.number : 0, numbers: g.items.map(function (it) { return it.number; }) }; }), left: v.left };
})));
`

// pageGroup and pageRoadmapView are what the harness reports of one view.
type pageGroup struct {
	Roadmap int   `json:"roadmap"`
	Numbers []int `json:"numbers"`
}

type pageRoadmapView struct {
	Groups []pageGroup `json:"groups"`
	Left   int         `json:"left"`
}

// TestWorkItemPageRoadmapView holds the page's other view (work item
// 404): the data names the open roadmap items in the roadmap's order with
// their counts, a card carries the roadmap item it is under, and the
// script groups the cards the filters show by it, the ones under none
// last.
func TestWorkItemPageRoadmapView(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	folder := f.withBoard(t)
	f.workItem(t, WorkItemOptions{}, "", "set-lists", "Todo", "Parked", "Done")
	f.workItem(t, WorkItemOptions{}, "", "hide-list", "parked")
	for _, title := range []string{"one", "two", "three", "four", "five"} {
		f.workItem(t, WorkItemOptions{}, title, "add")
	}
	f.roadmap(t, RoadmapOptions{}, "Sign-in", "add") // 6
	f.roadmap(t, RoadmapOptions{}, "Billing", "add") // 7
	f.roadmap(t, RoadmapOptions{}, "Retired", "add") // 8
	f.roadmap(t, RoadmapOptions{}, "", "order", "7") // Billing, Sign-in, Retired
	f.roadmap(t, RoadmapOptions{}, "", "put", "1", "6")
	f.roadmap(t, RoadmapOptions{}, "", "put", "2", "6")
	f.roadmap(t, RoadmapOptions{}, "", "put", "3", "7")
	f.roadmap(t, RoadmapOptions{}, "", "put", "5", "8")
	f.workItem(t, WorkItemOptions{}, "", "move", "2", "done")
	f.workItem(t, WorkItemOptions{}, "", "move", "3", "parked")
	f.workItem(t, WorkItemOptions{Mine: true}, "", "assign", "1")
	f.workItem(t, WorkItemOptions{}, "", "close", "8", "done")
	// Inside a group they are by list, and in each list's own order.
	f.workItem(t, WorkItemOptions{}, "", "place", "5", "before", "4")

	data := boardPageFrom(readBoard(t, folder), "ops", fixtureNow)
	want := []boardPageRoadmap{
		{Number: 7, Title: "Billing", Total: 1, Counts: "0 done, 1 later, 0 on the lists", How: "to settle"}, {Number: 6, Title: "Sign-in", Total: 2, Counts: "1 done, 1 on the lists", How: "next"},
		{Number: 8, Title: "Retired", Total: 1, Counts: "0 done, 1 on the lists", Closed: true, How: "done"},
	}
	if !reflect.DeepEqual(data.Roadmap, want) {
		t.Fatalf("the roadmap of the page = %+v\nwant %+v", data.Roadmap, want)
	}
	byNumber := map[int]boardPageItem{}
	for _, it := range data.Items {
		byNumber[it.Number] = it
	}
	if byNumber[1].Roadmap != 6 || byNumber[3].Roadmap != 7 || byNumber[4].Roadmap != 0 || byNumber[5].Roadmap != 8 {
		t.Errorf("the cards' roadmap items: 1 under %d, 3 under %d, 4 under %d, 5 (under a closed one) under %d",
			byNumber[1].Roadmap, byNumber[3].Roadmap, byNumber[4].Roadmap, byNumber[5].Roadmap)
	}
	if byNumber[6].Kind != "roadmap" || byNumber[1].Kind != "" || byNumber[2].Closed || byNumber[8].How != "done" {
		t.Errorf("kinds and how they stand: %+v %+v %+v", byNumber[6], byNumber[1], byNumber[8])
	}

	node := pageNode(t)
	group := func(roadmap int, numbers ...int) pageGroup {
		return pageGroup{Roadmap: roadmap, Numbers: append([]int{}, numbers...)}
	}
	cases := []struct {
		name string
		f    pageFilters
		want pageRoadmapView
	}{
		{"no filter", pageFilters{}, pageRoadmapView{[]pageGroup{group(7), group(6, 1, 2), group(0, 5, 4)}, 1}},
		{"the hidden lists", pageFilters{Hidden: true}, pageRoadmapView{[]pageGroup{group(7, 3), group(6, 1, 2), group(0, 5, 4)}, 0}},
		{"a list named", pageFilters{List: "done"}, pageRoadmapView{[]pageGroup{group(7), group(6, 2), group(0)}, 0}},
		{"an assignee", pageFilters{Assignee: "=" + foldKey("alice@example.com")}, pageRoadmapView{[]pageGroup{group(7), group(6, 1), group(0)}, 0}},
		// A closed roadmap item is a group with the closed work items, and
		// what is under it is under none without them.
		{"the closed ones", pageFilters{Closed: true}, pageRoadmapView{[]pageGroup{group(7), group(6, 1, 2), group(8, 5), group(0, 4)}, 1}},
	}
	filters := make([]pageFilters, 0, len(cases))
	for _, c := range cases {
		filters = append(filters, c.f)
	}
	input, err := json.Marshal(map[string]any{"data": data, "filters": filters})
	if err != nil {
		t.Fatal(err)
	}
	var got []pageRoadmapView
	if raw := runPageScript(t, node, roadmapHarness, input); json.Unmarshal(raw, &got) != nil || len(got) != len(cases) {
		t.Fatalf("the harness's output: %s", raw)
	}
	for i, c := range cases {
		if !reflect.DeepEqual(got[i], c.want) {
			t.Errorf("%s: %+v\nwant %+v", c.name, got[i], c.want)
		}
	}
}

// TestWorkItemPageHasTheDialog holds the markup of the dialog (work item
// 548): the page has one dialog element with a close control, the script
// opens it as a modal dialog, which is what makes Escape close it, and a
// card unfolds nothing in its column. A long text scrolls inside the
// dialog. The page's policy is what it was: its own style and script by
// their hashes, and nothing else.
func TestWorkItemPageHasTheDialog(t *testing.T) {
	t.Parallel()
	raw, err := renderBoardPage(boardPageData{Lists: []boardPageList{}, Items: []boardPageItem{}, Assignees: []boardPageChoice{}, Tags: []boardPageChoice{}, Roadmap: []boardPageRoadmap{}}, "")
	if err != nil {
		t.Fatal(err)
	}
	page := string(raw)
	if strings.Count(page, "<dialog ") != 1 || !strings.Contains(page, `<dialog id="detail" class="detail-dialog" aria-labelledby="d-title">`) ||
		!strings.Contains(page, `<button type="button" id="d-close">Close</button>`) {
		t.Fatal("the page has not the one dialog with its close control")
	}
	if !strings.Contains(pageScript, "dialog.showModal()") {
		t.Fatal("the script does not open the dialog as a modal dialog")
	}
	for _, old := range []string{`el("details"`, `el("summary"`, "<details", "<summary"} {
		if strings.Contains(pageScript, old) || strings.Contains(page, old) {
			t.Fatalf("the page still unfolds a card in its column: it has %s", old)
		}
	}
	if strings.Contains(pageStyle, ".card summary") {
		t.Fatal("the style still has the rules of a card that unfolds")
	}
	if !strings.Contains(pageStyle, ".detail-dialog { width: min(760px, calc(100vw - 32px)); max-height: 85vh;") {
		t.Fatal("the dialog has no width of its own or no height limit to scroll in")
	}
	want := "default-src 'none'; style-src " + cspHash(pageStyle) + "; script-src " + cspHash(pageScript) + "; base-uri 'none'; form-action 'none'"
	if pagePolicy != want || strings.Count(page, "Content-Security-Policy") != 1 || strings.Contains(pagePolicy, "unsafe") {
		t.Fatalf("the page's policy = %q\nwant %q, one time", pagePolicy, want)
	}
	for _, loads := range []string{"<link", "<img", "<iframe", " src=", "@import", "url(", "fetch(", "XMLHttpRequest"} {
		if strings.Contains(page, loads) {
			t.Fatalf("the page has %q: it must load nothing", loads)
		}
	}
}

// dialogHarness runs the whole of the page's script under Node, with a
// small document in place of a browser's: the elements the page's markup
// names by id, and elements that keep their children, their attributes
// and their listeners. It then does what a member does: a click on a
// card, the keys, the close control, a click outside the dialog, and the
// other view. A modal dialog's Escape is the browser's own and is not
// played here.
const dialogHarness = `
const vm = require("vm");
const fs = require("fs");
const script = fs.readFileSync(process.argv[2], "utf8");
const input = JSON.parse(fs.readFileSync(0, "utf8"));
const made = {};
function Element(tag) {
  this.tag = tag; this.children = []; this.own = ""; this.className = ""; this.attrs = {}; this.listeners = {};
  this.value = ""; this.checked = false; this.open = false; this.shown = 0;
}
Object.defineProperty(Element.prototype, "textContent", {
  get: function () { return this.own + this.children.map(function (c) { return c.textContent; }).join(""); },
  set: function (v) { this.own = String(v); this.children = []; },
});
Element.prototype.appendChild = function (c) { this.children.push(c); return c; };
Element.prototype.setAttribute = function (k, v) { this.attrs[k] = String(v); };
Element.prototype.addEventListener = function (type, fn) { (this.listeners[type] = this.listeners[type] || []).push(fn); };
Element.prototype.fire = function (type, event) { (this.listeners[type] || []).forEach(function (fn) { fn(event); }); };
Element.prototype.focus = function () { doc.activeElement = this; };
Element.prototype.showModal = function () { this.open = true; this.shown += 1; };
Element.prototype.close = function () { if (this.open) { this.open = false; this.fire("close", {}); } };
// The dialog's box on the page: a pointer at 10,10 is on the backdrop, at
// 300,300 in the text, and at 855,300 on the dialog's own scroll bar.
Element.prototype.getBoundingClientRect = function () { return { left: 100, right: 860, top: 50, bottom: 650 }; };
const outside = { clientX: 10, clientY: 10 }, inside = { clientX: 300, clientY: 300 }, onBar = { clientX: 855, clientY: 300 };
function at(target, where) { return { target: target, clientX: where.clientX, clientY: where.clientY }; }
const ids = {};
input.markup.replace(/ id="([^"]+)"/g, function (_, id) { ids[id] = new Element("#" + id); return ""; });
ids["board-data"].own = JSON.stringify(input.data);
const doc = {
  title: "", activeElement: null,
  getElementById: function (id) { if (!ids[id]) { throw new Error("the markup has no element with the id " + id); } return ids[id]; },
  createElement: function (tag) { made[tag] = true; return new Element(tag); },
  createTextNode: function (text) { const e = new Element("#text"); e.own = text; return e; },
};
const sandbox = { document: doc, window: new Element("#window"), location: { hash: "", pathname: "/board.html" }, history: { replaceState: function () {} } };
vm.runInNewContext(script, sandbox);

function find(e, tag, out) { if (e.tag === tag) { out.push(e); } e.children.forEach(function (c) { find(c, tag, out); }); return out; }
function cards() { return find(ids.board, "article", []); }
function cardOf(title) { return cards().filter(function (c) { return c.children[0].children[1].textContent === title; })[0]; }
const dialog = ids.detail, close = ids["d-close"];
const out = { columns: find(ids.board, "section", []).length };
const full = cardOf("With text"), plain = cardOf("Plain");
out.full = { cls: full.className, role: full.attrs.role || "", popup: full.attrs["aria-haspopup"] || "", tab: full.tabIndex === 0 };
out.plain = { cls: plain.className, role: plain.attrs.role || "", listeners: Object.keys(plain.listeners).length, tab: plain.tabIndex === undefined };
const before = full.textContent;
full.fire("click", {});
out.click = { open: dialog.open, shown: dialog.shown, title: ids["d-title"].textContent, meta: ids["d-meta"].textContent, body: ids["d-body"].textContent,
  focusOnClose: doc.activeElement === close, cardSame: full.textContent === before, boardHasText: ids.board.textContent.indexOf("A long description") >= 0 };
close.fire("click", {});
out.closeControl = { open: dialog.open, focusOnCard: doc.activeElement === full };
function key(k) {
  let prevented = false;
  doc.activeElement = null;
  full.fire("keydown", { key: k, preventDefault: function () { prevented = true; } });
  const r = { open: dialog.open, prevented: prevented };
  dialog.close();
  return r;
}
out.enter = key("Enter"); out.space = key(" "); out.other = key("a");
let withAlt = false;
full.fire("keydown", { key: "Enter", altKey: true, preventDefault: function () { withAlt = true; } });
out.modified = { open: dialog.open, prevented: withAlt };
dialog.close();
full.fire("click", {});
dialog.fire("mousedown", at(ids["d-body"], inside)); dialog.fire("click", at(dialog, outside));
out.selectionEndsOutside = dialog.open;
dialog.fire("mousedown", at(dialog, outside)); dialog.fire("click", at(ids["d-body"], inside));
out.clickInside = dialog.open;
dialog.fire("mousedown", at(dialog, onBar)); dialog.fire("click", at(dialog, onBar));
out.scrollBar = dialog.open;
dialog.fire("mousedown", at(dialog, outside)); dialog.fire("click", at(dialog, onBar));
out.pressOutsideEndOnBar = dialog.open;
doc.activeElement = close;
dialog.fire("mousedown", at(dialog, outside)); dialog.fire("click", at(dialog, outside));
out.clickOutside = { open: dialog.open, focusOnCard: doc.activeElement === full };
out.stopsEscape = (dialog.listeners.cancel || []).length + (dialog.listeners.keydown || []).length;
cardOf("Closed one") ? out.closedShown = true : out.closedShown = false;
ids["f-by"].value = "roadmap"; ids["f-closed"].checked = true;
ids.filters.fire("change", {});
out.roadmapColumns = find(ids.board, "section", []).length;
const other = cardOf("Closed one");
other.fire("click", {});
out.second = { open: dialog.open, title: ids["d-title"].textContent, meta: ids["d-meta"].textContent, body: ids["d-body"].textContent };
out.made = Object.keys(made).sort();
process.stdout.write(JSON.stringify(out));
`

// TestWorkItemPageScriptDialog plays the page under Node (work item 548):
// a click on a card that has a description or a comment opens the work
// item in the dialog, with its number and title, its assignee, list and
// tags, its description, its comments and when it was updated, and the
// card and its column stay as they were. Enter and Space open it too.
// The close control and a click outside the dialog close it, and the
// card has the focus again; a selection of text that ends outside does
// not close it, and a click on the dialog's own scroll bar does not. The
// script does not stop Escape, and it leaves a key with Alt to the browser. A card with nothing
// more to read opens nothing. The filters and the view by roadmap item
// work as before, and a card of that view opens the same dialog. Node is
// needed in CI on Linux; elsewhere the test is skipped without it.
func TestWorkItemPageScriptDialog(t *testing.T) {
	t.Parallel()
	node := pageNode(t)
	at := time.Date(2026, 11, 29, 12, 0, 0, 0, time.UTC)
	long := "A long description.\n" + strings.Repeat("One more line of it.\n", 200)
	board := &workitem.Board{
		Lists: []workitem.List{{Key: "todo", Name: "Todo"}, {Key: "done", Name: "Done"}},
		Items: []*workitem.Item{
			{ID: "a", Number: 1, Title: "With text", List: "todo", Assignee: "alice@example.com", Tags: []string{"web"}, Description: long, CreatedAt: at, UpdatedAt: at,
				Comments: []workitem.Comment{{At: at, By: "bob@example.com", Session: "billing", Text: "Looked at it."}}},
			{ID: "b", Number: 2, Title: "Plain", List: "todo", CreatedAt: at, UpdatedAt: at},
			{ID: "c", Number: 3, Title: "Closed one", List: "done", State: workitem.StateEnded, Description: "It is over.", CreatedAt: at, UpdatedAt: at},
		},
	}
	data := boardPageFrom(board, "ops", at)
	input, err := json.Marshal(map[string]any{"data": data, "markup": pageBody})
	if err != nil {
		t.Fatal(err)
	}
	type card struct {
		Cls       string `json:"cls"`
		Role      string `json:"role"`
		Popup     string `json:"popup"`
		Tab       bool   `json:"tab"`
		Listeners int    `json:"listeners"`
	}
	type shown struct {
		Open         bool   `json:"open"`
		Shown        int    `json:"shown"`
		Title        string `json:"title"`
		Meta         string `json:"meta"`
		Body         string `json:"body"`
		FocusOnClose bool   `json:"focusOnClose"`
		FocusOnCard  bool   `json:"focusOnCard"`
		CardSame     bool   `json:"cardSame"`
		BoardHasText bool   `json:"boardHasText"`
		Prevented    bool   `json:"prevented"`
	}
	var got struct {
		Columns              int      `json:"columns"`
		Full                 card     `json:"full"`
		Plain                card     `json:"plain"`
		Click                shown    `json:"click"`
		CloseControl         shown    `json:"closeControl"`
		Enter                shown    `json:"enter"`
		Space                shown    `json:"space"`
		Other                shown    `json:"other"`
		Modified             shown    `json:"modified"`
		SelectionEndsOutside bool     `json:"selectionEndsOutside"`
		ClickInside          bool     `json:"clickInside"`
		ScrollBar            bool     `json:"scrollBar"`
		PressOutsideEndOnBar bool     `json:"pressOutsideEndOnBar"`
		ClickOutside         shown    `json:"clickOutside"`
		StopsEscape          int      `json:"stopsEscape"`
		ClosedShown          bool     `json:"closedShown"`
		RoadmapColumns       int      `json:"roadmapColumns"`
		Second               shown    `json:"second"`
		Made                 []string `json:"made"`
	}
	raw := runPageScript(t, node, dialogHarness, input)
	if err := json.Unmarshal(raw, &got); err != nil {
		t.Fatalf("the harness's output: %v: %s", err, raw)
	}
	if got.Columns != 2 || got.ClosedShown {
		t.Errorf("the view by list: %d columns, the closed work item shown %v; want 2 and false", got.Columns, got.ClosedShown)
	}
	if want := (card{Cls: "card openable", Role: "button", Popup: "dialog", Tab: true}); got.Full != want {
		t.Errorf("a card with text = %+v, want %+v", got.Full, want)
	}
	if want := (card{Cls: "card", Tab: true}); got.Plain != want {
		t.Errorf("a card with no text = %+v, want %+v: it opens nothing", got.Plain, want)
	}
	stamp := at.Format(pageStamp)
	wantBody := long + "Comments" + stamp + " by bob@example.com (session billing)" + "Looked at it." + "updated " + stamp
	c := got.Click
	if !c.Open || c.Shown != 1 || c.Title != "#1 With text" || c.Meta != "alice@example.comTodoweb" || c.Body != wantBody {
		t.Errorf("a click on a card: open %v, shown %d, title %q, meta %q, body of %d characters; want the whole work item in the dialog", c.Open, c.Shown, c.Title, c.Meta, len(c.Body))
	}
	if !c.FocusOnClose || !c.CardSame || c.BoardHasText {
		t.Errorf("a click on a card: focus on the close control %v, the card as it was %v, the description in the board %v; want true, true, false", c.FocusOnClose, c.CardSame, c.BoardHasText)
	}
	if got.CloseControl.Open || !got.CloseControl.FocusOnCard {
		t.Errorf("the close control: %+v, want the dialog closed and the focus on the card", got.CloseControl)
	}
	if !got.Enter.Open || !got.Enter.Prevented || !got.Space.Open || !got.Space.Prevented || got.Other.Open || got.Other.Prevented {
		t.Errorf("the keys: Enter %+v, Space %+v, another %+v; want Enter and Space to open the dialog and no other key", got.Enter, got.Space, got.Other)
	}
	if !got.SelectionEndsOutside || !got.ClickInside {
		t.Errorf("a selection that ends outside left the dialog open: %v; a click inside: %v; want true and true", got.SelectionEndsOutside, got.ClickInside)
	}
	if got.Modified.Open || got.Modified.Prevented {
		t.Errorf("Enter with Alt: %+v, want the key left to the browser", got.Modified)
	}
	if !got.ScrollBar || !got.PressOutsideEndOnBar {
		t.Errorf("a click on the dialog's own scroll bar left it open: %v; a press outside that ends on the bar: %v; want true and true", got.ScrollBar, got.PressOutsideEndOnBar)
	}
	if got.ClickOutside.Open || !got.ClickOutside.FocusOnCard {
		t.Errorf("a click outside the dialog: %+v, want the dialog closed and the focus on the card", got.ClickOutside)
	}
	if got.StopsEscape != 0 {
		t.Errorf("the script listens for the dialog's cancel or keys: Escape must stay the browser's own")
	}
	if got.RoadmapColumns != 1 || !got.Second.Open || got.Second.Title != "#3 Closed one" || got.Second.Meta != "nobodyDonedone" || got.Second.Body != "It is over.updated "+stamp {
		t.Errorf("the view by roadmap item, with the closed work items: %d columns, %+v", got.RoadmapColumns, got.Second)
	}
	if slices.Contains(got.Made, "details") || slices.Contains(got.Made, "summary") {
		t.Errorf("the script made %v: a card unfolds nothing in its column", got.Made)
	}
}
