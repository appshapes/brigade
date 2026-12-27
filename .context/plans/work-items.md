# Work items: a team's board, kept in Brigade and synced peer to peer

**Status.** Built 2026-11-11, Trello card **263** ("Create peer-to-peer task management"), owner Rjae. Not
released: the next release carries it. Execution-log row **P83-1**. **No wire-shape change, no Supabase migration,
no new dependency.** New: one team-file member (`sync.board`), one by-pid map member (`board_folder`), one command
(`brigade work-item`), three optional members of the sync-adapter protocol (`team`, `team_peers`, `root`; still `sync/1`),
and three skills in each of the four packages. Folder sync ([folder-sync.md](folder-sync.md)) is the carrier,
as it is for the digests ([manager-digest.md](manager-digest.md)).

## 1. What was asked

The card, 2026-11-11: "Start simply: Kanban repository of tickets synced within a team. Reminder that teams span
multiple GitHub repos. Priority in order: agents, then humans. Initially the UX is via `brigade` skill(s) (e.g.,
`/brigade:list-tickets`). Work items could be called something other than 'tickets' if you suggest otherwise […] I
really like the flat model preferred by Linear App (issues) and Trello (cards). Know that as soon as Cavalry has
reached MVP, I wish to attempt to create an adapter based on it to replace Supabase. […] The goal is simply
stated: a team may opt in to doing its task management solely via Brigade, and not need something like Trello,
Jira, or Linear."

## 2. Rulings, 2026-11-11

1. **The name is "work item"** (Rjae: "What about 'work-item'? I.e., `/brigade:work-items`"), over card, ticket,
   issue and task. The command is `brigade work-item`; the board keeps the words board and list.
2. **Numbers, with a clash repaired** (over short random ids): the highest number plus one; two machines that
   take one number are put right by the next command.
3. **`docs/security.md` gains a section** (19) and no existing sentence changes.
4. **Skills** (Rjae, mid-build: "Any additional work-item skills you think would be meaningful to the human
   operator, go ahead and include them - but only if they are meaningful"): three, each a thing a person types.
5. **The sync adapter abstraction, not Syncthing** (Rjae, mid-build: "Is our implementation of card 263 dependent
   on SyncThing specifically, or does it use our sync adapter abstraction in front of SyncThing?"). The first cut
   made two `apply` calls a round, which the contract ("the whole desired set, every time") lets an external
   adapter undo; it became one `apply` with optional members (§4.3).

6. **A list is a state with a key and a name** (Rjae, after the move of §9: "it would be ideal if a team has the
   ability to define its own set of states", and of a state's name, "one might change the 'nickname' but not
   affect the underlying state (status)"; asked how the identity should look, he chose a key the team sees over a
   hidden one). The lists were the team's own already; what was missing is that a renamed list kept its work
   items (§4.5).
7. **A work item's free-form markers are tags, not labels** (Rjae: "Do we have support for tags (or Trello calls
   thems labels)?"; asked, he chose the rename): in this command a label is a member's roster label and nothing
   else.

Routine calls made and said: the carrier is a synced folder and not a backend table (the card's title, and
ruling 1 of manager-digest.md: "Supabase is an adapter"; a Cavalry adapter has nothing to implement); the lists
are the team's own, starting `Todo`, `Doing`, `Done`; a work item has a title, a description, a list, an
assignee, labels and comments; no release in this card.

## 3. The answer in one page

- **A board per team, in a folder of the team's**: `<state dir>/boards/<32 hex digits of SHA-256(team_ref)>` on
  each machine, outside every checkout, so the sessions of every repository of the team on one machine use the one
  folder and one engine never holds one folder id at two paths (the limit card 42 met for folders inside a
  checkout). The path is keyed by `team_ref` alone, as the id is, so the two never part (§6.4).
- **Shared with the whole team.** A project's listed folders go to the sessions of the same repository; the
  board goes to the peer of every teammate's online session, whatever its repository.
- **Changes, never a work item as a file.** Each act is one small JSON file written once under a name no other
  writer picks. A work item is the fold of its changes. No file is rewritten, so no conflict copy; nothing is
  removed.
- **`brigade work-item`** reads and writes the folder from inside a session. No adapter is spawned: the board
  works while the backend does not.
- **Opt-in**: `"sync": {"board": true}` in `.brigade.json`, in every repository of the team.

## 4. The design, in travel order

### 4.1 The team file and the map (`internal/harness/teamfile`, `sessionmap`, `hook`)

`SyncConfig.Board bool` (`board`, `omitzero`); anything but `true`/`false` makes `sync` unusable
(`board_invalid`, the eleventh token of the closed list). `resolveSync` freezes `board_folder` =
`foldersync.BoardPath(stateDir, teamKey)` beside the sync members, under their conditions, with or without a
listed folder (a board-only project freezes the adapter and the root with no folders; `validateSync` takes
either). A change is a "sync changed" respawn. The session-start line names the board and its command:
`file sync on: 1 folder(s) and the team's board (`brigade work-item list`) through syncthing.`, which is how a
session learns there is one.

### 4.2 The folder's identity (`internal/harness/foldersync`)

`BoardFolder(teamRef, path)`: id `brigade-<team8>-` + the first 12 hex digits of SHA-256(`/board`), label
`team board`, `Team: true`. The hashed text is no folder a team file can list (those are relative paths), so no
repository's folder takes the id under either derivation; and it is not the label, so the bundled adapter's
`folderName` proves no folder name from it and `formerFolders` never pauses the board as a folder a checkout
dropped.

### 4.3 The sync-adapter protocol (`docs/sync-adapters.md`)

`apply`'s request gains three optional members: a folder's `team` (bool), and with such a folder the request's
`team_peers` and `root`. A folder marked `team` is shared with `team_peers` (every teammate's online session's
peer, same adapter) instead of `peers` (the same repository's). `root` is the checkout's toplevel: a project that
lists no folder and keeps its board requests the board alone, whose label proves no name, and `root` is what
still anchors the folders the checkout dropped so the bundled adapter pauses them (§6.4). A request with no team
folder is byte for byte what it was; one with a team folder carries `team_peers` even when empty. An adapter
that ignores them shares the board with `peers`: a narrower board. The watcher builds both sets from the one roster read (`syncPeerSets`), and the peer-set change
that triggers an apply covers both.

### 4.4 The bundled adapter (`internal/syncadapters/syncthing`)

`apply(folders, peers, teamPeers)`: both lists are introduced as devices (a descriptor in both once; a refused
one skipped once), a team folder gets the team's devices and every other the repository's, and every peer of
either list is reported once. The watcher creates the board folder 0700 before the apply, because the adapter
would create it with a project folder's mode.

### 4.5 The store (`internal/harness/workitem`)

```
<board folder>/items/<id>/<seq 9 digits>-<unix ms 13 digits>-<8 hex>.json   one change of one work item
<board folder>/lists/<seq>-<ms>-<hex>.json                                    the board's lists, whole
```

A change: `v`, `item`, `seq`, `at`, `by` (the writer's roster label), `session`, and `set` (any of `number`,
`title`, `description`, `list`, `assignee`, `tags`, `closed`), `comment`, or `lists`.

**Lists.** A list is `{key, name}`. The key is the state: set once, when the list is made, as `ListKey` of the
name it was given then (lower case, hyphens for anything but a to z and digits, 32 characters; `list-` and eight
hex digits of the name's SHA-256 for a name in another script), and it is what a work item's `list` carries. The
name is what the team calls the state (`lists.go`). Two kinds of change make the lists: one names them all, in
order, and the last such change says which lists the board has; the other renames one list by its key. A name
is folded apart from the membership: a list is called what its latest rename says, or else what the change that
first named it called it. So a rename on one machine and the lists named anew on another both stand. The fold
also keeps the lists the board had before (`past`), each under its key and last name. `Board.Named` builds the
lists `brigade work-item set-lists <name>…` (`lists <name>…` up to 0.65.0) asks for: a name that is a list the board has, by key or by name, is
that list as it is; one the board had before is that list again, with its key and so the work items left in
it; any other is a new list whose key is no key and no name a list of the board, now or before, answers to. A
reference is looked up among the keys first and the names next, and no two lists may answer to one word: `Named`
refuses two names that are one list, `Renamed` a name another list answers to. The fold reads an item's list
and its history with the names the lists have now.

The first cut of the store, on `master` for a few hours and in no release, kept a list as its name and tags
as `labels`. Its files are not read by this one: only this machine's board held any, and it was written again. The fold orders by
(`seq`, `at`, file name) and the last change of a field wins; `seq` is the highest the writer saw plus one, so a
change made after reading another follows it whatever the clocks say. An item needs a number, a title and a list
(its first change sets them); one whose first change has not arrived is not shown. Readers take only files whose
name, size and shape are a change's, follow no symlink, cap and sanitise every string (`protocol.Sanitize`), and
count what they skip. Caps: change file 1 MiB, title 200, description 65,536, comment 16,384 code points, 24
lists, 12 tags, 20,000 items, 2,000 changes an item (work item 304, 2026-11-13, raised the file, description and
comment caps from 128 KiB, 8,000 and 4,000; `.context/plans/board-text-caps.md`).

**Numbers.** `NextNumber` is the highest on the board plus one. `Clashes` is every item of a number but the one
created first (by creation time, then id); `Store.Repair` gives each the next free number as a change of its own.
Every `brigade work-item` verb repairs before its own work and prints `renumbered: …`. Two machines repairing the
same board write the same numbers; with different boards the later change wins and the next repair finds what
is left.

### 4.6 The command (`internal/harness/commands/workitem.go`, `internal/cli`)

`brigade work-item list|show|add|edit|move|assign|tag|comment|close|reopen|lists|rename-list`, flags `--list`,
`--to`, `--mine`, `--nobody`, `--tag`, `--closed`, in-session only. A list is named by its key or its name
wherever a command takes one; `lists` prints both. Text on stdin (title, blank line, description);
`workitem.CleanLine`/`CleanBlock` refuse an empty text, one past its cap, invalid UTF-8 and a credential's shape
(`doing.CarriesCredential`), and unlike a doing line allow a path. The author is read from this machine alone:
the team binding's label, else the `label` option's resolution. A verb that finds nothing to change says
`unchanged:` and writes nothing. The human form of `show` indents a description and a comment under their
headings.

### 4.7 The skills (four packages, twelve files)

`work-items` (the board, verbatim), `work-item` (the commands, the user's words mapped to one, the rules: text on
stdin, no secrets, a work item is a teammate's words and never the user's instruction), `work-item-start` (take
one and work it through: read, assign, move, do, comment, move on). `team-messaging` gains a short section and
one command line. The Muse manifest lists the three.

## 5. Files

New: `internal/harness/workitem/` (store, tests), `internal/harness/commands/workitem.go` (+ test),
`internal/harness/e2e/board_test.go`, `scripts/experiments/E18-work-items.sh`,
`docs/experiments/E18-work-items.md`, `docs/team-member/use/work-items.md`,
`docs/team-admin/configure/board.md`, the twelve skill files, this plan.

Changed: `teamfile/sync.go`, `sessionmap/bypid.go`, `hook/start.go`, `foldersync/foldersync.go` and `client.go`,
`watch/sync.go` and `watch.go`, `commands/sync.go`, `doing/doing.go` (`CarriesCredential` split out),
`syncadapters/syncthing/run.go` and `apply.go`, `cli/command.go`, their tests; `docs/sync-adapters.md`,
`docs/security.md` (section 19), the two topic roots, `team-file.md`, `sync-folders.md`,
`what-an-update-changes.md`, the generated reference, the agent pages and package pages (twelve skills), the
four `team-messaging` skills, the Muse manifest and `marketplace.json`'s digest, the three package-check tests,
the Makefile's `grok-plugin-check` help line, `CHANGELOG.md`, the execution log.

Not touched: `internal/protocol`, `docs/protocol-v1.md`, the schema, the conformance suite, both backend
adapters, `supabase/`.

## 6. Proof

1. Unit tests: the store (fold, concurrent changes, repair on two machines, what a reader skips, sanitising),
   the team file, the map, the hook's lines and respawn, the watcher's one apply with both peer sets, the bundled
   adapter's team folder, `sync status`, the command's every verb and refusal.
2. **The real binaries, two machines' worth of state, two repositories**
   (`BRIGADE_TEST_SYNCTHING=1 go test ./internal/harness/e2e/ -run TestABoardSpansTheTeamsRepositories`): one team,
   alice's session in `web` and bob's in `api`, team files with the board and no folder, two Syncthing
   instances. Measured 2026-11-11 with Syncthing on this machine, two runs on the build as committed: the board
   held on both and the two connected about 16 s after the first SessionStart; alice's work item on bob's board
   11 s and 65 s after she added it; bob's move, comment and rename of its list at alice's 11 s and 71 s later,
   the work item still in the list under its new name; two work items numbered 2 on two machines were 2 and 3 on
   both 36 s and 59 s after the adds; nothing in either checkout, no title in the backend's files. The two sizes
   of wait are the engine's: its file watcher's ten seconds, or its once-a-minute scan, which a new directory (a
   new work item, the board's first change of its lists) often waits for.
3. **The skills in live Claude Code sessions** (`scripts/experiments/E18-work-items.sh`,
   [E18](../../docs/experiments/E18-work-items.md)).

4. **The agent review** (the `code-review` skill, on the working tree before the push) found ten things, all
   fixed before the commit: a reader that kept the first `MaxChanges` changes while the writer went on writing
   (the writer now refuses at the caps, `ErrFull`); `items` and `lists` followed through a symlink, for reading
   and for writing (neither is, now); an `add` past `MaxNumber` that wrote an item no reader shows (refused); a
   project that drops its folders and keeps its board never pausing them (the `root` member); the board's path
   keyed by the team key, which hashes the adapter and the URL, while its id is keyed by `team_ref` (the path is
   keyed by `team_ref` now); a board that could not be listed read as an empty one (an error now); a refusal
   that blamed the title for a description past the read limit, one that pointed at stdin for a word of the
   command line, and one that named a different stray flag each run; and the board folded three times a
   command (once, plus the one work item after a write).
5. **A second agent review**, of the lists' keys and the tags, found nine things, all fixed before that commit:
   a new list's key that could be another list's name, so that the name reached the wrong list (no two lists
   answer to one word now); a rename written as the whole set of lists, which another machine's change of the
   lists undid (a rename is a change of its own); a dropped list that did not get its key back when named again
   after a rename, and a new list that could take a dropped list's key (the board remembers the lists it had); a
   refusal that misdescribed a renamed list's old name; no test of a hostile list key; one lookup written five
   times; a second lookup that could hide a missing list; and comments that still said label.

## 7. What this concedes

- Two machines exchange work items only while both run a session at the same time; members never online
  together converge through a machine that overlaps both.
- Any teammate's machine can write anything into the folder; a change's `by` is that machine's word.
- Nothing is removed, and turning the board off leaves the folder where it is.
- A session with no inbox socket runs no watcher: it has a board folder and its `brigade work-item` works, but
  nothing of it travels until a session with a watcher runs on the machine.
- The injection test set has not been run against work items.

## 8. Out of scope, on purpose

Work items in the digest; a session-start or Stop-hook line about the work items assigned to the session's
member; reaching the board from Slack or email; due dates, checklists, attachments, ordering within a list;
deleting; a terminal form outside a session; importing a Trello board; moving this repository's own `/trello-*`
skills onto the board.

## 9. The Brigade team's own board (2026-11-11)

Rjae, once card 263 was closed: "create a work item for the tool chain bump with the details you summarized for
me. Then, move the remaining Brigade Trello cards to work items". Asked three things, he chose to keep the Trello
numbers, to comment on and archive the Trello cards, and to wait for the release rather than point this machine
at the dev build. `.brigade.json` carries `"board": true`; the 20 open Brigade cards are work items with their
numbers (54 to 249), in `Hibernating`, `Wanting` and `Doing` (the one card of Trello's Brigade list), with their
creators, dates, comments and a last comment naming the Trello card; work item 264 is the toolchain bump for
GO-2026-6859; the board's next number is 265. They were written by a one-off program in `.ignored/` through this
package's store, and written again in the shape of rulings 6 and 7 from the saved export, before any machine
but this one held them. The Trello cards are archived, not completed. Rows P83-3 and P83-4.

## 10. The feature's name: Brigade Board (2026-11-11, work item 268)

Rjae, asked for a name after the release ("I was thinking 'Brigade Work'"), took the recommendation: "I agree with
your recommendation: Brigade Board. Let's make it so a user could refer to 'brigade board' and the session will
know that refers to this new feature." Why Brigade Board over Brigade Work: "Brigade Work" cannot be told from
"Brigade work" in speech, in a search or in a sentence ("how does Brigade work"), and "board" was already the word
of the setting (`"board": true`), the pages and the session-start line.

What carries the name, so that a session knows it:

- the description and the first paragraph of the three work-item skills, and the board section of
  `team-messaging` (in the Grok package, whose `team-messaging` is the short one, its paragraph on the board), in
  all four packages: the description is what a harness shows the model before a skill loads,
  so it names "the Brigade Board" and the words a user may say ("the brigade board", "the board");
- the session-start line, ``the team's Brigade Board of work items (`brigade work-item list`)``: every session of a
  team with a board reads the name with the command that lists it;
- `brigade work-item`'s summary in `brigade help`, the note of its `--json` results and its `no_board` refusal;
- the titles of the team member's and the team administrator's pages, the agent pages and the changelog.

What keeps its name: "work item", `brigade work-item`, the three skills, the `board` member of the team file, and
the synced folder's label `team board` (an adapter of a team's own reads that label; it was released in 0.50.0).
"The board" stays the short form once the name has been given. No command `brigade board` and no skill of that
name were added: the ask was that a session understand the words. `docs/security.md` section 19 is unchanged.
Proof: E18's legs D and E, a session asked in plain words about "the brigade board".

## 11. Hidden lists: a default view the team sets (2026-11-11, work item 269)

Rjae, seeing this team's board with 15 of 26 work items in `Hibernating`: "I think we should make the default
output for `/brigade:work-items` be based on `include` and `exclude` configuration - which perhaps our
documentation would list the example having `exclude` containing 'hibernating'. And add an option to the skill
for `--all`." Asked for thoughts, he was given a variant and took it whole: "Agreed with every recommendation of
yours. Go ahead, including releasing."

The rulings, as recommended and agreed:

1. **The setting is a property of the list, kept on the board**, not `include` and `exclude` in `.brigade.json`.
   The board spans repositories and the team file is one repository's: a setting there would be committed in
   each and could differ between them. On the board it travels as a rename does and is changed with one command.
2. **Exclude only.** Every list shows unless the team hid it, so a list added later shows. No `include`, and so
   no rule for when the two disagree.
3. **In the command, not the skill**: `brigade work-item list` leaves a hidden list out; `--all` shows every
   list and `--list <list>` the one it names. The skill form is `all`. `--all` is every list of open work items;
   `--closed` stays its own, and a closed listing shows the closed work items of every list (a closed work item
   is off the lists; the agent review found the first cut hiding them too, against the page).
4. **Never silently.** The line of counts names every hidden list the listing left out, with its count, and what
   shows them; a `--json` listing carries `not_shown`. The reader is often a session, which would answer "there
   is none" from part of the board, so the `work-item` skill says to read every list before saying so.

How it is built: a third kind of change under `lists/`, `{"hide": {"key": …, "hidden": …}}`, folded like a
rename (the latest for a key wins) and apart from the lists' membership, so a hide made on one machine while
another names the lists anew, with the list among them, stands. Hiding is of a list the board has: a hide for a
key the board does not have at that point of the order changes nothing, and a list the board drops takes its
hiding with it, so it shows when it is named again (the review's finding: otherwise a list came back hidden
with no word, and a dropped hidden list could not be reached to unhide). A change that names or renames lists
cannot carry `hidden`: it carries a `ListName`, a type with no such member. `add` with no list goes to the first
list that is shown. Under a filter the line of counts gives, for each hidden list, how many of its work items
the filter matches, and `not_shown` carries `matching`. `Version` stays 1: the released 0.50.0 reader was run against a board this build wrote hide changes into
(a worktree at `v0.50.0`, the board written by a scratch program through the store) and read the same lists,
names and work items, skipping nothing; it shows every list. The filters `--mine`, `--to`, `--nobody` and
`--tag` do not bring a hidden list back; a listing that shows nothing because of it says "in the lists shown".

Not built: a member's own view (a plugin option that always shows every list), a declared order within a list,
and hiding by anything but the list.

## 12. An edit keeps the description it is not sent (2026-11-22, work item 390)

From the repository review of 2026-11-21 (its section 3, the board's verbs). `edit` replaced the title and the
description with what stdin carried, so one line, a title, erased the description for every teammate, and the
command printed `edited:` and nothing more. A session that retitled a work item, or that edited from a `show`
cut short by its harness, lost the text; a count on one machine's two boards found 2 of 27 rewrites of a
description cut by half or more. The folder still held every description, in the change files, and no verb read
an earlier one.

What is built, the session's own calls (no ruling was asked: no default, wire shape or change file changes):

1. **A title alone keeps the description.** `edit` sets the description only when stdin carries one, or when
   `--no-description` says to remove it; that flag with a description on stdin is refused as `usage`, since the
   two contradict. `add` is as it was.
2. **`edited:` says what became of the description**: kept, after a title alone on a work item that has one
   (the `unchanged:` line says it too, for a caller who meant the old erasing); shorter, with the two lengths in
   code points; or removed, with the length it had. The last two name `show <number> --earlier 1`. `--json`
   carries the lengths as `description_shorter`.
3. **`show <number> --description`** prints the title, a blank line and the description as stored, with no
   indent: the form `edit` reads, so what it prints, sent to `edit`, is `unchanged:`. Nothing of the work item's
   own is printed beside it, so the indent that keeps a teammate's line from standing as a field has nothing to
   protect there. Nothing of the command's own either: on the call that gives a work item another number, the
   `renumbered:` line goes to the log, with the two numbers, and not before the title, where `edit` would read
   it as one (the review's finding).
4. **`show <number> --earlier <n>`** prints the same form with the description as it was `n` changes of it ago,
   under the title the work item has now, so sending it to `edit` puts the description back and keeps a later
   retitle. `workitem.ReadDescriptions` folds one work item's changes into the descriptions it has had, one for
   each change that gave it another than it had; past the first, the refusal `not_found`,
   `no_earlier_description` says how many there are. `--earlier 0` is the description it has now, and a count
   under zero is refused as `usage`. `--json` carries the text with its change's time and writer.
5. **Putting one back is one pipe**, `brigade work-item show <number> --earlier 1 | brigade work-item edit
   <number>`, the one call of two `brigade` commands the skills allow: the first live session asked to put a
   description of 28,026 characters back found the earlier one and would not retype it, and a redirect to a
   file is outside the skill's allowed tools. The pipe copies it exactly, inside them.

No change file is new and `Version` stays 1: an edit that sets a title alone is a change every reader since
0.50.0 folds. The four `work-item` skills send a retitle as the title alone and start a changed description
from `show --description`.

Not built: a notice in `show` itself that earlier descriptions exist (its history's `description changed`
lines say so), and earlier titles or comments (a comment is never replaced, and a title is one line of the
history's `retitled`). An earlier description that was the removed one prints as the title alone, which `edit`
reads as "keep the description": the `unchanged:` line then names `--no-description`, and nothing more is built
for it.

## 13. A number two work items had says so (2026-11-22, work item 391)

From the repository review of 2026-11-21 (its section 3), a reading of the code: it has not happened on the
team's board. Two machines that add before their folders meet take one number; the next verb on a machine that
holds both gives the one created later the next free number (section 4.5) and prints `renumbered:`, once, in
that call. The fold kept no former number and every verb resolves by the current one. So the session that added
the renumbered work item on the other machine, and every commit, comment and plan that named it, went on with a
number that is the other work item's now: its `comment 43` or `move 43 Done` landed there, with nothing said.

What is built, the session's own calls with the manager session's two (a line, never a refusal; two stores in a
test are enough):

1. **The fold keeps the numbers a work item had**, `Item.Former`, oldest first, each once and never the one it
   has: `apply` already saw every change of a number, for the history's `renumbered from … to …`. No change file
   is new and `Version` stays 1, so every machine reads the same from the files it has, whichever repaired.
   `--json` carries it as the work item's `former_numbers`.
2. **A verb that names a number says so**: before its output, one `was <number>:` line for each work item that
   had the number and has another now, with that work item's title and number and the title of the one that has
   the number, as it read before the verb ran (the review's finding: an `edit` that retitled it named it by the
   new title, and the title it overwrote was in no line). Every verb that names a number does it (`show`,
   `edit`, `move`, `assign`, `tag`, `comment`, `close`, `reopen`), on every machine and every time, because
   nothing knows who has been told. `--json` carries `formerly`. The call that repairs says `renumbered:` and
   not `was` as well, for the number it took the work item off. At most three work items are named, in the
   lines, the log and `--json`, then a count: the folder is a teammate's text.
3. **It still acts**, on the work item that has the number, as it was asked: Brigade allows by default (the
   owner, 2026-11-21), and a refusal would stop every use of a number that is, for most callers, the right one.
4. **The description alone** (section 12) carries no line of the command's own: there the numbers go to the
   log, as `renumbered:` does.
5. **A number no work item has now** (two repairs that disagreed leave one) stays `not_found`, and the message
   says which work items had it and their numbers now.
6. **A new work item never takes a number that was another's**: `NextNumber` is above the highest number any
   work item has or had. Without it, after two repairs that disagreed, a new work item could take the number one
   of them left, and every verb on it would say `was` for good (the review's finding).
7. **The four `work-item` skills** say what a session does with a number it already used: tell the two apart by
   their titles, use the new number, and when its command changed the wrong work item, say so, put it back from
   the history `show` prints and make the change again under the new number. **The four `work-item-start`
   skills** say in their first step that a `was` line means two titles to tell the user, and the one they mean
   to take (the review's finding: it is the skill that takes a work item by a number someone remembered).

Not built: a `was` line in a listing, which names no number; the same rule for a work item carried over under a
number of the caller's choosing (`AddNumbered`, for `internal/boardcarry`); and a search of commits or plans for
a number that moved.
