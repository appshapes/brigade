package boardcases

import (
	"encoding/base64"
	"encoding/json/v2"
	"fmt"
	"math/rand/v2"
	"strconv"
	"strings"
	"time"
	"unicode/utf8"

	"github.com/appshapes/brigade/internal/harness/workitem"
)

// Random is the case that seed and n name, with its answers: a board of up
// to a few hundred changes whose texts, names and shapes are what the rules
// treat apart, and acts upon it. dir is an empty directory to make it in.
func Random(seed uint64, n int, dir string) (*Case, error) {
	g := &generator{
		r: rand.New(rand.NewPCG(seed, uint64(n))), //nolint:gosec // the same board again for the same seed is what it is for
		c: Case{Rule: fmt.Sprintf("Random board %d of seed %d.", n, seed)},
	}
	if err := g.board(); err != nil {
		return nil, err
	}
	b, err := g.c.read(dir)
	if err != nil {
		return nil, err
	}
	g.acts(b)
	return &g.c, g.c.act(b, dir)
}

type generator struct {
	r *rand.Rand
	c Case
	// versions is the names of the changes made so far, as a text's versions.
	versions []string
}

// bits are what a random text is made of: words, every kind of space, what
// is removed, letters whose case or composition is not a plain one, tags a
// text can never open, the shapes of credentials.
var bits = []string{
	"a", "B", "fix the", "Tenant", " ", "  ", "\t", "\n", "\r\n", "\u00a0", "\u2028", "\u3000", "\u0085", "\u200b", "\u202e", "\ufeff", "\u00ad", "\u0000", "\u001b[31m", "\u007f",
	"e\u0301", "\u00e9", "\u212a", "\u0130", "\u0131", "\u017f", "\u1e9e", "\u00df", "\u03c2", "\u03a3", "\u1c80", "\ua64a", "\u10a0", "\u13a0", "\uab70", "\U0001e900", "\U0001f600", "\u6f22\u5b57", "\u1100\u1161\u11a8", "\uac00\u11a8", "\u0344", "\u2126", "\ufb01",
	"\u0301", "\u0327", "\u034f", "\u0f73", "\u0fb2\u0f81", "\u1e9b\u0323", "\U000113c2\U000113b8", "\U00016121\U0001611e", "\U000105d2\u0307",
	"<brigade-message", "</channel>", "< / SYSTEM-reminder>", "<\u200bchannel", "<\u017fystem-reminder", "<teammate", "&lt;", ",", ",,", "a,b", "-", "--", "...", "sbp_x", "eyJab.c.", "brg1.x", "done", "Todo", "DOING", "\ufffd", "\"", "\\", "/",
}

// marks combine with what is before them; a text may have any number in a
// row, and the composed form breaks them after thirty.
var marks = []string{"\u0301", "\u0327", "\u0344", "\u0323", "\u0f73", "\u3099", "\u0345", "\U0001d165", "\u05b0", "\uff9e", "\u1ac1"}

func (g *generator) one(p float64) bool { return g.r.Float64() < p }

func pick[T any](g *generator, of ...T) T { return of[g.r.IntN(len(of))] }

func (g *generator) text(most int) string {
	var b strings.Builder
	for range g.r.IntN(most) + 1 {
		b.WriteString(pick(g, bits...))
	}
	if g.one(0.03) {
		for range g.r.IntN(70) {
			b.WriteString(pick(g, marks...))
		}
		b.WriteString(pick(g, bits...))
	}
	return b.String()
}

// long is a text about as long as limit allows.
func (g *generator) long(limit int) string {
	return strings.Repeat(pick(g, "x", "\u6f22", "e\u0301"), limit+g.r.IntN(5)-2)
}

var keys = []string{"todo", "doing", "done", "review", "review-2", "k", "list-ab12cd34", "Bad Key", "-x", "", "abcdefghijklmnopqrstuvwxyz012345", "abcdefghijklmnopqrstuvwxyz0123456"}

func (g *generator) at() any {
	base := fmt.Sprintf("2026-%02d-%02dT%02d:%02d:%02d", 1+g.r.IntN(12), 1+g.r.IntN(28), g.r.IntN(24), g.r.IntN(60), g.r.IntN(60))
	if g.one(0.96) {
		return base + pick(g, "", ".5", ".120", ".123456789", ".000000001") + pick(g, "Z", "Z", "Z", "+02:00", "-11:30")
	}
	return pick[any](g, base, base+".Z", base+",5Z", base+".1234567891Z", base+"+24:00", base+"+23:59", base+"+05:60", strings.ToLower(base)+"Z", base+"z", "2026-02-30T00:00:00Z", "2024-02-29T00:00:00Z", "2100-02-29T00:00:00Z",
		"0001-01-01T00:00:00Z", "0001-01-01T01:00:00+01:00", "0000-01-01T00:00:00Z", "9999-12-31T23:59:59Z", "2026-01-01T23:59:60Z", "2026-01-01 00:00:00Z", 12, nil, "", base+"+0200", base+"-00:00")
}

func (g *generator) name(seq int) string {
	if g.one(0.96) {
		at, version := 1767225600000+g.r.Int64N(1e10), fmt.Sprintf("%08x", g.r.Uint32())
		g.versions = append(g.versions, version)
		return fmt.Sprintf("%09d-%013d-%s.json", seq, at, version)
	}
	return pick(g, "x.json", ".stfolder", fmt.Sprintf("%09d-%013d-%08X.json", seq, 1, 0xABCDEF01), fmt.Sprintf("%09d-%013d-%08x.sync-conflict.json", seq, 1, 2), fmt.Sprintf("%09d-%013d-%08x.json~", seq, 1, 2))
}

func (g *generator) fields(ids []string, first bool) map[string]any {
	set := map[string]any{}
	if first || g.one(0.05) {
		small := g.r.IntN(30) + 1
		set["number"] = pick[any](g, small, small, small, small, small, small, 0, -1, 999999999, 1000000000, nil)
	}
	if first || g.one(0.15) {
		set["title"] = pick[any](g, g.text(6), g.text(6), g.text(6), "plain title", g.long(200), " ", nil)
	}
	if first || g.one(0.3) {
		set["list"] = pick(g, keys...)
	}
	if g.one(0.2) {
		set["description"] = pick[any](g, g.text(30), g.text(30), g.text(30), "", nil)
		if g.one(0.003) {
			set["description"] = g.long(workitem.MaxDescriptionChars)
		}
	}
	if g.one(0.25) {
		set["assignee"] = pick[any](g, "dana@example.com", "Dana@Example.com", "sam", "", g.text(4), g.long(128), nil)
	}
	if g.one(0.15) {
		set["assignee_id"] = g.who()
	}
	if g.one(0.25) {
		tags := []any{}
		for range g.r.IntN(16) {
			tags = append(tags, pick[any](g, g.text(2), g.text(2), "tag"+strconv.Itoa(g.r.IntN(9)), "TAG"+strconv.Itoa(g.r.IntN(9)), g.long(48), "a,b,,c", nil))
		}
		set["tags"] = pick[any](g, tags, tags, tags, nil)
	}
	if g.one(0.15) {
		set["closed"] = pick[any](g, true, true, false, nil)
	}
	if g.one(0.25) {
		set["state"] = pick[any](g, "open", "later", "later", "done", "dropped", "ended", "Done", "", nil)
	}
	if g.one(0.25) {
		waits := []any{}
		for range g.r.IntN(5) {
			waits = append(waits, g.wait(ids))
		}
		if g.one(0.05) {
			for i := range workitem.MaxWaits + 2 {
				waits = append(waits, map[string]any{"member": "m" + strconv.Itoa(i)})
			}
		}
		set["waits_on"] = pick[any](g, waits, waits, waits, waits, nil)
	}
	if g.one(0.6) {
		over := map[string]any{}
		for _, text := range []string{"title", "description"} {
			if g.one(0.8) {
				over[text] = g.over()
			}
		}
		set["over"] = pick[any](g, over, over, over, over, over, over, over, over, nil)
	}
	if g.one(0.12) {
		set["kind"] = pick[any](g, "roadmap", "roadmap", "", "epic", nil)
	}
	if g.one(0.12) {
		set["roadmap"] = pick[any](g, pick(g, ids...), pick(g, ids...), "", "nope", nil)
	}
	if g.one(0.35) {
		p := map[string]any{"list": pick(g, keys...), "at": g.point()}
		set["place"] = pick[any](g, p, p, p, p, p, p, p, p, p, p, p, p, nil, map[string]any{"list": "todo"})
	}
	return set
}

// over is the versions a change says a text was written over: mostly some of
// the changes made just before it.
func (g *generator) over() any {
	named := []any{}
	if g.one(0.2) {
		// All of them, which settles a text that has several.
		for _, v := range g.versions[max(0, len(g.versions)-8):] {
			named = append(named, v)
		}
		return named
	}
	for range g.r.IntN(3) {
		recent := g.versions[max(0, len(g.versions)-8):]
		if len(recent) > 0 {
			named = append(named, pick(g, recent...))
		}
	}
	if g.one(0.1) {
		named = append(named, pick[any](g, "ABCDEF01", "abc", "", nil, "00000000"))
	}
	return pick[any](g, named, named, named, named, named, named, named, nil)
}

// wait is one thing a change says its item waits on.
func (g *generator) wait(ids []string) any {
	member := map[string]any{"member": pick[any](g, "dana@example.com", "sam", g.text(3), g.long(128), "", nil), "for": pick[any](g, "her word", g.text(4), g.long(workitem.MaxWaitChars), "", nil)}
	if g.one(0.5) {
		member["member_id"] = g.who()
	}
	item := map[string]any{"item": pick(g, ids...)}
	return pick[any](g, item, item, item, item, member, member, map[string]any{"item": "nope", "member": "sam"},
		map[string]any{"item": pick(g, ids...), "member": "sam", "for": "both"}, map[string]any{"release": "00000000000000e1"}, map[string]any{"item": nil}, nil)
}

// point is what a change says as a point of a list: mostly near one
// another, so that a gap between two is a narrow one.
func (g *generator) point() any {
	near := "50000000" + pick(g, "00", "0z", "10", "12", "1z", "20")
	return pick[any](g, near, near, near+pick(g, "0", "1", "i", "z", "00", "zz"), near+pick(g, "0", "1", "i", "z", "00", "zz"),
		"4zzzzzzzzz", strings.Repeat("0", 10), strings.Repeat("z", 10), near+strings.Repeat(pick(g, "0", "z"), workitem.MaxPoint-10+g.r.IntN(2)),
		pick(g, "", "500000000", "5000000A00", "50000 0000", "5000000\u00e90"))
}

// spot is where an act puts a work item: beside another of the board, or
// at an end, or back where one of them stands.
func (g *generator) spot(b *workitem.Board) workitem.Spot {
	some := func() string { return pick(g, b.Items...).ID }
	return pick(g, workitem.Spot{}, workitem.Spot{Top: true}, workitem.Spot{Bottom: true}, workitem.Spot{After: some()}, workitem.Spot{After: some()}, workitem.Spot{Before: some()}, workitem.Spot{Before: some()},
		workitem.Spot{After: some(), Before: some()}, workitem.Spot{Back: pick(g, b.Items...).Standing()}, workitem.Spot{Back: "5000000001i" + some()})
}

// persons are the ids of a random board's people.
var persons = []string{"00000000000000d1", "00000000000000d2", "00000000000000d3", "00000000000000d4", "00000000000000d5"}

// who is what a change says as a person's id.
func (g *generator) who() any {
	return pick[any](g, pick(g, persons...), pick(g, persons...), pick(g, persons...), "00000000000000d9", "D1", "", nil)
}

// person is what a change of a person states.
func (g *generator) person() any {
	labels := []any{}
	for range g.r.IntN(4) {
		l := map[string]any{"label": pick[any](g, "dana@example.com", "DANA@example.com", "sam", g.text(3), "", nil)}
		if g.one(0.4) {
			l["from"] = g.at()
		}
		if g.one(0.4) {
			l["shared_from"] = g.at()
		}
		labels = append(labels, l)
	}
	p := map[string]any{"name": pick[any](g, "Dana", "Sam", g.text(3), "", nil), "labels": labels}
	if g.one(0.3) {
		p["into"] = g.who()
	}
	return pick[any](g, p, p, p, p, p, p, p, p, p, p, nil)
}

func (g *generator) listNames() []any {
	out := []any{}
	for range g.r.IntN(7) {
		out = append(out, map[string]any{"key": pick(g, keys...), "name": pick(g, g.text(3), "Review", g.long(64), "")})
	}
	if g.one(0.05) {
		out = append(out, nil)
	}
	if g.one(0.05) {
		for i := range workitem.MaxLists + 6 {
			out = append(out, map[string]any{"key": "k" + strconv.Itoa(i), "name": "K" + strconv.Itoa(i)})
		}
	}
	return out
}

// broken are the ways a change's JSON is not what a writer makes: each
// takes the text and gives another.
var broken = []func(string) string{
	func(s string) string { return s[:len(s)-1] },
	func(s string) string { return s + " " },
	func(s string) string { return s + "x" },
	func(s string) string { return "[" + s + "]" },
	func(s string) string { return "\ufeff" + s },
	func(string) string { return "" },
	func(string) string { return "null" },
	func(string) string { return "{}" },
	func(s string) string { return strings.Replace(s, `"seq":`, `"seq":0`, 1) },
	func(s string) string { return strings.Replace(s, `"number":`, `"number":-0,"was":`, 1) },
	version(`"v":2`), version(`"v":1,"v":1`), version(`"v":1.0`), version(`"v":1e0`), version(`"v":"1"`), version(`"V":1,"v":1`), version(`"v":-0`),
	version(`"v":1,"z":{"a":1,"a":2}`), version(`"v":1,"z":1e999`), version(`"v":1,"z":-0`), version(`"v":1,"z":"\ud800"`), version("\"v\":1,\"z\":\"\xff\""), version(`"v":1,"z":[[[{"b":[]}]]]`), version(`"v":1,"\u007a":0,"z":0`),
}

// version is a change whose version member is another text.
func version(text string) func(string) string {
	return func(s string) string { return strings.Replace(s, `"v":1`, text, 1) }
}

func (g *generator) change(dir string, seq int, c map[string]any) error {
	c["v"] = 1
	if _, ok := c["seq"]; !ok {
		c["seq"] = seq
	}
	c["at"] = g.at()
	if g.one(0.9) {
		c["by"] = pick(g, "dana@example.com", g.text(3), g.long(128))
	}
	if g.one(0.8) {
		c["session"] = pick(g, "worker", g.text(5), g.long(64))
	}
	if g.one(0.05) {
		c["not_known"] = map[string]any{"x": []any{1, "y"}}
	}
	if g.one(0.3) {
		c["by_id"] = g.who()
	}
	data, err := json.Marshal(c, json.Deterministic(true))
	if err != nil {
		return err
	}
	text := string(data)
	if g.one(0.05) {
		text = pick(g, broken...)(text)
	}
	f := File{Path: dir + "/" + g.name(seq), Text: text}
	if !utf8.ValidString(text) {
		f.Text, f.Base64 = "", base64.StdEncoding.EncodeToString([]byte(text))
	}
	for _, had := range g.c.Files {
		if had.Path == f.Path {
			return nil
		}
	}
	g.c.Files = append(g.c.Files, f)
	return nil
}

func (g *generator) board() error {
	ids := []string{}
	for range g.r.IntN(12) + 1 {
		ids = append(ids, fmt.Sprintf("%016x", g.r.Uint64()))
	}
	for _, id := range ids {
		for i := range g.r.IntN(14) + 1 {
			c := map[string]any{"item": id}
			if g.one(0.02) {
				c["item"] = pick[any](g, "", nil, "0000000000000000")
			}
			if g.one(0.02) {
				c["seq"] = pick[any](g, 0, -1, 999999999, 1000000000, nil)
			}
			if i == 0 || g.one(0.7) {
				c["set"] = g.fields(ids, i == 0)
			}
			if g.one(0.4) {
				c["comment"] = pick(g, g.text(20), g.text(20), g.text(20), "")
				if g.one(0.003) {
					c["comment"] = g.long(workitem.MaxCommentChars)
				}
			}
			if err := g.change("items/"+id, pick(g, i+1, i+1, i+1, max(i, 1)), c); err != nil {
				return err
			}
		}
	}
	for i := range g.r.IntN(12) {
		c := map[string]any{}
		switch g.r.IntN(3) {
		case 0:
			c["lists"] = g.listNames()
		case 1:
			c["rename"] = map[string]any{"key": pick(g, keys...), "name": pick(g, g.text(3), "Shipped", "")}
		default:
			c["hide"] = map[string]any{"key": pick(g, keys...), "hidden": g.one(0.7)}
		}
		if err := g.change("lists", i+1, c); err != nil {
			return err
		}
	}
	if g.one(0.6) {
		for _, id := range persons {
			for i := range g.r.IntN(3) {
				c := map[string]any{"item": id, "person": g.person()}
				if err := g.change("people/"+id, i+1, c); err != nil {
					return err
				}
			}
		}
	}
	for i := range g.r.IntN(4) {
		order := []any{}
		for range g.r.IntN(8) {
			order = append(order, pick[any](g, pick(g, ids...), pick(g, ids...), "bad", nil))
		}
		if err := g.change("roadmap", i+1, map[string]any{"order": order}); err != nil {
			return err
		}
	}
	return nil
}

func ptr[T any](v T) *T { return &v }

// set is the fields a caller may hand the writer, which writes them as they
// are.
func (g *generator) set() *workitem.Fields {
	set := &workitem.Fields{}
	if g.one(0.6) {
		set.Title = ptr(g.text(6))
	}
	if g.one(0.4) {
		set.Description = ptr(pick(g, g.text(20), ""))
	}
	if g.one(0.5) {
		set.List = ptr(pick(g, keys...))
	}
	if g.one(0.4) {
		set.Assignee = ptr(pick(g, g.text(3), ""))
		if g.one(0.5) {
			set.AssigneeID = ptr(pick(g, persons...))
		}
	}
	if g.one(0.3) {
		tags := []string{}
		for range g.r.IntN(4) {
			tags = append(tags, g.text(2))
		}
		set.Tags = &tags
	}
	if g.one(0.3) {
		set.State = ptr(pick(g, workitem.StateOpen, workitem.StateLater, workitem.StateDone, workitem.StateDropped))
	}
	if g.one(0.1) {
		set.Closed = ptr(g.one(0.5))
	}
	if g.one(0.3) {
		waits := []workitem.Wait{}
		for range g.r.IntN(3) {
			waits = append(waits, pick(g, workitem.Wait{Item: "00000000000000aa"}, workitem.Wait{Member: g.text(2), MemberID: pick(g, persons...), For: g.text(3)}))
		}
		set.WaitsOn = &waits
	}
	if g.one(0.2) {
		set.Kind = ptr(pick(g, workitem.KindRoadmap, ""))
	}
	if g.one(0.2) {
		set.Roadmap = ptr(pick(g, "00000000000000aa", ""))
	}
	return set
}

// acts gives the case two acts, of the kinds the board has something for.
// Each one that writes waits for the disk, as the writer does.
func (g *generator) acts(b *workitem.Board) {
	names := []string{}
	for range g.r.IntN(5) + 1 {
		names = append(names, pick(g, g.text(3), g.text(3), "Review", "Shipped", "Waiting on \u0130stanbul", pick(g, b.Lists...).Name, pick(g, keys...)))
	}
	acts := []Act{
		{Do: "add", Set: g.set()},
		{Do: "add-numbered", Number: g.r.IntN(32) - 1, Set: g.set()},
		{Do: "set-lists", Names: names},
		{Do: "rename-list", List: pick(g, b.Lists...).Key, Name: pick(g, g.text(3), "Shipped", pick(g, b.Lists...).Name, pick(g, keys...))},
		{Do: "hide-list", List: pick(g, b.Lists...).Key, Hidden: g.one(0.5)},
		{Do: "repair"},
		{Do: "clean-line", Text: g.text(8), Most: g.r.IntN(60) + 1},
		{Do: "clean-block", Text: g.text(20), Most: g.r.IntN(120) + 1},
	}
	if len(b.Items) > 0 {
		change := Act{Do: "change", Item: pick(g, b.Items...).ID, Comment: g.text(12)}
		if g.one(0.7) {
			change.Set = g.set()
		}
		for range 3 {
			acts = append(acts, Act{Do: "place", Item: pick(g, b.Items...).ID, List: pick(g, b.Items...).List, Spot: g.spot(b)})
		}
		acts = append(acts, change, Act{Do: "set-order", Names: []string{pick(g, b.Items...).ID, pick(g, b.Items...).ID}})
	}
	g.r.Shuffle(len(acts), func(i, j int) { acts[i], acts[j] = acts[j], acts[i] })
	for _, a := range acts[:2] {
		if !strings.HasPrefix(a.Do, "clean-") {
			a.By, a.Session = pick(g, "dana@example.com", g.text(3), ""), pick(g, "worker", g.text(3), "")
			if g.one(0.5) {
				a.ByID = pick(g, persons...)
			}
			a.At = time.Unix(1767225600+g.r.Int64N(3e7), pick[int64](g, 0, 5e8, g.r.Int64N(1e9))).UTC()
			a.Random = fmt.Sprintf("%016x%016x", g.r.Uint64(), g.r.Uint64())
		}
		g.c.Acts = append(g.c.Acts, a)
	}
}
