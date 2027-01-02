# 0164. Let the id's rights and an owner's yes decide what goes to Jira

- **Status:** Accepted
- **Date:** 2027-01-02
- **Supersedes:** ADR 0159, in part: in its Decision, that the operator turns it on for the server first, with `write_back` in the app's file

## Context

By ADR 0159 nothing goes to Jira before two people have acted: whoever runs the server, with the line `write_back` in the app's file, and an owner of the team, with the yes for a space. The line was there so that no release offers the yes before all of it is built, and ADR 0159 says that it goes away then. With ADR 0163 all of it is built.

The server's id at Jira says by itself whether it may write. Its rights are chosen when it is made, and cannot be changed later. Since 0.78.0 the page for whoever runs a server has said to give it no right to write.

## Decision

- **The line `write_back` does nothing any more.** A file that still has it is read, whatever it says. The server starts, and notes that the line can be taken out.
- **Two people still have to act.** Whoever runs the server gives it an id that may write, and an owner of a team says yes for one space. On every server with such an id the owner is offered that yes, once Jira is on for the team under "In trial". Nothing goes by an update: it goes after that yes.
- **With an id that may only read nothing of it leaves the server,** for every team, whatever an owner says. That is how whoever runs the server holds it back. `brigade-server --check-jira` says which of the two the id is, and what follows.
- **A yes that was given waits then, and does not end.** By ADR 0159 the operator's line ended it. What is changed meanwhile goes once an id that may write is back, as it does after a pause, and as it always did where the account's role in a space was taken away. Home says to everybody in the team that changes wait, and an owner can take the yes back meanwhile.
- **The order of work items takes a right of its own beside the right to write,** `write:issue:jira-software`. With an id that lacks it the order alone stays as it is in Jira, and the check says so.
- All else that ADR 0159 says holds on.

## Alternatives considered

- **Keep the line, off where it is absent.** Lost: it says a second time what the rights of the id say. An owner of a team would read that it is off and could not see why, with an id that may write.
- **Keep the line, on where it is absent.** Lost: it would be one more way to say what an id that may only read says, and that one holds at Jira too.
- **End every yes where the id may only read.** Lost: an id that was made with a right too few, and put right an hour later, would have every owner on the server asked anew, and what was changed in that hour would never go.
- **Refuse a file that still has the line.** Lost: the server would not start, for a line that changes nothing.

## Evidence

Tests with a stand-in for Jira: a server whose file has no such line takes an owner's yes, and writes after it. The yes is refused where the id may only read, and after one that stands no request with a change is sent then. What waited goes once the id may write. A file with the line is read, whatever the line says, and the server notes it. The check tells an id that may only read, one that may write and one that lacks the right for the order apart.

At a made-up site of Jira's own, on 2027-01-02, with an id that has both rights and with the line still in the file, ten tries, each read in Jira's own history afterwards. An owner said yes for one space. A title and a description that were changed here were there within seconds, the text with its heading, its link, its list and its code. So were the label of a tag, a place in a list, and that nobody has a work item any more. Where two people had changed one title at the same moment, both stood side by side here, and Jira changed once somebody here had chosen. A description with a made-up password did not go, nor a tag that had no label there. Five new work items got their issue, once each, and the two that were not to go did not. Then another team took the space over: what it changed before its own yes did not go, what it changed after it did, and nothing of the first team's went again.

What an id that may only read does was tried with the stand-in alone. That the order takes a right of its own is read in Atlassian's description of its interface, and an id without it was not tried.

## Consequences

- Whoever gave the server an id that may write, against the page, now lets owners of teams use it. The changelog says so to them before the update.
- After a hold all that waited goes at once, of every team whose yes still stands, and Jira mails each change. The page for whoever runs the server says so, and that an owner of each team ends it instead.
- There is no switch for one team alone. An owner of that team says yes or does not, and takes it back.
- Another id is needed to change one's mind, because the rights of one cannot be changed later.

## References

- Work items 754, 837 and 838, decisions `754 079f0f71` and, on the yes that waits, `838 841576db`.
- ADRs 0159 and 0163.
- `server/crates/brigade-server/src/app/config.rs`, `server/crates/brigade-server/src/jira/check.rs`; [Jira, for whoever runs the server](../project-owner/server/jira.md#let-changes-go-to-jira); [Security, section 23](../security.md#23-the-board-in-a-browser).
