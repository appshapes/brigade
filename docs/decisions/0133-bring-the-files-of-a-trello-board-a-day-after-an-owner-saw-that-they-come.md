# 0133. Bring the files of a Trello board a day after an owner saw that they come

- **Status:** Accepted
- **Date:** 2026-12-31
- **Supersedes:** none

## Context

A team's Trello board stands on its Brigade Board and follows Trello (ADRs 0126 and 0127), and until now its files stayed there: a work item said how many its card has. The server can keep files since ADR 0132, so those of the open cards can come.

Boards were brought before that was so. What their owner was shown then said that files stay on Trello. A file that comes is open to everybody in the team, people without a session among them, and a team has room for 5 GB of files, which a board with years of pictures fills by itself.

## Decision

- **The files of open cards come, one after the other, once the cards are here.** The server fetches them, puts each on its work item as an act of whoever attached it there, and says at the work item what is on its way and what cannot come, with the reason. A link that hangs on a card comes as a link.
- **They come where the team has both parts on that are in trial, "Trello" and "Files".** With "Files" off, the first look says that they could come, and where that is turned on.
- **Of a new board an owner is told at the first look**, with the number, the size and a switch that is on.
- **Of a board that is here already they come a day after an owner has had the notice in front of them**, on Home or on the page Trello. The look of any one owner begins the day for the team, and only the app's page in front of an owner who is signed in counts, never a session that read
  the board for them. "Bring them now" and "Leave them on Trello" are there from the first moment.
- **Where they are more than there is room for, nothing comes until an owner says so.** What the team's other boards still have to come counts, unless an owner said that it stays there. Then the cards that changed last come first.
- **The last tenth of a team's room is left to its people.** What the server brings stops before it.
- **A file that is removed at Trello is removed here**, by the rules of ADR 0132, so it can be put back for 30 days. One that somebody removed here does not come again.
- **"Files come too" off means that nothing of files follows any more**, a removal at Trello neither. What is here stays.
- **A file by somebody who is not a member of that board there stays there** and is counted, as a stranger's comment is. So does one that Trello marks as harmful.
- **The address is made of the card's and the attachment's id**, never taken from a card, and no answer that points elsewhere is followed.

## Alternatives considered

- **At once after the update, with a line that says it happened.** Whoever does not want the files here would have to take them off one by one, after everybody could open them.
- **Only after a press.** Most owners would find later that the files are missing. The switch would be one more thing to know about.
- **A day after the update, seen or not.** An owner on a holiday would learn of it afterwards. This is what the advisor's session changed in the plan.
- **Bring all and stop when the room is full.** The team's own people could then add nothing, and nobody had been asked.
- **Leave the file's address at Trello on the work item.** Whoever is not on that board there cannot open it, and those are the people whom the Brigade Board lets in beside it.

## Evidence

- At the real Trello on 2026-12-31, on a made-up board: a listing of a board's cards names each attachment with its size, its kind of source, who attached it and its smaller pictures. A picture of 1.35 MB and its smaller version came in the same answer, without another address. Links come exactly as somebody typed them.
- Tests against a stand-in hold that files come after an owner's word and a day after a look, in this order, up to the room and no further; that one which Trello does not give is asked for again for a day; that a removal goes one way; and that a server which ends in between brings no file twice (`follower/tests/files.rs`, `connections.rs`, `tests/app.rs`).

## Consequences

An owner who never opens the app is never told, and their team's files stay on Trello. A board that was seen while there was room, and then grows past it, waits for an owner's word again.

A file is on Brigade's server as long as its work item has it, also when the team lets go of the board or its people lose their place at Trello. We look at the day again when teams tell us that they were surprised, in either direction.

## References

Work item 786 of roadmap item 780, with the advisor's calls of 2026-12-31 on it: both trials, the day, what begins it, and what "off" means; the plan, [`.context/plans/files-on-work-items.md`](../../.context/plans/files-on-work-items.md), section 7, and its drawing `files-from-trello.png` beside it;
[A board from Trello](../team-admin/configure/features-in-trial.md#the-files-on-its-cards) and [Security, section 23](../security.md#23-the-board-in-a-browser).
