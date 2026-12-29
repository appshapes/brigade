# 0108. Send nothing to a session that nobody else in a Teams channel sees

- **Status:** Accepted
- **Date:** 2026-12-29
- **Supersedes:** ADR 0107, in part: in its Decision, that a message which neither mentions the bot nor stands in a session's thread is always dropped (one that is only `/sessions` or `/help` is answered, though it does not mention the bot)

## Context

Microsoft Teams lists the commands of an app after a `/` in a channel (work item 689). For that the app has to say that it takes messages that nobody else in the channel sees. Teams then lets a
person write anything to the bot so, and not a command alone. Such a message is gone after a day, takes no reply and no reaction, and has no thread.

## Decision

- `/sessions` and `/help` are answered to whoever wrote them, alone, with their own words above the answer. Who they are is asked of Microsoft first, as for a message to a session: somebody who may not write to a session
  does not get the list either.
- Anything else that is written to the bot so goes to no session, in a session's thread neither. The person is told why, alone, and where they can write instead: in the channel with a mention, or in their own chat with the bot.
- There is no `/send`.
- Teams makes a command of the word only once it has shown its list. Sent before that, `/sessions` or `/help` is an ordinary message that everybody sees. Where that one word is the whole message, it is answered as the command, in the thread of the message, to its writer alone; where Teams does not take such an answer, there is none.
  With anything more in it, it is dropped, and nobody is asked about it.
  It is the one message that is answered though it neither mentions the bot nor stands in a session's thread; in a shared channel it is dropped as every other is, and in one whose kind Microsoft has not said its writer reads that alone, as after a mention.

## Alternatives considered

- **To send it on, and post the session's answer in the open.** Lost: the person wrote where nobody else reads, and an answer often repeats the question.
- **To send it on, and answer the person alone.** Lost: such an answer takes no reply, is gone after a day, and Teams was seen to leave one of them out. A conversation needs a thread.
- **To send it on, and answer in the person's chat with the bot.** Lost: not everybody in a channel has that chat, and the answer would stand far from the question. Who has it can write there from the start.
- **To drop it in silence.** Lost: the person would wait for an answer.
- **To drop a command that went out as an ordinary message,** as every message that does not mention the bot. Lost: seen in Teams on 2026-12-29, the person meant the command and got silence. The two words say nothing about anybody, and the answer shows the others nothing.

## Consequences

- A team whose app is an older file has no commands. A message that mentions the bot with the word `sessions` works there as before, and its answer is seen by the writer alone.
- Revisit when Teams lets a person reply to a message that only they see.

## References

Work items 681 (the plan) and 689, with the owner's ruling `2478889b` on the typed command; [ADR 0107](0107-serve-a-teams-channel-by-its-kind-and-drop-what-is-not-for-a-session.md); the plan, `.context/plans/teams-gateway.md`;
`docs/research/teams-gateway.md`, section 4.
