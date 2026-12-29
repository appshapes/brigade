# 0084. Let a person write to a session by its name

- **Status:** Accepted; superseded in part by 0118
- **Date:** 2026-12-27
- **Supersedes:** none

## Context

Somebody without a session writes to one through the team's Slack or mail gateway, and names it: by its id, by the five
characters that end it, or by its member's label or principal reference. The gateway's code said "A session's name is never
an address", for the reason `brigade send` gives: an id is the backend's to assign, and a name is whatever its owner typed,
so any member can copy one.

The owner, on 2026-12-27 (work item 635): "I want to be able to send to a session **by name**, rather than by short-id, from
Slack." A person in Slack sees the roster only when they ask for it, and the names are what they know the sessions by.

A name does not stay with one session. A session that is started anew under its old name is a new row of the roster, and
the ended one stays there, offline, until the backend drops it.

## Decision

- The gateways of a Brigade server take a session's name where they take an address: the `to:` line of a Slack message or a
  mail, and `/brigade send`. It is the whole name, in any case. In the command a name with a space stands in quotes,
  straight or curly, and any address may stand in quotes in all three.
- A name is looked for last: after the id in full, the characters that end it, a member's label and the start of a principal
  reference. What finds something there never reaches the names, also when it is refused. What stands in quotes goes
  through all of these without them before a name is looked for.
- One session of the name is the one, whatever its state.
- Of several sessions that are all one member's, the one that is not offline is meant, when there is exactly one.
- Every other name of several is refused, with each session by its five characters, its state and its member's label. That
  holds for any name that two members' sessions carry, also when one of them is offline, and for a name on two teams.
- Text with the form of another address is no name, whatever dots, quotes or brackets stand around it: five or more
  characters that are all hexadecimal digits or hyphens (an id, its tail, the start of a principal reference), and text with
  an email address in it (most labels). A Slack thread and a mail remember
  their session by its id, and people keep the five characters and the label they wrote to. Once that session or that member
  has left the roster, somebody who took one of those as a name would otherwise get what is written to it; and so they would
  when a person misses an address that is there by a dot.
- A gateway is never reached by its name.
- In Slack the person is always told which session a name reached, and whose it is. A mail that was sent on stays without an
  answer, as it is for a label.
- `brigade send` in a session takes no name, and the gateways of a Supabase project take none (ADR 0023).

## Alternatives considered

- **Leave a name no address.** Lost to the owner's ask.
- **Refuse every name that two sessions carry.** The rule first written down. Lost to the count below: it refused the names
  that are in use.
- **Pick the best session of the name, as for a label.** Lost: another member who takes the name and is active would
  get what was meant for a session that is offline, and two sessions that both run would be guessed between.
- **Count only the sessions that are not offline.** Lost for the same reason: the session that is offline is what shows that
  the name was another's.
- **Accept a part of a name.** Lost: it is a guess, and a new session could change what it finds.

## Evidence

- The owner's team on 2026-12-27, from `brigade sessions --all --json`: 34 sessions, 17 of them offline. Nine names were on
  more than one session, each on exactly one that ran and on one or two offline ones of the same member. No name was on
  sessions of two members.
- `server/crates/brigade-gateway/tests/resolve.rs` holds the rules of the decision, among them a member who names sessions
  after every address of another's, in quotes and without, while that session is on the roster and after it has left.

## Consequences

- A person can write what they see. The answer in Slack is what shows a wrong pick.
- When a session has left the roster, its name is free, and another member's session that takes it gets what is written to it.
  `docs/security.md`, section 14, says so.
- A label that is no email address is free text like a name, and is free in the same way once its member has left the roster.
- While one of a server's teams has no working gateway, its sessions are not weighed, so a name that is also on that team
  reaches the other team's session. Every answer in Slack says then that some sessions could not be reached.
- Somebody who forgets the quotes around a name with a space writes to the session named by its first word, if there is one.
  The answer to the command says which it was.
- A session whose name is only digits, hyphens and the letters a to f, five characters or more, is written to by its five
  characters.
- The server's gateways and those of a Supabase project now read a `to:` line differently.
- We would look at this again if a team's members came to share names often, so that refusals became common.

## References

Work item 635; ADR 0023; `docs/security.md`, section 14; `by_name` in `server/crates/brigade-gateway/src/resolve.rs`.
