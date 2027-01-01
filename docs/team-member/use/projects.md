# Say what a product is to do, and which of it holds

A **project** on the [Brigade Board](work-items.md) is one product, with a page that the whole team reads: an opening text,
what is out of scope, and its **requirements**, each one thing that the product must do. Work says which requirements it is for,
people say which of them hold, and a **release** says which finished work came out in it.

A board needs no project. A team that has none is asked nothing, and its work items stay as they are.

Your session does it when you ask in words: "what does Lantern still have to do", "R2 holds now", "Lantern 1.4 is out". On
Claude Code `/brigade:project` is the short form; the other harnesses name it their own way
([the skills, by harness](../../agent/in-a-team/README.md)). A session makes or changes a page, and says that a requirement
holds, only at your word.

## Make a project

```bash
brigade project add Lantern
brigade project edit Lantern <<'EOF'              # the opening text
Lantern keeps a team's notes, on every machine and without a server.
EOF
brigade project scope Lantern <<'EOF'             # what is out of scope
Sending mail.
EOF
brigade requirement add Lantern --heading 'Notes' <<'EOF'
A note is on every machine within a minute

Also when one of them was off meanwhile.
EOF
```

- **A requirement's first line is the demand**: one sentence that somebody can check. The text under it is optional.
- **Its label is given once.** The board gives `R1`, `R2` and so on; `--label AUTH-3` gives another. A label is never given to a
  second requirement of the project, so `Lantern R1` can be cited in a commit or a document.
- `brigade requirement place Lantern R3 after R1` moves one on the page; `--heading` puts it under a heading.
- A project's name is what the team cites, and no two projects can have the same one.

### Bring in a document

`brigade project import <project>` reads a Markdown document on stdin. Run it with `--dry-run` first, which prints what it would
make and writes nothing:

```
$ brigade project import Lantern --dry-run < PRD.md
would import into "Lantern": 1 requirement; nothing was written
  Notes
    R4  A note has a colour (with 13 characters of text)
  the opening text of the project stays as it is; the document has another
  the text of what is out of scope of the project stays as it is; the document has another
```

- **Each heading with no heading under it is a requirement**, with the text below it. One that begins with a label (`R17`, or
  `AUTH-3:`) keeps that. A heading with others under it is their heading on the page, and its own text goes to the opening text.
- The text before the first heading is the opening text. A heading "Out of scope" or "Non-goals" is what is out of scope.
- Everything is checked before anything is written, and what is refused names the document's line.
- The same document again adds only what is missing. It changes nothing that is there.

## Read a page

`brigade project` lists the projects. `brigade project show <project>` prints one:

```
requirements (brigade requirement show Lantern <label> prints everything that was said of one):

  Notes
  R1  A note is on every machine within a minute
      nobody has said whether it holds
      served by 1 (now) Notes everywhere
  R2  A note can be found by a word in it
      nobody has said whether it holds
      served by 2 (next) Search

  Members
  R3  Only members read a note
      holds (said 2026-09-02 12:00 UTC by alice@example.com (session payments-api))
      in doubt since 2026-09-02 12:00 UTC, after:
        3 "Shared folders" was put off, 2026-09-02 12:00 UTC by alice@example.com (session payments-api)
      served by 3 (put off) Shared folders

roadmap (brigade roadmap --project Lantern shows the work too):
  now: 1. 1 "Notes everywhere": 1 done, 1 on the lists
  next: 2. 2 "Search": 0 done, 1 on the lists
  later: 3. 3 "Shared folders": 0 done, 1 later, 0 on the lists
```

`--since <day>` prints what changed from that day on in place of the page, the latest first: what somebody said of a
requirement, also that it is still so, new demands and whose place each takes, another opening text or another text of what is out of
scope, releases that came out, work that slipped out of one, work that breaks a requirement, what put a requirement in doubt that nobody
has answered yet, and roadmap items that ended or were put off. After the rest of its day stands the work that was finished, put off or
dropped, one line for each roadmap item: `2026-12-24 by dana@example.com: 2 work items under 3 "Shared folders" are done: 41, 38`. With `--json` each
is in `finished`, with whoever finished it. A line that follows from a [decision](decisions.md) names it, with who
decided it.
`brigade requirement show <project> <label>` prints one requirement with everything that was said of it.

## Say what work is for

```bash
brigade work-item project 41 Lantern              # 41 is work on Lantern; none takes it out
brigade work-item serves 41 Lantern R1 R2         # 41 is for these requirements
brigade work-item breaks 44 Lantern R3            # 44 is a fault: R3 is in doubt while it is open
brigade roadmap add --serves 'Lantern R2' <<'EOF' # a roadmap item for a requirement
Search
EOF
```

`--not` after `serves` and `breaks` takes a link away. A work item that is in no project is in that of the first requirement
it serves. A work item under a roadmap item belongs to the roadmap item's project and is for what that serves, so most work
items need neither. `brigade work-item show <number>` then prints what the work has to satisfy: the roadmap item's text, each
requirement with what is true of it, and what is out of scope.

## Say what holds

| Command | What it says |
| --- | --- |
| `brigade requirement mark Lantern R1 holds` | the product does this |
| `brigade requirement mark Lantern R1 in-part` | it does some of it; on stdin a line `does: …` and a line `does not: …` |
| `brigade requirement mark Lantern R1 does-not-hold` | it does not, or no longer |
| `brigade requirement mark Lantern R1 dropped` | it is not going to: nobody wants this any more |
| `brigade requirement mark Lantern R1 still-so` | nothing changed: what was said last is still so. It writes that down and checks nothing |

- **A person says it.** Finished work never marks a requirement by itself. One that nobody marked reads
  `nobody has said whether it holds`.
- `--since` says from when: a release (`--since 1.4`), a day (`--since 2026-12-01`), or `before` it was kept here. Without it,
  from now.
- **All that was said stays**, with who said it. A mark that was wrong is taken back by the right one with
  `--correct <version>`, the eight characters that `requirement show` prints beside it.
- **An answer given in error is taken back** when there is no right one to put in its place, as
  [below](#take-an-answer-back) says.

### When a requirement is in doubt

What somebody said of a requirement stands until somebody says something else. When something behind it changes, the page says
`in doubt since …, after …`, and so does the command that changed it:

```
$ brigade work-item later 3
put off: 3 "Shared folders"
in doubt: Lantern R3 "Only members read a note", of which somebody said that it holds: 3 "Shared folders" was put off
  ask your user, or whoever knows, whether it is still so. What they say is written down, and nothing is checked, by brigade requirement mark Lantern R3 still-so | holds | in-part | does-not-hold | dropped
```

A requirement comes in doubt when its demand is edited, when work that serves it ends, is put off, is opened again or leaves its
release, when a release comes out with work for it, when a work item breaks it, and when work that was counted is no longer
linked to it. Your session brings you the question. `still-so` or a new mark answers it, and an answer that nothing changed is kept
too, and shown with who said it last.

An answer settles what its writer had seen. When something happened that had not reached their machine yet, or somebody else
answered at the same time, the question is there until somebody answers who has all of it.

When work for a requirement is done and nobody has ever said whether it holds, the command asks that:
`to say: does Lantern R1 "…" hold?`.

### Take an answer back

```
$ brigade requirement mark Lantern R3 --take-back 5c1f09ab
taken back: that Lantern R3 is still so, said 2026-12-25 09:14 UTC by alice@example.com; it counts for nothing, and stays in the history
in doubt: Lantern R3 "Only members read a note", of which somebody said that it holds: 3 "Shared folders" was put off
  ask your user, or whoever knows, …
what stands now: Lantern R3 holds, as said 2026-12-20 16:02 UTC by sam@example.com
```

It works for a mark, a confirmation and a `still-so`, whoever gave it. The answer counts for nothing from then on, as if nobody had
given it, and what it had settled is asked again. `requirement show` goes on showing it, as taken back. The version is what `mark`,
`release confirm` and `requirement show` print.

- A `still-so` that was said over a mark goes with the mark, and the command names each one and who said it.
- When the mark had corrected another, the other counts again.
- It is for the one answer that was given in error. Those before it stay as they were, and count again.
- Somebody who said `still-so` later, before the taking back had reached their machine, has settled what they were asked and no more.
- Taking back cannot be taken back: say again whether it holds.

### Change what is asked

`brigade requirement edit <project> <label>` changes the demand and its text. Of one that holds, wholly or in part, it wants to
know which it is:

- `--wording`: other words for the same thing. The mark stands, and nothing is in doubt.
- `--demand`: something else is asked now. That makes a new requirement with a label of its own, which replaces the old one once
  somebody says that it holds. Until then the page shows both.

Two people who change one text at once lose neither, as with
[a work item's](work-items.md#when-two-people-change-one-text-at-once).

## Keep its releases

```bash
brigade release add Lantern 1.4                   # one to come
brigade work-item release 12 Lantern 1.4          # roadmap item 12 is to go out in it, and the work under it
brigade work-item release 41 Lantern 1.5          # but 41, which is under it, goes out in the next one
brigade requirement mark Lantern R1 holds --since 1.4   # said ahead: R1 will hold with it
brigade release publish Lantern 1.4 --notes-file notes.md   # it is out, and these are its notes
brigade release confirm Lantern 1.4 R1            # and R1 does hold; --all when all that was said ahead is so
```

**The board releases nothing.** `publish` writes down that a release came out, once it did.

- **The work under a roadmap item goes out in the roadmap item's release**, also what is put under it later. A work item that
  names a release of its own goes out in that one, and `brigade work-item release 41 Lantern 1.5 --not` lets it follow its roadmap item again.
  Work of another project is not in it, nor is work that was closed before the last release came out.
  `brigade release show` and the app show a release's work by the roadmap item it is under, and how much more is under each that is not in this release.
- **`publish` names the work that the release carries**: what is in the release and done. That work leaves the lists by
  itself, so nobody closes it. It is refused while work that names the release is not done, while a roadmap item in it has not ended, and while there is
  unfinished work under one that has. Close the roadmap item if it has ended, or say where all of it goes on: `--unfinished 1.5` moves it to
  the next one, `--unfinished none` takes it out. The finished work under a roadmap item goes out now either way, and the rest goes
  where the roadmap item goes. A roadmap item that names a later release as well goes on in that one, and nothing is asked.
- **What was said ahead counts once somebody confirms it.** `publish` lists it, for you or whoever
  knows to say of each whether it is so now. That the release is out, or its work done, does not show it, and a session never
  confirms by its own reading.
  What was said of a requirement that was dropped or replaced since is not listed, and only its label confirms it.
- **Its notes are what people read of it in the board's app**, in Markdown: who has to act, and what changed. The app
  joins lines that were broken at a width, as a changelog's are, so a section of one can be handed over as it is. `brigade release notes Lantern 1.4`
  takes them on stdin, before the release is out or after it, and replaces those that are there; `--none` removes them. `release show` prints
  them, and the version that `--over` takes. Somebody with no session reads them in the app, where a release is opened; nobody writes them there.
- A release that was out before you kept it here is added with its day: `release add Lantern 1.3 --published 2026-11-02`.
- `brigade release carried Lantern 1.4 41` says afterwards that it carried 41, and `--not` that it came out without it. A release that a Brigade
  from before this published together with a roadmap item says nothing of the work under it: that work reads `nobody has said` until somebody does.
- `--line server` puts a release on a line of its own, for a product that is released in parts. Two lines can have a release of
  one name; it is then named with its line: `'server 1.4'`. The work under a roadmap item that is in a release of each line goes out with the
  first of them that comes out, so give each work item the release of its own part there.
- `brigade work-item waits 50 --release 'Lantern 1.4'` has 50 wait until that is out.
- `brigade release drop` takes back one that is not going to be, and `--back` puts it back.

## Limits

- A board holds 200 projects, 5,000 requirements and 5,000 releases.
- A demand holds 200 characters and its text 16,384; an opening text and a release's notes 65,536, and what is out of scope 16,384.
- A work item serves at most 24 requirements, breaks at most 24, and names at most 8 releases.
- A teammate on a Brigade from before projects sees none of this, and sees finished work that a release carried still in its
  list.

## Refusals

| The refusal | What it means |
| --- | --- |
| `not_found`, `no_such_project`, `no_such_requirement`, `no_such_release` | nothing of the board goes by that name or label |
| `invalid_input`, `label_taken`, `name_taken` | a requirement of the project had that label once; a project, or a release of its line, has that name |
| `invalid_input`, `label_form`, `name_form`, `day_form` | a label, a name or a day is not written so; the message says how |
| `invalid_input`, `wording_or_demand` | an edit of a demand that holds needs `--wording` or `--demand` |
| `invalid_input`, `mark_form` | `in-part` says on stdin what it does and what it does not, and every other answer, `still-so` and `release confirm` too, takes no words |
| `not_found`, `no_such_mark` | `--correct` or `--take-back` names nothing that was said of this requirement |
| `invalid_input`, `mark_gone`, `mark_taken_back` | that answer counts for nothing already; or it is itself a taking back, and cannot be taken back |
| `invalid_input`, `since_ahead`, `day_ahead` | that day has not come |
| `invalid_input`, `which_release` | two lines have a release of that name: name it with its line |
| `conflict`, `unfinished` | work in the release is not done, or a roadmap item in it has not ended: `--unfinished` says where it goes |
| `invalid_input`, `not_done`, `not_out`, `not_on_the_lists` | a release carries work that is done, once it is out; and what was dropped or put off goes out in none |
| `invalid_input`, `too_many_links` | a work item has its 24 requirements or its 8 releases |
| `invalid_input`, `document` | nothing was imported; the message names each line and what is wrong with it |
| `conflict`, `text_changed` | somebody wrote another version since the one named was read: read it again |
