# 0127. Offer a Trello board without the list only on a server with one team

- **Status:** Accepted
- **Date:** 2026-12-30
- **Supersedes:** 0125, in part: its bullet "An operator can do without the list" and what that let one team's owner see

## Context

All teams of a Brigade server use its one account at Trello. ADR 0125 has a board count as a team's once a list with that team's word stands on it, and on a server with one team at once. Beside that it gave the operator a setting, `offer_every_board`,
off by default: the owner of the one team that had Trello on was then offered every board that Brigade was added to. A board that another team had added was among them, and that owner could read its cards. Our development server had the setting on. No release had it.

The owner was asked whether it may ship in 0.76.0, and said no (decision `765 50330cdb`).

## Decision

- **The setting goes.** On a server with one team, its owner is offered a board as soon as Brigade's account was added to it. On a server with several, each owner shows once per board, by the list, that it is theirs. Nothing that an operator writes changes that.
- **A configuration that still has the line starts the server.** The line does nothing, whatever it says, and the log says so at each start.
- **The development server goes the same way** as every other one with several teams.
- **All else of ADR 0125 stands.**

## Alternatives considered

- **Ship it, off by default.** Lost: an operator could turn it on, and one team's owner could then read a board that another team added.
- **Keep it for our development server alone, under a name that no page tells.** Lost: what is tried there would not be what a customer's owner meets.
- **Refuse a configuration with the line, as any other that the server does not know.** Lost: the development server would not have started with this build until somebody had changed its file, for a line that does no harm.

## Evidence

`an_owner_sees_their_board_at_trello_as_it_would_be_here_and_nothing_is_written` in `server/crates/brigade-server/tests/app.rs`: with two teams on the server and Trello on for one, no board is offered and none can be looked at, with the line, with another value in it and without it.

## Consequences

- One rule to explain: one team, at once; several teams, a list per board.
- Whoever tries the sync on the development server makes that list first, once for each team and board.
- What the server knew of the boards that other teams follow, to keep them out of such an offer, is asked for no more: with several teams none is offered without a list.

## References

- Work item 774; the decision `765 50330cdb`; ADR 0125.
- [Let teams bring their board from Trello](../project-owner/server/trello.md#whose-board-it-is); [Security, section 23](../security.md#23-the-board-in-a-browser).
