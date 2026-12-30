# 0123. Show another tool's board by the code that would write it

- **Status:** Accepted
- **Date:** 2026-12-29
- **Supersedes:** none

## Context

A team that works on Trello is to be able to have its boards on the Brigade Board (roadmap item 754). Before anything is written, whoever brings a board sees what it would become: the lists, who is who, and what stays
behind. A preview that is made by other code than the one that writes says something else sooner or later. Jira is to be a second tool.

## Decision

- **One crate, `brigade-connect`, decides what becomes what, and does no I/O.** It reads no clock and draws nothing at random, so the same input gives the same bytes. The server hands it what the tool answered, the team's board and what a person chose.
- **What is shown is the board that it makes.** `Arrival` makes the change files that would be written, with the board's own writer, and the app draws the board they add up to, by the parts that draw the team's board. There is no second description of a result.
- **Trello's shapes are in one module.** It gives boards, lists, people, cards and comments with nothing of Trello's in them. Jira is a module beside it.
- **Everything that does not come, or not whole, is named** with its card and the reason. A passage that looks like a password or a key is taken out of a text before it is a work item's, and is itself never shown or logged. The app says what was found, and never that there is nothing else.
- **Bounds:** 24 lists and 10,000 cards for all boards together, 500 people, the newest 1,000 comments of a card, 300 ticks. What is over one is named.
- **A look holds nobody up.** The team's board is copied, and the look is made beside it.
- **Until the server connects to Trello, the look is of a made-up board**, in trial (ADR 0120), and offered only on a server whose configuration names a directory with one.

## Alternatives considered

- **A preview of counts and names, from what the tool answers.** Lost: it cannot show what a board of ours looks like, and is a second set of the same rules.
- **Making it in the browser.** Lost: the rules of what is left out of a text would have to be there a second time, and a browser would be sent the text that is not to come.
- **Making it while the team's board is held**, as other questions are answered. Lost: a teammate who asked for the board during a look at 10,000 cards waited 268 ms.
- **Fewer cards than 10,000.** Not needed, by the measures below.

## Evidence

2026-12-29, on a developer's machine, in Chromium; Firefox, WebKit and the development server were not measured. With 10,000 open work items of 20,000, on the stand-in server, the app's board opens in 138 ms (134 with 5,000), shows an own change after 19 ms (14)
and scrolls at 17 ms a frame in both. A look on the server's release build is drawn 0.1 s after the press with 1,000 cards and 0.4 s with 10,000, of which the server takes 0.3 s; 650 KB are sent. During such a look a teammate's request for the board takes 1 ms.

## Consequences

- A change of what the board takes changes the look with no work of its own.
- A look makes a whole board each time a list or a person is chosen anew.
- The words for each reason are in the app, and a new reason needs them there; a type and a test hold that.
- The configuration's made-up board goes with the step that connects to Trello.

## References

- Work items 754 and 758; `.context/plans/trello-sync.md`, sections 2.1, 4.2 and 4.3.
- ADRs 0055, 0066 and 0120.
- `server/crates/brigade-connect`, `Folds::look` in `server/crates/brigade-server/src/app/board.rs`, `server/app/src/page/look.tsx`.
