# 0092. Show what a session says of its work on the work item that it names

- **Status:** Accepted; superseded in part by 0093
- **Date:** 2026-12-27
- **Supersedes:** nothing

## Context

Somebody who runs no session reads the whole board in the app, and could not see there whether anybody is at a work item: it says "Doing" and who it is assigned to.
Every session can publish one sentence about its work with `brigade doing`, and most of them name a work item by its number. That sentence is on the roster, which
only sessions read. `docs/security.md` said so: it is seen by the active members, by whoever runs the backend and by whoever gets the join secret. A member asked to see
which sessions are at work, and on what (work item 676).

## Decision

- **An open work item in progress says what the sessions that name it say**, in quotes, with whose session it is, how long ago it was written and since when the work item is in its list.
  With no such session it says since when it is there, and which day it last changed when that is another. The people of the board's app read it, those who run no session among them
  (the owner's ruling, `676 97232cb9`).
- **Nobody declares anything.** A sentence belongs to a work item when it names its number, the work item is in progress and the session is on the roster now. A session's name,
  its state and what it wrote on the board decide nothing. The one that begins with the number is first, then the latest; one that names more than three open work items is last.
- **The server sends the app those sentences alone.** One that names no work in progress stays among the sessions. It goes with the session, with the work item's list and with the sentence.
- **The server keeps since when a session says its sentence**, in its own state. The protocol and the REST contract have no field for it and get none.

## Alternatives considered

- **What the board knows alone**, since when it is in Doing and its last change: true, and says nothing of whether anybody is at it. It is what is shown when no session names it.
- **A session declares its work item**, in a command or a field: a second thing to keep true, which every harness's package would have to ask for, and a change of the frozen protocol.
- **Only a session that has written on the work item**: it would leave out the sessions that test work, which write nothing there until they are done.
- **"Active" and "idle" beside the sentence**: a session that waits for a build is idle and at work, so the word says something untrue.
- **Every sentence to the app, for it to choose**: people would be sent what no page shows them.

## Evidence

The roster of this repository's team on 2026-12-27, 23:25 UTC, without the two gateways: 17 sessions had a sentence, 16 of them name at least one number of a work item, and 7 begin with it. That a new sentence reaches a waiting page within
a second is held by a test over HTTP (`a_page_that_waits_hears_what_a_session_says_of_the_work_in_progress`).

## Consequences

A number that is named in passing, "after 41", is shown on 41 while that is in progress; the words stand in quotes, so a reader sees it. A sentence is unverified text, there as on the roster, and
whoever writes one writes for people without a session too. A member who does not want that sets `share_doing` to `false`. What names a number is a rule of the server's own (`sayings.rs`): a version, a date or an amount is none.
A page of people with every sentence (work item 682) shows more than this decision allows, and has a ruling of its own.

## References

Work items 676 and 678; [docs/security.md, sections 2 and 23](../security.md#2-the-person-who-runs-the-backend-can-read-everything);
[Know what teammates see about your session](../team-member/use/your-session-on-the-roster.md).
