# Write down what was decided

A decision on the Brigade Board has the question as it was put, what became of each option and why, the answer in the words it was
given in, and whose word it is. It stands among the comments of a work item, a roadmap item, a requirement or a project, and is cited
by that place and its version, the eight characters that every listing prints: `41 d2ea9549`, `Lantern R17 d2ea9549`.

Ask your session in words: "why does the app's code come from the server?", "write down that we go with one program, and that a
second server was turned down". The skill `decision` does the rest; the commands below are what it runs. A team whose board opens in
a browser answers questions and writes decisions down [there too](board-in-a-browser.md#what-you-can-do-there), each as one's own word.

**Writing one down decides nothing.** The board prints whose word it says it is and which session wrote it, and vouches for neither.

## Write down one that was made

```bash
brigade decision record 41 --given-by dana@example.com <<'EOF'
question: Where does the app's code come from?
chosen: Files inside the server | nothing else has to run beside it
turned down: A server for the app's pages | a second thing to keep running
answer: Keep it to one program.
link: docs/decisions/0063-the-boards-app.md
next: sam@example.com | puts the build into the release
EOF
```

```
written down on 41 as d2ea9549, decided by dana@example.com, written by session payments-api of alice@example.com
    question: Where does the app's code come from?
    chosen: Files inside the server
      why: nothing else has to run beside it
    turned down: A server for the app's pages
      why: a second thing to keep running
    answer: Keep it to one program.
    link: docs/decisions/0063-the-boards-app.md
    next: sam@example.com for: puts the build into the release
41 waits on sam@example.com for: puts the build into the release
```

The place is a work item's number, a project's name (`Lantern`), or a project's name and a requirement's label (`Lantern R17`). Each
line of the text begins with its word:

| Word | What it says |
| --- | --- |
| `question` | what was to be decided. It is needed |
| `chosen`, `turned down` | an option and what became of it; after ` \| `, why. Several of each are possible |
| `option`, `recommended` | an option of which nobody said what became, and one that was recommended |
| `answer` | the answer in words. It, or a `chosen`, is needed |
| `link` | an address or a path in a repository where more is written |
| `next` | what the work waits on now: a work item's number, a member and after ` \| ` what for, or `nothing` |

A text goes on over the lines after it, until one begins with one of the words. A ` | ` that belongs to the text is written ` \| `,
and a line of the text that begins with one of the words has a `\` before it. Anything else is refused with the line. A question and an
answer have 4,096 characters at most, and there are at most eight options, of 1,024 characters each, and eight links.

- **Whose word it is has to be said**: `--given-by <member>`, where `me` is your session's own user, or `--by-this-session` for what
  the session decided by itself, which then reads that no person said it.
- `--given <day>` says when it was decided, when that was not today. It then reads "decided by dana@example.com on 2026-12-20" wherever it
  is listed, beside the day it was written.
- **What is waited on next** is part of the decision. The work item waits on it from then on, beside what it waited on already, until
  somebody says anew what it waits on (`brigade work-item waits`). Without a `next` line the command ends by asking for it. On a
  requirement or a project it is kept, and nothing waits by it.

## Read them

```bash
brigade decision list 41                         # on one work item, a project (Lantern) or a requirement (Lantern R17)
brigade decision list --open                     # the questions that wait for an answer
brigade decision list --since 2026-12-01 --by dana@example.com
brigade decision show 41 d2ea9549
```

```
decisions on 41, the latest first:
  41 315d6b90  2026-12-25  open, asked of dana@example.com: Which colour?
  41 d2ea9549  2026-12-24  Files inside the server [decided by dana@example.com, written by session payments-api of alice@example.com] to: Where does the app's code come from?
```

`brigade work-item show`, `brigade requirement show` and `brigade project show` print them whole among the comments, and
`brigade project show <project> --since <day>` lists those of the time.

## Say what follows from one

`requirement mark`, `requirement edit --demand`, `project edit`, `work-item close` and `work-item later` take
`--decided '<place> <version>'`. The page and the history then say by which decision that was, and whose word it was.

An edit with `--demand` names the decision that you give it, or none. Every other edit of a requirement, with `--wording` or with neither
word, keeps the decision that was named.

## Questions that wait for an answer

`brigade decision --to <label> --card <number>` asks a person, as [Record notes and ask for decisions](notes-and-decisions.md#decisions)
says, and writes the question on that work item too. **It is then on the machine of every teammate**, where without `--card` it goes to
the one person alone. The work item waits on them until it is answered. Somebody can ask in the board's app too
([What you can do there](board-in-a-browser.md#what-you-can-do-there)): it is the same question on the board, and nobody is sent a message.

```bash
brigade decision answer 41 315d6b90 --given-by dana@example.com <<'EOF'     # the lines above, without the question
chosen: Red
next: nothing
EOF
brigade decision withdraw 41 315d6b90 <<'EOF'                               # it need not be answered any more
The page is gone.
EOF
```

- **A question that was put to a person takes that person's word.** `--by-this-session` does not answer it (`asked_of_a_person`).
- **The answer reaches the session that asked**, as a team message, which approves nothing by itself. When the person who was asked
  wrote it, signed in to the board's app or through a session of theirs, the ask is closed by it. Anybody else's answer is
  news: the ask stays open, and the session asks.
- **The ask follows the board after that too.** When the answer that closed it is taken back, or somebody else's takes its place, the
  session is told and the ask is open again. A new answer of the person's own is the ask's outcome from then on.
- **An ask is closed with whose word its outcome is**: `brigade decision --close <id> --given-by <label>`.
  `--default-taken` says that nobody answered and the default was taken, and `--not-needed` that it is needed no longer. Neither
  is written down as an answer. When the board has the person's answer already, the ask is closed with that one. An answer there that is
  somebody else's word is refused (`answered_by_another`), and so are two that differ (`answered_apart`): the message says how the
  person's own takes their place.
- **Two answers given apart** that choose the same read as one. When they differ, both are shown, and the person who was asked says
  which it is, with `answer … --over <versions>`.
- A question on work that ended or was put off waits on nobody. `close` and `later` name each one they leave open.

## Change one

- **A change of mind is a new decision** that names the old one: `record … --replaces '41 d2ea9549'`. Both stay, and the old one says
  by which it was replaced.
- **Two changes of mind that did not know of each other** each say "decided apart from" the other when they differ, and neither holds
  until a new decision names both (`--replaces` twice). It waits on nobody, because nobody was asked.
- **One that was written down in error** is taken back: `brigade decision take-back 41 d2ea9549`. What it had settled or replaced is
  as it was before, and a question it answered is open again.

Any member's machine can write one in anybody's name: [Security, section 19](../../security.md#19-the-board-and-its-work-items).
