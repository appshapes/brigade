# 0045. Section 2 of the security page speaks for every backend, with each one's own retention

- **Status:** Accepted
- **Date:** 2026-12-13
- **Deciders:** the owner (Rjae)
- **Supersedes:** none
- **Corrected:** 2026-12-13: the Evidence section said that all four tests ran green under a simulated clock;
  three did, and the feed test is driven by entry counts. It now says so.

## Context

`docs/security.md` section 2 says that whoever runs the backend can read everything, and how long the backend
keeps a message, in Supabase's words and with Supabase's measured figures. New teams start on a Brigade server
(ADR 0023), and section 20 bridged the gap with one sentence: the server's operator wherever the page says the
project's owner. A reader had to apply that in their head, and the page gave no retention for a server at all
(work item 536).

## Decision

Section 2 states its principle for whoever runs the backend and gives Supabase and a Brigade server as two
cases, each with who can read what and its own retention. The Supabase sentences keep their meaning and their
rulings. The server's case says that its retention rules are Supabase's three figures, that they do not reach
its disk (the log and the three snapshots keep what the rules let go, for as long as later writing, stops and
starts take to roll it away, and for good with `--log file`), and that it keeps principals, credential hashes,
teams and member labels with no time limit. Section 20's bridging sentence points at section 2's server case.

## Alternatives considered

- **Keep section 2 as Supabase's and describe the server in section 20 alone.** That is what the page did, and
  it left the server's retention unsaid and the reader to apply the bridging sentence in their head.
- **Leave the page as it was.** The owner was offered "Not in this set" and "Hibernate it" for work item 536 on
  2026-12-13 and chose "Team drafts, I rule once".

## Evidence

The draft's evidence table (`.brigade/review/536/draft.md`, in the team's folder) names each claim's source and
whether it was measured, read from code or assumed. On 2026-12-13 the server's tests ran green against its code:
under a simulated clock, `retention_lets_go_of_old_messages_and_long_closed_sessions` and
`a_request_is_judged_as_if_retention_had_already_swept` (`server/crates/brigade-core/tests/rules.rs`) and
`rows_older_than_ninety_days_are_let_go_of` (`server/crates/brigade-server/src/gateway/state.rs`); and, driven
by entry counts (a small roll size and a snapshot every few entries),
`the_feed_is_rolled_and_let_go_of_as_snapshots_cover_it` (`server/crates/brigade-server/tests/server.rs`).
Assumed and not measured: how long a message stays on a quiet server's disk; no server has been watched for a week.

## Consequences

- A member reading section 2 learns what holds for their own team's backend without reading section 20 first.
- The page now says plainly that deleting from a server's rules is not deleting from its disk, so an operator
  who must delete within a time limit knows that no command does it today. Changing that would be new work: a
  compaction of the log, or a time bound on snapshots and recordings.
- When a server's retention or the snapshot and roll defaults change, section 2 changes with them.

## References

Work item 536; the owner's ruling of 2026-12-13 recorded on it ("Approve as drafted"); ADR 0023;
`docs/security.md` sections 2 and 20.
