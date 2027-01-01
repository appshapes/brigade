# 0137. Put a file that is added here onto its Trello card, by a yes that names the board

- **Status:** Accepted; superseded in part by 0151
- **Date:** 2026-12-31
- **Supersedes:** none

## Context

What changes on a work item goes to its card on Trello once an owner of the team said so for that board (ADR 0131), and the files on the cards come here (ADR 0133). A file that somebody adds here stayed here, and a text that showed it went with its name alone.

A card's files are open to everybody who can read the board there, on a public board to everybody. Whoever adds a picture here thinks of the team. An owner who let changes go to Trello before files could read nothing of files.

## Decision

- **A file goes by an act of an owner that says so and names the board**, and only one that was added after that. When a file was added is what its writer says. So right before that act the server notes the files that are on the team's board already with a date ahead of its own clock, beside the act, and they stay here. It asks nothing of when a file's bytes were written: a move of the files, a restored copy or another server makes old ones look new. There are three such acts: letting changes go to a board while its files come, turning the board's files on, and turning "Files" on for the team. The switch "Files" names each board that it reaches before it is pressed, and what the owner's page did not name does not go by that press, also where a yes from before is still there.
- **A yes from before files could go carries none.** The page Trello says that files added here stay here, with a button that has them go.
- **One switch for a board, for both ways.** Off, nothing new goes either way, and what is on each side stays.
- **A file that is removed here is taken off its card, where it was put there from here**, for as long as changes go to that board, whatever the switches of files say, and also from an archived card. Put back while files go there, it goes there again. One that somebody attached at Trello stays there, and so does one that an earlier account of the server put there. In both cases, and where Trello has refused three times to take a file off, the work item says that it is still on the card.
- **One of ours that somebody takes off its card is removed here too**, in their name, and can be put back for 30 days. What they took off while files were off stays here.
- **Ending the changes and letting go of the board leave there what went**, and the window says how many files that is.
- **It never goes twice.** The card is read before its files go, and nothing goes when it is on another board by then, and one that hangs there already is known by its name, its size and the account. The id it has there stands on the work item, and by it the file is known also when the server's account at Trello is another one. After a start of the server, what was added before it waits a minute, because an upload that the stop cut off can arrive late. A file that a session on a machine with a fast clock added waits until the server's clock is there too. A text that shows it waits with it where that is five minutes or less, and goes without it otherwise.
- **A text that shows a file waits for it**, and goes with the address it has at Trello. Where the file does not go, or Trello gives no answer three times, the text goes with its name. A text that went before is not sent again.
- **It never becomes the card's cover.**

## Alternatives considered

- **By the yes that is there.** It named no files, and pictures would have gone to a public board without anybody having been asked.
- **A switch for each way.** Nobody wants the files of one side alone often enough for a second question on a page that has many.
- **Off takes everything off the cards.** One press would then delete on Trello what people there use.
- **What is removed here stays there while the switch is off.** Whoever removes a picture means that nobody shall see it. They do not know how a switch stands that only owners see.
- **Take off a card what somebody there attached.** It is theirs, and ADR 0133 leaves it there.
- **Look first how large a file may be there.** Trello does not say it of a board. It says so when a file is too large, so the smallest that it did not take is remembered for a day.

## Evidence

At the real Trello on 2026-12-31, on a made-up board:

- An answer to an upload names the attachment's id. The name stays as it was sent, with quotes, brackets and an emoji in it, also at 234 characters. 10 MB and one byte more were refused with the status 413 on a board of a free workspace.
- With `setCover=false` a picture did not become the cover.
- A description and a comment with a file's address came back as they were sent.
- A file was taken off an archived card.

Tests against a stand-in hold the rest: that a lost answer and a new start send none twice, that a refused one holds up no other, and that an owner who takes the yes back stops what is on its way (`follower/tests/gives.rs`, `brigade-connect/tests/attached.rs`).

## Consequences

Whoever can write on that board there can take a file off a work item here, as with those that came from there. A copy that somebody at Trello downloaded, or put on another card, is out of reach.

A file whose answer was lost is known by its name, its size and its time, also after it was removed here. When somebody here gives a file the same name, size and minute as another one of ours on that card, the two can be taken for each other. Both have the same name there, and neither goes twice.

A file that is removed here and put back has a new address at Trello. A text that went there before keeps the old one, so a picture is missing in it there: sending every such text again would write over what people there changed in it, and would post a comment twice.

## References

Work item 788 of roadmap item 780, with the owner's yes to what it makes weaker in [`docs/security.md`](../security.md) (decision `788 bb14edb0`); the plan, [`.context/plans/files-on-work-items.md`](../../.context/plans/files-on-work-items.md), sections 7 and 14; ADRs [0131](0131-write-a-boards-changes-to-trello-after-a-yes-of-its-own.md) and [0133](0133-bring-the-files-of-a-trello-board-a-day-after-an-owner-saw-that-they-come.md);
[Let changes go to Trello](../team-admin/configure/features-in-trial.md#let-changes-go-to-trello).
