package boardcases

import (
	"crypto/sha256"
	"encoding/hex"
	"encoding/json/jsontext"
	"encoding/json/v2"
	"fmt"
	"strconv"
	"strings"
	"unicode"
	"unicode/utf8"

	"golang.org/x/text/unicode/norm"
)

// UnicodePath is the committed hashes of the Unicode facts below the
// repository's root, and TablesPath the Rust tables made from Go's.
const (
	UnicodePath = "internal/harness/workitem/testdata/unicode.json"
	TablesPath  = "server/crates/brigade-board/src/tables.rs"
)

// folded is the smallest rune of those r is equal to without case: what two
// texts strings.EqualFold takes for one have in common.
func folded(r rune) rune {
	low := r
	for f := unicode.SimpleFold(r); f != r; f = unicode.SimpleFold(f) {
		low = min(low, f)
	}
	return low
}

// Unicode is a hash for each fact of Unicode the board's rules lean on, over
// every code point: the crate's test makes the same ones. A rule can agree
// on every board and still differ on a character none of them has.
func Unicode() ([]byte, error) {
	facts := map[string]func(c rune) string{
		"fold":    func(c rune) string { return string(folded(c)) },
		"format":  func(c rune) string { return strconv.FormatBool(unicode.Is(unicode.Cf, c)) },
		"control": func(c rune) string { return strconv.FormatBool(unicode.Is(unicode.Cc, c)) },
		"space":   func(c rune) string { return strconv.FormatBool(unicode.IsSpace(c)) },
		"lower":   func(c rune) string { return string(unicode.ToLower(c)) },
		"nfc":     func(c rune) string { return norm.NFC.String(string(c)) },
		"nfd":     func(c rune) string { return norm.NFD.String(string(c)) },
		// What is composed again, and the class that says in which order.
		"recomposed": func(c rune) string { return norm.NFC.String(norm.NFD.String(string(c))) },
		"class": func(c rune) string {
			if norm.NFD.String(string(c)) != string(c) {
				return "" // the class is then its parts'
			}
			return strconv.Itoa(int(norm.NFC.PropertiesString(string(c)).CCC()))
		},
	}
	out := map[string]string{}
	for name, fact := range facts {
		h := sha256.New()
		for c := range rune(unicode.MaxRune + 1) {
			if utf8.ValidRune(c) {
				_, _ = h.Write([]byte(fact(c) + "\n"))
			}
		}
		out[name] = hex.EncodeToString(h.Sum(nil))
	}
	data, err := json.Marshal(out, json.Deterministic(true), jsontext.WithIndent("  "))
	return append(data, '\n'), err
}

// backward reports whether c has no combining class and is still composed
// with what is before it, as the later letters of a Hangul syllable are.
func backward(c rune) bool {
	p := norm.NFKC.PropertiesString(string(c))
	return p.CCC() == 0 && !p.BoundaryBefore() && norm.NFKD.String(string(c)) == string(c)
}

// Tables is the Rust source of the facts that neither Rust's own library
// nor unicode-normalization has.
func Tables() []byte {
	var b strings.Builder
	b.WriteString("//! Go's Unicode tables, version " + unicode.Version + ". Written by `make board-cases`; never edited.\n\n")
	ranges := func(name, about string, in func(rune) bool) {
		b.WriteString("/// " + about + ": (first, last).\npub const " + name + ": &[(u32, u32)] = &[\n")
		start := rune(-1)
		for c := range rune(unicode.MaxRune + 2) {
			ok := c <= unicode.MaxRune && in(c)
			if ok && start < 0 {
				start = c
			}
			if !ok && start >= 0 {
				fmt.Fprintf(&b, "    (0x%x, 0x%x),\n", start, c-1)
				start = -1
			}
		}
		b.WriteString("];\n\n")
	}
	ranges("FORMAT", "The format characters (Cf)", func(c rune) bool { return unicode.Is(unicode.Cf, c) })
	ranges("BACKWARD", "The characters of no combining class that are composed with what is before them", backward)

	// Runs of one distance and one step are one row.
	type row struct{ first, last, step, below rune }
	var rows []row
	for c := range rune(unicode.MaxRune + 1) {
		below := c - folded(c)
		if below == 0 {
			continue
		}
		if n := len(rows); n > 0 {
			r := &rows[n-1]
			gap := c - r.last
			if r.below == below && (gap == r.step || r.first == r.last && gap <= 2) {
				r.step, r.last = gap, c
				continue
			}
		}
		rows = append(rows, row{c, c, 1, below})
	}
	b.WriteString("/// What a character is equal to without case: (first, last, step, how far below it the smallest one is).\n")
	b.WriteString("pub const FOLD: &[(u32, u32, u32, u32)] = &[\n")
	for _, r := range rows {
		fmt.Fprintf(&b, "    (0x%x, 0x%x, %d, %d),\n", r.first, r.last, r.step, r.below)
	}
	b.WriteString("];\n")
	return []byte(b.String())
}
