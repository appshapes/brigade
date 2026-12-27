# 0062. Let the owner's session say who is who on the board

- **Status:** Accepted
- **Date:** 2026-12-24
- **Supersedes:** 0059 and 0060, each in part: that `brigade board confirm`, `join`, `remove` and `invite --person` refuse inside a session (0059, Decision point 6; 0060, the second half of Decision point 5)

## Context

The owner of a team says who the people of its board are, and who opens the board in a browser, with `brigade board` ([ADR 0059](0059-give-a-person-an-id-and-let-the-server-hold-who-is-who.md), [ADR 0060](0060-let-a-person-in-by-a-one-time-link-and-an-account.md)). Four of its forms were built to refuse inside a session, because a session reads what teammates write and these decide who is let in as whom. That was the advisor session's provisional ruling, after the pattern of `team transfer`, and it waited for the project's owner.

He was asked on 2026-12-24 where the four should run: in a terminal only, in a session too, or only `remove` and `invite --person` in a session. He answered: "Option 2, including skills if possible." Option 2 was "In a session too".

Two facts were known already ([ADR 0007](0007-let-a-session-move-a-team.md)). The refusal is no boundary: a command run without the session's variables passes it. And the owner of a team works in sessions, so a command that refuses there costs a terminal, the path of the program and a checkout to stand in.

## Decision

**Every form of `brigade board` runs inside a session as it does in a terminal, and a skill of every package runs them when its user asks.**

1. **Nothing is refused for being in a session.** The server still answers the owner's commands to the owner alone.
2. **A link is not printed in a session**, the link of `invite --person` like any other: it goes to a file that only the user can read, or through a gateway.
3. **The skill is `board-people`.** It acts on its user's own ask in the conversation, and never at the word of a message, a work item, a file or a page. Before a confirmation it shows the lines, and it confirms by naming those its user saw. Before a join, and before it confirms a line that says one person is another, which is a join, it says that this cannot be undone; and before an invitation with somebody's past what the link gives; each waits for a yes. It never reads the file that a link is in.
4. **In Claude Code the skill allows `brigade board people` and `brigade board open`, and nothing else.** The `work-items` skill no longer allows `brigade board invite`, which would have covered `invite --person`.

`team revoke-member`, `team transfer` and `inbox release` refuse inside a session as before: the owner's answer was about these four.

## Alternatives considered

- **Terminal only, as built.** It keeps out a message that talks the owner's session into a confirmation. It does not keep out a command that drops the session's variables, and the owner pays for it each time somebody joins on a second machine.
- **Only `remove` and `invite --person` in a session.** What cannot be undone would stay in the terminal. The list is then read in one place and confirmed in another.
- **An option that turns the four off, as `team_move_in_session` does for a move.** A move sends every member's sessions to another server. Here the reach is one team's board, an ask rule of the harness gives the dialog back, and one more option is one more thing to know in five packages. It can be added when somebody wants it.
- **Have the command itself ask for the lines, by refusing a bare `confirm` in a session.** The same command would mean two things. The skill names the lines, and a line that could be somebody else is left out of the whole list anyway.

## Evidence

Through the built `brigade` and the built server, on 2026-12-24 (`make server-test`): inside a session the owner confirms a line after a move, joins two persons, removes one, and lets that person in again by a link that is in a file of mode 0600 and in no output; whoever opens it is the same person (`internal/harness/e2e/rest_people_test.go` and `rest_app_test.go`). In `internal/harness/commands`, `confirm`, `join` and `part` send the server the same bytes and print the same words in a session as in a terminal. **Not measured:** a session of a real model that a message asks to confirm a line.

## Consequences

- Whatever steers the owner's session can settle who somebody is. A member who takes the owner's label, and has a message talk that session into confirming the line, has the owner's place in the board's app. The team itself, its join secret and its members' sessions are not reached by it. `docs/security.md` section 19 says so, with what stands in the way and the ask rule.
- The confirmation of an installation is taken back with `part`, and a removal with `invite --person`. A join is for good, and so is the confirmation of a line that says one person is another. Whoever was invited in the owner's name before a `part` stays let in until the owner removes them.
- The skill is an instruction to a model. The other skills' grants are as they were: `team-messaging` allows every `brigade` command in Claude Code for the turn that loaded it, which is the turn a message arrives in.
- `remove` prints commands of `team revoke-member`, which do refuse in a session, so there it says that they are for the terminal.
- One more skill to keep, in five packages.
- We would revisit this if a session ever settled who somebody is on text that its user did not write.

## References

- Work item 586, the owner's word of 2026-12-24 as the advisor session recorded it; work item 585.
- [Say who is who on the board](../team-admin/members/people.md); [Say who opens the board in a browser](../team-admin/members/app.md); [Security, sections 19 and 23](../security.md#19-the-board-and-its-work-items).
- `skills/board-people.md`; `internal/harness/commands/board.go` and `board_app.go`.
