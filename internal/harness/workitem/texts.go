package workitem

import (
	"regexp"
	"slices"
	"time"
)

// texts.go is what a title and a description keep when two people change one
// at the same moment (work item 579).
//
// A change that sets a text says which versions of it its writer was given.
// A text therefore has the versions that nobody has written over: the latest
// is the one shown, and any other stands beside it until somebody settles
// it. A change from before says nothing of that and takes every version away.

// MaxBeside is how many versions of one text stand beside the one shown;
// more are in the item's history alone.
const MaxBeside = 8

// versionPattern is a version's name: the eight characters that end the
// name of the file of the change that wrote it.
var versionPattern = regexp.MustCompile(`^[0-9a-f]{8}$`)

// ValidVersion reports whether s can be the name of a version of a text.
func ValidVersion(s string) bool { return versionPattern.MatchString(s) }

// Over is the versions that the writer of a change was given of each text
// the change sets: nil for a text of which it says nothing.
type Over struct {
	Title       *[]string `json:"title,omitzero"`
	Description *[]string `json:"description,omitzero"`
	// Next is the decisions whose next this change settles, which says anew
	// what the item waits on (decisions.go).
	Next []string `json:"next,omitempty"`
}

func (o *Over) sanitize() {
	var next []string
	for _, v := range o.Next {
		if ValidVersion(v) && !slices.Contains(next, v) && len(next) < maxDecisionsNamed {
			next = append(next, v)
		}
	}
	o.Next = next
	cleanVersions(o.Title)
	cleanVersions(o.Description)
}

// cleanVersions keeps of what a change names what can be a version, once.
func cleanVersions(named *[]string) {
	if named == nil {
		return
	}
	clean := []string{}
	for _, v := range *named {
		if ValidVersion(v) && !slices.Contains(clean, v) && len(clean) <= MaxBeside {
			clean = append(clean, v)
		}
	}
	*named = clean
}

// A TextVersion is one version of a text: the text, and the change that wrote it.
type TextVersion struct {
	// Version is its name.
	Version string    `json:"version"`
	At      time.Time `json:"at"`
	By      string    `json:"by,omitzero"`
	ByID    string    `json:"by_id,omitzero"`
	Session string    `json:"session,omitzero"`
	Text    string    `json:"text"`
	// Theirs is there for one that was written in another tool.
	Theirs *Theirs `json:"theirs,omitzero"`
	// also is the names of the versions with the very same words that this one
	// took the place of: who read one of those has read this.
	also []string
}

// in reports whether one of the names is the version's.
func (v TextVersion) in(names []string) bool {
	return slices.Contains(names, v.Version) || slices.ContainsFunc(v.also, func(n string) bool { return slices.Contains(names, n) })
}

// versions is a text's versions that nobody has written over, oldest first:
// the last is the one shown.
type versions []TextVersion

// write puts a version on top, which was written over the named ones, or
// over all of them when named is nil. One with the same words as another is
// no other version. What is more than MaxBeside is gone from here for good,
// the oldest first, so that settling the others brings none of it back.
func (vs versions) write(v TextVersion, named *[]string) versions {
	if named == nil {
		return versions{v}
	}
	out := versions{}
	for _, had := range vs {
		switch {
		case had.Text == v.Text:
			v.also = append(append(v.also, had.Version), had.also...)
		case !had.in(*named):
			out = append(out, had)
		}
	}
	return append(out[max(0, len(out)-MaxBeside):], v)
}

// shown is the name of the version shown, "" for a text nobody wrote, and
// beside the others, the latest first.
func (vs versions) shown() (name string, beside []TextVersion) {
	if len(vs) == 0 {
		return "", nil
	}
	if len(vs) > 1 {
		beside = slices.Clone(vs[:len(vs)-1])
		slices.Reverse(beside)
	}
	return vs[len(vs)-1].Version, beside
}

// names is every version there is, the one shown first.
func (vs versions) names() []string {
	out := []string{}
	for _, v := range slices.Backward(vs) {
		out = append(out, v.Version)
	}
	return out
}

// Shows reports whether the title, or the description, that is shown is the
// version of that name; "" is that of a description nobody wrote.
func (it *Item) Shows(description bool, version string) bool {
	return it.versionsOf(description).shows(version)
}

func (vs versions) shows(version string) bool {
	if len(vs) == 0 {
		return version == ""
	}
	return vs[len(vs)-1].in([]string{version})
}

func (vs versions) unread(names []string) bool {
	return slices.ContainsFunc(vs, func(v TextVersion) bool { return !v.in(names) })
}

// Unread reports whether a version of the title, or of the description,
// stands there that the names leave out.
func (it *Item) Unread(description bool, names []string) bool {
	return it.versionsOf(description).unread(names)
}

func (it *Item) versionsOf(description bool) versions {
	if description {
		return it.descriptions
	}
	return it.titles
}

// Versions names every version of the title and of the description, which is
// what the change that settles them is written over.
func (it *Item) Versions() []string {
	var out []string
	for _, v := range append(it.titles.names(), it.descriptions.names()...) {
		if !slices.Contains(out, v) {
			out = append(out, v)
		}
	}
	return out
}

// over is what a change of these texts says it was written over: the version
// shown, or with settle every one there is.
func (it *Item) over(set *Fields, settle bool) *Over {
	named := func(vs versions) *[]string {
		out := vs.names()
		if !settle {
			out = out[:min(1, len(out))]
		}
		return &out
	}
	var o Over
	if set.Title != nil {
		o.Title = named(it.titles)
	}
	if set.Description != nil {
		o.Description = named(it.descriptions)
	}
	if set.WaitsOn != nil {
		o.Next = it.NextSettled()
	}
	if o.Title == nil && o.Description == nil && len(o.Next) == 0 {
		return nil
	}
	return &o
}

// Settling makes set the change that settles the texts it sets: written over
// every version there is, those beside the one shown too. The caller has
// seen to it that the writer read them all (Unread).
func (it *Item) Settling(set *Fields) { set.Over = it.over(set, true) }
