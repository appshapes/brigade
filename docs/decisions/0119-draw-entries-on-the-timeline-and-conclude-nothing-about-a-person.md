# 0119. Draw entries on the timeline, and conclude nothing about a person

- **Status:** Accepted
- **Date:** 2026-12-29
- **Supersedes:** none

## Context

Somebody who uses Brigade drew a page of his own: the sessions of a day as rows along its hours, with a bar from each one's first entry to its last. Brigade's owner wants the idea in the
board's app (work item 752), in trial (ADR 0118).

The board knows when something was written, by whom and in which session. It does not know when somebody worked. On our own board 12 of 172 members' sessions had three days or more without an entry between two,
and one name is used by several members' sessions. A bar over such a time says that there was work where nothing says so. A row for each person puts their hours in one line, before colleagues
who may not know that it is looked at.

## Decision

- **A row of a day is a work item**, the one that was written on last first. A mark is an entry: a comment or a change. Several that would stand on each other are one mark with their
  number. Who wrote an entry, and in which session, is said of the mark that somebody points at.
- **One work item from its beginning** has a row for each member under each name of a session, so that it is seen how the work was handed on. Its entries stand in their order and not to scale.
- **There is no line between two entries, no sum for a person, and no way to choose one person**, on the page and in its address. Under the date it says: "No point means only that none was written there."
- **It shows only what every member can read on the board.** Entries on projects, requirements and releases are not drawn.
- The day is the reader's own, by the clock of their browser. The browser says when it begins and ends, and the server answers the entries between the two: at most 26 hours and the last 2,000 entries.
- The same entries are there as a list, for whoever does not see the drawing or would rather read.

## Alternatives considered

- **A row for each session**, as on the page that the idea came from. Lost: it shows who wrote at two in the morning and who did not, and the work is what is asked about.
- **A bar from the first entry to the last.** Lost: it says something that the board does not know.
- **Work as sessions tell it on the roster.** Lost: the server keeps only what a session says now, and lets go of that after seven days, as `docs/security.md` says. A day that is past would need a record of it.
- **The app draws from the histories it has.** Lost: it has a history only of the work items that somebody opened. All of them are 4.7 MB on our board, and a day is 10 KB.
- **Whole days of UTC from the server.** Lost: a reader's day is two of those, and each would have entries that are not shown.

## Evidence

2026-12-29, on a copy of our own board with 514 work items and 4,820 entries: the fullest day has 605 entries on work items. The server collects and writes them in 0.16 ms, on a developer's machine, 98 KB that are
about 10 KB compressed. A work item has 8 entries at the median and 53 at most.

## Consequences

- Somebody who wants to can still work out a person's hours, mark by mark, as they can on the board. The page does not do it for them.
- A number hides whether it stands for comments or changes. Pointing at it says so.
- On a phone a mark stands for two or three hours, and the list says more. One work item has no drawing there.
- A page that is open on a day reads that day again whenever a work item changes.
- Whether it stays is decided when the trial ends, and this ADR with it.

## References

- Work item 752, with the owner's decision and the designer's drawing.
- ADR 0118.
- `server/app/src/core/timeline.ts`, `server/app/src/page/timeline.tsx`, `written_rows` in `server/crates/brigade-board/src/view.rs`.
