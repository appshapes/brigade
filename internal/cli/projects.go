package cli

import (
	"flag"

	harnesscmd "github.com/appshapes/brigade/internal/harness/commands"
)

// offered says that the table has the commands of work item 579, whose parts
// land one by one: no command of the shipped binary names them before the
// last has.
var offered bool

// OfferProjects adds them to the table. cmd/brigade-projects calls it, for
// whoever tries them before they ship, and nothing else does; the last part
// puts them in the table itself and removes both.
func OfferProjects() {
	offered = true
	texts := func(fs *flag.FlagSet) {
		fs.String("over", "", "edit: the `version` the text was made from; refused when another stands there now")
		fs.String("settle", "", "edit: the text on stdin stands alone, in place of the `versions` named, as show --beside prints them")
		fs.Bool("beside", false, "show: the texts written at the same time as the ones shown, and the command that settles them")
		fs.Bool("none", false, "edit: remove the text")
	}
	commands = append(commands, Command{
		Name: "project", Args: "[<verb> …]", Summary: harnesscmd.ProjectUsage,
		Flags: func(fs *flag.FlagSet) {
			texts(fs)
			fs.Bool("back", false, "drop: take a dropped project back")
			fs.Bool("dry-run", false, "import: print what the document would add, and write nothing")
		},
		Run: func(cx *Context, args []string) error {
			return harnesscmd.Project(invocation(cx, args), projectOptions(cx))
		},
	}, Command{
		Name: "requirement", Args: "<verb> …", Summary: harnesscmd.RequirementUsage,
		Flags: func(fs *flag.FlagSet) {
			texts(fs)
			fs.String("label", "", "add: the label people cite it by, in place of the project's next")
			fs.String("heading", "", "add and place: the heading of the page it stands under, empty for none")
			fs.String("since", "", "mark: from when it is so, a `day` as 2026-12-24, one or more releases with commas between them, or before for since before this was kept")
			fs.String("correct", "", "mark: the `version` of the mark that was wrong and counts for nothing from now on")
			fs.Bool("wording", false, "edit: it asks for what it asked for before, in other words")
			fs.Bool("demand", false, "edit: it asks for something else, and becomes a requirement of its own that takes this one's place once it holds")
		},
		Run: func(cx *Context, args []string) error {
			return harnesscmd.Requirement(invocation(cx, args), projectOptions(cx))
		},
	})
	commands = append(commands, Command{
		Name: "release", Args: "<project> | <verb> …", Summary: harnesscmd.ReleaseUsage,
		Flags: func(fs *flag.FlagSet) {
			fs.String("line", "", "add: the `line` of releases it is on, for a project that has more than one")
			fs.String("published", "", "add: the `day` it came out, for one that is out; publish: the day, in place of now")
			fs.String("unfinished", "", "publish: where what is not done goes, another `release` or none")
			fs.Bool("all", false, "confirm: everything that was said ahead of it is so")
			fs.Bool("not", false, "carried: it came out without them")
			fs.Bool("back", false, "drop: take a dropped release back")
		},
		Run: func(cx *Context, args []string) error {
			return harnesscmd.Release(invocation(cx, args), projectOptions(cx))
		},
	})
	for i, c := range commands {
		if c.Name == "work-item" {
			flags := c.Flags
			commands[i].Flags = func(fs *flag.FlagSet) {
				flags(fs)
				fs.Bool("not", false, "serves, breaks and release: it does not")
				fs.Var(&eachValue{}, "release", "waits: a `release` it waits on, once for each of several")
			}
		}
	}
}

func projectOptions(cx *Context) harnesscmd.ProjectOptions {
	return harnesscmd.ProjectOptions{
		Over: stringFlagGiven(cx, "over"), Settle: stringFlagGiven(cx, "settle"), Beside: cx.Bool("beside"), None: cx.Bool("none"),
		Back: cx.Bool("back"), DryRun: cx.Bool("dry-run"), Label: stringFlagGiven(cx, "label"), Heading: stringFlagGiven(cx, "heading"),
		Since: stringFlagGiven(cx, "since"), Correct: stringFlagGiven(cx, "correct"), Wording: cx.Bool("wording"), Demand: cx.Bool("demand"),
		Line: stringFlagGiven(cx, "line"), Published: stringFlagGiven(cx, "published"), Unfinished: stringFlagGiven(cx, "unfinished"), All: cx.Bool("all"), Not: cx.Bool("not"),
	}
}
