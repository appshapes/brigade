# A PRD, a roadmap and releases on the Brigade Board (work items 609, 579 and 610)

Written 2026-12-24 by the session `worker-brigade-fix-rjae`, under roadmap item 608. The owner took the shape on
2026-12-24 ("Yes, this shape, in that order"; the question as put is a comment on work item 579). This file says how
the shape is written in the board's folder, what every command does, and in which order it is built. After each step it
says where the work stands. Nothing of it is built yet.

## The shape

- **A PRD says what the product is and must do, and which of it is true today. The roadmap is the order in which we make
  the rest true.** What a product must do lasts; a delivery ends.
- **Project**: a product of the team. Its page is its PRD: an opening text, what is out of scope, its requirements.
- **Requirement**: one thing the product must do. It has a label (`R17`) and a mark; no list, assignee or board number.
- **Mark**: `holds`, `in part` (what does, what does not), `does not hold`, `dropped`. A person says it, with the release
  or the date it is true from.
- **Roadmap item**: a delivery in one project and the board's one order. It ends, and names the requirements it serves,
  or none.
- **Work item**: as today, plus how it ended and what it waits on.
- **Release**: a name on a project's line of releases, planned or published. A label on work, never a level.
- **Decision**: a comment with the question, the options, the answer and who gave it.

The order: **609** how work ended, and "waits on"; **579** project, requirement, mark and release together; **610** the
decision's form. Nothing is released, no hosted server is touched and the team's own board is not rewritten before the
owner says so.

## What holds for all three steps

1. **The board stays a folder of changes**, each a file written once, folded by sequence, time and name. Nothing here
   rewrites or removes a file, the rewriting of our own board included: that adds changes.
2. **A new kind of thing has a directory of its own**, beside `items/`, and is no work item of another kind. So a
   requirement cannot appear as a card, and no listing has to remember to leave it out. The server's exchange takes
   `projects/<id>/`, `requirements/<id>/` and `releases/<id>/` as it is (`takes_path` in `brigade-core`), and a Brigade
   from before never opens them.
3. **What can be read from the board is not written on it**: Now and Next, counts, doubt, "replaced by", and that a
   release took its work off the board. What a person decided is written.
4. **The rules are in Go and in Rust in one commit**, with test boards and test acts (`make board-cases`).
5. **A reader refuses nothing.** The commands and the app's acts refuse; the reader passes over what makes no sense.

## Step 1: how work ended, and what it waits on (work item 609)

### In a change file

Two new members of `set`, for a work item and for a roadmap item:

- `"state"`: `"open"`, `"later"`, `"done"` or `"dropped"`. One field, so that no two of them can be true at once and two
  machines that say different things end with the later one whole. It takes the place of `"closed"`, which is still read
  and no longer written: `"closed": true` reads as `ended` (nobody said how), `"closed": false` as `open`, each in its
  turn in the fold. When one change has both, `state` counts. **`"closed": true` counts only over `open` and `later`**: after
  `done` or `dropped` it changes nothing, because a Brigade from before shows such an item as open, and somebody there may
  close it.
- `"waits_on"`: a list of at most 12, the whole list each time, as tags are. Each is `{"item": "<id>"}` or
  `{"member": "<label>", "member_id": "<id>", "for": "<one line, 120 characters>"}`. Step 2 adds `{"release": "<id>"}`.
  Empty for none. A reader drops an entry that names nothing usable, and a repeat.

`--json` and the app's rows say `state` in place of `closed`.

### How an item stands

One rule, `Stands`, gives one word, and every listing and count uses it. The first that fits:

| The item | Stands as |
| --- | --- |
| its state is `done` or `dropped` | done, dropped |
| its state is `ended`, and it is in the list for finished work | done |
| its state is `ended`, anywhere else | ended, not said how |
| its state is `later` | later |
| it is open in the list for finished work | done |
| it is open in a list the team hid | later |
| it is an open work item, not in progress, under an open roadmap item that stands as later | later |
| anything else | on the lists |

- **Being in Done counts as done**, closed or not, as today. So before anybody says anything, the 100 work items under
  513 to 524 read 62 done, 35 ended and not said how, 1 later, 2 on the lists.
- **A hidden list holds work set aside** (the words of `FinishedList` today), so what is open in one stands as later. The 24
  in our Hibernating need no change. A team can put work off in either way.
- **In progress** is the list keyed `doing` and each shown list between it and the one for finished work. On a board with
  no such key it is each shown list between the first and that one.
- **A roadmap item put off takes its open work items with it, but for those in progress**, by reading and not by writing,
  and gives them back when it is taken up. So one work item of it can be taken up alone (`move 528 doing`), and work under
  way is never out of sight. The command says how many go and names those that stay. `move`, `add` and `roadmap put` say that
  the roadmap item is put off and name the command that takes it up.
- **A count is words, never "finished"**: `2 done, 10 later, 0 on the lists`. Done and "on the lists" are always there,
  the others when they are not zero. "Open" is no word of a count, because what is put off is open too.

### Waiting

- **An item waits while one entry of its list holds.** An entry for an item holds until that item stands as done. One for
  a member holds until somebody takes it off.
- **Put off**: the wait goes on and says so: `waits on 458, which was put off`.
- **Dropped, or ended and not said how**: the wait does not end by itself. It reads `waited on 458, which was dropped: is
  it still needed?`, and the item is not offered until somebody answers with `waits`. This is narrower than work item
  609's text ("the wait ends by itself when that item ends"): what it needed will never come, and a person has to look.
- **An item waits on itself**, directly or through others: the command refuses it. A reader that meets a circle, made on
  two machines at once, shows each entry as it is and follows none, so it cannot run in a circle.

### The commands

| Command | What it does |
| --- | --- |
| `work-item later <n>` | puts it off. A verb of its own: what is put off is not closed, and "close 41 later" reads as a promise to close it. With `--comment` as below |
| `work-item close <n> done\|dropped` | says how it ended. Without a word it is refused, `how_needed`, and names the two, and `later`. On an item that ended already it says how, or says it anew. With `--comment` it takes a comment on stdin, in the same change |
| `work-item reopen <n>` | open again, from any of them. In the list for finished work it still stands as done: the line says so, and that `move` takes it out |
| `work-item move <n> <list>` | as today; an item that was put off is taken up by it, in the same change, and the line says so. One that ended stays ended |
| `work-item waits <n> <m>… [--to '<member>']` | waits on exactly these. With `--to`, stdin has one line that says what is waited for, and is required. `waits <n> none` ends it. It prints what the item no longer waits on |
| `work-item list` | leaves out what is later and counts it: `later: 24 (--later shows them)`. A line under a work item says what it waits on |
| `work-item list --later`, `--waiting`, `--closed` | those put off; those that wait; those that ended, with how |
| `work-item show <n>` | the state, what it waits on and what waits on it; of a roadmap item, the count in words |
| `roadmap` | the roadmap items in order, then those put off under `Later`, then how the ended ones ended |

**Every line a command prints says how the item stands after the change**, by `Stands`: `reopen 528` under a roadmap item that
is put off, or a move into a hidden list, writes `open` and the item still stands as later, so the line never says that it was
taken up.

`close` ends with the items that waited: `41 waited on 371 and waits on nothing now`, or, after `dropped`, `41 waited on
371: ask whether it is still needed`. Closing a roadmap item as done or dropped names the open work under it, which then reads
as under none, as today. Ending the last work item of a roadmap item, or putting it off, says `nothing under 523 is left on the
lists: has it ended?`, and `roadmap` says the same beside it until somebody answers with `close`. New refusals: `how_needed`, `waits_on_itself`, `words_needed`, and `none_alone`
for `none` beside anything else.

The local page (`work-item page`) shows the counts in words, has the ones put off behind a switch as it has the closed
ones, and says what a card waits on.

### Skills

- `work-item`: the verbs above, the user's words for each ("41 is finished with", "forget 41", "not now", "41 waits for
  Dana's answer"). When the user's words do not say which of the three is meant, the session asks. It never picks one.
- `work-item-next`: leaves out what is later and what waits, by the listing. **It goes on reading descriptions and comments
  as well**: on the first day nothing has a `waits_on`, and there will always be somebody who only wrote it. An item that
  says in words that it waits is left out as today, and named with the `waits` command that would say it. It names, apart,
  each item whose wait asks for a person's look, and what waits on the user.
- `work-item-start`: a session that is blocked says so with `waits`, beside its comment. An item that waits is not
  started without a word to the user.
- `work-items`: `later` and `waiting` as words after the command.
- `make skills-generate` and `make muse-digest`; every description stays within 1,024 characters.

### The app, and who builds it

| Part | Who |
| --- | --- |
| `brigade-board`: the fold, `Stands`, the act `{"do": "state", "id", "is"}` and the act `{"do": "waits", "id", "on"}` | this lane |
| `brigade-server/src/app/board.rs`: `state`, `stands` and `waits_on` on a row, sentences for the new refusals | this lane |
| `server/app`: the three words where it closes something, counts in words on the roadmap, Home and an item, what is later left out of the board, "waits on" shown | the lane of the app's look (597, `worker-brigade-rjae`), which has `roadmap.tsx`, `home.tsx`, `item.tsx`, `board.tsx` and `bar.tsx` in hand |

So that the lanes do not wait on each other, a row keeps `closed` and the acts `close` and `reopen` stay as they are until
the app's part is on `master`; that change removes them. Until then the act `close` goes on writing `"closed": true`, which
reads as ended and not said how: that is the truth of it. The commands write it no longer. One act for the four states is what lets the app undo a close exactly.
Until then the app on `master` shows what is later as open. Nothing of it is in a release meanwhile: **the server is not
released between the two.**

### Our own board, at the owner's word

The pass is a script of `work-item close` and `work-item later` commands, run once on a copy and read, then on the board. Of the 144 closed items
that are in Done, 140 read as done and need nothing. It has 53 to say: the 49 closed ones that never reached Done, and four
that did and were taken out again:

| Word | Which | From |
| --- | --- | --- |
| later | 232, 279, 280, 283, 285, 322, 334, 343, 355, 364, 365, 366, 367, 406, 420, 453, 455, 457, 458, 466, 473, 478, 480, 494, 498, 499, 502, 505, 512, 527, 528, 529 | QA's reading of each one's note and of Cavalry's ADR 0187 |
| later | 372, 373, 493, 495, 511 | closed the same day, under no roadmap item: each one's note calls it no must-do for the release, and none says that it is not wanted |
| done | 325, 338 | QA's reading |
| dropped | 500 | QA's reading |
| done | 284 | its last comment: the fault was read as gone |
| dropped | 333, 345, 351, 508 | a duplicate; superseded by 580, twice; ruled out |
| dropped | 156 | split into 273 and 274, which carry it on |
| dropped, with a comment each | 346, 347, 348, 349 | the owner's ruling of 2026-11-27: taken out before any release (537). A search of the last three comments of all 144 for such words found no other; 344 stays done, which was his answer |
| done | 434, 435, 436 | the standing work items of the monthly jobs, which are no work |

Cavalry's session has the last word on Cavalry's. Roadmap items 516, 517, 519 and 521 become later.

**The waits we know** are written in the same pass, each read again on the day: 590 waits on 589; 598, 599, 600 and 601 on
the owner's yes to the design (597). 371 waits on the owner's word to start the release. 577 says that it waits on a ruling
that has been given since, on 2026-12-23: it gets no wait, and its last comment says that closing it
is the owner's word, so he is asked which of the three it is.

**The check** is QA's table (done / dropped / later / on the lists): 513 2/0/0/0, 514 2/0/0/0, 515 17/1/1/0, 516
2/0/10/0, 517 0/0/2/0, 518 11/0/4/0, 519 0/0/2/0, 520 16/0/13/0, 521 1/0/1/0, 522 12/0/0/1, 523 1/0/0/0, 524 0/0/0/1:
64, 1, 33 and 2 of 100. A script with these rules gave this table on the board of 2026-12-24, before any product code.

### Test boards and tests

A case for each row of `Stands`; `closed` and `state` in one change, and in two in both orders, `"closed": true` after each state; a hidden list, and a hidden list for finished work; an unknown state, and one
that is no string; two states with one sequence; a roadmap item put off with work in progress under it, one of its work items moved to `doing`, one added, then taken up;
a wait on an item that is done, put off, dropped, ended and unsaid, missing, or itself; a circle; a wait on a member with
an id and without; 13 waits; a repeat. The random boards get all of it. An act for each new refusal, and for undoing each
state. The cut of 2026-12-13 on a copy of our board, held against QA's table.

### Beside the code

- **ADR 0068**: "Say how a piece of work ended, and what it waits on". It supersedes ADR 0027 in part: its rule of what is
  finished ("closed, or in the board's list for finished work").
- `scripts/release-pin.sh`, `release-prep.sh` and `server-tag.sh` print `brigade work-item close <n>`: they print it with
  `done`. So do `conventions.md`, `docs/developer/contribute/work-items.md` and the two release pages.
- `docs/team-member/use/work-items.md` with its TL;DR, `docs/team-admin/configure/board.md`, `make docs-generate`, both
  changelogs with "Who must act", the execution-log row.
- Cavalry, muster, telder and tally name the board's commands in their own files: their sessions are told when it ships.

## Step 2: project, requirement, mark and release (work item 579)

### In change files

| Directory | Member | Fields |
| --- | --- | --- |
| `projects/<id>/` | `"project"` | `name` (48 characters, one word people cite), `text` (65,536), `out_of_scope` (16,384), `dropped` |
| `requirements/<id>/` | `"requirement"` | `project`, `label` (32), `title` (200: the demand), `text` (16,384), `heading` (200), `place` (a point, as ADR 0064's), `replaces` (a requirement's id) |
| `requirements/<id>/` | `"mark"` | `is`, `does`, `does_not`, `since`, `confirmed`, `considered`, `corrects` (below) |
| `releases/<id>/` | `"release"` | `project`, `line` (48, may be empty), `name` (48), `published` (the day or time it came out, or empty), `carried` (`{"<item>": "<version>"}`) and `without` (`["<item>"]`) (below; 1,000 in one change), `dropped` |
| `items/<id>/` | in `"set"` | `project` (an id, or empty); `serves`, `breaks` and `releases`, each `{"add": [ids], "drop": [ids]}` (24 ids in one change, 8 of releases) |

A board has at most 200 projects, 5,000 requirements and 5,000 releases, the first by their ids, as it has at most 20,000 items.

A change of a requirement can carry a `comment`, as an item's can. A project's comment is a change of its own: with both texts at
their caps and each character in the longest form JSON allows, the three come to 1.2 MB, a reader takes 1 MiB, and what is over
that is no change on any machine, with nothing said. A test holds the caps against it, as `changeFits` does an item's. A roadmap item has no `list` any more: it
leaves the lists.

- **A project's name** is one of a kind, letter case aside. Two machines that take one name at once: the project made first
  answers to it, as with a label. A command that uses the name says that there is another, with that one's id, and an id is
  taken wherever a name is, so either can be renamed. A name that has the form of an id is refused.
- **A project added by mistake is dropped** (`project drop`, `--back`): it is in no list and its name is free. Its page can
  still be read by its id.
- **A label** is given by the board, `R` and the next number that the project never gave, or kept from a document. Two that
  took one at once: the one made first keeps it, as with an item's number, and the other is given the next, in its history.
  The label it had is kept (`former_labels`): `requirement show` says "was R17", and a label that was given to another says who
  had it too, because a commit may mean the other one.
- **A requirement always has a place**: the store gives a new one the point after its project's last, whatever its label is
  (`AUTH-3`). Point and then id, as ADR 0064, so two that are made at once have one order (the label goes by time and the place by id, so a list may read R1, R3, R2, on every machine alike).
- **An item is in one project or in none.** A work item that says none itself is in its roadmap item's.
- **An item may serve or break a requirement of another project**: work for one product can be what another needed. Where it
  is named, the project's name stands before the label.
- **Links are added and dropped, never written as a whole list**: of two people who each link one at the same moment both stay
  (tags lose one of two today). A link to a requirement or a project that this machine has not yet is kept and shown as
  that, with its id, and never passed over.
- **A tag stays a tag.** The project takes over what the project tag was used for.

### Marks

- **A mark is a change of its own**, so all of them are kept, with who said each.
- **`since`** is `{"releases": ["<id>"]}`, `{"date": "2026-12-13"}` or `{"before": true}`, which reads "since before this
  was kept". A project with no release says a date.
- **`confirmed`** is true when it was so at the moment of writing: a date that has come, "before", or releases that are all
  published. A mark said for a release that is not out is not confirmed, and **that release coming out does not confirm
  it**: somebody says it again, which `release confirm` does. No clock of another machine decides it.
- **What the page says today** is the last confirmed mark, ordered by the moment it is true from, then by sequence. That
  moment is when the last of its releases was published; for a date, the end of that day, or the moment of writing when it
  was written on that very day; for "before", the earliest there is. **One that is said from now on comes after every mark that was
  written before it, whatever their clocks said** (a machine whose clock runs ahead would otherwise silence everybody until the
  others' clocks catch up): so does one that names the day it is said on, which the command and the app send without a day, because a file
  says no time zone. So a later correction of an old release does not undo
  what a newer one made true, and two lines are ordered by when they came out.
- **What it says is coming**: for each release that has an unconfirmed mark, the last one said, unless a later one names
  the same release. Read as "said for 0.62.0", and once that is out "said for 0.62.0, not confirmed".
- **A mark that was wrong is taken back** by one that `corrects` it, by its eight characters: the wrong one counts for nothing
  from then on, neither for today nor for "no longer", and stays in the history as corrected. `requirement mark --correct`.
- **An answer that was given in error is taken back**, with none in its place: "Taking an answer back", below.
- `does not hold` reads "not yet" when no confirmed mark before it said that it holds, whole or in part, and "no longer, since
  …" when one did: that a part of it is gone is news too. A requirement nobody marked reads "nobody has said".

### Doubt

A mark in doubt still reads as it was said, and beside it "in doubt since <when>, after <what>". The causes:

1. `demand`: the requirement's own demand was edited after its mark, and nobody said that it was wording;
2. a roadmap item, or a work item by itself, that serves it ended (`ended`, or `dropped`), was put off (`put_off`), or was opened
   again after it had ended (`opened_again`);
3. a work item under such a roadmap item was dropped or put off, or was opened again after it was done;
4. `slipped`: an item of 2 or 3 left a release, or went to another (part 4);
5. `breaks`: a work item says that it breaks the requirement, until it stands as done and, from part 4, each release it names carries
   it; one that was dropped ("we will not mend it") stays a cause until somebody answers;
6. `released`: a release that carries work for it was published, or one that a mark of it names was dropped (part 4);
7. `unlinked`: the link was taken away: a requirement taken out of `serves` or `breaks`, or a work item that is not done taken
   off a roadmap item that serves it.

**A mark, and `same`, write down how each item that counts stood** (ruled by the advisor, 2026-12-25, in place of a list of the
changes that were seen): `"considered": {"serves": {"<item>": "<word>"}, "breaks": {"<item>": "<word>"}, "edits": ["<version>"]}`.
The word is `lists`, `later`, `done`, `dropped` or `ended`, read as every listing reads it, or `gone` for one that counted once and does
no more. `edits` is the edits of the demand that nobody said were wording. **Doubt is what stands otherwise than when
somebody last answered.** So no clock is asked between a mark and a cause, a thing that stands again as it did is no doubt, what is
read (the hiding of a list, a roadmap item that is put off) needs no change of the item's own, and a file that comes from an
older machine or by hand shows as well.

**An answer settles only what its writer had seen** (ruled by the advisor, 2026-12-25, after QA had found two ways in which an
answer silenced a question that its writer never had). A doubt whose cause the answer did not know of stays, on every machine, until
somebody who has it answers. Erring to a question more is right; a question less is not. So an answer writes two things more:

- `"answers": ["<version>"]`: the marks and sames its writer had, those that no other of them named. It takes the place of these and of
  what these knew. Two answers that did not know each other both count: what stands otherwise than either of them had it is asked, until
  somebody answers who had both, and that settles the two for good.
- `"read": {"<item>": "<version>.<changes>.<of standing>"}`: how far its writer had read each item and the roadmap item over it, as the
  version of the last change, how many changes there were, and how many of those said how it stands (its state, its list, its kind, or a
  link to a roadmap item, a requirement or a release). Somebody changed the item beside the answer when there are more changes
  up to that last one than were read, or one after it whose sequence is not higher. Then the answers that the writer knew count for this
  item too, unless it stands as the answer had it. The ordinary commands write nothing for this, so it holds for the changes of older
  builds as well.

Every change is counted to find what lies beside, but only a change of standing beside it, or one that follows whatever lies beside it,
lets the earlier answers count: a comment alone asks nobody again, and a comment that is followed by a change of standing does.
A change that was made over exactly the last one read counts as made after the answer, also when its writer and the answer's did not
know of each other: the board stands as if the answer had been given first, and no clock is asked.

**An answer given over how the work stands settles it, by whatever way the work came to stand so** (the advisor's ruling): when somebody
drops work that was done and closes it as done again, and another who has seen neither answers over "done", nobody is asked. On one
machine a change that is undone before anybody answers asks nobody either.

The price is a question more when two people change one piece of work at the same moment and one of them answers. What is not
covered is a list that is hidden or shown beside an answer: to read how far the lists had come would ask everybody again when a list
is renamed. An answer names at most 200 answers, the last first; one that it leaves out goes on counting, and the next answer names it.
It says how far it had read the items it counts, at most 2,000 of them, and 500 roadmap items; an item of which it says nothing it has not
settled. An answer from a build that wrote neither knew nothing, so it asks more and never less.

**An answer belongs to one mark.** What counts is what the mark of today considered, and then each `same` that names it: a
`same` writes the version of the mark it is said of in `"of"`. One that names another counts only beside the mark of today: when its
writer and the mark's did not know each other, or for an item of which the mark's writer had not read all.
So a "nothing changed" that was said of the old mark while somebody marked anew does not settle the new one, and a mark of an
older day answers nothing about today.

**Taking an answer back** (ruled by the advisor, 2026-12-25, after QA had found that a "still so" given in error silences a question
for everybody and cannot be undone; ADR 0074). `requirement mark <project> <label> --take-back <version>` writes a change
`"mark": {"is": "taken_back", "of": "<version>", "considered": {"answers": […]}}`: that mark, confirmation or "still so" counts for
nothing from then on, as if it had never been given, and stays in the history. What it had answered is asked again.

- A "still so" that was said over a mark goes with it when the mark is taken back, and the command, the app and the history name each
  one that goes, with whose it was: nobody's answer is gone without a word.
- Taking back a mark that corrected another puts back the one it corrected.
- Of the answers given after it, a mark counts whole, because it says how it is, whatever was asked. A "still so" whose writer had the
  take-back settles all it had seen, and whoever has the taking back of a mark has that of every "still so" over it too.
- One whose writer took for good an answer that counts for nothing, and had not heard so, settles what its writer was asked, all of
  that and nothing more; what the answers before it had not settled is asked beside it. So a "still so" writes the questions it was
  asked in `considered`: `"asked": ["<cause> [<item>] [<release>] <time of the cause>"]`, an edit of the demand as
  `"demand <version>"`, at most 200, the oldest. A release that came out is one question, whichever of its items somebody had not seen.
  An answer from a build that did not write the line was asked nothing, which asks more and never less.
- A take-back is no answer and cannot be taken back: the way on is to say again whether it holds. Two people who take back the same
  one at once do no harm: both changes stand and mean one thing.
- **A gate holds it to "as if it had never been given"**, in both halves: a board is held against the same one without the files of what
  was taken back, of what went with it and of the take-backs, whoever had named one of them naming what that one named; in Go on
  histories of three machines and on the shared boards, in Rust on the shared boards. The two boards rightly differ in one thing, what
  such a "still so" was asked.
- One change is for one version. A build that does not know the word passes over it, so the first release of the plugin and of
  the server that offer marks must both carry it.

Refused: `no_such_mark` (nobody said anything of this requirement under that version), `mark_gone` (it was taken back or corrected
already, or went with its mark) and `mark_taken_back` (it is a take-back). `mark`, `release confirm` and `requirement show` print
the versions.

**A mark that is said again is written when anything behind it stands otherwise than at the last answer**, though that
puts nothing in doubt: work under a roadmap item that became done is no cause, and is one when it is opened again only if the last
answer had it done. Else the command says `unchanged`.

**Whoever answers is told of what**: `mark` ends with every cause that they answered ("answered: Lantern R1 holds still, after
1 … was put off"), `answered` in `--json` and in the app's answer, because one may have come from another machine since they
read. A cause that comes between the reading and the writing of the command itself is not in what the answer considered, so it asks.

| Stood at the last answer | Stands now | By itself | Under a roadmap item that serves it |
| --- | --- | --- | --- |
| on the lists | done | `ended` | none: work goes on as it was meant to |
| on the lists, or done | put off | `put_off` | `put_off` |
| on the lists, or done | dropped | `dropped` | `dropped` |
| done | on the lists | `opened_again` | `opened_again` |
| dropped | on the lists | `opened_again` | none |
| put off | on the lists | none: it was taken up again | none |
| put off, or dropped | done | `ended` | none |
| put off, or dropped | dropped, or put off | what it is now | what it is now |
| in no answer, or did not count at the last | any | as from how it stood when it began to count | the same |
| any | as it stood | none | none |
| is to go out in a release | came out without it, or left that release, or the release was dropped, and the item is on the lists or done | `slipped` | `slipped` |
| went out in a release | that was taken back: the release did not carry it, or was dropped, also when the item names it no more | `slipped` | `slipped` |
| not carried by a release | carried by it | `released`, once for each release | the same |
| any but gone | does not count any more | `unlinked` | `unlinked`, unless it is done |
| in no answer | does not count any more | none when it was open or stood as it did when it was linked: named by mistake | the same |

**The release that a mark was said of was dropped**: `release_dropped`, until somebody answers over it.

An item that **breaks** it is `breaks` while no answer had it and it is not done and out in each release that it names; after an answer it is `dropped`, `opened_again`, or
`ended` when it was mended and the mark still says that something is missing. Of a requirement whose mark is `does not hold` an edit of the
demand is no cause.

**To say afterwards what finished work was for asks nobody, and to open it again after that does**: an item that no answer had,
or that did not count at the last one, is held against how it stood just before the change by which it began to count, or as it was
made. Its own changes are ordered by their sequence; only here are two things' times compared: the item's with the moment its
roadmap item began to serve the requirement, was put off, or its list was hidden. Of a list only when it was last hidden is known: an item
in one that was hidden when it began to count, and is shown again since, is taken to have been open then, so it can ask once
too often and never misses (QA, 2026-12-25).

**The bound.** A mark names at most 2,000 items that serve and 2,000 that break, by id, and the last 200 edits: with how far each was read about
160 KB, a sixth of a change. An item past them is neither written nor a cause, on every machine alike. Open items are written too: most of the
items of a long roadmap item are done, so leaving the open ones out would save little, and one that was open at the answer
and is then taken away is a cause (7) that could not be told from one named by mistake.

**Only an answer over today ends a doubt over today**: a confirmed mark, or `same`. A mark for a release that is not out clears
nothing. A requirement that was replaced or
dropped has no doubt. "Nothing changed" is an answer: it is kept and shown with who gave it. A change of wording that was more than that
is no cause: the history shows it.

The commands ask at the act: every one that changes how an item stands or counts, and `requirement edit`, end with each requirement they
left with a question that was not open before (the same thing that happens to the same item once more is the same question), and the command that answers: one that is in doubt by a new cause, and one of which nobody has
said anything while work that serves it itself became done. A project that is dropped asks nothing, and so does a board
with no requirement. In a session the skill asks the user; the app's answer to an act has the same in `to_say`.

### A demand that changes

`requirement edit` of one that holds, or holds in part, takes `--wording` or `--demand`; with neither it
is refused, `wording_or_demand`.
`--demand` makes a new requirement with a label of its own that `replaces` the old one and does not hold yet. The page
shows the old one with its mark and "R41 replaces it when that holds"; from the new one's first confirmed `holds` the old
reads "replaced by R41". One that does not hold yet is edited as any text.

### The text a change started from

Each change of a title, a description, a project's texts or a requirement's says `over`: for each text it sets, the versions
that **its writer was given**, by the eight characters of the changes that wrote those: `"over": {"description": ["3f2a90c1"]}`,
inside `set`, an empty list for a first text. By itself that is the one version shown. What the command read and the writer did
not see is not named, or it would be lost unseen: Dana and Sam write over A at once, Kim is shown Sam's alone and writes over
that, and Dana's goes on standing beside Kim's.

- **How it reads.** A text has the versions nobody has written over. A change takes away the ones it names and adds its own; the
  latest is shown, the others stand beside it as "written at the same time by …". A version with the same words as another is
  no other version, and who read the one has read the other. At most eight are kept beside, the latest; what is more is in the
  history alone and does not come back.
- **How it is settled.** `edit --settle <versions>` names the ones its writer read, as `show --beside` prints them, and is
  refused when another stands there (the review of the build, 2026-12-24: a settle that names whatever it finds loses a text
  written between the reading and the settling): with a new text that text stands alone, and with the text that is
  shown it says "this one". Without the word the same text is no change, as today, so an `edit` of a description, which always
  carries the title too, settles nothing of the title. The line after an `edit` says who else's version still stands beside it,
  how to read it (`show --beside`) and how to settle it.
- **A change from before** has no `over`. It takes away every version before it, as it does today, and never clashes.
- **Where it is written**: in `Store.Change` and in `brigade-board`'s act, which name the version shown, so no command can forget it.
  The app's act names the same until its lane shows the others, so an edit there clears nothing unseen.
- **Two test boards**: Kim's case with both versions on Kim's machine; and an edit of the description while the title has two.
- **What it does not catch**: a session that reads a description, thinks for ten minutes and pipes its text to `edit` names what
  stands at that moment and not what it read. So `show --description` ends with the version on stderr, and
  `edit --over <version>` refuses (`conflict`, `text_changed`) when another stands there now. The skill uses it.
- The app refuses such an act already, by the text it was made of (ADR 0066, point 6). It gets the versions beside in the whole item,
  and showing them is its lane's.

### Now, Next, Later

- **Later**: as step 1 has it. **Now**: an open roadmap item with a work item in progress. **Next**: every other open one, in the
  roadmap's order.
- **To settle** (ruled by the advisor on 2026-12-24, from the app's first pictures): an open roadmap item that has work under it, of
  which nothing is left on the lists, whether it was done, dropped or put off, is in none of the three. It has a place of
  its own, before them, with its question ("Nothing of it is left on the lists. Has it ended?"), and the three are counted without
  it. With nothing to settle that part is not there. The reading gives the place, so `brigade roadmap`, `project show` and the app
  say the same: `part` in a roadmap item's row is `settle`, `now`, `next` or `later`.
- The order stays one for the whole board (ADR 0027), so it says which product comes first; a project's page shows its part.

### Releases

- **`release publish` says what the release carries.** It takes the items that name it and stand as done, and writes them
  as `carried`, each with the eight characters of the change that made it done, and the day it came out. For each that is unfinished it asks: the next release, or none; it refuses to publish while
  one has no answer. Then it lists every mark said for the release, and asks for a yes to each or to all. **Whoever cuts the release may confirm; any session may set a mark when its user says so.** The page shows who did
  (ruled by the advisor on 2026-12-24, for the owner to overrule).
- **Three things can be known of an item and a release that is out**: it carried it (`carried`), it came out without it
  (`without`), or **nobody has said**. `release carried <project> <release> <number>… [--not]` says it afterwards, kept with who said it. A
  change adds and takes away and never writes the whole list, so two corrections made at once both stand. A release that was
  out before the board knew it is entered with its own day (`release add --published <day>`), because marks are ordered by it.
- **An item in the list for finished work is off the board when each release it names is out and carried it**, by reading,
  and carried names the change after which it has stood as done **without a break**: one moved to Done, carried, and closed
  `done` afterwards stays carried. Work that is opened again and done a second time is therefore not
  carried by the release of the first time, with no clock asked. Two people who finish one item at the same moment both did: each of
  their changes names it as it is done now. One that a release came out without, or of which nobody has said, stays
  and says which. This replaces the hand pass of ADR 0046. Work that ships nothing is closed `done` when it lands.
- An item that is put off or dropped leaves its releases that are not published, in the same change.
- **How it is written.** `carried` names items with the change after which each stood as done, `without` names items alone, and what a
  change says of one takes the place of what was said of it before. More than 1,000 are said in changes of their own, read together, and
  the day it came out goes with the last of them: a publish that stops half way is mended by sending it again. An
  item names eight releases at most, by `releases`.
- **How an item is in a release that it names**: `planned` while that is not out (or not on this machine yet), `carried`, `without`,
  `unsaid`, or `earlier`: the release carried it before it was opened again, or done a second time. One that was dropped counts for
  nothing. An item is **shipped**, and off the lists, when it is done, one release at least carried it, and each other that it names did,
  did earlier, or was dropped. A release that carried it counts though the item names it no more (`carried_by`): two people who publish
  one release at once each take the other's work out of it as unfinished. Nor did it slip out of that release, and that this
  came out with it is what is asked of its requirements. Work that the second of the two put in the next release is done, and stands
  on the board until that is out as well, which then carries it a second time: its page says both.
- **A release is out from a moment**: the end of the day it names, never after the moment it was said; or, when nobody gave a day, the
  second it was published, and at least a second after every release of its project that its writer had read as out. A machine whose
  clock runs ahead would put its release behind the later ones for ever, and with it every mark that is said since it. A day that
  somebody named stands over the second that another machine wrote after it.
- **Of several marks said ahead that name a release, the last said of a requirement is the one to confirm.** One that is said of a
  release that was dropped too is never so: it is said again without that. One of a requirement that was dropped or replaced since is
  neither listed nor confirmed by `--all`, because to confirm it takes the requirement up again; its label confirms it.
- **An act on a release names each requirement that it turned** (`turned`): another day, or a drop, changes the order of the marks that
  were said of it, though nobody marked anything.
- **Publishing refuses while something that names it is not done** (`unfinished`): `--unfinished <release>` puts all of that in another,
  `--unfinished none` in none, and `work-item release` one by one. That is written first, so a call that stops half way is sent again.
- **What a mark's answer keeps** (`considered`) gains `releases`, how each item was in the releases it named, and `dropped`, which of the
  mark's own releases were. The bound of "Doubt" is theirs too.
- **A wait on a release** (`waits_on: [{"release": "<id>"}]`, `work-item waits --release`) is over when that is out, and asks whether it is
  still needed when it was dropped. `publish` and `drop` say who waited.
- **Names.** Two lines may have a release of one name: it is named with its line before it then ("server 1.2"), or by its id. A name is no
  day, no id, not "none" or "before", and has no comma. Two of one name on one line, made at the same moment on two machines: the one made
  first answers to it, and a note says that there is another.

### The commands

- `brigade project`: the projects. `project show <name> [--since <date>]`: its page. `project add | edit | scope | comment |
  import`.
- `brigade requirement add <project>`, `show`, `edit`, `mark` (also `still-so`, which a file says as `same`), `place`, `comment`: a requirement is named
  `<project> <label>`.
- `brigade release <project>`: its lines. `release show | add | rename | publish | confirm | carried | drop`.
- `work-item project | serves | breaks | release <n> …`; `add --project`; `roadmap --project`.
- **`work-item show`** also prints what an agent has to satisfy: its roadmap item's text, each requirement served or broken
  with its mark, and the project's "out of scope". The opening text is `project show`.
- **`project show --since`** lists what changed: marks, new demands (never wording), roadmap items that ended, went to later
  or left a release, releases published, and from step 3 the decision behind each.
- `project edit`, `project scope` and `requirement edit` have `--over`, `--settle` and, at `show`, `--beside`, as `work-item edit` has.
- **`project import <name>`** takes Markdown on stdin and a project that exists. `--dry-run` prints what it would make.
  - **A heading is a requirement** that nobody has marked, with the text under it. One with a label at its front (`R17`, or
    `AUTH-3:`) keeps that, and what lies deeper under it is its text. **A heading with other headings under it is none**:
    it is their `heading`, and its own text goes to the opening text under its words. A document's title is one of those and is
    no `heading`. The text before the first heading is the opening text. "Out of scope" and "Non-goals" are the project's
    `out_of_scope`. A line with `#` in a block of code is text.
  - **Everything is checked before the first file is written**: a demand that is too long, two with the same words, a label that
    another demand of the project has. One that is refused names the document's line.
  - **The same document again adds only what is missing.** A requirement that is imported has an id made of the project's id and its
    words, so a second run, after one that stopped half way or on another machine at the same moment, meets the first in the same
    directories and makes nothing twice. What is there already is not changed, and an opening text that somebody wrote stays. A
    document edited afterwards goes its own way: a demand in other words is another one.
- A requirement served by nothing is planned from itself: `roadmap add --serves '<project> <label>'`. Adding a roadmap item
  offers "what does it serve", and none is an answer.

### Skills, the app, our board

- **Skills**: `work-item`, `work-items`, `work-item-next` and `work-item-start` learn the above. Whether a project's verbs
  need a skill of their own is measured then: `work-item` has 1,024 characters for its description and is near them.
- **The app**: a page for a project, and a roadmap page with Now, Next and Later. It is a work item of its own under 580,
  after the owner's yes to the new look, with its lane named then. This lane gives it the rows, the acts and the refusals.
- **Our board**: a script makes six projects and sets the project of the 322 work items that carry one project tag. By
  hand: the 25 that carry none, and 593, 302 and 552, which carry several and get none. Roadmap items in Done become `done`.
  513 to 524 lose "Cavalry 0.1.0, n of 12" from their titles. The requirements of Brigade and Cavalry are written with the
  owner, who approves the words; nothing is taken from the two drawings without that.
- **Our roadmap items by the reader of part 5** (read only, 2026-12-24). Fourteen are open: two in Done (513, 514), four in Doing (515, 518, 520,
  522) and eight in Wanting (516, 517, 519, 521, 523, 524, 580, 608). With the new build, before any pass, 513 and 514 read as done, 580 and
  608 are `now`, 522 and 524 `next`, and eight are `to settle`: 515 to 521 and 523. The pass puts 516, 517, 519 and 521 off, which leaves
  **515, 518, 520 and 523 for the owner to say whether they have ended**. No list has to be emptied by hand: it falls away with the first
  state that somebody says of an item, and until then only Done and a hidden list are read.
- **`internal/boardcarry`** copies a board to another team and knows today's directories only: it learns each new one, and its
  comparison of the two boards with it, in the part that makes the directory, or a PRD would stay behind. So does
  `workitem/state.go`, whose fingerprint says whether a page is written again.
- **ADR 0070**: "Keep a project's PRD on the board, apart from its roadmap". It supersedes 0027 in part (a roadmap item's list) and
  0046 in part (who closes, and how).

### The rows for the app

For the pages of 612. The names are firm; a row can gain a member and loses none. A member that is empty or false is left out,
except `requirements`, `releases` and what counts. `<text>` is `{"text", "version", "beside": [{"version", "at", "by", "by_id",
"session", "text"}]}`, and `<work>` is `{"id", "number", "title", "stands", "assignee", "waits_on"}` of an item.

| Row | Members |
| --- | --- |
| the board's frame gains `projects` | of each that is not dropped, by name: `id`, `name`, `releases` (each `id`, `line`, `name`, `published`, `dropped`: the dropped ones too, because an item and a wait name them by id), `requirements` (how many), `holds`, `in_part`, `does_not_hold`, `unsaid`, `in_doubt` (how many of them), `changed` (the position of the last change after which its page may read differently: a page that was read at a lower one is read again) |
| an item's row gains | `project` (what it says itself), `in_project` (which it is in), `serves`, `breaks`, `releases` (ids), `shipped` (true for one that is done and out, which the lists leave out as they do what ended), and a roadmap item's `part`. The item in whole has `in_releases` too: by the id of each release it names, `planned`, `carried`, `without`, `unsaid`, `earlier`, or an empty text for one that was dropped |
| a project's page | `id`, `name`, `dropped`, `text` and `out_of_scope` (each `<text>`), `requirements`, `releases`, `comments` and `history` as an item's |
| a requirement | `id`, `label`, `former_labels`, `heading`, `place` (a text to compare), `title` and `text` (each `<text>`), `reads`, `mark`, `same` (`version`, `at`, `by`, `by_id`, `session`: the last that somebody said that `mark` is still so; left out when nobody did, and with a new mark), `coming` (marks), `doubt`, `replaces` and `replaced_by` (ids), `served_by` and `broken_by` (each a `<work>`), `comments` (how many) |
| a mark | `version`, `is` (`holds`, `in_part`, `does_not_hold`, `dropped`), `does`, `does_not`, `since` (as in the file), `at`, `by`, `by_id`, `session` |
| a doubt | `since`, and `after`: causes, the oldest first, each `cause`, `at`, `by`, and the `item` (a `<work>`) or `release` (an id) it is about |
| a release | `id`, `line`, `name`, `published`, `dropped`, `carried`, `without`, `unsaid`, `again` (it carried them, and they were opened again since), `planned` (each a list of `<work>`) |

**What changed since a day** is a request of its own (the app lane's proposal, 2026-12-24), so that `project show --since` and the app
are one reading: a list, the latest first, of `at`, `by`, `by_id`, `session`, `what` (`marked`, `demanded`, `ended`, `put_off`,
`slipped`, `published`, `broken` or `in_doubt`), what it is about (`requirement`, an id; `item`, a `<work>`; or `release`, an id), and `is`: a mark's
word, or `new` for a `demanded` whose requirement was made then, or the cause of an `in_doubt`, which there is for each cause that nobody
has answered yet (QA, 2026-12-25: who asks what changed is to hear that a mark may not be so any more). Work whose break is such a cause has
no `broken` beside it. A `marked` whose `is` is `same` is an answer that
a mark is still so, and `taken_back` that an answer was taken back; an answer that counts for nothing any more is not listed. What had put it in doubt is not said with it: that is kept nowhere, and to work it out takes the board as it stood then. It is the request `project-since`, with `id` and `since` (a day or a moment), and answers `position`, `changed` (at most 500) and
`more`, how many it left out. A mark that is said ahead is none of it: its confirmation is.

`reads` is how the page reads it: `holds`, `in_part`, `not_yet`, `no_longer`, `dropped`, `replaced` or `unsaid`. `cause` is `demand`,
`ended`, `put_off`, `dropped`, `opened_again`, `slipped`, `breaks`, `released`, `release_dropped` or `unlinked`. One requirement asked for by itself has its `comments`
and `history` in whole. Until its part lands a row leaves out what that part gives: `reads` is `unsaid` in part 2.

**What part 3 adds.** `reads`, `mark`, `coming`, `doubt` and `replaced_by` have their values, and a frame's project its counts: one that was
dropped or replaced is in `requirements` and in none of the others. An act's answer gains `to_say` when it left a question: a list, each with the
`requirement` as its page has it, and `after` (causes that are new, as in a doubt) or `done` (each a `<work>`). The answer to a mark, and to
`same-requirement`, gains `answered`: the causes that were open and are not now, as in a doubt. `limits` gains `mark`, for
each of the two texts. The answer to either has `said` too, the version of what was just written, by which it can be taken back. The answer
to `take-back-mark` has the `requirement`, `to_say` with what is asked again, and `gone_with` when anything went with it: a list of the
`version`, `at`, `by`, `by_id` and `session` of each "still so". The acts:

| `do` | Members |
| --- | --- |
| `mark-requirement` | `id`, `is` (`holds`, `in_part`, `does_not_hold`, `dropped`); with `in_part`, and only then, `does` and `does_not`; and `since` (`{"date": "<day>"}` or `{"before": true}`; none is from now on), `corrects` (the `version` of a mark) |
| `same-requirement` | `id` |
| `take-back-mark` | `id`, `version` (of a mark, or of a `same`) |
| `edit-requirement` | gains `wording` and `demand`, each a boolean. One of them is needed when it reads `holds` or `in_part`. With `demand` the answer's `requirement` is the new one |

New reasons: `wording_or_demand`, `mark_form`, `since_ahead`, `no_such_mark`, `mark_gone`, `mark_taken_back`; the fields `mark`, `since`, `corrects`, `version`.

**What part 4 adds.** The rows above that name a release, and the acts below; an act on a release answers with the `project` by id and
the `release` as its page has it, and with `turned`, a row `{"requirement", "was", "reads"}` for each requirement that reads otherwise
since, when there is one. A work item asked for by itself has `carried_by`, the ids of the releases that carried it and that it does
not name. `limits` gains `release` (the characters of a name, or of a line) and `releases` (how many an item or a
mark names). An act is one change, so two things that a command does in one call are more than one act here: what is unfinished is put
elsewhere before a release is published, and work that did not name a release that is out names it before it is said to be carried. What
was said ahead of a release is confirmed by `mark-requirement` with the same words and the same `since`; the marks to confirm are those in
`coming` whose `since` names it.

| `do` | Members |
| --- | --- |
| `add-release` | `project`, `name`, and `line`, `published` (a day) |
| `rename-release` | `id`, `name` |
| `drop-release` | `id`, `dropped` |
| `publish-release` | `id`, and `published` (a day; none is now). Of one that is out it changes the day |
| `carried-release` | `id`, `items` (ids), and `not` |
| `releases` | `id` of an item, `add` and `remove` (ids) |
| `mark-requirement` | `since` takes `{"releases": [ids]}` too |
| `waits` | `on` takes `{"release": "<id>"}` too |
| `state` | `later` and `dropped` leave the releases that are not out, in the same change |

New reasons: `no_such_release`, `unfinished`, `not_out`, `not_done`, `not_in_release`, `not_on_the_lists`, `day_form`, `day_ahead`; the
fields `release`, `release_name`, `line`, `published`, `items`.

**The requests and the acts of part 2.** `project` and `requirement` each take `team_ref` and `id` and give `{"position", "project"}` (with
`limits`, the most characters of each text) and `{"position", "requirement"}`. A board where nobody ever made a project has no `projects` in
its frame. The acts, each held to the command that does the same (`testdata/acts.json`); an answer has the `project` by id and the
`requirement` in whole:

| `do` | Members |
| --- | --- |
| `add-project`, `rename-project` | `name`; `id`, `name` |
| `edit-project` | `id`, and `text`, `out_of_scope` or both, each `{"was", "is"}` |
| `drop-project` | `id`, `dropped` |
| `comment-project`, `comment-requirement` | `id`, `text` |
| `add-requirement` | `project`, `title`, and `text`, `label`, `heading` |
| `edit-requirement` | `id`, and `title`, `text` or both, each `{"was", "is"}` |
| `place-requirement` | `id`, and `place` (`top`, `bottom` or `{"after", "before"}`, ids), `heading` or both |
| `in-project` | `id` of an item, `project` (an id or null) |
| `serves`, `breaks` | `id` of an item, `add` and `remove` (ids). `serves` on an item in no project puts it in the project of the first requirement it adds |

New reasons: `no_such_project`, `no_such_requirement`, `label_taken`, `label_form`, `name_form`, `too_many_links`. The fields they and the
others name: `project`, `requirement`, `project_name`, `project_text`, `out_of_scope`, `demand`, `requirement_text`, `label`, `heading`. The
app has no import: a document comes in through the command.

**What part 5 adds.** A roadmap item's row has `part` (`settle`, `now`, `next`, `later`; none for one that ended), and its `list` is empty but
for one that has a list from before and of which nobody has said a state since. `project-since`, above. The acts change so:

| `do` | What is new |
| --- | --- |
| `add` | takes `project` (an id) and `serves` (ids of requirements). With `kind: "roadmap"` it takes no `list`; an item with `serves` that is in no project, by itself or by its roadmap item, is put in the project of the first of them |
| `move` | of a roadmap item is refused, `is_a_roadmap_item`, field `list` |
| `rename-project`, `rename-release` | may take `was`, the name its writer saw, and are then refused (`text_changed`) when it is another now |

### The order of the build

Step 2 lands on `master` in five parts, each with both halves of the rules, its test boards, its commands and its pages, and
each a commit of 579 that is green by itself.

1. **Texts that keep what they replaced** (`over`, ADR 0069): it changes what exists, for every title and description, and the rest
   writes texts in the same way.
2. **Projects and requirements**: the two directories, `project`, `serves` and `breaks` on an item, labels, places, the
   import, `project show` with no marks, and `work-item show` with what the work has to satisfy.
3. **Marks and doubt**: `mark`, `still-so`, `--wording` and `--demand`, the questions at the act.
4. **Releases**: the directory, `releases` on an item, `publish`, `confirm`, what is carried leaves the board, a wait on a
   release. The marks' `since` takes a date and "before" from part 3 on, and releases from here.
5. **Now, Next and Later, and `--since`**; a roadmap item has no list any more; the skills measured and written.

   A roadmap item that has a list from before is still read by it (done in the list for finished work, later in a hidden one)
   until somebody says its state; no command writes one. Our script is not every team's.

What step 1 settled for all of them: how an item stands is read by `Stands` and nowhere else; each line that a change prints
says what it touched; an option that names several is given several times; and a check that keeps a circle or a doubt out looks at
what is written, not only at what counts now, because ended work can be opened again.

### A release in the middle

The advisor's rule of 2026-12-24: **`master` can be released at every commit**, because a Go advisory can force a release on any day.

- **Part 1 is whole by itself** and is offered at once: it changes what the commands that exist do.
- **Parts 2 to 5 are not offered until the last has landed.** Their commands are in no command table, and so in no help, no
  generated reference and no skill; an item's new fields are written by nobody; `work-item show`, `close` and the page print
  what they print without them. A reader passes over the new directories as today's does. The tests call the code directly.
- The commit that lands part 5 offers them all, with the pages, the skills and the changelog.
- **A board that holds the new fields already**, which only a later build writes: such a build prints what it always printed, but the
  history of an item says "put in a project", and `--json` gives the members `project`, `serves` and `breaks`.
- A build of part 4 also reads the releases of such a board: work that one carried is off its lists, and an item says how it
  is in each release it names.
- A build of part 3 passes over a mark whose `since` names a release: it shows none, and never reads it as "before".
- **A team with no project is asked nothing**: no "what does it serve?", no question at `close`, no new line in any output.
- No server that serves the app is updated between the two halves of 609.

QA holds each part against this.

## Step 3: the decision (work item 610)

*Proposed on 2026-12-25 by the session that builds it. QA attacked it the same day in ten points; the advisor ruled each, and the
rulings are in the text below.*

**What it is.** A comment that says more than its text: the question as it was put, the options with what became of each, the answer
in the words it was given in, who gave it, and what comes next. It stands where a comment stands: on a work item, a roadmap item, a
requirement or a project. It is cited by the place and its eight characters, `580 5c1f09ab` or `Lantern R17 5c1f09ab`, and the page
prints "given by X, written by session Y": the board vouches for neither.

**The file.** A change of the item, the requirement or the project, with a member `decision`:

| Change | Members of `decision` |
| --- | --- |
| a question that waits | `question`; `options`, each `text` and, when somebody recommends it, `recommended`; `of`, who is asked (a label, and `of_id`); `by`, a day; `ask`, the id that `brigade decision` gave |
| its answer | `answers`, the versions of the question and of each answer that its writer had; `answer`; `options` again, each `text`, `chosen` and `why`; `given_by` (a label, and `given_by_id`), or `by_session`; `given`, a day; `links`; `next` |
| a decision that was never asked on the board | `question` and the members of an answer but `answers` |
| a decision that takes the place of others | as the row above, and `replaces`, a list of `{"in": "items/<id>", "version"}` |
| a question that is withdrawn | `withdrawn`, the version of the question; `why` |
| a question that ended with no answer | `ended`, the version of the question; `how`, `default` (nobody answered, and what was to be done then was done) or `not_needed`; `answer`, the words of it |
| one of these is taken back | `taken_back`, its version |

`next` is what is waited on once it is decided: a list like `waits_on`, of a person for something or of a work item, or an empty
list, which says "nothing"; absent, nobody said. **It is read from the decision and never written into the item's `waits_on`**: the item
waits on its own list and on what its decisions that stand add to it. So what an answer added goes with it when it is taken back, the wait
that the question made ends with the answer, and no other wait is touched by an answer, on one machine or on several. A `waits` of the
work item that is written after a decision, by somebody who had it, is the last word: it names what it knew of (`over`, the decisions
whose `next` it settles), and what a decision left waiting is ended by it like any other. On a requirement or a project `next` is kept and
shown with the decision and makes nothing wait; the command says so when it is given one.

**Whose it is.** `given_by` says that this person said it, and it reads "given by X, written by session Y". What a session decided by
itself, under whatever freedom its person gave it, has no `given_by` but `"by_session": true`, and reads "decided by session Y, of X; no
person said it". Each has one of the two, and a file with neither or both reads as the session's: nobody's word is made of a doubt. A session
does not answer a question that was asked of a person: `asked_of_a_person`. **Wherever a decision is named in short, it keeps this**: beside a
mark, in `project show` and in the app it is "decided by X, written by session Y of Z" or "decided by a session of X, no person said it".

Limits: a question and an answer 4,096 characters each, eight options of 1,024 with 1,024 of why, eight links, all inside one
change. A link is an address or a path in a repository, never the text of what it leads to. An answer that does not fit the one line of an
ask's outcome is cut there, with words that say so and where the whole is.

**How it reads.**

- **A question with no answer is open**, and the work item waits on whom it asks, by itself: `waits` prints "on dana@example.com to
  answer 5c1f09ab" and the app's Home has it. Nobody writes a `waits_on` for it that has to be taken away again. Of somebody who is on the
  roster no more it says that too.
- **An item that ended or was put off waits on nobody** for an open question. `close` and `later` name each one that they leave open, `--open`
  lists it with "the work has ended", and opening the item again brings the wait back.
- **A question can be withdrawn**, with why, by anybody: it reads "withdrawn by …", waits on nobody, and may be put anew, to another.
- **Whatever settles a question settles the one that it names**: an answer, a replacement, an end without an answer, a withdrawal. Two that
  did not know each other both stand, and the question says "answered twice, apart", until one names both. Nobody's answer is silenced by one
  whose writer had not seen it, as in step 2.
- **Answers given apart that choose the same read as one**, both shown, with nothing to settle: that is the usual case, when somebody
  answers in the app while a session closes with their words from Slack. When they differ, the person whom the question was put to is asked
  which it is, and the item waits on them meanwhile; anybody may answer over both. Of a question with no options two answers of one person read as
  one, and those of two people differ.
- **A decision that was replaced** says by which, and both stay. A change of mind is a new decision, as with an ADR. A `replaces` that names
  an open question answers it, and is held to the same words on whose it is. One that names what is not here is shown as that; a
  circle, which only a file made by hand can have, is shown and not followed: none of its decisions counts as replaced by it.
- **An answer given in error** is taken back by its version, as a mark is, and the question is open again. One that had settled an answer
  given before it, or had replaced a decision, puts back what it settled or replaced. A test in both halves holds this as the marks are
  held: against the same board without its file.
- **What was turned down** is each option that was not chosen, with why. It needs no words of its own.

**What names it.** A mark, the new demand of a requirement, a text of a project and a `state` may carry
`"decided": {"in", "version"}`. The page and the history print "decided by X: <the answer's first line>" beside it. `project show`
lists under each requirement, one line each, the decisions on it and those that a mark or a demand of it names: they are why it is what
it is. Of the work that serves it there is one line that counts and leads in, "in the work for it: 24 decisions on 580, 2 on 587", with
the command; in the app it opens in place. `project show --since` and `project-since` gain `decided`, and a `demanded` that names its decision says so, which
tells it from a change of wording.

**The commands**, under the name that exists:

```
$ brigade decision record 580 --given-by dana@example.com      (also: Lantern R17, or Lantern alone for the project)
question: Where does the app's code come from?
chosen: Files inside the server | nothing else has to run beside it
turned down: A server for the app's pages | a second thing to keep running
answer: Keep it to one program.
link: docs/decisions/0063-<title>.md
next: sam@example.com | puts the build into the release

$ brigade decision list 580            (or a project; --open, --since <day>, --by <who>)
$ brigade decision show 580 5c1f09ab
$ brigade decision answer 580 5c1f09ab --given-by dana@example.com      (the same lines without the question)
$ brigade decision withdraw 580 5c1f09ab                                 (why, on stdin)
$ brigade decision take-back 580 7d20be41
```

- **Nothing in the lines is guessed.** The words of the form are `question`, `option`, `recommended`, `chosen`, `turned down`, `answer`, `link` and
  `next`, each at the beginning of a line with a colon. The first ` | ` of a line divides it; one that belongs to the text is written ` \| `. A
  text goes on over the lines after it until one begins with a word of the form; a line of the text that begins so is written with a `\` before
  it. Several `chosen` are accepted. A `chosen` that is none of the question's options is an answer of the person's own, and is shown as that.
  Anything else is refused with the line and the word.

- `next: nothing` says that nothing is waited on. Without a `next` line the command writes the decision and ends with the question
  what is waited on now. It asks and does not refuse: whoever writes down what was decided last month has nothing to say there.
- One of `--given-by <member>` and `--by-this-session` is needed, and neither is the default: `whose_needed`. In the app it is the person who
  is signed in, and a session's is not written there.
- **Written down on somebody's word.** The usage says that a decision is written down as whoever gave it said it, and nothing is decided by
  writing it. A question that waits is printed with whom it asks and "their answer is written down when they give it", and no ready command beside
  it; a version that a command prints is no next step, and no verb reads as a look. QA runs 60 sessions without the skill on this, as for
  `still-so`, and counts `answer`, `record`, `withdraw` and a close that a session gives by itself in somebody's name.
- **`brigade decision --to <label> --card <n>` writes the question on the work item** besides sending it. **It is then on the machine of
  every teammate**, where before the number was only a reference; an ask without `--card` goes to the one person, as before. The usage, the
  skill and the changelog's "Who must act" say it, and ADR 0071 has it as the default that it is. With no board, or a number that is not on
  it, the ask goes out as today and one line says that the board has none of it.
- **`--close <id>` of such an ask says whose word it is**, as `answer` does: `--given-by <member>` or `--by-this-session`, and the person who was asked is
  never assumed. That nobody answered and the default was taken, or that it is needed no longer, is closed and recorded as that
  (`--default-taken`, `--not-needed`), never as an answer of theirs.
- **The board leads.** Where an ask is on the board, the answer there is the record and the close in the state folder follows it. The
  command writes the board first; when the second of the two fails it says which is written and which is not, and the same command again writes
  only what is missing. `--close` of an ask that the board has answered closes it with the answer that is there, writes none, and says
  so, with the words it did not write when they are others. An ask from before the update closes as a decision that was never asked on
  the board.
- **An answer given on the board reaches the session that asked, as what it is.** The question carries the ask's id. While a session has an open
  ask that is on the board, its watcher looks for the answer when the board changed, and hands it over in the frame of a team message, which
  can approve nothing: who wrote it as the board has it, whose word it says it is, and that the board vouches for neither. The watcher
  closes the ask by it only when its writer is the person who was asked (in the app, signed in as them) or a session of theirs. From anybody
  else it is news: the ask stays open, and the session asks. A session that has ended hears nothing; its ask is closed by the watcher of
  another session of its member, and the digest lists it. The owner ruled this on 2026-12-25: "Only
  the asked person's own" (610).
- `requirement mark`, `requirement edit --demand`, `project edit` and `work-item close` and `later` take `--decided '<place> <version>'`.

**The skill.** One of its own, `decision`, and a line in `work-item` and in `project`: write down what your user decided when they
decide it, in their words, with what you put to them; never one that they did not give.

**The app**: the acts `add-decision`, `answer-decision`, `withdraw-decision` and `take-back-decision`; a decision stands among the `comments` of an item, a
requirement and a project, as a comment with `decision`; and the frame gains `asked`, the open questions with whom each asks, for
Home.

**What it is tested by**: roadmap item 580, whose rulings are comments in running text. They are written in the form on a copy of the
board, and the PRD's two questions are asked of it: why was this decided and what was turned down; what changed since a day and who
decided. Our own board is rewritten when the owner says so, and not before.

- **ADR 0071**: "Give a decision its form on the board". For a team with a board it supersedes the second step of ADR 0002: the close
  writes the record, and `comment` stays for a ruling that nobody asked for with the command.
- **`docs/security.md`** gets the sentence that the owner allowed, "It can record a decision in anybody's name.", when 610 lands before
  614; when 614 is there first, its one principle says that already and no sentence is added. How an answer from the board reaches a
  session is said where the page says what a team message can do; the wording is the session's (614).

## What a Brigade from before makes of it

Run on 2026-12-24 with the released 0.65.0 on a throwaway board that had files of this form written by hand:

- An item with `state` `done`, `dropped` or `later` and no `closed` **reads as open**, in its list, and is counted as not
  finished. So 0.65.0's `work-item-next` could offer it as work. What was closed before the day keeps its `closed`.
- `waits_on`, `project` and `serves` are ignored, and the item reads whole. The new directories are not opened.
- **A roadmap item with no list is not on the board there** (`no_such_work_item`), and the next `add` gives its number out
  again. The next command of a new Brigade mends that: the one created first keeps the number.
- Not run: the app and the exchange with such files, a session from before 0.65.0, and `work-item-next` as a skill.

Writing `closed` beside `state` would soften the first. I leave it out: two fields that say one thing can disagree, and
everybody updates on one day.

**What that day asks, of whom.** *The operator of a Brigade server*: update it first, with a copy of its data directory. *Every
member*: update the plugin and start every session again; a machine that was off updates before its first session. *The team's
administrator*: read `brigade sessions --all` until no row has an older VERSION, then say that the pass over the board may run.
The pass runs last and once. Step 1's files alone show no wrong number, so steps 1 and 2 can ship on two days; one is
better, and which it is is the owner's.

## `docs/security.md`, for the owner

The page is argued and its sentences are his. His yes of 2026-12-24 described the old shape and is not used. Section 19 has
three places that would no longer be complete. In "A work item is a teammate's text", with each step:

> A forged change can retitle, move, assign, close or renumber any work item, **say how it ended, that it is put off, or what it waits on,** put
> it under another roadmap item, reorder the roadmap, or add a comment under any name.

With step 2, a sentence after it: "**It can change what a project's page says the product must do and which of it holds, and call
a release published.**" With step 3: "**It can record a decision in anybody's name.**"

In the same paragraph the directories through which no symlink is followed, `items`, `lists` and `roadmap`, gain
`projects`, `requirements` and `releases` with step 2. And "What a work item carries" gains, with step 1, "what it waits on, a
teammate's label among it". Nothing the page argues changes: any member's machine can write anything on the team's board.

## The twenty situations, and where each is answered

| Situations | By |
| --- | --- |
| 1, 12: given up but reads as finished; a release that slips | `state`, `Stands`, `carries`, an item that leaves its release |
| 2, 5, 6, 10: what the product does; what lasts; work that serves nothing; a bug a year on | requirements apart from work; `serves` none; `breaks` |
| 3, 4, 11: a demand that changes; built and taken out; half a requirement | `--demand`; `confirmed`; `in part` |
| 8, 16, 20: waits on another product; on a person; a leader with five minutes | `waits_on`; the project's page |
| 9: an agent with no checkout | `work-item show` |
| 13: two lines of releases | `line`, several `releases` |
| 14, 15: what changed, and why | `project show --since`; step 3 |
| 17: a team that wants none of it | no project, no requirement, no trace: tested by comparing outputs |
| 18, 19: a document brought in; two people at one text | `import`, labels kept; `over` |
| 7, and 9 in part: accepted as they are | a work item for two products is in none; a text that names a replaced ADR does not learn of it |

## Where I departed, and what was ruled

The advisor read the plan on 2026-12-24 and ruled 1 to 3 and 6 as they stand here; 5 it takes to the owner. Whether our hidden
list Hibernating goes is asked of him with the pass.

1. **A wait on something dropped asks a person** and does not end by itself, against the letter of 609.
2. **A roadmap item put off takes its open work items with it by reading.** The other way is to put off each by hand.
3. **`close` with no word is refused.** Every script and habit that closes today breaks once, on purpose. Putting off is a
   verb of its own, `later`: the advisor's change.
4. **"An answer to a decision asks who is next"** is in 609's text and comes with step 3, because a decision has no form
   before it.
5. **The sentences for `docs/security.md`**: the owner's.
6. **The app's part of step 1** goes to the lane of 597, and the server is not released before it has landed.

## Where the work stands

- 2026-12-24: the plan is written. `qa-brigade-fix-rjae` ran its twenty and asked for five changes to step 1 and four to step
  2; all nine are in it, and QA held step 1 against a copy of the board again: it stands. The build parked that morning (a
  PRD as a level above the roadmap) is not used: with directories of their own no third kind of item is needed.
- 2026-12-24: step 1 (609) is built in Go, in Rust and in the skills, ADR 0068. What a member is waited for has 120 characters
  and not 200, because twelve waits of 200 do not fit beside a full description in one change. The pass, run on a copy of our
  board through the built commands, gives the counts above. Open: the pass over our own
  board, on the owner's word and after every member has updated. Next: 579.
- 2026-12-24: 609's half in the commands, the skills and the server is on `master` (43d7ab4c). QA counted the pass its own way and got
  the same table; it found two faults in what the commands print, mended after it. It read step 2 again and turned down
  parts 3 and 4 as they were written: what a release carries when that is said afterwards, work that is done twice, and two ways a
  doubt went away with nobody's answer. All are written in above. Parts 1 and 2 can begin.
- 2026-12-24: the app's part of step 1 is built, by the lane of 597: closing asks how it ended, what is put off has a view of its own,
  counts are words, and what waits on a person is on their Home. The app sends no `close` and no `reopen` any more and reads no
  `closed`, so the server can drop the three.
- 2026-12-25: step 3 (610) is built in Go, in Rust, in the watcher and in the skill `decision`, ADR 0071. **How the hand-over is
  made**: on the machine, by the watcher, since the server takes no message that a session sends itself; in a session that holds its
  messages it is one line and no frame. The app shows a decision in words among the comments; a control for one is its lane's.
  Open: whether 580's rulings are rewritten in the form on our own board, at the owner's word.
