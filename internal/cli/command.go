package cli

import (
	"flag"
	"io"
	"strconv"

	harnesscmd "github.com/appshapes/brigade/internal/harness/commands"
	"github.com/appshapes/brigade/internal/syncadapters/syncthing"
)

// A Command is one entry of the `brigade` command table (6.4).
type Command struct {
	// Name is the first argv word that selects the command.
	Name string
	// Args is the argv summary shown after the name in help, without the
	// global flags.
	Args string
	// Summary is the one-line description shown by `brigade help`.
	Summary string
	// Hidden keeps the command out of `brigade help` but not out of
	// `brigade help --all` or `brigade help <name>` (6.4).
	Hidden bool
	// MultiCall marks the entrypoints internal/app intercepts before the
	// human command table: `hook`, `watch` and `adapter`.
	MultiCall bool
	// Task names the plan task that implements the command. It is set only
	// while the command is still a placeholder, and is what the
	// not-implemented message points the caller at. No entry carries one
	// since P5-9 filled `inbox`; the mechanism stays for the next one.
	Task string
	// Flags registers the command's own flags. The global flags are added
	// separately, so a command must not register --json or --log-level.
	Flags func(fs *flag.FlagSet)
	// NoSession marks a command that reads no session, so it runs even
	// when which session the invocation belongs to could not be told
	// (DispatchIn's refusal): `help` and `version`.
	NoSession bool
	// Raw hands Run everything after the command word verbatim instead of
	// parsing it: the terminal pass-through commands (`team`, `profile`)
	// forward adapter flags the harness has never heard of, so their
	// grammar is their own (6.4). The global flags BEFORE the command
	// word still apply, --json is honoured wherever it appears, and the
	// poison scan runs first as for every command.
	Raw bool
	// Run executes the command. It is nil exactly when Task is set.
	Run func(cx *Context, args []string) error
}

// Implemented reports whether the command does real work yet.
func (c Command) Implemented() bool { return c.Run != nil }

// commands is the P1-1 command table. Every entry of 6.4 is listed so that
// `brigade help` shows the real surface from the first commit; an entry
// that carries a Task is a placeholder that fails cleanly with the task
// that will build it (none is left since P5-9).
//
// It is filled in by init rather than by a composite literal because
// runHelp reads the table through Lookup, and a literal would be a static
// initialisation cycle.
var commands []Command

func init() {
	commands = []Command{
		{
			Name:      "version",
			Summary:   "print the version of this binary",
			NoSession: true,
			Run:       runVersion,
		},
		{
			Name:      "help",
			Args:      "[command] [--all]",
			Summary:   "print usage for the binary or for one command",
			Flags:     func(fs *flag.FlagSet) { fs.Bool("all", false, "include hidden commands") },
			NoSession: true,
			Run:       runHelp,
		},
		{
			Name:    "sessions",
			Args:    "[--all] [--here] [--member <who>] [--team <ref-or-name>]",
			Summary: "list the team's sessions",
			Flags: func(fs *flag.FlagSet) {
				fs.Bool("all", false, "include offline sessions")
				fs.Bool("here", false, "only the sessions of this repository")
				fs.String("member", "", "only the sessions of one member: their label, or the first 8 or more characters of their principal reference")
				fs.String("team", "", "the team to act on, by ref or name (terminal only; a session's team comes from its map)")
			},
			Run: runSessions,
		},
		{
			Name:    "send",
			Args:    "<session_id> | --member <who> [--summary <text> | --invite <plan>] [--reply-to <message_id>] [--body-file <path>]",
			Summary: "send a message to another session, by its id or its SESSION characters, or to a member's best session (body on stdin)",
			Flags: func(fs *flag.FlagSet) {
				fs.String("member", "", "address a member's best session instead of one session: their label as the MEMBER column shows it, or the first 8 or more characters of their principal reference")
				fs.String("summary", "", "a one-line summary shown before the body (at most 200 characters)")
				fs.String("invite", "", "invite the recipient to work on the plan this names: the summary becomes \"Plan invitation: <plan>\", and the recipient answers for itself (not with --summary or --reply-to)")
				fs.String("reply-to", "", "the message id this message answers")
				fs.String("body-file", "", "read the body from this file instead of stdin")
			},
			Run: runSend,
		},
		{
			Name:    "whoami",
			Summary: "print this session's identity",
			Run:     runWhoami,
		},
		{
			Name:    "doing",
			Args:    "[--clear]",
			Summary: "publish one sentence about what this session is working on (on stdin)",
			Flags:   func(fs *flag.FlagSet) { fs.Bool("clear", false, "remove the sentence; nothing is read from stdin") },
			Run:     runDoing,
		},
		{
			Name:    "rename",
			Args:    "[--clear]",
			Summary: "name this Claude Code session (the name on stdin): the prompt hook applies it at the user's next prompt, and the team roster follows",
			Flags:   func(fs *flag.FlagSet) { fs.Bool("clear", false, "drop a pending name; nothing is read from stdin") },
			Run:     runRename,
		},
		{
			Name:    "note",
			Summary: "record one line about the work for the digest — Done:, Next: or Blocked: — in this session's state entry (on stdin)",
			Run:     runNote,
		},
		{
			Name:    "decision",
			Args:    "record <place> --given-by <member> | --by-this-session [--given <day>] [--replaces '<place> <version>']… | list [<place>] [--open] [--since <day>] [--by <member>] | show <place> <version> | answer <place> <version> --given-by <member> | --by-this-session [--given <day>] [--over <versions>] | withdraw <place> <version> | take-back <place> <version> | --to <label> [--options <a | b>] [--default <option>] [--by <YYYY-MM-DD>] [--card <n>] | --close <id> [--given-by <member> | --default-taken | --not-needed] [--over <versions>]",
			Summary: "read and write down decisions on the board, on a work item, a project or a requirement: list them, show one with what was chosen, what was turned down and why, record one that was made or answer a question that waits, in the words of whoever decided (writing it down decides nothing, and it says whose word it is), withdraw a question, or take back what was written in error; and ask a person for a decision (--to, the question on stdin), sent at once to their digest recipients or their session — held for their wait when they are this session's own user — or close one with its outcome (--close). An ask that names a work item (--card) is written on it too, where every teammate's machine has it",
			Flags: func(fs *flag.FlagSet) {
				fs.String("to", "", "the person the decision is for, by their label as the roster shows it (required)")
				fs.String("options", "", "the answers offered, separated by |")
				fs.String("default", "", "the option taken when the person says nothing (one of --options)")
				fs.String("by", "", "with --to: the date an answer is needed by, YYYY-MM-DD; list: only what this `member` decided")
				fs.String("card", "", "the work item the question belongs to, by its number, or by its key if it is from Jira: the question is written on it, for every teammate, and the work item waits for the answer")
				fs.String("close", "", "close the decision with this id; the outcome travels on stdin")
				fs.String("given-by", "", "record, answer and --close: the `member` who said it (me is this session's own)")
				fs.Bool("by-this-session", false, "record and answer: this session decided it, and no person said it")
				fs.String("given", "", "record, answer and --close: the `day` it was decided, as 2026-12-24, when that is not today")
				fs.String("over", "", "answer and --close: the `versions` of the answers that are there and that you read, which this one takes the place of")
				fs.Var(&eachValue{}, "replaces", "record: a `decision` that this one takes the place of, as '580 5c1f09ab', once for each of several")
				fs.Bool("open", false, "list: only the questions that wait for an answer")
				fs.String("since", "", "list: only what was asked or decided from this `day` on")
				fs.Bool("default-taken", false, "--close: nobody answered, and what was to be done then was done")
				fs.Bool("not-needed", false, "--close: nobody answered, and it is needed no longer")
			},
			Run: runDecision,
		},
		{
			Name:    "report",
			Args:    "subscribe [--recipients <@name | #channel | address | msteams:…>] [--every <duration>] [--at <HH:MM>] [--tz <zone>] [--only mine] [--wait <duration>] | unsubscribe | show [--to <label>] | send [--to <label>]",
			Summary: "subscribe this session's member to the digest (reports.json in the state folder) or unsubscribe, print the digest a subscriber would get now, or send one now",
			Flags: func(fs *flag.FlagSet) {
				fs.String("recipients", "", "where your digest and the decisions for you go, in order of precedence, separated by |: a Slack handle or channel, an email address, or msteams: and whom or where on Microsoft Teams, such as msteams:#checkout (your label when left out and it is an address)")
				fs.String("every", "", "the period between two digests, a duration such as 24h or 4h (24h when unset)")
				fs.String("at", "", "a daily digest's time of day, HH:MM")
				fs.String("tz", "", "the zone of --at, an IANA name such as America/Los_Angeles (UTC when unset)")
				fs.String("only", "", "mine: list only the decisions addressed to you; the contributions stay the team's")
				fs.String("wait", "", "how long a decision one of your own sessions asks you is held, while you can answer it in that conversation, before it is sent: a duration such as 10m or 30m (10m when unset; 0 sends it at once)")
				fs.String("to", "", "the subscriber a show or a send is for, by their label (show: your own subscription when left out; send: every subscriber)")
			},
			Run: runReport,
		},
		{
			Name:    "work-item",
			Args:    "list [--list <list>] [--to <label> | --mine | --nobody] [--tag <tag>] [--onto <board> | none] [--urgent] [--closed | --later | --waiting] [--all] | show <number> [--description | --earlier <n> | --beside] | add [--list <list>] [--to <label> | --mine] [--tag <a,b>] [--project <project>] [--onto <board> | none] | edit <number> [--no-description] [--over <version> | --settle <versions>] | move <number> <list> | place <number> top | bottom | before <number> | after <number> | none | assign <number>… --to <label> | --mine | --nobody | tag <number> [<tag>…] | urgent <number> [--not] | onto <number> <board> | none | comment <number> [--for <member> | me] [--answers] | close <number> done | dropped [--comment] [--decided '<place> <version>'] | later <number> [--comment] [--decided '<place> <version>'] | reopen <number> | waits <number> <number>… [--to <label>]… [--release <release>]… | none | project <number> <project> | none | serves <number> <project> <label>… [--not] | breaks <number> <project> <label>… [--not] | release <number> <project> <release>… [--not] | file add <number> <path> | file show | get | remove | restore <number> <file> | lists | set-lists <name>… [--drop <list>]… | rename-list <list> <new name> | hide-list <list> | unhide-list <list> | page [--out <file>] [--no-open]",
			Summary: "read and change the Brigade Board, the team's board of work items, which is shared with every teammate's machine: list them, show one (--description: its title and description alone, the form edit reads; --earlier <n>: a description it had before), add one (title, a blank line and the description on stdin), edit one (the same on stdin; a title alone keeps the description), move, assign, tag or comment on one, mark one as urgent or take the mark off (urgent: --not), say that one goes on a board in another tool too, such as a Trello board that the team brought here, or that it stays here alone (onto: the board, or none), say how one ended (close: done or dropped), put one off (later) or reopen one, say what one waits on (waits: other work items, a release, a member with what for on stdin, or none), put one in a project and say which of its requirements it serves or breaks and which releases it is to go out in, put a file on one or read one of its files (file add: a file of the checkout or the scratch folder, for the whole team; show prints a text, get writes any file to a folder of Brigade's and prints where, remove takes one off and restore puts it back; a file is named by its name or its id), place one within its list, whose order list and page keep (at the top, at the bottom, before or after another, or none: by its number again), show the board's lists (lists), replace them all by the ones named, for the whole team (set-lists), rename one, or hide one from the listing (a list is named by its key or its name, and a work item by its number, or by its key if it is from Jira, such as QUAY-41; a listing leaves a hidden list out unless --all or --list asks for it); page writes the whole board as one read-only HTML page and opens it in the default browser, in a session or in a terminal in the team's checkout",
			Flags: func(fs *flag.FlagSet) {
				fs.String("list", "", "one of the board's lists, by its key or its name. add: the list the new work item goes into (the board's first shown list when unset); list: only the work items in this list, a hidden one too")
				fs.Var(&eachValue{}, "to", "a `member`, by their label as the roster shows it. add: the new work item's assignee; assign: the work item's; list: only the work items assigned to them; waits: the member the work item waits on, once for each of several")
				fs.Bool("mine", false, "this session's own member, in place of --to")
				fs.String("project", "", "add: the `project` the new work item is in, by its name or its id")
				fs.String("onto", "", "add: the `board` in another tool that the new work item goes on too, by its name or its id there, or none: it stays here alone; list: only the work items whose card is on this board there, or was when the team let go of it, or none: those that are only here")
				fs.Var(&eachValue{}, "release", "waits: a `release` the work item waits on until it is out, once for each of several")
				fs.Bool("not", false, "serves, breaks and release: it does not; urgent: it is no longer")
				fs.Bool("nobody", false, "assign: assign the work item to nobody; list: only the work items assigned to nobody")
				fs.String("tag", "", "add: the new work item's tags, separated by commas; list: only the work items carrying this tag")
				fs.Bool("urgent", false, "list: only the work items that are marked as urgent")
				fs.Bool("closed", false, "list: the work items that ended instead of the open ones, each with how it ended")
				fs.Bool("later", false, "list: the work items that are put off, which a listing leaves out and counts")
				fs.Bool("waiting", false, "list: the open work items that wait, each with what it waits on")
				fs.String("decided", "", "close and later: the `decision` it follows from, by where it stands and its version in one word, as '580 5c1f09ab'")
				fs.String("for", "", "comment: the `member` it is for, by their label, or me: it stands on their Home of the board's app until they put it away or answer, and a session's goes out to them too, by Slack, Microsoft Teams or mail where they subscribed, else to a session of theirs. The whole team can read it")
				fs.Bool("answers", false, "comment: it is the answer of this session's user, in their words, to the comments here that are for them, which leaves their Home")
				fs.Bool("comment", false, "close and later: take a comment on stdin and write it in the same change")
				fs.Bool("all", false, "list: the open work items of every list, those of a hidden list and those put off too (a listing of open work items leaves both out and says so in its line of counts)")
				fs.String("out", "", "page: the file to write, in place of the one under Brigade's state directory; the command does not open a page it writes there")
				fs.Bool("no-open", false, "page: write the page and do not open it in the browser")
				fs.Bool("description", false, "show: the title, a blank line and the description alone, as written: the form edit reads")
				fs.Int("earlier", 0, "show: as --description, with the description as it was this many changes of it ago: 1 is the one before the one it has now")
				fs.Bool("no-description", false, "edit: remove the description; stdin carries the title alone (without this flag a title alone keeps the description)")
				fs.String("over", "", "edit: the `version` the text was made from, as show --description prints it on stderr; the edit is refused when another stands there now")
				fs.String("settle", "", "edit: the text on stdin stands alone from now on, in place of the `versions` named, as show --beside prints them; refused when another was written since")
				fs.Var(&eachValue{}, "drop", "set-lists: a `list` that may go though it holds open work items, once for each; without it such a list is refused")
				fs.Bool("beside", false, "show: the title and the description, those written at the same time as the ones shown, and the command that settles which one stands")
			},
			Run: runWorkItem,
		},
		{
			Name:    "roadmap",
			Args:    "[--project <project>] | add [--project <project>] [--serves '<project> <label>']… | put <work item> <roadmap item> | put <work item> none | order <roadmap item>…",
			Summary: "read and change the roadmap of the Brigade Board: alone it prints what is to settle (nothing of it is left on the lists, and nobody said that it ended), now (work on it is in progress), next (in order) and later, each roadmap item with how many of the work items under it are done, dropped, later and on the lists, and the ones on the lists; add adds a roadmap item (title, a blank line and the description on stdin), put puts a work item under a roadmap item, or under none, and order names the roadmap items in order, each by its number (one it leaves out follows). A roadmap item is a work item of another kind, in no list: show, edit, comment on, put off and close it with brigade work-item",
			Flags: func(fs *flag.FlagSet) {
				fs.String("project", "", "the `project`, by its name or its id: alone, only its roadmap items; add: the one the new roadmap item is in")
				fs.Var(&eachValue{}, "serves", "add: a `requirement` the new roadmap item serves, its project and its label in one word, once for each of several")
				fs.String("list", "", "refused: a roadmap item is in no list")
			},
			Run: runRoadmap,
		},
		projectCommand,
		requirementCommand,
		releaseCommand,
		{
			Name:    "board",
			Args:    "people | confirm [<line>…] [--move-done] | join <person> <the person they are> | part <installation or person> | name me <name> | name <person> <name> | describe <me or person> [--clear] | open [--no-open] | invite <name> [--email <address> | --slack <name> | --msteams <name>] | invite --person <person> | withdraw <invitation> | remove <person>",
			Summary: "who the people of the team's board are, on a Brigade server, for an owner of the team except where any member is named. people lists them, each with their installations (one member on one machine), who owns the team, and the lines that wait for an owner's word; confirm confirms the lines named, or all but those that could be someone else; join says that two persons are one, which cannot be undone; part makes an installation a person of its own, or says of a person who waits that they are nobody else. name says what the board shows a person as, in place of their label: any member their own, with me, and an owner anybody's; an empty name gives the label back. describe says in one line, read from stdin, what a person does, by the same rule; --clear takes it away. For a team whose server lets people sign in: open opens the board in the browser, for any member; invite makes a link that lets one person in, once, a new one by a name or, for an owner, --person of the board; withdraw ends an invitation nobody has opened; remove lets a person in no more, for an owner. In a session no link is printed: it goes to a file that only this user can read, or through a gateway",
			Flags: func(fs *flag.FlagSet) {
				fs.String("team", "", "the team, by its reference or its name (terminal only; the team of this checkout when unset)")
				fs.Bool("move-done", false, "confirm: everyone has moved in, so from now on a new member whose label nobody has or had is a person at once")
				fs.Bool("clear", false, "describe: take the line away; nothing is read from stdin")
				fs.Bool("no-open", false, "open: do not start the browser; a terminal prints the address, a session the file that leads to it")
				fs.String("person", "", "invite: somebody the board has already, by the start of the id or a name that is theirs alone; whoever opens the link has their past")
				fs.String("email", "", "invite: have the team's mail gateway send the link to this address (in a session only)")
				fs.String("slack", "", "invite: have the team's Slack gateway send the link to this person (in a session only)")
				fs.String("msteams", "", "invite: have the team's Microsoft Teams gateway send the link to this person, by their name there or their address (in a session only)")
			},
			Run: runBoard,
		},
		{
			Name:    "inbound",
			Args:    "[accept|hold|refuse]",
			Summary: "show this session's inbound policy, or hold or refuse team messages for this session alone (accept returns to its own policy)",
			Run:     runInbound,
		},
		{
			Name:    "sync",
			Args:    "status",
			Summary: "show the folders this project syncs, the sync engine and the teammates' peers",
			Run:     runSync,
		},
		{
			Name:    "team",
			Args:    "create|join|leave|members|status|reset|revoke-credentials|list|rotate-secret|revoke-member|transfer|owner add <person>|owner remove <person>|move [--team <ref-or-name>] [--on <url-or-host>] [adapter flags]",
			Summary: "create, join, leave and administer a team, list its members, and move it to a Brigade server (`team move --to <server url> --secret-file <path>`) or record where it moved; `team join --label <label> --secret-file <path>` in a checkout that is joined corrects the label the team holds for you; `owner add` and `owner remove`, on a Brigade server, make a person of the board an owner of the team beside you, or one no more, and are run in a terminal; `rotate-secret` and `revoke-member` say which backend they act on, and `--on` names it when this machine has joined the team on more than one",
			Raw:     true,
			Run:     runTeam,
		},
		{
			Name:    "inbox",
			Args:    "[release] [--session <id>] [--all | <message_id>…] | follow [--incarnation <token>] | read [--cursor <token>] | wake",
			Summary: "show and release held messages; follow prints each team message as it lands (a native inbox monitor's command); wake wakes an idle Antigravity CLI session when a message lands in its sink",
			Flags: func(fs *flag.FlagSet) {
				fs.String("session", "", "the Brigade session to list or release for (terminal only)")
				fs.String("cursor", "", "validated continuation from the previous Grok inbox read page")
				fs.String("incarnation", "", "the exact Grok receiver incarnation (follow only)")
				fs.Bool("all", false, "release every held message of the selected sessions")
			},
			Run: runInbox,
		},
		{
			Name:      "hook",
			Args:      "session-start|prompt|stop|session-end [--host codex|grok|antigravity --plugin-root <dir>] | follow --checkout <dir> --config-dir <dir> --state-dir <dir> [--key <n>]",
			Summary:   "harness lifecycle hook entrypoint (Claude Code, Muse Code, Codex CLI, Grok Build, Antigravity CLI); follow is the child a prompt hook starts to follow a team that moved",
			Hidden:    true,
			MultiCall: true,
			Run:       runHookEntry,
		},
		{
			Name:      "watch",
			Args:      "[--sink <file> | --host codex]",
			Summary:   "detached inbound watcher for one session",
			Hidden:    true,
			MultiCall: true,
			Run:       runWatchEntry,
		},
		{
			Name:      "adapter",
			Args:      "<name> <group> <verb> [flags]",
			Summary:   "run a bundled adapter over the BAP/1 protocol on stdio",
			Hidden:    true,
			MultiCall: true,
			Run:       runAdapterEntry,
		},
		{
			Name:      "sync-adapter",
			Args:      "<name> describe|attach|apply|status|detach",
			Summary:   "run a bundled sync adapter over the sync-adapter protocol on stdio",
			Hidden:    true,
			MultiCall: true,
			Run:       runSyncAdapterEntry,
		},
	}
}

// A SyncAdapterFunc runs one bundled sync adapter (docs/sync-adapters.md):
// args are the words after its name — the verb — and it speaks the
// sync-adapter protocol on the real process streams, returning the exit
// status.
type SyncAdapterFunc func(args []string, stdin io.Reader, stdout, stderr io.Writer, environ []string) int

// syncAdapters is the bundled sync adapters, by the name a team file's
// `sync` member gives (folder-sync plan §4.3). internal/app dispatches
// `brigade sync-adapter <name> <verb>` through it.
var syncAdapters = map[string]SyncAdapterFunc{
	syncthing.Name: syncthing.Run,
}

// LookupSyncAdapter returns the bundled sync adapter named name.
func LookupSyncAdapter(name string) (SyncAdapterFunc, bool) {
	f, ok := syncAdapters[name]
	return f, ok
}

// runSyncAdapterEntry is the table's Run for the `sync-adapter` entry,
// which internal/app intercepts before the table, exactly as `adapter`.
func runSyncAdapterEntry(*Context, []string) error {
	return usagef("sync-adapter", "the sync adapter entrypoint is dispatched by the multi-call seam; run `"+Program+" sync-adapter syncthing <verb>`")
}

// Lookup returns the table entry for name.
func Lookup(name string) (Command, bool) {
	for _, c := range commands {
		if c.Name == name {
			return c, true
		}
	}
	return Command{}, false
}

// LookupMultiCall returns the table entry for name when internal/app is the
// dispatcher for it rather than the human command table.
func LookupMultiCall(name string) (Command, bool) {
	c, ok := Lookup(name)
	if !ok || !c.MultiCall {
		return Command{}, false
	}
	return c, true
}

// runAdapterEntry is the table's Run for the `adapter` entry, which
// internal/app intercepts BEFORE the table and hands to the bundled
// adapter's own dispatcher (P2-6): the adapter speaks BAP/1 on stdio and
// none of the human table's flags or envelopes apply to it. Dispatch
// therefore never reaches this function; it exists so the entry is
// Implemented and `help --all` no longer lists it as a placeholder, and
// it answers honestly if a future caller routes around internal/app.
func runAdapterEntry(*Context, []string) error {
	return usagef("adapter", "the adapter entrypoint is dispatched by the multi-call seam; run `"+Program+" adapter supabase|rest <group> <verb>`")
}

// runHookEntry and runWatchEntry are the table's Run for the `hook` and
// `watch` entries, which internal/app intercepts BEFORE the table and
// hands to internal/harness/hook and internal/harness/watch with the real
// process streams and their production dependencies (P3-4, P3-5): a hook
// exits 0 on every failure and the watcher writes nothing to stdout, so
// neither can be run through the table's flag parser and error reporter.
// Dispatch therefore never reaches these functions; they exist so the two
// entries are Implemented and `help --all` no longer lists them as
// placeholders, and they answer honestly if a future caller routes around
// internal/app. The message is fixed text: argv is never echoed (4.5.14).
func runHookEntry(*Context, []string) error {
	return usagef("hook", "the hook entrypoint is dispatched by the multi-call seam; run `"+Program+" hook session-start|prompt|session-end`")
}

func runWatchEntry(*Context, []string) error {
	return usagef("watch", "the watcher entrypoint is dispatched by the multi-call seam; run `"+Program+" watch [--sink <file> | --host codex]`")
}

// invocation builds the harnesscmd.Invocation of one table entry from the
// dispatcher's context: the streams, the environment and the two global
// flags cross as they are; nothing of the flag parser does.
func invocation(cx *Context, args []string) harnesscmd.Invocation {
	return harnesscmd.Invocation{
		Args:     args,
		Environ:  cx.Environ,
		In:       cx.In,
		Out:      cx.Out,
		Err:      cx.Err,
		JSON:     cx.JSON,
		LogLevel: cx.LogLevel,
	}
}

// stringFlag reads a string flag the entry registered.
func stringFlag(cx *Context, name string) string {
	if cx.Flags == nil {
		return ""
	}
	f := cx.Flags.Lookup(name)
	if f == nil {
		return ""
	}
	return f.Value.String()
}

// eachValue is a flag that may be given more than once: every value, in the
// order given. As a string it is the last one, as any other flag's is.
type eachValue []string

func (v *eachValue) String() string {
	if v == nil || len(*v) == 0 {
		return ""
	}
	return (*v)[len(*v)-1]
}

func (v *eachValue) Set(s string) error {
	*v = append(*v, s)
	return nil
}

// eachFlag reads every value of an eachValue the entry registered.
func eachFlag(cx *Context, name string) []string {
	if cx.Flags == nil {
		return nil
	}
	if f := cx.Flags.Lookup(name); f != nil {
		if v, ok := f.Value.(*eachValue); ok {
			return *v
		}
	}
	return nil
}

// stringFlagGiven reads a string flag the entry registered, nil when the
// caller did not give it: an empty value that was typed is not a flag left
// out.
func stringFlagGiven(cx *Context, name string) *string {
	var given *string
	if cx.Flags != nil {
		cx.Flags.Visit(func(f *flag.Flag) {
			if f.Name == name {
				s := f.Value.String()
				given = &s
			}
		})
	}
	return given
}

// intFlagGiven reads an integer flag the entry registered, nil when the
// caller did not give it: a 0 that was typed is not a flag left out.
func intFlagGiven(cx *Context, name string) *int {
	var given *int
	if cx.Flags != nil {
		cx.Flags.Visit(func(f *flag.Flag) {
			if f.Name == name {
				n := cx.Int(name)
				given = &n
			}
		})
	}
	return given
}

// runSessions is the table's Run for `sessions`.
func runSessions(cx *Context, args []string) error {
	return harnesscmd.Sessions(invocation(cx, args), harnesscmd.SessionsOptions{
		All:    cx.Bool("all"),
		Team:   stringFlag(cx, "team"),
		Here:   cx.Bool("here"),
		Member: stringFlag(cx, "member"),
	})
}

// runSend is the table's Run for `send`.
func runSend(cx *Context, args []string) error {
	return harnesscmd.Send(invocation(cx, args), harnesscmd.SendOptions{
		Member:   stringFlag(cx, "member"),
		Summary:  stringFlag(cx, "summary"),
		Invite:   stringFlag(cx, "invite"),
		ReplyTo:  stringFlag(cx, "reply-to"),
		BodyFile: stringFlag(cx, "body-file"),
	})
}

// runWhoami is the table's Run for `whoami`.
func runWhoami(cx *Context, args []string) error {
	return harnesscmd.Whoami(invocation(cx, args))
}

// runDoing is the table's Run for `doing` (card 25).
func runDoing(cx *Context, args []string) error {
	return harnesscmd.Doing(invocation(cx, args), harnesscmd.DoingOptions{Clear: cx.Bool("clear")})
}

// runRename is the table's Run for `rename` (card 174).
func runRename(cx *Context, args []string) error {
	return harnesscmd.Rename(invocation(cx, args), harnesscmd.RenameOptions{Clear: cx.Bool("clear")})
}

// runNote is the table's Run for `note` (card 162).
func runNote(cx *Context, args []string) error {
	return harnesscmd.Note(invocation(cx, args))
}

// notANumber is the word where it is no plain number, and nothing otherwise.
func notANumber(word string) string {
	if _, err := strconv.Atoi(word); err == nil {
		return ""
	}
	return word
}

// runDecision is the table's Run for `decision` (card 162).
func runDecision(cx *Context, args []string) error {
	return harnesscmd.Decision(invocation(cx, args), harnesscmd.DecisionOptions{
		To:      stringFlag(cx, "to"),
		Options: stringFlag(cx, "options"),
		Default: stringFlag(cx, "default"),
		By:      stringFlag(cx, "by"),
		Card:    cx.Int("card"),
		CardKey: notANumber(stringFlag(cx, "card")),
		Close:   stringFlag(cx, "close"),

		GivenBy:      stringFlag(cx, "given-by"),
		BySession:    cx.Bool("by-this-session"),
		Given:        stringFlag(cx, "given"),
		Over:         stringFlag(cx, "over"),
		Replaces:     eachFlag(cx, "replaces"),
		Open:         cx.Bool("open"),
		Since:        stringFlag(cx, "since"),
		DefaultTaken: cx.Bool("default-taken"),
		NotNeeded:    cx.Bool("not-needed"),
	})
}

// runReport is the table's Run for `report` (card 162; the verb is the
// one positional argument).
func runReport(cx *Context, args []string) error {
	return harnesscmd.Report(invocation(cx, args), harnesscmd.ReportOptions{
		Recipients: stringFlag(cx, "recipients"),
		Every:      stringFlag(cx, "every"),
		At:         stringFlag(cx, "at"),
		TZ:         stringFlag(cx, "tz"),
		Only:       stringFlag(cx, "only"),
		Wait:       stringFlag(cx, "wait"),
		To:         stringFlag(cx, "to"),
	})
}

// runWorkItem is the table's Run for `work-item` (card 263; the verb and
// its words are positional arguments).
func runWorkItem(cx *Context, args []string) error {
	return harnesscmd.WorkItem(invocation(cx, args), harnesscmd.WorkItemOptions{
		List:     stringFlag(cx, "list"),
		To:       stringFlag(cx, "to"),
		Each:     eachFlag(cx, "to"),
		Releases: eachFlag(cx, "release"),
		Mine:     cx.Bool("mine"),
		Nobody:   cx.Bool("nobody"),
		Tag:      stringFlag(cx, "tag"),
		Urgent:   cx.Bool("urgent"),
		Onto:     stringFlagGiven(cx, "onto"),
		Closed:   cx.Bool("closed"),
		Later:    cx.Bool("later"),
		Waiting:  cx.Bool("waiting"),
		Comment:  cx.Bool("comment"),
		Decided:  stringFlag(cx, "decided"),
		For:      stringFlagGiven(cx, "for"),
		Answers:  cx.Bool("answers"),
		All:      cx.Bool("all"),
		Out:      stringFlag(cx, "out"),
		NoOpen:   cx.Bool("no-open"),

		NoDescription: cx.Bool("no-description"),
		Over:          stringFlagGiven(cx, "over"),
		Settle:        stringFlagGiven(cx, "settle"),
		Beside:        cx.Bool("beside"),
		Drops:         eachFlag(cx, "drop"),
		Description:   cx.Bool("description"),
		Earlier:       intFlagGiven(cx, "earlier"),
		Project:       stringFlag(cx, "project"),
		Not:           cx.Bool("not"),
	})
}

// runRoadmap is the table's Run for `roadmap` (work item 404; the verb
// and its words are positional arguments).
func runRoadmap(cx *Context, args []string) error {
	return harnesscmd.Roadmap(invocation(cx, args), harnesscmd.RoadmapOptions{List: stringFlag(cx, "list"), Project: stringFlag(cx, "project"), Serves: eachFlag(cx, "serves")})
}

// runBoard is the table's Run for `board` (work item 585; the verb and its
// words are positional arguments).
func runBoard(cx *Context, args []string) error {
	return harnesscmd.Board(invocation(cx, args), harnesscmd.BoardOptions{
		Team: stringFlag(cx, "team"), MoveDone: cx.Bool("move-done"), Clear: cx.Bool("clear"), NoOpen: cx.Bool("no-open"),
		Person: stringFlag(cx, "person"), Email: stringFlag(cx, "email"), Slack: stringFlag(cx, "slack"), MSTeams: stringFlag(cx, "msteams"),
	})
}

// runInbound is the table's Run for `inbound` (card 126; the one optional
// word is a positional argument).
func runInbound(cx *Context, args []string) error {
	return harnesscmd.Inbound(invocation(cx, args))
}

// runInbox is the table's Run for `inbox` and `inbox release` (the verb
// is the first positional argument; the flags are the harness's own, so
// the entry is not Raw).
func runInbox(cx *Context, args []string) error {
	return harnesscmd.Inbox(invocation(cx, args), harnesscmd.InboxOptions{
		Session:     stringFlag(cx, "session"),
		Incarnation: stringFlag(cx, "incarnation"),
		All:         cx.Bool("all"),
		Cursor:      stringFlag(cx, "cursor"),
	})
}

// runSync is the table's Run for `sync status` (card 33; the verb is the
// one positional argument).
func runSync(cx *Context, args []string) error {
	return harnesscmd.Sync(invocation(cx, args))
}

// runTeam is the table's Run for `team` (raw: the verb and the adapter
// flags are parsed by the command).
func runTeam(cx *Context, args []string) error {
	return harnesscmd.Team(invocation(cx, args))
}
