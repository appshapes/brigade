# 0132. Put work made here on Trello by a second yes, or one by one

- **Status:** Accepted
- **Date:** 2026-12-31
- **Supersedes:** none

## Context

An owner of a team can let what changes here go to a board on Trello (ADR 0131). That is about cards that are there. Work that is made here has none, so whoever works on Trello never hears of it, and a team that works in both places has to write it twice.

A card that is made is more than a card that is changed: everybody who can read that board then reads a title and a description that somebody, often a coding session, wrote for the team alone. And Trello has no way to say "make this once": a request whose answer is lost can have made the card or not.

## Decision

- **New work goes to a board by a second yes of an owner's**, a switch beside the first one, off until they turn it on. It is asked with who will read it. It ends with the first yes and does not come back with it. A team has it on for one board, because a work item has one card: turning it on for another board takes it from the first, and the question says so.
- **Whoever adds or has a work item says another thing of that one:** that it goes to a board, or that it stays here. That is a word on the team's board like any other (`goes_to` in the change files), which every member and their sessions can write, in the app and with `brigade work-item onto`. It reaches no board that an owner has not let changes go to, and a word that was written before that yes does not count, as no other change from before does.
- **The server makes the card**, for open work items alone and never for a roadmap item. It has the title, the description, the list that goes with the one here, whoever has the work where they are on that board, and the labels of its tags. Where no list there goes with its own, the first one there takes it and the work item stays in its list here. Comments from before the card do not go.
- **The work item takes the card's number** where that is free, so that both sides say one number, and is found by the one that it had. On a board beside the first, whose cards have numbers of their own here, it keeps its own.
- **The server asks for one card at a time,** over all teams and boards, because all of them use the one account that it has at Trello. Before it asks, it writes down for which work item, on which board and at what time by Trello's clock, with prints of what the card will say. Where that cannot be written, nothing is asked for. Then it reads for the last time whether the yes holds and the work item is still to go, and asks. When the answer comes, it writes down the card's id. So it knows of every card that it was answered for, also after it was killed at any point in between.
- **After an answer that was lost, its card is the only one that the account made and that no answer was had for.** Trello names every card that an account made, on whatever board. Nothing else chooses: not the title, the text, the list or the board, since somebody can have changed each of them by then. Two checks can only refuse: the card was made after the request began, and, where Trello names it under the board that was asked, on the list that was asked. Until that is settled no other card is asked for, and those that wait say so. When Trello names none after a minute, there is none, and it is asked for again.
- **What cannot be told is nobody's.** When there is more than one such card, or the only one fails a check, the server takes none and makes none for that work item. It says so there and on the page Trello, and any member can say there that a card is to be made, or that the work item stays here. The others go on.
- **A card that can be the one that is waited for stays unsaid on a followed board** until that is settled, so it never becomes a work item of its own meanwhile. A card that a person made comes at once.
- **A card that was taken to another board before it was read** is the same card of the same work item. On a board that the team follows, the work item goes along. On any other, it says that its card was moved away.
- **No board holds up another for longer than that.** One that is paused, that was closed, that nothing may go to any more or that the account was taken off is settled like any other, because its account's acts are asked and not the board. A board that is let go of is settled first, so that the work item knows its card.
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
- **Ask for the cards of several boards side by side, and tell them apart by title, list and board.** That was built first. It lost: two answers that were lost at about the same time, with a card that somebody moved or renamed, gave a work item another one's card, and so did a person's card of the same title.
- **When it cannot be told, make one all the same, or take the likeliest.** Lost: the first leaves two cards of one work item, the second gives one the card of another, and nobody hears of either.

## Evidence

Against a stand-in that answers as Trello was seen to (2026-12-31): an answer that is lost on each of two boards, with the card then taken to the other board, under one title, under two and under a new one, in both directions and with a stop in between; a person's card of the same title, also one that is taken to a board that nobody follows; and a server that ends at each point between what it writes down and what it asks. Each leaves one card for one work item, and its own. The first three were wrong in the shape before this one.

At the real Trello it was read, and nothing was written (2026-12-31): one question names every card that the account made on all its boards, but for those that were deleted since. Of 60 such entries each names the board and the list where the card was made, also for three cards that stand in another list now. A card's id carries the second in which it was made, at most about a second from the time of its entry, and every answer carries Trello's time.

Not measured, because it needs a second board there: under which board and list Trello names a card that was moved to another board, and whether it still names those of a board that the account was taken off. The server takes a moved card under either, and the stand-in is tried with both.

## Consequences

- Any member, and a session of theirs, can put a work item on a board that an owner let changes go to. Whoever does not want that keeps the first yes back. The skill has a session do it at its user's word alone.
- A work item's number changes once more when it is put there, from 10001 and up to the card's.
- Two cards that people make by hand for one work item stay two.
- What was made while a board was paused goes when it goes on.
- A change that says a time from before the first yes, from a machine whose clock is far behind, does not go, as with every card.
- That a card is known for its own rests on three things. One account at Trello belongs to one Brigade server, and nobody makes cards by hand with it: both are said to whoever sets the account up. And what Trello was asked for is there within a minute after the answer was lost, or never.
- One card at a time is slower than several: about a second for each. While an answer is waited for, nobody gets a card, for a minute or two, or for as long as Trello does not answer.
- One case can leave two cards of one work item. The answer was lost, the server's account was taken off that board within the same minute, and Trello names no card there any more. Then the work item is asked for again, on that board once the account is back or on another. When the first card is seen again, it comes as a work item of its own, and nothing says yet that it is a spare one. Whether Trello still names the card then is not measured (Evidence). Holding everything up for good would be the only way around it.
- A card whose answer was lost and that somebody deletes before the server looks is made once more, because Trello then says nothing that tells it from one that never was made. There is one card at any time.
- A board whose last request was not answered is let go of once Trello says what became of it. Where Trello refuses the server's key, it is let go of at once, and that work item says that it is unclear when it is put on another board.
- A server that is taken back to 0.76.0 while an answer is waited for forgets that. The card, when there is one, comes as a work item of its own.
- Only what tells a tag is remembered of the labels that a card was made with. Where the tag was taken off here in the minute before the card was read, no other work item has it, and the card was moved or its board closed in that same minute, the label brings the tag back.
- Whether work is older than an owner's yes is told by the two times. A session whose clock is ahead can so send what it made just before.
- A work item that can take no more changes gets no card, because it could not say that it has one.

## References

- Work items 754 and 762, decision `754 0c24e31b`; `.context/plans/trello-sync.md`, section 10.
- ADRs 0127, 0130 and 0131.
- `server/crates/brigade-connect/src/made.rs`, `server/crates/brigade-server/src/app/asked.rs`, `server/crates/brigade-server/src/app/follower/makes.rs`, `internal/harness/workitem/goesto.go`; [Security, section 23](../security.md#23-the-board-in-a-browser).
