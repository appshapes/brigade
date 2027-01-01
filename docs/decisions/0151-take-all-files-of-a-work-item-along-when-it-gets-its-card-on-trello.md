# 0151. Take all files of a work item along when it gets its card on Trello

- **Status:** Accepted
- **Date:** 2027-01-01
- **Supersedes:** 0137 and 0138, each in part

## Context

A file that is added here goes onto its card on Trello once an owner of the team let files go to that board, and only one that was added after that (ADR 0137). Work that is made here gets a card by a second yes, or one by one, and neither its comments nor its files from before the card go along (ADR 0138).

So a work item with a picture in its text came to Trello with the picture's name in place of the picture, and with none of its files. Its text goes whenever it was written, so what was left out was a part of what the text says. Whoever puts a work item there means the work item.

## Decision

- **A work item that gets its card takes all its files along**, not only the pictures that its text shows, where files go to that board at that moment. The owner of the project ruled so. It supersedes of ADR 0137 that only a file goes which was added after the yes, and of ADR 0138 that files from before the card do not go.
- **Comments and decisions from before the card stay here**, as before.
- **The card is made first, and the files follow on the road of ADR 0137.** When the server asks for the card, it notes by which yes of an owner files go there, and once the work item knows its card, that stands beside what is remembered of the board. All that holds for a file of ADR 0137 holds for these: the card is read before one goes, none goes twice after a lost answer or a stop, a name with the form of a password stays, and one that is too large stays, holds up no other, and the work item says so.
- **The text goes once more when its pictures are on the card.** The card is made with a picture by its name. Once a file that the text shows hangs there and no other is on its way, the text goes with the addresses, once. A picture that comes onto the card only after that, because Trello did not take it for a while, stays in the text by its name. That is done only while the text on the card is still the one that it was made with. What somebody at Trello wrote there meanwhile stays, and comes here. What somebody here wrote meanwhile goes as any change, once. The text does not go by a later yes either: what was changed here before one stays here.
- **Another yes does not count.** When an owner has files go no more before all are there, the rest stays here, also when files go there again later.
- **A card that was made before this decision keeps what it has.** Its files from before do not begin to go with an update, because nobody would expect it then. The session that leads the work decided this and the next one; the owner of the project can overrule them.
- **When an owner lets files go to a board after a card was made, the files from before stay here**, as ADR 0137 has it for every card. The ruling is about the moment when a work item gets its card.
- **It is said beforehand.** Whoever puts a work item on a board in the app reads how many files go along, or that they stay. A session cannot see what the owners allowed, so `brigade work-item onto` says right after it how many go if an owner lets them. Each window in which an owner lets files go there says that a work item that gets a card there takes all its files along.

## Alternatives considered

- **Only the pictures that the text shows.** That mends the text and leaves the rest here, and nobody who reads the card knows that there is more. The owner was asked and chose all files.
- **Make the card only when its files are there.** A file needs a card to hang on.
- **Hold the text back until the pictures are there.** The card would stand there without its text for as long as Trello takes, or for good when a file is refused.
- **Begin with the cards that are there already.** See the decision: an update would put files before people who have read those cards for weeks, with nobody having pressed anything.

## Evidence

Tests against the stand-in for Trello hold each point of the decision: both files and the text with its picture, a board that files do not go to, a yes that is taken back, a text that somebody there or here changed meanwhile, one that is too large, one that was removed before, a card that its work item learns of while its board waits, and a stop of the server at five places (`follower/tests/gives.rs`, `brigade-connect/tests/attached.rs`).

## Consequences

A file that somebody added while the work item was only here can be opened by everybody who can read the board once the work item gets its card, and whoever puts it there can be somebody else than who added the file. The sentence in front of them is what makes that known. With an owner's switch for all new work nobody is asked for each one, and the question before that switch says that the files go too.

A work item whose card is archived before its files are there keeps the rest here, also when the card is opened again. So does one of a server that lost what it remembers of the board. The work item says that they are only here.

## References

Work item 799 and decision `799 dc5e1240` on it; ADRs [0137](0137-put-a-file-that-is-added-here-onto-its-trello-card-by-a-yes-that-names-the-board.md) and [0138](0138-put-work-made-here-on-trello-by-a-second-yes-or-one-by-one.md); [Let changes go to Trello](../team-admin/configure/features-in-trial.md#let-changes-go-to-trello) and [Put new work on Trello](../team-admin/configure/features-in-trial.md#put-new-work-on-trello); [`docs/security.md`](../security.md).
