package workitem

import (
	"encoding/json"
	"errors"
	"fmt"
	"io/fs"
	"maps"
	"math/rand/v2"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"
)

// apart is one board on several machines, each with a folder of its own. What
// one writes reaches another when it is sent.
type apart struct {
	t                    *testing.T
	folders              []string
	at                   time.Time
	requirement, project string
}

// boardApart is a board with one requirement, which every machine has.
func boardApart(t *testing.T, machines int) *apart {
	t.Helper()
	a := &apart{t: t, at: time.Date(2026, 12, 25, 0, 0, 0, 0, time.UTC)}
	for range machines {
		a.folders = append(a.folders, t.TempDir())
	}
	id := must[string](t)
	a.project = id(a.store(0).AddProject(a.read(0), ProjectFields{Name: str("Brigade")}, dana))
	a.requirement = id(a.store(0).AddRequirement(a.read(0), RequirementFields{Project: &a.project, Title: str("One")}, dana))
	a.sendAll()
	return a
}

func (a *apart) store(on int) Store {
	return Store{Folder: a.folders[on], Now: func() time.Time { a.at = a.at.Add(time.Second); return a.at }}
}

func (a *apart) read(on int) *Board {
	a.t.Helper()
	b, err := Read(a.folders[on])
	if err != nil {
		a.t.Fatal(err)
	}
	return b
}

func (a *apart) send(from, to int) {
	a.t.Helper()
	files := os.DirFS(a.folders[from])
	err := fs.WalkDir(files, ".", func(path string, d fs.DirEntry, err error) error {
		into := filepath.Join(a.folders[to], filepath.FromSlash(path))
		if err != nil {
			return err
		}
		if d.IsDir() {
			return os.MkdirAll(into, 0o700)
		}
		data, err := fs.ReadFile(files, path)
		if err != nil {
			return err
		}
		return os.WriteFile(into, data, 0o600)
	})
	if err != nil {
		a.t.Fatal(err)
	}
}

func (a *apart) sendAll() {
	a.t.Helper()
	for range 2 {
		for i := range a.folders {
			a.send(i, (i+1)%len(a.folders))
		}
	}
	a.send(0, len(a.folders)-1)
}

// add adds an item on the first machine.
func (a *apart) add(set Fields) string {
	a.t.Helper()
	set.List = str("todo")
	set.Title = str("Work")
	return must[string](a.t)(a.store(0).Add(a.read(0), set, dana))
}

func (a *apart) change(on int, item string, set Fields) {
	a.t.Helper()
	if err := a.store(on).Change(a.read(on).ByID(item), &set, "", dana); err != nil {
		a.t.Fatal(err)
	}
}

func (a *apart) mark(on int, is string) {
	a.t.Helper()
	b := a.read(on)
	if _, err := a.store(on).Mark(b, b.Requirement(a.requirement), MarkFields{Is: is, Since: &Since{Before: true}}, "", dana); err != nil {
		a.t.Fatal(err)
	}
}

// asked is the causes that a machine asks about.
func (a *apart) asked(on int) []string {
	a.t.Helper()
	b := a.read(on)
	out := []string{}
	if d := b.Reading(b.Requirement(a.requirement)).Doubt; d != nil {
		for _, c := range d.After {
			out = append(out, c.Cause)
		}
	}
	return out
}

func (a *apart) asks(on int, want ...string) {
	a.t.Helper()
	if got := a.asked(on); !slices.Equal(got, want) {
		a.t.Errorf("machine %d asks %v, want %v", on, got, want)
	}
}

func state(s string) Fields { return Fields{State: &s} }

// An answer settles only what its writer had seen, and one from somebody who
// has everything settles all of it, on every machine.
func TestAnAnswerSettlesOnlyWhatItsWriterHadSeen(t *testing.T) {
	t.Parallel()
	for name, act := range map[string]struct {
		do   func(a *apart, item string)
		want string
	}{
		"two answers": {func(a *apart, item string) {
			a.change(0, item, state(StateDone))
			a.mark(0, MarkSame)
			a.change(0, item, state(StateOpen))
			a.asks(0, "opened_again")
			a.mark(1, MarkHolds)
		}, "opened_again"},
		"a change beside an answer": {func(a *apart, item string) {
			a.change(0, item, state(StateDone))
			a.sendAll()
			a.mark(1, MarkSame)
			a.sendAll()
			a.change(0, item, state(StateOpen))
			a.asks(0, "opened_again")
			a.change(1, item, state(StateLater))
			a.change(1, item, Fields{Tags: &[]string{"kept"}})
			a.mark(1, MarkSame)
			a.change(0, item, Fields{Tags: &[]string{"more"}})
			a.change(0, item, Fields{Tags: &[]string{"most"}})
			a.change(0, item, state(StateOpen))
		}, "opened_again"},
		"a comment beside an answer": {func(a *apart, item string) {
			a.change(0, item, state(StateDone))
			a.sendAll()
			if err := a.store(0).Change(a.read(0).ByID(item), nil, "A word.", dana); err != nil {
				a.t.Fatal(err)
			}
			a.mark(1, MarkSame)
		}, ""},
		"alone": {func(a *apart, item string) {
			for _, s := range []string{StateDone, StateLater} {
				a.change(0, item, state(s))
				a.mark(0, MarkSame)
			}
			a.change(0, item, state(StateOpen))
		}, ""},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			a := boardApart(t, 2)
			item := a.add(Fields{Serves: &Links{Add: []string{a.requirement}}})
			a.mark(0, MarkHolds)
			a.sendAll()
			act.do(a, item)
			a.sendAll()
			want := []string{}
			if act.want != "" {
				want = append(want, act.want)
			}
			a.asks(0, want...)
			a.asks(1, want...)
			a.mark(1, MarkSame)
			a.sendAll()
			a.asks(0)
			a.asks(1)
		})
	}
}

// Whatever was done and answered on three machines, one answer from somebody
// who has all of it ends every question on each, and to give it again would
// say nothing.
func TestOneAnswerThatKnewAllEndsEveryDoubt(t *testing.T) {
	t.Parallel()
	asked := 0
	for seed := range uint64(8) {
		r := rand.New(rand.NewPCG(seed, 579)) //nolint:gosec // the same acts again for the same seed
		a := boardApart(t, 3)
		above := a.add(Fields{Kind: str(KindRoadmap), Serves: &Links{Add: []string{a.requirement}}})
		items := []string{above, a.add(Fields{Roadmap: &above}), a.add(Fields{Serves: &Links{Add: []string{a.requirement}}}), a.add(Fields{Breaks: &Links{Add: []string{a.requirement}}})}
		a.mark(0, MarkHolds)
		a.sendAll()
		for range 40 {
			on, item := r.IntN(3), items[r.IntN(len(items))]
			switch n := r.IntN(10); {
			case n < 5:
				a.change(on, item, state([]string{StateDone, StateLater, StateOpen, StateOpen, StateDropped}[r.IntN(5)]))
			case n < 6 && item != items[1]:
				links := &Links{Add: []string{a.requirement}}
				if r.IntN(2) == 0 {
					links = &Links{Drop: []string{a.requirement}}
				}
				if item == items[3] {
					a.change(on, item, Fields{Breaks: links})
				} else {
					a.change(on, item, Fields{Serves: links})
				}
			case n < 8:
				a.mark(on, []string{MarkSame, MarkSame, MarkHolds, MarkInPart}[r.IntN(4)])
			default:
				a.send(on, r.IntN(3))
			}
		}
		a.sendAll()
		asked += len(a.asked(0))
		by := r.IntN(3)
		a.mark(by, MarkSame)
		if b := a.read(by); !b.Seen(b.Requirement(a.requirement)) {
			t.Errorf("seed %d: the same answer again would say something", seed)
		}
		a.sendAll()
		for on := range 3 {
			a.asks(on)
		}
	}
	if asked < 5 {
		t.Errorf("only %d questions were open before the answers: the acts prove nothing", asked)
	}
}

// An answer names at most maxAnswers answers, the last first. What it leaves
// out goes on counting, and the next answer names that.
func TestAnAnswerNamesSoManyOthers(t *testing.T) {
	t.Parallel()
	a := boardApart(t, 1)
	a.mark(0, MarkHolds)
	b := a.read(0)
	// Each of these is written by somebody who had none of the others.
	for i := range maxAnswers + 20 {
		c := &Change{Mark: &MarkFields{Is: MarkSame, Of: b.Requirement(a.requirement).Mark().Version, Considered: &Considered{}}}
		if err := a.store(0).next(RequirementsDir, &b.Requirement(a.requirement).Record, c, dana); err != nil {
			t.Fatal(fmt.Errorf("answer %d: %w", i, err))
		}
	}
	for _, want := range []int{maxAnswers, 22, 1} {
		b := a.read(0)
		if got := b.Considers(b.Requirement(a.requirement)); len(got.Answers) != want {
			t.Errorf("the answer names %d, want %d", len(got.Answers), want)
		}
		a.mark(0, MarkSame)
	}
}

// takeBack takes back the last answer of that kind that the machine has.
func (a *apart) takeBack(on int, is string) {
	a.t.Helper()
	r := a.read(on).Requirement(a.requirement)
	for _, m := range slices.Backward(r.Marks) {
		if m.Is == is && !m.Gone() {
			if err := a.store(on).TakeBack(r, m.Version, dana); err != nil {
				a.t.Fatal(err)
			}
			return
		}
	}
	a.t.Fatalf("machine %d has no %s", on, is)
}

func (a *apart) reads(want string) {
	a.t.Helper()
	b := a.read(0)
	if got := b.Reading(b.Requirement(a.requirement)).Reads; got != want {
		a.t.Errorf("reads %s, want %s", got, want)
	}
}

// An answer that was taken back counts for nothing, as if nobody had given it.
func TestAnAnswerThatIsTakenBackCountsForNothing(t *testing.T) {
	t.Parallel()
	serves := func(a *apart) Fields { return Fields{Serves: &Links{Add: []string{a.requirement}}} }
	t.Run("the question is asked again", func(t *testing.T) {
		t.Parallel()
		a := boardApart(t, 1)
		one := a.add(serves(a))
		a.mark(0, MarkHolds)
		a.change(0, one, state(StateDone))
		a.mark(0, MarkSame)
		a.asks(0)
		a.takeBack(0, MarkSame)
		a.asks(0, CauseEnded)
		a.mark(0, MarkSame)
		a.asks(0)
	})
	t.Run("a mark, and what was still so of it", func(t *testing.T) {
		t.Parallel()
		a := boardApart(t, 1)
		one := a.add(serves(a))
		a.mark(0, MarkHolds)
		a.mark(0, MarkNot)
		a.change(0, one, state(StateDone))
		a.mark(0, MarkSame)
		a.reads(ReadsNoLonger)
		a.takeBack(0, MarkNot)
		a.reads(ReadsHolds)
		a.asks(0, CauseEnded)
		a.takeBack(0, MarkHolds)
		a.reads(ReadsUnsaid)
		a.asks(0)
	})
	t.Run("a correction puts back what it corrected", func(t *testing.T) {
		t.Parallel()
		a := boardApart(t, 1)
		a.mark(0, MarkHolds)
		b := a.read(0)
		r := b.Requirement(a.requirement)
		if _, err := a.store(0).Mark(b, r, MarkFields{Is: MarkNot, Corrects: r.Marks[0].Version}, "", dana); err != nil {
			t.Fatal(err)
		}
		a.reads(ReadsNotYet)
		a.takeBack(0, MarkNot)
		a.reads(ReadsHolds)
	})
	// Two answers, the second over one thing more; the first is taken back.
	two := func(t *testing.T) (a *apart, one, other string) {
		t.Helper()
		a = boardApart(t, 2)
		one, other = a.add(serves(a)), a.add(serves(a))
		a.mark(0, MarkHolds)
		a.change(0, one, state(StateDone))
		a.mark(0, MarkSame)
		a.sendAll()
		return a, one, other
	}
	t.Run("a later answer that did not know settles what was new to it", func(t *testing.T) {
		t.Parallel()
		a, _, other := two(t)
		a.takeBack(0, MarkSame)
		a.change(1, other, state(StateLater))
		a.mark(1, MarkSame)
		a.sendAll()
		a.asks(0, CauseEnded)
		a.asks(1, CauseEnded)
		a.mark(1, MarkSame)
		a.sendAll()
		a.asks(0)
	})
	t.Run("one that knew settles all", func(t *testing.T) {
		t.Parallel()
		a, _, other := two(t)
		a.takeBack(0, MarkSame)
		a.sendAll()
		a.change(1, other, state(StateLater))
		a.mark(1, MarkSame)
		a.sendAll()
		a.asks(0)
		a.asks(1)
	})
	t.Run("a mark says how it is, whatever was asked", func(t *testing.T) {
		t.Parallel()
		a, _, other := two(t)
		a.takeBack(0, MarkSame)
		a.change(1, other, state(StateLater))
		a.mark(1, MarkHolds)
		a.sendAll()
		a.asks(0)
		a.asks(1)
	})
	t.Run("two people take one back", func(t *testing.T) {
		t.Parallel()
		a, _, _ := two(t)
		a.takeBack(0, MarkSame)
		a.takeBack(1, MarkSame)
		a.sendAll()
		a.asks(0, CauseEnded)
		a.asks(1, CauseEnded)
		b := a.read(0)
		if n := len(b.Requirement(a.requirement).Marks); n != 4 {
			t.Errorf("%d of four things said are kept", n)
		}
	})
}

// says marks with those fields, or writes a new demand when it has none.
func (a *apart) says(m MarkFields) {
	a.t.Helper()
	b := a.read(0)
	if _, err := a.store(0).Mark(b, b.Requirement(a.requirement), m, "", dana); err != nil {
		a.t.Fatal(err)
	}
}

func (a *apart) demands(on int, title string) {
	a.t.Helper()
	b := a.read(on)
	if err := a.store(on).ChangeRequirement(b.Requirement(a.requirement), &RequirementFields{Title: &title}, "", dana); err != nil {
		a.t.Fatal(err)
	}
}

// carries says that a release came out with those items, on that day.
func (a *apart) carries(release string, day *string, items ...string) {
	a.t.Helper()
	b := a.read(0)
	carried := map[string]string{}
	for _, item := range items {
		written := b.ByID(item).written
		carried[item] = written[len(written)-1].version
	}
	if err := a.store(0).ChangeRelease(b.Release(release), ReleaseFields{Published: day, Carried: carried}, dana); err != nil {
		a.t.Fatal(err)
	}
}

// takeBackAt takes back the answer in that place.
func (a *apart) takeBackAt(place int) {
	a.t.Helper()
	r := a.read(0).Requirement(a.requirement)
	if err := a.store(0).TakeBack(r, r.Marks[place].Version, dana); err != nil {
		a.t.Fatal(err)
	}
}

// Once an answer is taken back, a later one by somebody who took it for good
// answers what they were asked, all of that, and nothing more.
func TestOnceTakenBackALaterAnswerSettlesWhatItWasAsked(t *testing.T) {
	t.Parallel()
	inPart := MarkFields{Is: MarkInPart, Does: "By day.", DoesNot: "By night."}
	for name, c := range map[string]struct {
		do   func(a *apart, one, two string)
		want []string
	}{
		"what was still so of a mark that is taken back answers nothing about another": {func(a *apart, _, _ string) {
			a.sendAll()
			a.demands(1, "Another demand")
			a.asks(1, CauseDemand)
			a.mark(1, MarkSame)
			a.says(inPart)
			a.sendAll()
			a.takeBackAt(0)
		}, []string{CauseDemand}},
		"nor of work that the other mark never had": {func(a *apart, _, _ string) {
			a.sendAll()
			b := a.read(1)
			id := must[string](a.t)(a.store(1).Add(b, Fields{List: str("todo"), Title: str("New"), Serves: &Links{Add: []string{a.requirement}}}, dana))
			a.change(1, id, state(StateDone))
			a.asks(1, CauseEnded)
			a.mark(1, MarkSame)
			a.says(inPart)
			a.sendAll()
			a.takeBackAt(0)
		}, []string{CauseEnded}},
		"nor does one that was written over the other, which it had silenced": {func(a *apart, one, _ string) {
			a.sendAll()
			a.demands(1, "Another demand")
			a.mark(1, MarkSame)
			a.says(inPart)
			a.sendAll()
			a.change(1, one, state(StateLater))
			a.asks(1, CausePutOff)
			a.mark(1, MarkSame)
			a.takeBackAt(0)
			a.sendAll()
		}, []string{CauseDemand}},
		"work that changed since without a question": {func(a *apart, one, two string) {
			release := must[string](a.t)(a.store(0).AddRelease(a.read(0), ReleaseFields{Project: &a.project, Name: str("1.4")}, dana))
			a.change(0, one, state(StateDone))
			a.mark(0, MarkSame)
			a.sendAll()
			a.takeBack(0, MarkSame)
			a.change(1, one, Fields{Releases: &Links{Add: []string{release}}})
			a.change(1, two, state(StateLater))
			a.asks(1, CausePutOff)
			a.mark(1, MarkSame)
			a.sendAll()
		}, []string{CauseEnded}},
		"a fault that was put off since": {func(a *apart, _, two string) {
			fault := a.add(Fields{Breaks: &Links{Add: []string{a.requirement}}})
			a.mark(0, MarkSame)
			a.sendAll()
			a.takeBack(0, MarkSame)
			a.change(1, fault, state(StateLater))
			a.change(1, two, state(StateLater))
			a.asks(1, CausePutOff)
			a.mark(1, MarkSame)
			a.sendAll()
		}, []string{CauseBreaks}},
		"what was asked beside a mark said ahead was answered": {func(a *apart, one, _ string) {
			release := must[string](a.t)(a.store(0).AddRelease(a.read(0), ReleaseFields{Project: &a.project, Name: str("1.4")}, dana))
			a.change(0, one, state(StateDone))
			ahead := inPart
			ahead.Since = &Since{Releases: []string{release}}
			a.says(ahead)
			a.asks(0, CauseEnded)
			a.mark(0, MarkSame)
			a.takeBack(0, MarkInPart)
		}, nil},
		"what was asked again was answered": {func(a *apart, one, _ string) {
			a.change(0, one, state(StateDone))
			a.mark(0, MarkSame)
			a.change(0, one, state(StateOpen))
			a.mark(0, MarkSame)
			a.change(0, one, state(StateDone))
			a.asks(0, CauseEnded)
			a.mark(0, MarkSame)
			a.takeBackAt(1)
		}, nil},
		"a release came out, and that was answered": {func(a *apart, one, _ string) {
			release := must[string](a.t)(a.store(0).AddRelease(a.read(0), ReleaseFields{Project: &a.project, Name: str("1.4")}, dana))
			a.change(0, one, Fields{Releases: &Links{Add: []string{release}}})
			a.change(0, one, state(StateDone))
			a.mark(0, MarkSame)
			a.carries(release, str("2026-01-02"), one)
			a.asks(0, CauseReleased)
			a.mark(0, MarkSame)
			a.takeBackAt(1)
		}, []string{CauseEnded}},
		"whoever heard that the mark is taken back heard it of what was still so of it": {func(a *apart, one, _ string) {
			a.says(inPart)
			a.change(0, one, state(StateDone))
			a.mark(0, MarkSame)
			a.sendAll()
			a.takeBack(1, MarkInPart)
			a.asks(1, CauseEnded)
			a.mark(1, MarkSame)
			a.takeBack(0, MarkSame)
			a.sendAll()
			// Theirs settled all of it, so what is done again is no question.
			a.change(0, one, state(StateOpen))
			a.change(0, one, state(StateDone))
		}, nil},
		"a release came out with one and then with another, and that was answered": {func(a *apart, one, two string) {
			release := must[string](a.t)(a.store(0).AddRelease(a.read(0), ReleaseFields{Project: &a.project, Name: str("1.4")}, dana))
			for _, id := range []string{one, two} {
				a.change(0, id, Fields{Releases: &Links{Add: []string{release}}})
				a.change(0, id, state(StateDone))
			}
			a.mark(0, MarkSame)
			a.carries(release, str("2026-01-02"), one)
			a.carries(release, nil, two)
			a.asks(0, CauseReleased)
			a.mark(0, MarkSame)
			a.takeBackAt(1)
		}, []string{CauseEnded, CauseEnded}},
		"work that left its release was asked about, and that was answered": {func(a *apart, one, two string) {
			release := must[string](a.t)(a.store(0).AddRelease(a.read(0), ReleaseFields{Project: &a.project, Name: str("1.4")}, dana))
			a.change(0, one, Fields{Releases: &Links{Add: []string{release}}})
			a.says(inPart)
			a.change(0, two, state(StateDone))
			a.mark(0, MarkSame)
			a.change(0, one, Fields{Releases: &Links{Drop: []string{release}}})
			a.asks(0, CauseSlipped)
			a.mark(0, MarkSame)
			a.takeBackAt(2)
		}, []string{CauseEnded}},
		"the release of the mark was dropped, and that was answered": {func(a *apart, one, _ string) {
			release := must[string](a.t)(a.store(0).AddRelease(a.read(0), ReleaseFields{Project: &a.project, Name: str("1.4")}, dana))
			a.carries(release, str("2026-01-02"))
			since := inPart
			since.Since = &Since{Releases: []string{release}}
			since.Confirmed = true
			a.says(since)
			a.change(0, one, state(StateDone))
			a.mark(0, MarkSame)
			dropped := true
			if err := a.store(0).ChangeRelease(a.read(0).Release(release), ReleaseFields{Dropped: &dropped}, dana); err != nil {
				a.t.Fatal(err)
			}
			a.asks(0, CauseReleaseDropped)
			a.mark(0, MarkSame)
			a.takeBackAt(2)
		}, []string{CauseEnded}},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			a := boardApart(t, 2)
			serves := Fields{Serves: &Links{Add: []string{a.requirement}}}
			one, two := a.add(serves), a.add(serves)
			a.mark(0, MarkHolds)
			c.do(a, one, two)
			a.asks(0, append([]string{}, c.want...)...)
			a.mark(0, MarkSame)
			a.asks(0)
		})
	}
}

// said is one answer as its file says it.
type said struct {
	path string
	file map[string]any
	mark map[string]any
}

// saidIn is what was said of the requirement in that folder, by its version.
func saidIn(t *testing.T, folder, requirement string) map[string]*said {
	t.Helper()
	paths, err := filepath.Glob(filepath.Join(folder, RequirementsDir, requirement, "*.json"))
	if err != nil {
		t.Fatal(err)
	}
	out := map[string]*said{}
	for _, path := range paths {
		data, err := os.ReadFile(path)
		if err != nil {
			t.Fatal(err)
		}
		one := &said{path: path}
		if err := json.Unmarshal(data, &one.file); err != nil {
			t.Fatal(err)
		}
		if one.mark, _ = one.file["mark"].(map[string]any); one.mark != nil {
			name := strings.TrimSuffix(filepath.Base(path), ".json")
			out[name[len(name)-8:]] = one
		}
	}
	return out
}

func (s *said) answers() []any {
	considered, _ := s.mark["considered"].(map[string]any)
	named, _ := considered["answers"].([]any)
	return named
}

// had is every answer that its writer had, by what each names.
func (s *said) had(all map[string]*said, into map[string]bool) map[string]bool {
	for _, v := range s.answers() {
		if one := all[v.(string)]; one != nil && !into[v.(string)] {
			into[v.(string)] = true
			one.had(all, into)
		}
	}
	return into
}

// neverSaid is the folder as if some answers had never been written: their
// files are not there, and whoever named one names what that one named.
func neverSaid(t *testing.T, folder, requirement string, out func(version string) bool) string {
	t.Helper()
	into := t.TempDir()
	if err := os.CopyFS(into, os.DirFS(folder)); err != nil {
		t.Fatal(err)
	}
	all := saidIn(t, into, requirement)
	var names func(one *said, seen map[string]bool) []any
	names = func(one *said, seen map[string]bool) []any {
		var named []any
		for _, v := range one.answers() {
			switch version := v.(string); {
			case seen[version]:
			case all[version] != nil && out(version):
				seen[version] = true
				named = append(named, names(all[version], seen)...)
			default:
				seen[version] = true
				named = append(named, v)
			}
		}
		return named
	}
	rewired := map[string][]any{}
	for version, one := range all {
		rewired[version] = names(one, map[string]bool{})
	}
	for version, one := range all {
		if out(version) {
			if err := os.Remove(one.path); err != nil {
				t.Fatal(err)
			}
			continue
		}
		if considered, _ := one.mark["considered"].(map[string]any); considered != nil {
			considered["answers"] = rewired[version]
		}
		data, err := json.Marshal(one.file)
		if err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(one.path, data, 0o600); err != nil {
			t.Fatal(err)
		}
	}
	return into
}

func causesIn(t *testing.T, folder, requirement string) (reads string, causes []Cause) {
	t.Helper()
	b, err := Read(folder)
	if err != nil {
		t.Fatal(err)
	}
	reading := b.Reading(b.Requirement(requirement))
	if reading.Doubt != nil {
		causes = reading.Doubt.After
	}
	return reading.Reads, causes
}

// takenBackIsNeverGiven holds a requirement to the plain meaning of taking
// back: it is as if the answer had never been given. So the board is held
// against the same one without the files of what was taken back, of what goes
// with it, and of the take-backs.
//
// The two rightly differ in one thing. An answer that a mark is still so, whose
// writer took for good what counts for nothing and had not heard so, answered
// only what they were asked (the line "asked" of its file). Without it, too,
// the board shows what nobody is asked for its sake. So:
//
//   - whatever is asked without these answers is asked here, or one of them says
//     that its writer was asked it: no question less;
//   - whatever is asked here is asked without them, or with one of them alone,
//     which had work as it stood when it was written: no question more.
//
// It gives how many questions such an answer had answered; where is the board in
// its complaints.
func takenBackIsNeverGiven(t *testing.T, where, folder, requirement string) (answered int) {
	t.Helper()
	all := saidIn(t, folder, requirement)
	is := func(version, word string) bool { return all[version] != nil && all[version].mark["is"] == word }
	of := func(version string) string { word, _ := all[version].mark["of"].(string); return word }
	taken := map[string]bool{}
	for version := range all {
		if is(version, MarkTakenBack) && all[of(version)] != nil && !is(of(version), MarkTakenBack) {
			taken[of(version)] = true
		}
	}
	gone, unheard := map[string]bool{}, map[string]bool{}
	for version := range all {
		gone[version] = taken[version] || is(version, MarkTakenBack) || is(version, MarkSame) && taken[of(version)]
	}
	for version, one := range all {
		if gone[version] || !is(version, MarkSame) {
			continue
		}
		had := one.had(all, map[string]bool{})
		for before := range had {
			heard := false
			for by := range had {
				heard = heard || is(by, MarkTakenBack) && (of(by) == before || is(before, MarkSame) && of(by) == of(before))
			}
			unheard[version] = unheard[version] || gone[before] && !is(before, MarkTakenBack) && !heard
		}
	}
	reads, asked := causesIn(t, folder, requirement)
	wantReads, without := causesIn(t, neverSaid(t, folder, requirement, func(v string) bool { return gone[v] || unheard[v] }), requirement)
	if reads != wantReads {
		t.Errorf("%s: reads %s, and %s where it was never said", where, reads, wantReads)
	}
	has := func(causes []Cause, c Cause) bool {
		return slices.ContainsFunc(causes, func(o Cause) bool { return c.happened(o) && c.edit == o.edit })
	}
	for _, c := range without {
		if has(asked, c) {
			continue
		}
		answered++
		if !slices.ContainsFunc(slices.Collect(maps.Keys(unheard)), func(version string) bool {
			considered, _ := all[version].mark["considered"].(map[string]any)
			lines, _ := considered["asked"].([]any)
			return unheard[version] && slices.ContainsFunc(lines, func(line any) bool { return c.answers(line.(string)) })
		}) {
			t.Errorf("%s: nobody was asked %q, and it is not asked", where, c.asked())
		}
	}
	for only := range unheard {
		if unheard[only] {
			_, one := causesIn(t, neverSaid(t, folder, requirement, func(v string) bool { return gone[v] || unheard[v] && v != only }), requirement)
			without = append(without, one...)
		}
	}
	for _, c := range asked {
		if !has(without, c) {
			t.Errorf("%s: %q is asked, and nobody who counts can say why", where, c.asked())
		}
	}
	return answered
}

// Whatever happens on three machines, with answers taken back among it.
func TestTakenBackIsAsIfNeverGiven(t *testing.T) {
	t.Parallel()
	const boards = 20
	answered, took := 0, 0
	for seed := range uint64(boards) {
		g := rand.New(rand.NewPCG(seed, 5790)) //nolint:gosec // the same acts again for the same seed
		a := boardApart(t, 3)
		serves := Fields{Serves: &Links{Add: []string{a.requirement}}}
		above := a.add(Fields{Kind: str(KindRoadmap), Serves: serves.Serves})
		items := []string{a.add(serves), a.add(serves), a.add(Fields{Breaks: serves.Serves}), a.add(Fields{Roadmap: &above}), above}
		a.mark(0, MarkHolds)
		a.sendAll()
		for n := range 24 {
			on := g.IntN(3)
			switch g.IntN(12) {
			case 0, 1, 2:
				a.change(on, items[g.IntN(len(items))], state([]string{StateDone, StateLater, StateOpen, StateDropped}[g.IntN(4)]))
			case 3:
				a.demands(on, fmt.Sprintf("Demand %d", n))
			case 4:
				a.mark(on, []string{MarkHolds, MarkInPart}[g.IntN(2)])
			case 5, 6, 7, 8:
				if a.read(on).Requirement(a.requirement).Mark() != nil {
					a.mark(on, MarkSame)
				}
			case 9:
				r := a.read(on).Requirement(a.requirement)
				if m := r.Marks[g.IntN(len(r.Marks))]; m.Is != MarkTakenBack && !m.Gone() {
					if err := a.store(on).TakeBack(r, m.Version, dana); err != nil {
						t.Fatal(err)
					}
					took++
				}
			default:
				a.send(on, (on+1+g.IntN(2))%3)
			}
		}
		a.sendAll()
		answered += takenBackIsNeverGiven(t, fmt.Sprintf("history %d", seed), a.folders[0], a.requirement)
	}
	if took < boards || answered < boards/6 {
		t.Errorf("%d answers were taken back and %d questions had been answered: the acts prove too little", took, answered)
	}
}

// The same of each shared board on which an answer is taken back.
func TestTakenBackIsAsIfNeverGivenOnTheSharedBoards(t *testing.T) {
	t.Parallel()
	paths, err := filepath.Glob(filepath.Join("testdata", "boards", "*.json"))
	if err != nil {
		t.Fatal(err)
	}
	held := 0
	for _, path := range paths {
		data, err := os.ReadFile(path)
		if err != nil {
			t.Fatal(err)
		}
		if !strings.Contains(string(data), MarkTakenBack) {
			continue
		}
		var board struct {
			Files []struct{ Path, Text string }
		}
		if err := json.Unmarshal(data, &board); err != nil {
			t.Fatal(err)
		}
		folder := t.TempDir()
		for _, f := range board.Files {
			into := filepath.Join(folder, filepath.FromSlash(f.Path))
			if err := errors.Join(os.MkdirAll(filepath.Dir(into), 0o700), os.WriteFile(into, []byte(f.Text), 0o600)); err != nil {
				t.Fatal(err)
			}
		}
		b, err := Read(folder)
		if err != nil {
			t.Fatal(err)
		}
		for _, r := range b.AllRequirements() {
			held++
			takenBackIsNeverGiven(t, filepath.Base(path)+" "+r.Label, folder, r.ID)
		}
	}
	if held < 13 {
		t.Errorf("only %d requirements were held to it", held)
	}
}
