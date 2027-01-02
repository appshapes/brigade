# 0164. Let the id's rights and an owner's yes decide what goes to Jira

- **Status:** Accepted
- **Date:** 2027-01-02
- **Supersedes:** ADR 0159, in part: in its Decision, that the operator turns it on for the server first, with `write_back` in the app's file

## Context

By ADR 0159 nothing goes to Jira before two people have acted: whoever runs the server, with the line `write_back` in the app's file, and an owner of the team, with the yes for a space. The line was there so that no release offers the yes before all of it is built, and ADR 0159 says that it goes away then. With ADR 0163 all of it is built.

The server's id at Jira says by itself whether it may write. Its rights are chosen when it is made, and cannot be changed later. Since 0.78.0 the page for whoever runs a server has said to give it no right to write.

## Decision

- **The line `write_back` does nothing any more.** A file that still has it is read, whatever it says. The server starts, and notes that the line can be taken out.
- **On every server an owner of a team is offered the yes for each space,** once Jira is on for the team under "In trial". Nothing goes by an update: it goes after that yes.
- **Two people still have to act.** Whoever runs the server gives it an id that may write, and an owner says yes for one space.
- **With an id that may only read nothing goes,** for every team on the server, whatever an owner says. That is how whoever runs the server holds it back. `brigade-server --check-jira` says which of the two the id is, and what follows.
- All else that ADR 0159 says holds on.

## Alternatives considered

- **Keep the line, off where it is absent.** Lost: it says a second time what the rights of the id say. An owner of a team would read that it is off and could not see why, with an id that may write.
- **Keep the line, on where it is absent.** Lost: it would be one more way to say what an id that may only read says, and that one holds at Jira too.
- **Refuse a file that still has the line.** Lost: the server would not start, for a line that changes nothing.

## Evidence

Tests with a stand-in for Jira: a server whose file has no such line offers the yes, and writes after it. An owner's yes is refused where the id may only read. A file that has the line is taken. The check tells the two kinds of id apart.

None measured on a release: none has had the line.

## Consequences

- Whoever gave the server an id that may write, against the page, now lets owners of teams use it. The changelog says so to them before the update.
- There is no switch for one team alone. An owner of that team says yes or does not, and takes it back.
- Another id is needed to change one's mind, because the rights of one cannot be changed later.

## References

- Work items 754, 837 and 838, decision `754 079f0f71`.
- ADRs 0159 and 0163.
- `server/crates/brigade-server/src/app/config.rs`, `server/crates/brigade-server/src/jira/check.rs`; [Jira, for whoever runs the server](../project-owner/server/jira.md#let-changes-go-to-jira); [Security, section 23](../security.md#23-the-board-in-a-browser).
