# 0127. Hold another tool's board against prints of what it said

- **Status:** Accepted
- **Date:** 2026-12-30
- **Supersedes:** none

## Context

A team's Trello board is here (ADR 0126), and what changes there has to change here. The server therefore has to tell, card by card, whether Trello changed something, whether somebody here did, or both. The team's board says what Trello's text became here, and a card's text is often something else there: a password is left out, a long one is cut, a mention becomes a name.
So the two sides cannot be held against each other alone. The plan (section 5) had a third copy for that: what Trello said last, whole, in a file of its own.

Trello offers calls (webhooks) that say what happened. It tries one three times in three and a half minutes and then lets it fall, deletes all of them without a word when the token is taken back, and its history leaves out labels, edited comments and more. A server behind a firewall gets none. The page of a public board can be read with any token, so an answer does not say that we are still let in.

## Decision

- **The board itself is compared, and one function judges it.** A call, a time or an hour that is over says where to look, and never what is so. A call that is lost, late, doubled or forged can do no more than have the server look.
- **What Trello said last is kept as prints.** For each part of each card a number of 64 bits, made with the server's own key (HMAC-SHA-256, cut) of what Trello sent, before anything was left out or cut. The same number says that Trello changed nothing there, whatever it is here. The file is in `trello/` of the data directory. It has no text, no name and no label.
- **Nothing depends on that file.** Without a print, or with the copy of another day, a card is held against what the change files say that Trello said last. Then nothing comes twice, and where that cannot tell who changed a text both stand. A print that is another one says only that something can have changed: what the change files have already is no news. Each print is kept with a number that says which of Trello's changes the work item had by then, and beside any others it does not count: a server can end after it wrote and before it kept its prints, and a copy of the board from another day can be put back.
- **Of two who changed one thing, the later one holds,** by the time in Trello's history and that of the change here, whichever is read first. Where Trello's was the earlier one, the change file still says which list the card is in there and who is on it, so that the page can say where the two differ. Of a title and a description both texts stand.
- **The server looks in three ways:** when Trello calls; once a minute with one question for all boards of all teams, and then at the cards whose time changed; and at the whole board once an hour, after a start and after a break of ten minutes.
- **Calls are optional.** They need the app's secret, with which Trello signs them. A call without that signature is refused.
- **Before each reading the server asks whether it is on the board, since the same moment as before.** A board that it was taken off, that was moved to another workspace or that is closed is cut: nothing is read, everything here stays, and the page says so. All but a closed one wait for the team's owner, who brings the board back with a press, and on a server with several teams shows it anew (ADR 0125).
- **What differs from the card is worked out when somebody asks**, and is kept nowhere.

## Alternatives considered

- **Keep a third copy of the texts**, as the plan had it. Lost: it would hold what we take out of a card, passwords among it, on the server's disk and in every copy of it, to answer a question that a number answers.
- **Follow Trello's history.** Lost: it leaves out labels put on and taken off, edited and deleted comments and changed ticks, and a gap in it cannot be seen.
- **Write what a call says.** Lost: a call that is late would undo what came after it, and whoever learns the secret could write on a team's board.
- **Read each board whole every minute.** Lost: about ten questions for a board of 1,000 cards, and Trello allows 100 in ten seconds for the whole server.
- **Go on by itself when Brigade is added again.** Lost: whoever took it off may have meant it, and it can have been added for another team.

## Evidence

2026-12-30. At the real Trello, with a made-up board of 22 cards and a server on a developer's machine that Trello does not reach:
- A card made, moved, retitled, given another description, labelled, commented on, ticked, archived and deleted, and one moved away and back in between: each was here with the next minute's look, 11 to 49 seconds after it was done, and each once.
- The way to Trello was closed for five minutes, and in them a card was made and two were moved. The page said since when it was behind. All three were here within a minute of the way being open again, once each.
- A minute in which nothing changed is one request.

Against a stand-in that answers as Trello was seen to, with the time moved and never waited for: the same after a break, a restart, a lost file and a forged call.

## Consequences

- One reading more after a restart, for each board.
- A print cannot be read back, so nobody can say from it what a card was.
- With another key of the server every print is another, and each card is judged once by the change files.
- The way back to Trello (work item 761) uses the same prints: after its own write it keeps the print of what Trello answered, and its change file says so as well, so that change is no news.
- We would look at it again if Trello gave a list of all changes that has no gaps.

## References

- Work items 754 and 760; `.context/plans/trello-sync.md`, sections 4.3, 5 and 12.
- ADRs 0123 to 0126.
- `server/crates/brigade-connect/src/follow.rs`, `server/crates/brigade-server/src/app/follower.rs`, `server/crates/brigade-server/src/app/kept.rs`, `server/crates/brigade-server/src/trello/hooks.rs`; [Security, section 23](../security.md#23-the-board-in-a-browser).
