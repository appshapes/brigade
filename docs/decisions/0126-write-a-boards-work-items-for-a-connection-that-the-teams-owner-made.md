# 0126. Write a board's work items for a connection that the team's owner made

- **Status:** Accepted
- **Date:** 2026-12-30
- **Supersedes:** none

## Context

A team's owner sees their Trello board as it would stand here (ADR 0125), made by the code that would write it (ADR 0123). Now it has to come: up to 10,000 cards with their comments and people, which no browser holds open for. Until now
nobody but people wrote work items on a team's board: a member's machine pushes files, or the server writes one act of a person who is signed in (ADR 0066). The server wrote files of its own only for people, and the REST page says so in section 3d.
ADR 0056 says as its fourth decision that the server writes no change of its own from what a board seems to lack, because nobody can say that a board is whole.

## Decision

- **The server writes work items for a connection.** A connection is a team's tie to one workspace of another tool. The team's owner alone makes it, by bringing a board, and ends it, by letting go of the board. The engine keeps it with the team: which boards there are followed, who brought each and when, which list
  here each list there goes to, and whether the board is on its way, here, or being let go of. A change is taken for a connection only while it is there.
- **What was shown is what comes**, with what the owner chose for lists and people, as long as the server has that reading. A server that was started again in the middle reads the board anew and goes on with the lists that were chosen.
- **A board is said to be here only when all of it is.** One that the server cannot go on with stays on its way, with the reason in words, and is tried again after a minute and then less and less often, up to once an hour. It holds up no other team's board, and of one team's boards one arrives at a time. What is here of it stays.
- **Brigade taken off a board there and added again is a question for the owner.** It can have been added for another team, so nothing more is read for this one until its owner lets go of the board and brings it again. Before each reading the server asks whether it is on the board still and since when, because Trello shows a public board to anybody.
- **It comes in steps** of many changes each, judged on the board as it stands, and taken only when nobody wrote in between, as a person's act is. The id of a work item and the name of each change are made of the connection and of the card or comment there. So a step that was broken off is
  done again without a second copy, and a board that is let go of and brought again finds its cards.
- **What comes is old.** Each change says that it was made there (`theirs`, ADR 0124), and says too that it was there before the board came (`old`). So nobody's Home, "What changed" or digest tells it as news.
- **People who come with a board are people here who are not here yet** (ADR 0124). The owner says who of them is who.
- **A team follows boards of one workspace.** A board of another one is refused until those are let go of.
- **A board that a team follows is offered to no other team** without a list of theirs on it, also when Trello is off for the team that has it, and after a restart.
- **Letting go keeps every work item**, tells each that it is followed no more, and changes nothing at Trello.
- **ADR 0056's fourth decision stands.** The server writes what a connection says is there, and never a change because something seems to be missing here.

## Alternatives considered

- **Have the owner's browser write it, act by act.** Lost: thousands of acts, and a closed tab ends it in the middle.
- **Write as the owner.** Lost: the history would say that they wrote every comment, and a session would take a stranger's text for its own user's.
- **A plugin that writes it, as a member's machine pushes files.** Lost: some teammate's machine would have to run, and hold the key to every team's boards.
- **Take Trello's own list of what is new instead of `old`.** Lost: the whole board is new to us on the day it comes, and to nobody in the team.

## Evidence

2026-12-30, on a developer's machine and against a stand-in that answers as Trello was seen to. A board of 22 cards was brought by a server that was killed in the middle and started again: every card came once, and as the owner had been shown it.
A second press changed nothing. The released server 0.75.0 starts on what this one leaves, after a stop and after a kill, and loses the connection and what marks people as Trello's. Go and Rust read 1,500 random boards alike.

## Consequences

- A board can be written on with nobody signed in. What it is written from is a stranger's text, which `docs/security.md` says.
- The connection has to be kept by every later release. Going back to 0.75.0 loses it.
- What changes at Trello afterwards does not come yet: that is work item 760, on the same connection.
- We would look at it again if a tool pushed whole boards to us by itself.

## References

- Work items 754, 759 and 760; `.context/plans/trello-sync.md`, sections 2 to 4.
- ADRs 0056, 0066, 0123, 0124 and 0125.
- `server/crates/brigade-core/src/connections.rs`, `server/crates/brigade-connect/src/arrive.rs`, `server/crates/brigade-server/src/app/arrivals.rs`; [Security, section 23](../security.md#23-the-board-in-a-browser); [The REST backend, section 3d](../backend-rest-v1.md#3d-a-teams-board).
