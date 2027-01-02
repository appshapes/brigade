# 0159. Write a space's changes to Jira after a yes of its own

- **Status:** Accepted; superseded in part by 0164
- **Date:** 2027-01-01
- **Supersedes:** none

## Context

A team's space of Jira is here and in step (ADRs 0148, 0150 and 0154), but only one way. Trello has the way back since ADR 0131: an owner says yes for each board. Whether Jira gets one too, and how it is turned on, was the owner's to say, because the security page said "It changes nothing in Jira."

Jira differs from Trello in four things that matter here:

- It mails whoever watches an issue, reported it or has it, at each change and each comment. Rules that somebody made there can start too.
- An issue goes from one status to another only by the steps that its company made. A step can be missing, can ask for a field, and can be refused by a rule that nobody can ask about before.
- A finished issue stays where it is. Nothing there is archived, so an end is a step like any other, and work that is opened again here is still finished there.
- What the server may do hangs on two things: the rights of its id, and the role of its account in the space.

## Decision

- **Each space has a yes of its own** (the owner's decision `754 079f0f71`), given in the app by an owner of the team, who reads first who reads it then and that Jira sends mail. A team that never says yes writes nothing in Jira. As for Trello, a pause and turning Jira off for the team have the yes wait: what is changed meanwhile goes once it goes on, unless an owner took the yes back first.
- **The operator turns it on for the server first,** with `write_back` in the part `jira` of the app's file. Without it the page says what it said before, and a yes from a time when it was on is over, because what is changed meanwhile would go there later and nobody could see that coming. It is there so that no release offers the yes before the second half is built too (work item 838): an owner is to be asked once, for all of it. The setting goes away then.
- **Four things go:** a move, an end, an opening again and a comment. Work that is opened again here goes back there once somebody puts it into a list for open work.
- **A move is one step or none.** Jira is asked which steps lead on from where the issue stands. Where none leads to the status that is wanted, the move stays here, and the work item says why. Brigade never goes by way of a third status: each one on the way could mail people and start rules.
- **A field that a step needs is never filled in by Brigade.** Where it can be filled in before, the move goes by itself once that is done. Where it is asked for during the step, somebody takes the step in Jira.
- **The owner chooses how work ends there:** one status for what is done here, and one for what is dropped, or none. Both are proposed. Where a type of work item has no such status, it stays as it is, and the work item says so.
- **What Jira did not take is tried again** when somebody changes that issue there, and with each reading of where all issues stand, which is once an hour and less often where the spaces are very large together. Jira's own words for it stand on the work item.
- **Three rights are asked for before the yes:** to comment on issues, to move them and to edit them. The first half needs no more than two. An owner is not to be asked again for the third.
- **A comment goes as plain words** until work item 838 gives texts their form. So nobody is mentioned in Jira by a comment that was written here.
- What ADR 0131 says holds here as well: no list is kept of what waits, the issue is read before and after it is written, what went is remembered as numbers, and a comment begins with whose it is.

## Alternatives considered

- **The yes with "Bring it here".** Turned down by the owner: whoever wants to look at their space here would have agreed to publish what the team writes.
- **Jira stays one way.** Turned down by the owner.
- **Several steps one after the other.** Lost: each would be a change of its own that Jira mails, in a status that nobody chose.
- **Send the resolution that Jira asks for.** Lost: which one is true is for a person to say.

## Evidence

2027-01-01, at a made-up site of Jira: which steps Jira tells of, with their fields, and the rights that an account has in a space by its role.

Against a stand-in that answers as Jira was seen to: each change goes once, in order, after a break and where an answer was lost; a step that is refused stays here with Jira's words; what waits for a right goes once it is there; an issue that only some may read gets nothing.

**Not seen yet:** a write at the real Jira. It needs an id that may write. What Jira does with the form of a comment is known only then.

## Consequences

- The operator's id has to be one that may write, which needs a new id and secret: the rights of one cannot be changed later.
- Jira's history and its mails name Brigade's account for everything.
- What went stays there: the yes can be taken back, and what was read or mailed cannot.
- A comment shows the signs of Markdown in Jira until work item 838.
- We would look at it again if teams said that the mails are too many: one comment for several is a thing that could be built.

## References

- Work items 754, 837 and 838, decision `754 079f0f71`; `.context/plans/jira-sync.md`, sections 6 and 10.3.
- ADRs 0131, 0148, 0150 and 0154.
- `server/crates/brigade-connect/src/back.rs`, `server/crates/brigade-connect/src/jira/writes.rs`, `server/crates/brigade-server/src/app/follower.rs`; [Security, section 23](../security.md#23-the-board-in-a-browser).
