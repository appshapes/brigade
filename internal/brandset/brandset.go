// Package brandset makes every file of Brigade's logo from the seven masters
// in brand/masters (work item 621), and checks that none is stale.
//
// The mark is a B of five points and the edges between them; no edge touches
// a point. The masters are the only files drawn by hand: the mark, the same
// mark drawn again for 32, 24 and 16 pixels and for a tile of 32 and 16,
// where the large drawing's gaps would close, and the name in letters. Each
// is circles, rectangles and paths under two groups, `points` and `edges`
// (or one, `name`), so a look is a colour for each group and nothing else.
//
// A picture of the set is written once as numbers (files, below) and comes
// out as an SVG, a PDF or pixels from the same numbers. The pixels are drawn
// here, by the area each shape covers, so making the set needs Go alone: no
// browser, no typeface and no other tool, and it comes out the same on every
// machine.
//
// `make brand` writes the set, `make brand-check` and this package's test
// hold it.
package brandset

import (
	"bytes"
	"errors"
	"fmt"
	"image"
	"image/color"
	"image/draw"
	"image/png"
	"io/fs"
	"maps"
	"math"
	"os"
	"path"
	"path/filepath"
	"runtime"
	"slices"
	"strings"
	"sync"
)

// Dir is where the set lives, below the repository's root.
const Dir = "brand"

// The logo's colours.
var (
	blue  = color.NRGBA{0x13, 0x31, 0x5c, 0xff}
	amber = color.NRGBA{0xf2, 0xa3, 0x3c, 0xff}
	white = color.NRGBA{0xff, 0xff, 0xff, 0xff}
	black = color.NRGBA{0x00, 0x00, 0x00, 0xff}
)

func one(c color.NRGBA) look { return look{points: c, edges: c, name: c} }

// The looks, by the name a file carries.
var (
	onLight = look{points: amber, edges: blue, name: blue}
	onDark  = look{points: amber, edges: white, name: white}
	looks   = []struct {
		name string
		look look
	}{{"on-light", onLight}, {"on-dark", onDark}, {"blue", one(blue)}, {"black", one(black)}, {"white", one(white)}}
)

// The proportions of the set, as parts of the mark's box of 64 or of a tile's side.
const (
	tileCorner  = 0.22 // a tile's corner
	tileMark    = 0.68 // the mark's box in a tile
	slackMark   = 0.74 // Slack's app icon, which is mostly seen small
	insideMark  = 0.60 // where a circle may be cut out: a phone's mask, an avatar
	nameBeside  = 0.37 // the letters beside the mark
	nameBelow   = 0.30 // the letters below it
	besideSpace = 16.0
	belowSpace  = 14.0
)

// smallTile is the largest tile drawn from the masters of a small tile.
const smallTile = 64

type masters map[string]master

func readMasters(root string) (masters, error) {
	all := masters{}
	for _, n := range []string{"mark", "mark-32", "mark-24", "mark-16", "tile-32", "tile-16", "name"} {
		raw, err := os.ReadFile(filepath.Join(root, Dir, "masters", n+".svg"))
		if err != nil {
			return nil, err
		}
		m, err := parseMaster(bytes.NewReader(raw))
		if err != nil {
			return nil, fmt.Errorf("%s/masters/%s.svg: %w", Dir, n, err)
		}
		all[n] = m
	}
	return all, nil
}

// bounds is the smallest box around everything a master draws.
func (m master) bounds() (x0, y0, x1, y1 float64) {
	x0, y0, x1, y1 = math.Inf(1), math.Inf(1), math.Inf(-1), math.Inf(-1)
	for _, l := range m.layers {
		for _, o := range l.outlines {
			for _, c := range o {
				for i := range 33 {
					t := float64(i) / 32
					u := 1 - t
					x := u*u*u*c.a.x + 3*u*u*t*c.b.x + 3*u*t*t*c.c.x + t*t*t*c.d.x
					y := u*u*u*c.a.y + 3*u*u*t*c.b.y + 3*u*t*t*c.c.y + t*t*t*c.d.y
					x0, y0, x1, y1 = min(x0, x), min(y0, y), max(x1, x), max(y1, y)
				}
			}
		}
	}
	return round3(x0), round3(y0), round3(x1), round3(y1)
}

func round3(v float64) float64 { return math.Round(settle(v*1000)) / 1000 }

// alone is the mark by itself in its own box, from the master made for that many pixels.
func (a masters) alone(px int, l look) picture {
	m := a["mark"]
	switch {
	case px <= 20:
		m = a["mark-16"]
	case px <= 24:
		m = a["mark-24"]
	case px <= 32:
		m = a["mark-32"]
	}
	return picture{width: m.width, height: m.height, placed: []placed{{m, 0, 0, 1, l}}}
}

func (a masters) letters(l look) picture {
	m := a["name"]
	return picture{width: m.width, height: m.height, placed: []placed{{m, 0, 0, 1, l}}}
}

// beside is the mark with the name at its right, the capital's middle on the mark's.
func (a masters) beside(l look) picture {
	m, n := a["mark"], a["name"]
	x0, y0, x1, y1 := m.bounds()
	_, top, _, _ := n.bounds()
	capital := 100 * nameBeside
	up := round3((y1-y0-capital)/2 - (n.capitalTop()-top)*nameBeside)
	left := round3(x1 - x0 + besideSpace)
	return picture{
		width: round3(left + n.width*nameBeside), height: round3(max(y1-y0, up+n.height*nameBeside)),
		placed: []placed{{m, -x0, -y0, 1, l}, {n, left, up, nameBeside, l}},
	}
}

// below is the mark with the name under it, both on one middle line.
func (a masters) below(l look) picture {
	m, n := a["mark"], a["name"]
	x0, y0, x1, y1 := m.bounds()
	w := round3(n.width * nameBelow)
	return picture{
		width: w, height: round3(y1 - y0 + belowSpace + n.height*nameBelow),
		placed: []placed{{m, round3((w-(x1-x0))/2 - x0), -y0, 1, l}, {n, 0, round3(y1 - y0 + belowSpace), nameBelow, l}},
	}
}

// capitalTop is where the capital of the name begins: the letters d and i reach a little higher.
func (m master) capitalTop() float64 {
	top := math.Inf(1)
	for _, c := range m.layers[0].each[0][0] {
		top = min(top, c.a.y)
	}
	return top
}

// tile is the mark on the blue, for that many pixels: corner is the tile's corner and size the mark's box, both as
// parts of the side.
func (a masters) tile(px int, corner, size float64) picture {
	if size == tileMark && px <= smallTile {
		m := a["tile-32"]
		if px <= 24 {
			m = a["tile-16"]
		}
		return picture{
			width: m.width, height: m.height,
			fields: []field{{0, 0, m.width, m.height, round3(m.width * corner), blue}},
			placed: []placed{{m, 0, 0, 1, onDark}},
		}
	}
	return on(a["mark"], a["mark"].width, corner, size)
}

// forSmall is a tile for a place that takes a large picture and shows it small, where the gaps of the large drawing
// close: it is the drawing of a small tile at any size.
func (a masters) forSmall(corner, size float64) picture {
	return on(a["tile-32"], a["tile-32"].width, corner, size/tileMark)
}

// on sets a mark in the middle of a blue square.
func on(m master, side, corner, size float64) picture {
	x0, y0, x1, y1 := m.bounds()
	return picture{
		width: side, height: side,
		fields: []field{{0, 0, side, side, round3(side * corner), blue}},
		placed: []placed{{m, round3(side/2 - (x0+x1)/2*size), round3(side/2 - (y0+y1)/2*size), size, onDark}},
	}
}

// card is the mark and the name on a blue ground of w by h, the two together wide.
func (a masters) card(w, h, wide float64) picture {
	in := a.beside(onDark)
	scale := round3(wide / in.width)
	left, up := (w-in.width*scale)/2, (h-in.height*scale)/2
	p := picture{width: w, height: h, fields: []field{{0, 0, w, h, 0, blue}}}
	for _, m := range in.placed {
		p.placed = append(p.placed, placed{m.m, round3(left + m.x*scale), round3(up + m.y*scale), m.scale * scale, m.look})
	}
	return p
}

// space shows the room the logo keeps: a quarter of the mark's height on each side.
func (a masters) space() picture {
	in := a.beside(onLight)
	_, y0, _, y1 := a["mark"].bounds()
	room := round3((y1 - y0) / 4)
	pale, zone := color.NRGBA{0xfb, 0xfc, 0xfd, 0xff}, color.NRGBA{0xfb, 0xe3, 0xc4, 0xff}
	p := picture{width: round3(in.width + 4*room), height: round3(in.height + 4*room)}
	p.fields = []field{
		{0, 0, p.width, p.height, 0, pale},
		{room, room, round3(in.width + 2*room), round3(in.height + 2*room), 0, zone},
		{2 * room, 2 * room, in.width, in.height, 0, pale},
	}
	for _, m := range in.placed {
		m.x, m.y = round3(m.x+2*room), round3(m.y+2*room)
		p.placed = append(p.placed, m)
	}
	return p
}

// made is one file of the set, not yet drawn: its bytes, or the pixels a PNG holds.
type made struct {
	bytes  func() []byte
	pixels func() *image.NRGBA
}

// copies is where a file of the set stands a second time, by its path from the repository's root.
var copies = map[string]string{
	"plugin/.claude-plugin/icon.png": "icon/brigade-icon-for-small-1024.png", // the release-notes email shows it at 40 pixels
}

// files is everything that is made, by its path from the repository's root: the set, but for the masters and the
// usage page, and the copies.
func files(a masters) map[string]made {
	set := theSet(a)
	out := map[string]made{}
	for n, m := range set {
		out[path.Join(Dir, n)] = m
	}
	for to, n := range copies {
		out[to] = set[n]
	}
	return out
}

// theSet is the files of brand/ by their path in it.
func theSet(a masters) map[string]made {
	out := map[string]made{}
	pixels := func(name string, p picture, w int) {
		out[name] = made{pixels: func() *image.NRGBA { return p.pixels(w) }}
	}
	for _, k := range looks {
		out["mark/brigade-mark-"+k.name+".svg"] = made{bytes: a.alone(64, k.look).svg}
		out["mark/brigade-mark-"+k.name+".pdf"] = made{bytes: a.alone(64, k.look).pdf}
		for _, px := range []int{16, 24, 32} {
			out[fmt.Sprintf("mark/brigade-mark-%s-%d.svg", k.name, px)] = made{bytes: a.alone(px, k.look).svg}
		}
		for _, px := range []int{16, 24, 32, 48, 64, 128, 256, 512, 1024, 2048} {
			pixels(fmt.Sprintf("mark/brigade-mark-%s-%d.png", k.name, px), a.alone(px, k.look), px)
		}
		for form, p := range map[string]picture{"name": a.letters(k.look), "side-by-side": a.beside(k.look), "stacked": a.below(k.look)} {
			out[form+"/brigade-"+form+"-"+k.name+".svg"] = made{bytes: p.svg}
			out[form+"/brigade-"+form+"-"+k.name+".pdf"] = made{bytes: p.pdf}
			for _, w := range []int{400, 800, 1600} {
				pixels(fmt.Sprintf("%s/brigade-%s-%s-%d.png", form, form, k.name, w), p, w)
			}
		}
	}

	out["icon/brigade-icon-16.svg"] = made{bytes: a.tile(16, tileCorner, tileMark).svg}
	out["icon/brigade-icon-32.svg"] = made{bytes: a.tile(32, tileCorner, tileMark).svg}
	out["icon/brigade-icon.svg"] = made{bytes: a.tile(1024, tileCorner, tileMark).svg}
	out["icon/brigade-icon.pdf"] = made{bytes: a.tile(1024, tileCorner, tileMark).pdf}
	out["icon/brigade-icon-square.svg"] = made{bytes: a.tile(1024, 0, tileMark).svg}
	for _, px := range []int{16, 32, 48, 64, 128, 256, 512, 1024} {
		pixels(fmt.Sprintf("icon/brigade-icon-%d.png", px), a.tile(px, tileCorner, tileMark), px)
	}
	pixels("icon/brigade-icon-for-small-1024.png", a.forSmall(tileCorner, tileMark), 1024)
	pixels("icon/brigade-icon-square-512.png", a.tile(512, 0, tileMark), 512)
	pixels("icon/brigade-icon-square-1024.png", a.tile(1024, 0, tileMark), 1024)

	out["favicon/favicon.svg"] = made{bytes: a.tile(16, tileCorner, tileMark).svg}
	out["favicon/favicon.ico"] = made{bytes: func() []byte {
		var sizes []*image.NRGBA
		for _, px := range []int{16, 32, 48} {
			sizes = append(sizes, a.tile(px, tileCorner, tileMark).pixels(px))
		}
		return encodeICO(sizes)
	}}
	pixels("favicon/favicon-16.png", a.tile(16, tileCorner, tileMark), 16)
	pixels("favicon/favicon-32.png", a.tile(32, tileCorner, tileMark), 32)
	pixels("favicon/favicon-96.png", a.forSmall(tileCorner, tileMark), 96)
	pixels("favicon/apple-touch-icon.png", a.tile(180, 0, tileMark), 180)
	pixels("favicon/icon-192.png", a.tile(192, tileCorner, tileMark), 192)
	pixels("favicon/icon-512.png", a.tile(512, tileCorner, tileMark), 512)
	pixels("favicon/icon-maskable-192.png", a.tile(192, 0, insideMark), 192)
	pixels("favicon/icon-maskable-512.png", a.tile(512, 0, insideMark), 512)

	pixels("slack/slack-app-icon-512.png", a.forSmall(0, slackMark), 512)
	pixels("slack/slack-app-icon-1024.png", a.forSmall(0, slackMark), 1024)
	pixels("slack/slack-emoji-128.png", on(a["tile-32"], 32, 0.2, 1.25), 128)

	pixels("social/share-card-1200x630.png", a.card(1200, 630, 680), 1200)
	pixels("social/github-social-preview-1280x640.png", a.card(1280, 640, 720), 1280)
	pixels("social/avatar-1024.png", a.forSmall(0, insideMark), 1024)

	out["usage/space.svg"] = made{bytes: a.space().svg}
	return out
}

// byHand is what lives in brand/ and is not made here.
func byHand(name string) bool { return name == "README.md" || strings.HasPrefix(name, "masters/") }

// Write makes the set and its copies under root, and returns the paths it changed. It removes nothing: a file in
// brand/ that is not of the set may be somebody's only copy, so it returns those too, for a person to see to.
func Write(root string) (changed, foreign []string, err error) {
	a, err := readMasters(root)
	if err != nil {
		return nil, nil, err
	}
	return write(root, files(a))
}

func write(root string, want map[string]made) (changed, foreign []string, err error) {
	stale, err := compare(root, want)
	if err != nil {
		return nil, nil, err
	}
	for _, s := range stale {
		if s.foreign {
			foreign = append(foreign, s.path)
		} else {
			changed = append(changed, s.path)
		}
	}
	return changed, foreign, together(len(stale), func(i int) error {
		if stale[i].foreign {
			return nil
		}
		return stale[i].write(filepath.Join(root, filepath.FromSlash(stale[i].path)))
	})
}

// together does n things that do not depend on each other, one on each processor, and returns every error.
func together(n int, do func(int) error) error {
	failed := make([]error, n)
	turns := make(chan struct{}, runtime.GOMAXPROCS(0))
	var all sync.WaitGroup
	for i := range n {
		all.Go(func() {
			turns <- struct{}{}
			defer func() { <-turns }()
			failed[i] = do(i)
		})
	}
	all.Wait()
	return errors.Join(failed...)
}

func (s staleFile) write(full string) error {
	raw := s.bytes
	if s.pixels != nil {
		var err error
		if raw, err = encodePNG(s.pixels); err != nil {
			return err
		}
	}
	if err := os.MkdirAll(filepath.Dir(full), 0o755); err != nil { //nolint:gosec // committed pictures, for everyone
		return err
	}
	return os.WriteFile(full, raw, 0o644) //nolint:gosec // as above
}

// Check returns, in words, every file of the set that is not what the masters make.
func Check(root string) ([]string, error) {
	a, err := readMasters(root)
	if err != nil {
		return nil, err
	}
	return check(root, files(a))
}

func check(root string, want map[string]made) ([]string, error) {
	stale, err := compare(root, want)
	var said []string
	for _, s := range stale {
		said = append(said, s.path+": "+s.why)
	}
	return said, err
}

// staleFile is a file that is not as the masters make it, with what it should hold.
type staleFile struct {
	path, why string
	foreign   bool // in brand/, and not made here
	bytes     []byte
	pixels    *image.NRGBA
}

// compare draws the files, several at a time, and holds each against the one on disk.
func compare(root string, want map[string]made) ([]staleFile, error) {
	names := slices.Sorted(maps.Keys(want))
	found := make([]*staleFile, len(names))
	if err := together(len(names), func(i int) (err error) {
		found[i], err = want[names[i]].held(root, names[i])
		return err
	}); err != nil {
		return nil, err
	}
	var stale []staleFile
	for _, f := range found {
		if f != nil {
			stale = append(stale, *f)
		}
	}
	err := filepath.WalkDir(filepath.Join(root, Dir), func(full string, d fs.DirEntry, err error) error {
		if err != nil || d.IsDir() {
			return err
		}
		rel, err := filepath.Rel(root, full)
		if err != nil {
			return err
		}
		n := filepath.ToSlash(rel)
		if _, ok := want[n]; !ok && !byHand(strings.TrimPrefix(n, Dir+"/")) && d.Name() != ".DS_Store" {
			stale = append(stale, staleFile{path: n, why: "not a file of the set", foreign: true})
		}
		return nil
	})
	return stale, err
}

// held returns nil when the file on disk is what is made here. A PNG is compared by its pixels, because another Go
// release may pack the same pixels in other bytes; an SVG, a PDF and an .ico are written here with nothing packed.
func (m made) held(root, n string) (*staleFile, error) {
	s := &staleFile{path: n, why: "not what the masters make"}
	if m.bytes != nil {
		s.bytes = m.bytes()
	} else {
		s.pixels = m.pixels()
	}
	have, err := os.ReadFile(filepath.Join(root, filepath.FromSlash(n)))
	if errors.Is(err, fs.ErrNotExist) {
		s.why = "missing"
		return s, nil
	}
	if err != nil {
		return nil, err
	}
	if s.pixels != nil {
		img, err := decode(have)
		if err == nil && img.Rect == s.pixels.Rect && bytes.Equal(img.Pix, s.pixels.Pix) {
			return nil, nil
		}
		return s, nil
	}
	if bytes.Equal(have, s.bytes) {
		return nil, nil
	}
	return s, nil
}

func decode(raw []byte) (*image.NRGBA, error) {
	img, err := png.Decode(bytes.NewReader(raw))
	if err != nil {
		return nil, err
	}
	out, ok := img.(*image.NRGBA)
	if !ok {
		out = image.NewNRGBA(img.Bounds())
		draw.Draw(out, out.Rect, img, img.Bounds().Min, draw.Src)
	}
	return out, nil
}
