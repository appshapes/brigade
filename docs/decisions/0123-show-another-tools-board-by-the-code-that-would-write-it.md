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
- **Everything that does not come, or not whole, is named** with its card and the reason. A passage that looks like a password or a key is taken out of a text before it is a work item's, and is itself never shown or logged. Behind a word such as "password" and a sign, all that stands there goes, or what stands under it when nothing does, also when it may be none: one cut too many is mended on the other tool, and one too few is on every teammate's computer.
  A word such as "key" says many other things, so behind it only what looks like one goes. The app says that what looks like a password stays, how it is looked for, and that one it does not find comes with its text.
- **Bounds:** 24 lists and 10,000 cards for all boards together, 500 people, the newest 1,000 comments of a card, 300 ticks. What is over one is named.
- **A fault over a text stops at its card.** The text is a stranger's, written at another tool. When reading it goes wrong in a way nobody foresaw, that card comes with its number and its link alone, the look names it, and the others are drawn.
  A fault that is not of one card ends that look, and whoever asked is told. Every other fault still ends the server: nothing may be served from a memory that can be wrong. So the release build is no longer compiled to abort at a panic; the first thing the server does is to see to it that one aborts, except in `apart()`.
  The log says where such a fault was, and nothing of the text.
- **A look holds nobody up.** The team's board is copied, and the look is made beside it.
- **Until the server connects to Trello, the look is of a made-up board**, in trial (ADR 0120), and offered only on a server whose configuration names a directory with one.

## Alternatives considered

- **A preview of counts and names, from what the tool answers.** Lost: it cannot show what a board of ours looks like, and is a second set of the same rules.
- **Making it in the browser.** Lost: the rules of what is left out of a text would have to be there a second time, and a browser would be sent the text that is not to come.
- **Making it while the team's board is held**, as other questions are answered. Lost: a teammate who asked for the board during a look at 10,000 cards waited 268 ms.
- **Trusting the reader to have no fault.** Lost: a review found one text, two halves of a key's first line that share their dashes, that would have ended the server for every team. It is a test now, beside 60,000 random texts.
- **Reading each board in a process of its own.** Lost: a second program to start, watch and hand the texts to, for what one function does.
- **Fewer cards than 10,000.** Not needed, by the measures below.

## Evidence

2026-12-29, on a developer's machine, in Chromium; Firefox, WebKit and the development server were not measured. With 10,000 open work items of 20,000, on the stand-in server, the app's board opens in 138 ms (134 with 5,000), shows an own change after 19 ms (14)
and scrolls at 17 ms a frame in both. A look on the server's release build is drawn 0.1 s after the press with 1,000 cards and 0.4 s with 10,000, of which the server takes 0.3 s; 650 KB are sent. A release build with a fault put into it on purpose, on the same day: over one card, the card was named and the other 21 were drawn; over the whole look, the page said that something went wrong and the server went on; anywhere else, the server ended. During such a look a teammate's request for the board takes 1 ms.

## Consequences

- Whatever reads what another tool sent, now or later, does it in `apart()`, and changes nothing of the server's in there.
- A change of what the board takes changes the look with no work of its own.
- A look makes a whole board each time a list or a person is chosen anew.
- The words for each reason are in the app, and a new reason needs them there; a type and a test hold that.
- The configuration's made-up board goes with the step that connects to Trello.

## References

- Work items 754 and 758; `.context/plans/trello-sync.md`, sections 2.1, 4.2 and 4.3.
- ADRs 0055, 0066 and 0120.
- `server/crates/brigade-connect`, `Folds::look` in `server/crates/brigade-server/src/app/board.rs`, `server/app/src/page/look.tsx`.
