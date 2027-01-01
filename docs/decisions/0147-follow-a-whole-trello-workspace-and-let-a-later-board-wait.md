# 0147. Follow a whole Trello workspace, and let a later board wait for an owner

- **Status:** Accepted
- **Date:** 2027-01-01
- **Supersedes:** none

## Context

Until now a team brought one board of Trello at a time. A team that works on several had to add Brigade to each, look at each and bring each. The owner had ruled that where no single board is named, all active
boards of the one workspace come. What was open is what becomes of a board that appears in that workspace afterwards: made there, opened again, or made visible to the workspace. Whoever does that at Trello does
not think of Brigade, and what comes here lies on every member's machine for good.

Two facts at Trello bound the answer. A member of a workspace sees the boards that everybody in it can see, and on some plans an admin of it can open its private boards too. And nothing at Trello says to us that a
board was made on purpose for Brigade.

## Decision

- **An owner brings a workspace with one press,** after one look at all its open boards together: which come, how many cards each has, and how they stand on the one board here. Lists of one name are one.
- **A board that appears there later waits for an owner's press.** The owners are told its name, in one line on Home. No card of it is read before one of them looks at it. An owner brings it, or leaves it there, and
  one that was left can still be brought.
- **A private board is read only when Brigade's account is on that board's own list of members.** The account's role in the workspace never counts. A private board that it is not on is neither read, counted nor named.
- **Each board stands by itself once it is here:** how it is read, whether it is paused (one press pauses all of them, and each can go on by itself), whether files come, whether changes go there, and letting go. Whether changes go there is asked for each board, and none is ticked before an
  owner ticks it.
- **That a tool tells of later boards is that tool's own to say.** The method `later` of the interface `There` has no default. Trello answers it. A tool that has not been given this by an owner's decision answers that
  it does not say.

## Alternatives considered

- **A later board comes by itself.** Fewer presses, and the board here is always the whole workspace. It lost because something would reach every member's machine without anybody here having wanted it.
- **The owner chooses at the first look,** by a tick for later boards. It lost because the choice is made once, before the board it is about exists, and nobody thinks of it when that board is made.
- **Bring every board that the account can open.** It lost because an owner who made the account an admin without thinking would find other people's private boards offered to the whole team.
- **One yes for the changes to all boards.** It lost because each board has readers of its own at Trello.

## Evidence

The owner chose between drawn pages (`.context/plans/trello-workspace.png`). What the account may do in a workspace was tried at the real Trello on 2026-12-31, in a made-up free workspace in which Trello had made it an admin: it sees and reads a board
that nobody added it to when that board is visible to the workspace, gets 401 for a private one, and may write there only where the board's "Workspace editing" is on. That an admin of a paid workspace can open
its private boards is from Atlassian's pages and was not tried, nor was an ordinary member. Nothing was measured of how often teams make new boards: no team has used this yet.

## Consequences

A team with several boards sets them up once. The price is a press for each later board, and a line on Home until somebody presses. The server has to look at the workspace's list of boards again and again, and keeps
the names of those that wait or were left in its data. What is read at once is bounded: 12,000 cards in one look. What was read and not brought yet is kept in
memory for 15 minutes after the last look at it, as before, and no longer. Of that a team now has two readings, or more of them (200 at most) as
long as they have no more than 24,000 cards together; the whole server has eight, or up to 1,000 with no more than 60,000 cards.

A second tool gets later boards only after an owner decided it for that tool. We would look at this again if teams say that the press is in their way.

## References

- Work item 764; the decisions `764 63d67c4c` (a later board waits), `764 bb7f0365` (private boards), `754 ffdccfc9` (one workspace, all its active boards
  or one of them), `754 0c24e31b` (a yes for each board) and `754 adf49b96` (at Jira Brigade reads only the spaces that gave a code, so later ones would take a decision of their own).
- [ADR 0125](0125-know-whose-a-trello-board-is-by-a-list-with-a-word-of-ours.md), [ADR 0131](0131-write-a-boards-changes-to-trello-after-a-yes-of-its-own.md) and
  [ADR 0144](0144-speak-to-every-other-tool-through-one-interface-and-hold-it-with-a-made-up-tool.md).
- [Features in trial](../team-admin/configure/features-in-trial.md#a-whole-workspace), [`docs/security.md`](../security.md), section 23.
