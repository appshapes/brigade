package boardcases

import (
	"encoding/base64"
	"encoding/json/v2"
	"fmt"
	"math/rand/v2"
	"slices"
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

		questions: map[string]string{},
	}
	if err := g.board(); err != nil {
		return nil, err
	}
	// Which of the files came last is nothing the others are read by.
	files := g.c.Files
	g.r.Shuffle(len(files), func(i, j int) { files[i], files[j] = files[j], files[i] })
	g.c.Before = len(files) - g.r.IntN(len(files)/4+2)
	first, _, err := g.c.readMemory()
	if err != nil {
		return nil, err
	}
	if err := g.asks(first); err != nil {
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
	// projects, requirements and releases are the ids of the board's.
	projects, requirements, releases []string
	// versions is the names of the changes made so far, as a text's versions.
	versions []string
	// marked is those of them that said something of the requirement at hand.
	marked []string
	// questions is the last question that each directory got.
	questions map[string]string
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
		set["tags"] = g.tags()
	}
	if g.one(0.2) {
		set["urgent"] = pick[any](g, true, true, true, false, nil)
	}
	if g.one(0.15) {
		set["elsewhere"] = g.elsewhere()
	}
	if g.one(0.15) {
		set["goes_to"] = pick[any](g, map[string]any{}, map[string]any{"board": pick(g, "Ferry app", "", g.text(3), g.long(200)), "board_id": g.idThere()}, map[string]any{"board": "Quays"}, nil)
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
	g.overs(set, "title", "description", "next")
	if g.one(0.12) {
		set["kind"] = pick[any](g, "roadmap", "roadmap", "", "epic", nil)
	}
	if g.one(0.12) {
		set["roadmap"] = pick[any](g, pick(g, ids...), pick(g, ids...), "", "nope", nil)
	}
	if g.one(0.15) {
		set["project"] = pick[any](g, pick(g, g.projects...), pick(g, g.projects...), "", "nope", nil)
	}
	for _, links := range []string{"serves", "breaks"} {
		if g.one(0.15) {
			set[links] = g.links(g.requirements, workitem.MaxLinks)
		}
	}
	if g.one(0.2) {
		set["releases"] = g.links(g.releases, workitem.MaxReleasesNamed)
	}
	if g.one(0.35) {
		p := map[string]any{"list": pick(g, keys...), "at": g.point()}
		set["place"] = pick[any](g, p, p, p, p, p, p, p, p, p, p, p, p, nil, map[string]any{"list": "todo"})
	}
	return set
}

// changesOf is the versions of the item's changes so far.
func (g *generator) changesOf(id string) []string { return g.changesIn(workitem.ItemsDir + "/" + id) }

func (g *generator) changesIn(dir string) []string {
	var out []string
	for _, f := range g.c.Files {
		if name, ok := strings.CutPrefix(f.Path, dir+"/"); ok {
			if parts := strings.Split(strings.TrimSuffix(name, ".json"), "-"); len(parts) == 3 {
				out = append(out, parts[2])
			}
		}
	}
	return out
}

// overs gives a change what it says of the versions of its texts.
func (g *generator) overs(set map[string]any, texts ...string) {
	if !g.one(0.6) {
		return
	}
	over := map[string]any{}
	for _, text := range texts {
		if g.one(0.8) {
			over[text] = g.over()
		}
	}
	set["over"] = pick[any](g, over, over, over, over, over, over, over, over, nil)
}

// links is what a change says of the requirements, or the releases, its item
// names.
func (g *generator) links(all []string, most int) any {
	some := func() any {
		ids := []any{}
		for range g.r.IntN(4) {
			ids = append(ids, pick[any](g, pick(g, all...), pick(g, all...), pick(g, all...), "nope", nil))
		}
		if g.one(0.05) {
			for i := range most + 2 {
				ids = append(ids, fmt.Sprintf("%016x", i))
			}
		}
		return pick[any](g, ids, ids, ids, ids, nil)
	}
	links := map[string]any{}
	if g.one(0.8) {
		links["add"] = some()
	}
	if g.one(0.4) {
		links["drop"] = some()
	}
	if g.one(0.02) {
		return pick[any](g, []any{}, "x")
	}
	return pick[any](g, links, links, links, links, links, links, nil)
}

// project is what a change of a project states.
func (g *generator) project(first bool) any {
	set := map[string]any{}
	if first || g.one(0.2) {
		set["name"] = pick[any](g, "Brigade", "brigade", "Cavalry", g.text(3), g.long(workitem.MaxProjectNameChars), " ", nil)
	}
	for _, text := range []string{"text", "out_of_scope"} {
		if g.one(0.5) {
			set[text] = pick[any](g, g.text(20), g.text(20), "the same", "", nil)
		}
	}
	if g.one(0.003) {
		set["text"] = g.long(workitem.MaxProjectTextChars)
	}
	if g.one(0.15) {
		set["dropped"] = pick[any](g, true, true, false, nil)
	}
	g.overs(set, "text", "out_of_scope")
	return pick[any](g, set, set, set, set, set, set, set, set, set, set, set, nil)
}

// release is what a change of a release states.
func (g *generator) release(items []string, first bool) any {
	set := map[string]any{}
	if first || g.one(0.05) {
		set["project"] = pick[any](g, pick(g, g.projects...), pick(g, g.projects...), pick(g, g.projects...), "", "nope", nil)
	}
	if g.one(0.3) {
		set["line"] = pick[any](g, "server", "Server", "", g.text(2), g.long(workitem.MaxReleaseChars), nil)
	}
	if first || g.one(0.1) {
		set["name"] = pick[any](g, "1.0", "1.1", "2.0", g.text(2), g.long(workitem.MaxReleaseChars), " ", nil)
	}
	if g.one(0.5) {
		set["published"] = pick[any](g, "2026-02-01", "2026-06-01", "2026-06-01T12:00:00Z", "2027-01-01", "2026-06-01T12:00:00+02:00", "2026-06-01T12:00:00.5Z", "2026-6-1", "", nil)
	}
	if g.one(0.6) {
		carried := map[string]any{}
		for _, id := range items {
			if recent := g.versions[max(0, len(g.versions)-120):]; g.one(0.4) && len(recent) > 0 {
				carried[id] = pick[any](g, pick(g, recent...), pick(g, recent...), pick(g, recent...), pick(g, recent...), "nope", nil)
			}
		}
		if g.one(0.1) {
			carried["nope"] = "00000001"
		}
		set["carried"] = pick[any](g, carried, carried, carried, carried, carried, nil)
	}
	if g.one(0.3) {
		set["without"] = pick[any](g, []any{pick(g, items...), pick(g, items...)}, []any{pick(g, items...), "nope", nil}, nil)
	}
	if g.one(0.12) {
		set["dropped"] = pick[any](g, true, true, false, nil)
	}
	if g.one(0.3) {
		set["notes"] = pick[any](g, g.text(20), g.text(20), "the same", "", nil)
	}
	if g.one(0.003) {
		set["notes"] = g.long(workitem.MaxNotesChars)
	}
	g.overs(set, "notes")
	return pick[any](g, set, set, set, set, set, set, set, set, set, nil)
}

var labels = []string{"R1", "R1", "r1", "R2", "R3", "R17", "R017", "R1234567890", "AUTH-3", "R", "R 1"}

// requirement is what a change of a requirement states.
func (g *generator) requirement(first bool) any {
	set := map[string]any{}
	if first || g.one(0.05) {
		set["project"] = pick[any](g, pick(g, g.projects...), pick(g, g.projects...), pick(g, g.projects...), pick(g, g.projects...), "", "nope", nil)
	}
	if first || g.one(0.2) {
		set["label"] = pick[any](g, pick(g, labels...), pick(g, labels...), pick(g, labels...), g.text(2), g.long(workitem.MaxLabelChars), nil)
	}
	if first || g.one(0.3) {
		set["title"] = pick[any](g, g.text(6), g.text(6), "the same", g.long(workitem.MaxTitleChars), " ", nil)
	}
	if g.one(0.4) {
		set["text"] = pick[any](g, g.text(20), g.text(20), "the same", "", nil)
	}
	if g.one(0.003) {
		set["text"] = g.long(workitem.MaxRequirementTextChars)
	}
	if g.one(0.3) {
		set["heading"] = pick[any](g, "Messaging", g.text(4), g.long(workitem.MaxHeadingChars), "", nil)
	}
	if g.one(0.5) {
		set["place"] = pick[any](g, g.point(), g.point(), g.point(), nil)
	}
	if g.one(0.15) {
		set["replaces"] = pick[any](g, pick(g, g.requirements...), "", "nope", nil)
	}
	if g.one(0.3) {
		set["wording"] = pick[any](g, true, true, false, nil)
	}
	g.overs(set, "title", "text")
	return pick[any](g, set, set, set, set, set, set, set, set, set, set, set, nil)
}

// mark is what somebody says of a requirement, with how some of the board's
// items stood.
func (g *generator) mark(items []string) any {
	mark := map[string]any{"is": pick[any](g, workitem.MarkHolds, workitem.MarkHolds, workitem.MarkHolds, workitem.MarkInPart, workitem.MarkInPart, workitem.MarkNot, workitem.MarkNot, workitem.MarkSame, workitem.MarkSame, workitem.MarkTakenBack, workitem.MarkTakenBack, workitem.MarkDropped, "maybe", nil)}
	for _, text := range []string{"does", "does_not"} {
		if g.one(0.3) {
			mark[text] = pick[any](g, g.text(10), g.text(10), "", nil)
		}
	}
	if g.one(0.003) {
		mark["does"] = g.long(workitem.MaxMarkTextChars)
	}
	if g.one(0.7) {
		since := map[string]any{}
		if g.one(0.6) {
			since["date"] = pick[any](g, "2025-12-31", "2026-01-01", "2026-01-02", "2026-02-30", "0001-01-01", "today", nil)
		}
		if g.one(0.3) {
			since["before"] = pick[any](g, true, true, false, nil)
		}
		if g.one(0.35) {
			since["releases"] = pick[any](g, []any{pick(g, g.releases...)}, []any{pick(g, g.releases...), pick(g, g.releases...)}, []any{pick(g, items...), "nope", nil}, []any{}, nil)
		}
		mark["since"] = pick[any](g, since, since, since, since, since, nil)
	}
	if g.one(0.85) {
		mark["confirmed"] = pick[any](g, true, true, true, true, true, false, nil)
	}
	if g.one(0.8) {
		stood := func() any {
			words := map[string]any{}
			for _, id := range items {
				if g.one(0.4) {
					words[id] = pick[any](g, workitem.StandsOnLists, workitem.StandsOnLists, workitem.StateDone, workitem.StateDone, workitem.StateLater, workitem.StateDropped, workitem.StateEnded, "gone", "open", nil)
				}
			}
			if g.one(0.1) {
				words["nope"] = workitem.StateDone
			}
			return pick[any](g, words, words, words, words, words, words, nil)
		}
		had := map[string]any{"serves": stood(), "breaks": stood()}
		if g.one(0.6) {
			had["edits"] = g.over()
		}
		if g.one(0.6) {
			in := map[string]any{}
			for _, id := range items {
				words := map[string]any{}
				for _, release := range g.releases {
					if g.one(0.4) {
						words[release] = pick[any](g, workitem.InPlanned, workitem.InPlanned, workitem.InPlanned, workitem.InCarried, workitem.InWithout, workitem.InUnsaid, workitem.InEarlier, "out", nil)
					}
				}
				if g.one(0.4) {
					in[id] = pick[any](g, words, words, words, words, words, nil)
				}
			}
			had["releases"] = pick[any](g, in, in, in, in, in, nil)
		}
		if recent := g.versions[max(0, len(g.versions)-5):]; g.one(0.7) && len(recent) > 0 {
			had["answers"] = pick[any](g, []any{pick(g, recent...)}, []any{pick(g, recent...)}, []any{pick(g, recent...), pick(g, recent...)}, []any{pick(g, recent...), "nope", nil}, nil)
		}
		if g.one(0.8) {
			read := map[string]any{}
			for _, id := range items {
				if had := g.changesOf(id); g.one(0.7) && len(had) > 0 {
					i := len(had) - 1 - g.r.IntN(min(3, len(had)))
					if g.one(0.7) {
						read[id] = had[i] + "." + strconv.Itoa(i+1) + "." + strconv.Itoa(1+g.r.IntN(i+1))
						continue
					}
					to := had[i] + "."
					read[id] = pick[any](g, to+"1.1", to+"2.1", to+"3.1", to+"3.3", to+"4.2", to+"6.0", to+"0.0", to+"03.1", to+"3.4", to+"3", to+"3.1.1", to+"2001.1", "nope", nil)
				}
			}
			had["read"] = pick[any](g, read, read, read, read, read, nil)
		}
		if g.one(0.1) {
			had["dropped"] = pick[any](g, []any{pick(g, g.releases...), "nope", nil}, nil)
		}
		mark["considered"] = pick[any](g, had, had, had, had, had, had, had, nil)
	}
	if recent := g.versions[max(0, len(g.versions)-3):]; g.one(0.7) && len(recent) > 0 {
		mark["of"] = pick[any](g, pick(g, recent...), pick(g, recent...), pick(g, recent...), "nope", nil)
	}
	if recent := g.versions[max(0, len(g.versions)-4):]; g.one(0.2) && len(recent) > 0 {
		mark["corrects"] = pick[any](g, pick(g, recent...), pick(g, recent...), "nope", nil)
	}
	if len(g.marked) > 0 && (mark["is"] == workitem.MarkTakenBack || mark["is"] == workitem.MarkSame) && g.one(0.8) {
		mark["of"] = pick(g, g.marked...)
	}
	return pick[any](g, mark, mark, mark, mark, mark, mark, mark, mark, mark, nil)
}

// asks gives the answers that a mark is still so the questions that their
// writers were asked: mostly some of those that the board asks as it is.
func (g *generator) asks(b *workitem.Board) error {
	for i := range g.c.Files {
		f := &g.c.Files[i]
		id, _, _ := strings.Cut(strings.TrimPrefix(f.Path, workitem.RequirementsDir+"/"), "/")
		r := b.Requirement(id)
		if r == nil || !strings.Contains(f.Text, `"`+workitem.MarkSame+`"`) {
			continue
		}
		var c map[string]any
		if json.Unmarshal([]byte(f.Text), &c) != nil {
			continue
		}
		mark, _ := c["mark"].(map[string]any)
		had, _ := mark["considered"].(map[string]any)
		if had == nil || g.one(0.1) {
			continue
		}
		asked := []any{}
		for _, version := range g.changesIn(workitem.RequirementsDir + "/" + id) {
			if g.one(0.4) {
				asked = append(asked, workitem.CauseDemand+" "+version)
			}
		}
		if doubt := b.Reading(r).Doubt; doubt != nil {
			for _, cause := range doubt.After {
				if cause.Cause == workitem.CauseDemand || g.one(0.4) {
					continue
				}
				at := cause.At
				if g.one(0.2) {
					at = at.Add(time.Duration(g.r.IntN(3)-1) * time.Hour)
				}
				words := []string{cause.Cause, cause.Item, cause.Release, at.UTC().Format(time.RFC3339Nano)}
				words = slices.DeleteFunc(words, func(word string) bool { return word == "" })
				asked = append(asked, strings.Join(words, " "))
			}
		}
		if g.one(0.2) {
			asked = append(asked, pick[any](g, "nope", "", nil, "demand nope", "released", "ended "+pick(g, g.releases...)+" nope", "ended "+pick(g, g.releases...)+" 2026-01-01T00:00:00+01:00", "put_off  2026-01-01T00:00:00Z"))
		}
		had["asked"] = asked
		data, err := json.Marshal(c, json.Deterministic(true))
		if err != nil {
			return err
		}
		f.Text = string(data)
	}
	return nil
}

// records makes the changes of each project, requirement or release.
func (g *generator) records(dir, member string, ids, items []string, decisions float64, state func(first bool) any) error {
	for _, id := range ids {
		most := 7
		if dir == workitem.RequirementsDir {
			most = 10
		}
		g.marked = nil
		for i := range g.r.IntN(most) {
			c := map[string]any{"item": id, member: state(i == 0)}
			if g.one(0.3) {
				c["comment"] = g.text(10)
			}
			if dir == workitem.RequirementsDir && i > 0 && g.one(0.7) {
				c["mark"] = g.mark(items)
				if g.one(0.6) {
					delete(c, member)
				}
			}
			if i > 0 {
				g.decides(c, dir+"/"+id, items, decisions)
			}
			had := len(g.versions)
			if err := g.change(dir+"/"+id, pick(g, i+1, i+1, i+1, max(i, 1)), c); err != nil {
				return err
			}
			if c["mark"] != nil && len(g.versions) > had {
				g.marked = append(g.marked, g.versions[len(g.versions)-1])
			}
		}
	}
	return nil
}

// decision is a change of a decision on what dir names: a question, or what
// answers, replaces, withdraws, ends or takes back some of what is there, and
// now and then what no writer makes.
func (g *generator) decision(dir string, ids []string) any {
	had := g.changesIn(dir)
	question := g.questions[dir]
	version := func() any {
		if question != "" && g.one(0.6) {
			return question
		}
		if len(had) > 0 && g.one(0.95) {
			return pick(g, had...)
		}
		return pick[any](g, "0123abcd", "nope", "", nil)
	}
	text := func() any { return pick[any](g, "Red", "red", "Blue", g.text(4), "", nil) }
	d := map[string]any{}
	if g.one(0.6) {
		options := []any{}
		for range g.r.IntN(4) {
			options = append(options, map[string]any{"text": text(), "chosen": g.one(0.5), "recommended": g.one(0.2), "why": pick[any](g, g.text(3), nil)})
		}
		d["options"] = options
	}
	if g.one(0.5) {
		d["given_by"], d["given_by_id"] = pick[any](g, "dana@example.com", "DANA@example.com", g.text(2), ""), g.who()
		if g.one(0.3) {
			d["given_by_id"], d["given_by_waiting_id"] = "", g.who()
		}
	} else if g.one(0.9) {
		d["by_session"] = true
	}
	if g.one(0.5) {
		next := []any{}
		for range g.r.IntN(3) {
			next = append(next, g.wait(ids))
		}
		d["next"] = next
	}
	if g.one(0.3) {
		d["given"], d["links"] = pick[any](g, "2026-12-24", "2026-02-30", ""), []any{"docs/a.md", g.text(3), "docs/a.md", nil}
	}
	switch what := g.r.IntN(12); {
	case what < 4:
		d["question"], d["of"], d["of_id"] = g.text(6), pick[any](g, "dana@example.com", "sam", ""), g.who()
		d["by"], d["ask"] = pick[any](g, "2026-12-31", "soon", nil), pick[any](g, "d-1", "no id", strings.Repeat("a", 81), nil)
		if g.one(0.6) {
			delete(d, "options")
		}
	case what < 8:
		answers := []any{}
		for range g.r.IntN(4) + 1 {
			answers = append(answers, version())
		}
		if g.one(0.3) {
			for _, v := range had {
				answers = append(answers, v)
			}
		}
		d["answers"], d["answer"] = answers, text()
	case what == 8:
		d["question"], d["answer"] = "Which?", "Blue"
		replaces := []any{}
		for range g.r.IntN(3) + 1 {
			in := pick(g, dir, "items/"+pick(g, ids...), "requirements/"+pick(g, g.requirements...), "projects/"+pick(g, g.projects...))
			if of := g.changesIn(in); len(of) > 0 {
				replaces = append(replaces, map[string]any{"in": in, "version": pick(g, of...)})
			}
		}
		d["replaces"] = append(replaces, pick[any](g, map[string]any{"in": "lists/x", "version": "0123abcd"}, map[string]any{"in": nil}, map[string]any{}))
	case what == 9:
		d["withdrawn"], d["why"] = version(), g.text(4)
	case what == 10:
		d["ended"], d["how"], d["answer"] = version(), pick[any](g, "default", "not_needed", "default", "else", nil), text()
	default:
		d["taken_back"] = version()
	}
	return pick[any](g, d, d, d, d, d, d, d, d, d, d, d, d, d, d, d, d, d, d, d, nil)
}

// decided names a decision that a change follows from.
func (g *generator) decided(ids []string) any {
	in := "items/" + pick(g, ids...)
	if of := g.changesIn(in); len(of) > 0 && g.one(0.9) {
		return map[string]any{"in": in, "version": pick(g, of...)}
	}
	return pick[any](g, map[string]any{"in": in, "version": "nope"}, map[string]any{"in": "releases/0000000000000001", "version": "0123abcd"}, map[string]any{}, nil)
}

// decides gives a change of what dir names its part in the decisions there.
func (g *generator) decides(c map[string]any, dir string, ids []string, often float64) {
	if g.one(often) {
		c["decision"] = g.decision(dir, ids)
		if g.one(0.7) {
			delete(c, "comment")
		}
	}
	if g.one(0.1) {
		c["decided"] = g.decided(ids)
	}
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
		map[string]any{"item": pick(g, ids...), "member": "sam", "for": "both"}, map[string]any{"release": pick(g, g.releases...)}, map[string]any{"release": pick(g, g.releases...), "member": "sam"}, map[string]any{"release": "nope", "item": nil}, nil)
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
	if g.one(0.2) {
		p["waits"] = pick[any](g, true, true, false, nil)
	}
	if g.one(0.2) {
		p["not_here"] = pick[any](g, true, true, false, nil)
		p["elsewhere"] = pick[any](g, []any{map[string]any{"tool": g.tool(), "id": g.idThere(), "name": g.text(2)}, map[string]any{"tool": "trello", "id": g.idThere()}}, nil)
	}
	if g.one(0.3) {
		p["named"] = pick[any](g, map[string]any{
			"label": pick[any](g, "dana@example.com", "sam", g.text(3), "", nil), "by_id": g.who(), "at": g.at(),
		}, map[string]any{}, nil)
	}
	return pick[any](g, p, p, p, p, p, p, p, p, p, p, nil)
}

func (g *generator) tags() any {
	tags := []any{}
	for range g.r.IntN(16) {
		tags = append(tags, pick[any](g, g.text(2), g.text(2), "tag"+strconv.Itoa(g.r.IntN(9)), "TAG"+strconv.Itoa(g.r.IntN(9)), g.long(48), "a,b,,c", nil))
	}
	return pick[any](g, tags, tags, tags, nil)
}

// tool and idThere are another tool's word and an id there: few, so that two
// changes speak of one comment.
func (g *generator) tool() any { return pick[any](g, "trello", "trello", "jira", "No Tool", "", nil) }

func (g *generator) idThere() any {
	return pick[any](g, "c1", "c1", "c2", "c2", "c3", "a/b", "", strings.Repeat("9", 64), strings.Repeat("9", 65), nil)
}

// files are what a change says of a work item's: of a few ids, so that
// several changes speak of one file.
func (g *generator) files() any {
	out := []any{}
	for range g.r.IntN(4) {
		f := map[string]any{"id": pick[any](g, "00000000000000f1", "00000000000000f1", "00000000000000f2", "00000000000000f3", "F1", nil)}
		if g.one(0.45) {
			f["gone"] = pick[any](g, true, true, false)
		}
		if g.one(0.2) {
			f["for_good"] = pick[any](g, true, true, true, false, nil)
		}
		if f["gone"] == nil || g.one(0.1) {
			f["name"] = pick[any](g, "a picture.png", g.text(4), g.text(2)+"/"+g.text(3), g.text(2)+"\\"+g.text(2), "..", " . ", g.long(200), "a; b.txt", nil)
			f["size"] = pick[any](g, 0, 184201, -1, 1<<40, 1<<40+1, nil)
			f["kind"] = pick[any](g, "image/png", "image/svg+xml", "Image/PNG", "text/plain; charset=utf-8", "text", "/", "a/b/c", "a/"+strings.Repeat("x", 61+g.r.IntN(3)), nil)
			f["print"] = pick[any](g, "sha256:"+strings.Repeat("0f", 32), "sha256:"+strings.Repeat("0f", 32), "sha256:"+strings.Repeat("a1", 32), "sha256:"+strings.Repeat("0F", 32), strings.Repeat("0f", 32), nil)
			f["wide"], f["high"] = pick[any](g, 1170, 1170, 0, -1, 1000000000, nil), pick[any](g, 2532, 2532, 0, 1000000000)
			f["small"], f["there"] = pick[any](g, true, false, nil), g.idThere()
		}
		out = append(out, f)
	}
	if g.one(0.05) {
		for i := range workitem.MaxFilesInChange + 2 {
			out = append(out, map[string]any{"id": fmt.Sprintf("%016x", i), "name": strconv.Itoa(i), "print": "sha256:" + strings.Repeat("0f", 32)})
		}
	}
	if g.one(0.05) {
		out = append(out, nil)
	}
	return pick[any](g, out, out, out, out, out, out, out, nil)
}

// elsewhere is what a change says of where a work item comes from.
func (g *generator) elsewhere() any {
	e := map[string]any{
		"tool": pick[any](g, "trello", "trello", "trello", g.tool()), "id": g.idThere(), "connection": g.who(), "board_id": g.idThere(),
		"board": pick(g, "Ferry app", "Quays", "", g.text(3), g.long(200)), "list": pick(g, "Doing", g.text(3)),
		"list_key": pick[any](g, "doing", "todo", "No Key", "", nil),
		"link":     pick[any](g, "https://trello.com/c/x", "http://trello.com/c/x", "https://", "https://a b", "https://"+g.text(2), "https://"+strings.Repeat("x", 503+g.r.IntN(4)), nil),
		"stands":   pick[any](g, "open", "open", "archived", "deleted", "moved", "let go", "Open", "", nil),
		"gone":     pick[any](g, "for some", "unreadable", "", "Unreadable", nil),
		"number":   pick[any](g, 1, 41, -1, 1000000000, nil), "files": pick[any](g, 0, 2, -2, nil), "comments_left": pick[any](g, 0, 1, nil),
	}
	if g.one(0.3) {
		e["tags"] = g.tags()
	}
	if g.one(0.4) {
		people := []any{}
		for range g.r.IntN(5) {
			people = append(people, pick[any](g, map[string]any{"id": g.idThere(), "name": pick(g, "Sam", g.text(3), g.long(128)), "person_id": g.who()}, nil))
		}
		e["people"] = people
	}
	if g.one(0.4) {
		links := []any{}
		for range g.r.IntN(4) {
			links = append(links, pick[any](g, map[string]any{"name": g.text(3), "link": pick(g, "https://trello.com/c/x", "http://trello.com/c/x/41-a-title?b=1", "https://trello.com/c/xy", "https://trello.com/c/", "https://a/b/", "http://", "ftp://a", "https://a b",
				"https://"+strings.Repeat("x", 2039+g.r.IntN(4)))}, map[string]any{"link": e["link"]}, nil))
		}
		e["links"] = links
	}
	if g.one(0.6) {
		ticks := []any{}
		for range g.r.IntN(4) {
			items := []any{}
			for range g.r.IntN(5) {
				items = append(items, map[string]any{"text": pick(g, g.text(4), "one", ""), "done": pick[any](g, true, false, nil)})
			}
			ticks = append(ticks, map[string]any{"name": g.text(3), "items": items})
		}
		added := map[string]any{"title": pick[any](g, "", "", g.text(20), nil), "ticks": ticks, "complete": pick[any](g, true, false, nil)}
		if g.one(0.4) {
			added["due"] = g.at()
		}
		e["added"] = pick[any](g, added, added, added, map[string]any{}, nil)
	}
	return pick[any](g, e, e, e, e, e, e, e, map[string]any{}, nil)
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
	if _, ok := c["by_id"]; !ok && g.one(0.3) {
		c["by_id"] = g.who()
	}
	if g.one(0.2) {
		c["waiting_id"] = g.who()
	}
	if g.one(0.25) {
		c["theirs"] = pick[any](g, map[string]any{"tool": "trello", "id": g.idThere(), "by": g.idThere(), "deleted": g.one(0.2)},
			map[string]any{"tool": "trello", "id": g.idThere(), "old": g.one(0.5)}, map[string]any{"tool": g.tool(), "id": g.idThere(), "deleted": nil}, nil)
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
	if d, ok := c["decision"].(map[string]any); ok && d["question"] != nil && d["answer"] == nil && len(g.versions) > 0 {
		g.questions[dir] = g.versions[len(g.versions)-1]
	}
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

// goesOut puts most of the items under one of them, and that in a release: what
// is written at random is there too seldom for work that goes out with its
// roadmap item.
func (g *generator) goesOut(ids []string) error {
	goal, seq := ids[0], 20
	put := func(dir, id, member string, set map[string]any) error {
		seq++
		return g.change(dir+"/"+id, seq, map[string]any{"item": id, member: set})
	}
	named := func() map[string]any {
		return map[string]any{"add": []any{pick(g, g.releases...), pick(g, g.releases...)}, "drop": []any{pick(g, g.releases...)}}
	}
	for _, id := range g.releases {
		if err := put(workitem.ReleasesDir, id, "release", map[string]any{"name": "1." + strconv.Itoa(seq), "project": pick(g, g.projects[0], g.projects[0], pick(g, g.projects...)), "published": pick(g, "", "", "2026-06-01")}); err != nil {
			return err
		}
	}
	for _, id := range ids {
		set := map[string]any{"title": "Work " + id, "state": pick(g, "open", "open", "open", "done", "later", "dropped", "ended"), "list": pick(g, "todo", "doing", "done"), "project": pick(g, "", "", g.projects[0], pick(g, g.projects...))}
		switch {
		case id == goal:
			set["kind"], set["state"], set["releases"] = "roadmap", pick(g, "open", "open", "open", "done", "later"), named()
		case g.one(0.8):
			set["kind"], set["roadmap"] = "", goal
			if g.one(0.7) {
				set["releases"] = map[string]any{"drop": g.releases}
			}
		}
		if err := put(workitem.ItemsDir, id, "set", set); err != nil {
			return err
		}
	}
	// One of them comes out, with some of it.
	carried := map[string]any{}
	for _, id := range ids {
		if versions := g.changesOf(id); len(versions) > 0 && g.one(0.4) {
			carried[id] = versions[len(versions)-1]
		}
	}
	if err := put(workitem.ReleasesDir, pick(g, g.releases...), "release", map[string]any{"published": pick(g, "2026-06-01", "2027-01-01", ""), "carried": carried}); err != nil {
		return err
	}
	return put(workitem.ItemsDir, pick(g, ids...), "set", map[string]any{"list": pick(g, "todo", "done"), "state": pick(g, "open", "done")})
}

func (g *generator) board() error {
	ids := []string{}
	for range g.r.IntN(12) + 1 {
		ids = append(ids, fmt.Sprintf("%016x", g.r.Uint64()))
	}
	for range g.r.IntN(3) + 1 {
		g.projects = append(g.projects, fmt.Sprintf("%016x", g.r.Uint64()))
	}
	for range g.r.IntN(7) + 1 {
		g.requirements = append(g.requirements, fmt.Sprintf("%016x", g.r.Uint64()))
	}
	for range g.r.IntN(4) + 1 {
		g.releases = append(g.releases, fmt.Sprintf("%016x", g.r.Uint64()))
	}
	projects := g.one(0.5)
	// Most boards have no decision, and the others many.
	decisions := pick(g, 0, 0, 0.1, 0.5)
	if projects {
		if err := g.records(workitem.ProjectsDir, "project", g.projects, ids, decisions, g.project); err != nil {
			return err
		}
	}
	for _, id := range ids {
		// The comments of the work item that are for somebody, each its version and whom it is for.
		var notes [][2]any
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
			if g.one(0.3) {
				c["for"] = pick(g, "dana@example.com", g.text(3), g.long(128))
			}
			if g.one(0.3) {
				c["for_id"] = g.who()
			}
			if g.one(0.2) && len(g.versions) > 0 {
				c["answers"] = []any{pick(g, g.versions...), pick(g, g.versions...), pick[any](g, "nope", nil, g.versions[0])}
			}
			if g.one(0.4) && len(notes) > 0 {
				// The one it is for answers it, or now and then somebody else.
				note := pick(g, notes...)
				c["comment"], c["answers"], c["by_id"] = g.text(20), []any{note[0], pick(g, g.versions...)}, note[1]
				if g.one(0.2) {
					c["by_id"] = g.who()
				}
			}
			if g.one(0.3) {
				c["files"] = g.files()
				// Only a tool says of a file that it is gone for good, and only of one that came from it.
				if g.one(0.6) {
					c["theirs"] = map[string]any{"tool": "jira", "id": g.idThere()}
				}
			}
			if i > 0 {
				g.decides(c, "items/"+id, ids, decisions)
			}
			had := len(g.versions)
			if err := g.change("items/"+id, pick(g, i+1, i+1, i+1, max(i, 1)), c); err != nil {
				return err
			}
			if c["comment"] != nil && c["for_id"] != nil && len(g.versions) > had {
				notes = append(notes, [2]any{g.versions[len(g.versions)-1], c["for_id"]})
			}
		}
	}
	if projects {
		// After the items, whose versions they name.
		if err := g.records(workitem.RequirementsDir, "requirement", g.requirements, ids, decisions, g.requirement); err != nil {
			return err
		}
		if err := g.records(workitem.ReleasesDir, "release", g.releases, ids, decisions, func(first bool) any { return g.release(ids, first) }); err != nil {
			return err
		}
		if g.one(0.5) {
			if err := g.goesOut(ids); err != nil {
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
	if g.one(0.2) {
		set.Urgent = ptr(g.one(0.6))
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
		set.Releases = &workitem.Links{Add: []string{pick(g, g.releases...)}, Drop: []string{pick(g, g.releases...)}}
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
	// Every list but one, so that this one can be what refuses.
	drop := []string{}
	for _, l := range b.Lists[1:] {
		drop = append(drop, l.Key)
	}
	acts := []Act{
		{Do: "add", Set: g.set()},
		{Do: "add-numbered", Number: g.r.IntN(32) - 1, Set: g.set()},
		{Do: "set-lists", Names: names},
		{Do: "set-lists", Names: names, Drop: drop},
		{Do: "rename-list", List: pick(g, b.Lists...).Key, Name: pick(g, g.text(3), "Shipped", pick(g, b.Lists...).Name, pick(g, keys...))},
		{Do: "hide-list", List: pick(g, b.Lists...).Key, Hidden: g.one(0.5)},
		{Do: "repair"},
		{Do: "repair-labels"},
		{Do: "add-project", SetProject: &workitem.ProjectFields{Name: ptr(g.text(3)), Text: ptr(g.text(10))}},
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
		on := workitem.ItemsDir + "/" + pick(g, b.Items...).ID
		acts = append(acts, Act{Do: "decide", Item: on, SetDecision: &workitem.DecisionFields{Question: g.text(4), Answer: pick(g, "", g.text(4)), GivenBy: "dana@example.com", Next: &[]workitem.Wait{}}})
		acts = append(acts, change, Act{Do: "set-order", Names: []string{pick(g, b.Items...).ID, pick(g, b.Items...).ID}})
	}
	if len(b.Projects()) > 0 {
		p := pick(g, b.Projects()...)
		change := Act{Do: "change-project", Item: p.ID, SetProject: &workitem.ProjectFields{Text: ptr(g.text(8)), Dropped: ptr(g.one(0.5))}}
		if g.one(0.3) {
			change.Comment = g.text(5)
		}
		acts = append(acts, change, Act{Do: "add-requirement", SetRequirement: &workitem.RequirementFields{Project: &p.ID, Title: ptr(g.text(5))}})
	}
	if len(b.Projects()) > 0 {
		set := workitem.ReleaseFields{Project: &pick(g, b.Projects()...).ID, Name: ptr(g.text(2)), Published: ptr(pick(g, "", "2026-02-01"))}
		if len(b.Items) > 0 {
			set.Carried = map[string]string{pick(g, b.Items...).ID: "00000001", pick(g, b.Items...).ID: "00000002"}
		}
		acts = append(acts, Act{Do: "add-release", SetRelease: &set})
	}
	if all := b.AllReleases(); len(all) > 0 {
		acts = append(acts, Act{Do: "change-release", Item: pick(g, all...).ID, SetRelease: &workitem.ReleaseFields{Published: ptr("2026-06-01"), Without: []string{g.releases[0]}, Dropped: ptr(g.one(0.5))}})
	}
	if all := b.AllRequirements(); len(all) > 0 {
		r := pick(g, all...)
		some := func() string { return pick(g, all...).ID }
		mark := &workitem.MarkFields{Is: pick(g, workitem.MarkHolds, workitem.MarkInPart, workitem.MarkSame), Does: g.text(4)}
		if g.one(0.6) {
			mark.Since = pick(g, &workitem.Since{Releases: []string{pick(g, g.releases...), pick(g, g.releases...)}}, &workitem.Since{Before: true}, &workitem.Since{Date: "2026-01-02"}, &workitem.Since{Date: "2027-01-02"})
		}
		if len(r.Marks) > 0 && g.one(0.3) {
			mark = &workitem.MarkFields{Is: workitem.MarkTakenBack, Of: pick(g, r.Marks...).Version}
		}
		acts = append(acts, Act{Do: "mark", Item: r.ID, SetMark: mark}, Act{Do: "change-requirement", Item: r.ID, Comment: g.text(5), SetRequirement: &workitem.RequirementFields{Title: ptr(g.text(5)), Text: ptr(g.text(5))}},
			Act{Do: "place-requirement", Item: r.ID, Spot: pick(g, workitem.Spot{Top: true}, workitem.Spot{Bottom: true}, workitem.Spot{After: some()}, workitem.Spot{Before: some()})})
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
