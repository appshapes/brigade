# 0148. Let Brigade into a space of Jira by a code in its description

- **Status:** Accepted; superseded in part by 0150
- **Date:** 2027-01-01
- **Supersedes:** none
- **Corrected:** 2027-01-01: the Evidence said that a member cannot change a space's description. That was not tried, and the admin who changed it was one of the whole Jira. It says now what was tried and what was not.

## Context

A Brigade server has one account of its own at Atlassian for one site of Jira, and all its teams use it (work item 754). At Trello such an account sees only the boards that somebody added it to. In Jira it sees more:
every space that is open to the whole company, without anybody letting it in, and on a Free site it can open and administer all of them.

Jira does not say which spaces somebody let the account into. An account that may only read has the same rights in a space that is open to everybody and in one where it was given a role, and it may not read who has which role.
So neither the page nor the server can tell a space that was given to Brigade from one that merely stands open.

## Decision

- **A code in the description of a space lets Brigade in**, on every server, also on one with a single team, and on every plan of Jira. The owner of a team types the key of the space and is given the code. Somebody who can change the description puts it there, and can take it out again once the space shows up.
- **Until then the page names, counts and reads no space.** It says the same of a key whether there is no such space, Brigade may not open it or the code is missing, and so does the server's answer to the page.
- **The code is for one team, for one hour and for one space.** It stays the same while the owner puts a wrong key right.
- **On a Free site the page says what the code shows there:** that somebody who uses that Jira put it in, because everybody there can.
- **That Brigade reads only spaces with a code is our promise.** The security page and the operator's page say that Jira does not hold it to that, and the operator's page says how Jira can hold it tighter.

## Alternatives considered

- **Offer every space that the account can open.** Lost: it tells one team which spaces a company has, and lets it read them.
- **Offer only spaces where the account has a role.** Lost: it cannot be read by an account that may only read, and a Free site has no roles.
- **A version with a name of ours in the place of the description.** Lost: not every space has versions turned on, and people who do not look after a space can have the right to make one.
- **No code on a server with one team,** as for Trello (ADR 0125). Lost: there an admin had to add Brigade to a board, which is a yes of its own. In Jira nobody had to do anything for a space that is open to the company.
- **No spaces from a Free site.** Lost: everybody who uses that Jira can open and copy each space there already, so the code gives nobody more than they have.

## Evidence

2026-12-31 and 2027-01-01, at a made-up site of Jira with made-up spaces, reading alone (`.context/plans/jira-sync.md`, section 12): an admin of the whole Jira can change the description of a space, the change can be read at once, an account that may only read has the same rights in an open space and in one where it has a role,
and Jira finds a space by its key written in capitals alone. That somebody without an admin's rights cannot change it is what Atlassian says, and was not tried. The refusals, several teams and the same answer for all three cases are held by tests against a stand-in. This server's own code was not run against a real Jira.

## Consequences

- It is one more step for the owner, and one that somebody who looks after the space has to do.
- Whoever holds the id and the secret can read more than Brigade does, so an operator keeps them as what opens the company's open spaces.
- We would look at it again if Jira told an account which spaces it was let into.

## References

- Work items 754 and 834; decisions `754 3d62c13f` and `754 adf49b96`; `.context/plans/jira-sync.md`, sections 4 and 7.
- ADR 0125.
- `server/crates/brigade-server/src/jira/`, `server/crates/brigade-connect/src/jira/way.rs`; [Security, section 23](../security.md#23-the-board-in-a-browser); [Let teams bring their space from Jira](../project-owner/server/jira.md).
