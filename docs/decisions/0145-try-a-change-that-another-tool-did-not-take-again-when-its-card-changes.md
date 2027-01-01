# 0145. Try a change that another tool did not take again when its card changes

- **Status:** Accepted
- **Date:** 2027-01-01
- **Supersedes:** none

## Context

A change made here can be refused by the other tool: the card is locked, a right is missing, or, at Jira, a step or a field is wanted first. The server remembers what was refused and leaves it alone, so that it does not ask each minute in vain. Until now it tried again when something else of the work item was to go there, with the hourly reading of the whole board, and after a start.
Whoever mends the card at the tool sees nothing happen for up to an hour.

## Decision

- **A change that was not taken is tried again as soon as somebody else changed the card there**, with the look that finds it: within a minute, or at once where the tool calls.
- **What Brigade itself does to the card starts no try**: its comments, its files, and what of the same change was taken. By the time that the tool gives the card after that, a later change is told from it.
- **The other three moments stay:** something else is to go there, the hour's reading, a start.
- **Files are left out.** One that was refused waits a day, as before.
- **It holds for every tool and behind no switch.**

## Alternatives considered

- **Leave it at the hour.** Lost: whoever mends something looks whether it helped.
- **Try only when what stood in the way is gone.** Lost: a tool does not say what that is. Trello answers with one word for all of it.
- **Drop the hour, now that a change is seen.** Lost: some things are mended with no change of the card, such as a role on the board or, at Jira, a sub-task that is finished.

## Evidence

2027-01-01, against a stand-in that refuses a move and takes the rest, at Trello and at a made-up second tool: our own comment and our own file on the card started no try, somebody else's change started one, and once the card was mended the move went with the next look.

At Jira a refused try changes nothing, not the issue's time either: 14 tries at 10 issues, 2026-12-31 (`.context/plans/jira-sync.md`, section 7). So no try starts the next one.

## Consequences

- On a card that somebody works on all day while something of ours is refused there, each look that finds it changed sends one request more, and reads the card before and after it.
- Where the card took a part of a change, somebody else's change in the moment between our request and the reading after it counts as ours. The hour's reading has it. Where the card took nothing, the time from before our request holds, and nothing is missed.
- Two teams that follow one board through the same account see each other's writes as somebody else's, which costs one try more each time.

## References

- Work item 831; `.context/plans/jira-sync.md`, section 10.2.
- ADRs 0127 and 0138; [Let changes go to Trello](../team-admin/configure/features-in-trial.md#let-changes-go-to-trello).
