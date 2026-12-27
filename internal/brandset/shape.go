package brandset

import (
	"encoding/xml"
	"errors"
	"fmt"
	"io"
	"math"
	"slices"
	"strconv"
	"strings"
)

// point is a place in a drawing's own units, y down.
type point struct{ x, y float64 }

// curve is one cubic Bézier piece of an outline. A straight line is a curve whose handles lie on it.
type curve struct{ a, b, c, d point }

// outline is one closed contour.
type outline []curve

// role says what a shape is, and so which colour of a look it takes.
type role string

const (
	points role = "points" // the five points
	edges  role = "edges"  // the edges between them
	name   role = "name"   // the letters
)

// layer is the shapes of one role: as they stand in the master, for an SVG, and as outlines, for everything else.
type layer struct {
	role     role
	elements []string
	outlines []outline
	each     [][]outline // the outlines of each element apart
}

// master is one hand-drawn file of brand/masters.
type master struct {
	width, height float64
	layers        []layer
}

// element is any element of a master's file, with everything that is written in it.
type element struct {
	XMLName  xml.Name
	Attrs    []xml.Attr `xml:",any,attr"`
	Elements []element  `xml:",any"`
}

// said returns the attributes of an element that is one of a master's own, and refuses any other element, any other
// attribute and one that is needed and not there.
func (e element) said(needed, may string) (map[string]string, error) {
	has := map[string]string{}
	for _, a := range e.Attrs {
		if !slices.Contains(strings.Fields(needed+" "+may), a.Name.Local) {
			return nil, fmt.Errorf("a <%s> has %s=%q, which the reader does not know", e.XMLName.Local, a.Name.Local, a.Value)
		}
		has[a.Name.Local] = a.Value
	}
	for _, n := range strings.Fields(needed) {
		if has[n] == "" {
			return nil, fmt.Errorf("a <%s> has no %s", e.XMLName.Local, n)
		}
	}
	return has, nil
}

// parseMaster reads a master: groups named by their role, each of circles, rectangles and paths, with nothing
// transformed. It refuses what it does not know, so that no shape is left out of a picture, or drawn in another
// place, in silence. A group's `fill` is for whoever opens the master, and a look gives the colour.
func parseMaster(r io.Reader) (master, error) {
	var in element
	if err := xml.NewDecoder(r).Decode(&in); err != nil {
		return master{}, err
	}
	has, err := in.said("viewBox", "xmlns")
	if err != nil {
		return master{}, err
	}
	box, err := numbers(has["viewBox"])
	if err != nil {
		return master{}, err
	}
	if len(box) != 4 || box[0] != 0 || box[1] != 0 {
		return master{}, fmt.Errorf("the viewBox %q does not begin at 0 0", has["viewBox"])
	}
	m := master{width: box[2], height: box[3]}
	for _, g := range in.Elements {
		if g.XMLName.Local != "g" {
			return master{}, fmt.Errorf("a <%s> is in no group", g.XMLName.Local)
		}
		has, err := g.said("id", "fill")
		if err != nil {
			return master{}, err
		}
		l := layer{role: role(has["id"])}
		if l.role != points && l.role != edges && l.role != name {
			return master{}, fmt.Errorf("a group is named %q, not points, edges or name", l.role)
		}
		for _, s := range g.Elements {
			element, outs, err := s.shape()
			if err != nil {
				return master{}, err
			}
			l.elements = append(l.elements, element)
			l.outlines = append(l.outlines, outs...)
			l.each = append(l.each, outs)
		}
		m.layers = append(m.layers, l)
	}
	if len(m.layers) == 0 {
		return master{}, errors.New("no group of shapes")
	}
	return m, nil
}

// shape is an element of a group as the set's SVGs have it, and its outlines.
func (e element) shape() (string, []outline, error) {
	needed, known := map[string]string{"circle": "r", "rect": "width height", "path": "d"}[e.XMLName.Local]
	if !known || len(e.Elements) > 0 {
		return "", nil, fmt.Errorf("a <%s> is not a circle, a rect or a path with nothing in it", e.XMLName.Local)
	}
	has, err := e.said(needed, map[string]string{"circle": "cx cy", "rect": "x y rx"}[e.XMLName.Local])
	if err != nil {
		return "", nil, err
	}
	if e.XMLName.Local == "path" {
		outs, err := parsePath(has["d"])
		return fmt.Sprintf(`<path d="%s"/>`, has["d"]), outs, err
	}
	n := map[string]float64{}
	for k, v := range has {
		if n[k], err = strconv.ParseFloat(v, 64); err != nil {
			return "", nil, err
		}
	}
	if e.XMLName.Local == "circle" {
		return fmt.Sprintf(`<circle cx="%s" cy="%s" r="%s"/>`, num(n["cx"]), num(n["cy"]), num(n["r"])),
			[]outline{roundRect(n["cx"]-n["r"], n["cy"]-n["r"], 2*n["r"], 2*n["r"], n["r"])}, nil
	}
	round := ""
	if n["rx"] > 0 {
		round = fmt.Sprintf(` rx="%s"`, num(n["rx"]))
	}
	return fmt.Sprintf(`<rect x="%s" y="%s" width="%s" height="%s"%s/>`, num(n["x"]), num(n["y"]), num(n["width"]), num(n["height"]), round),
		[]outline{roundRect(n["x"], n["y"], n["width"], n["height"], n["rx"])}, nil
}

// settle puts a number on a grid of a billionth. An arm64 processor may do a multiplication and an addition in one
// step, with one rounding in place of two, so the last digits of a sum differ from those on amd64, and where a value
// lies half way between two pixels' values, or two printed numbers, those digits decide. Every number is settled
// before it is rounded or kept, and the set is the same, byte for byte, on both.
func settle(v float64) float64 { return math.Round(v*1e9) / 1e9 }

func settled(p point) point { return point{settle(p.x), settle(p.y)} }

// num writes a number with at most three decimals and nothing trailing.
func num(v float64) string {
	s := strconv.FormatFloat(settle(v), 'f', 3, 64)
	s = strings.TrimRight(strings.TrimRight(s, "0"), ".")
	if s == "-0" {
		return "0"
	}
	return s
}

func straight(a, b point) curve {
	return curve{a, settled(point{a.x + (b.x-a.x)/3, a.y + (b.y-a.y)/3}), settled(point{b.x + (a.x-b.x)/3, b.y + (a.y-b.y)/3}), b}
}

// roundRect is a rectangle with corners of radius r; a circle is one whose sides are twice its corner.
func roundRect(x, y, w, h, r float64) outline {
	if r <= 0 {
		a, b, c, d := point{x, y}, point{x + w, y}, point{x + w, y + h}, point{x, y + h}
		return outline{straight(a, b), straight(b, c), straight(c, d), straight(d, a)}
	}
	r = min(r, w/2, h/2)
	corners := []struct {
		cx, cy, from float64
	}{{x + w - r, y + r, -90}, {x + w - r, y + h - r, 0}, {x + r, y + h - r, 90}, {x + r, y + r, 180}}
	var o outline
	for _, c := range corners {
		piece := arcAround(point{c.cx, c.cy}, r, c.from*math.Pi/180, math.Pi/2)
		if n := len(o); n > 0 && far(o[n-1].d, piece[0].a) {
			o = append(o, straight(o[n-1].d, piece[0].a))
		}
		o = append(o, piece...)
	}
	return closed(o)
}

func far(a, b point) bool { return math.Hypot(a.x-b.x, a.y-b.y) > 1e-9 }

func closed(o outline) outline {
	if n := len(o); n > 0 && far(o[n-1].d, o[0].a) {
		o = append(o, straight(o[n-1].d, o[0].a))
	}
	return o
}

// arcAround is the arc of a circle that starts at an angle and turns by sweep, in pieces of at most 45 degrees.
func arcAround(centre point, r, from, sweep float64) outline {
	n := max(1, int(math.Ceil(math.Abs(sweep)/(math.Pi/4)-1e-9)))
	step := sweep / float64(n)
	k := 4.0 / 3 * math.Tan(step/4) * r
	at := func(t float64) (p, tangent point) {
		sin, cos := math.Sincos(t)
		return point{centre.x + r*cos, centre.y + r*sin}, point{-sin * k, cos * k}
	}
	var o outline
	for i := range n {
		a, ta := at(from + float64(i)*step)
		d, td := at(from + float64(i+1)*step)
		o = append(o, curve{settled(a), settled(point{a.x + ta.x, a.y + ta.y}), settled(point{d.x - td.x, d.y - td.y}), settled(d)})
	}
	return o
}

// arcBetween is an SVG path's `A r r 0 large sweep x y` for a circle.
func arcBetween(a, b point, r float64, large, sweep bool) outline {
	dx, dy := (b.x-a.x)/2, (b.y-a.y)/2
	half := math.Hypot(dx, dy)
	if half == 0 {
		return nil
	}
	r = max(r, half) // as SVG has it: a radius too small to reach is made just large enough
	h := math.Sqrt(max(0, r*r-half*half)) / half
	if large == sweep {
		h = -h
	}
	centre := point{(a.x+b.x)/2 - dy*h, (a.y+b.y)/2 + dx*h}
	from := math.Atan2(a.y-centre.y, a.x-centre.x)
	turn := math.Atan2(b.y-centre.y, b.x-centre.x) - from
	if sweep && turn < 0 {
		turn += 2 * math.Pi
	} else if !sweep && turn > 0 {
		turn -= 2 * math.Pi
	}
	return arcAround(centre, r, from, turn)
}

// parsePath reads the absolute commands the masters are written with: M L H V Q A Z.
func parsePath(d string) ([]outline, error) {
	var (
		outs []outline
		cur  outline
		at   point
		open bool // between an M and its Z
	)
	for d = strings.TrimSpace(d); d != ""; {
		command := d[0]
		end := strings.IndexAny(d[1:], "MLHVQAZ")
		rest := d[1:]
		if end >= 0 {
			rest = d[1 : end+1]
			d = d[end+1:]
		} else {
			d = ""
		}
		args, err := numbers(rest)
		if err != nil {
			return nil, err
		}
		want := map[byte]int{'M': 2, 'L': 2, 'H': 1, 'V': 1, 'Q': 4, 'A': 7, 'Z': 0}
		n, known := want[command]
		if !known || (n == 0 && len(args) != 0) || (n > 0 && (len(args) == 0 || len(args)%n != 0)) || (command == 'M' && len(args) != 2) {
			return nil, fmt.Errorf("the path command %q with %d numbers is not one the masters use", command, len(args))
		}
		if open == (command == 'M') {
			return nil, fmt.Errorf("the path command %q where a contour is open: %t; each is one M, its lines and one Z", command, open)
		}
		if command == 'Z' {
			outs, cur, open = append(outs, closed(cur)), nil, false
			continue
		}
		open = true
		for ; len(args) > 0; args = args[n:] {
			from := at
			switch command {
			case 'M':
				at = point{args[0], args[1]}
				continue
			case 'L':
				at = point{args[0], args[1]}
			case 'H':
				at.x = args[0]
			case 'V':
				at.y = args[0]
			case 'Q':
				q := point{args[0], args[1]}
				at = point{args[2], args[3]}
				cur = append(cur, curve{from, settled(point{from.x + 2*(q.x-from.x)/3, from.y + 2*(q.y-from.y)/3}),
					settled(point{at.x + 2*(q.x-at.x)/3, at.y + 2*(q.y-at.y)/3}), at})
				continue
			case 'A':
				if args[0] != args[1] || args[2] != 0 {
					return nil, errors.New("an arc is not of a circle")
				}
				at = point{args[5], args[6]}
				cur = append(cur, arcBetween(from, at, args[0], args[3] != 0, args[4] != 0)...)
				continue
			}
			cur = append(cur, straight(from, at))
		}
	}
	if open {
		return nil, errors.New("a path is not closed")
	}
	return outs, nil
}

func numbers(s string) ([]float64, error) {
	s = strings.ReplaceAll(strings.ReplaceAll(s, ",", " "), "-", " -")
	var out []float64
	for f := range strings.FieldsSeq(s) {
		v, err := strconv.ParseFloat(f, 64)
		if err != nil {
			return nil, err
		}
		out = append(out, v)
	}
	return out, nil
}
