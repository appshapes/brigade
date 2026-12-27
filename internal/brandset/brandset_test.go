package brandset

import (
	"bytes"
	"encoding/binary"
	"fmt"
	"image"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
)

const repo = "../.."

func theMasters(t *testing.T) masters {
	t.Helper()
	a, err := readMasters(repo)
	if err != nil {
		t.Fatal(err)
	}
	return a
}

// TestTheSetIsWhatTheMastersMake is `make brand-check`.
func TestTheSetIsWhatTheMastersMake(t *testing.T) {
	t.Parallel()
	stale, err := Check(repo)
	if err != nil {
		t.Fatal(err)
	}
	if len(stale) > 0 {
		t.Errorf("run `make brand` and commit what it writes:\n%s", strings.Join(stale, "\n"))
	}
}

// pieces counts the parts of a picture that do not touch, corners counted as touching: a pixel belongs to the
// drawing when at least half of it is covered.
func pieces(img *image.NRGBA) int {
	w, h := img.Rect.Dx(), img.Rect.Dy()
	on := make([]bool, w*h)
	for i := range on {
		on[i] = img.Pix[4*i+3] >= 128
	}
	n := 0
	for i := range on {
		if !on[i] {
			continue
		}
		n++
		on[i] = false
		for next := []int{i}; len(next) > 0; {
			at := next[len(next)-1]
			next = next[:len(next)-1]
			x, y := at%w, at/w
			for yy := max(0, y-1); yy <= min(h-1, y+1); yy++ {
				for xx := max(0, x-1); xx <= min(w-1, x+1); xx++ {
					if on[yy*w+xx] {
						on[yy*w+xx] = false
						next = append(next, yy*w+xx)
					}
				}
			}
		}
	}
	return n
}

// TestNoEdgeTouchesAPoint is the idea of the mark: five points and five drawn edges, ten pieces at every size of
// the set, on an ordinary screen and on one of twice the pixels.
func TestNoEdgeTouchesAPoint(t *testing.T) {
	t.Parallel()
	a := theMasters(t)
	bare := func(p picture) picture { p.fields = nil; return p }
	for _, px := range []int{16, 20, 24, 32, 48, 64, 96, 128, 256} {
		for _, screen := range []int{1, 2} {
			if n := pieces(a.alone(px, onLight).pixels(px * screen)); n != 10 {
				t.Errorf("the mark at %d pixels on a screen of %dx is %d pieces, not 10", px, screen, n)
			}
			if n := pieces(bare(a.tile(px, tileCorner, tileMark)).pixels(px * screen)); n != 10 {
				t.Errorf("the tile at %d pixels on a screen of %dx is %d pieces, not 10", px, screen, n)
			}
		}
	}
	// the usage page's smallest height for the mark with its name: ten pieces, and eight of the letters (the i is two)
	for name, p := range map[string]picture{"side by side": a.beside(onLight), "stacked": a.below(onLight)} {
		least := map[string]int{"side by side": 40, "stacked": 72}[name]
		for h := least; h <= 4*least; h += 4 {
			if n := pieces(p.pixels(int(float64(h) * p.width / p.height))); n != 18 {
				t.Errorf("%s, %d pixels high: %d pieces, not 18", name, h, n)
			}
		}
	}
}

// TestASmallDrawingHoldsWhereTheUsagePageSendsIt: an SVG with a number in its name is shown at more sizes than that one.
func TestASmallDrawingHoldsWhereTheUsagePageSendsIt(t *testing.T) {
	t.Parallel()
	a := theMasters(t)
	for name, of := range map[string]struct{ from, to int }{
		"tile-16": {16, 31}, "mark-16": {16, 31}, "mark-24": {24, 31}, "tile-32": {32, 64}, "mark-32": {32, 64},
	} {
		m := a[name]
		p := picture{width: m.width, height: m.height, placed: []placed{{m, 0, 0, 1, onLight}}}
		for px := of.from; px <= of.to; px++ {
			if n := pieces(p.pixels(px)); n != 10 {
				t.Errorf("%s at %d pixels is %d pieces, not 10", name, px, n)
			}
		}
	}
}

// TestAPictureThatAnotherPlaceShrinksKeepsItsGaps: these are large files, because the place asks for one, and are seen
// small. brand/README.md says where each size is from.
func TestAPictureThatAnotherPlaceShrinksKeepsItsGaps(t *testing.T) {
	t.Parallel()
	a := theMasters(t)
	for name, of := range map[string]struct {
		p     picture
		shown []int
	}{
		"the plugin's icon, in the release-notes email": {a.forSmall(tileCorner, tileMark), []int{40, 80}},
		"Slack's app icon": {a.forSmall(0, slackMark), []int{36, 48, 72}},
		"an avatar":        {a.forSmall(0, insideMark), []int{40, 80}},
	} {
		of.p.fields = nil
		for _, px := range of.shown {
			if n := pieces(of.p.pixels(px)); n != 10 {
				t.Errorf("%s at %d pixels is %d pieces, not 10", name, px, n)
			}
		}
	}
}

// TestTheEmojiFitsSlack: square, clear at its corners, under 128 KB (slack.com/help/articles/206870177).
func TestTheEmojiFitsSlack(t *testing.T) {
	t.Parallel()
	raw, err := os.ReadFile(filepath.Join(repo, Dir, "slack", "slack-emoji-128.png"))
	if err != nil {
		t.Fatal(err)
	}
	img, err := decode(raw)
	if err != nil {
		t.Fatal(err)
	}
	if len(raw) >= 128_000 || img.Rect.Dx() != 128 || img.Rect.Dy() != 128 || img.NRGBAAt(0, 0).A != 0 {
		t.Errorf("%d bytes, %v, its corner %v", len(raw), img.Rect, img.NRGBAAt(0, 0))
	}
}

// TestTheFaviconHoldsThreeSizes reads the .ico's own directory.
func TestTheFaviconHoldsThreeSizes(t *testing.T) {
	t.Parallel()
	raw, err := os.ReadFile(filepath.Join(repo, Dir, "favicon", "favicon.ico"))
	if err != nil {
		t.Fatal(err)
	}
	if !bytes.HasPrefix(raw, []byte{0, 0, 1, 0, 3, 0}) {
		t.Fatalf("the .ico begins % x", raw[:6])
	}
	end := 6 + 3*16
	for i, px := range []byte{16, 32, 48} {
		e := raw[6+16*i:]
		size, at := int(binary.LittleEndian.Uint32(e[8:])), int(binary.LittleEndian.Uint32(e[12:]))
		if e[0] != px || e[1] != px || at != end {
			t.Errorf("entry %d is %d by %d at %d, not %d at %d", i, e[0], e[1], at, px, end)
		}
		end += size
	}
	if end != len(raw) {
		t.Errorf("the entries end at %d of %d bytes", end, len(raw))
	}
}

// TestAMasterThatIsNotUnderstoodIsRefused: a shape the reader does not know is never left out in silence.
func TestAMasterThatIsNotUnderstoodIsRefused(t *testing.T) {
	t.Parallel()
	for _, body := range []string{
		`<g id="points"><ellipse cx="1" cy="1" rx="1" ry="2"/></g>`,
		`<g id="shadow"><circle cx="1" cy="1" r="1"/></g>`,
		`<g id="edges"><path d="M0 0l1 1Z"/></g>`,
		`<g id="edges"><path d="M0 0C1 1 2 2 3 3Z"/></g>`,
		`<g id="edges"><path d="M0 0L1 1L1 0"/></g>`,
		`<g id="edges"><path d="M0 0A1 2 0 0 1 3 3Z"/></g>`,
		`<g id="edges"><path d="M0 0L1 1L1 0M2 2L3 3L3 2Z"/></g>`,
		`<g id="edges"><path d="M0 0L1 1L1 0ZL2 2L2 0Z"/></g>`,
		`<g id="edges"><path fill-rule="evenodd" d="M0 0L1 1L1 0Z"/></g>`,
		`<g id="points" transform="translate(5 5)"><circle cx="1" cy="1" r="1"/></g>`,
		`<g id="points"><circle cx="1" cy="1" r="1" transform="scale(2)"/></g>`,
		`<g id="points"><rect width="2" height="2" rx="1" ry="0.5"/></g>`,
		`<g id="points"><circle cx="1" cy="1"/></g>`,
		`<g id="points"><g><circle cx="1" cy="1" r="1"/></g></g>`,
		`<circle cx="1" cy="1" r="1"/><g id="points"><circle cx="1" cy="1" r="1"/></g>`,
		``,
	} {
		_, err := parseMaster(strings.NewReader(fmt.Sprintf(`<svg viewBox="0 0 16 16">%s</svg>`, body)))
		if err == nil {
			t.Errorf("read without a word: %s", body)
		}
	}
}

// TestWriteMendsAndRemovesNothing: a changed file is written again and a missing one made; one that is not of the set
// is named and left alone. It writes a few files of the set, a copy among them: each goes through the same code.
func TestWriteMendsAndRemovesNothing(t *testing.T) {
	t.Parallel()
	root := t.TempDir()
	want := map[string]made{}
	all := files(theMasters(t))
	for _, n := range []string{
		"brand/favicon/favicon.svg", "brand/favicon/favicon.ico", "brand/icon/brigade-icon-32.png", "plugin/.claude-plugin/icon.png",
	} {
		if _, ok := all[n]; !ok {
			t.Fatalf("%s is not in the set", n)
		}
		want[n] = all[n]
	}
	const draft = "brand/mark/my-draft.png"
	put := []string{draft, "brand/README.md", "plugin/.claude-plugin/icon.png", "brand/favicon/favicon.svg", "brand/icon/brigade-icon-32.png"}
	for _, n := range put {
		full := filepath.Join(root, n)
		if err := os.MkdirAll(filepath.Dir(full), 0o700); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(full, []byte("not this"), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	if stale, err := check(root, want); err != nil || len(stale) != 5 {
		t.Fatalf("the check says %q, %v", stale, err)
	}
	changed, foreign, err := write(root, want)
	if err != nil || len(changed) != 4 || !slices.Equal(foreign, []string{draft}) {
		t.Fatalf("the write changed %q and names %q, %v", changed, foreign, err)
	}
	for _, n := range put[:2] {
		if raw, err := os.ReadFile(filepath.Join(root, n)); err != nil || string(raw) != "not this" {
			t.Errorf("%s is not as somebody left it: %q, %v", n, raw, err)
		}
	}
	if stale, err := check(root, want); err != nil || len(stale) != 1 {
		t.Errorf("after the write the check says %q, %v", stale, err)
	}
}
