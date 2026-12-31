# 0132. Put work made here on Trello by a second yes, or one by one

- **Status:** Accepted
- **Date:** 2026-12-30
- **Supersedes:** none

## Context

An owner of a team can let what changes here go to a board on Trello (ADR 0131). That is about cards that are there. Work that is made here has none, so whoever works on Trello never hears of it, and a team that works in both places has to write it twice.

A card that is made is more than a card that is changed: everybody who can read that board then reads a title and a description that somebody, often a coding session, wrote for the team alone. And Trello has no way to say "make this once": a request whose answer is lost can have made the card or not.

## Decision

- **New work goes to a board by a second yes of an owner's**, a switch beside the first one, off until they turn it on. It is asked with who will read it. It ends with the first yes and does not come back with it. A team has it on for one board, because a work item has one card: turning it on for another board takes it from the first, and the question says so.
- **Whoever adds or has a work item says another thing of that one:** that it goes to a board, or that it stays here. That is a word on the team's board like any other (`goes_to` in the change files), which every member and their sessions can write, in the app and with `brigade work-item onto`. It reaches no board that an owner has not let changes go to, and a word that was written before that yes does not count, as no other change from before does.
- **The server makes the card**, for open work items alone and never for a roadmap item. It has the title, the description, the list that goes with the one here, whoever has the work where they are on that board, and the labels of its tags. Where no list there goes with its own, the first one there takes it and the work item stays in its list here. Comments from before the card do not go.
- **The work item takes the card's number** where that is free, so that both sides say one number, and is found by the one that it had. On a board beside the first, whose cards have numbers of their own here, it keeps its own.
- **No second card.** Before a card is asked for, the server writes down that it is about to, with a print of what the card will look like, made with its own key, and which cards of its own without a work item stand there already. Where that cannot be written, nothing is asked for. Then it reads for the last time whether the yes holds and the work item is still to go, and asks. When no answer comes, or the server ends in the middle, it looks for a card that its account made there since: among those that are open, and in the board's own history, which also names one that was archived or renamed meanwhile. Where the board tells of none, it asks Trello for every card that its account made since, on whatever board, because somebody can have taken the card to another one by then. A card that another board of the team asked for under the same title, and one that the account made for another team, are not taken for it. Only when none is there after a minute is it asked for again. While one board is making it, no other board of the team begins, and says so. That holds until the first has settled it, also while it is let go of or nothing may go there any more; a paused one settles nothing before it goes on. A board that is let go of waits for a request that is on its way, and its card is told to its work item, also where no answer had come and Trello names the card now.
- **A card that was taken to another board before it was read** is the same card of the same work item. On a board that the team follows, the work item goes along. On any other, the work item says that its card was moved away. A followed board on which a card stands that another board can be waiting for says nothing of it until that one has settled it, so it never becomes a work item of its own. It is in step all the same.
- **A board that was closed, or that the server's account was taken off, holds up no other.** It is asked once more, by the account's own acts, for what was made there. A work item with a card there says so. One without is free for another board after a minute, and that board's line says meanwhile that the first was closed, or that Brigade was taken off it.
- **What somebody does to the card before the server reads it is news** like any later change: the work item first learns its card as it was asked for, with whom it was given to and its labels, and then what is different. That holds as well for a card that is on another board, or on one that was closed, by then.
- **What was changed while the card was made goes after it**, told apart by what the server had read for the card and not by the time that the change bears, because a session's machine can have a clock of its own.
- **What cannot go says why** at the work item and on the page Trello, as every other change does, and stays here.
- **Undo never puts work on Trello.** Saying that it goes can be taken back until the card is there. After that the card is there, and what becomes of it is said on it or by ending the work.

## Alternatives considered

- **New work goes with the first yes.** Lost: an owner who wants a moved card to move on both sides would also have published all that the team begins from then on.
- **Only one by one.** Lost: a team that works on Trello as much as here would have to say it of each work item, and what sessions add would be missing there.
- **Say it to the server and not on the board.** Lost: a session has no way to an app's page, and a member whose machine is offline could not say it.
- **An owner has to turn the switch off at one board first.** Lost: they would have to look for it, and mean the same thing by the two presses.
- **Give each card a mark of ours, such as a line in its description, to find it again.** Lost: everybody there would read it on every card for the sake of one in thousands.

## Evidence

2026-12-30, against a stand-in that answers as Trello was seen to: an answer that never comes, a server that ends between the card and the board, a card that somebody deletes at once, and one that somebody takes to another board at once each leave one card, or none, and never two. What somebody changes here while the card is made goes after it. At the real Trello it was read, and nothing was written, that one question names every card that the account made on all its boards, but for those that were deleted since. What that question says of a card that was moved to another board, and whether it still names those of a board that the account was taken off, is not measured: that needs a second board there. So the server takes either answer for a moved card, under the board where it was made or the one where it is, and the stand-in is tried with both. The making itself at the real Trello is the second half of work item 762.

## Consequences

- Any member, and a session of theirs, can put a work item on a board that an owner let changes go to. Whoever does not want that keeps the first yes back. The skill has a session do it at its user's word alone.
- A work item's number changes once more when it is put there, from 10001 and up to the card's.
- Two cards that people make by hand for one work item stay two.
- What was made while a board was paused goes when it goes on.
- A change that says a time from before the first yes, from a machine whose clock is far behind, does not go, as with every card.
- One case can leave two cards of one work item. The answer was lost, the server's account was taken off that board within the same minute, Trello names no card there any more, and the work item is to go to another board, which makes one. When the first board is added again, there are two, and the spare one comes as a work item of its own. Nothing says yet that it is one. Whether Trello still names the card then is not measured (Evidence). Holding the second board up for good would be the only way around it, and the first board may never come back.
- A card whose answer was lost and that somebody deletes before the server looks is made once more, because Trello then says nothing that tells it from one that never was made. There is one card at any time.
- When Trello does not answer while a board is let go of, a card whose answer was lost before is not found, and comes as a work item of its own when the board is brought again. A server whose clock is off by more than ten minutes does not take such a card for its own either.
- A card that somebody makes on one board, under the very title of one that another board waits for, comes once that one has settled it: a minute or two later than others, and after a pause of that board only when it goes on.
- Only what tells a tag is remembered of the labels that a card was made with. Where the tag was taken off here in the minute before the card was read, no other work item has it, and the card was moved or its board closed in that same minute, the label brings the tag back.
- While Trello does not say what the account made, the board there says so as a board that Trello does not answer for, and no new card is made on it.
- Whether work is older than an owner's yes is told by the two times. A session whose clock is ahead can so send what it made just before.
- A work item that can take no more changes gets no card, because it could not say that it has one.

## References

- Work items 754 and 762, decision `754 0c24e31b`; `.context/plans/trello-sync.md`, section 10.
- ADRs 0127, 0130 and 0131.
- `server/crates/brigade-connect/src/made.rs`, `server/crates/brigade-server/src/app/follower/makes.rs`, `internal/harness/workitem/goesto.go`; [Security, section 23](../security.md#23-the-board-in-a-browser).
