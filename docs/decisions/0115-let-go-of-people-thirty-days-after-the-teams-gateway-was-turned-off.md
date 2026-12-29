# 0115. Let go of people thirty days after the Teams gateway was turned off

- **Status:** Accepted
- **Date:** 2026-12-29
- **Supersedes:** none

## Context

The Microsoft Teams gateway keeps, of everybody who added its app, the ids to write to them, their name, their email address and their sign-in name, and of each Teams team its name and channels. `docs/security.md`, section 14, promised that a
person's row goes when Microsoft says that they took the app away. That word comes as a request to the gateway's endpoint. A server whose configuration does not name the gateway has no such endpoint, and writes to nobody either, so the
file stayed as it was for as long as nobody removed it (found by QA on 2026-12-29, work item 691).

The same file, `gateway/msteams.json`, holds the gateway's membership of each Brigade team with its credential. A gateway that joins again presents that credential, and so stays the member it was, and stays out of a team whose owner banned
it (`gateway/presence.rs`).

The owner's word of 2026-12-29 (decision `748 cc726447`): "As long as it does not impact a user's presence in Brigade (board, messaging, etc.), then Option 1 is fine. My concern is if someone is represented both in Slack and in Teams - as
unlikely as that may be for a team." Option 1 was that the server removes the file by itself once the gateway has been off for 30 days.

## Decision

When the Teams gateway has been out of the server's configuration for thirty days, the server removes from its file everything about people and Teams teams, and the rows of carried messages. The memberships stay. The day on which the
gateway was first seen to be off is written into the same file, and a start with the gateway on takes it out again. The server looks at each start and every hour, whether or not another gateway is on.

On a server with no gateway on, the same look lets go of the rows of carried messages of Slack and mail after their ninety days, as `docs/security.md` promises.

## Alternatives considered

- **Keep the file until the operator removes it, and say so.** No code, and nobody loses a chat. The owner turned it down: the details of people who left stay for as long as nobody thinks of a file.
- **Remove it at the first start without the gateway.** The shortest time. Turning the gateway off for a day, a mistake in the configuration, or going back to a server before 0.19.0 would cost everybody their chat, and each would add the
  app again. The owner turned it down as well.
- **Delete the whole file after thirty days.** It is what the question to the owner said. A gateway that came back would then join as somebody new: a team that banned it would have it again, the old member would stay behind on the roster, and
  messages that wait for it would never be carried. The memberships name no person, so keeping them takes nothing from what he chose.
- **Take the day from the file's time of change.** Nothing to write. A copy that is put back has the time of the copying, or an old one, as the tool that copied it likes.

## Evidence

From the code at 0e67ab40: `gateway/msteams.json` is opened in one place, when the Teams gateway is configured. The board, the messages and the members are in the log and in `boards/`; Slack's and mail's rows are in `gateway/state.json`, which
never has a row of Teams; a digest's subscriptions are in the project's own folder. The test
`a_person_on_slack_and_teams_loses_the_teams_chat_alone_when_that_gateway_has_been_off_for_thirty_days` (`server/crates/brigade-server/tests/msteams.rs`) holds it on the server that is shipped. No server was watched for thirty days: the test writes
an earlier day into the file.

## Consequences

An operator who turns the gateway on again after more than thirty days has every person and every Teams team add the app once more. The operator's page says so, and the server's log names the day in advance.

A copy of the data directory brings its own day with it: one that was made while the gateway was on starts the thirty days anew when it is put back, and one made while it was off goes on where it was. A day that is still to come, or that is older than the newest thing the
gateway wrote into the file, was written by a clock that was wrong and is not believed: the thirty days begin anew. A clock that runs far ahead at one look ends them early, and nothing in the file can tell. What a copy holds of people is not
touched while it lies there.

A gateway of another kind that keeps people by a provider's word needs the same look.

## References

Work items 748 and 691; `docs/security.md`, section 14; `docs/project-owner/server/gateways.md`, "Microsoft Teams"; `server/crates/brigade-server/src/gateway/off.rs`.
