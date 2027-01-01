package commands

import (
	"encoding/json"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
	"testing"

	"github.com/appshapes/brigade/internal/harness/state"
	"github.com/appshapes/brigade/internal/harness/workitem"
	"github.com/appshapes/brigade/internal/protocol"
)

// decision runs one `brigade decision` call and returns what it printed.
func (f *fixture) decision(t *testing.T, opts DecisionOptions, stdin string, args ...string) string {
	t.Helper()
	f.out.Reset()
	if err := Decision(f.inv(f.sessionEnv(), stdin, args...), opts); err != nil {
		t.Fatalf("decision %v: %v", args, err)
	}
	return f.out.String()
}

// notDecided runs a call that is refused, and holds that it wrote nothing.
func (f *fixture) notDecided(t *testing.T, folder string, opts DecisionOptions, stdin, reason string, args ...string) string {
	t.Helper()
	before := len(readBoard(t, folder).ByNumber(1)[0].History)
	err := Decision(f.inv(f.sessionEnv(), stdin, args...), opts)
	if err == nil || !isReason(err, reason) {
		t.Fatalf("decision %v %+v = %v, want %s", args, opts, err, reason)
	}
	if after := len(readBoard(t, folder).ByNumber(1)[0].History); after != before {
		t.Errorf("decision %v was refused and wrote %d changes", args, after-before)
	}
	return err.Error()
}

// written is the version that a call printed.
func written(t *testing.T, out string) string {
	t.Helper()
	m := regexp.MustCompile(`(?m)^.*(?:as|by) ([0-9a-f]{8})`).FindStringSubmatch(out)
	if m == nil {
		t.Fatalf("no version in %q", out)
	}
	return m[1]
}

func holds(t *testing.T, got string, lines ...string) {
	t.Helper()
	for _, l := range lines {
		if !strings.Contains("\n"+got, "\n"+l+"\n") {
			t.Errorf("no line %q in:\n%s", l, got)
		}
	}
}

// asks puts a question on work item 1 as another member's session does.
func asks(t *testing.T, folder string, q workitem.DecisionFields) string {
	t.Helper()
	b := readBoard(t, folder)
	v, err := (workitem.Store{Folder: folder}).Decide(b, workitem.ItemsDir+"/"+b.ByNumber(1)[0].ID, q, workitem.Author{Member: "sam@example.com", Session: "worker"})
	if err != nil {
		t.Fatal(err)
	}
	return v
}

func colour() workitem.DecisionFields {
	return workitem.DecisionFields{Question: "Which colour?", Of: "dana@example.com", Options: []workitem.DecisionOption{{Text: "Red"}, {Text: "Blue"}}}
}

func boardOfTwo(t *testing.T) (*fixture, string) {
	t.Helper()
	f := newFixture(t)
	folder := f.withBoard(t)
	f.workItem(t, WorkItemOptions{}, "The app's code\n", "add")
	f.workItem(t, WorkItemOptions{}, "The colours\n", "add")
	return f, folder
}

// TestADecisionIsWrittenDownInItsForm: every line of the form, what the item
// waits on by it, and that a list of its own is the last word on that.
func TestADecisionIsWrittenDownInItsForm(t *testing.T) {
	f, _ := boardOfTwo(t)
	out := f.decision(t, DecisionOptions{GivenBy: "me", Given: "2026-09-01"}, `question: Where does the app's code come from?
chosen: Files inside the server | nothing else has to run beside it
Turned down: A server for the pages | a second thing
  to keep running
recommended: a server for the pages
answer: Keep it to one program.
\next: is a word here, and this \| is a bar
link: docs/a.md
next: 2
next: sam@example.com | puts the build into the release
`, "record", "1")
	v := written(t, out)
	holds(t, out,
		"written down on 1 as "+v+", decided by alice@example.com on 2026-09-01, written by session payments-api of alice@example.com",
		"    question: Where does the app's code come from?",
		"    chosen: Files inside the server", "      why: nothing else has to run beside it",
		"    turned down, recommended: A server for the pages",
		"      why:", "        a second thing", "          to keep running",
		"    answer:", "        Keep it to one program.", "        next: is a word here, and this | is a bar",
		"    link: docs/a.md", "    next: 2; sam@example.com for: puts the build into the release",
		"1 waits on 2; sam@example.com for: puts the build into the release")
	if strings.Contains(out, "nobody has said what") {
		t.Errorf("asked what is next though it was said:\n%s", out)
	}
	holds(t, f.workItem(t, WorkItemOptions{}, "", "show", "1"), "waits: waits on 2; sam@example.com for: puts the build into the release",
		"  2026-09-02 12:00 UTC by alice@example.com (session payments-api): decision "+v+", decided by alice@example.com on 2026-09-01")
	holds(t, f.workItem(t, WorkItemOptions{}, "", "waits", "1", "2"), `waits: 1 "The app's code" waits on 2`, "no longer waited on: sam@example.com")
	holds(t, f.workItem(t, WorkItemOptions{}, "", "waits", "1", "none"), `waits: 1 "The app's code" waits on nothing`)
	holds(t, f.workItem(t, WorkItemOptions{}, "", "waits", "1", "none"), `unchanged: 1 "The app's code" waits on nothing`)
}

// TestAQuestionIsAnsweredWithWhatWasSaid: the item waits on whom it asks; an
// answer is one person's word, over nothing that its writer has not named; and
// taking it back opens the question again.
func TestAQuestionIsAnsweredWithWhatWasSaid(t *testing.T) {
	f, folder := boardOfTwo(t)
	q := asks(t, folder, colour())
	holds(t, f.workItem(t, WorkItemOptions{}, "", "show", "1"), "waits: waits on dana@example.com to answer "+q)
	holds(t, f.decision(t, DecisionOptions{Open: true}, "", "list"), "decisions on the board, the latest first:", "  1 "+q+"  "+readBoard(t, folder).Decision(refOn(t, folder, q)).Said().At.UTC().Format("2006-01-02")+"  open, asked of dana@example.com: Which colour?")

	f.notDecided(t, folder, DecisionOptions{}, "chosen: Red\n", ReasonWhoseNeeded, "answer", "1", q)
	f.notDecided(t, folder, DecisionOptions{GivenBy: "me", BySession: true}, "chosen: Red\n", ReasonWhoseNeeded, "answer", "1", q)
	if why := f.notDecided(t, folder, DecisionOptions{BySession: true}, "chosen: Red\n", ReasonAskedOfAPerson, "answer", "1", q); !strings.Contains(why, "dana@example.com") {
		t.Errorf("the refusal does not say whom it was asked of: %s", why)
	}
	f.notDecided(t, folder, DecisionOptions{BySession: true, Replaces: []string{"1 " + q}}, "question: Which?\nchosen: Red\n", ReasonAskedOfAPerson, "record", "1")
	f.notDecided(t, folder, DecisionOptions{GivenBy: "me"}, "question: which  colour?\nchosen: Red\n", ReasonAskedAlready, "record", "1")

	out := f.decision(t, DecisionOptions{GivenBy: "dana@example.com"}, "chosen: red\n", "answer", "1", q)
	first := written(t, strings.Replace(out, "answered on 1: "+q+", as", "as", 1))
	holds(t, out, "    chosen: Red", "    turned down: Blue", "1 waits on nothing now")
	if !strings.Contains(out, "nobody has said what 1 waits on now") {
		t.Errorf("did not ask what is next:\n%s", out)
	}
	if why := f.notDecided(t, folder, DecisionOptions{GivenBy: "me"}, "chosen: Blue\n", ReasonAnsweredAlready, "answer", "1", q); !strings.Contains(why, "--over "+first) || !strings.Contains(why, `"Red"`) {
		t.Errorf("the refusal does not say what is there: %s", why)
	}
	f.notDecided(t, folder, DecisionOptions{}, "why\n", ReasonAnsweredAlready, "withdraw", "1", q)
	out = f.decision(t, DecisionOptions{GivenBy: "dana@example.com", Over: first}, "answer: Neither: green.\nnext: nothing\n", "answer", "1", q)
	second := written(t, strings.Replace(out, "answered on 1: "+q+", as", "as", 1))
	if strings.Contains(out, "turned down") || strings.Contains(out, "nobody has said what") {
		t.Errorf("an answer in words of their own:\n%s", out)
	}
	out = f.decision(t, DecisionOptions{}, "", "take-back", "1", second)
	holds(t, out, q+" is answered by "+first+` again: "Which colour?"`)
	holds(t, f.decision(t, DecisionOptions{}, "", "take-back", "1", second), "unchanged: "+second+" on 1 is taken back already")
	holds(t, f.decision(t, DecisionOptions{}, "", "take-back", "1", first), "1 waits on dana@example.com to answer "+q, q+` is open again: "Which colour?"`)
	f.notDecided(t, folder, DecisionOptions{}, "", ReasonQuestionWithdrawn, "take-back", "1", q)
	f.notDecided(t, folder, DecisionOptions{GivenBy: "me"}, "chosen: Blue\n", ReasonNotAQuestion, "answer", "1", first)

	out = f.decision(t, DecisionOptions{}, "The house's own is used.\n", "withdraw", "1", q)
	holds(t, out, "    why: The house's own is used.", "1 waits on nothing now")
	out = f.decision(t, DecisionOptions{}, "", "show", "1", first)
	if n := strings.Count(out, " UTC by "); n < 6 {
		t.Errorf("show does not print all that was said to the question:\n%s", out)
	}
	holds(t, f.decision(t, DecisionOptions{Open: true}, "", "list"), "no question is open on the board")
}

func refOn(t *testing.T, folder, version string) workitem.DecisionRef {
	t.Helper()
	return workitem.DecisionRef{In: workitem.ItemsDir + "/" + readBoard(t, folder).ByNumber(1)[0].ID, Version: version}
}

// TestAChangeOfMindReplaces: a decision takes the place of others by name, from
// wherever it stands, and one that does not stand any more is not named.
func TestAChangeOfMindReplaces(t *testing.T) {
	f, folder := boardOfTwo(t)
	if err := Project(f.inv(f.sessionEnv(), "", "add", "Lantern"), ProjectOptions{}); err != nil {
		t.Fatal(err)
	}
	first := written(t, f.decision(t, DecisionOptions{BySession: true}, "question: Which licence?\nanswer: MIT\n", "record", "1"))
	out := f.decision(t, DecisionOptions{GivenBy: "me", Replaces: []string{"1 " + first}}, "question: Which licence now?\nanswer: Apache-2.0\nnext: 2\n", "record", "Lantern")
	second := written(t, out)
	holds(t, out, "    in place of: 1 "+first, "what is next is kept with it, and makes nothing wait: only a work item waits")
	holds(t, f.decision(t, DecisionOptions{}, "", "list", "1"), "  1 "+first+"  2026-09-02  MIT [decided by session payments-api of alice@example.com; no person said it] to: Which licence? (replaced by Lantern "+second+")")
	f.notDecided(t, folder, DecisionOptions{GivenBy: "me", Replaces: []string{"1 " + first}}, "question: Which licence now?\nanswer: BSD\n", ReasonDecisionGone, "record", "1")
	f.notDecided(t, folder, DecisionOptions{GivenBy: "me", Replaces: []string{"Lantern"}}, "question: Which licence now?\nanswer: BSD\n", ReasonVersion, "record", "1")
	holds(t, f.decision(t, DecisionOptions{}, "", "take-back", "Lantern", second), "1 "+first+` is a decision that stands again: "Which licence?"`)
}

// TestTheFormGuessesNothing: what is no line of it is refused with its line and
// its word, and nothing is written.
func TestTheFormGuessesNothing(t *testing.T) {
	f, folder := boardOfTwo(t)
	for _, tt := range []struct{ name, text, reason, says string }{
		{"no word", "We take red.\n", ReasonDecisionForm, "line 1: it begins with none of the words"},
		{"another word", "decision: red\n", ReasonDecisionForm, "line 1"},
		{"no question", "chosen: Red\n", "empty", "begin a line with `question:`"},
		{"no answer", "question: Which?\nturned down: Red\n", ReasonAnswerNeeded, "`chosen:`"},
		{"two answers", "question: Which?\nanswer: a\n\nanswer: b\n", ReasonDecisionForm, "line 4: there is a second `answer:`"},
		{"an empty line", "question: Which?\nchosen:\n", "empty", "line 2: nothing stands after `chosen:`"},
		{"both", "question: Which?\nchosen: Red\nturned down: red\n", ReasonDecisionForm, "line 3: one option is both"},
		{"next with no words", "question: Which?\nchosen: Red\nnext: sam@example.com\n", ReasonWordsNeeded, "line 3"},
		{"nothing and more", "question: Which?\nchosen: Red\nnext: nothing\nnext: 2\n", ReasonNoneAlone, "line 4"},
		{"itself", "question: Which?\nchosen: Red\nnext: 1\n", ReasonWaitsOnItself, "line 3"},
		{"an item not there", "question: Which?\nchosen: Red\nnext: 9\n", ReasonNoSuchWorkItem, ""},
		{"a credential", "question: Which?\nanswer: the key is " + "ghp_" + strings.Repeat("a1", 18) + "\n", "secret_shaped", "line 2"},
		{"too many", "question: Which?\nchosen: a\nturned down: b\nturned down: c\nturned down: d\nturned down: e\nturned down: f\nturned down: g\nturned down: h\nturned down: i\n", ReasonTooManyOptions, ""},
	} {
		t.Run(tt.name, func(t *testing.T) {
			if why := f.notDecided(t, folder, DecisionOptions{GivenBy: "me"}, tt.text, tt.reason, "record", "1"); !strings.Contains(why, tt.says) {
				t.Errorf("says %q, want %q in it", why, tt.says)
			}
		})
	}
	q := asks(t, folder, colour())
	f.notDecided(t, folder, DecisionOptions{GivenBy: "me"}, "question: Which?\nchosen: Red\n", ReasonDecisionForm, "answer", "1", q)
	for _, opts := range []DecisionOptions{{GivenBy: "me", Open: true}, {GivenBy: "me", To: "x"}, {GivenBy: "me", NotNeeded: true}} {
		if err := Decision(f.inv(f.sessionEnv(), "question: a\nanswer: b\n", "record", "1"), opts); err == nil || !isCode(err, protocol.CodeUsage) {
			t.Errorf("record took the flags of %+v: %v", opts, err)
		}
	}
}

// TestAnAskIsOnTheBoardToo: --card writes the question on the work item, the
// close its answer, and an ask that the board cannot take goes out as before.
func TestAnAskIsOnTheBoardToo(t *testing.T) {
	f, folder := boardOfTwo(t)
	shared := f.withStateFolder(t)
	m := f.byPID()
	m.SyncAdapter, m.SyncRoot, m.LabelOption = "syncthing", filepath.Join(f.dirs.Root, "checkout"), "alice@example.com"
	m.StateFolder, m.BoardFolder = shared, folder
	f.writeMap(t, m)
	f.rec.on("session list", okAnswer(rosterWith(false, false)))
	ask := func(card int) (string, *state.Decision) {
		t.Helper()
		out := f.decision(t, DecisionOptions{To: "dana@example.com", Options: "Red | Blue", Default: "Red", Card: card}, "Which colour?\n")
		id := regexp.MustCompile(`recorded: decision (\S+)`).FindStringSubmatch(out)[1]
		d, err := state.ReadDecision(shared, id)
		if err != nil {
			t.Fatal(err)
		}
		return out, d
	}
	question := func(id string) *workitem.Decision {
		t.Helper()
		all := workitem.Decisions(readBoard(t, folder).ByNumber(1)[0].Comments)
		if i := slices.IndexFunc(all, func(d *workitem.Decision) bool { return d.Ask == id }); i >= 0 {
			return all[i]
		}
		return nil
	}
	out, d := ask(1)
	q := question(d.ID)
	if q == nil || q.Of != "dana@example.com" || len(q.Options) != 2 || !strings.HasSuffix(q.Question, "Taken when nobody answers: Red") {
		t.Fatalf("the question on the board is %+v", q)
	}
	holds(t, out, "on the board: 1 "+q.Version+", which is on every teammate's machine; 1 waits on dana@example.com to answer "+q.Version)
	f.notDecided(t, folder, DecisionOptions{Close: d.ID}, "red\n", ReasonWhoseNeeded)
	f.notDecided(t, folder, DecisionOptions{Close: d.ID, BySession: true}, "red\n", ReasonAskedOfAPerson)
	out = f.decision(t, DecisionOptions{Close: d.ID, GivenBy: "dana@example.com"}, "red\n")
	holds(t, out, "    chosen: Red", "    turned down: Blue", "closed: decision "+d.ID+" (Red)")
	if strings.Contains(out, "not shared") {
		t.Errorf("a shared board is said not to be: %s", out)
	}
	if q = question(d.ID); q.Reads != workitem.ReadsAnswered {
		t.Errorf("the question reads %q", q.Reads)
	}

	// The board has the answer: the close writes none, and says so.
	_, d = ask(1)
	q = question(d.ID)
	out = f.decision(t, DecisionOptions{GivenBy: "dana@example.com"}, "chosen: Blue\n", "answer", "1", q.Version)
	holds(t, out, "the ask "+d.ID+" is open still: brigade decision --close "+d.ID+" closes it, with what was decided on stdin")
	if own, err := state.ReadDecision(shared, d.ID); err != nil || !own.Open() || !own.Told(question(d.ID).Settled[0].Version) {
		t.Errorf("what this session wrote is not known to it: %+v, %v", own, err)
	}
	out = f.decision(t, DecisionOptions{Close: d.ID, GivenBy: "dana@example.com"}, "Red, she said.\n")
	if !strings.Contains(out, "on the board already: 1, answer ") || !strings.Contains(out, "not written, as the board has that answer: Red, she said.") || !strings.Contains(out, "(Blue)") {
		t.Errorf("a close of what is answered:\n%s", out)
	}

	// Somebody else's answer is news and closes nothing by itself.
	_, d = ask(1)
	q = question(d.ID)
	theirs := written(t, strings.Replace(f.decision(t, DecisionOptions{GivenBy: "sam@example.com"}, "chosen: Blue\n", "answer", "1", q.Version), q.Version+", as", "as", 1))
	f.notDecided(t, folder, DecisionOptions{Close: d.ID, GivenBy: "dana@example.com"}, "red\n", ReasonAnsweredByAnother)
	f.decision(t, DecisionOptions{Close: d.ID, GivenBy: "dana@example.com", Over: theirs}, "red\n")
	if q = question(d.ID); q.Reads != workitem.ReadsAnswered || len(q.Settled) != 1 || q.Settled[0].Version == theirs {
		t.Errorf("their own answer did not take its place: %+v", q)
	}

	// Two that are alike: hers is enough, whichever came last.
	for _, last := range []string{"dana@example.com", "sam@example.com"} {
		_, d = ask(1)
		q = question(d.ID)
		board, in := readBoard(t, folder), refOn(t, folder, q.Version).In
		for _, by := range []string{map[bool]string{true: "sam@example.com", false: "dana@example.com"}[last == "dana@example.com"], last} {
			if _, err := (workitem.Store{Folder: folder}).Decide(board, in, workitem.DecisionFields{Answers: []string{q.Version}, GivenBy: by, Options: []workitem.DecisionOption{{Text: "Blue", Chosen: true}}}, workitem.Author{Member: by, Session: "ledger"}); err != nil {
				t.Fatal(err)
			}
		}
		out = f.decision(t, DecisionOptions{Close: d.ID, GivenBy: "dana@example.com"}, "Blue\n")
		holds(t, out, "closed: decision "+d.ID+" (Blue)")
		if !strings.Contains(out, "decided by dana@example.com") {
			t.Errorf("closed with another's:\n%s", out)
		}
		// No session's own word takes the place of hers.
		for _, ref := range question(d.ID).Settled {
			f.notDecided(t, folder, DecisionOptions{BySession: true, Replaces: []string{"1 " + ref.Version}}, "question: Which colour?\nchosen: Red\nnext: nothing\n", ReasonAskedOfAPerson, "record", "1")
		}
	}

	// The question is on the work item, whatever number that has now.
	_, d = ask(1)
	board := readBoard(t, folder)
	seven, one := 7, 1
	first, second := board.ByNumber(1)[0], board.ByNumber(2)[0]
	for it, n := range map[*workitem.Item]*int{first: &seven, second: &one} {
		if err := (workitem.Store{Folder: folder}).Change(it, &workitem.Fields{Number: n}, "", workitem.Author{Member: "sam@example.com", Session: "worker"}); err != nil {
			t.Fatal(err)
		}
	}
	out = f.decision(t, DecisionOptions{Close: d.ID, GivenBy: "dana@example.com"}, "red\n")
	if !strings.Contains(out, "answered on 7 as ") {
		t.Errorf("a close after the number changed:\n%s", out)
	}
	two := 2
	for it, n := range map[*workitem.Item]*int{first: &one, second: &two} {
		if err := (workitem.Store{Folder: folder}).Change(it, &workitem.Fields{Number: n}, "", workitem.Author{Member: "sam@example.com", Session: "worker"}); err != nil {
			t.Fatal(err)
		}
	}

	// Nobody answered.
	_, d = ask(1)
	out = f.decision(t, DecisionOptions{Close: d.ID, DefaultTaken: true}, "")
	if q = question(d.ID); q.Reads != workitem.ReadsEnded || !strings.Contains(out, "nobody answered") {
		t.Errorf("reads %q, and:\n%s", q.Reads, out)
	}

	// What the board has not goes out all the same.
	out, d = ask(99)
	if !strings.Contains(out, "not on the board: ") || !strings.Contains(out, "sent: ") && !strings.Contains(out, "not sent: ") {
		t.Errorf("an ask of a work item that is not there:\n%s", out)
	}
	holds(t, f.decision(t, DecisionOptions{Close: d.ID}, "red\n"), "closed: decision "+d.ID+" (red)")

	// A close that wrote on the board and not its own copy comes again, of an
	// ask whose question the board never had: it writes nothing more there.
	d.Card = 1
	store := state.Store{StateDir: f.stateDir, Folder: shared}
	var written [2]int
	for i := range written {
		if err := store.SaveDecision(d); err != nil {
			t.Fatal(err)
		}
		f.decision(t, DecisionOptions{Close: d.ID, GivenBy: "dana@example.com"}, "red\n")
		written[i] = len(readBoard(t, folder).ByNumber(1)[0].History)
	}
	if written[0] != written[1] {
		t.Errorf("the same close wrote twice: %v", written)
	}

	// A long answer is whole on the board and cut in the ask's own line.
	_, d = ask(1)
	f.decision(t, DecisionOptions{Close: d.ID, GivenBy: "dana@example.com"}, "Because "+strings.Repeat("it is so and ", 100)+"\n")
	closed, err := state.ReadDecision(shared, d.ID)
	if err != nil || !strings.Contains(closed.Outcome, "(the whole is on 1, ") || len([]rune(closed.Outcome)) > state.MaxOutcomeChars {
		t.Errorf("the outcome is %q, %v", closed.Outcome, err)
	}
	// On a machine with no Syncthing it says of both that nobody else sees
	// them (work item 741).
	m.SyncMissing = "syncthing"
	f.writeMap(t, m)
	out, d = ask(1)
	if want := "on the board: 1 " + question(d.ID).Version + "; " + BoardUnsharedWords; !strings.Contains(out, want) || strings.Contains(out, "every teammate's machine") {
		t.Errorf("the ask does not say %q: %s", want, out)
	}
	if out = f.decision(t, DecisionOptions{Close: d.ID, GivenBy: "dana@example.com"}, "red\n"); !strings.Contains(out, BoardUnsharedWords) {
		t.Errorf("the answer does not say that nobody else sees it: %s", out)
	}
}

// TestDecisionsJSON: a program gets where each stands and what it reads as.
func TestDecisionsJSON(t *testing.T) {
	f, folder := boardOfTwo(t)
	q := asks(t, folder, colour())
	inv := f.inv(f.sessionEnv(), "chosen: Red\n", "answer", "1", q)
	inv.JSON = true
	f.out.Reset()
	if err := Decision(inv, DecisionOptions{GivenBy: "dana@example.com"}); err != nil {
		t.Fatal(err)
	}
	var envelope struct {
		Result struct {
			Version   string `json:"version"`
			NextAsked bool   `json:"next_asked"`
			Changed   bool   `json:"changed"`
			Decisions []struct {
				In       string         `json:"in"`
				Version  string         `json:"version"`
				Place    string         `json:"place"`
				Decision map[string]any `json:"decision"`
				Written  map[string]any `json:"written"`
			} `json:"decisions"`
		} `json:"result"`
	}
	if err := json.Unmarshal(f.out.Bytes(), &envelope); err != nil {
		t.Fatalf("%v in %s", err, f.out.String())
	}
	got := envelope.Result
	if len(got.Decisions) != 1 || !got.Changed || !got.NextAsked {
		t.Fatalf("got %+v from %s", got, f.out.String())
	}
	if one := got.Decisions[0]; one.Place != "1" || one.Version != got.Version || one.Decision["given_by"] != "dana@example.com" || one.Decision["reads"] != "stands" || one.Written["session"] != selfSessionName {
		t.Errorf("the decision is %+v", one)
	}
}

// TestWhatFollowsFromADecisionNamesIt: a mark, a new demand, a project's text
// and the end of the work say by which decision, on their pages and in what
// changed; and one that does not stand cannot be named.
func TestWhatFollowsFromADecisionNamesIt(t *testing.T) {
	f, folder := boardOfTwo(t)
	f.say(t, Project, ProjectOptions{}, "", "add", "Lantern")
	f.say(t, Requirement, ProjectOptions{}, "A note is on every machine", "add", "Lantern")
	f.workItem(t, WorkItemOptions{}, "", "project", "1", "Lantern")
	f.workItem(t, WorkItemOptions{}, "", "serves", "1", "Lantern", "R1")
	v := written(t, f.decision(t, DecisionOptions{GivenBy: "dana@example.com"}, "question: Where do notes live?\nchosen: On every machine\nnext: nothing\n", "record", "1"))
	by := "1 " + v + ", decided by dana@example.com, written by session payments-api of alice@example.com: On every machine"
	opts := ProjectOptions{Decided: "1 " + v}

	f.say(t, Project, opts, "Lantern keeps notes.", "edit", "Lantern")
	f.say(t, Requirement, opts, "", "mark", "Lantern", "R1", "holds")
	page := f.say(t, Project, ProjectOptions{}, "", "show", "Lantern")
	holds(t, page, "by decision "+by, "      decision "+by, "      in the work for it: 1 decision on 1 (brigade decision list <number> prints them)")
	since := f.say(t, Project, ProjectOptions{Since: ptrTo("2026-01-01")}, "", "show", "Lantern")
	hasAll(t, since, `R1 "A note is on every machine" was marked holds, by decision `+by, `on 1 "The app's code": decision `+v+", decided by dana@example.com: On every machine")
	demand := opts
	demand.Demand = true
	f.say(t, Requirement, demand, "A note is on every machine within a minute", "edit", "Lantern", "R1")
	hasAll(t, f.say(t, Requirement, ProjectOptions{}, "", "show", "Lantern", "R2"), "decision "+by)
	// Edited in place it follows from the same decision, whether or not that is
	// said to be wording; what asks for something else names its own or none.
	for words, o := range map[string]ProjectOptions{"Within a minute a note is on every machine": {Wording: true}, "Within one minute a note is on every machine": {}} {
		f.say(t, Requirement, o, words, "edit", "Lantern", "R2")
		hasAll(t, f.say(t, Requirement, ProjectOptions{}, "", "show", "Lantern", "R2"), words, "decision "+by)
	}
	f.say(t, Requirement, ProjectOptions{Demand: true}, "A note is on every machine at once", "edit", "Lantern", "R2")
	if got := f.say(t, Requirement, ProjectOptions{}, "", "show", "Lantern", "R3"); strings.Contains(got, "decision "+by) {
		t.Errorf("a new demand names the decision of the one before:\n%s", got)
	}

	second := written(t, f.decision(t, DecisionOptions{GivenBy: "me", Replaces: []string{"1 " + v}}, "question: And now?\nanswer: On the server.\n", "record", "Lantern", "R2"))
	hasAll(t, f.say(t, Requirement, ProjectOptions{}, "", "show", "Lantern", "R1"), "decision "+by+" (replaced by Lantern R2 "+second+")")
	if got := f.refused(t, Requirement(f.inv(f.sessionEnv(), "", "mark", "Lantern", "R2", "holds"), opts)); !strings.Contains(got, ReasonDecisionGone) {
		t.Errorf("a decision that was replaced: %s", got)
	}
	q := asks(t, folder, colour())
	err := WorkItem(f.inv(f.sessionEnv(), "", "close", "1", "dropped"), WorkItemOptions{Decided: "1 " + q})
	if got := f.refused(t, err); !strings.Contains(got, ReasonNoSuchDecision) {
		t.Errorf("a question is no decision: %s", got)
	}
	out := f.workItem(t, WorkItemOptions{Decided: "Lantern R2 " + second}, "", "close", "1", "dropped")
	hasAll(t, out, "left open, and waited for no longer: "+q+` "Which colour?", asked of dana@example.com`)
	out = f.workItem(t, WorkItemOptions{}, "", "show", "1")
	hasAll(t, out, "by decision Lantern R2 "+second+", decided by alice@example.com", ": dropped, by decision Lantern R2 "+second)
	if got := f.refused(t, Requirement(f.inv(f.sessionEnv(), "x", "edit", "Lantern", "R2"), ProjectOptions{Decided: "1 " + v})); !strings.Contains(got, "--demand") {
		t.Errorf("--decided with no --demand: %s", got)
	}
}
