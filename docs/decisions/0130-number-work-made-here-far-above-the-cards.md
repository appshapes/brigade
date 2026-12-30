# 0130. Number work made here far above the cards of a Trello board

- **Status:** Accepted
- **Date:** 2026-12-30
- **Supersedes:** none

## Context

A team's Trello board can be here and stay in step (ADRs 0126 and 0127). Trello gives each card the next number of its board, and nobody can set that number. Brigade gives each new work item one more than the highest number on the team's board. With both at it, a card made on Trello tomorrow has a number that work here was given today.

For some teams the card's number is the name of the work: it stands in commit subjects, in plans and in the names of sessions. There a card has to have one number in both places. A number that was given twice cannot be mended afterwards, because commits already have it. So this is settled before the first real team brings its board.

Many programs give out numbers here: the server for the app, and the plugin on every member's machine, offline as well, in any version from 0.60.0 on. A rule that they all have to know would hold only once the last of them is updated.

## Decision

The owner's word of 2026-12-30 (decision `779 fe6a3d38`): from 10001 on.

- **A card keeps its number here**, and work that is made here is numbered from a round number on, far above the cards: the first full ten thousand that is at least 5,000 above the highest card, archived ones too, and above all work that is here. With cards near 2,700 that is 10001. It holds for every team with a Trello board.
- **The server alone sees to it.** Every reader counts the numbers that a work item had before when it looks for the highest. So the server gives one card of the board the round number for a moment, and its own number again in the next change. From then on every plugin since 0.60.0 gives out 10001 and up, with no change of its own and nothing to be told. New readers leave that moment out of the card's history and its former numbers.
- **What a machine gave out meanwhile is put right.** Work that was added under a number of the cards, on a machine that did not know of the board, gets the next one of the range when the server sees it. It can be found by its first number, and the commands say so. A card that met such a number has its own back. No person did either, so the history names none.
- **When the cards come within 1,000 of the first number given here, new work goes to the next range.** What has a number keeps it.
- **Work from before the board came keeps its numbers.** A card whose number such work has gets one of the range, and its own number stands beside it and finds it.
- **A second board that comes while another is here is numbered anew**, as the plan has it: "41" cannot be a card of both.
- **The app says it where somebody will wonder**: in the look before the board comes, on the page Trello, and in the history of a work item that got another number.

## Alternatives considered

- **Go on from the highest card.** Lost: a card made on Trello afterwards meets a number that is taken here, and has two numbers for good.
- **Make no work here until it can go to Trello.** Lost: the board would take no new work for such a team as long as it comes one way only.
- **A field on the team's board that says where numbers begin.** Lost: a plugin of today does not read it, and one member who has not updated gives out a low number each time.
- **A work item of the server's own with the number 10000**, ended at once. Lost: every reader would show it, and people would ask what it is.
- **Numbers with a letter for one of the two.** Lost: a number is a number in the frozen change files, in every command and in every commit subject there is.
- **A setting for each team.** Lost for now: nobody has asked for the other way, and a team that chose it could not go back.

## Evidence

The rule that the highest number counts former ones too is in every plugin since 0.60.0 (`NextNumber`) and in every server that has the board. `server/crates/brigade-connect/tests/numbers.rs` holds the ranges, the offline machine in whatever order things arrive, an arrival that stopped between any two changes, and a second board. The case `numbers-of-another-tool.json` holds that the plugin and the server read it alike.

## Consequences

- Numbers jump from the hundreds to 10001 on the day a Trello board comes, for the whole team.
- A plugin from before 0.76.0 shows "was 10000" on that one card.
- The range comes with the first card. Work that is made here between the press that brings the board and that card gets another number once. That is seconds, or longer where the board on Trello has no card yet or Trello does not answer.
- A card that has another number than on Trello for good, because work here had its number or because its board came as the second one, keeps that also when its own number is free one day. People know it by the one it has.
- Nothing is put right while Trello does not answer or the board is paused, because no card comes then either. It is with the next look.
- With the way back (work items 761 and 762), work that is put on Trello takes its card's number, and is found by its first one.
- We would look at it again if Trello let a card's number be set, or if a team came near a million cards on one board.

## References

- Work items 754, 779 and 777; decision `779 fe6a3d38`; `.context/plans/trello-sync.md`, section 2.1.
- ADRs 0126 and 0127.
- `server/crates/brigade-connect/src/numbers.rs`, `internal/harness/workitem/workitem.go`; [Work that comes from Trello](../team-member/use/work-items.md#work-that-comes-from-trello).
