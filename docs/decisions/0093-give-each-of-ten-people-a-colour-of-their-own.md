# 0093. Give each of ten people a colour of their own, in the order in which they came to the board

- **Status:** Accepted
- **Date:** 2026-12-28
- **Supersedes:** 0091 in part: its sentence that the colour of a face comes from the person's id

## Context

A face on the board is two letters on a colour. Since ADR 0091 the colour is a hue out of 360 that the person's id picks, so it stays when the name changes. Ids are
random, so in a small team two people can have hues that no eye tells apart: a look at the signed-in app on 2026-12-28 found it. The teams the app is for are mostly
smaller than ten.

## Decision

- **There are ten colours, 36 degrees apart**, `oklch(0.5 0.1 h)` with h = 15 + 36 × place, the same in light and dark.
- **People take them in the order in which they came to the board**: by the time of the first change in each person's directory, and by the id where two have the same
  moment. Each has the colour their id picks. Where somebody before them has it, they have the next one three places on that the fewest have.
- So up to ten people have a colour each, up to twenty share one with one other at most, a new name changes nothing, and **somebody who joins changes nobody else's colour**.
- What is no person of the board, such as a label that is no one person's or the mark of a team, has one of the ten by its text, and it can be the same as a person's.
- The server sends with each person when they came (`came`), and the app picks the colour.

## Alternatives considered

- **The same rule in the order of the ids.** Lost: somebody who joins stands anywhere in that order, and moves the colours of those after them.
- **Keep the colour of a person who turned out to be another.** Lost: it would use up the ten sooner, for somebody nobody sees any more.
- **Write each person's colour on the board.** Lost: it is one more thing for two offline writers to take twice, for what every reader works out alike.
- **More than ten colours.** Lost: the nearer two hues are, the less they say, and the letters are there as well.

## Evidence

- The contrast of white letters on the ten is 5.6 to 6.3 to 1, computed by the design lane on 2026-12-28 and not measured in a browser.
- The design lane ran the rule on 20,000 made-up teams that grew to 25 people, 500,000 joins: no join changed a colour, no two of the first ten shared one, and up to twenty
  people nobody shared one with more than one other. `server/app/test/faces.test.ts` holds the same on 300 teams, and `naming.test.ts` holds it on the page in three browsers.

## Consequences

- Every face can change its colour once with the release that carries this.
- **One thing still changes a colour:** the owner says that two people are one. The colour of the one who is gone is free, and somebody who came later and had moved out of
  its way goes back to their own. In the design lane's run that was so in about 42 of 100 cases where any one of seven people went. The usual case, somebody who has just
  signed in and is joined to who they were, is the last in the order and changes nobody.
- The first change of a person has to stay on the board. Nothing takes one away today, and a team that moves to another server brings them along.
- Nothing may be decided by a colour: from the eleventh person on two people have the same.

## References

- Work item 703; ADR 0091 (work item 674).
- `server/app/src/core/faces.ts`, `server/crates/brigade-board/src/people.rs`.
