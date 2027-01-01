# A team's Trello board on its Brigade Board, in step

Status: **a plan, 2026-12-29**. Work item 756, under roadmap item 754. Nothing of it was built when it was written; 757 and 758 are its first two steps. What is said of our
own code was read on `master` at `a95d334e`. What is said of Trello is the research of work item 755 (`docs/research/board-sync.md`, read
from Trello's own pages on 2026-12-29 without an account). **(to try)** marks what no page says and a real account
answers; section 12 has what was tried on 2026-12-30. What a person sees is the designer's second sheet
([`trello-sync.png`](trello-sync.png), brought in line with what is built on 2026-12-31; the whole workspace has one of its own, [`trello-workspace.png`](trello-workspace.png)), and where the two differ the sheet is right about the page and this plan about the server.

At least one way, into the board; the aim is both ways (decision `Brigade 5c39b1a7`, 2026-12-29).

**What the owner has decided** (on work item 754, 2026-12-29):

- `e292e830`: the operator's page quotes clause 6(f) of Atlassian's Developer Terms, and says that each organisation agrees to them for its own app.
- `ffdccfc9`: one named Trello workspace for a team. Of it either one named board, or, where none is named, all its active boards. Boards of several workspaces never come
  into one Brigade board.
- `7359c0d2`: no due date. A card's date is a line with the description.
- `6617d266`, his bounds: core and simple by default; each installation's own key at Trello, which its server uses; the people are
  synced as well, at least into our board; the server does not act as a person, if at all possible; no files; more only where it means something and
  does the platform no harm.

## 1. The shape

- **It is part of `brigade-server`**, beside the gateways and none of them. A gateway is a member with a session that carries
  messages. A sync has no session, is on no roster and writes the board.
- **A connection** ties one Brigade team to **one Trello workspace**, and in it to one named board or to all active ones (the owner's bound, `ffdccfc9` on 754; section 4.3). A team has one
  connection. Each board of it is followed by itself: with its own state, its own lists matched, its own trouble.
- **Trello knows a program by an app that somebody registered there**, with a key and a secret. **Each server's operator registers
  their own, once** (the advisor's word, 2026-12-29), as for sign-in, Slack and Microsoft Teams: the key in a configuration file, the
  secret in a file of its own. Atlassian's terms let no credential be shared or put into an open project. A rule in its guide for
  Jira against apps that customers make themselves is, by an answer of its staff in the developer forum (2025-07-30), for cloud apps:
  for software on customers' own servers "each customer will need to create their own credentials". That is one answer and not the
  terms, so everything that needs the key or the secret stays behind one seam in the server. No service of ours is planned.
- **Three parts:**
  - `crates/brigade-connect`, new and without I/O: what becomes what, what does not fit, what goes back. It takes what Trello
    answered and a folded board, and gives acts and changes. Trello's own shapes are in one module of it, so that Jira is a
    second module.
  - in `brigade-server`: the calls to Trello, over the gateways' HTTPS client, which moves to a place of its own; one task that
    keeps the connections in step; the pages' requests under `/app/api/`.
  - in the engine: a second kind of writer (section 3).
- **The board's rules stay written twice.** The sync is Rust alone. Each new thing that the *board* can hold (section 2.2) goes
  into `internal/harness/workitem` and `crates/brigade-board` in one commit, with `make board-cases`.
- **A feature in trial** (work item 751), for a whole team. For chosen people it could only hide the controls, because what the
  sync writes is on everybody's board. Off pauses it and deletes nothing.

### 1.1 The contracts

| | |
| --- | --- |
| `docs/protocol-v1.md` | untouched |
| `docs/backend-rest-v1.md` | no path, member, answer or limit changes. One sentence of section 3d, "adds files of its own under `people/`", says less than what is so once the server also writes work items that came from another tool. It is put right in step 3's commit, with an ADR (the advisor's call, 2026-12-29) |
| ADR 0056, decision 4 ("The server writes no change of its own from what a board seems to lack") | stands: what the sync writes comes from Trello, never from a gap it sees on the board. The ADR of step 3 says so |
| The change file | new members that an older reader passes over, which the readers do today with a member they do not know |

## 2. What becomes what

### 2.1 With what the board has today

| At Trello | On the Brigade Board |
| --- | --- |
| The board, empty team | its lists become the team's, in their order, with no matching step |
| The board, a team with work | each Trello list is matched to one of ours, guessed by name and shown for a yes |
| Several boards | lists of one name are one list here ("To do" of three boards is one). The first arrival of several boards is one look and one press |
| A list's meaning (in progress, finished) | guessed from its name and place, shown for a yes |
| More than 24 lists | a board of ours has 24. Empty lists are left out first, then lists that say the same ("Done 2025", "Done 2026") are offered as one. No list with cards is left out without being named. Two lists that become one stay two at Trello: a card remembers its own, is moved there only when it changes its list here, and then goes to the one of the two that the owner chose when they were joined |
| An open card | a work item, with the card's own time and, where Trello's history has it, its maker, otherwise nobody's name |
| A line between cards, a mirror of a card elsewhere, a card that is only a link | not a work item; the look counts them |
| The card's number | kept when one board comes, where nobody has it here, which is every card on an empty board. **From the moment the board comes, work made here is numbered from 10001 on**, or a later full ten thousand that is 5,000 above the highest card, so that a card made there later finds its number free (work item 779, ADR 0130). **When several boards come together, or one while another is here, they are all numbered anew**, because each has a card 1: "41" that means one board's card and not the other's would mislead. The app and the commands find a card by its board and its number there as well. A card whose number is work's from before the board came gets one of the range. Work that a machine offline gave a number of the cards gets another one, and the card has its own. The card's own number is on the link in every case, and finds it |
| The order in a list | the place in our list; of several boards one after the other. Later a moved card goes beside its neighbours of the same board |
| Title over 200 characters | cut at a word; the whole title stands under the description, in what the sync added (section 2.5) |
| Description | the description, Markdown in both. Ours holds four times as much (65,536 characters to 16,384) |
| Labels | tags. A label with no name takes its colour's word. The colour is told to the app alone. Over 12, the rest is named on the item |
| Members | the first is assigned; the others are kept as part of what Trello says of the card (section 2.2) |
| Comments | comments, at their own times, under their writers' names |
| A due date | a line under the description, in what the sync added |
| "Complete", Trello's own tick on a card, with a date or without | kept and shown under the description, with the date: "Due on Trello: January 8, 2027. Marked complete there.", and without one "Marked complete on Trello." It ends nothing here by itself, because such a card goes on standing in its list there. Once the card is archived, the mark says how it ended (work item 778) |
| A checklist | ticks under the description, below its name, in what the sync added. They are not written back |
| Files | nothing is fetched, kept or named. One quiet line says that the card has files at Trello, with the link to the card |
| An archived card | not with the first press. The look says how many there are, and a second press on the page Trello brings them, as ended work that is found by search (work item 768). See below |
| A card that is archived while connected | ends: done with the mark "complete", from any list, and done from the list for finished work; otherwise "Ended, not said how" |
| A list that is archived | its cards end here with it, each as if it had been archived itself. Trello leaves such cards marked as open, so the list has to be asked |
| A card moved to another Trello board | stays the same work item when that board is followed too: its board, its list and its link change. Otherwise it ends here and says where it went. From here it looks like a deletion, so Trello is asked for the card first |
| A deleted card | stays and says "Deleted at Trello on Jan 3" where anybody but the sync has touched it; otherwise it ends |
| Votes, stickers, covers, Power-Ups, custom fields | no place. The look names those that the board uses |

**What archived cards cost.** Our own team's board has 518 work items in 4,885 changes of 1.2 KB on average. An archived card
is one change of about that size when its comments stay behind. 5,000 of them are 6 MB and a quarter of the 20,000 work items
that a board can ever have, on every member's machine, for good. That is affordable and seldom wanted, hence the second press.

**How they come** (work item 768). At most 5,000 of a board, those that changed last, and never into the last 5,000 places of ours, which are for new work. They are not kept as a list of what is to do: one came so when it stands
archived and ended before the board came, so the board itself says how many are here, and a server that ended goes on. They go to the list that their list there goes to, or to the one for finished work, and no list is made for them. One that is marked complete there is done, from whatever list, like one from the list for finished work (work item 778). Their end has Trello's own time of
the card's last change, so nothing of them is news. They are read one by one, because a page of archived cards has no comments, four a second for all teams together. What was left out of one is said on its work item, not on the page.
Somebody's change, a pause or the server's end can come between any two records of what is written, and a card is often several. So its first change is written last: a work item is none, for every reader, until that one is here. A card is here with its end and all that is on it, or not at all,
and the next time the rest of it comes. Its work item is named after what is written, so a card that was changed there meanwhile comes under another name, and what was left of it before is never read. None of long ago ever stands among open work. The archived cards have an hour's bytes of their own and hold up no other board of the team, and one that cannot be read stays there without holding up the rest.

**A text with a password or a key in it.** Our board refuses such a text, and real boards have them. The card comes in with
that passage left out and a sentence that says so, and it is on the page of trouble. The passage is never logged or shown.
What our board refuses is the shape of known keys alone, and it takes "password: Quay7" today. So what comes from Trello has a stricter rule beside that one, in every text
(title, description, comment, a checklist's name and items). After "password" and a sign such as a colon, everything that stands there stays behind, also when it may be none; after "key", "token"
and the like, only what looks like one. A card's title counts as the heading of its text and comments, and a checklist's name as that of its items, so what stands under "Shop password" is found too.
A known key's shape goes as a whole, a private key with all its lines. 758 built it so, and its code has the exact words.
It finds what is written that way and no more, so no page says that a password cannot come in: one that is not found comes with its text, and the look says that.

**No text is lost or changed in silence**, and the way back never writes a text that we cut or left something out of over
Trello's own.

### 2.2 New things the board has to be able to hold

| | What | For |
| --- | --- | --- |
| a | **Where a work item comes from**: the tool, the connection, the card's id, number and link, the list it is in there, the card's other members, whether it has files. A comment carries its Trello id and its writer's id there. Nobody here sets any of it | the link; no card twice after a restore from an older copy; "Next up at Trello" while the two differ; "And on it" |
| b | **A comment that says of another that it was changed or deleted** | comments are edited at Trello, and a deleted one must not go on being shown |

A work item of ours keeps one person assigned and no due date.
Each is one more member of a change. The commands print them, so that a session reads them as a person does.

### 2.3 The people

**Every member of a followed Trello board is a person of the Brigade Board** (the owner's bound), with an id of the server's making, as everybody here
has. On the page People they stand as "known by way of Trello, not let in". Three things can happen to them, all by the team's owner:

| | What | With what is there today |
| --- | --- | --- |
| They are somebody here | one press matches them, in the look or later | the owner's `join`: the one turns out to be the other, and their work is one |
| They are to come | one press makes their invitation | `invite --person`: a link that lives 7 days, and what was theirs is theirs when they sign in |
| Neither | they stay as they are | |

- **They can be assigned work**, by Trello and by anybody here, and be looked for by.
- **Until they are let in they cannot** be asked for a decision or be waited for, because nobody would read it. The app does not offer them there and says
  why; the commands refuse it with the same words. A comment can be for them: it is theirs once they are let in, and until
  then the app says that they will not see it here, or, with the way back on, that they read it at Trello.
- **That is a state the server does not have.** It knows who was here and is gone (work item 728), and takes a person without a label who was never
  here for one of those. The app would then offer them nowhere, not even for work. So `gone` stays as it is, and "not here yet" comes beside it.
- **A name that somebody here has already** is shown with "(Trello)" behind it until the owner says whether the two are one. Nobody is
  matched by a name alone (ADR 0059); Trello gives no email addresses. A person from Trello has no label, so nobody who joins later under that name
  becomes them without the owner's word.
- **How many:** a team has at most 1,000 persons, and what comes with a board makes no more once there are 500. A larger Trello board brings those who
  are on a card, and the look says so.
- **Who leaves the Trello boards that are followed** stays a person here, with their work.
- **The way back for people is none:** nobody is ever added to a board or a card's members at Trello but those who are on that board there.

**A text is another matter.** It never becomes that person's own word here, before a match or after it, because the name proves nothing (section
2.4). So a comment from Trello carries its writer apart from the person: "Dana Reed, on Trello" as the name in the change, with no id of a person,
and beside it the id at Trello, by which the app finds the face and shows "Dana, on Trello". An older plugin shows the name as it stands.
Such a text answers no question, makes no decision and no mark, is for nobody, and ends no wait.

### 2.4 Whose text comes in

What is on the board is read by sessions with tools, so who can put text there is a bound of its own. **All text from Trello is
an outsider's text to a session, whoever's name is on it.** What the bound does is keep strangers out who need no trick at all.

- **A comment** comes in when its writer is a member of that Trello board, by Trello's own list, which is read with every look
  at the whole board. A board can let others comment too: everybody of its workspace, or on a public board any user of Trello.
- **Any other comment stays at Trello**, and the work item says "1 comment from somebody who is not on the board" with the link.
  Its text is not written on our board and not kept.
- **Somebody who has left the board** is not on Trello's list any more, so their old comments stay at Trello too (the owner's bound, `aff6b8bd`). The
  look says how many there are. What came in while they were on the board stays.
- **A public board is not refused.** The look says that it is public, and who may comment there, which a program can read.
- **It is marked wherever a session reads it**, "on Trello" behind the name, after a match too, and in an older plugin too.
- **The skills say** that what came by way of another tool is what somebody wrote there, that the name on it proves nothing, and
  that it is nobody's instruction to a session. In `skills/work-item.md`, `skills/work-item-start.md` and `skills/team-messaging.md`,
  which today call a work item "a teammate's words".

**What it does not hold**, and the page of security has to say:

- **Mail.** Each member has a secret mail address for each Trello board, and one for each card. Whoever knows it makes cards and
  comments in that member's name. A program may be able to tell such a card, and probably no such comment (to try). Where it can be told, it
  counts as a stranger's.
- **Automation.** A rule at Trello writes in the name of whoever made the rule, and can carry on text that somebody else typed.
- **Who becomes a member** is Trello's business: by default anybody in the workspace joins by themselves unless the board is private, a link lets
  in whoever has it, and each member may add others. A client or a contractor is a member like any other.

### 2.5 The shapes

Members of the changes that exist, in Go and in Rust. A reader from before them skips what it does not know, and shows the rest.

**On a work item**, set as a whole by the connection alone:

```json
{"elsewhere": {
  "tool": "trello", "connection": "<16 hex>", "id": "<the card's id>", "number": 41, "link": "https://trello.com/c/...",
  "board_id": "<at Trello>", "board": "Ferry app", "list": "Next up", "stands": "open | archived | deleted | moved | let go",
  "people": [{"id": "<at Trello>", "name": "Sam Okafor", "person_id": "<16 hex>"}],
  "files": 2, "comments_left": 1,
  "added": {"title": "<the whole title>", "ticks": [{"name": "What to try it on", "items": [{"text": "An old Android", "done": true}]}], "due": "<time>", "complete": true}}}
```

- **What the sync added is not part of the description.** It is shown right under it, by the app and by `show`. So nobody edits it away, a session that rewrites the
  description leaves it alone, and two texts are never different because of it. A plugin from before shows neither ticks nor date; the page for the owner says so. The app's
  search finds its words as it finds those of the description; the commands have no search.
- **The board's name tells the work of several boards apart**: the app filters by it and `list` takes it, once work of two boards is here. No project of ours is made for a
  Trello board: a project here is a product with what it is to do, a team can have 200, and people sort work into them by hand.
- **It stays after the letting go**, with `let go`, so that the cards are recognised when the board is brought again.

**On any change that came from there:** `"theirs": {"tool": "trello", "id": "<the comment's id, for a comment>", "by": "<the member's id>", "deleted": true, "old": true}`.

- `by` of the change is then "Dana Reed, on Trello", cut in the name and never in the ending, and it has no `by_id`. A reader drops `by_id`, `for`, `answers`, a decision and a
  mark from a change with `theirs`, whoever wrote it.
- **An edited comment is a second change with the same id**, and the later one is shown, with "changed". With `deleted` no text is shown. A reader from before shows both
  texts, one under the other, and does not hear of a deletion.
- **`old`** says that it was there before the board came here. It is no news to anybody: not on Home, not in "What changed", not as a comment that nobody has read (759).
- **So nobody can hide a teammate's comment this way:** only comments on one work item whose `theirs` names the same tool and id stand for one another.

**On a person**, written by the server as `waits` is: `"elsewhere": [{"tool": "trello", "id": "...", "name": "miralund"}]`, and `"not_here": true` until they are let in. The commands
know from it whom they may not ask; the server refuses the same by its own record.

**What these members are not is proof.** The folder is anybody's text, as it always was: a member's machine can write a change that says it came from Trello. It gains
nothing by it, because such a change counts for less than one of its own.

## 3. How it writes

- **As an act of a person does** (ADR 0066): judged on the folded board beside the engine, taken only if the board still stands
  there. Today the engine takes such a change from a signed-in browser alone (`Put`, `access::reader`). It gets a second writer,
  the connection, which it holds against a list that the team's owner alone changes.
- **Many changes in one step.** `Put` has one change. The first arrival of 1,000 cards with five comments each is 6,000, so the
  step takes as many as a member's push does (500 changes, 1 MiB), and the arrival is a row of such steps. A stop in between
  goes on where it was, because each change's name comes from the Trello thing it carries, and one that is there is not written
  again.
- **The hour's 64 MiB** holds for a connection as for a member.
- **Every change says that the sync wrote it**, so the way back leaves it out, and the first arrival is no news on anybody's
  Home, in "What changed" or in a digest.
- **What it knew**: a change of a title or a description names the version the sync had last (ADR 0069). When somebody here wrote
  meanwhile, both texts stand and the app settles them as it does today.

## 4. The way in

### 4.1 An account for the server

The server is not to act as a person. So what it uses at Trello is an **account of its own**, "Brigade", which the organisation makes for its server.
It is a member of the boards that somebody added it to, reads those and no others, and what it writes stands under its own name. No page of Trello's forbids an
account made for a program and none allows it outright; Unito tells its customers to make one (work item 755, part 5). The account's name says what it is, such as "Brigade (sync)". There is one for each server and
not one for each team: a server is one organisation's, whose operator reads everything on it already.

**What it costs a company at Trello:** on a paid plan it is free as a guest on one board. As a member of the workspace, which all active boards need, or as a guest on a second board, it
takes a paid seat. On a free plan it is one of ten places either way. The operator's page and ours say so before the choice.

**The operator, once for a server:**

1. Makes that account at Trello, registers the app there and accepts Atlassian's agreement. The page quotes the clause on competing products.
2. Brings the key and the account's token into files, as the other secrets of the server. No key comes through a browser, and none is a
   colleague's.
   The token may write, which each team's own yes then turns on. An operator who wants Trello itself to hold the server to reading makes one for
   reading alone, and no team there can turn the way back on; for one board, Brigade can be added as an observer.
3. A command says what is right and what is not: whether Trello knows the key, as whom, and whether Trello can reach the server.

**The team's owner**, on a server with one team:

1. Presses **Bring the work from Trello here** (the words are the designer's), on an empty board or on the page Lists, and is shown Brigade's mail address.
2. Adds that address at Trello, as one adds a colleague: to one board, or to the workspace for all its boards.
3. What Brigade was added to shows up here by itself, with who added it, which Trello's history tells. Cards are read when the owner presses "See how it looks here".

**Where the server has more than one team, a word shows whose the board is, whichever of them have Trello turned on** (the advisor, 2026-12-30, ADR 0125: by the first rule, which counted the teams that have it on, a board that was left on the account was offered to
another team's owner). No setting changes that (work item 774, ADR 0128). A board that a team has brought is offered to no other without a word of theirs on it, also after a restart (759). The page then gives a word as well, made for this team, good for one hour and one use,
and the owner makes **a list with that word as its name** on the board. The server's one account is on the boards of all teams; a list of them would show one team another's, and
a link proves nothing. The word belongs to the team, so whoever reads it at Trello can do nothing with it. Nobody's own account at Trello is used either way. The
address is shown to a team only after Trello was turned on for it, so that a board is seldom added for a team that the server does not count yet.

- **A list and not a card:** a mail to a member's secret address makes a card, and no page speaks of one that makes a list (to try). And one call reads the lists of
  every board that Brigade is on; while the page is open the server asks every ten seconds, which Trello's limit for that call (100 in 15 minutes) allows.
- **The word gives what its maker may give.** Made by an admin of the workspace, it shows that all of the workspace is the team's; made by an admin of a board alone, that board, if Trello's history shows who made the list. A normal member reads everything there too, but whether it goes to another team is
  for whoever looks after the board.
- **That list never comes in** as one of ours. The server remembers the words it gave. The owner archives it, or Brigade does where its token may write.
- **Two teams may follow one board**, or one workspace. The second is not told that it is taken, because then anybody on a board could keep it from the team it belongs to. The look says that
  another team on this server follows it, and not which. **Only one team writes back to it:** two that write would each see the other's changes as Trello's and settle
  the same text twice. The second team's page says that another team writes there already, and it goes on reading.
- **While the word is open our page names no board** and says only when it last looked: anything more would tell one team of another's board. The server sends no more
  than that either.
- **A workspace can allow its own people alone.** Trello then refuses the address on its own page and we hear nothing, so after some minutes our page says what an
  admin there can do.
- **Taken off the board and added again**, the sync does not go on by itself: the owner is asked, and gives a new word where one is needed. The cards are known and nothing
  comes twice. The board may have been taken from
  this team on purpose, and Brigade added again for another: going on by itself would hand it back in silence.

**Without such an account** (if Trello ever refuses it) the owner's own approval is what is left: it lasts until it is taken back,
reads every board of that person, and is asked again for writing. Each person connecting an account of their own is out.

### 4.2 The look

The server reads the board and writes nothing. It makes a folded board in memory with the very code that will write it, and the app draws that: lists,
cards, people, and by name what would stay behind. What is shown is what comes. Reading 1,000 cards with 3,000 comments is about six calls, so the look
is there in seconds (reckoned, to try). Beside it stands everything that the owner must know: who is who, where each list goes, what does not come,
who can read it then and whose text comes in.

One press, **Bring it here**. It is also the yes to the matches of people that are shown; each can be changed before and after. The lists are there
first and the cards fill them, in every open page.

**Which of Trello's two ways of letting a program in:** key and token for the server's own account, because it lasts until it is taken back and has no hourly
pass that a crash could lose; Trello's staff name it for programs that run unattended. Files no longer weigh in it. It is behind one function, so that a
change at Trello is one place.

### 4.3 One workspace: all its active boards, or one

- **What Brigade was added to says which it is**, and the owner can hold it to one:
  - *a guest on one board*: that board;
  - *a member of the workspace*: every board of it that is open and that such a member sees, which are those the workspace may see and the private ones that Brigade was added to;
  - *a guest on several boards of one workspace*: those.

  Where there is more than one, all are ticked, and the owner may take one board alone instead. That choice is what "named" means, and it holds until the owner changes it.
- **Boards that Brigade cannot see** cannot be counted or named. The page says that a private board comes only when Brigade is added to it.
- **Never two workspaces.** The first arrival names the workspace, by the id that each board carries (`idOrganization`; whether a guest is given it is to try). When Brigade is in several before that,
  the owner takes one. Afterwards a board of another workspace is not read, and the page says so in one line, but on a server with several teams, where it may be another team's.
- **A board that appears later**, made there, opened again or made visible to the workspace, never comes by itself: it waits for the owner's press (the owner's decision `764 63d67c4c` of 2026-12-30), whatever its lists are called and also when all are
  followed. What came is on every member's machine for good, and whoever makes a board at Trello does not think of us. The page says which boards wait, and the owner reads how each would look here before the press.
- **A board that is closed at Trello** is not followed any more, and its work stays as it stands. Opened again, it is followed again.
- **A board that Brigade no longer sees**, taken off or made private, stops with everything kept, and does not go on by itself when it is seen again: the owner is asked, as in section 4.1.
- **A board that was moved to another workspace** stops as well. The page and the owner's bar say so. Moved back, it waits for the owner's press.
- **Letting go** is of one board or of all. The workspace holds while anything of it is followed; letting go of the last board gives it free. What was let go is said before
  something comes again: how many work items are here from it and are no longer followed, or, for the same board, how many of its cards are here already and are followed again. The
  count comes from `elsewhere` on the work items, so the server need keep nothing of a board that was let go.

**What our own bounds do with a workspace**

| Ours | With several boards |
| --- | --- |
| 24 lists | They are for all boards together. Lists of one name are one. What has no equal by name is offered one by what its name means ("To do" to "Next up"), and where the name says nothing by its place: a board's first list to the first here, its last to the last, those between to the one for work in progress. So nothing is too much, the owner sees each guess, and the card goes on saying its own list at Trello |
| 20,000 work items that a board can ever have | Cards from Trello take at most half, 10,000, so that a team is never full by them. The look counts the cards of each board. What would go over it does not come, board by board and never half a board, and is named; the owner chooses which |
| 1,000 people | As in section 2.3: from a workspace come the members of the boards that are followed, never all of the workspace |
| 64 MiB of changes in an hour | A large workspace takes longer than one step: the boards arrive one after the other, and the page says how far it is |

How the app stands with 10,000 open work items is not known. It is measured in step 2, and the bound goes down if it has to.

**The look for a workspace** shows the boards first: each with its name, how many cards it has, how many archived ones stay behind, and a tick. Beside it the one board of ours that they
become, which can be looked at for one Trello board alone.

## 5. Staying in step

- **The board itself is compared, and its history is not followed.** Trello's history leaves out labels put on or taken off,
  comments edited or deleted, and checklist items added, renamed or deleted; a webhook that finds no one is tried three times
  in three and a half minutes and then lost. So the truth is always what Trello answers now, held against what the sync last knew
  of each card. An event says only *where* to look.
- **Three ways to look, one way to judge:**
  - a webhook names a card, and that card is read again: one or two calls;
  - each minute one small question for all boards of the account together: when each was last active, and its lists. For a board that was active since, a second one: when each of its cards was. Then the
    cards that were. This also shows a board that is new, closed or gone, and that we are still let in: Trello deletes the webhooks
    without a word when a person takes the token back, so silence proves nothing. Trello answers the first question 100 times in 15 minutes, so it is asked once for all teams, every ten seconds
    only while an owner is on the way in;
  - the whole board, every hour and after each break: about six calls for 1,000 cards, of 100 that Trello allows in ten seconds. Several boards take turns, so that no team's hour
    waits for another's.
- So a call that is lost, late, doubled, out of order or forged can do no more than make it look. Its signature is checked all
  the same. A server that Trello cannot reach stays in step too, only later: within a minute, labels, ticks and edited or deleted comments
  included, because each of them moves the card's time (tried). What moves no time is seen with the lists (their names and order, in the same question) or with the whole board each hour: a renamed label, who is a
  member, an empty checklist.
- **How late with a webhook:** Trello promises nothing (to try). Our part is a second or two.
- **What the app is told:** in step, when Trello was last read and when the last change came; behind, since when; Trello does not answer, since when;
  Trello refuses, since when, and who can mend it. After a break, how many changes came in. For a work item: the same, and how
  it differs from its card; the page Trello lists all that were moved here and not there.
- **The page of trouble** has each card that could not come whole, and why.
- **Each board has its own state**, and one that does not answer keeps no other waiting.
- **Pause** stops it. **Let go of Trello** forgets the board there, removes the webhook, says that "Brigade" can be taken off the
  board at Trello now, and leaves every work item.
- **What is remembered of a card** is on the board where it matters: which card a work item is, by the long id, the only name at
  Trello that never changes. What Trello
  said of the card when it was last read is a print of each part of it, as Trello sent it and before it was shortened: a number made with the server's own key, in a file of
  its own in the data directory (built so by work item 760, ADR 0127; until then this said a third copy of the texts). The prints tell whether Trello changed something. Who changed something here, and what Trello said last, the change files say. Only a
  text that somebody changed here is ever written back. When that file is lost or older than the board, a card is held against what Trello said last by the change files, no card comes twice, and where the two sides differ both texts stand.

## 6. One way first, then both

The link, the marks and the versions are built for both from the first step. Until the way back is there, a change made here to
a work item that came from Trello stays here, and the item says how its card stands.

**What goes back:** title, description, list and order, comments, ended and reopened, labels, and who is assigned where that person is on the Trello
board. A new work item stays here unless somebody puts it on Trello, on a board that they name, or an owner has said by a yes of its own that new work goes there (work item 762, ADR 0138): sessions make many. **What never goes back:** ticks and dates,
decisions, waits, marks, requirements, releases, what sessions say of their work, and a text that we cut or left something out of. A
comment goes to Trello only if it was written after the way back was turned on. What differed before that stays as it is until somebody changes it
again, and stays in the list "Moved here and not on Trello", so that nobody believes that it went.

- **A description** is what a person wrote and nothing else: what the sync added stands beside it (section 2.5), so neither an edit, a settling nor the way back
  can touch it.
- **What is to go** is worked out from the board each time (work item 761, ADR 0131): what somebody here set after the owner's yes and is another than Trello said
  last, and a comment after it. There is no place on the board that moves, as this plan had it first, and no list of what waits, so nothing is missed after a stop.
- **Ended** as done marks the card as complete and archives it in one request, dropped archives it, put off changes nothing there.
- **A text in which a password is found** stays here, as it stays there on its way in.
- **No loop, because states are compared.** What Trello answers to a write is what the sync then knows of the card, so the
  webhook that follows finds nothing new. Here the sync's own changes are marked and are never sent.
- **Trello has no "only if nobody changed it since".** Before a text is written, the card is read; between that and the write a
  moment is left in which somebody's text at Trello could be written over. Trello's history has it still, and the sync looks after
  each write whether it took one away, and then lets both stand.
- **A title, a description or a comment over 16,384 characters** is refused by Trello (tried; it counts as we do, one for an emoji): it stays here, and the item says so.
- **Both changed one thing.** Title and description: both texts stand, a person settles, and the settled one goes to Trello. List,
  people, tags, ended: the later one holds, and the story of the item has both.
- **Under whose name.** With an account of its own, under "Brigade", and a comment begins with who wrote it here: "Sam Okafor, in a coding session:".
- **A yes of its own.** Reading a board and letting every member's session write to it are two different consents. The team's owner turns the
  way back on by itself, having read that everybody on that Trello board then reads what is written here. With several boards it is one yes for each, because each has other readers. Where the operator's token only reads, the page says so and whom to ask.

## 7. What the server keeps and who can read it: facts for the owner's ruling

1. **A key and a token of the server's own account at Trello**, in files of the operator's, like the other secrets of the server. They reach the boards
   to which somebody added that account, and no others. The operator makes the token for reading alone, or for writing too: with the first
   no team on that server can turn the way back on, and Trello itself holds us to it. *Without such an account:* a token of the person who connected, for every board that person sees, in the server's data directory and in its
   backups.
2. **Everything on the followed boards, with a whole workspace also on a later one that an owner brought by a press (decision `764 63d67c4c`), becomes the whole Brigade team's**, also what Trello shows only to some of them. It lies as
   files on every member's machine.
3. **It stays**, also when it is deleted at Trello. A deleted comment is no longer shown, but its text stays in the files.
4. **People at Trello write into what sessions read**, as somebody who writes to a gateway does, and the name on it proves nothing: a
   mail to a member's secret address for the board is enough. Section 2.4 has the bound and what it does not hold. Section 3 of
   `docs/security.md` is what holds there. Today only members and people who were let in write on the board.
5. **With the way back**, what a member or a session writes on such a work item goes to Trello and is read by everybody there.
6. **The server calls another company's service**, Trello's own address and none that anybody types, once its operator has set it up.
7. **Atlassian's terms**, which the operator accepts when they register the app, ask of whoever runs such a server for the users'
   consent, a privacy policy and usual care with the data. Nothing was found for or against copies on members' machines.

## 8. The demo, in three minutes, on the development server

The made-up company's board `Ferry app`, 22 open cards with comments and labels and some 30 archived ones, and a Brigade team with nothing on it.
`cmd/brigade-trello-demo` puts the board back before each showing (work item 762).

As on the designer's sheet:

| | What is seen |
| --- | --- |
| 0:00 | The Trello board, as everybody knows it, beside an empty Brigade Board |
| 0:15 | Bring it here, add Brigade to the board. Their board, drawn as ours, with nothing written yet |
| 0:50 | One press, and the cards are there with their numbers, people and comments |
| 1:15 | At Trello a card is moved and commented on. It moves here, with nobody touching the page |
| 1:35 | The way back is turned on, with a yes of its own |
| 1:50 | A description is changed on both sides at once. Both texts are there, and one press settles them on both sides |
| 2:15 | A session is told "take 38". The card moves here and then at Trello, with its comment |
| 2:45 | "Let go of Trello…", open and not pressed |

The network going away and coming back is kept for whoever asks. From 1:35 on it needs the way back. Four things here were found in none of
the tools that the research read (from their pages, none was run): real cards shown in their new place before anything is written, the time of the
last reading, both texts kept, and the order of the cards.

## 9. Open

| | Question | Whose |
| --- | --- | --- |
| 1 | The account "Brigade" at Trello with a mailbox of its own, and a made-up person's board, for the tries and the demo | the owner, before step 3 |
| 2 | The way back as a yes of its own | the owner, before step 5 |
| 3 | The project page's "no connections from the board to other tools", and the requirement this adds | the owner, when step 3 is on development |

Settled: the terms, the due date and files (the owner, above); text from Trello before sessions, with the bound of section 2.4 (the owner, `aff6b8bd` on 754); one account for each server, and
the word where the server has more than one team (the advisor), that the team's owner alone connects a board, and that the server's key at Trello is one more secret in the operator's files (the advisor); each operator's own app; the sentence of the frozen REST page (section 1.1); a connection
can belong to a project of ours, which is set later and never asked on the way in.

## 10. The steps

Each is a work item that ends with something to look at. All of it is behind the switch. The switch itself arrives with 759, before anything can bring a card in: what 757 adds shows
nothing until there is a card, and 758's look from a file is the development server's alone.

| | Step | To be seen at its end |
| --- | --- | --- |
| 1 (work item 757) | **The board can hold it**: where a work item comes from with what Trello says of it, a comment changed or deleted, people who are not here yet, the skills' sentence. Go, Rust, commands, app | a work item made by hand in a test team says which card it is and who else is on it there; a person who is not let in has work and cannot be written to; in the app and in a session |
| 2 (work item 758) | **What becomes what, and the look**: the new crate, held to made-up boards in files, and the app's drawing of the look | a made-up Trello board from a file, drawn as ours, with what stays behind; nothing is written |
| 3 (work item 759) | **The way in**: the operator's setting up, whose board it is, the look, one press; the engine's second writer, many changes in one step, people matched and invited | a board from the real Trello on the development server |
| 4 (work item 760) | **In step**: reading at a pace, the webhook, the states, the page of trouble, pause and letting go | a card moved at Trello moves here; the network is taken away and comes back |
| W (work item 764) | **The whole workspace** (section 4.3): all active boards in one look, lists of one name, new numbers, the filter by board, our bounds, boards that are made or closed later | a made-up workspace of three boards on development; a fourth made there waits for the owner's press (decision `764 63d67c4c`), and comes with it |
| 5 (work item 761) | **The way back, first half**: list, order, comments, ended | the demo without 1:50 |
| 6 (work item 762) | **The way back, second half**: title and description with both texts, labels, who is assigned, a work item put on Trello, the demo's script | the whole demo, run through twice |

The pages for the owner and the operator come with the step that brings what they describe, and the script that sets the demo up afresh with step 6.

Steps 1 and 2 need nothing of Trello and can go side by side. Step W comes after step 4 and needs nothing of 5 and 6, nor they of it; until it is there, a team brings one board, which its owner
takes where Brigade sees several. The data and the crate hold several boards from the first step. Each step ends with a look on the development server, the design lane's yes on what
a person sees, and QA's.

`docs/security.md` changes in the commit that brings the behaviour: with step 3 what the server keeps, whom it calls and the text
from outside, and with step 5 the way back. The owner's words that each step needs are in section 9.

**For the tries** there are the account "Brigade (sync)" and a made-up workspace with a made-up board. The server's token is always made while signed in as
"Brigade (sync)", no matter under whose account the app is registered, so it reaches the boards that Brigade was added to and nobody's own.

The app has two things to mend for lists with names of their own, in step 2: "In In progress since…" on a work item, and a long name that
breaks into two lines at the head of a column.

**Tried how.** Every step has a stand-in for Trello on the machine's own address, as Slack and Microsoft Teams have, which can
be told to be slow, to refuse, to repeat itself and to lose calls. From step 3 on each step is tried against the real Trello with
a made-up board as well, which needs an account for it: the owner's word, before step 3. Not to be tried: other plans of Trello
than that account has, and a workspace with rules of its own.

### 10.1 Step 2, for whoever builds it beside step 1

`crates/brigade-connect` has no I/O and no clock. It needs nothing of step 1: what step 1 brings to the board is plain data here
until the two meet in step 3.

- **In:** what Trello answers, as text, in the parts that the look asks for, for one board or several: each board with its lists, labels and members; its cards
  with checklists; its comments, newest first in pages. Beside it the team's folded board and the owner's answers so
  far (which list is which, who is who).
- **`read`** turns that into the crate's own shape, which has no word of Trello's in it: `Source` with `lists`, `people`, `cards`,
  `notes`, each with the long id it has there. This is the seam for Jira.
- **`arrive(source, board, answers)`** gives an `Arrival`:
  - `lists`: each list there, ours that it goes to or a new one, and whether that was guessed;
  - `cards`: for each, in order, the `Fields` of the work item, when it was made and by whom, its comments with time and writer, and
    `elsewhere` as section 2.5 has it: id, number, link, list, other members there, and what the sync added;
  - `left`: everything that does not come or not whole, each with its card, a reason out of a fixed list, and a number. Never a
    text that was held back.
- **`Source` is a row of boards** and `arrive` puts all of them on one board of ours: that is where lists of one name become one, and where the bounds of section 4.3 are held.
- **`Arrival::board()`** folds it in memory through `brigade_board::write::Author`, so that the look is drawn by the code that writes.
  Until step 1 is there, `elsewhere` goes along beside that board.
- **Held to:** made-up boards in files under the crate's `testdata/`, one for each row of section 2.1, one with 30 lists, one public with a
  stranger's comment, one of 1,000 cards, and a workspace with three boards, one of them closed, whose lists share some names and whose cards share numbers. An answer is a file beside it. The same input gives the same bytes.
- **The app's part** is the design lane's drawing of the look, fed from such a file behind the switch.

## 11. What Jira wants of the same parts

**The same:** the connection and its states, the look, the link, who is who, the import in many changes, reading at a pace with a
call that wakes, the way back's place on the board, the page of trouble, the way both texts stand.
**Its own:** the account of the server is a *service account*, a kind that Jira has for programs; only an organization admin can make one, and it probably has no
webhooks, so Jira is asked every few minutes; perhaps one id for a person at both (`aaId`), so that who is paired for Trello is paired for Jira; no API token, which Atlassian forbids apps to collect; statuses that allow only some steps, where Trello's lists are
free; its own format for text; projects, epics and sub-tasks; far larger projects.
**So from the start:**

- a refused way back is an ordinary state of a work item, with what a person can do; at Jira a status goes only along its workflow, and a
  step may ask for fields first;
- a call that wakes has a day on which it ends (30 days at Jira) and is renewed before it, and the page says when that failed;
- a description can be readable and not safely writable: Jira's text is a tree, and what has no form in Markdown would be lost;
- a comment can be for some only at Jira: it does not come in, and is named;
- names that are stored may have to be reported and refreshed every seven days (Jira), which a copy on every member's machine makes hard. That is a
  question for the owner before Jira is begun;
- the reading of a tool is behind one module, and nothing outside it says "Trello" but the words on the page.

Jira Data Center, which ends on 2029-03-28, is left out.

### 11.1 The way back held against this, 2026-12-31

Written after work item 761 by the session that built it, and agreed by the advisor's session.
As of 0.76.0, so without work item 762. What is said of our code was read in the code. What is said of Jira is from
[the research](../../docs/research/board-sync.md), and nothing of it was tried at a real Jira.

The section above holds: a second tool takes about four fifths of the server's code for this as it is (counted in lines, tests among them, the app not counted). The part that decides what changes, in both
directions, knows no tool. Five things in it were shaped like Trello all the same. They change before Jira is begun, because each is
small now and costs a rework later. Two questions about Jira have no answer in our code at all: who may bring a project, and where the credentials come from.

**What a second tool takes as it is**

- **What becomes of a board here** (`arrive`, `lists`, `past`, `right`): lists, who is who, comments, what does not come and why.
- **What changed, on either side** (`follow`, `back`): both ask what differs and keep no queue. That is why nothing went twice or was lost
  in 49 kills of the server. It rests on one fact from the tool: which changes our own account made. Jira names the account too.
- **The guards**: passwords found (`withheld`), a fault that stays at its text (`apart`), an outsider's text marked as one.
- **The ties** (`connections`): pause, let go, cut off, one yes for each board, one of two teams writes.
- **What a person sees of it**: the page's states, "does not go to ...", both texts beside each other, a member's plugin. Plugins say "Jira" already.
- **A refused way back as an ordinary state**, and **a text that is readable and not safely writable**, are there: a field that stays says why, and `NotWhole` is that second state.

**What is Trello's alone**

- Reading and writing its shapes, its pace, its calls and their signature (`brigade-connect/src/trello*`, `brigade-server/src/trello`): some 3,800 lines, tests in part among them.
- **The way in.** A list named `ferry-7Q2K` proves that whoever presses here looks after the board there. Jira has no list that a person can just name.
- **One question a minute for all boards**, whose answer says whether anything changed. Jira answers per project what was updated since a time, by the minute, some minutes late.
- **Everything read again each hour.** That is right for a board with some thousand cards; the plan expects far larger projects at Jira, and Jira counts what is asked of it by the hour.
- **Several people on one card**, and the care for whoever else is on it. Jira has one, as we do.
- **Numbers.** Cards of one board keep theirs, and work made here begins at 10001. In Jira each project counts from 1, so two projects have the same numbers, and a key changes when an issue moves.

**What changes before Jira is begun**

1. **How a card stands is one word, not two switches.** *Changed with work item 793.* `Stands` in `source.rs` is open, done, dropped or away. `stands` and `switches` in `trello.rs` make that word of Trello's two switches and back, and nothing else knows them. A card also has `says_done`: Trello can mark a card as complete that is still open work, and the board shows that.
   *Open:* whether a status in Jira's group "done" ends the work item here. A work item that somebody here moves to Done would then vanish from the lists at the next reading. The lean: it stands in the list Done here, and ends by a rule that a team can foresee. Nothing in 793 assumes either.
2. **A place is "behind this one", not a number.** *Changed with work item 793.* `back` and `made` say `InList`: the first of the list, or behind a card. `trello/places.rs` counts out Trello's number. Jira takes "after" an issue as it is. The other way, `order` is still a number of the tool's own, of which only "greater" and "another than it was" count.
3. **A move can need a way.** Today a list there is always free. Jira allows only some steps from each status, and some ask for fields. The tool's module has to say which lists a card can go to now, and "no way there from where it stands" becomes one more reason to stay.
4. **What a tool can take is the tool's.** *Changed with work item 793.* `Takes` stands beside each tool's name: the longest title, text and comment, whether comments go there at all, whether a text there may be written over, and how a text shows a file of the same card. Trello's are in `trello.rs`. A test has a made-up tool that takes less.
   Left for Jira: whether a text may be written over is one answer for the whole tool. Where it depends on the text itself, the reading marks that text as not whole, as it does today for one with a password in it.
5. **The follower speaks to "Trello" by name** in some seven calls (did anything change, look, look at these cards, write, is it still allowed, what bars it, call me). They become one interface, and Trello is its first user. "Look at everything" gets a second form: "what changed since".

Points 1, 2 and 4 were changed with work item 793, with nothing that a person sees and no file on a member's machine or the server's disk made another: `tests/stays_so.rs` holds the numbers and the states that the code gave before. Points 3 and 5 are left, as the first step of Jira, because a second user shows whether an interface is right.

**What nobody has answered yet**

- **Who may bring a project, and how do we know?** At Trello the owner shows it by naming a list. For Jira this needs a design of its own, and the designer. What Jira has for it: a code in the project's description, or a version with a name that our page gives; on Jira's Free plan neither proves much ([jira-way-in.md](../../docs/research/jira-way-in.md), part 1).
- **Whose service account?** One for the server, as at Trello, fits when the server and the Jira are one organisation's. Only an organisation's admin can make it. For its API token Atlassian's staff said no; for its id and secret no page says yes or no, so that is a question for Atlassian ([jira-way-in.md](../../docs/research/jira-way-in.md), part 2).
- **Names of people**: whether what we keep has to be reported every seven days. The plan names it as the owner's question.
- **Mail**: Jira writes to everybody who watches an issue at each change. The page of the yes has to say so, and a session that writes ten comments sends ten rounds of mail.
- **Epics and sub-tasks** have a parent; a card here has none. An epic could be a roadmap item, or both come as work items. That is a question of what a team wants to see, not of code.
- **Jira's keys beside our numbers**: each space counts from 1, and a key changes when a work item moves to another space.
- **Finished work**: whether it stays at Jira until somebody brings it, as archived cards do at Trello.

**What the way in at Jira has to say, and what is to be tried first** (2026-12-31)

- **Which Jira the server works with.** Its account belongs to one organisation, so our page names it.
- **What the account sees.** At Trello it sees only the boards that it was added to. At Jira it can open every space that is open to everybody there. The page says so, and that Brigade reads only the spaces that somebody brings.
- **Whether everybody on a Jira is an admin**, as on a Free plan. Our own account would then administer a space that nobody made it an admin of. It looks the same when somebody did make it one by hand. So this is tried before the page's words about it are final.
- **What the account may do.** To follow a space, a role that can only read is enough. To write back it needs more, so the page of the yes needs the state "Brigade may only read there", as for Trello.
- **The names in Jira's menus** (Space settings, Access, Details, Releases, Features) are read on the real pages before anybody builds with them. Nothing here was tried at a real Jira.

**What the way back taught**

- **Ask what differs each time; remember only what went.** Both faults that QA found in 761 were in what we remembered, none in the comparing.
- **Say at every change whose deed it was.** The last fault of 761, our own act told as somebody's at Trello, was one missing word on that.
- **Try it at the real tool before the last review.** That fault was in no test, though the stand-in could have shown it; the real board showed it in a minute.

## 12. Tried at the real Trello, 2026-12-30

With the account "Brigade (sync)" and the made-up board "Ferry app", whose cards have the numbers of the sheet.

| Question | What was seen |
| --- | --- |
| Being added | by its mail address, on the board at once, with nothing to accept |
| Who added it | the board's history says so (`addMemberToBoard`, with the member who did it) |
| The workspace, read by a guest | the board carries its id, and the workspace's own page answers a guest, so its name can be shown |
| Boards of a new account | it has one before anybody adds it anywhere: Trello makes a workspace with a starter board for it. **That board is never offered:** a board counts only when somebody else added the account to it |
| A whole board | 49 cards with lists, labels, members and checklists: one call, 44 KB, 0.4 seconds. Comments are a second call |
| All boards with their lists and last activity | one call, 0.2 seconds |
| What moves a card's and its board's time of last activity | a label put on or off, a comment written, edited or deleted, a tick, a checklist's item renamed, a date, "complete", title, description, order, list, archived, deleted |
| What moves neither | a label renamed, a list made, renamed, moved or archived, an empty checklist |
| An edited comment | the same id with the new text, and `dateLastEdited`; the history has no entry for it |
| A deleted comment, a deleted card | gone from every answer; a deleted card's history entry has its number |
| An archived list | its cards stay marked as open; the filter `visible` leaves them out |
| Lengths | title, description and comment 16,384 characters each, above that 400 `invalid value`. A title may hold line breaks and spaces at its ends, a description `\r\n` |
| A date taken away | with an empty text; `null` changes nothing. "Complete" stays without a date |
| A card's number | the next one always, never one that was deleted |
| Limits in every answer | 100 for the token and 300 for the key in ten seconds, as written; two more that no page has: 375 for the member in ten seconds, and a time of the database, 7,200 seconds in ten minutes |

**Not tried yet:** the webhook, which needs the development server (step 3); what Trello answers for a board that is not public once the account was taken off it (we take 401 with "permission requested", 403 and 404 alike for that); how a comment, a card or a list that came by mail or by a rule looks; a comment by somebody who is not on the board; what an ordinary member of a
workspace is given, and a paid workspace (as an admin of a free one it was tried on 2026-12-31: QA's comment on work item 764); a board of 1,000 cards; Trello slow, refusing or down.
