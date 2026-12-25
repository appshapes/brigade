package workitem

import (
	"fmt"
	"io/fs"
	"math/rand/v2"
	"os"
	"path/filepath"
	"slices"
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
	if err := a.store(on).Mark(b, b.Requirement(a.requirement), MarkFields{Is: is, Since: &Since{Before: true}}, "", dana); err != nil {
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
