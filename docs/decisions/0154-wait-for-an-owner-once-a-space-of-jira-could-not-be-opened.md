# 0154. Wait for an owner once a space of Jira could not be opened

- **Status:** Accepted
- **Date:** 2027-01-01
- **Supersedes:** none

## Context

A Brigade server follows a team's space of Jira: it asks each minute what was changed there (work item 835). Now and then it cannot open the space any more. Somebody took Brigade out of it, made it private, deleted it or put it into the archive.
By Atlassian's pages Jira gives one answer for a space that is not there and for one that the account may not open, and does not say which it is. Later the space can be open again.

A Trello board that was closed goes on by itself once it is opened again, because Trello says that it was closed and nothing else. Jira says no such thing.
And a server has one account at Jira for all its teams, so that the account can open a space does not show whose it is. That is what the code is for ([ADR 0148](0148-let-brigade-into-a-space-of-jira-by-a-code-in-its-description.md)).

## Decision

- **Once Brigade could not open a space, nothing more comes from it before an owner of the team brings it back with a new code.** That holds also when Brigade can open it again, also in a pause, also for a space that was on its way, and also for finished work that was being brought.
- **Only a code that was given after the break counts.** When the server sees the break, it drops the code that the team had for that space, and what was found by it, also for a space that nobody has brought yet. The server holds this, and not the page alone.
- **What changed there meanwhile comes then.** Everything that is here stays, and can be worked on.
- **When Jira does not answer, asks to wait or does not let the account in at all, that is no break.** The space goes on by itself.

## Alternatives considered

- **Go on by itself once the space can be opened again,** as for a Trello board that was closed. Lost: whoever closed the space may have meant it, and the space can have gone to other people meanwhile. The team would read what nobody gave it.
- **Let an owner press without a code.** Lost: a team would get the space back on its own word, which is what the code is there to prevent.
- **Take the code from before, when it still stands in the description.** Lost: people leave it there. It shows that the space was the team's, and not that it still is.
- **Tell a space in the archive or in the bin from one that was closed to Brigade.** Lost: Jira has a search for the two, marked as experimental, and the answer would change nothing of the above.

## Evidence

None at a real Jira. That a space waits while it is followed, in a pause, on its way and while finished work is brought, that a code from before does not count, and that a silent Jira is no break, is held by tests against a stand-in.

## Consequences

- An owner has one more step after a change of rights in Jira that nobody meant, and somebody has to put a code into the space once more.
- The server sees a break when it asks, which is once a minute. What closes and opens again between two questions, while Jira is turned off for the team or while the server is down, it does not see, and the space goes on.
- We would look at it again if Jira told an account why it cannot open a space, and when it was let in anew.

## References

- Work items 754, 834 and 835; `.context/plans/jira-sync.md`, sections 5 and 10.2.
- ADRs 0148 and 0150.
- `may_be_read` in `server/crates/brigade-server/src/app/follower.rs`, `take_again` in `server/crates/brigade-core/src/connections.rs`; [Security, section 23](../security.md#23-the-board-in-a-browser); [A space from Jira](../team-admin/configure/features-in-trial.md#a-space-from-jira).
