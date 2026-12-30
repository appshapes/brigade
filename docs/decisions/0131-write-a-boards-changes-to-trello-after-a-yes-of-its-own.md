# 0131. Write a board's changes to Trello after a yes of its own

- **Status:** Accepted
- **Date:** 2026-12-30
- **Supersedes:** none

## Context

A team's Trello board is here and in step (ADRs 0126 and 0127), but only one way: what is moved, commented on or finished here stays as it was on Trello. A team of which some work there and some here then has two boards that say different things.

To write there is another thing than to read. Whoever can read a board on Trello need have no place in the team, a public board is read by anybody, and most of what is written here is written by coding sessions for their own team. So the way back is a promise of its own to be asked about, and not a part of bringing a board.

Two changes can also go round in a circle, a server can stop between two requests, and Trello gives some texts back in another form than it took them. A comment that goes twice, or a text that takes away what somebody at Trello wrote, is worse than one that does not go.

## Decision

- **Each board has a yes of its own**, given in the app by an owner of the team, who reads first that everybody who can read that board there then reads what is written here, that what ends here is archived there, and that a release that ends many work items archives as many cards. No command and no agent can give it. It ends when an owner takes it back and when the board is let go of, and a board that Brigade was taken off asks for a new one once it is back. A pause, a board that is closed there and turning Trello off have it wait. The yes is looked up again before every request, so that nothing more goes once it is taken back. What was changed before it does not go, and neither does what was written before the card came onto that board from another.
- **No list is kept of what waits.** What has to go is read from the team's board each time: a field that somebody here set after the yes and that is another than Trello said last, and a comment written after the yes. So nothing is lost by a stop, and nothing that came from Trello can go back there.
- **The card is read before it is written and again afterwards.** The first reading brings what somebody changed there meanwhile, and the later change holds as before. The second is judged like every other reading, and says in the change files what is so there now, which ends what was due.
- **What went is remembered as numbers**, made with the server's key like the prints of ADR 0127, in the same file. They keep a text that Trello gives back in another form from being sent for ever, and from being taken for somebody's words when the next one is written over it. Whoever loses that file sends such a field once more, and looks on the card for each comment before sending it: one that is there as it went does not go again. One that somebody deleted or rewrote there in that time would. Of a card that has several people, whoever loses it can also take off the one after the one who was taken off.
- **Ending is one request:** done marks the card as complete and archives it, dropped archives it, and what is put off changes nothing there. Reopened, the card is open again in the list that stands for the one here. A rule of that board that moves such a card afterwards opens nothing here again. One that takes it out of the archive does, as a person who did it would: the two cannot be told apart.
- **Of two texts that stand beside each other, the one that is chosen goes,** also when it is the one from Trello: what stands on the card since ours took its place is remembered.
- **People and labels go onto a card and off it one by one,** so that nobody is taken off whom somebody there adds at that moment. Only where somebody else stays on the card do its people go as one list, because the first of them is whom the work is given to.
- **What the account did for another team is that team's.** Of the teams on one server that follow one board one writes there, and the server keeps from when until when each did. To the others it is somebody else's change, and comes in like one.
- **Where the server may only read there, by its key or by its place on that board, that is said of the board** and of no work item. It finds that out at the first refusal, asks again after an hour, and what was changed meanwhile goes then.
- **A card that gets no answer is left alone for longer each time,** by itself, and the others go. Two of them one after the other are Trello's trouble, and the rest waits.
- **A comment says whose it is.** All is written by the server's one account, so the text begins with the name of whoever wrote it here, and says when it was a coding session of theirs.
- **What cannot go says why, and Trello keeps what it has:** no list there for the one here, somebody who is not on that board, a text that is too long, that came in part, or in which a password is found.
- **A card that is marked as complete and stays open ends nothing here.** The work item says so and asks a person, and a session that looks for work passes it over.
- **What goes is worked out with no word of Trello's** (`brigade-connect/src/back.rs`), and what the requests look like is in the one module that knows them (`trello/writes.rs`), for a second tool to come.

## Alternatives considered

- **One yes for reading and writing.** Lost: an owner who wants to look at their board here would also have agreed to publish what their team writes.
- **A queue of what is to go.** Lost: it would be a second truth beside the board, would have to be kept with every change of a machine that was offline, and could still not tell what went right before a stop.
- **Write as the person who did it.** Lost for now: it takes a token of each member at Trello, kept on the server.
- **Take the mark "complete" as the end of the work.** Lost: teams use it for one step of several, and a card can lose it again by itself when its date repeats.
- **Leave the card open when its work ends here.** Lost: a card that is done would stand in a list there for good, and whoever works there would have to put each away.

## Evidence

2026-12-30. At the real Trello, on a made-up board: one request sets the mark, the archiving and the list together. An archived card takes changes. Opened again, a card keeps its mark until it is taken off.

Against a stand-in that answers as Trello was seen to: each change goes once, in order and after a break; a stop between two comments sends neither twice; a card that is refused or never answered for holds up no other; and with many cards on their way when the owner took the yes back, at most the request that was being answered still went.

## Consequences

- The operator's token has to be one that may write. With one that only reads, everything else works and the owner is refused with the reason.
- Trello's own history names Brigade for everything.
- What went stays there: the yes can be taken back, and what was read cannot.
- Of two teams on one server that follow one board, one writes there. When it changes which, nothing goes for 40 seconds, because the server tells what it did for each by the time and Trello's clock is not its own. A team whose board was cut off, or that has Trello off, loses its yes to another that says one meanwhile.
- Times are to the second, and what a session writes has its own machine's: with a clock that is ahead, what was written right before the yes can go.
- Work that has no card stays here until work item 762.
- We would look at it again if a team wanted some comments kept here on a board whose changes go there.

## References

- Work items 754 and 761, decision `754 0c24e31b`; `.context/plans/trello-sync.md`, sections 4.4, 5 and 6.
- ADRs 0123 to 0128 and 0130.
- `server/crates/brigade-connect/src/back.rs`, `server/crates/brigade-connect/src/trello/writes.rs`, `server/crates/brigade-server/src/app/follower.rs`; [Security, section 23](../security.md#23-the-board-in-a-browser).
