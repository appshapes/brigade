package workitem

import (
	"io/fs"
	"math/rand/v2"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
)

// listed is the numbers of the one list's work items in its order.
func listed(b *Board) []int {
	in := slices.Clone(b.Items)
	slices.SortFunc(in, func(x, y *Item) int { return strings.Compare(x.Standing(), y.Standing()) })
	out := make([]int, 0, len(in))
	for _, it := range in {
		out = append(out, it.Number)
	}
	return out
}

func boardIn(t *testing.T, folder string) *Board {
	t.Helper()
	b, err := Read(folder)
	if err != nil || b.Skipped != 0 {
		t.Fatalf("read: %v, %d skipped", err, b.Skipped)
	}
	return b
}

// one is the work item with that number.
func one(t *testing.T, b *Board, number int) *Item {
	t.Helper()
	found := b.ByNumber(number)
	if len(found) != 1 {
		t.Fatalf("%d work items carry the number %d", len(found), number)
	}
	return found[0]
}

func put(t *testing.T, s Store, number int, spot Spot) {
	t.Helper()
	b := boardIn(t, s.Folder)
	it := one(t, b, number)
	if _, err := s.Place(b, it, it.List, spot, Author{Member: "dana@example.com"}); err != nil {
		t.Fatalf("place %d at %+v: %v", number, spot, err)
	}
}

func listOf(t *testing.T, s Store, count int) {
	t.Helper()
	for range count {
		title, list := "A work item", "todo"
		if _, err := s.Add(boardIn(t, s.Folder), Fields{Title: &title, List: &list}, Author{}); err != nil {
			t.Fatal(err)
		}
	}
}

// TestPlacesOfTwoMachinesApart orders one list on two machines that do not
// reach one another, and then gives each the other's changes: every move
// is where it was made to on its own machine, both then have one order, and
// no two work items stand at one place. A work item that one machine alone
// moved stands where that machine put it.
func TestPlacesOfTwoMachinesApart(t *testing.T) {
	t.Parallel()
	r := rand.New(rand.NewPCG(592, 1)) //nolint:gosec // the same moves in every run
	a, b := Store{Folder: t.TempDir()}, Store{Folder: t.TempDir()}
	const count = 12
	listOf(t, a, count)
	carry(t, a.Folder, b.Folder)
	for range 4 {
		for _, s := range []Store{a, b} {
			for range 5 {
				board := boardIn(t, s.Folder)
				order := listed(board)
				it := board.Items[r.IntN(count)]
				order = slices.DeleteFunc(order, func(n int) bool { return n == it.Number })
				at := r.IntN(count)
				var spot Spot
				switch {
				case at == 0 && r.IntN(2) == 0:
					spot.Top = true
				case at == count-1 && r.IntN(2) == 0:
					spot.Bottom = true
				case at == 0:
					spot.Before = one(t, board, order[0]).ID
				default:
					spot.After = one(t, board, order[at-1]).ID
				}
				put(t, s, it.Number, spot)
				want := slices.Insert(slices.Clone(order), at, it.Number)
				if got := listed(boardIn(t, s.Folder)); !slices.Equal(got, want) {
					t.Fatalf("%d put at %d: %v, want %v", it.Number, at, got, want)
				}
			}
		}
		carry(t, a.Folder, b.Folder)
		carry(t, b.Folder, a.Folder)
		here, there := boardIn(t, a.Folder), boardIn(t, b.Folder)
		if x, y := listed(here), listed(there); !slices.Equal(x, y) {
			t.Fatalf("the two machines have %v and %v", x, y)
		}
		standing := map[string]bool{}
		for _, it := range here.Items {
			standing[it.Standing()] = true
		}
		if len(standing) != count {
			t.Fatalf("%d places for %d work items", len(standing), count)
		}
	}
}

// TestBothMovesOfTwoMachinesStand: two people each put another work item at
// one spot at the same moment, and both are there.
func TestBothMovesOfTwoMachinesStand(t *testing.T) {
	t.Parallel()
	a, b := Store{Folder: t.TempDir()}, Store{Folder: t.TempDir()}
	listOf(t, a, 6)
	carry(t, a.Folder, b.Folder)
	put(t, a, 5, Spot{After: one(t, boardIn(t, a.Folder), 1).ID})
	put(t, b, 6, Spot{After: one(t, boardIn(t, b.Folder), 1).ID})
	carry(t, a.Folder, b.Folder)
	carry(t, b.Folder, a.Folder)
	got := listed(boardIn(t, a.Folder))
	if other := listed(boardIn(t, b.Folder)); !slices.Equal(got, other) {
		t.Fatalf("the two machines have %v and %v", got, other)
	}
	two := slices.Sorted(slices.Values(got[1:3]))
	if got[0] != 1 || !slices.Equal(two, []int{5, 6}) || !slices.Equal(got[3:], []int{2, 3, 4}) {
		t.Fatalf("the list is %v", got)
	}
	// And a third one goes between the two.
	put(t, a, 4, Spot{After: one(t, boardIn(t, a.Folder), got[1]).ID})
	want := []int{1, got[1], 4, got[2], 2, 3}
	if now := listed(boardIn(t, a.Folder)); !slices.Equal(now, want) {
		t.Fatalf("the list is %v, want %v", now, want)
	}
}

// TestANewWorkItemComesAfterTheBottom: the bottom is the bottom now.
func TestANewWorkItemComesAfterTheBottom(t *testing.T) {
	t.Parallel()
	s := Store{Folder: t.TempDir()}
	listOf(t, s, 3)
	put(t, s, 1, Spot{Bottom: true})
	put(t, s, 2, Spot{After: one(t, boardIn(t, s.Folder), 1).ID})
	listOf(t, s, 1)
	if got := listed(boardIn(t, s.Folder)); !slices.Equal(got, []int{3, 1, 2, 4}) {
		t.Fatalf("the list is %v", got)
	}
}

// TestAGapWithNoRoom: a gap gives out after a thousand moves and more, and
// what the refusal says makes room in it: the one work item it names put
// elsewhere and back. That one is the one that never moved, on whichever
// side of the gap it is and whichever work items the spots named.
func TestAGapWithNoRoom(t *testing.T) {
	t.Parallel()
	for name, c := range map[string]struct {
		crowded int
		spot    func(ids map[int]string, number int) Spot
	}{
		"after one that never moves":         {2, func(ids map[int]string, _ int) Spot { return Spot{After: ids[2]} }},
		"before one that never moves":        {5, func(ids map[int]string, _ int) Spot { return Spot{Before: ids[5]} }},
		"each directly after the other":      {5, func(ids map[int]string, number int) Spot { return Spot{After: ids[7-number]} }},
		"each directly before the other one": {2, func(ids map[int]string, number int) Spot { return Spot{Before: ids[7-number]} }},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			b, ids := &Board{Lists: DefaultLists()}, map[int]string{}
			for n := 1; n <= 6; n++ {
				ids[n] = strings.Repeat("0", 15) + string(rune('0'+n))
				b.Items = append(b.Items, &Item{ID: ids[n], Number: n, List: "todo"})
			}
			move := func(number int, spot Spot) error {
				it := b.Items[number-1]
				place, err := b.Placed(it, "todo", spot)
				if place != nil {
					it.Place = *place
				}
				return err
			}
			moves, number := 0, 3
			for ; ; moves++ {
				number = 3 + moves%2
				if err := move(number, c.spot(ids, number)); err != nil {
					if err != ErrNoRoom { //nolint:errorlint // a sentinel returned as it is
						t.Fatal(err)
					}
					break
				}
			}
			if moves < 1000 {
				t.Fatalf("the gap gave out after %d moves", moves)
			}
			crowded := b.Crowded(b.Items[number-1], "todo", c.spot(ids, number))
			if crowded == nil || crowded.Number != c.crowded {
				t.Fatalf("the crowded one is %+v, want %d", crowded, c.crowded)
			}
			order := listed(b)
			back := Spot{After: ids[order[slices.Index(order, crowded.Number)-1]]}
			for _, spot := range []Spot{{Top: true}, back} {
				if err := move(crowded.Number, spot); err != nil {
					t.Fatal(err)
				}
			}
			if got := listed(b); !slices.Equal(got, order) {
				t.Fatalf("back where it was the list is %v, want %v", got, order)
			}
			if err := move(number, c.spot(ids, number)); err != nil {
				t.Fatalf("there is no room again: %v", err)
			}
		})
	}
}

// TestTheEndsKeepTheirRoom: many moves to the top, and to the bottom with
// no new work item, leave points as short as the first, and a new work item
// still comes last.
func TestTheEndsKeepTheirRoom(t *testing.T) {
	t.Parallel()
	b := &Board{Lists: DefaultLists()}
	for n := 1; n <= 3; n++ {
		b.Items = append(b.Items, &Item{ID: strings.Repeat("f", 15) + string(rune('0'+n)), Number: n, List: "todo"})
	}
	for _, spot := range []Spot{{Top: true}, {Bottom: true}} {
		for i := range 20000 {
			it := b.Items[i%3]
			place, err := b.Placed(it, "todo", spot)
			if err != nil {
				t.Fatalf("%+v, move %d: %v", spot, i, err)
			}
			if place == nil {
				continue
			}
			if len(place.At) > pointStep || place.At >= pointOf(b.NextNumber()) {
				t.Fatalf("%+v, move %d: %s", spot, i, place.At)
			}
			it.Place = *place
		}
	}
}

// carry gives the folder to every change of the folder from.
func carry(t *testing.T, from, to string) {
	t.Helper()
	tree := os.DirFS(from)
	if err := fs.WalkDir(tree, ".", func(path string, d fs.DirEntry, err error) error {
		if err != nil || d.IsDir() {
			return err
		}
		data, err := fs.ReadFile(tree, path)
		if err != nil {
			return err
		}
		there := filepath.Join(to, filepath.FromSlash(path))
		if err := os.MkdirAll(filepath.Dir(there), 0o700); err != nil {
			return err
		}
		return os.WriteFile(there, data, 0o600)
	}); err != nil {
		t.Fatal(err)
	}
}
