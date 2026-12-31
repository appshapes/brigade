# 0132. Put work made here on Trello by a second yes, or one by one

- **Status:** Accepted
- **Date:** 2026-12-31
- **Supersedes:** none

## Context

An owner of a team can let what changes here go to a board on Trello (ADR 0131). That is about cards that are there. Work that is made here has none, so whoever works on Trello never hears of it, and a team that works in both places has to write it twice.

A card that is made is more than a card that is changed: everybody who can read that board then reads a title and a description that somebody, often a coding session, wrote for the team alone. And Trello has no way to say "make this once": a request whose answer is lost can have made the card or not.

## Decision

Two rules stand above the rest, and each way that a card can go is held against them:

1. **"There is none" is believed only when nothing that the server cannot see could hide a card.** Whatever it cannot read or cannot ask, its own files included, is "not known", never "nothing", and "not known" makes no card. It is said.
2. **While a request is open, a card of our account's making that no work item knows belongs to nobody.** No other way in brings it: not a board that is brought, not the archived cards, not a second team.

- **New work goes to a board by a second yes of an owner's**, a switch beside the first one, off until they turn it on. It is asked with who will read it. It ends with the first yes and does not come back with it. A team has it on for one board, because a work item has one card: turning it on for another board takes it from the first, and the question says so.
- **Whoever adds or has a work item says another thing of that one:** that it goes to a board, or that it stays here. That is a word on the team's board like any other (`goes_to` in the change files), which every member and their sessions can write, in the app and with `brigade work-item onto`. It reaches no board that an owner has not let changes go to, and a word that was written before that yes does not count, as no other change from before does.
- **The server makes the card**, for open work items alone and never for a roadmap item. It has the title, the description, the list that goes with the one here, whoever has the work where they are on that board, and the labels of its tags. Where no list there goes with its own, the first one there takes it and the work item stays in its list here. Comments from before the card do not go.
- **The work item takes the card's number** where that is free, so that both sides say one number, and is found by the one that it had. On a board beside the first, whose cards have numbers of their own here, it keeps its own.
- **The server asks for one card at a time,** over all teams and boards, because all of them use the one account that it has at Trello. Before it asks, it writes down for which work item, on which board and at what time by Trello's clock, with prints of what the card will say. Where that cannot be written, nothing is asked for. Then it reads for the last time whether the yes holds and the work item is still to go, and asks. When the answer comes, it writes down the card's id. So it knows of every card that it was answered for, also after it was killed at any point in between.
- **After an answer that was lost, its card is the only one that the account made and that no answer was had for.** Trello names every card that an account made, on whatever board. Nothing else chooses: not the title, the text, the list or the board, since somebody can have changed each of them by then. Three checks can only refuse: the card was made after the request began and within three minutes of it; where Trello names it under the board that was asked, it is on the list that was asked; and no other work item has it by now. Until that is settled no other card is asked for, and those that wait say so.
- **That there is none is believed after 70 seconds, and only with the board's own word for it.** What was asked for is there within a minute or never, and ten seconds are for the clocks. The time begins again when the server is started, because a request can still be on its way then. Trello does not name a card on a board that the account is not on. So the board that was asked is asked too, for the cards that were made there, taken away or deleted since: when one of them can be the one, it is not known. A card that somebody deleted is gone, and a new one is made.
- **An answer that says "no" is an answer.** When Trello refuses the server's key, when the server has another account by now, when the board is one that the account cannot ask any more, or when this one question goes wrong ten times while others are answered, what became of the card is not known, and the others go on or stop for their own reason. Only a Trello that does not answer at all holds everybody up, and the page **Trello** of each team says that its cards wait for Trello and not for the team.
- **What is not known is nobody's.** The server takes no card and makes none for that work item. It says so there and on the page Trello, and any member can say there that a card is to be made, or that the work item stays here. The others go on. That word names the request that it is over. One that names none or an older one, such as a word that was written on a machine that was offline, changes nothing, and the page still asks.
- **What the server wrote down and cannot read is not known either.** When it cannot read the file of what it asked for, it writes nothing over it and makes no card for anybody until it can. When the file of a board is lost, or an older server has run on the same directory meanwhile, whatever a card was made for and does not know it is asked about like the rest.
- **A card that can be the one that is waited for stays unsaid** until that is settled, on a followed board, with a board that is brought and among the archived cards that come, so it never becomes a work item of its own meanwhile. A card that a person made comes at once.
- **A card that was taken to another board before it was read** is the same card of the same work item. On a board that the team follows, the work item goes along. On any other, it says that its card was moved away.
- **No board holds up another for longer than that.** One that is paused, that was closed, that nothing may go to any more or that the account was taken off is settled like any other, because its account's acts are asked and not the board.
- **A board can always be let go of.** What became of the last request there is asked once, for at most ten seconds. When that says it, the work item knows its card. When it does not, the board goes all the same, and that work item is not known: whoever wants a card for it later is asked first whether it has one. The owner reads that before they press.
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
- **Take a refused key, another account or a board that cannot be asked for "there is none".** That was built too. It lost: each of them hid a card that was there.
- **Hold a board until Trello says what became of its last request.** Lost: an owner who wants to let go of it could not, for as long as Trello is down.
- **When it cannot be told, make one all the same, or take the likeliest.** Lost: the first leaves two cards of one work item, the second gives one the card of another, and nobody hears of either.

## Evidence

A search by machine draws orders of events by a seed, over a stand-in that answers as Trello was seen to and with a clock that the test moves: an answer that is lost, a card that comes up to a minute late, a stop and a start, a card that is moved to a board of the team, to one that nobody follows or to one that the account is not on, archived or deleted, a key that is refused, another account, a board that is let go of or brought, archived cards that come, a word written offline, files that cannot be read, and an older server that runs on the same directory in between. After each run no card was made while another one of its work item was there, no card is of two work items or of another one's, and whatever has no card says why. SEARCHED It also finds each fault again when its mend is taken out. A part of it runs with the server's tests (`server/crates/brigade-server/src/app/follower/tests/makes/orders.rs`).

The first shape asked for cards side by side and gave a work item another one's card; the second believed "there is none" too soon in six ways, which two reviews and a run against real processes found (2026-12-31). Each of them is a test.

At the real Trello it was read, and nothing was written (2026-12-31): one question names every card that the account made on all its boards, but for those that were deleted since. Of 60 such entries each names the board and the list where the card was made, also for three cards that stand in another list now. A card's id carries the second in which it was made, at most about a second from the time of its entry, and every answer carries Trello's time.

Not measured, because it needs a second board there: under which board and list Trello names a card that was moved to another board, and whether it still names those of a board that the account was taken off. The server takes a moved card under either, and the stand-in is tried with both. If Trello names it under the old board and with its new list, it is not known, so somebody is asked.

## Consequences

- Any member, and a session of theirs, can put a work item on a board that an owner let changes go to. Whoever does not want that keeps the first yes back. The skill has a session do it at its user's word alone.
- A work item's number changes once more when it is put there, from 10001 and up to the card's.
- Two cards that people make by hand for one work item stay two.
- What was made while a board was paused goes when it goes on.
- A change that says a time from before the first yes, from a machine whose clock is far behind, does not go, as with every card.
- That a card is known for its own rests on three things. One account at Trello belongs to one Brigade server, and nobody makes cards by hand with it: both are said to whoever sets the account up. And what Trello was asked for is there within a minute after the answer was lost, or never.
- One card at a time is slower than several: about a second for each. While an answer is waited for, nobody gets a card, for a minute or two after the answer was lost or the server was started, or for as long as Trello does not answer.
- Two cards of one work item come of one thing alone: somebody who read that nobody knows whether it has one has one made all the same. When the first card is there, and is seen on a board that the team follows, it comes as a work item of its own.
- Something can be asked about that has no card, such as when the account was taken off a board in the minute after a lost answer. That is a question more for a person, in a case that is rare, and no second card.
- **A copy of the server's data that is put back does not know the cards made since.** Its own files are as old as the board, so nothing in them says that something is missing. A work item from before the copy can then get a second card, and a card made since comes as a work item of its own. The operator's page says so.
- A server that is taken back to 0.76.0 makes no cards. When it goes forward again, whatever was asked for and not settled is settled then. A card that the older server took in as a work item of its own stays that, and the work item that it was made for is asked about.
- Only what tells a tag is remembered of the labels that a card was made with. Where the tag was taken off here in the minute before the card was read, no other work item has it, and the card was moved or its board closed in that same minute, the label brings the tag back.
- Whether work is older than an owner's yes is told by the two times. A session whose clock is ahead can so send what it made just before.
- A work item that can take no more changes gets no card, because it could not say that it has one.

## References

- Work items 754 and 762, decision `754 0c24e31b`; `.context/plans/trello-sync.md`, section 10.
- ADRs 0127, 0130 and 0131.
- `server/crates/brigade-connect/src/made.rs`, `server/crates/brigade-server/src/app/asked.rs`, `server/crates/brigade-server/src/app/follower/makes.rs`, `internal/harness/workitem/goesto.go`; [Security, section 23](../security.md#23-the-board-in-a-browser).
