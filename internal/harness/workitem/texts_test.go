package workitem

import (
	"slices"
	"testing"
)

// Two people who change one text at the same time lose neither: a change
// takes away the versions its writer was given, and no other.
func TestATextKeepsWhatItsNextWriterDidNotSee(t *testing.T) {
	v := func(name, text string) TextVersion { return TextVersion{Version: name, Text: text} }
	over := func(names ...string) *[]string { return &names }
	type write struct {
		v    TextVersion
		over *[]string
	}
	first := write{v("a0000000", "A"), over()}
	dana, sam := write{v("d0000000", "Dana's"), over("a0000000")}, write{v("50000000", "Sam's"), over("a0000000")}
	for name, c := range map[string]struct {
		writes []write
		want   []string // the one shown, then those beside it
	}{
		"one after the other":                {[]write{first, dana, {v("e0000000", "E"), over("d0000000")}}, []string{"E"}},
		"two at once":                        {[]write{first, dana, sam}, []string{"Sam's", "Dana's"}},
		"a third who was shown one":          {[]write{first, dana, sam, {v("e0000000", "Kim's"), over("50000000")}}, []string{"Kim's", "Dana's"}},
		"a third who has only the other":     {[]write{first, dana, sam, {v("e0000000", "Kim's"), over("d0000000")}}, []string{"Kim's", "Sam's"}},
		"settled with another text":          {[]write{first, dana, sam, {v("e0000000", "Both"), over("50000000", "d0000000")}}, []string{"Both"}},
		"settled with the text shown":        {[]write{first, dana, sam, {v("e0000000", "Sam's"), over("50000000", "d0000000")}}, []string{"Sam's"}},
		"the same words twice":               {[]write{first, dana, {v("e0000000", "Dana's"), over("a0000000")}}, []string{"Dana's"}},
		"a change from before":               {[]write{first, dana, sam, {v("e0000000", "Old"), nil}}, []string{"Old"}},
		"over one that is not here yet":      {[]write{first, dana, {v("e0000000", "E"), over("77777777")}}, []string{"E", "Dana's"}},
		"removed by one, changed by another": {[]write{first, {v("d0000000", ""), over("a0000000")}, sam}, []string{"Sam's", ""}},
	} {
		var vs versions
		for _, w := range c.writes {
			vs = vs.write(w.v, w.over)
		}
		shown, beside := vs.shown()
		got := []string{}
		for _, had := range vs {
			if had.Version == shown {
				got = append(got, had.Text)
			}
		}
		for _, b := range beside {
			got = append(got, b.Text)
		}
		if !slices.Equal(got, c.want) {
			t.Errorf("%s: %q, want %q", name, got, c.want)
		}
	}
}
