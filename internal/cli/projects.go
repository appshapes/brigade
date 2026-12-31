package cli

import (
	"flag"

	harnesscmd "github.com/appshapes/brigade/internal/harness/commands"
)

// The commands of a project's page on the Brigade Board (work item 579, ADR
// 0070): what the product is to do, what of it holds, and its releases.
var (
	projectCommand = Command{
		Name: "project", Args: "[show <project> [--since <day> | --beside] | add <name> | rename <project> <new name> | edit <project> [--over <version> | --settle <versions>] [--none] [--decided '<place> <version>'] | scope <project> [--over <version> | --settle <versions>] [--none] | comment <project> | drop <project> [--back] | import <project> [--dry-run]]",
		Summary: "read and change what a product is to do, kept on the Brigade Board: alone it prints the team's projects, each with how many of its requirements hold; show prints a project's page, its opening text, what is out of scope, its requirements with what is true of each, and its part of the roadmap (--since <day>: what changed from that day on, in place of the page); add makes a project, edit and scope change its two texts (on stdin), and import takes a Markdown document on stdin, each heading a requirement. One requirement is brigade requirement: its page, its words, and what is said of it, which is written, corrected and taken back there. A <project> is its name or its id",
		Flags: func(fs *flag.FlagSet) {
			textFlags(fs, "edit")
			fs.String("since", "", "show: what changed from a `day` on, as 2026-12-24, in place of the page")
			fs.String("decided", "", "edit: the `decision` the text follows from, by where it stands and its version in one word, as '580 5c1f09ab'")
			fs.Bool("back", false, "drop: take a dropped project back")
			fs.Bool("dry-run", false, "import: print what the document would add, and write nothing")
		},
		Run: func(cx *Context, args []string) error {
			return harnesscmd.Project(invocation(cx, args), projectOptions(cx))
		},
	}
	requirementCommand = Command{
		Name: "requirement", Args: "add <project> [--label <label>] [--heading <heading>] | show <project> <label> [--beside] | edit <project> <label> [--wording | --demand [--decided '<place> <version>']] [--over <version> | --settle <versions>] [--none] | mark <project> <label> still-so | holds | in-part | does-not-hold | dropped [--since <day> | <release>,… | before] [--correct <version>] [--decided '<place> <version>'] | mark <project> <label> --take-back <version> | place <project> <label> [top | bottom | before <label> | after <label>] [--heading <heading>] | comment <project> <label>",
		Summary: "read and change one thing that a project must do, named by the project and its label: add one or edit its words (the demand on one line, a blank line and the text on stdin), write down whether it holds, as your user or whoever knows said it (mark, which checks nothing: still-so is that nothing changed since the last mark, and in-part takes what it does and what it does not on stdin), correct a mark that was wrong when the right one is known (mark --correct), take back the one answer that was given in error when it is not (mark --take-back, which leaves the answers before it as they were), give it its place on the page, or comment on it. Work names what it serves with brigade work-item serves",
		Flags: func(fs *flag.FlagSet) {
			textFlags(fs, "edit")
			fs.String("label", "", "add: the label people cite it by, in place of the project's next")
			fs.String("heading", "", "add and place: the heading of the page it stands under, empty for none")
			fs.String("since", "", "mark: from when it is so, a `day` as 2026-12-24, one or more releases with commas between them, or before for since before this was kept")
			fs.String("correct", "", "mark: the `version` of the mark that was wrong and counts for nothing from now on")
			fs.String("take-back", "", "mark: the `version` of an answer that was given in error: it alone counts for nothing from now on, with none in its place; the answers before it stay as they were, and what it had answered is asked again")
			fs.String("decided", "", "mark, and edit --demand: the `decision` it follows from, by where it stands and its version in one word, as '580 5c1f09ab'")
			fs.Bool("wording", false, "edit: it asks for what it asked for before, in other words")
			fs.Bool("demand", false, "edit: it asks for something else, and becomes a requirement of its own that takes this one's place once it holds")
		},
		Run: func(cx *Context, args []string) error {
			return harnesscmd.Requirement(invocation(cx, args), projectOptions(cx))
		},
	}
	releaseCommand = Command{
		Name: "release", Args: "<project> | show <project> <release> [--beside] | add <project> <release> [--line <line>] [--published <day>] | rename <project> <release> <new name> | publish <project> <release> [--published <day>] [--unfinished <release> | none] [--notes-file <path>] | notes <project> <release> [--over <version> | --settle <versions>] [--none] | confirm <project> <release> <label>… | --all | carried <project> <release> <number>… [--not] | drop <project> <release> [--back]",
		Summary: "read and change the releases of a project: with a project alone it prints them, each with the work it carried or is to carry; add makes one, publish says that it is out and names the finished work it carries, which leaves the lists; notes takes on stdin what somebody is to read of it in the board's app, in Markdown: who must act, and what changed (show prints it); confirm writes down, of what was said ahead of it, what your user or whoever knows has told you is so now, never your own reading; and carried says afterwards what it came out with, or with --not without. Work is planned for a release with brigade work-item release, and a roadmap item brings the work under it. It releases nothing: it says on the board what was released",
		Flags: func(fs *flag.FlagSet) {
			textFlags(fs, "notes")
			fs.String("line", "", "add: the `line` of releases it is on, for a project that has more than one")
			fs.String("published", "", "add: the `day` it came out, for one that is out; publish: the day, in place of now")
			fs.String("unfinished", "", "publish: where what is not done goes, and a roadmap item that goes on, another `release` or none")
			fs.String("notes-file", "", "publish: the `path` of a file with its notes, which are written with the same change")
			fs.Bool("all", false, "confirm: your user, or whoever knows, has said that everything said ahead of it is so now")
			fs.Bool("not", false, "carried: it came out without them")
			fs.Bool("back", false, "drop: take a dropped release back")
		},
		Run: func(cx *Context, args []string) error {
			return harnesscmd.Release(invocation(cx, args), projectOptions(cx))
		},
	}
)

// textFlags are the flags of the texts that people can write at once.
func textFlags(fs *flag.FlagSet, verb string) {
	fs.String("over", "", verb+": the `version` the text was made from; refused when another stands there now")
	fs.String("settle", "", verb+": the text on stdin stands alone, in place of the `versions` named, as show --beside prints them")
	fs.Bool("beside", false, "show: the texts written at the same time as the ones shown, and the command that settles them")
	fs.Bool("none", false, verb+": remove the text")
}

func projectOptions(cx *Context) harnesscmd.ProjectOptions {
	return harnesscmd.ProjectOptions{
		Over: stringFlagGiven(cx, "over"), Settle: stringFlagGiven(cx, "settle"), Beside: cx.Bool("beside"), None: cx.Bool("none"),
		Back: cx.Bool("back"), DryRun: cx.Bool("dry-run"), Label: stringFlagGiven(cx, "label"), Heading: stringFlagGiven(cx, "heading"),
		Since: stringFlagGiven(cx, "since"), Correct: stringFlagGiven(cx, "correct"), TakeBack: stringFlagGiven(cx, "take-back"), Wording: cx.Bool("wording"), Demand: cx.Bool("demand"),
		Line: stringFlagGiven(cx, "line"), Published: stringFlagGiven(cx, "published"), Unfinished: stringFlagGiven(cx, "unfinished"), All: cx.Bool("all"), Not: cx.Bool("not"),
		NotesFile: stringFlagGiven(cx, "notes-file"),
		Decided:   stringFlag(cx, "decided"),
	}
}
