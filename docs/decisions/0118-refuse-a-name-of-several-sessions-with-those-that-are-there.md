# 0118. Refuse a name of several sessions with those that are there

- **Status:** Accepted
- **Date:** 2026-12-29
- **Supersedes:** ADR 0084, in part: of its Decision, that a refused name of several is answered "with each session by its five characters, its state and its member's label"

## Context

Somebody who writes from Slack, Microsoft Teams or by mail names a session by its name (ADR 0084). When several sessions
have the name and the gateway cannot tell which is meant, it sends nothing and answers with all of them.

A session that is started anew under its old name is a new row of the roster, and the ended one stays there, offline, for
days. So the answer named, in one long sentence, mostly sessions that nobody would write to, and under it stood the whole
team's list, which had those that are there a second time. The person had to find the one line that helps.

## Decision

- **Who gets a message does not change.** The rules of ADR 0084 on which name is refused stand as they are. This is about
  what the refusal says.
- The refusal lists the sessions of that name that are there now, the active before the idle and then the one seen last
  first, each once, as a row like those of the team's list. One that takes no messages comes last. Under them stands how to
  write to the first of them. The team's list does not stand under it as well.
- Sessions that are offline are neither counted nor listed where two or more are there.
- Where one is there and the name is refused because of one that is offline, the answer says that a session that is not
  there now has the name too, and lists the one that is.
- Where none that would be listed takes messages, none is listed: the answer says that, and the team's list follows.
- Where none is there, the answer says how many have the name and that none of them is there, and the team's list follows.
- A gateway that has the name is neither counted nor listed, because nobody can write to it. Where it is why the name is
  refused, the answer says so and lists the one session, whatever its state.
- The refusal of a member's label that is on several teams is drawn in the same way: that member's sessions, at most three
  of a team, each with its team. Offline ones are among them, because a label reaches an offline session too.

## Alternatives considered

- **Leave the offline ones out without a word, also where one of them is the reason.** Lost: with one session left in the
  list, the person would not see why their message was not sent to it.
- **List the offline ones after the others.** Lost: they are most of the rows, and to write to one is hardly ever meant. Its
  five characters still reach it.
- **Send to the only one that is there.** Lost in ADR 0084 already: the message can be meant for the offline one, another
  member's.

## Evidence

- The owner's team on 2026-12-27 (ADR 0084): nine names were on more than one session, each on one that ran and on one or
  two offline ones.
- `server/crates/brigade-gateway/tests/resolve.rs`, `notes_slack.rs`, `msteams.rs` and `notes_mail.rs` hold the sentences
  and the rows; a test of each gateway in `brigade-server` sends to a name of three sessions, one of them offline.

## Consequences

- The answer is as short as the choice is, and what it says to type works as it stands.
- Somebody who means an offline session among several that are there does not learn its five characters from the answer. The
  team's list that the gateways show has never had offline sessions either.
- The resolver hands the gateways the sessions and not one text, so each draws them in its own form.
- The gateways of a Supabase project still answer a label on several teams in one sentence. They take no names.

## References

Work item 736; ADR 0084; `shared_name` and `on_teams` in `server/crates/brigade-gateway/src/resolve.rs`;
[Write to people on email or Slack](../team-member/use/people-on-email-and-slack.md).
