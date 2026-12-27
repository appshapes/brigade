package brandset

import (
	"bytes"
	"fmt"
	"image"
	"image/color"
	"image/png"
	"math"
	"slices"
	"strings"
)

// look is the colours of a picture: one for each role.
type look map[role]color.NRGBA

// field is a filled rectangle behind the shapes, with corners of a radius.
type field struct {
	x, y, w, h, r float64
	fill          color.NRGBA
}

// placed is a master set into a picture: scaled, with its own 0 0 at x y.
type placed struct {
	m           master
	x, y, scale float64
	look        look
}

// picture is one drawing of the set in its own units: what the SVG, the PDF and the pixels are all written from.
type picture struct {
	width, height float64
	fields        []field
	placed        []placed
}

func hex(c color.NRGBA) string { return fmt.Sprintf("#%02x%02x%02x", c.R, c.G, c.B) }

// svg writes the picture with the masters' own elements in it.
func (p picture) svg() []byte {
	var b strings.Builder
	fmt.Fprintf(&b, `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 %s %s" role="img" aria-label="Brigade">`+"\n  <title>Brigade</title>\n", num(p.width), num(p.height))
	for _, f := range p.fields {
		at, round := "", ""
		if f.x != 0 || f.y != 0 {
			at = fmt.Sprintf(` x="%s" y="%s"`, num(f.x), num(f.y))
		}
		if f.r > 0 {
			round = fmt.Sprintf(` rx="%s"`, num(f.r))
		}
		fmt.Fprintf(&b, "  <rect%s width=\"%s\" height=\"%s\"%s fill=\"%s\"/>\n", at, num(f.w), num(f.h), round, hex(f.fill))
	}
	for _, m := range p.placed {
		var move []string
		if m.x != 0 || m.y != 0 {
			move = append(move, fmt.Sprintf("translate(%s %s)", num(m.x), num(m.y)))
		}
		if m.scale != 1 {
			move = append(move, "scale("+strings.TrimRight(fmt.Sprintf("%.5f", m.scale), "0")+")")
		}
		transform := ""
		if len(move) > 0 {
			transform = ` transform="` + strings.Join(move, " ") + `"`
		}
		for _, l := range m.m.layers {
			fmt.Fprintf(&b, "  <g fill=\"%s\"%s>\n", hex(m.look[l.role]), transform)
			for _, e := range l.elements {
				b.WriteString("    " + e + "\n")
			}
			b.WriteString("  </g>\n")
		}
	}
	b.WriteString("</svg>\n")
	return []byte(b.String())
}

// fills calls paint for every field and layer in order, its outlines in the picture's units.
func (p picture) fills(paint func([]outline, color.NRGBA)) {
	for _, f := range p.fields {
		paint([]outline{roundRect(f.x, f.y, f.w, f.h, f.r)}, f.fill)
	}
	for _, m := range p.placed {
		for _, l := range m.m.layers {
			paint(moved(l.outlines, m.x, m.y, m.scale), m.look[l.role])
		}
	}
}

func moved(outs []outline, x, y, scale float64) []outline {
	put := func(q point) point { return settled(point{x + q.x*scale, y + q.y*scale}) }
	all := make([]outline, 0, len(outs))
	for _, o := range outs {
		n := make(outline, 0, len(o))
		for _, c := range o {
			n = append(n, curve{put(c.a), put(c.b), put(c.c), put(c.d)})
		}
		all = append(all, n)
	}
	return all
}

// pixels draws the picture w pixels wide. What no shape covers stays clear.
func (p picture) pixels(w int) *image.NRGBA {
	scale := float64(w) / p.width
	h := int(math.Round(settle(p.height * scale)))
	img := image.NewNRGBA(image.Rect(0, 0, w, h))
	p.fills(func(outs []outline, c color.NRGBA) {
		for _, group := range apart(moved(outs, 0, 0, scale)) {
			box := around(group).Intersect(img.Rect)
			cover := coverage(moved(group, -float64(box.Min.X), -float64(box.Min.Y), 1), box.Dx(), box.Dy())
			for i, a := range cover {
				if a > 0 {
					over(img.Pix[img.PixOffset(box.Min.X+i%box.Dx(), box.Min.Y+i/box.Dx()):], c, a)
				}
			}
		}
	})
	return img
}

// around is the smallest box of whole pixels that holds the outlines: a curve stays between its handles.
func around(outs []outline) image.Rectangle {
	x0, y0, x1, y1 := math.Inf(1), math.Inf(1), math.Inf(-1), math.Inf(-1)
	for _, o := range outs {
		for _, c := range o {
			for _, q := range []point{c.a, c.b, c.c, c.d} {
				x0, y0, x1, y1 = min(x0, q.x), min(y0, q.y), max(x1, q.x), max(y1, q.y)
			}
		}
	}
	const hair = 1e-6 // a side that lies on a pixel's edge does not reach into the next pixel
	return image.Rect(int(math.Floor(x0+hair)), int(math.Floor(y0+hair)), int(math.Ceil(x1-hair)), int(math.Ceil(y1-hair)))
}

// apart parts outlines into groups whose boxes do not meet, so that each is drawn in its own box and a letter's
// hole stays with the letter.
func apart(outs []outline) [][]outline {
	var groups [][]outline
	for _, o := range outs {
		group := []outline{o}
		groups = slices.DeleteFunc(groups, func(g []outline) bool {
			meets := around(g).Overlaps(around(group))
			if meets {
				group = slices.Concat(g, group)
			}
			return meets
		})
		groups = append(groups, group)
	}
	return groups
}

// over lays a colour on the pixel at the head of pix, as a browser does it: on the values as they are stored.
func over(pix []uint8, c color.NRGBA, a float64) {
	under := float64(pix[3]) / 255 * (1 - a)
	out := a + under
	for i, top := range [3]uint8{c.R, c.G, c.B} {
		pix[i] = uint8(math.Round(settle((float64(top)*a + float64(pix[i])*under) / out)))
	}
	pix[3] = uint8(math.Round(settle(out * 255)))
}

// steps is the straight pieces a curve is drawn with: at 2,048 pixels the largest arc is off by a hundredth of one.
const steps = 48

// coverage is how much of each pixel the outlines cover, 0 to 1, measured as an area and not by samples.
func coverage(outs []outline, w, h int) []float64 {
	sums := make([]float64, (w+2)*h)
	for _, o := range outs {
		for _, c := range o {
			from := c.a
			for i := 1; i <= steps; i++ {
				t := float64(i) / steps
				u := 1 - t
				k0, k1, k2, k3 := u*u*u, 3*u*u*t, 3*u*t*t, t*t*t
				to := point{k0*c.a.x + k1*c.b.x + k2*c.c.x + k3*c.d.x, k0*c.a.y + k1*c.b.y + k2*c.c.y + k3*c.d.y}
				if i == steps {
					to = c.d
				}
				sweep(sums, w, h, from, to)
				from = to
			}
		}
	}
	cover := make([]float64, w*h)
	for y := range h {
		total := 0.0
		for x := range w {
			total += sums[y*(w+2)+x]
			cover[y*w+x] = settle(min(1, math.Abs(total)))
		}
	}
	return cover
}

// sweep adds one straight line to the running sums: each row holds, pixel by pixel, how much the cover changes there.
func sweep(sums []float64, w, h int, p, q point) {
	if p.y == q.y {
		return
	}
	sign := 1.0
	if p.y > q.y {
		sign, p, q = -1, q, p
	}
	slope := (q.x - p.x) / (q.y - p.y)
	for y := max(0, int(math.Floor(p.y))); y < h && float64(y) < q.y; y++ {
		top, bottom := max(p.y, float64(y)), min(q.y, float64(y+1))
		d := (bottom - top) * sign
		if d == 0 {
			continue
		}
		x0, x1 := p.x+(top-p.y)*slope, p.x+(bottom-p.y)*slope
		x0, x1 = min(x0, x1), max(x0, x1)
		x0, x1 = min(max(x0, 0), float64(w)), min(max(x1, 0), float64(w))
		row := sums[y*(w+2) : (y+1)*(w+2)]
		first := int(x0)
		if x1 <= float64(first+1) {
			// the line stays in one pixel
			mean := (x0+x1)/2 - float64(first)
			row[first] += d * (1 - mean)
			row[first+1] += d * mean
			continue
		}
		// the cover to the right of the line, up to each pixel's right side
		covered := func(x float64) float64 {
			switch {
			case x <= x0:
				return 0
			case x >= x1:
				return (x1-x0)/2 + (x - x1)
			}
			return (x - x0) * (x - x0) / 2 / (x1 - x0)
		}
		before, last := 0.0, 0.0
		for x := first; x <= w; x++ {
			area := covered(float64(x + 1))
			own := area - before // this pixel's cover, 0 to 1
			row[x] += d * (own - last)
			before, last = area, own
			if own >= 1-1e-15 && float64(x) >= x1 {
				break
			}
		}
	}
}

func encodePNG(img image.Image) ([]byte, error) {
	var b bytes.Buffer
	err := (&png.Encoder{CompressionLevel: png.BestCompression}).Encode(&b, img)
	return b.Bytes(), err
}

// encodeICO puts pictures of at most 255 pixels into one .ico, each as the plain bitmap that every reader knows.
func encodeICO(imgs []*image.NRGBA) []byte {
	var head, body []byte
	head = little(little(little(head, 2, 0), 2, 1), 2, len(imgs)) // an icon, and how many
	for _, img := range imgs {
		w, h := img.Rect.Dx(), img.Rect.Dy()
		maskRow := (w + 31) / 32 * 4
		size := w*h*4 + maskRow*h
		// width, height, no palette, one plane of 32 bits, the bitmap's length and where it begins
		for _, f := range [][2]int{{1, w}, {1, h}, {2, 0}, {2, 1}, {2, 32}, {4, 40 + size}, {4, 6 + 16*len(imgs) + len(body)}} {
			head = little(head, f[0], f[1])
		}
		// the bitmap's own header: twice the height, for the pixels and the mask below them
		for _, f := range [][2]int{{4, 40}, {4, w}, {4, 2 * h}, {2, 1}, {2, 32}, {4, 0}, {4, size}, {4, 0}, {4, 0}, {4, 0}, {4, 0}} {
			body = little(body, f[0], f[1])
		}
		for y := h - 1; y >= 0; y-- {
			for x := range w {
				c := img.NRGBAAt(x, y)
				body = append(body, c.B, c.G, c.R, c.A)
			}
		}
		for y := h - 1; y >= 0; y-- {
			row := make([]byte, maskRow)
			for x := range w {
				if img.NRGBAAt(x, y).A == 0 {
					row[x/8] |= 0x80 >> (x % 8)
				}
			}
			body = append(body, row...)
		}
	}
	return slices.Concat(head, body)
}

// little appends v in size bytes, the lowest first.
func little(b []byte, size, v int) []byte {
	for range size {
		b = append(b, byte(v&0xff))
		v >>= 8
	}
	return b
}

// pdf writes the picture on a page of its own size, one point a unit, as vectors.
func (p picture) pdf() []byte {
	var draw strings.Builder
	n := func(q point) string { return num(q.x) + " " + num(p.height-q.y) }
	p.fills(func(outs []outline, c color.NRGBA) {
		fmt.Fprintf(&draw, "%s %s %s rg\n", num(float64(c.R)/255), num(float64(c.G)/255), num(float64(c.B)/255))
		for _, o := range outs {
			for i, s := range o {
				if i == 0 {
					draw.WriteString(n(s.a) + " m\n")
				}
				if s == straight(s.a, s.d) {
					draw.WriteString(n(s.d) + " l\n")
				} else {
					draw.WriteString(n(s.b) + " " + n(s.c) + " " + n(s.d) + " c\n")
				}
			}
			draw.WriteString("h\n")
		}
		draw.WriteString("f\n")
	})
	var out bytes.Buffer
	out.WriteString("%PDF-1.4\n")
	objects := []string{
		"<< /Type /Catalog /Pages 2 0 R >>",
		"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
		fmt.Sprintf("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 %s %s] /Contents 4 0 R /Resources << >> >>", num(p.width), num(p.height)),
		fmt.Sprintf("<< /Length %d >>\nstream\n%sendstream", draw.Len(), draw.String()),
		"<< /Title (Brigade) >>",
	}
	var at []int
	for i, o := range objects {
		at = append(at, out.Len())
		fmt.Fprintf(&out, "%d 0 obj\n%s\nendobj\n", i+1, o)
	}
	start := out.Len()
	fmt.Fprintf(&out, "xref\n0 %d\n0000000000 65535 f \n", len(objects)+1)
	for _, a := range at {
		fmt.Fprintf(&out, "%010d 00000 n \n", a)
	}
	fmt.Fprintf(&out, "trailer\n<< /Size %d /Root 1 0 R /Info 5 0 R >>\nstartxref\n%d\n%%%%EOF\n", len(objects)+1, start)
	return out.Bytes()
}
