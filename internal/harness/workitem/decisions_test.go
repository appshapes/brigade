package workitem

import (
	"encoding/json/jsontext"
	"encoding/json/v2"
	"fmt"
	"maps"
	"math/rand/v2"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"
)

// The board these tests decide on: two work items, a requirement and the
// project it is of, each by the last digit of its id.
const (
	onOne   = "items/0000000000000001"
	onTwo   = "items/0000000000000002"
	onR1    = "requirements/0000000000000003"
	onThing = "projects/0000000000000004"
)

// decided is a board with those four and with these changes, each by its
// version and written a minute after the one before it.
type decided struct {
	folder string
	seq    int
}

func newDecided(t *testing.T) *decided {
	t.Helper()
	d := &decided{folder: t.TempDir()}
	project := onThing[len("projects/"):]
	d.write(t, onThing, "a0000004", `"project":{"name":"Lantern"}`)
	d.write(t, onR1, "a0000003", `"requirement":{"project":"`+project+`","label":"R1","title":"It keeps notes"}`)
	d.write(t, onOne, "a0000001", `"set":{"number":1,"title":"One","list":"todo","project":"`+project+`"}`)
	d.write(t, onTwo, "a0000002", `"set":{"number":2,"title":"Two","list":"todo"}`)
	return d
}

func (d *decided) write(t *testing.T, in, version, members string) {
	t.Helper()
	d.seq++
	at := time.Date(2026, 12, 1, 0, d.seq, 0, 0, time.UTC)
	_, id, _ := strings.Cut(in, "/")
	text := fmt.Sprintf(`{"v":1,"item":%q,"seq":%d,"at":%q,"by":"writer@example.com","session":"s",%s}`, id, d.seq, at.Format(time.RFC3339), members)
	if !jsontext.Value(text).IsValid() {
		t.Fatalf("not JSON: %s", text)
	}
	dir := filepath.Join(d.folder, filepath.FromSlash(in))
	if err := os.MkdirAll(dir, 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(dir, fmt.Sprintf("%09d-%013d-%s.json", d.seq, at.UnixMilli(), version)), []byte(text), 0o600); err != nil {
		t.Fatal(err)
	}
}

// readsOf is what each decision of the board reads as, by its version, with
// what settles or replaces it.
func readsOf(b *Board) map[string]string {
	out := map[string]string{}
	for _, in := range []string{onOne, onTwo, onR1, onThing} {
		for _, d := range Decisions(b.commentsAt(in)) {
			said := []string{d.Reads}
			for _, ref := range append(slices.Clone(d.Settled), d.ReplacedBy...) {
				said = append(said, ref.Version)
			}
			out[d.Version] = strings.Join(said, " ")
		}
	}
	return out
}

func waitsOf(it *Item, b *Board) string {
	var out []string
	for _, w := range b.Waits(it) {
		switch {
		case w.Apart:
			out = append(out, w.Member+" which of "+w.Question)
		case w.Question != "":
			out = append(out, w.Member+" to answer "+w.Question)
		case w.Item != "":
			out = append(out, "item "+w.Item[len(w.Item)-1:])
		default:
			out = append(out, w.Member+" for "+w.For)
		}
	}
	return strings.Join(out, "; ")
}

func TestWhatADecisionReadsAs(t *testing.T) {
	t.Parallel()
	const (
		question = `"decision":{"question":"Which?","options":[{"text":"Red","recommended":true},{"text":"Blue"}],"of":"dana@example.com","ask":"d-1"}`
		open     = `"decision":{"question":"What then?","of":"dana@example.com"}`
		red      = `"options":[{"text":"Red","chosen":true}],"given_by":"dana@example.com"`
		blue     = `"options":[{"text":"Blue","chosen":true}],"given_by":"dana@example.com"`
		sam      = `"next":[{"member":"sam@example.com","for":"the build"}]`
	)
	type file struct{ in, version, members string }
	q := file{onOne, "00000001", question}
	for _, c := range []struct {
		name  string
		files []file
		reads map[string]string
		waits string
	}{
		{"a question waits on whom it asks", []file{q}, map[string]string{"00000001": "open"}, "dana@example.com to answer 00000001"},
		{"its answer ends the wait and leaves its next", []file{q, {onOne, "00000002", `"decision":{"answers":["00000001"],` + red + `,` + sam + `}`}},
			map[string]string{"00000001": "answered 00000002", "00000002": "stands"}, "sam@example.com for the build"},
		{"an answer taken back opens it again", []file{q, {onOne, "00000002", `"decision":{"answers":["00000001"],` + red + `,` + sam + `}`}, {onOne, "00000003", `"decision":{"taken_back":"00000002"}`}},
			map[string]string{"00000001": "open", "00000002": "taken_back", "00000003": "stands"}, "dana@example.com to answer 00000001"},
		{"two apart that chose the same are one", []file{q, {onOne, "00000002", `"decision":{"answers":["00000001"],` + red + `}`}, {onOne, "00000003", `"decision":{"answers":["00000001"],` + red + `}`}},
			map[string]string{"00000001": "answered 00000002 00000003", "00000002": "stands", "00000003": "stands"}, ""},
		{"two apart that differ ask the person again, and neither's next counts", []file{q, {onOne, "00000002", `"decision":{"answers":["00000001"],` + red + `,` + sam + `}`}, {onOne, "00000003", `"decision":{"answers":["00000001"],` + blue + `}`}},
			map[string]string{"00000001": "apart 00000002 00000003", "00000002": "apart", "00000003": "apart"}, "dana@example.com which of 00000001"},
		{"one that names both settles them", []file{q, {onOne, "00000002", `"decision":{"answers":["00000001"],` + red + `}`}, {onOne, "00000003", `"decision":{"answers":["00000001"],` + blue + `}`}, {onOne, "00000004", `"decision":{"answers":["00000001","00000002","00000003"],` + blue + `}`}},
			map[string]string{"00000001": "answered 00000004", "00000002": "settled", "00000003": "settled", "00000004": "stands"}, ""},
		{"with no options one person is one and two are not", []file{{onOne, "00000001", open}, {onOne, "00000002", `"decision":{"answers":["00000001"],"answer":"Stop.","given_by":"dana@example.com"}`}, {onOne, "00000003", `"decision":{"answers":["00000001"],"answer":"Halt.","given_by":"Dana@example.com"}`}},
			map[string]string{"00000001": "answered 00000002 00000003", "00000002": "stands", "00000003": "stands"}, ""},
		{"a session's answer is not a person's", []file{{onOne, "00000001", open}, {onOne, "00000002", `"decision":{"answers":["00000001"],"answer":"Stop.","given_by":"writer@example.com"}`}, {onOne, "00000003", `"decision":{"answers":["00000001"],"answer":"Stop.","by_session":true}`}},
			map[string]string{"00000001": "apart 00000002 00000003", "00000002": "apart", "00000003": "apart"}, "dana@example.com which of 00000001"},
		{"withdrawn", []file{q, {onOne, "00000002", `"decision":{"withdrawn":"00000001","why":"Another way."}`}}, map[string]string{"00000001": "withdrawn 00000002", "00000002": "stands"}, ""},
		{"ended by its default", []file{q, {onOne, "00000002", `"decision":{"ended":"00000001","how":"default","answer":"Red"}`}}, map[string]string{"00000001": "ended 00000002", "00000002": "stands"}, ""},
		{"withdrawn beside an answer that nobody had", []file{q, {onOne, "00000002", `"decision":{"answers":["00000001"],` + red + `}`}, {onOne, "00000003", `"decision":{"withdrawn":"00000001"}`}},
			map[string]string{"00000001": "apart 00000002 00000003", "00000002": "apart", "00000003": "apart"}, "dana@example.com which of 00000001"},
		{"replaced from another place", []file{{onOne, "00000001", `"decision":{"question":"Which?","answer":"Red","by_session":true,` + sam + `}`}, {onTwo, "00000002", `"decision":{"question":"Which now?","answer":"Blue","given_by":"dana@example.com","replaces":[{"in":"` + onOne + `","version":"00000001"}]}`}},
			map[string]string{"00000001": "replaced 00000002", "00000002": "stands"}, ""},
		{"a replacement of an open question answers it", []file{q, {onR1, "00000002", `"decision":{"question":"Which now?","answer":"Blue","given_by":"dana@example.com","replaces":[{"in":"` + onOne + `","version":"00000001"}]}`}},
			map[string]string{"00000001": "answered 00000002", "00000002": "stands"}, ""},
		{"a replaced answer leaves its question answered", []file{q, {onOne, "00000002", `"decision":{"answers":["00000001"],` + red + `}`}, {onThing, "00000003", `"decision":{"question":"Which now?","answer":"Blue","by_session":true,"replaces":[{"in":"` + onOne + `","version":"00000002"}]}`}},
			map[string]string{"00000001": "answered 00000003", "00000002": "replaced 00000003", "00000003": "stands"}, ""},
		{"a circle is not followed", []file{{onOne, "00000001", `"decision":{"question":"A?","answer":"a","by_session":true,"replaces":[{"in":"` + onTwo + `","version":"00000002"}]}`}, {onTwo, "00000002", `"decision":{"question":"B?","answer":"b","by_session":true,"replaces":[{"in":"` + onOne + `","version":"00000001"}]}`}},
			map[string]string{"00000001": "stands", "00000002": "stands"}, ""},
		{"what is not here is named and does nothing", []file{{onOne, "00000002", `"decision":{"answers":["000000ff"],` + red + `}`}, {onOne, "00000003", `"decision":{"taken_back":"000000fe"}`}},
			map[string]string{"00000002": "stands", "00000003": ""}, ""},
		{"a later list settles the next that it names", []file{q, {onOne, "00000002", `"decision":{"answers":["00000001"],` + red + `,` + sam + `}`}, {onOne, "00000003", `"set":{"waits_on":[],"over":{"next":["00000002"]}}`}, {onOne, "00000004", `"set":{"waits_on":[{"item":"0000000000000002"}]}`}},
			map[string]string{"00000001": "answered 00000002", "00000002": "stands"}, "item 2"},
		{"a list whose writer did not have it settles nothing", []file{q, {onOne, "00000002", `"decision":{"answers":["00000001"],` + red + `,` + sam + `}`}, {onOne, "00000003", `"set":{"waits_on":[{"item":"0000000000000002"}]}`}},
			map[string]string{"00000001": "answered 00000002", "00000002": "stands"}, "item 2; sam@example.com for the build"},
		{"what is put off asks nobody", []file{q, {onOne, "00000002", `"set":{"state":"later"}`}}, map[string]string{"00000001": "open"}, ""},
		{"what ended asks nobody", []file{q, {onOne, "00000002", `"set":{"state":"done"}`}}, map[string]string{"00000001": "open"}, ""},
	} {
		t.Run(c.name, func(t *testing.T) {
			t.Parallel()
			d := newDecided(t)
			for _, f := range c.files {
				d.write(t, f.in, f.version, f.members)
			}
			b := read(t, d.folder)
			if got := readsOf(b); !maps.Equal(got, c.reads) {
				t.Errorf("reads as %v, not %v", got, c.reads)
			}
			if got := waitsOf(b.ByNumber(1)[0], b); got != c.waits {
				t.Errorf("waits on %q, not %q", got, c.waits)
			}
		})
	}
}

// Whose word a decision is: a file that says neither, or both, is a session's.
func TestNobodysWordIsMadeOfADoubt(t *testing.T) {
	t.Parallel()
	for members, person := range map[string]string{
		`"given_by":"dana@example.com"`:                   "dana@example.com",
		`"by_session":true`:                               "",
		`"by_session":true,"given_by":"dana@example.com"`: "",
		`"given":"2026-12-24"`:                            "",
	} {
		d := newDecided(t)
		d.write(t, onOne, "00000001", `"decision":{"question":"Which?","answer":"Red",`+members+`}`)
		got := Decisions(read(t, d.folder).ByNumber(1)[0].Comments)[0]
		if got.GivenBy != person || got.BySession != (person == "") {
			t.Errorf("%s reads as given by %q, by a session: %v", members, got.GivenBy, got.BySession)
		}
	}
}

// What is taken back is as if nobody had written it: the board reads as one
// that never had its file, or the taking back's.
func TestADecisionTakenBackIsAsIfNeverWritten(t *testing.T) {
	t.Parallel()
	const boards = 400
	taken := 0
	for seed := range uint64(boards) {
		rnd := rand.New(rand.NewPCG(seed, 610)) //nolint:gosec // a board made up again from its seed
		type file struct {
			in, version, members string
		}
		var files []file
		kinds := map[string]string{}
		places := []string{onOne, onTwo}
		// Each writer has some of what was written before.
		had := func(in string) (questions, answers []string) {
			for _, f := range files {
				if f.in != in || rnd.IntN(3) == 0 {
					continue
				}
				if kinds[f.version] == "question" {
					questions = append(questions, f.version)
				} else {
					answers = append(answers, f.version)
				}
			}
			return questions, answers
		}
		back := map[string]bool{}
		for n := range 14 {
			in, version := places[rnd.IntN(2)], fmt.Sprintf("%08x", n+1)
			questions, answers := had(in)
			choice := []string{"Red", "Blue"}[rnd.IntN(2)]
			chosen := `"options":[{"text":"` + choice + `","chosen":true}],"given_by":"dana@example.com","next":[{"member":"sam@example.com","for":"` + version + `"}]`
			kind, members := "question", `"question":"Which?","of":"dana@example.com"`
			switch what := rnd.IntN(10); {
			case what < 5 && len(questions) > 0:
				kind = "answer"
				members = `"answers":["` + strings.Join(append([]string{questions[rnd.IntN(len(questions))]}, answers...), `","`) + `"],` + chosen
			case what == 5:
				kind = "decision"
				ref := ""
				if all := slices.Concat(questions, answers); len(all) > 0 {
					ref = `,"replaces":[{"in":"` + in + `","version":"` + all[rnd.IntN(len(all))] + `"}]`
				}
				in = places[rnd.IntN(2)]
				members = `"question":"Which?",` + chosen + ref
			case what == 6 && len(questions) > 0:
				kind, members = "withdrawn", `"withdrawn":"`+questions[0]+`"`
			case what >= 7 && len(answers) > 0:
				of := answers[rnd.IntN(len(answers))]
				if kinds[of] != "taken_back" {
					kind, members = "taken_back", `"taken_back":"`+of+`"`
					back[of] = true
				}
			}
			kinds[version] = kind
			files = append(files, file{in, version, `"decision":{` + members + `}`})
		}
		taken += len(back)
		whole, without := newDecided(t), newDecided(t)
		for _, f := range files {
			whole.write(t, f.in, f.version, f.members)
			if back[f.version] || kinds[f.version] == "taken_back" {
				without.seq++
				continue
			}
			without.write(t, f.in, f.version, f.members)
		}
		b, o := read(t, whole.folder), read(t, without.folder)
		got, want := readsOf(b), readsOf(o)
		for v := range got {
			if back[v] {
				if got[v] != ReadsTakenBack {
					t.Fatalf("seed %d: %s was taken back and reads as %q", seed, v, got[v])
				}
				delete(got, v)
			} else if kinds[v] == "taken_back" {
				delete(got, v)
			}
		}
		if !maps.Equal(got, want) {
			t.Fatalf("seed %d: reads as\n%v\nand without what was taken back as\n%v", seed, got, want)
		}
		for _, n := range []int{1, 2} {
			if g, w := waitsOf(b.ByNumber(n)[0], b), waitsOf(o.ByNumber(n)[0], o); g != w {
				t.Fatalf("seed %d: %d waits on %q, and without what was taken back on %q", seed, n, g, w)
			}
		}
	}
	if taken < boards {
		t.Fatalf("only %d were taken back on %d boards", taken, boards)
	}
}

// What a store writes is read as it was given, and fits at every cap.
func TestDecideWritesWhatIsRead(t *testing.T) {
	t.Parallel()
	d := newDecided(t)
	b := read(t, d.folder)
	full := func(n int) string { return strings.Repeat("\u2028", n-1) + "x" }
	s := Store{Folder: d.folder}
	question := DecisionFields{Question: full(MaxDecisionChars), Of: "dana@example.com"}
	for range MaxDecisionOptions {
		question.Options = append(question.Options, DecisionOption{Text: full(MaxOptionChars), Why: full(MaxOptionChars)})
	}
	v, err := s.Decide(b, onOne, question, alice)
	if err != nil {
		t.Fatal(err)
	}
	b = read(t, d.folder)
	got := b.Decision(DecisionRef{In: onOne, Version: v})
	if got == nil || got.Kind != DecisionQuestion || len(got.Options) != MaxDecisionOptions || b.Skipped != 0 {
		t.Fatalf("the question reads as %+v, with %d files left out", got, b.Skipped)
	}
	if _, err := s.Decide(b, "items/x", question, alice); err == nil {
		t.Error("a decision was written on nothing")
	}
	if _, err := s.Decide(b, onOne, DecisionFields{Of: "dana@example.com"}, alice); err == nil {
		t.Error("a decision that says nothing was written")
	}
	if _, err := json.Marshal(b.ByNumber(1)[0]); err != nil {
		t.Error(err)
	}
}

// What names the decision that it follows from says so.
func TestAChangeNamesItsDecision(t *testing.T) {
	t.Parallel()
	d := newDecided(t)
	d.write(t, onOne, "00000001", `"decision":{"question":"Which?","answer":"Red","given_by":"dana@example.com"}`)
	ref := `"decided":{"in":"` + onOne + `","version":"00000001"}`
	d.write(t, onR1, "00000002", `"mark":{"is":"holds","confirmed":true},`+ref)
	d.write(t, onR1, "00000003", `"requirement":{"title":"It keeps red notes"},`+ref)
	d.write(t, onThing, "00000004", `"project":{"text":"Red."},`+ref)
	d.write(t, onOne, "00000005", `"set":{"state":"later"},`+ref)
	d.write(t, onOne, "00000006", `"set":{"title":"One more"},"decided":{"in":"lists/x","version":"00000001"}`)
	b := read(t, d.folder)
	want := DecisionRef{In: onOne, Version: "00000001"}
	r, it, p := b.requirements[0], b.ByNumber(1)[0], b.projects[0]
	for what, got := range map[string]*DecisionRef{"mark": r.Marks[0].Decided, "demand": r.Title.Decided, "text": p.Text.Decided, "state": it.Decided, "history": r.History[1].Decided} {
		if got == nil || *got != want {
			t.Errorf("the %s names %v", what, got)
		}
	}
	if last := it.History[len(it.History)-1]; last.Decided != nil {
		t.Errorf("a change names %v, which is no decision's", last.Decided)
	}
	happened := map[string]int{}
	for _, h := range b.Changed(p.ID, time.Time{}) {
		if h.Decided != nil || h.What == HappenedDecided {
			happened[h.What]++
		}
	}
	if want := map[string]int{HappenedMarked: 1, HappenedProject: 1, HappenedDemanded: 1, HappenedDecided: 1}; !maps.Equal(happened, want) {
		t.Errorf("what changed names it %v, not %v", happened, want)
	}
}
