# 0093. Show every sentence of a person's sessions on the page People

- **Status:** Accepted
- **Date:** 2026-12-27
- **Supersedes:** 0092 (in part: which sentences the server sends the app)

## Context

ADR 0092 shows a session's sentence on the work item it names, and sends the app no other. A member asked for more: the work items of a session, and the same for a person
(work item 676). Both are one thing seen from the other side, a person with their sessions. Some sentences name no open work item, "Cleaning up old pictures", and a member sees those too, with `brigade sessions`.

## Decision

- **On the page People a person's line says how many sessions they have on the roster now**, and opens to what each one says, the open work items it names as links, and how long ago
  it was written, the latest first. One without a sentence is counted and "says nothing".
- **Every sentence is shown there, also one that names no work item** (the owner's ruling, `676 3dfc811f`), to everybody the app lets in, those who run no session among them. So the server
  sends the app the sentence of every session of a person of the board, with whose it is and since when, and no name, id or state of a session.
- **A session that is nobody's is not there.** A gateway's sentence is not sent at all. That of an installation that waits for the owner to say whose it is, or of a person who was removed and whose
  computer is still in the team, is sent only while it names a work item in progress, and stands there with its label, as ADR 0092 has it.
- **On an open work item nothing changes** from ADR 0092.

## Alternatives considered

- **People with the sentences that name a work item alone**: the others would be left out and the count would have to say so.
- **A page of sessions**: a second list of people's work, with the sessions' names as its only new thing, which nothing else in the app speaks of.
- **"Active" and "idle"**: turned down in ADR 0092, and for the same reason.
- **Totals of what each person or session finished**: the board does not know who worked on what, only who wrote; the sum would be untrue.

## Evidence

The design lane's second look (work item 676): of the 86 work items made since December 1 and changed since December 20 that were in Doing, done or ended on 2026-12-27, 54 speak of QA or a code review in a comment and a QA session wrote on one of them, and 76 are
assigned to one person by a house rule. A sentence that names no number was counted on the roster of 2026-12-27, 23:25 UTC: 1 of 17.

## Consequences

Whoever writes a sentence writes for everybody who opens the board, whatever it names. `share_doing: false` is still the way out, and that member's sessions are counted and say nothing. The count of a
person's sessions is told to people without a session for the first time.

## References

Work items 676 and 682; [docs/security.md, sections 2 and 23](../security.md#23-the-board-in-a-browser);
[Know what teammates see about your session](../team-member/use/your-session-on-the-roster.md).
