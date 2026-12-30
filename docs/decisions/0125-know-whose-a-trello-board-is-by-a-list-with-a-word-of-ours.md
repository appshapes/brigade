# 0125. Know whose a Trello board is by a list with a word of ours

- **Status:** Accepted; superseded in part by 0128
- **Date:** 2026-12-30
- **Supersedes:** none

## Context

A Brigade server has one account of its own at Trello, for all its teams (roadmap item 754, decision `754 7fa78b42`). A person brings a board by adding that account to it, as they would a colleague. Trello then tells the server
of the board and of who added the account, by that person's id and name at Trello. Nothing in it says which team on our server that person is of: Trello tells no mail address of theirs, and we ask nobody to sign in there. On a server with
several organizations, a board that is offered to the wrong team's owner shows a stranger its name and then its cards.

ADR 0123 drew a made-up board from a directory, until the server connects to Trello. Now it does.

## Decision

- **A board that somebody else added the account to counts, and no other.** One that the account made itself, or that Trello put it on, is offered to nobody.
- **On a server with one team, each such board is offered to that team's owner**, with who added the account.
- **With more teams on the server, a board is a team's once a list on it has that team's word as its name**, whichever of them have Trello on. The word is the team's name with four letters drawn at random, good for one hour, and given to the owner alone. The list counts when somebody made or
  named it who is an admin of the board there. Until then no owner is told of any board. A list with the word whose maker cannot be told, or is no admin, is said to the one owner whose word it is.
- **An account that was taken off a board and added again** has to be shown its list again.
- **An operator can do without the list** (`offer_every_board`, off by default). Then the owner of the one team that has Trello on is offered every such board, another team's too, but for one that a team showed to be its own since the server started. When a second team turns Trello on, the first
  loses what it never showed.
- **What was seen and read is in memory alone.** A board that was read is kept for a quarter of an hour after the last look, two of a team and eight in all.
- **The pace is the server's, not a team's**: 80 questions in ten seconds for all teams together, of the 100 that Trello allows a token, and the boards at most every ten seconds.
- **The made-up board of a directory goes**, with its line in the configuration.

## Alternatives considered

- **Offer every board to every owner who has Trello on.** Lost: it tells one organization the names of another's boards, and lets it read them.
- **Match who added the account with a person of the team, by name.** Lost: a name at Trello is whatever somebody writes there.
- **Have each person connect their own Trello account.** Lost in decision `754 7fa78b42`: a token of theirs reaches every board that they see.
- **A word in the board's name or description, or on a card.** Lost: the first two change what everybody there sees, and a card can be made by anyone who may write there, on some boards by any visitor.
- **A word always, also on a server with one team.** Lost: there is nobody else whose the board could be, and it is one more thing to do for nothing.
- **A word only while two or more teams have Trello on.** Built first, and lost: a board that somebody added the account to before their own team had Trello on, or on which it was left after their team turned it off, was offered with its cards to another team's owner. An operator who did nothing would have had that.
- **A line by which the operator says that several organizations are there.** Lost: whoever does not know of it has the leak. The line is the other way round.
- **Take any list with the word, whoever made it.** Lost: whoever has seen a word could name a list with it on a board that they may write on and do not look after.

## Evidence

2026-12-30. The questions and their answers were tried with the real Trello and the made-up board "Ferry app", reading alone: the board showed up 0.8 s after the owner asked, with who had added the account, and was drawn 1.3 s after the press, with 22 open cards.
That was with one team on the server. Several teams, a list with the word and every refusal are held by tests against a stand-in that answers as Trello was seen to, and were not tried with the real one.

## Consequences

- Most servers with several teams see the list and its name first. It is one more step for an owner, and one that an admin of the board has to do.
- A step that keeps a board has to write down whose it is, since nothing here outlasts a restart.
- We would look at it again if Trello told us, with a yes of theirs, who a person is.

## References

- Work items 754 and 765; `.context/plans/trello-sync.md`, sections 3 and 7.
- ADRs 0120 and 0123.
- `server/crates/brigade-server/src/trello/`, `server/crates/brigade-connect/src/trello/way.rs`; [Security, section 23](../security.md#23-the-board-in-a-browser); [Let teams bring their board from Trello](../project-owner/server/trello.md).
