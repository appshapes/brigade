# 0102. Carry what a person writes on Teams once, and tell them what became of it

- **Status:** Accepted
- **Date:** 2026-12-28
- **Supersedes:** 0098 in part (the gateway carries both ways now, and who a person is, is also asked while their message waits for an answer)

## Context

A person's message on Microsoft Teams now reaches a session (work item 687). Microsoft waits 25 seconds for the answer to a request. Its pages say that a
delivery that failed may be made again, and do not say when or how often. Slack says both, and its gateway answers a failure with an error so that Slack
comes again.

The chat with a bot has threads since 2026. A message can be posted into one, and a person can still write below everything, where nothing says which
message they mean. The owner ruled on 2026-12-28 that a guest of the directory may write too, whether or not they are in a Teams team.

## Decision

- What a person writes in the thread of a session's message goes to that session. A first line `to:` names another, and wins. What is written below the
  threads and names nobody goes to nobody: the person is told so, and which session wrote to them last.
- A message is carried once. When the gateway fails on it, the person is told that it was not sent, and the gateway is done with it: a delivery made again is
  not carried.
- Before a message is sent on, and before a session is shown, Microsoft has said within the last day that the chat is that person's. Where it has not, it is asked then,
  for three seconds at most. Without an answer nothing is sent, and the person is told.
- A message that went on gets an arrow. Which session got it is said in words where the person named it by a name or a member, and could mean another one.
- Whoever adds the app is greeted once, after Microsoft has said whose chat it is. Whoever had it added by an administrator is not written to until a session does, and
  the first message then says what Brigade is.
- Where a thread cannot be posted into, the text comes below, as a new message with a thread of its own.

## Alternatives considered

- **To answer a failure with an error and count on Microsoft to come again,** as with Slack. Lost: whether it does is not promised, and a person who was told nothing
  waits for an answer that never comes. To do both would send what the person was told is not sent.
- **To send what is written below the threads to the session that wrote last.** Lost: with two sessions writing, an answer goes to the wrong one, and nobody sees it.
- **To take the signed request as enough for who wrote.** Lost: it is signed for the bot and the directory, and the name and the chat in it are what the page on security promises
  that Microsoft was asked about.
- **To greet everybody.** Lost: an administrator who adds the app for a whole organization would have the bot write to all of it.

## Evidence

- Microsoft's pages on threads in a chat with a bot, on requests and on proactive messages, read on 2026-12-28: `docs/research/teams-gateway.md`, section 9.
- The request for the arrow is in the source of Microsoft's own kit and not on its pages.
- Each rule is held by a test against a stand-in for Microsoft, in `server/crates/brigade-server/src/gateway/msteams_in.rs`.

## Consequences

- A message that arrives while the server cannot reach Microsoft may be lost to the session, and the person may not be told: the answer to them takes the same way.
- After a stop of the server between a send and its note, a second delivery finds the message by its key and is not carried twice.
- Revisit the first rule when Teams has a way to say which message is answered below the threads that the gateway can rely on: a quoted answer names it.

## References

Work items 680, 681, 686 and 687; the plan, `.context/plans/teams-gateway.md`; [`docs/security.md`, section 14](../security.md#14-the-mail-and-slack-gateways).
