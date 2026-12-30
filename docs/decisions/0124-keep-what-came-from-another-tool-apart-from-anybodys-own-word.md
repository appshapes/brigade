# 0124. Keep what came from another tool apart from anybody's own word

- **Status:** Accepted
- **Date:** 2026-12-29
- **Supersedes:** none

## Context

A team's Trello board is to stand on its Brigade Board and stay in step (roadmap item 754). The board had no place for that:
a work item could not say which card it is, every comment was the word of a person or of nobody known, no text could be
changed or deleted once written, and everybody on the board was let in, had a session, or was gone.

What is on the board is read by sessions that have tools. A comment at Trello is written by somebody who may be no teammate,
and the name on it is what Trello says. The owner accepted such text on the board within a bound (decision `754 aff6b8bd`):
it is marked, and the skills call it an outsider's. Plugins and servers of several releases read one board, so an older one
has to go on reading it.

## Decision

- **A work item says where it comes from** in a member of its own, `elsewhere`: the tool, the card, its link, its board and
  list there, who else is on it, how many files and comments stayed there, and what the card says beside its description
  (a whole title that is too long for ours, ticks, a date). The last one written counts, as a whole. That text is never part of
  the description, so rewriting the description neither loses nor changes it. No command and no page here writes any of it.
- **A change that was made in another tool says so** in `theirs`: the tool, its writer's id there and, for a comment, the
  comment's id there. Such a change counts for less than one of a person here, never for more. It has no person as its
  writer, whoever it says it is by; it answers no question, makes no decision and no mark, is for nobody and
  changes nothing that a work item waits on. The name of its writer ends in ", on Trello" in the text itself, so that an older plugin
  shows it too, and a reader puts that ending there where a file has none.
- **A comment that was changed or deleted there** is a second change with the same tool and id on the same work item. The
  comment then shows the new text with the day of the change, or that it was deleted, and never the old text beside it. The
  file of the first change stays.
- **A person can be known and not here yet** (`not_here`), with an id from the server like everybody else's and with what they
  are in the other tool. They can be assigned work, and a comment can be for them. No question can be asked of them and
  nothing can wait on them: the app does not offer them there and says why, and the commands refuse it (`not_here_yet`).
  They have no label, so nobody who joins under their name becomes them. The owner invites them or says who of the team
  they are. That is another state than being gone (work item 728), and neither is read as the other.
- **A name proves nothing of who wrote it**, after the two were matched too. What Kim wrote at Trello reads "Kim on Trello".

## Alternatives considered

- **Write the card's comments as the matched person's own.** Lost: a program could then answer a question or end a wait in
  somebody's name, on the word of another tool.
- **Put the ticks, the date and the link into the description.** Lost: whoever rewrites the description would take them away,
  and each change at Trello would stand against each change here as two texts of one description.
- **Give the board due dates and checklists of its own.** Lost: the owner wants no due dates (decision `754 7359c0d2`), and a
  checklist here would be one more thing to keep in step.
- **Take everybody who cannot read the board for gone.** Lost: then somebody from Trello could not be given work either, and
  a card's own assignee would be lost on the way in.
- **Remove a deleted comment's file.** Lost: a change is never taken away from a board, and a machine that was off would
  bring it back.

## Evidence

- The rules are written twice, in `internal/harness/workitem/elsewhere.go` and `server/crates/brigade-board/src/elsewhere.rs`,
  and held together by four boards in `internal/harness/workitem/testdata/boards` and by 15,000 random ones on 2026-12-29.
- None of the older answers of the 186 boards that were there changed.
- `TestWorkFromAnotherToolReachesBothMachines` puts such a work item through a server to a second machine. On 2026-12-29 it was also run with
  this plugin on server 0.74.0, where it holds, and with plugin 0.74.0 on this server: what that one shows is under Consequences.
- `server/app/test/elsewhere.test.ts` goes through the pages in Chromium, Firefox and WebKit.

## Consequences

- The board can hold what the sync brings before the sync is there. Until then nothing writes any of this, and no page
  shows it.
- The next tool (Jira) needs no new shape: a tool is a word in the same members.
- A member's machine can forge such a change, as it can forge any other. What it gains is less than with a plain change, but
  for one thing: it can change the shown text of a comment that came from the other tool. `docs/security.md`, section 19, says so.
- A plugin from before this reads such a board and loses nothing of it. It shows a comment that was changed there twice, one that
  was deleted there still with its text, and neither the link, the ticks nor the date; and it lets somebody wait on a person who is not here yet.
- A comment that was deleted there still counts in the number on a card.

## References

Work items 754 and 757; `.context/plans/trello-sync.md`, sections 2.2 to 2.5; the decisions `754 aff6b8bd` and
`754 7359c0d2`; ADR 0055; ADR 0059; [Security, section 19](../security.md#19-the-board-and-its-work-items).
