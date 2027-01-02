# 0157. Do not read a space of Jira once the server lost how

- **Status:** Accepted
- **Date:** 2027-01-01
- **Supersedes:** none

## Context

An owner who brings a space of Jira settles how it is read: whether its versions or its epics are the releases, and which statuses mean that work was dropped. The server keeps that with the space.

An operator can go back to the release before. 0.77.0 does not know a space of Jira. It starts on the directory once the part `jira` is out of the app's file, keeps every work item, and writes the state down without what it does not know. After the next update 0.78.0 read the space in the way that it takes when nobody chose. With nobody pressing anything an epic came as a new release and work moved into it, dropped work came as finished, and finished work was closed.

## Decision

- **A space of which the server does not know any more how it is read, is not read.** Everything on the board stays as it is, also in a pause and through every start. That it is missing can be told exactly, because whoever brings a space always says it, also when all of it is the usual.
- **The owner lets go of the space and brings it again.** They make the choices once more in the look they know, also where each list goes. Its work is recognised, so nothing comes twice, and who is who is still known. A new code alone does not bring it back.
- **The server does not guess.** It works the state out when it reads the space, and writes no new word into what it keeps, so that the releases before still start on the directory.

## Alternatives considered

- **Find the choices again from what is on the board.** The releases there say whether they are versions or epics. Which statuses the owner had named as dropped cannot be told for certain, and a wrong guess is the fault itself.
- **Have the owner settle it again without letting go.** It saves one press in a case that needs an operator to go back with Jira turned on. It would need a second way through the look and the press that brings a space.
- **Tell operators alone,** as the pages of 0.78.0 do. Whoever does not read them finds a changed board.

## Evidence

With the released 0.77.0 on 2027-01-01, on a made-up space and beside a control without it: 0.78.0 changed the board within a minute, and the control changed nothing. With this change the board stood still, and after the owner had let go of the space and brought it again, every work item had its number, list, tags, state and releases as before. The directory that 0.77.0 left is kept in `server/testdata/way-lost-0.77.0`, and a test starts on it.

## Consequences

A team's owner has to press twice after their operator went back and forward. Until then nothing comes from Jira, and the page and a line over every page say so to them.

A later choice that the server keeps with a space is lost in the same way by going back to a release that does not know it. It needs a look of its own then: this rule sees only that all of it is gone.

A whole Trello workspace that a team follows loses that it is followed as a whole. No work item changes by that, so nothing is done about it here.

## References

- Work items 754 and 895; the decision of the session that leads, of 2027-01-01.
- [ADR 0154](0154-wait-for-an-owner-once-a-space-of-jira-could-not-be-opened.md), for a space that Brigade cannot open.
- `has_lost_its_way` in `server/crates/brigade-core/src/connections.rs`; [Update it](../project-owner/server/keep-the-server.md#update-it).
