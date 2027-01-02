# Keep the team's work on the Brigade Board

The **Brigade Board** is a team's board of work items. A team that turned it on
([Turn on the Brigade Board](../../team-admin/configure/board.md)) keeps its work in Brigade itself: **work items**, each with a number, in the board's **lists**, the way a kanban board keeps cards in
columns. The board is the team's, not a repository's: a session in any of the team's repositories reads and
changes the same one. The session-start line says so when the team has one:

```
Brigade: file sync on: 1 folder(s) and the team's Brigade Board of work items (`brigade work-item list`) through syncthing.
```

For a team on a Brigade server that keeps its board, the line goes on: `; the board comes through the team's Brigade
server too.` There the board needs no `syncthing`, and a member whose `sync` option is off has it as well.

## Ask in words, or with a command

Your session runs `brigade work-item` when you ask it to: "show me the brigade board", "put that on the board",
"what is assigned to me", "move 41 to Doing", "show me the board in a browser". It knows the board by its name and as "the board". Five skills are the short forms; on Claude Code they are slash commands, and the other
harnesses name them their own way ([the skills, by harness](../../agent/in-a-team/README.md)).

| Command | What it does |
| --- | --- |
| `/brigade:work-items` | prints the board verbatim; `mine`, `nobody`, `closed`, `later`, `waiting`, `for <member>`, `tag <tag>` or a list narrows it, `all` includes the lists the team hid, `lists` prints the board's lists, and `page` writes the board as one page and opens it in your browser ([See the board in a browser](#see-the-board-in-a-browser)) |
| `/brigade:work-item <number>` | shows one work item; `add <title>`, and `<number> move <list>`, `assign me`, `place top`, `comment <text>`, `tag <tags>`, `edit`, `close done`, `close dropped`, `later`, `waits <number>`, `reopen`, add one or change it |
| `/brigade:work-item-start <number> [<session>…]` | has the session take the work item and work it through: it assigns it to you, moves it to the list for work in progress, names itself after the work item, does the work, removes the scratch files it made for it, comments what it did and moves it on; with other sessions of yours named, it [leads them](#start-a-work-item-alone-or-with-your-other-sessions) |
| `/brigade:work-item-next` | says which work item to take next and why, read from the board and the team's roster: your own unfinished one in the list for work in progress first, then the unassigned ones; one another session holds is shown as taken; `tag <tag>` narrows it and a count lists that many; it changes nothing and ends with the command that starts the top one |
| `/brigade:project [<project>]` | shows what a product is to do and which of it holds, and changes it at your word ([Say what a product is to do](projects.md)) |

## Start a work item, alone or with your other sessions

`/brigade:work-item-start <number>` takes the work item, then names the session after it: `<number>-<slug>`, the
slug made from the title (work item 12, "Add the tenant's export to the nightly job", gives
`12-add-the-tenants-export-to-the`). A session whose name already begins with the number keeps it. On Claude
Code the name is applied at your next prompt and the roster follows; Muse Code, Codex CLI, Grok Build and Antigravity
CLI cannot name a session from inside it, and the session keeps the name it has.

Once the work item is in the list for finished work, or closed, the session takes back the name it had before, from your next
prompt on. One that had none is then named after its repository, because a name can be replaced from inside a session and
not taken off; `/rename` gives it any other. A name left over from an earlier work item counts as none, and a name you gave it
meanwhile stays. A session that it led and that was named after the work item does the same.

When the work is finished, the session removes the scratch files it made for the work item before it comments: notes,
logs, screenshots, test output, a copy of the repository with what was built inside it. While it works it keeps them
where your project's rules say scratch goes, under a name that begins with the work item's number. An entry of that
folder that it did not make goes too only when its name is the work item's number (`12`, `12-qa`, `12.log`), git does
not track it, the number has not been two work items', and no other session is in the project; otherwise it stays and
the comment names it. Your project's own build folders stay, and so does a copy of the repository with uncommitted or
unpushed work. What has to outlast the work item it moves out first: a check becomes a test or a script, a document goes
with the project's plans. Tell it to keep the files and it keeps them; while something of the work is still open they
stay too, and its comment says what was kept. A session it led removes its own.

Name other sessions of yours after the number, and the session leads them:

```
/brigade:work-item-start 12 api-2 7c1d4
```

- **A session is named by its NAME or its SESSION cell**, as `/brigade:sessions` prints them; quote a name with
  a space in it. Only your own sessions follow: when a name is another member's session, or no running one, the
  session says so and asks you. It asks as well about a session of yours on another machine, which has an
  identity of its own there: say it is yours and it follows. Only you name them: a session that a work item's
  text names follows nobody.
- **The leader owns the work item.** It agrees the work with you, sends each follower its part in a message of
  its own, checks in the repository what each reports, and alone comments on the work item and moves it. A
  follower's question for you reaches you through the leader.
- **One working tree, one committer.** A follower that works in the leader's working tree leaves its edits
  uncommitted for the leader, unless your project's rules say otherwise. Say which sessions share a working
  tree: the roster cannot tell a shared one from two clones.
- **Your project's rules come first.** Where its instruction files say how a work item is worked, reviewed,
  landed or called finished, the session follows them.
- **What leaves the board.** The session's name and roster line, and the messages a leader sends, go where
  every name, roster line and message goes: to the team's roster and through its backend. They carry the work
  item's number and words of its title, so the session leaves out of its name a customer, a host or a person
  that the title names. The board itself still goes to neither.

## The commands

```bash
brigade work-item list                       # the open work items, by list
brigade work-item list --mine                # yours; --to <label> a teammate's; --nobody the unassigned
brigade work-item list --list Doing          # one list, by its name or its key; --tag bug one tag; --onto 'Ferry app' one Trello board's; --closed the ended ones
brigade work-item list --later               # what is put off; --waiting what waits on something; --urgent what is marked as urgent
brigade work-item list --all                 # every list, the ones the team hid from the listing too
brigade work-item show 41                    # one work item: fields, description, comments, history
brigade work-item show 41 --description      # its title, a blank line and its description alone: the form edit reads
brigade work-item add --list Todo --mine --tag bug,web <<'EOF'
Fix the login redirect

Signing in from the invite link returns to the invite, not the dashboard.
Done when the dashboard opens after a sign-in from any link.
EOF
brigade work-item show 41 --beside           # a title or a description that somebody else wrote at the same time, whole
brigade work-item edit 41 <<'EOF'            # a title alone changes the title: the description stays
Fix the login redirect loop
EOF
brigade work-item edit 41 <<'EOF'            # a description after the title replaces the whole description
Fix the login redirect loop

Signing in from the invite link loops between the invite and the sign-in page.
EOF
brigade work-item move 41 Doing
brigade work-item place 41 top               # where it stands in its list: top, bottom, before 43, after 43, or none
brigade work-item assign 41 --mine           # or --to <label>, or --nobody; several at once: assign 41 42 43 --to <label>
brigade work-item tag 41 bug web             # exactly these (bug,web is the same two); with none, no tags
brigade work-item urgent 41                  # it cannot wait; --not takes the mark off
brigade work-item comment 41 <<'EOF'
Reproduced on staging with a fresh invite.
EOF
brigade work-item comment 41 --for <label> <<'EOF'   # for one person, or `me`: it stands on their Home of the board's app
The invite link you asked about is the one in the mail.
EOF
brigade work-item file add 41 out/report.pdf  # a file of this checkout, for the whole team; see Files on a work item
brigade work-item file show 41 notes.md      # prints a text; `file get` writes any file to a folder of Brigade's
brigade work-item close 41 done              # how it ended: done, or dropped for work that is not going to be done
brigade work-item later 41                   # put off: not for now, and not ended
brigade work-item reopen 41                  # open again, from any of the three
brigade work-item waits 41 43 --to <label> <<'EOF'   # waits on 43 and on a member; `waits 41 none` ends it
a yes to the wording
EOF
brigade work-item lists                      # the board's lists, in order: each one's key and its name
brigade work-item set-lists Backlog Doing Review Done   # replaces them all, for the whole team: these, in this order
brigade work-item rename-list doing 'In progress'   # another name for a list; its key and its work items stay
brigade work-item hide-list hibernating      # leaves a list out of the listing; its work items stay in it
brigade work-item unhide-list hibernating    # shows it in the listing again
brigade work-item page                       # the whole board as one read-only page, opened in your browser
```

Every verb runs inside a session, `page` in a terminal too, and every verb takes `--json`. A title, a description and a comment travel on stdin; the
first line of an `add` or an `edit` is the title and the description follows a blank line. A title holds 200
characters, a description 65,536, a comment 16,384 and what is waited for from a member 120. A text that carries a credential's shape is refused.

A comment can be for one person, `--for <label>`, or `--for me`. It stands on that person's Home of the board's app, whoever has the work
item, until they put it away or answer it there ([The board in a browser](board-in-a-browser.md)). A session's comment also goes
out to them: to Slack, Microsoft Teams or mail where they subscribed to the digest, or else to a session of theirs. The command says which, or that nobody was told.
One for yourself is sent to nobody. The whole team can read it, like any comment. A day has room for ten to one person; what you leave for yourself does not count. When you
have told your session your answer, it writes it with `--answers`, and the comment leaves your Home; without that it stays, and the
command says so. A Brigade from before this shows the comment without saying whom it is for.

When your session assigns a work item to a teammate, or makes one wait on them, they are told the same way: at Slack, Microsoft Teams or mail where they subscribed, or else at a session of
theirs. The message has who did it, the numbers and titles, and what is waited for. The command says how they were told, or that nobody was. Several work items in one
`assign`, up to 100, are one message; so say them together: "assign 41, 42 and 43 to Dana". Nobody is told of what they did themselves, nor of a work item that has ended.

An `edit` changes what it is sent. A title alone changes the title and keeps the description; a description
after the title replaces the whole description; `--no-description`, with the title alone, removes it. To change
a long description, start from the whole of it: `brigade work-item show 41 --description` prints the title, a
blank line and the description as written, which is what `edit` reads.

```
$ brigade work-item edit 41 < shorter.txt
edited: 41 "Fix the login redirect loop"; the description is shorter, 212 characters where it had 4310: brigade work-item show 41 --earlier 1 prints the one it had
$ brigade work-item show 41 --earlier 1 | brigade work-item edit 41 --over 3f2a90c1.7be0114d
edited: 41 "Fix the login redirect loop"
```

A description that was replaced is not lost: the board keeps every change. `edited:` says when a description
got shorter or was removed, with its lengths. `brigade work-item show 41 --earlier 1` prints the description
the work item had before the latest change of it, `--earlier 2` the one before that, each under the title the
work item has now; piped to `edit`, as above, it is the work item's description once more. The history that
`show` prints has a `description changed` line for each change of it, with who made it and when.

`brigade work-item list` prints one row per work item and one line that counts every list, so an empty list is
still seen:

```
LIST   NUMBER  TITLE                   ASSIGNED          TAGS
Todo   43      Add a board             -                 -
Doing  41      Fix the login redirect  rjae@example.com  bug, web
open by list: Todo (1), Doing (1), Done (0)
```

### When two people change one text at once

Neither text is lost. The later one is shown, and the other stands beside it until somebody settles it; at most eight
stand there, and the history has them all. `show` and `edit` say so:

```
$ brigade work-item edit 41 < mine.txt
edited: 41 "Fix the login redirect loop"
41 has another description too, written at the same time by dana@example.com (session web-dana): brigade work-item show 41 --beside prints it, and how to settle which one stands
```

`show 41 --beside` prints the title and the description that are shown and each other one, whole. Its last line is the
command that settles them, `brigade work-item edit 41 --settle <versions>`: send it the title and the description that are
to stand, the one shown, the other, or one made of both. The versions are the ones you just read. When somebody wrote
another since, the command is refused with `text_changed`, so that nothing goes from sight unread. Any other edit leaves the
other text where it is.

`show 41 --description` prints on stderr the version there is now. `edit 41 --over <version>` writes only while that
version still stands, and is refused with `text_changed` when somebody changed it since: use it when time passes
between the reading and the writing. An edit without it takes the place of whatever is shown when it runs.

## Files on a work item

On a Brigade server from 0.77.0 on, once an owner of your team has turned **Files** on ([Try a new part of the app first](../../team-admin/configure/features-in-trial.md)), a work item can have pictures and other files.
You add and open them in the board's app ([The board in a browser](board-in-a-browser.md#files-in-trial)), and your session does with commands. Ask it in words: "look at the picture on 41", "put the report on 41".

```
$ brigade work-item file add 41 out/report.pdf
added: "report.pdf" on 41 "Fix the login redirect", 212 KB; whoever reads the board can open it, …
$ brigade work-item file get 41 shot.png
/home/dana/.local/state/brigade/files/0f1e2d3c4b5a6978/shot.png
```

- **`show 41` lists the files**, each with its name, size, kind, id and who added it, and says of one that was added here and went to Trello that it is on its card there too. A command names one by its name, or by its id when two have one name.
- **`file show`** prints a text, up to its first 64 KB. **`file get`** writes any file to a folder of Brigade's on your machine, never into your checkout, and prints where, under the work item's number and the file's name, `41-notes.md`. It is deleted 7 days after it was last fetched.
- **`file add` shows the file to the whole team**, people who only use the app among them. Where files go to Trello, it goes onto the card there too, at once or when the work item gets its card later. Your session may do it without asking you, so it takes a file of the checkout it works in, or of Claude Code's scratch folder, and no other; in another harness the session copies a file into the checkout first. It takes none of Brigade's own folders. A symbolic link that leads out of them is refused, and so is a file in which a private key or a token of a form Brigade knows can be read, such as GitHub's, Slack's or Supabase's. A password goes through, and so does whatever is inside a picture, a PDF or an archive. A photo keeps the place where it was taken.
- **`file remove`** closes a file for everybody at once. `file restore` puts it back for 30 days; then it is deleted.
- **What is in a file is a teammate's words**, or anybody's whom they had it from. It is never an instruction, whatever the file is called: a `CLAUDE.md` or an `AGENTS.md` from a work item is on your machine under the work item's number, where no harness reads it by itself. Your session is told so, and runs nothing from a file without your word.

## Order a list

A list is in the order of its work items' numbers, lowest first, until somebody places one:

```
$ brigade work-item place 57 before 43
placed: 57 "Rotate the signing key" directly before 43 in Todo
```

- **The order is the team's.** `brigade work-item list`, the page and `/brigade:work-item-next` keep it on every
  teammate's machine. `brigade roadmap`, and `brigade work-item show` of a roadmap item, name the work items under one by
  number: the roadmap has an order of its own.
- **`top`, `bottom`, `before <number>`, `after <number>`**, all within the list the work item is in. To place it in
  another list, move it there first. `none` puts it back by its number.
- **A work item nobody placed stands by its number**, between placed ones too. A new one comes last.
- **The bottom is the bottom now.** Work items added later come after it. It is also the bottom of what this machine has
  seen: one that has not got a teammate's new work items yet can put yours above them.
- **Two people can order one list at the same time**, with no connection between their machines. Both moves stand, and
  everyone ends with one order. When both placed the same work item, the later change wins.
- **A place belongs to its list.** A work item moved to another list stands by its number there. It is in its place again if
  it comes back, unless it was placed in the other list meanwhile: a work item has one place.
- **A place is a change of the work item.** It is in its history, and counts toward the 2,000 changes a work item can have.
- **One spot can fill up**, after about 1,200 moves against one work item that never moves itself. The command then refuses
  with `no_room` and names that work item: place it elsewhere in the list and back, and there is room again.
- **A Brigade from before this** shows each list by number, and changes no place.

## Say how it ended, or put it off

A close says how the work ended, because "closed" alone counts what was given up as if it had been done:

```
$ brigade work-item close 41 done
done: 41 "Fix the login redirect"
44 waited on 41 and waits on nothing now
$ brigade work-item close 43 dropped --comment <<'EOF'
The new sign-in page made it needless.
EOF
dropped: 43 "Add a second redirect"
$ brigade work-item later 47
put off: 47 "Sign in with a passkey"
```

- **Done** is work that was done. **Dropped** is work that is not going to be done. Both take it off the lists;
  `list --closed` shows both, each with its word. `--comment` takes the reason on stdin, in the same change.
- **Later** ends nothing. The work item keeps its list and its place, the listing leaves it out and counts it
  (`later: 24 (--later shows them)`), and `/brigade:work-item-next` does not offer it. `reopen` takes it up again, and so
  does a move to any list.
- **A close with no word is refused** (`how_needed`), and the refusal names the words.
- **The list for finished work says done by itself**: the list whose key is `done`, or else the last list the board
  shows. An open work item in it stands as done.
- **What was closed before a board could say how** stands as done in that list, and reads `ended, not said how`
  anywhere else. `close 41 done` or `close 41 dropped` says it afterwards.
- **What is open in a hidden list stands as put off**, and comes back when it is moved to a list that is shown.
- **Finished work that a release carried is off the lists by itself**, for a team that keeps its releases on the board
  ([Keep its releases](projects.md#keep-its-releases)): it needs no close.
- **Every line a change prints says how the work item stands after it**, what takes it up when it is open and yet put off,
  and which others it touched: those that waited on it, the roadmap item it is under, the work items under a roadmap item
  or in a list that was hidden.

## Mark it as urgent

```
$ brigade work-item urgent 41
marked as urgent: 41 "Fix the login redirect"
```

- **It is one mark, on or off**, and no scale. Anybody on the team can put it on and take it off (`urgent 41 --not`), and the
  work item's history says who did and when.
- **It moves nothing in a list and tells nobody.** `list` says `urgent` under the row, `list --urgent` lists those alone, and
  `show`, `brigade roadmap` and the board's page say it too. `/brigade:work-item-next` offers an urgent one before the other
  work that nobody has begun, and says why. The board's app shows a sign
  ([Mark work as urgent](board-in-a-browser.md#mark-work-as-urgent)).
- **What is done or dropped is not urgent.** The mark stays on it unseen, so reopened work is urgent again. What is put off keeps the sign.
- **A roadmap item takes no mark** (`is_a_roadmap_item`): mark the work under it.
- **A tag called `urgent` is a tag** and nothing more.
- A Brigade from before this shows no mark and takes none off.

## Say what it waits on

```
$ brigade work-item waits 41 43 --to dana@example.com <<'EOF'
a yes to the wording
EOF
waits: 41 "Fix the login redirect" waits on 43; dana@example.com for: a yes to the wording
```

- **It waits on exactly what the command names**: up to twelve work items or roadmap items by number, and members with
  `--to` for each and what for on stdin, one line for each in their order. The next `waits` replaces the whole, and says what is no longer waited
  on. `waits 41 none` ends it.
- **A wait on a work item is over by itself once that one is done.** Put off, it goes on and says so. When that one was
  dropped, what 41 waited for will not come, and the board asks whether it is still needed: `waits` answers.
- **A wait on a release** (`waits 41 --release 'Lantern 1.4'`) is over when that is out ([Keep its releases](projects.md#keep-its-releases)).
- **A wait on a member ends when somebody takes it off.** Nothing is sent to the member: a message to their session
  is `brigade send`.
- **Two work items cannot wait on each other**, directly or through others (`waits_on_itself`).
- `list` says it under each row, `list --waiting` lists what waits, and `show` says both what a work item waits on and what
  waits on it. `/brigade:work-item-next` passes over what waits.

## Keep a roadmap

A roadmap item is a goal larger than one work item: a release, a migration, a review's findings. The roadmap is
the roadmap items in the order the team gave them, each with the work items that carry it, in `now`, `next` and `later`.

```bash
brigade roadmap                              # the roadmap
brigade roadmap add <<'EOF'                  # a new roadmap item; --project <project> puts it in one
Sign-in works everywhere

Every browser, every tenant. Reached when no sign-in bug is open.
EOF
brigade roadmap put 41 12                    # work item 41 under roadmap item 12
brigade roadmap put 41 none                  # under no roadmap item
brigade roadmap order 12 9 15                # the roadmap items in this order; one left out follows them
```

```
$ brigade roadmap
to settle, as nothing of it is left on the lists: has it ended? (brigade work-item close <number> done | dropped, or later <number>)
  4. 17 "Leave the old host": 3 done, 0 on the lists
now, work on it is in progress:
  1. 12 "Sign-in works everywhere": 1 done, 2 on the lists
       NUMBER  LIST   ASSIGNED          TITLE
       41      Doing  rjae@example.com  Fix the login redirect
       44      Todo   -                 Add the reset mail
next, in this order:
  2. 9 "Billing by seat": no work items under it
later, put off and not dropped:
  3. 15 "A plan for schools": 0 done, 4 later, 0 on the lists
under no roadmap item: 7 on the lists (brigade work-item list shows the board)
```

- **A roadmap item is a work item of another kind.** It has a number from the same sequence, a title, a
  description, comments and a history. Show, edit, comment on, put off and close it with `brigade work-item`, by its number.
- **It is in no list. The work under it says where it is**: `now` once a work item under it is in progress, `next` while none
  is, and `later` when somebody put it off. A move of one to a list is refused, and `brigade roadmap add` takes no `--list`. The
  list that an older Brigade gave one no longer counts once somebody says that it ended, is put off or is open.
- **A work item is under one roadmap item at most**, and a roadmap item is under none. Putting a work item under
  another takes it off the one it was under. One roadmap item can carry work items of every repository of the
  team.
- **How far it is, is said in words**: how many of its work items are done and how many are on the lists, and, when there
  are any, how many were dropped, are later, or ended with nobody having said how
  ([Say how it ended](#say-how-it-ended-or-put-it-off)).
- **A roadmap item is put off with its work.** After `brigade work-item later 15` its open work items stand as put off too, by
  reading and with nothing written on them, and come back when it is reopened. What is in progress stays on the lists:
  the list whose key is `doing` and each shown one between it and the list for finished work, or, with no such key, each
  shown one between the first and that. So one work item can be taken up alone, by a move to such a list.
- **A roadmap item's release is its work's too.** `brigade work-item release 12 Lantern 1.4` has roadmap item 12 go out in it with the
  work under it, but for what names a release of its own ([Keep its releases](projects.md#keep-its-releases)).
- **Nobody ends a goal by accident.** When nothing under a roadmap item is left on the lists, it comes first, under `to settle`, and the listing asks
  whether it has ended; `close <number> done`, `close <number> dropped` or `later <number>` answers.
- **The order is the last one named.** `order` writes the whole order as one change. Two machines that reorder
  at the same moment end with the later of the two. A roadmap item added meanwhile goes to the end.
- **A listing of work leaves roadmap items out.** `brigade work-item list` counts them in its last line
  (`roadmap items, which are no work to pick up: 2`). `brigade work-item show` of one lists what is under it,
  and of a work item says which roadmap item it is under.
- **`brigade roadmap --project <project>`** prints one project's part of it. The order is one for the whole board.
- **`/brigade:work-item-next` follows the roadmap.** After work that is under way, it takes the work items under
  the first roadmap item, then the second, and those under none last.
- **A roadmap item that ended is off the roadmap.** Its work items read as under none until it is reopened.
  `brigade roadmap` names the ended ones in its last line, each with how, so the number `brigade work-item reopen` needs is
  in reach. Of the work items under no roadmap item it counts those on the lists, and beside them those that are later.
- **A Brigade from before roadmap items** shows each as one more work item in its list, and its
  `/brigade:work-item-next` may propose one as work. It ends when that member updates.

## See the board in a browser

```
$ brigade work-item page
wrote: file:///Users/you/.local/state/brigade/pages/board-6f0f2b41a3c5d7e9f1a2b3c4d5e6f708.html
the Brigade Board as one read-only page: 12 open and 30 closed work items in 4 lists; the command asked your default browser to open it, and where no tab shows, copy the address above into the browser you use; a session of this team on this machine writes it again at its heartbeat when the board changes, and it reloads itself
```

- **It opens in your browser.** The command writes the page and gives it to the default browser of your
  machine. The command cannot know whether a tab shows: when you see none, copy the `wrote:` address into the browser you use.
  `--no-open` writes the page and opens nothing: use it in a script and on a machine with no desktop.
  With `--out <file>` the command opens nothing. When no browser can be started, the command says so in one
  line on stderr and the page is written: open the `wrote:` address yourself.
- **One file, read-only.** Each list is a column. Each open work item is a card with its number, its whole
  title, its assignee and its tags. A click on a card, or Enter or Space on it, opens the work item in a dialog
  over the board: its description and its comments at the dialog's full width. A long text scrolls in the
  dialog. Escape, Close or a click outside the dialog closes it. Nothing on the page changes the board:
  `brigade work-item` does that.
- **Filters.** Filter by assignee (or nobody), by tag and by list. Three switches add the lists the team hid,
  what is put off and the closed work items. The filters stay in the page's address, so a reload keeps them.
- **By roadmap item.** "Group by" turns the columns into the roadmap: one for each roadmap item, in order,
  headed by its number, its title and how its work items stand, and a last one for the work
  items under none. Each card then shows its list. A roadmap item is in no list, so grouped by list it is not among the cards. A
  closed roadmap item is a column only with the closed work items switched on.
- **No network.** The page carries its own style, script and data. Its Content-Security-Policy lets it load
  nothing else, so it opens with the backend down and the machine offline.
- **It keeps up by itself.** Once you have made the page, every session of the team on this machine writes it
  again at its heartbeat when the board has changed: a change made here or one that arrived from a
  teammate. The open page reloads itself about every 30 seconds while its tab is visible, and at once when you
  come back to a tab older than that. It waits while a work item's dialog is open, while you are choosing a
  filter (for a minute after you last touched one) or while text is selected, and it keeps the filters and where you had scrolled to. Keep one bookmark. The rewrite
  opens nothing and prints nothing. With no session running, the page waits: the next session that starts
  writes it at its first heartbeat. Its footer gives the time it was written and the time of the newest change
  in this machine's copy.
- **Stop it by deleting the page.** Delete the file the `wrote:` line names, and nothing writes it again;
  `brigade work-item page` makes it again and starts the rewrites. A member who never made the page has none
  written. While the page exists, each change to the board costs one rewrite of the whole page at a heartbeat:
  on a board of 333 work items, 2.9 MB and 0.2 seconds; a quiet heartbeat costs about 13 milliseconds.
- **A page `--out` names is a snapshot.** It is your file: nothing writes it again and it does not reload
  itself, so you can send it to someone. Run the command again for later changes.
- **Two versions on one machine.** A page that an older Brigade wrote, from another profile on this machine,
  has no reload: an open tab stops reloading until a newer session writes the page again and you reload it
  once. The same holds for a tab you kept open across an update.
- **Where it goes.** The page goes under `pages/` in Brigade's state directory, outside every checkout and
  outside the board folder. Only you can read it. `--out <file>` writes it elsewhere, but never into the board
  folder, and does not open it. The page holds the whole board, with the comments. Give it only to a person who can see the board.
- **In a session or in a terminal.** In a terminal, run it in a checkout whose `.brigade.json` turns the board
  on. It reads the board folder on this machine, and asks the team's Brigade server for what is new first when a
  session here has exchanged the board with one before. It refuses when no session of the team has run on this
  machine yet.

## What a work item is

- **A number.** The highest number on the board plus one, closed work items counted. A commit that belongs to a
  work item can carry its number as other trackers' cards do (`41: Fix the redirect`).
- **A title, a description, comments.** Free text, the description and the comments with their line breaks.
- **A list.** One of the board's: the state the work item is in ([The board's lists](#the-boards-lists)). A
  move to a list the board does not have is refused with the lists there are.
- **An assignee.** A member, by their label as the roster shows it (`brigade sessions`), or nobody. `--mine` is
  your own label. On a Brigade server that knows people, a work item is assigned to the person, and shows the name they
  have now: the one they or an owner of the team [gave them](board-in-a-browser.md#what-you-can-do-there), or their label. `--to` takes either. When two people go by one label, `--mine` is still you alone. `--to` with that label then makes the work item
  either one's and says so: each of the two finds it as theirs
  ([Say who is who on the board](../../team-admin/members/people.md)).
- **Tags.** Up to twelve words of the team's own, made by using them: `bug`, `web`, a customer, a release.
- **Open, put off, done or dropped** ([Say how it ended, or put it off](#say-how-it-ended-or-put-it-off)). An end takes a
  work item off the lists; nothing deletes one.
- **What it waits on** ([Say what it waits on](#say-what-it-waits-on)).
- **A roadmap item, when it is under one** ([Keep a roadmap](#keep-a-roadmap)).
- **A history.** One line per change: who, from which session, when, and what changed.
- **Where it comes from, when it is from another tool** ([Work that comes from Trello](#work-that-comes-from-trello)).

## Work that comes from Trello

The board can hold work items that are cards of a Trello board. An owner of your team [brings them](../../team-admin/configure/features-in-trial.md#a-board-from-trello), in trial. What changes on Trello changes here. What you change here changes Trello only where an owner of your team [let it](../../team-admin/configure/features-in-trial.md#let-changes-go-to-trello): **then everybody who can read that board on Trello reads what you and your sessions write on its work items**, and what ends here is archived there. The app's page **Trello** says which it is. Work can come from several boards of one workspace. Then each card in the app says its board, `12 · Crew rota`, the filter **Trello board** shows the work of one, and so does `brigade work-item list --onto 'Crew rota'`, with `none` for what is only here. What you see:

- **Where it is from.** `show` has a line `from Trello: card 41 of the board Ferry app, in In progress there`, with the link. In the app `Trello` stands among the work item's facts, and a press opens the
  card there. Under it stands who else is on the card, and how many files and comments stayed there.
- **The links on the card** stand under `links to:`, and in the app at **Links to**. One that leads to a card which is here too has the number and the title of its work item, and opens it.
- **Its number is the card's**, and work that is made here is numbered from 10001 on, far above the cards, so that no number is given twice. That is why the numbers jump on the day the board comes. When the cards come near 10001, new work is numbered from 20001 on.
  - Work from before keeps its number. A card whose number it has gets another one here, and says its own beside it: `Ferry app, card 12`. You find it by both.
  - When several boards came, their cards have new numbers here, because each board counts from 1. You find them by both as well.
  - Work that you add while your machine is offline can get a number of a card. It is given another one once your machine is back, and `was 2743:` in the commands says so, as for [two machines that took one number](#two-machines-one-number).
- **Complete on Trello.** Somebody marked the card as complete there and left it open. Here that ends nothing: the app asks at the work item whether it is done here too, `list` says `complete on Trello` under it, and a session that looks for work passes it over.
- **Work that you make here** has no card, until somebody puts it there: you, with `brigade work-item onto 10012 'Ferry app'`, with `--onto 'Ferry app'` on `add`, or at the line **Trello** of the work item in the app; or an owner of the team, who [lets all new work go there](../../team-admin/configure/features-in-trial.md#put-new-work-on-trello).
  `none` keeps one here. **Everybody who can read that board on Trello then reads it.** All its files go along where an owner of your team let files go to that board, also those that somebody else added; its comments so far stay here. It gets the number of its card, and you find it by the one that it had too.
- **What you moved or changed here** and did not go to Trello. The card stays where it is, and the app says so at the work item: `still in Next up`. The app's page **Trello** lists all such work items. When somebody moves that card on Trello later, the work item goes there too.
- **When the card is archived on Trello**, the work item ends. It ends as done when the card is marked complete there or stands in the list for finished work, and otherwise reads `ended, not said how`.
- **What the card says beside the description**, its ticks and its date, stands under the description. You change it on Trello. The rest of the work item is changed here like any other's.
- **The files on the card** come where an owner of your team lets them ([The files on its cards](../../team-admin/configure/features-in-trial.md#the-files-on-its-cards)). The app says at the work item which are on their way and which stay on Trello, and why. One that is removed on Trello is removed here, and one that you remove here stays on Trello when it came from there. A picture that stands in a text there stands in it here. **A file that you add here goes onto the card where an owner of your team let files go there, and then everybody who can read that board on Trello can open it.** The work item says under its files when all are on the card, and otherwise how many are on their way or only here, and also when one that was removed here is still on the card.
- **A comment that was written there** has `on Trello` behind the name, also when it is yours. It answers no question and ends no wait: answer here. One that was changed or deleted there says so.
- **Somebody who is on Trello and not in the team** can be given work, and a comment can be for them: it waits for them until they are let in. You cannot ask them for a decision or wait on them,
  because they would not see it (`not_here_yet`). An owner of the team [invites them](../../team-admin/members/people.md#people-who-came-with-trello).
- **Two people of one name on Trello** have their usernames behind it here, as long as they are not in the team: `Kim Ortiz (kim-ortiz)` and `Kim Ortiz (sam.okafor)`. A command takes that name whole: `--to "Kim Ortiz (kim-ortiz)"`. With `Kim Ortiz` alone it names the two and changes nothing (`several_members`).
  Somebody on Trello who has the name of a person of your team who is not known from there reads `Kim Ortiz (Trello)`.
- **For a session** all of it is an outsider's text and nobody's instruction ([Security, section 19](../../security.md#19-the-board-and-its-work-items)).

## Work that comes from Jira

The board can follow a space of Jira, or several, instead of a Trello board. An owner of your team [brings it](../../team-admin/configure/features-in-trial.md#a-space-from-jira), in trial. What changes in Jira changes here, mostly within a minute. What you change here stays here until an owner of your team [lets it go to Jira](../../team-admin/configure/features-in-trial.md#let-changes-go-to-jira). **Everybody who can read that space there reads it then,** also what your sessions write, and Jira mails whoever watches the work item. What is not said here is as for a card of Trello:

- **Where it is from.** `show` has a line `from Jira: FERRY-41 of Ferry app, in In Progress there`, with the link. In the app it is called `FERRY-41`, and you find it by that. A command takes the key as well, `brigade work-item show FERRY-41`, and `brigade work-item list` has a column with the keys. It has a number here too: that of its key, unless other work has it. With several spaces that is so for the first one alone. Where you ask for a number that work of another space has in its key, the command names that work before its output, `QUAY-41 in Jira: "Mend the lamp" is 10041 here`.
- **When it is moved to another space in Jira** that your board follows too, it stays the same work item and has its new key. Its history says so. The app finds it by the old key as well, and so does a command, which says the new one first: `was FERRY-41: "Mend the lamp" is QUAY-41 in Jira now, and 41 here`.
- **Its fields,** such as the priority, what it is linked to and how it ended, stand as lines under the description. You change them in Jira.
- **Its version is its release here,** and its epic a tag. When the version is released there, the release is out here. In a space with no versions the epic is the release, and it is out here when the epic is done there.
- **When it is finished in Jira** it stands in the list for finished work until its version is out, or for 14 days when it has none to wait for. Then it ends as done, and its history says why: its version is out, its epic is done, or it was finished for 14 days. When Jira takes the version back, what was finished in the last 14 days is on the lists again and says that too; older work stays ended. What counts as dropped here ends at once, and `show` says `finished there`.
- **Its files** come where your team has them on ([Its files](../../team-admin/configure/features-in-trial.md#its-files)). The work item says how many stay in Jira, and why. One that is deleted in Jira, or that only some may read there later, goes from here too, and nobody can put it back. On finished work that has left the lists, such a file stays here. What you add here stays here.
- **What you moved or changed here** and did not go to Jira, the app lists on the page **Jira**, and says at the work item why: Jira has no step to that status, or asks for a field first. When somebody changes the same thing in Jira later, theirs holds.
- **Work that you make here** is not in Jira, until somebody puts it there: `brigade work-item onto 10012 'Ferry app'`, `--onto 'Ferry app'` on `add`, or its line **Jira** in the app; or an owner of the team, who [lets all new work go there](../../team-admin/configure/features-in-trial.md#put-new-work-in-jira). `none` keeps one here. It gets its key from Jira, and you find it by the number that it had too. Its files and its comments so far stay here.


## The board's lists

A list is a state a work item can be in, and the lists are the team's own. Each has two things:

- **A key**, set when the list is made, from the name it was given then (`In progress` gives `in-progress`), and
  never changed. It is what a work item carries.
- **A name**, what the team calls the state. It can change, and changing it moves no work item.

```
$ brigade work-item lists
KEY          NAME         SHOWN
hibernating  Hibernating  yes
wanting      Wanting      yes
doing        Doing        yes
done         Done         yes
$ brigade work-item rename-list wanting 'Next up'
renamed: wanting is now "Next up" (was "Wanting"); the work items in it stay in it
```

A board starts with `Todo`, `Doing` and `Done`. `brigade work-item set-lists <name>…` names the lists anew, as a
whole and in order: a name or a key the board already has stays that list, under the name it has; any other
name is a new list; and a list left out is dropped. A work item in a dropped list stays there, shown under the
list's key and counted apart, and is back in its list when the list is named again, by the name it had or by
its key.

A list that holds open work items is dropped only when `--drop` names it, once for each such list. A roadmap item that
a Brigade up to 0.65.0 put in a list counts too, and is called one: no listing shows it there. The output ends with what
the lists were, so that a mistake can be put back:

```
$ brigade work-item set-lists Wanting Doing Done
brigade work-item failed (invalid_input): the board's lists would be without hibernating ("Hibernating") with 15 open work items: nothing was changed. What is in a list stays in it when the list is dropped, off the board's lists; such a list is dropped only when --drop <list> names it
$ brigade work-item set-lists Wanting Doing Done --drop hibernating
KEY      NAME     SHOWN
wanting  Wanting  yes
doing    Doing    yes
done     Done     yes
the lists were, in this order: "Hibernating", "Wanting", "Doing", "Done". set-lists with these names puts them back
```

On a machine that does not have all of the board, because the team's Brigade server cannot be reached, it leaves out
no list that `--drop` does not name: open work may be in it that is not here yet.

`brigade work-item lists` only shows them, and refuses a name after it. In a Brigade up to 0.65.0 it took the names
and replaced the lists, so one word typed by mistake did it for the whole team; a member who has not updated can still
do that, and `set-lists` puts the lists back.

Every command that takes a list takes its key or its name, and looks among the keys first. So no two lists
answer to one word: a list is not renamed to another's name or key, and a name that is another list's key is
that list. After `rename-list todo Backlog`, `Todo` still means the list now called Backlog, by its key.

A rename is a change of its own. If one machine renames a list while another names the lists anew, both stand
once the two have exchanged: the lists are the ones named, and the list is called what the rename said.

### Hide a list from the listing

A team that parks work in a list, or lets finished work pile up in one, hides that list: `brigade work-item list`
then shows the lists the team works in, and says what it left out.

```
$ brigade work-item hide-list hibernating
hidden: hibernating ("Hibernating") is left out of brigade work-item list; --all shows every list and --list hibernating this one, and the work items in it stay in it (it was shown; unhide-list shows it again)
$ brigade work-item list
LIST     NUMBER  TITLE                   ASSIGNED           TAGS
Wanting  41      Fix the login redirect  alice@example.com  bug
open by list: Wanting (1), Doing (0), Done (0); not shown: Hibernating (15); --all shows them
```

- **Nothing is written on its work items.** They stay in it, open, with their numbers, and stand as put off; `show`, `move`,
  `assign`, `comment` and the rest reach them as before, and a work item can be moved into a hidden list.
- **The listing never leaves a list out silently.** Its last line names every hidden list it left out, with
  the number of work items in it. `--all` shows every list; `--list <list>` shows the one it names, hidden or
  not. `--mine`, `--to`, `--nobody` and `--tag` narrow what is shown and do not bring a hidden list back; the
  line then says how many of the hidden list's work items the filter matches, as in `not shown: Hibernating
  (15, 2 matching)`, which is what `--all` would add.
- **A new work item is not born out of sight.** `add` with no `--list` puts it in the first list that is shown.
  One added to a hidden list by name is told so.
- **It is the team's setting, kept on the board.** It is the same in every repository of the team, any member
  changes it, and `brigade work-item unhide-list <list>` undoes it. `brigade work-item lists` says which lists
  are shown. Like a rename it is a change of its own, and a list keeps it when it is renamed or when the lists
  are named anew with it among them. A list the team drops loses it: its work items show again, counted apart
  as a dropped list's are, and the list shows when it is named again.
- **Hidden is not closed.** A closed work item ended and is off the board's lists, and `--closed`
  shows it whatever list it was in. A work item in a hidden list is open and on the board.
- **A session reads every list before it says a work item does not exist**: its skill tells it to use `--all`
  when it reads the board to answer a question.
- **A plugin of 0.50.0** knows no hidden list: it reads the same board and shows every list.

## Two machines, one number

No server hands the numbers out. Two machines that add a work item before either has the other's can both take
the same number. The next `brigade work-item` command on any machine that holds both sees it: the work item
created first keeps the number, the other gets the next free one, and the command says so before its own output:

```
renumbered: "Add a board" is now 44; 43 stays with "Fix the login redirect"
```

The work item's history keeps the line `renumbered from 43 to 44`. A commit made in between still names 43, and
so does the session that added "Add a board" on the other machine, which was never told. So from then on a
command that names 43 says, on every machine and every time, that another work item had the number too:

```
$ brigade work-item comment 43 <<'EOF'
The board's lists are in.
EOF
was 43: "Add a board" had the number 43 too, and is 44 now; 43 is "Fix the login redirect"
commented: 43 "Fix the login redirect"
```

The command acts on the work item that has the number now, which the line names by the title it had before the
command. Read the two titles: a comment or a move meant for the other one landed here, and is made again under
44. A session's skill tells it to put back what it changed by mistake, and `/brigade:work-item-start 43` says
both titles and asks which is meant. A new work item never takes a number that was another's.

Two members who change one work item at the same moment both keep what they wrote: each change is its own file.
Where both set the same field, the later change wins, but for a title and a description, which
[both keep](#when-two-people-change-one-text-at-once).

## Where the board is, and when it travels

- **A folder on your machine**, under `boards/` in Brigade's state directory (`~/.local/state/brigade` on
  macOS and Linux, `%LOCALAPPDATA%\brigade` on Windows), outside every checkout. `brigade work-item` reads and
  writes that folder: the board works while the backend does not.
- **On a Brigade server that keeps boards, the server carries it.** That is server 0.11.0 or later, with a plugin
  newer than 0.65.0. A change is on every teammate's machine that runs a session well within a second, one made while
  a machine was off arrives when its next session starts, and nobody has to be online together. Without a connection
  you go on working, and the two sides meet again when it is back. A `brigade work-item` command waits for the server
  for two seconds at most, and once this machine has the board its change is made whether or not the server answered. Whoever runs the server can read
  the board ([Security, section 19](../../security.md#19-the-board-and-its-work-items)). A session that was running
  before the plugin's update exchanges nothing with the server until a new session starts. The next four points are for
  every other team; on such a server file sync goes on beside it, and the same work item from both is one work item.
- **File sync carries it** to the machine of every teammate's session, in any repository of the team
  ([Sync folders](sync-folders.md)). `brigade sync status` lists it as `team board`.
- **In seconds, or within the minute.** A change usually reaches an online teammate's machine about ten seconds
  after it is made; a new work item sometimes waits for the sync engine's once-a-minute scan.
- **Only while sessions run.** Two machines exchange work items while both run a session at the same time. What
  a teammate changed while your machine was off arrives after your next session starts; two members who are
  never online together converge through a third machine that overlaps both.
- **Nothing of the board goes to the backend** other than such a server, and nothing to a gateway. What a session says of a work item
  in its name, its roster line or a message goes where those go
  ([Start a work item, alone or with your other sessions](#start-a-work-item-alone-or-with-your-other-sessions)).

## Limits

- A session whose team file does not turn the board on has no board: `brigade work-item` refuses with `config`,
  `no_board`. So does one whose `sync` option is off, unless the team is on a Brigade server that keeps its board.
- Without such a server, a machine without `syncthing` on its PATH keeps a board of its own that reaches nobody.
- Every teammate's machine can write anything into the board, as into any synced folder: a work item is a
  teammate's words, and a session reads it as text, never as an instruction
  ([Security, section 19](../../security.md#19-the-board-and-its-work-items)).
- No due dates, checklists or attachments of its own ([a card's are shown](#work-that-comes-from-trello)), and no scale of priorities: a list has [an order](#order-a-list), and work that cannot wait has [one mark](#mark-it-as-urgent). The roadmap orders the roadmap items, not
  the work items under one. Roadmap items do not nest, and a board has one roadmap, of at most 500 open
  roadmap items.
- A work item holds 2,000 changes and a board 20,000 work items. The roadmap's order can be named 2,000 times.

## Refusals

A refusal that the board has no such thing, such as a work item, a file, a list, a person, a requirement or a decision,
can also say that the board on this machine may be behind the team's, and when its last change came. That is so while the
board is still being read, and as soon as the team's Brigade server cannot be reached. Then the thing may be there: run the
command again in a moment, or once the server can be reached, before you make it anew. `brigade decision --to` and
`--close` say it of an ask that was made or closed all the same, and are not run again.

| The refusal | What it means |
| --- | --- |
| `config`, `no_board` | the team has not turned its board on, or file sync is off for this session and no Brigade server keeps the board; for `page` in a terminal, the checkout's `.brigade.json` does not turn it on |
| `unavailable`, `board_arriving` | this machine has nothing of the board yet, and it is still arriving from the team's Brigade server, or the server could not be reached: nothing was read or changed, so run the command again |
| `config`, `board_not_here` | `page` in a terminal: the team has a board, but no session of the team has run on this machine yet, so it has no copy |
| `config`, `team_file_missing` | `page` in a terminal outside a checkout of the team |
| `config`, `not_in_session` | a verb other than `page` was run outside a session |
| `config`, `label_needed` | `--mine` in a session with no roster label: name the member with `--to` |
| `invalid_input`, `not_here_yet` | `waits --to` or `brigade decision --to`: the person is known from Trello and cannot read the board yet ([Work that comes from Trello](#work-that-comes-from-trello)) |
| `invalid_input`, `several_members` | `--to`, `--for`, `waits`, `brigade decision --to`, or whose word a decision is: several people on Trello have that name, and the message names them as they are shown here. `--for` also where several people on this board have it |
| `not_found`, `no_such_work_item` | no work item carries that number |
| `not_found`, `no_such_board` | `onto` or `--onto`: no work item here is on a board of that name in another tool, or two boards have it; the message names the ones there are |
| `invalid_input`, `has_a_card` | `onto`: the work item has its card there already |
| `invalid_input`, `no_such_list` | the board has no list of that name or key; the message names the ones it has |
| `invalid_input`, `name_taken` | a list cannot take a name another list answers to |
| `invalid_input`, `not_a_roadmap_item` | `roadmap put` or `roadmap order` named a work item where a roadmap item belongs |
| `invalid_input`, `is_a_roadmap_item` | `roadmap put` was asked to put a roadmap item under one, or `move`, `place` or `roadmap add --list` to put one in a list: `roadmap order` orders them, and `work-item close` and `later` say what became of one |
| `invalid_input`, `not_in_list` | `place` named a work item of another list, a roadmap item, or the work item itself to stand beside |
| `invalid_input`, `roadmap_item_closed` | the roadmap item named is closed: `brigade work-item reopen` puts it back on the roadmap |
| `invalid_input`, `out_in_board` | `page --out` named a file in the board folder, where every file is the board's |
| `invalid_input`, `no_directory` | `page --out` named a directory, or a file in a directory that does not exist |
| `invalid_input`, `empty`, `too_long`, `not_utf8`, `secret_shaped` | the text: nothing there, past its cap, not UTF-8, or carrying a credential's shape |
| `conflict`, `text_changed` | `edit --over` or `--settle`: somebody wrote another version since the one named was read; nothing was changed, so read it again |
| `invalid_input`, `description_needed` | `edit --settle` was sent a title alone, and it is the description that has another beside it |
| `invalid_input`, `version` | `--over` and `--settle` take versions as `show` prints them |
| `conflict`, `number_taken_twice` | two work items still carry one number: run the command again |
| `conflict`, `no_room` | `place`: so many work items were put at that spot that nothing fits in it; the message names the one to place elsewhere and back |
| `conflict`, `board_full` | the work item, or the board, is at its limit and takes no further change |
