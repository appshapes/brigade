# The Brigade Board web app (work item 581, under roadmap item 580)

Written 2026-12-23 by the session `worker-brigade-rjae`. This is a design and two measurements. Nothing of it is
built. The owner's rulings are on roadmap item 580 and the advisor's answers are the comments of work item 581;
they are the authority, and this file says how they are carried out. Work item 345 is closed and work item 530 was
not approved: neither is continued here.

**What it gives.** A member of project leadership, who usually runs no coding session, opens one address on the
team's Brigade server, signs in with Google or Microsoft, and reads and changes every work item. The bar is an
experience as good as Linear's, or better.

**In travel order**: a session writes a change (1), the server keeps it (2) and understands it (3), it names a
person (4), a leader is let in and signs in (5), the app shows and changes the board (6), what else has to change
(7), who gets it (8). The measurements are in 9 and the proposed work items in 10.

Each choice here was put to the advisor and is accepted, or is the owner's own: his rulings are the numbered words on
580, the last four (11 to 14) given on the first draft of this plan.

## 1. How a change travels

### 1.1 What stays as it is

The board is a folder of change files, each written once and never changed, and the board is what the files add up
to in one order: the change's sequence number, then its time, then its name. All of that stays, on every machine
and on the server. So two copies that hold the same files show the same board, whatever order the files arrived in.
**The exchange with the server is the union of two sets of files.** There is no other kind of merge.

The server gives each file it accepts a **position**: 1, 2, 3 and so on, for each team. A position says only what a
reader has not seen yet. It never decides the board.

### 1.2 Two requests

| Request | Body | Answer |
| --- | --- | --- |
| `/v1/board/push` | `team_ref`, `changes: [{path, content}]` | `accepted`, `known`, `differs: [{path, content}]`, `refused: [{path, reason}]` |
| `/v1/board/changes` | `team_ref`, `after`, `limit`, `wait_seconds` | `changes: [{path, content}]`, `cursor`, `more`, `reset` |

- **Pushing a file twice is harmless.** A name the server has, with the same content, is `known`.
- **One name has one content: the first the server got.** Any member's machine can overwrite a file in a synced folder
  today. When a machine pushes other content under a known name, the answer is `differs` with the server's copy, and
  the watcher writes that copy into the folder. So all copies end the same.
- **Half a board does no harm.** Nobody can tell the server that a board is whole: a new machine with a half-synced
  folder believes that it has everything. So the server writes nothing that rests on the board being whole. It mends no
  number (1.4), and a person made twice is the same person (4.1). It shows what has arrived, and the rest follows. A
  machine with an empty folder has nothing to push; it reads.
- **`cursor`** is an opaque string: the position, with a running hash of the names and contents up to it. A server
  restored from an older copy of its disk does not recognise it. It then answers from the start with `reset`, which
  tells the watcher to forget what it believed the server has, so that it pushes what the server lost. For our own
  board that costs 4 MB each way and about 2 seconds each. A push answers no cursor: taking one from it would skip
  what others wrote in between.
- **Paths have one fixed form**, checked by the server and again by each machine before it writes: one or two
  directories of `a-z`, `0-9` and `-`, 32 characters at most each and none a Windows device name, then a change's file
  name as it is today. Nothing else is accepted, so no path leaves the folder and no two differ only by letter case.
  The writer follows no symlink, as `store.go` does today.
- **The server hands on what it cannot read.** It accepts any file with such a path, of a change's size, whose content
  is UTF-8 text, and folds only the shapes it knows. So an older server never stands between two newer members. A file
  that is not UTF-8 is refused: no reader takes one.
- **Sizes.** A push and an answer carry as many changes as fit in 1 MiB, always at least one, and 500 at most. A
  change file may be 1 MiB, and JSON's escapes make it longer on the way, so the push path takes a request of up to
  8 MiB, while the server's other paths keep their cap of 1 MiB. The adapter's own caps on the way, 1 MiB in and 4 MiB
  out, become 8 MiB for the two board commands (7.2). The median change of our board is 941 bytes and
  the largest 28 KB.
- **Rate.** One member's installation may push 64 MiB in an hour, a constant of the server's as in ADR 0004. Our
  board is 3.6 MB in all, and its busiest hour had 117 changes. The refusal is `rate_limited`, and the watcher goes
  on later.

### 1.3 Who does what

**The wake-up.** Each session's watcher already holds a waiting `receive`. It gains an optional `board_after`. The
server answers the wait when a message arrives or when the board has moved past that cursor. No second connection is
held.

**The watcher.** One watcher for each machine and team does the exchange, chosen by a file lock that the system
releases when its holder ends; another takes over at its next heartbeat. It:

1. reads what it lacks and writes the files into the board's folder;
2. pushes what the folder has and the server lacks: at its start, when a file appears, and at the heartbeat;
3. keeps, outside the synced folder, a list of the files the server has, with each one's hash, and its cursor. The lock,
   the list and the cursor are kept for each server and team, so a team that moves to another server starts a new list
   and its board is pushed there whole. The list can be lost: reading from the start makes it again.

**A first read is written in bulk**: the files without a sync of each, then one sync, then the cursor. Syncing each file
took 21 seconds for our board on one Mac, against half a second in bulk (section 9).

**The adapter's watch fetches the changes itself** and hands them over in its event, up to 512 KiB as the line is
encoded; a reader drops a line over 1 MiB (BAP/1 4.4.9). Above that the event carries the cursor alone and the watcher
asks. Having the watcher start a command for each fetch costs 131 ms more (section 9).

**The `brigade work-item` command** writes its file into the folder, as today, and then pushes that file itself.
The push has **2 seconds**. Past them the command ends as it does today, with its change made, and the watcher
sends the file. The measured push takes 0.2 seconds.

**A session with no watcher.** A command that reads the board first asks for what is new, within the same 2 seconds, so
its session sees what a leader changed. When a watcher holds the lock, the command does not ask. A command that got
only part of what is new mends no number. On an empty folder that is not filled in the 2 seconds, it says that the
board is still arriving. A file whose push ran out of time is sent by the next command, or by the next watcher.

**Outside a session** every `brigade work-item` verb refuses today, except `page`. That stays: `page` asks for what is
new first, and a member with no session uses the app. The other verbs in a plain terminal are not part of this work.

### 1.4 Offline, and file sync beside it

- **A machine offline** goes on as today: its commands write files. When it is back, its watcher reads and pushes.
- **Two offline writers take one number.** That is mended as today: one of the two work items gets the next number
  and keeps the old one as a former number. **The server never mends a clash
  itself**, because it may hold half a board, where an old clash that was mended long ago shows again. The next command
  of any session mends it, once its machine has read all that the server has. Until then the app shows two work items
  with one number, and its links are right, since they carry the id. A work item added in the app takes the next number
  the server knows, as an offline machine takes the next one it knows. Two machines may mend one clash at the same
  moment. Where their boards are equal both changes say the same; where they are not, the later change wins and the
  next repair finds what is left, as today.
- **File sync goes on beside it, unchanged.** A file that arrived by file sync is pushed like any other, and one that
  came from the server is shared by file sync like any other. A file that came both ways has one name and is one file.
- **Nothing is removed.** A file deleted from one machine's folder is still on the server, and the watcher puts it
  back by reading again from the start.

### 1.5 What decides that a session sends

The owner's ruling: "A team on Brigade Server simply gets it." There is no switch in the team file. A session
exchanges the board when all three hold:

1. the team is on a Brigade server;
2. its board is on (`sync.board`, as today). A team that never turned the board on has none, as today (word 11);
3. the server says it takes the board: `server_capabilities` with `board.exchange`, a new member of the answer to
   `session register`, which every session already asks for. The session keeps it for its commands.

A team on Supabase, a team with no board and a team on an older server send no request they do not send today, and see
nothing.

**A member with `sync: off` gets the board through the server.** That option says that no sync engine starts and no
connection to a teammate's machine opens; both stay true. Today the same option also takes the board away, because
file sync was its only road. More widely: **on a Brigade server the board needs no sync engine at all**, so a machine
with no `syncthing` has it too.

**As built** (work item 584, ADR 0058; the protocol's section 4.4.11 has the shapes). What differs from what sections 1.3
to 1.5 say, or was left open in them, the advisor session having confirmed the choices:

- **A command's 2 seconds are for its reading and its push together**, and not for the push alone; the last 0.7 of them are
  the push's. The first requests of an exchange are small and double in size, so that a slow line gets somewhere.
- **The bulk write ends with no sync at all.** A file lost in a crash is found by the check that reads every file, when a
  watcher takes the lock and once an hour, and is read from the server again. More than 20 files in one answer, or a
  first reading, are written so.
- **A command whose push did not get through leaves word** for the watcher, which looks once a second, so the change does
  not wait for the heartbeat.
- **Reading again from the start waits longer each time**, from 30 seconds to an hour, so that something that deletes a
  file again and again does not have the whole board read at each heartbeat. A folder
  with nothing of the board waits for none of it: the next heartbeat fills it.
- **A file whose content is not the server's is not pushed**: the server's is written over it.
- **A session that ran before the plugin's update exchanges nothing** until a new session starts, because it makes no new
  registration.
- **A watcher gives the lock up while its own watch of the server is down**, so that commands read for themselves then.
- **`page` in a plain terminal asks the server only when a session on that machine has exchanged the board before**; a
  terminal has no registration to say whether the server keeps boards.
- **The notice that the sync engine is missing goes to the log alone** when the board was all there was to sync and the
  server brings it.
- **A command and the watcher can push the same file.** The second push is `known`, and nothing comes of it.

## 2. Where the server keeps it

- **The changes are the truth.** They are kept in one file for each team, appended to, under the server's data
  directory. The folded board is in memory, made from them. There is no database.
- **The log carries every change whole**, before the server answers. The log is what makes a change durable, and it
  is what the planned standby follows, so a standby has the board with no road of its own. One record of the log holds
  104 KiB, so a larger change goes as several records and counts as accepted with the last.
- **The boards are not in the state snapshot.** The state is written whole every 2,000 records, and with the boards in
  it each writing would grow with them. The snapshot names, for each team, the position and the running hash its file
  had. The files are synced to disk before the snapshot is written, because the log lets go of what a snapshot covers.
- **A restart** reads the snapshot, cuts each team's file at the position the snapshot names, applies the log after
  it, and folds the boards. Folding ours takes 30 ms. A file that does not match its hash stops the start with a
  sentence that names it; the server never starts on half a board.
- **A tail that was half written**, after a crash, lies past the position the snapshot names. It is cut off with the
  rest of what follows that position and written again from the log, which holds every change the server answered for.
  An older snapshot, used when the newest cannot be read, works the same way with an earlier cut.
- **The nightly copy** is taken with the server stopped, as `keep-the-server.md` says, so the snapshot, the log and the
  team files in it belong together. It needs no new step: the files are in the data directory.
- **A standby**, when it is built, is given the newest snapshot and, for each team, its file up to the position that
  snapshot names. It then follows the log from there, and writes the team files itself.
- **Bounds.** The readers' own: 20,000 work items, 2,000 changes for one work item, 1 MiB for one change. The server
  relays past the first two and folds as the Go side does. Nothing caps a team's total, as ADR 0004 has it.
- **Removing a team** (ADR 0011) ends its board at once. The server keeps three snapshots and can start from an older
  one, so each team's file has a random name and is deleted only when no kept snapshot names it. **A move away** leaves
  the file until the team is removed.
- **The snapshot gets a new format** as soon as the state holds a board's position, a person, an account, a link or a
  browser's session. A server from before would read the old format and drop them without a word, as its code says of
  the formats before. `keep-the-server.md` says how to go back.
- **The server's backup is now also the board's**, and `keep-the-server.md` says so. Every member's machine still
  holds a full copy, and pushes what a restored server lacks.

**As built** (work item 583, ADRs 0056 and 0057; the contract's section 3d has the shapes). Four things differ from what
this plan says or were left open in it:

- **The server folds no board yet**, because nothing in it reads one. The first work item that does brings the fold.
- **The snapshot is of format 5 only once a team has a board**, so a server on which nobody pushed can still go back.
- **Any content that is not one whole JSON document is refused** (`not_json`), not an empty file alone: the first
  content of a path stays for good, and a file cut short would be written over every good copy.
- **A removed team's file goes when no kept snapshot has its name in it**, read from the snapshots themselves.

## 3. The board's rules, written a second time

### 3.1 What is written twice

All of `internal/harness/workitem` that makes a board from files, and all that makes a change: reading a change,
sanitising its text, folding, the lists, the roadmap, clashes and next numbers, and every act of the writer. Not
written twice: files, locks, the page, the listing.

**Measured** (a complete copy in scratch): 1,258 lines of Rust, formatted, and 242 generated lines of Unicode tables,
beside 1,039 lines of Go in the package and 182 of the sanitiser (code only, without comments, blank lines or tests).
Two new crates, `unicode-normalization` and `tinyvec`, named in `server/deny.toml`. The tables are generated from
Go's, because Go and Rust must agree on the Unicode version: a move of Go to a new one means generating them again,
and the test fails until it is done.

### 3.2 What holds Rust to Go

One set of test boards, in two parts:

1. **A fixed set**, committed in `internal/harness/workitem/testdata/boards/`: small folders, each with one rule in
   it, and beside each the board the Go side makes of it, as JSON. A `make` target writes the expected JSON from the
   Go code. `make test` writes it again in memory and fails when the committed files differ, so a changed rule lands
   with the set written again in the same commit. `cargo test` reads the same files and fails when Rust gives another
   board, so a rule changed in Go alone turns the `server` job red. The Go side reads nothing under `server/`.
   **The writer is held by the same set**, in a second half: a board, an act, a time and the eight random bytes, and
   beside them the exact file that Go writes, or its refusal. It covers the next number, the repair, every limit and
   the texts that are refused. Both sides must give the same bytes.
2. **A random set**, made fresh by a small Go tool and compared in `make server-test`, whose CI job has Go already:
   1,500 boards, a new seed each run, the seed printed. A board that differs is added to the fixed set.

**What the prototype showed.** With 4,500 random boards over three seeds, none differ in the end. The first run of the
second seed did find a difference that the first seed and our real board had not: a change dated in the year 0. So the
random part earns its place. Eleven faults planted in the Rust rules, one at a time, against 400 boards: ten were
found, and the eleventh changes nothing, because a later step repeats the one it removed. In the other direction, Go
read all 2,856 files that the Rust writer made; that shows that they can be read, not that Go would have written the
same, which the second half of the fixed set is for. Our real board (343 work items) folds the same on both sides.

**As built** (work item 582, ADR 0055). A case is one JSON file, not a folder: its rule, its files, the acts upon the
board and Go's answers, so that a rule can be read in one place and a board at a cap stays short. Each act has the
author's bytes of randomness beside it, eight for a new id and four for a file's name. Unicode is held apart from the
cases, by a hash for each fact over every character, and `unicode-normalization` is pinned to Go's version of it. The
reader takes many files at once (`Board::put`) and folds each work item they touch once, and says which of them were
new.

## 4. A person

Today a change names its writer and its assignee by a free text, the roster label. A leader in the app has no
installation, and a label can change, so a person gets an id.

### 4.1 What a person is

- **The id** is made by the server, one for each person of a team. It never changes, whatever becomes of the label.
- **A person has** a display name, labels, installations (what the contract calls principals) and accounts.
- **People are change files too**, under `people/<id>/` in the board's folder: the id, the display name, the labels.
  They travel and fold as the rest does. Older versions ignore the directory.
- **The accounts and the installations stay on the server.** What Google or Microsoft returns is never written to a
  file of the board.
- **The person a label stands for.** The server makes one for each different label, letter case aside: the labels of the
  team's members, and those the board's changes carry. That person's id is made from the label, so making it twice, on
  half a board or on another server, gives the same person. Every other person has a random id.
- **A label that was once a person's stays that person's**, also when they have changed it or left. So their old changes
  go on reading as theirs, and no second person ever gets the id made from it.
- **An installation with no label** (the plugin's `label: none`) has a person of its own, with a random id, shown as the
  roster shows it. No two share one because both labels are empty.

### 4.2 What a change carries

`by_id` and `assignee_id`, beside today's `by` and `assignee`, which stay. A reader that knows the ids shows the
person's display name of now; an older one shows the label, as today. **A change written before** has labels only, and
is read through the people's labels: a label that is one person's is that person, and any other is shown as it is.
**When two people go by one label** (4.4), the second person's file says since when. A change with the label alone is
the first person's when it is from before that time. When it is later it is nobody's in particular: it shows the label,
and a filter by either person finds it. No old file is changed. A session learns its member's own id
from the answer to `session register` and keeps it on the machine for work offline: a label cannot tell it, when two
people go by one. Until it has an id it writes the label alone.

### 4.3 What is a claim, and what the server holds

Said once, for the whole design:

- **What is in the board is a claim, for display.** Any member's machine can write any file into the folder, a
  `people/` file included. It can change the name shown for a person, and it can say that a change is someone else's.
  This is so today for every change, and the page shows a label with no mark, as the roster does (the owner's ruling
  of 2026-11-09, card 193).
- **What the server holds decides who may sign in:** which account and which installation, by a
  confirmed tie (4.4), is which person.
  No file changes that. A member's machine cannot let anyone in, join two accounts or take over a person by writing a
  file.

### 4.4 Two people with one label

A label is only what a member typed, and a member can change it by joining again. So **a label never gives anyone a
person's account or past**. What does is a **tie** between an installation and a person, which the server records once
and never works out again from a label or a time of joining. There are two kinds:

- **A shown tie** is made when the server makes a person: to every installation that has the person's label at that
  moment. It decides what is shown, and that these installations may give the person its first account.
- **A confirmed tie** is made by a sign-in or by the team's owner. An account stands on nothing else.

What follows from it:

- **The person's first account** comes from the own link of an installation that the person was made from, or from the
  owner. A member with several machines opens the app from any of them; the others are confirmed when their own links
  are opened with the same account.
- **Any other own link** lets its member in at once as a new person, with the same label if that is theirs, unless the
  sign-in is with an account that a person already has: then the installation is confirmed as that person's.
- **A new installation** makes a new person when nobody has, or ever had, its label. Otherwise it is tied to nobody
  until its member signs in, as a new person, or the owner says who it is. Whether someone had the label is read from
  the server's record of members, those who left included, and from the board.
- **A label that the board brings later**, when an installation is already tied to that label's person: changes from
  before that installation joined are not counted as that person's past. They show the label, and wait for the owner.
  Until then a filter by that label's person still finds them, "mine" included, so nobody loses sight of a work item.
  This is the ordinary case and not a rare one: our own board has changes from before 2026-11-13, when our installations
  joined the server. They wait in the owner's one list (4.5), confirmed in the same act.
- **A changed label** changes what the installation's own person is called, and moves nothing.
- **When an installation leaves,** its person keeps the past, and no label brings that person another installation.
- **The owner settles the rest**, in the app or with a command, in a terminal or in a session (ADR 0062): join two persons (`brigade board join`), or part an
  installation from one (`brigade board part`). That
  is for a member whose old machines are gone, and for a name that only the board's past knows.

So a member who joined long before Dana, takes her label and opens a link before she does gets in as a second Dana with
no past, and she is Dana; and the same after she has left. One gap is left: a member who already had her label at the
moment the server made the persons. The first of the two to sign in is then Dana, and the owner parts them.

**The owner in the app** is the person that the owner's installation is confirmed for, never one with the owner's label.

A member with both a Google and a Microsoft account adds the second one in the app, while signed in.

**Two persons that are one human** also come about when a member's two machines have different labels. The same rule
joins them: when the second machine's link is opened with the first person's account, that installation becomes the
first person's. If the second person then has no other installation and no account, a line that says the two are one waits
for the owner, and everything it did reads as the first person's once they confirm it (ADR 0061; until 2026-12-24 this
section had the sign-in join them). Two persons that each have an account are joined by the owner alone.

### 4.5 A team that moves to another server

The ids go with the board, in `people/`, so names and history survive. Accounts do not: they belong to the server that
saw the sign-in. At the new server the members' installations join as they do today, and leaders are invited again.

**Every team that moves in is settled by its owner**, from another server or from Supabase, with `people/` files in its
board or without. Its members arrive one at a time, each under a label its own machine sends, so who comes first says
nothing. So, in such a team:

- a label ties nobody: every installation waits in one list, with the person its label names;
- the owner confirms the list whole or line by line, in the app or with `brigade board people`, which prints it, and
  `brigade board confirm [<line>…] [--move-done]`, and adds to it who arrives later, until
  they say that the move is done. From then on the rules of 4.4 hold;
- the app puts the list before the owner at their first sign-in, filled in, so that one act confirms it all. The changes
  that wait by 4.4 stand in the same list, in a team that did not move too;
- lines whose label two or more installations have stand apart from the rest, and confirming the whole list leaves
  them out: each is confirmed by itself, so that no wrong one passes unseen;
- until a line is confirmed, that installation gives the label's person no account and gets none of its past. Its member
  can sign in at once all the same, as a new person, and the owner's word joins the two;
- the owner's own installation needs nobody's word: the server knows it.

The page about moving says so.

**As built** (work item 585, ADR 0059; the contract's section 3e and the protocol's 4.4.12 have the shapes). What differs
from the text above, or was left open in it, the advisor session having confirmed the choices on 2026-12-24:

- **A team that a server kept before it knew people counts as one that moved in.** The server never recorded whether a team
  was taken in, so it cannot tell. Our own team is one: its owner confirms the list once.
- **At the making, a label that a member who left had too ties nobody.** 4.4's "every installation that has the label"
  would give a later member the past of one who left.
- **The first person's file says from when a label is shared**, and not the second person's: an installation that waits
  has no person and no file, and its changes would else read as the first person's.
- **`assign --to` with a label of two people writes the label alone** and says so in a line after the one it prints today.
- **A line of the owner's list has a short key** that stays the same, and not a number that shifts.
- **A team whose board is not on the server has no persons**, and nothing asks.
- **`confirm` and `join` refuse inside a session; `people` and `part` run there.** It is the advisor's ruling, for the
  owner to overrule; the other way is one line.
- **The id a session writes is what its registration answered.** It is kept for that session alone, so one that runs while
  its member is confirmed writes the label until it ends.
- **An owner whose own label two people go by waits as anybody does** after a move, and confirms their own line.
- **A file says nothing of a person who has an installation**, and that a person is another is a line for the owner: the
  review found that a member's file could else hand a confirmed person to somebody. So two persons joined at the old server
  are two at the new one until its owner confirms the line. The server writes its own word after a file that says otherwise.
- **What 4.4 says of sign-ins and accounts is work item 586's.** Until then a tie decides what is shown, and whose id a
  session writes.
- **The stand-in server leaves section 3e out**, so C-58 and the tests of the people run against the server itself.

## 5. Letting a leader in

### 5.1 The invitation link

- **Who can make one:** a member with Brigade, by a command; and anyone in the app, a leader who was invited included
  (word 13). The server records who invited whom, so every person traces back to an installation that came in through
  the join secret, however many invitations lie between.
- **How:** `brigade board invite 'Dana Li'` makes the link, in a session or in a terminal in the team's checkout.
  `brigade board open` opens the app for the member who runs it, making a link for that member when one is needed. In
  the app: a name, and a button that copies the link.
- **A member's own link** lives 5 minutes and is not printed where a browser can be opened. An address given to the
  system's opener stands on a command line, where a secret may not be, so the command writes a small page that only
  this user can read, which goes on to the link, and opens that file, as `brigade work-item page` opens its own.
- **For whom:** a new person. A link for a person the board already names is the owner's to make, because it gives that
  person's past to whoever opens it. A person who has an account needs no link; the command says so.
- **What it is:** `https://<server>/app/join#<secret>`. The secret stands after the `#`, so it is not sent in the
  request for the page and no proxy's log or link preview has it. The page sends it in a request body. The server
  keeps its hash.
- **Where it may appear.** The link lets one person in, once, so it is a secret until it is used, and what a command
  prints inside a session is in that session's transcript:
  - in a terminal, once, on stdout;
  - in a session, never on stdout: the command writes it to a file outside the project that only this user can read, and
    prints the path. Or it hands the link to the team's mail or Slack gateway (`--email <address>`, `--slack <name>`)
    and prints that it did. The gateway then holds it as it holds any message, and so does the server;
  - in the app, behind the button that copies it;
  - never in a log, on the board, in the digest, in `describe` or on a command line.
- **How long:** 7 days, one use. It is used up when the sign-in completes, not when the link is fetched, so a mail
  scanner that opens it spends nothing. The maker and the owner can withdraw it before that.
- **A member's own link asks first.** It also confirms an installation as someone's, and a member could send theirs to a
  colleague. So before the sign-in completes the page names the installation, by its label and the time it joined, and
  asks whether it is theirs. Without a yes nothing is tied and the link is spent.
- **Whose word it stands on:** the maker's. When the link is opened, and again when the sign-in completes, the server
  checks that the maker is still let in, by an installation in the team or by their own access to the app, and that
  their secret version has not been swept (5.4). So whatever ends the maker's access ends the links they made.
- **What it proves:** that the person who opened it had the link. The one who makes it sends it to the right person;
  the app shows them who then signed in, and with which address.

### 5.2 Signing in

The server is an ordinary web client of both providers: the authorization code flow with PKCE, a state and a nonce,
and a client secret. It asks for `openid`, `profile` and `email`, and keeps no token of the provider's. An account the
server does not know, with no link, is told to ask a teammate for one, and nothing is stored about it.

**A provider is an entry**, and the first version has two. An entry is its issuer, how an account's key is made from its
token, its client's configuration and its redirect address. A person, a link and a browser's session know an account
only as the entry's name with the key, so a third provider is one more entry and changes none of them.

**The key of an account**, and what the server may rely on:

| | Google | Microsoft |
| --- | --- | --- |
| Key | `sub` | `tid` with `oid` |
| Email | a label, never a key | a label, never a key |

Microsoft's own words, read on 2026-12-23:

- On `email`: "This value isn't guaranteed to be correct and is mutable over time. Never use it for authorization or
  to save data for a user." ([ID token
  claims](https://learn.microsoft.com/en-us/entra/identity-platform/id-token-claims-reference))
- On the key: "use the immutable claim values `tid` and `oid` as a combined key for application data and determining
  whether a user should be granted access." ([Claims
  validation](https://learn.microsoft.com/en-us/entra/identity-platform/claims-validation))
- `sub` would also be a key, but "is unique to an application ID": an operator who registers the server again would
  lock everyone out. `oid` is the same for every application, and needs the `profile` scope.
- Someone who is a guest in several organizations has a different `oid` in each: "they're considered different
  accounts". Such a person signs in to the same organization each time, or adds the second account in the app.

**So the server relies on `tid` and `oid` alone.** The address is shown beside a person's name and to whoever made
the link, and nothing is decided by it. The server checks each ID token: its signature against the provider's
published keys, the audience, the expiry, the nonce, and the issuer. For Microsoft the issuer is
`https://login.microsoftonline.com/{tid}/v2.0` with the token's own `tid`, and the signing key's own issuer is checked
too: "Applications using the v2.0 tenant-independent metadata need to validate the signing key issuer"
([access tokens](https://learn.microsoft.com/en-us/entra/identity-platform/access-tokens)).

**Not settled by those pages:** what `oid` is for a personal Microsoft account. Item 5 of section 10 signs in with one
for real before the server accepts them.

Not read: Microsoft's page on moving away from the email claim. Its address returned another page on 2026-12-23. The
two pages above say what this design needs.

### 5.3 What the operator does

Once for each server, with one provider or both:

1. The server needs a public name and a certificate that browsers trust. A pinned self-signed certificate serves
   sessions and cannot serve the app. Google too: "Hosts cannot be raw IP addresses."
   ([redirect rules](https://developers.google.com/identity/protocols/oauth2/web-server)).
2. At Google: a project, its consent screen, published (one left in testing admits only the users it names, 100 at
   most: [publishing status](https://support.google.com/cloud/answer/15549945)), and an OAuth client of type web, with
   the redirect address `https://<server>/app/signed-in/google`.
3. At Microsoft: an app registration, for one organization or for all accounts, with
   `https://<server>/app/signed-in/microsoft`.
4. Each client secret in a file outside the data directory. A JSON file given with `--app-config` holds the public
   address and a list of providers, each with its name, its client id and the **path** of its secret, and for Microsoft
   optionally the one organization to accept.
   This is the pattern of `--gateway-config`.
5. A Microsoft client secret lasts 24 months at most, and Microsoft recommends less than 12
   ([credentials](https://learn.microsoft.com/en-us/entra/identity-platform/how-to-add-credentials)). When it ends, new
   sign-ins with Microsoft fail and say why, and people already signed in go on. The operator may put the end date in
   the file; the server then warns in its log 30 days ahead.

The server must be able to reach the two providers over HTTPS. Without `--app-config` it offers no app, and holds the
board all the same.

### 5.4 The browser's session, and how it ends

- **A cookie** that scripts cannot read, sent over HTTPS only and to this host only (`__Host-`, `HttpOnly`, `Secure`,
  `SameSite=Lax`). The server keeps its hash in its state, so a restart signs nobody out. A request that changes
  something must also carry the app's own header and come from the app's own origin.
- **30 days**, then the person signs in again. There is no shorter idle limit. "Sign out everywhere" is in the app.
- **Membership is checked at every request.** The owner removes a person with `brigade board remove <person>` or
  in the app. Their sessions, their accounts and the links they made and nobody has opened end at once, and a request
  that waits is answered within a second, as a `receive` is. Until the owner lets them in again, their installations
  make no link, for themselves or for anyone else. It ends their access to the app and nothing else: the command names
  the installations that are still in the team, each with the `team revoke-member` that ends it. **A removed
  person who still holds the join secret** can join again as a new installation and make a new link. To keep them out,
  the owner bans their installations and rotates the secret, as for any member today; the command says so.
- **`team revoke-member` on one of several installations** ends that installation, and the app goes on, because the
  person is still a member by another. When it was the last one of a person who came in with Brigade, their access to
  the app ends with it. Leaving the team does the same. People they invited stay, and the owner's list says who
  invited whom.
- **After a rotated join secret**, `team revoke-member` by secret version reaches the app too. A person let in by a
  link carries the secret version its maker had when the link was made: the maker's installation's own, or, for a
  maker who was invited, the one they carry themselves. So the version of the installation a chain starts at goes down
  the whole chain, and the sweep ends everyone the holder of a leaked secret let in, however long the chain is, with
  every link they made. A person who also has an installation that joined later stays; whom they invited before that
  does not, and is invited again. It also ends the leaders whom honest members with that version invited: those
  members join again with the new secret, and invite again. The command and the app say whom the sweep ended and who
  had invited each, so that they can be invited again. **The owner is left out**, as today, and so is everyone whose
  chain starts at the owner's own installation: that is the one hand the leak did not reach.
- **The operator's command that takes a team back** ends every membership, and so every person's access to the app and
  every link.
- **What it does not catch:** an account closed at Google or Microsoft keeps its session until the 30 days are over.
  When someone leaves, the owner removes them here too.

**As built** (work item 586, ADR 0060; the contract's section 3f and the protocol's 4.4.13 have the shapes). What differs
from the text above, or was left open in it, the advisor session having confirmed the choices on 2026-12-24:

- **An account stays let in** while its invitation stands, or while its person has an active installation whose tie is
  confirmed. A tie that a label alone made keeps nobody in, and a sign-in by an installation's own link confirms its tie.
- **A member who waits for the owner is a new person at once** when they sign in, and a line that says who they may be waits
  for the owner, to be confirmed by itself.
- **A link opened by somebody who is in the team already is not spent**, and lets nobody in.
- **A removal holds for a joined person**: when one of two persons who are joined was removed, both are out until the owner
  invites them.
- **Personal Microsoft accounts are refused** until the operator's file says `"personal_accounts": true`, because what `oid`
  is for one is not measured (5.2).
- **In a session** `open`, `invite` and `withdraw` run, and `remove` and `invite --person` refuse, as `confirm` and `join`
  do. It is the advisor's ruling, for the owner to overrule.
- **`--email` and `--slack` need a session**, since a gateway takes a message from one. An invitation whose message did not
  go out is withdrawn.
- **An account's number is kept as a hash.** The name and the address are in the server's state and in no log line.
- **A sign-in that has begun is a sealed cookie** in the browser, for 10 minutes, and nothing at the server. A restart ends
  those that have begun. The state's key is made at each start.
- **The client secret is read at each sign-in**, so a new one needs no restart.
- **A server without `--app-config` answers the four requests `app_not_set_up`**, so that the command can say who sets it up;
  an older one answers `not_found`, which the adapter calls `server_lacks_board_app`.
- **A team has at most 500 invitations that nobody has opened.** An own link is not counted, so nobody can fill the list and
  keep the others out.
- **A link for a person who has an account opens nothing**, and `remove` ends every link for the person.
- **Whoever owns the team is never out**: a removed person who becomes the owner, or turns out to be them, is let in.
- **Somebody who was removed can be invited again by anybody in the app**, as a new person; the owner's list shows it.
- **No file of the board says anything of a person who has an account, is invited or was removed**: the review found that one
  could else make an invited account the team's owner, in a team that is moving in.
- **Of a Microsoft account the name it signs in with is shown**, and not its email address, which its organization can write
  as it likes.
- **No sign-in joins two persons**, and an account goes with a parted installation only when it came by no other that is
  still its person's (ADR 0061, from QA's finding: a colleague's yes to a member's own link gave them that member's past).
- **Each of two newcomers with one label has a line** for the owner, not only the first.
- **The app is one plain page** that says who is signed in and in which teams, with `me`, `invite`, `withdraw`, `remove`,
  `sign-in` and `sign-out`. `invite`, `withdraw` and `remove` have no button yet. The board itself is work item 587's and
  591's, and the owner's list in the app 588's.
- **The stand-in server leaves section 3f out**, so C-59 and the test of the app run against the server itself.
- **Open: a real sign-in with each provider**, and with a personal Microsoft account, on a test server that the owner
  registers.

## 6. The app

### 6.1 Its requests

All under `/app/api/`, for the browser alone and outside the frozen contract: the app and its server are always the
same release.

- `board`: the folded board, without descriptions, comments and history. For ours that is 135 KB, 27 KB compressed;
  the whole board is 3.7 MB and 1 MB compressed.
- `item/<id>`: one work item whole. `search`: over titles, descriptions and comments, on the server.
- `changes`: waits, then answers with the **folded** work items that changed. The browser never folds, so the rules
  are not written a third time.
- `act`: one change: add, edit, move, assign, tag, comment, state, waits, lists, roadmap (`close` and
  `reopen` until ADR 0068). The server writes the
  change file with the Rust writer. Each act carries an id, so one sent twice is done once.
- `people`, `invite`, `withdraw`, `remove`, `join-persons`, `part-installation`, `confirm-list` (lines, or
  all of it, and that the move is done), `sign-out`.

A title or a description that someone else changed since the browser read it is not overwritten: the answer is a
conflict, and the app shows both texts. Every other field is last writer wins, as on the board today.

### 6.2 How the page stays current

A request that waits, the mechanism `receive` has, on a connection kept open. A person's own change shows at once,
before the server answers, and is taken back with a reason if it is refused. After a sleep or a lost network the page
asks for what it missed.

**Many tabs.** A server that ends TLS itself speaks HTTP/1.1, and a browser opens about six connections to one host. If
each tab held a waiting request, the sixth would leave no connection for anything else. So one tab waits for all of
them and hands the changes to the others inside the browser; when it closes, another takes over. Any number of tabs then
costs one waiting request. Item 8 of section 10 tests it with ten.

The page reloads itself when the server's release has changed, and never over a text being written.

**Kept connections are part of this work.** Today the server closes the connection after every answer, on purpose: a
connection the server closes just as a client uses it again is a request that fails for no reason the client can see.
So a connection is kept only where a repeated request is harmless: the app's paths, the two board requests and
`receive`. Every other path closes as today. An unused connection ends after 60 seconds, and the cap of 1,024 stays.

### 6.3 What it is built with

React with TanStack Router (words 12 and 14), TypeScript and esbuild. The router gives typed addresses, and keeps the
filters of a view in them. TanStack Start is not used: what it adds needs a JavaScript server beside the Rust one. Other
TanStack libraries come in as the build needs them, a virtual list for long columns likely the first. The router's
plugin for esbuild does not split the code by itself, as its documentation was read on 2026-12-23, to be read again
when the app is built; where the first load needs splitting, the app does it by hand.

The source is in `server/app/`. The built
files are committed and are inside the server binary, so the release stays one file, and building the server needs no
Node. CI builds them again and fails when they differ, as it does for `brigade.exe`. The page loads nothing from
another host, and its Content-Security-Policy says so. The board's texts reach the page as text, never as HTML.

### 6.4 What Linear's bar asks

**In the first version:**

- Speed: the board on screen within 1 second of opening it, a person's own change within 50 ms, and someone else's
  within half a second. Held with a board of 5,000 work items, by a test.
- The board as columns with drag and drop, and as a list. A work item beside it, with an address of its own that
  carries the work item's **id**, since a number can change.
- Every act of `brigade work-item` and `brigade roadmap`. Close and Reopen; there is no Delete.
- The keyboard for everything: a command menu, one-key shortcuts, arrows. Undo for the last act, which is a change
  that puts the old value back.
- Search, and filters by list, assignee, tag and roadmap item, kept in the address so that a view can be sent.
- Dark and light, a phone's width, and a screen reader's names for everything.
- Someone in two teams switches between them.

**Later, each its own decision:** opening with no network, saved views, a person's inbox and mail, changing many work
items at once, who else is looking, files on a work item, due dates and cycles; and signing in with a Claude
account, a third provider (the team's audit note `2026-12-23-sign-in-with-claude-as-a-third-provider.md`).

**As built** (work item 591, in `server/app/`; its README says what is where). What it chose where the text above was open,
the advisor session having confirmed each choice on 2026-12-24:

- **The shapes of section 6.1's requests are `server/app/src/shapes.ts`**, with an example of each in
  `server/app/examples/`, folded by `crates/brigade-board` from the change files beside them.
- **An answer says how new it is** (`position`, beside the cursor), so that an older one that arrives late never replaces
  a newer. An act answers what it touched as it is after it.
- **The browser gets every work item, the closed ones too**, and searches titles itself; the server searches the texts.
- **A column is in the board's own order** (work item 592, ADR 0064), which a person sets by dragging a card within it, or
  with keys. The highest number first and the last changed first stay as choices, which the address says. In those, and in
  the list for finished work, which shows the last changed first, a card dragged up or down is not placed, and the page
  says why. A new card comes last, and the page goes to it.
- **A work item in a list that the board has no more is in a column of its own** under that list's name, which can be
  brought back there.
- **Undo is for every act but a comment**, back through the last 50. It makes as many acts as it takes, and says what
  the board did not let it put back.
- **An act that is not answered is sent again for an hour**, then taken back in words; the server has to know its id for a
  day.
- **The page loads itself anew when the app's build differs**, not the server's version.
- **The people page is a screen of it**: invitations, the owner's list of 4.5, and removing and joining persons, which
  each ask once more. Signing in and the page of a link stay work item 586's.
- **Measured on 2026-12-24** on one Mac, in Chromium with no window, the server on the same machine, the middle of
  several tries: with 5,000 work items the board is on screen after 45 ms, a person's own change after 13 ms
  and somebody else's after 16 ms. At the cap of 20,000 the board is on screen after 114 ms, and the two changes take no longer than on
  the smaller board; its `board` answer is 5.9 MB, 0.7 MB compressed, and the page holds 25 MB. The network is
  in none of these: item 6 measures it.
- **The app is one script of about 450 KB, 140 KB compressed**, so nothing of it is loaded apart.

**As built** (work item 587, ADR 0063). What differs from the text above, or was left open in it, the advisor session
having confirmed the choices on 2026-12-24:

- **A board is folded once and kept beside the engine**, never on its thread, for an hour after the last request. After a
  change the server folds that change alone and answers from the texts it kept.
- **`position` is the number of changes in the board's file**, each one that can make the board read differently counted, and
  the cursor is that of `/v1/board/changes`. `changes` answers `reset` for a cursor that is not this board's, and for one from
  before the server's fold when the people have changed between.
- **Whether a browser is let in is asked in the same step that says what is new**, and again before a waiting request is
  answered. Sixteen of one person's in one team may wait, and 512 of everybody's.
- **`people` for somebody who is not the owner** has who is in the team, who owns it, the invitations they made themselves,
  and the accounts of those they let in. The line under item 6 that said the open invitations with no account was
  written before `shapes.ts`.
- **The built files are `server/app/built/`**, under fixed names, and served under names with their hash. The licences of
  the packages in the script are a fourth file.
- **`/app/sign-in` is what the plain page of work item 586 became.** It takes the address to come back to, which travels in
  the sealed cookie, and adds another account.
- **Every refusal is a sentence for a person** (`app/words.rs`), and a test fails for a reason that has none.
- **In CI** the app's types, built files and tests are steps of `lint`, and the app on the built server is one of `server`,
  in Chromium alone.
- **Measured on 2026-12-24** at a simulated round trip of 58 ms, from the address to the first card, our own board, nothing
  cached, the median of 20 new browsers: 413 ms in Chromium, 521 ms in WebKit, 572 ms in Firefox. ADR 0063 has the rest.
- **A fault of 591's was found and mended**: in WebKit a page that was left while it waited for all tabs kept its lock, and
  the next page never finished.
- **Open:** Apple's Safari itself.

**As built** (work item 588, ADR 0066), the advisor session having ruled on 2026-12-24:

- **An act is judged beside the engine and taken by it only if the board has not moved**, eight times at the most.
- **An act that comes twice finds its own file on the board**, by a hash of the person, the team and `act_id`, so it is known
  for good and not for a day. One that wrote nothing is judged anew.
- **What an act writes and refuses is held to the real commands** by 91 cases, `testdata/acts.json`, whose answers `make
  board-cases` writes.
- **The owner meets the list of 4.5 as a line on every page** that says how many questions wait and leads to them, and not as a
  page put before the board. The list is first on the page of the people while there is one, and one act confirms it but for the lines
  that share a label.
- **Two faults of 587's were found and mended**: a board whose lists nobody ever changed had none in the app, where it has the three
  every board begins with; and in WebKit an answer that came between two listeners of one key press could take the letter away.

**As built** (work item 597, the look and the shell; round one, 2026-12-24), the advisor session having ruled on each:

- **The look is named values in one place**, `src/app.css`'s first block, held by a test; the README says what they are for.
- **The app opens at Home** (`LANDS` in `src/main.tsx` is the one switch): what waits for the person, their own work, what
  changed, the roadmap. It reads whole, ten at a time, each of the person's own work items in which
  something is unseen, once in a browser until it changes, and the ten that changed last of all. It is there at once,
  with room for the lines that can wait, filled in place from the first on; what comes later is
  announced over the page and taken in at a click, so nothing on it moves.
- **Filters are pills**, with one way in that also finds words in a title; the box for them is gone.
- **A comment waits at Home until its work item was opened or answered**, by a mark of each comment seen and by no clock or count. In a browser with no
  mark, what waits is what the board itself says is unanswered: what others wrote after the person's own last word, on their open
  work items. A session's comment neither waits nor answers.
- **Stars, the last look and those marks are in the browser alone**; whether the server keeps them is for work items 600 and 601.
- **Columns keep their width when a work item opens**, and a board that is wider than the window fades out at that edge.
- **Open:** the owner's look, where a person lands, and a look on Windows, whose own type nobody has seen in it.

**Also later: a person in the app sends a message to a session and reads the answer there** (Frank's ask on 581, for
work item 577). Nothing here stands in its way. A message's sender is an installation with a session, and a person let
in by a link has neither; the server could give such a person an installation of its own and count the open app as its
session, while the person's id, the link and the sign-in stay as they are. What needs its own decision is the trust:
everyone who can message a session today came in through the join secret, and an invited person did not, though
sessions act on what they are sent.

## 7. What else changes

### 7.1 The REST contract

A fourth addition that a server may leave out, as sections 3a to 3c are: `/v1/board/push`, `/v1/board/changes`,
`board_after` on `receive`, and `/v1/person/list`, `/v1/person/invite`, `/v1/person/withdraw`, `/v1/person/remove`,
`/v1/person/join`, `/v1/person/part` and `/v1/person/confirm` for the commands; the last takes the lines the owner
confirms, or all of them as the owner saw them, and that the move is done. In `/v1/info` and in the answer to `session
register`: `board.exchange`, and `board.app` with the app's address when sign-in is set up. The latter answer also has
the member's own person id. Section 1's "at most 1 MiB" gets its one exception.

### 7.2 The protocol

The harness speaks to a server only through an adapter, so BAP/1 gains: `board push`, `board changes`, `person list`,
`person invite`, `person withdraw`, `person remove`, `person join`, `person part` and `person confirm`; a `board`
event and a `board_follow` command of `message watch`; the capabilities `board.exchange` and `board.app`. BAP/1
already has a receiver ignore an event or a command it does not know. Two caps change for the two board commands: the
1 MiB of a command's stdin (4.1) and the harness's 4 MiB of an adapter's output, both to 8 MiB. The cap of 1 MiB on a
line of `message watch` stays, and a `board` event keeps under it at 512 KiB. The answer to `session register` gains
`server_capabilities` and `person_id`. The Go types, the schema, the conformance suite and both adapters change in one
commit, as the invariant says; the Supabase adapter advertises neither capability and answers the commands as it
answers any it does not have.

### 7.3 `docs/security.md`

- **Section 19** says "Nothing of it goes to the backend". For a team on a Brigade server it all goes there, and
  whoever runs the server can read it. "Turning it off" changes with `sync: off`, and "Nothing is removed" gains the
  server's copy.
- **Section 2**: what the person who runs the server can read now includes the board.
- **Section 20**: the server holds the boards, its disk is still not the only copy of them, and it now talks to Google
  and Microsoft when the operator sets that up.
- **A new section** on the app: the link, the sign-in, what the email is worth, the cookie, how access ends, what it
  does not catch, and section 4.3 of this plan.

### 7.4 The ADRs

1. Keep every team's board on its Brigade server, with no switch (the default that every such team gets).
2. Exchange the board as a union of change files, by position, and hand on what the server cannot read.
3. Keep the boards in a file for each team, beside the log, and use no database.
4. Write the board's rules in Rust too, held to Go by one set of test boards.
5. Give a person an id, and let what the server holds, not the board, decide who signs in.
6. Let a person in by a one-time link and a Google or Microsoft account, never by an email address.
7. Serve the app from the server's own binary, with its built files committed (ADR 0063).

ADRs 0012, 0042 and 0047 stand: the page on a member's own machine stays, for every team.

### 7.5 What a team that does nothing sees

The plugin release that carries the exchange says it under "Who must act". Team Admin: from this release the board of
a team on a Brigade server is also kept on that server, and whoever runs the server can read it; a team that does not
want that turns `sync.board` off. Project Owner: a server older than the one named takes no board, and nothing changes
until it is updated. Team Member: nothing.

## 8. Which teams get the app

A team on a Brigade server whose operator has set up sign-in, with its board on. Everyone else is told what is missing,
by `brigade board open` and by `brigade board invite`, in one sentence each:

- on Supabase or another backend: the web app needs a Brigade server, with the page that says how to move the team;
- on a server that is too old: the version it needs, and that its operator updates it;
- on a server with no sign-in set up: that its operator does that, with the page;
- with the board off: that the board is off, with the page that turns it on.

No other command, hook or page mentions the app to a team that does not have it.

## 9. The two measurements

**How large the Rust copy of the rules is:** section 3.1.

**How long a change takes each way.** Measured 2026-12-23 on one Mac, with a prototype in scratch: the real server
binary with the two requests, its Cavalry log synced to disk, TLS, the `rest` adapter as real processes, and our real
board loaded. A small proxy delays every byte to give the round trip measured to our hosted server that day, 58 ms.
**The distance is simulated; the hosted server itself was not measured.** 40 changes in each run; each cell is the
median, then the 90th percentile, in ms.

| | No distance | 58 ms round trip |
| --- | --- | --- |
| A session's change, to another machine's folder | 40 / 45 | 281 / 287 |
| A session's change, to an open browser | 32 / 36 | 212 / 217 |
| A change in the app, to the server's durable answer | 11 / 14 | 72 / 75 |
| A change in the app, to a machine's folder | 19 / 24 | 142 / 145 |
| The command's own push, as a new process | 23 / 27 | 204 / 208 |

- **A new connection or a kept one.** The same act of the app at 58 ms takes 194 ms on a new connection and 72 ms on
  a kept one. The command's push is always on a new one, since the process is new.
- **The watch fetching for itself, or the watcher starting a command.** To a folder at 58 ms: 281 against 412 from a
  session, and 142 against 273 from the app.
- **The whole board** (2,701 changes, 4 MB) at 58 ms: 1.4 s for the first push in 6 requests, 1.8 s for the first
  read into an empty folder in 7.
- **One more run, and what it taught.** In the first run, with no distance, the first read took 20.9 s, because each
  file was synced to disk by itself. Every run after it wrote in bulk, as 1.3 says: 0.5 s with no distance. The table
  is from the last two runs, made after both changes the measurements led to (the bulk write, and the watch fetching
  for itself).
- **What the prototype did not have:** a list of names on the watcher's side, noticing a file by itself (the driver
  pushed as the command will), changes in parts, a restart, or a real browser: a Go client stood in for it.

## 10. The work items

**On the board since 2026-12-24**, under roadmap item 580 and assigned to the owner (his word 8 there): items 1 to 9
are work items 582 to 590, in that order, and item 10 is work item 591. The work items hold the current text; what
follows is the design's. The first set, by the owner's word 15: 582, 583 and 584 in one checkout, and 591 in a second.

Items 1 to 9 each need the one before. Item 10 can start at once, beside them.

Item 3 is the first that a team notices, and item 7 the first that gives a leader what 580 asks for.

**1. Hold the Rust board rules to the Go rules by one set of test boards.** Section 3. Done when: a crate in `server/`
folds and writes a board; the fixed set covers every rule and each of the eleven planted faults that changes a board,
and its second half every act and refusal of the writer, to the byte; `make test` and `cargo test` both read it; the
random comparison runs in `make server-test` and prints its seed; the two new crates are in `server/deny.toml`; a rule
changed in Go alone turns CI red, shown once; the ADR is in.

**2. Let the server keep a team's board and hand it on.** Sections 1.2, 2 and 7.1. Done when: push, changes and
`board_after` answer as the contract says, and it is changed; a file of an unknown shape comes back as it went in; a
change over 104 KiB survives; the server killed at each step of a push and of a snapshot comes back with every change
it answered for; a directory of the last release opens; a server restored from an older copy is filled again; a board
that arrives in halves ends the same as one that arrives whole, with no change written by the server; a path of any
other form is refused; two contents under one name end as one; a removed team does not stop a start from an older
snapshot; the server before refuses the new snapshot format and `keep-the-server.md` says the way back; connections
are kept on the board's requests and `receive`, and on no path where a repeat does harm; ADRs 2 and 3 are in.

**3. Exchange the board between every session and the server.** Sections 1.3 to 1.5, 7.2 and 7.5. Done when: a change
made on one machine is in another's folder in under half a second on our hosted server, measured there; both work
offline and meet again; a member with `sync: off` and one with no `syncthing` have the board; a session with no
watcher reads a change made elsewhere; a change of 1 MiB made of quotes goes there and back; a team that moves to
another server has its board there; a file deleted by hand comes back; a team on Supabase, one on an older server and
one with no board send no new request, shown by the requests; the protocol, the conformance suite, `docs/security.md`
sections 2, 19 and 20, the pages, "Who must act" and the ADRs are in.

**4. Give each person of a team an id.** Section 4, without accounts. Done when: the board of today reads with a
person for each label and no old file changed; new changes carry the ids, and an older plugin still reads them; a
label changed by joining again leaves the person the same; a team moved between two servers keeps its ids; a session
whose label two people share writes its own id; a team moved in from Supabase, its members arriving in any order, has
nobody tied by a label until the owner confirms; a new member with a label that someone gave up or left behind gets
neither that person nor their past; two members with no label are two persons; a change from before its writer's
installation joined shows its label and is found by a filter by that person and by "mine", before and after the owner
confirms; ADR 5 is in.

**5. Let a person in by a link and a Google or Microsoft account.** Section 5. Done when: against a stand-in provider,
tests cover a link used twice, a link that ended, a token for another audience, a wrong nonce, a wrong issuer, an
unknown account, two people with one label, one human with two labels, a member who joined earlier, takes someone
else's label and signs in first, the same after the other has left, the first to arrive in a team that moved in, a
member with a label that was given up, two members with no label, a member's own link opened by a colleague, and a
changed email; a link is dead after each act that ends its maker's membership; the owner joins two persons and parts
an installation; a chain of three invitations is swept by the secret version it starts at, and the owner's own chain
is not; revoking one of two installations, the last one, and by secret version each does what section 5.4 says; a link
made inside a session is not in what the command prints; a real sign-in with each provider, and with a personal
Microsoft account, has been made on a test server; each of section 8's sentences is shown to the team it is for; no
address, account id or secret is in a log or in a file of the board; the operator's page is followed once by someone
who did not write it; the security section and the ADR are in.

**6. Serve the app and let it read the board.**
Sections 6.1 to 6.3. Done when: a signed-in person sees the board, a work item, the roadmap and search in Chrome, Safari
and Firefox; a session's change appears with no reload; removing a person ends a request that waits within a
second; the app's connections are kept; the built files are held by CI; the page loads nothing from
another host; opening our board takes under a second at a 58 ms round trip, measured; the ADR is in.

**What the server's half owes the app of work item 591**, whose shapes are `server/app/src/shapes.ts` and whose examples
a test of the server reads:

- `position` in `board`, `item` and `changes`: a number that grows with the board and is the same for the same board. When
  it begins anew, as after the log is started again, `changes` answers `reset`.
- `app` in `board` and `changes`: the name of the build it serves. `you`: which person is asking.
- `limits` in `board`, from the crate's own constants.
- `changes` names a work item too when it reads differently because a person was renamed or joined with another.
- `past_lists` and `finished_list` in the frame, and each person's `former_ids`: the crate folds what they are read from
  and has no reader for them yet.
- `search` over titles, descriptions and comments, with the words around the first one that fits.
- `people` for somebody who is not the owner: who is in the team, who owns it, the invitations they made and the accounts of
  those they let in, with no label, installation or line that waits. `owner` on the person who owns the team, which no answer has today.
- The sentence of every refusal, written for a person in a browser: today's name commands.
- The files, `/app/sign-in` and `/app/join`, as `server/app/README.md` says under "What the server has to place"; the check
  that holds the built files, and `npm run check` and `npm test`, as a step of CI and a `make` target.

**7. Let the app change everything the command can.**
Section 6.1's acts. Done when: every act is made in the app and read back by `brigade work-item show`; an act sent twice
is done once; a refused act is taken back and says why; two people editing one description both see it; a person
invites, withdraws a link and removes a person as section 5 allows, and an invited leader
invites another; the owner meets the list of 4.5 at the first sign-in, confirms it in one act but for the lines that
share a label, and says that a move is
done.

**What the server's half owes the app of work item 591** in addition:

- `place` in each `Item`: the crate's `Item::standing()`. And `place` in a `move`: `Author::place` writes the list and the
  place as one change. Of the two neighbours that the app names, the first that is still in the list counts; with neither it
  is refused with `conflict` and the reason `neighbours_gone`. `{ back }` is a `place` the work item had, which an undo sends.
  A gap with no room left is refused with `conflict` and `no_room`, in words that name the work item to put elsewhere and
  back, as `Board.Crowded` finds it in Go (work item 592). A roadmap item takes no place: `is_a_roadmap_item`, which the
  crate's `Author::place` does not refuse by itself.
- `act_id`: an act that comes twice is done once and answered as it was, for a day at least. The app sends one again for
  an hour.
- The check behind `text_changed`: an `edit` whose `was` is not what the board has is refused, and nothing is written. The
  server cleans `was` as it cleans a text it stores before it compares: the browser may have what was typed, and not yet
  what the board made of it.
- `tag` says what is added and what is removed, and the server puts that on the tags the work item has by then, so an act
  that comes late leaves a colleague's tag alone.
- `lists` carries the keys the browser had, in order, as `was`. When the board has others by then, it is refused with
  `conflict` and the reason `lists_changed`, and nothing is written.
- `changed: false` for an act that changes nothing, with no file written.
- An act answers the work item as it is after it, and the lists, `finished_list` or the roadmap when it touched those.
- The refusals about lists, persons and roadmap items, each with its reason in `details.reason` as `shapes.ts` names
  them: `no_such_list`, `no_such_person`, `not_a_roadmap_item`, `is_a_roadmap_item`, `roadmap_item_closed`, `name_taken`
  and the others.
- Room for the body of an act: an `edit` carries both texts of a description, so about 1 MiB where every other request of
  the app has 64 KiB.

**8. Bring the app to Linear's bar.** Section 6.4's first version. Done when: every act is reachable from the
keyboard; the speeds hold with 5,000 work items, by a test; ten tabs stay live; it works at a phone's width and with a
screen reader; the owner has used it for a day's work beside Linear and says it meets the bar.

**9. Turn it on for our own team.**
Done when: the hosted server runs the release with both providers registered, by the owner's hand or on his word; a
leader who has no Brigade is invited, signs in, and changes a work item that a session then reads.

**10. Build the app's front end against a stand-in server.** Sections 6.2 to 6.4, in `server/app/` alone. Done when:
the shapes of section 6.1's answers are written down first, as TypeScript types with an example of each as JSON; a small
stand-in serves fixed boards in those shapes, ours in size and one of 5,000 work items, takes every act, refuses one
when asked to, answers a conflict, and makes changes by itself as sessions would; on it the app shows the board, a work
item, the roadmap and search, makes every act by mouse and by keyboard, takes back a refused one, shows both texts of a
conflict, keeps ten tabs live, and holds the speeds with 5,000 work items, by a test; nothing of it is in a release.

### What a second checkout can do meanwhile

**Item 10 is that lane**: a second worker and QA in a second checkout, while the first goes through items 1 to 5. It
shares no file with them: they work in `server/crates/`, `internal/` and the documents, and it works in `server/app/`.
Its step in `ci.yml`, its `make` target and the files built into the server binary come with item 6, in the first lane.

- **What must be fixed first:** the shapes of 6.1's answers: `board`, `item`, `search`, `changes`, `people`, and what
  `act` takes and answers, a refusal and a conflict included. That is item 10's first step, agreed between the two
  lanes before anything is drawn. The JSON examples then hold both sides: the app's tests read them, and so do the
  server's in item 6.
- **What it shortens:** items 6 and 7, which are then the server's half and joining the two, and most of item 8, which
  is then what only the real server and the owner's own use can show.
- **What stays out of it:** signing in and inviting, beyond the screens; they need item 5.
- **By the owner's hand, at any time:** registering a test server at Google and at Microsoft, which item 5 waits on.
