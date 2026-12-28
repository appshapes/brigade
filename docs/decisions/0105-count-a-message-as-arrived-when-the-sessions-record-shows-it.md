# 0105. Count a message as arrived when the session's record shows it

- **Status:** Accepted
- **Date:** 2026-12-28
- **Supersedes:** none

## Context

Brigade acknowledged a message as soon as Claude Code's inbox socket had taken it. An acknowledged message is never
delivered again. Between the socket and the model three things lose it, and nobody is told (work item 726, report E23):
of 60 messages in one turn 14 were dropped, because Claude Code keeps 50 waiting; a session that was killed took all five
that waited with it; and with `crossSessionInbound` at `hold` or `refuse` on the command line, where Brigade cannot read
it, no message was read. The socket sends nothing back, so its answer cannot tell these apart from a delivery.

Requirement R3 says that a message that was accepted is not lost. The owner decided on 2026-12-28 that a message counts
as arrived only once it stands in the receiving session's own record (decision `Brigade R3 b411c043`).

Claude Code writes that record, the transcript, line by line. Its hooks name the file, and Brigade's watcher already reads
the model and the context from it. It has a line for a message that enters the queue, for one that is held, and for one that
is given to the model, each with the message's text and so with Brigade's id. For one that is dropped or refused it has
no line with an id.

## Decision

- **In Claude Code, a message is acknowledged when the transcript shows that the model was given it**, in a queued
  attachment or in a turn of the user. Until then it is Brigade's to bring, and it is not remembered as delivered.
- **At most 30 messages are with Claude Code at a time.** The rest of a burst waits in the watcher, in order.
- **One of which the record says nothing for ten seconds, while it grows, is handed over again**: after 15 seconds more when
  others wait in Claude Code's queue, which means that it was dropped for want of room; else after 1, 2, 5 and then 10
  minutes, because Claude Code takes nothing. One message goes to one process four times at most, until another one shows
  that messages are taken again; meanwhile it stands in nobody's way. One that is held is not handed over again.
- **While the record does not grow, nothing is handed over a second time.** A Claude Code that is suspended or hangs takes
  every post without a word and reads them all when it goes on.
- **A line about a message counts only when it is younger than the hand-over.** The record of a session that was killed and
  runs again still says that the message waits, in a queue that is gone. That the model was given it counts whenever it was.
- **What Claude Code does is shown.** While it holds or takes nothing, the session's inbound policy on the roster is `hold`
  or `refuse`, so senders read that their message waits, and the session's user gets one line.
- **An answer of the board goes the same way**, and its frame's id names the ask as well as the answer, because one answer
  can be to two asks and the record tells them apart by the id alone.
- **What is with Claude Code is kept in a file**, written before each post, by the message's id and the process it goes to.
  A watcher that is replaced hands nothing over twice; another process begins with none, and the server delivers what was not acknowledged.
- **The prompt hook's poll does nothing in such a session**, because what is unacknowledged may be with Claude Code.
- **A session that keeps no transcript** is treated as before: the hand-over counts, ten seconds after its model was first
  seen at work without one.
- **A sender who is refused because too many wait** reads how many, that nothing is lost, and when to send again.
- **Only ids of Brigade's own messages are looked for**, and nothing of the transcript leaves the machine but what left it
  before.
- **The other four harnesses stay as they are here.** Codex CLI and Antigravity CLI keep what waits and give it to the
  model after a resume. Muse Code and Grok Build can lose it when a session is killed; that is work item 733.

The protocol does not change. It says that an acknowledgement means at least that the frame was written to the socket, and
this one says more.

## Alternatives considered

- **Hand over fewer messages and acknowledge as before.** Lost: it closes the first of the three ways alone.
- **Hand over the next message only when the one before was read.** Lost: Claude Code gives everything that waits to the
  model at once; one at a time would make a turn of each.
- **Acknowledge when the message is in Claude Code's queue.** Lost: the queue is in memory and dies with the process.
- **Read the managed settings and the process's arguments for `crossSessionInbound`.** Lost: arguments can hold a prompt,
  and it closes only the third way. The record shows what Claude Code does, wherever it was told to.
- **Have the model confirm each message.** Lost: a model that forgets would be given it again.
- **Leave the limits of 15 and 60 unacknowledged messages out of a long turn.** Lost: they bound what a hostile member can
  pile up at a session, and the sender is told.

## Evidence

E23, sections 3 to 5 for the state before and section 8 for the state after: real sessions of Claude Code 2.1.358 against a
Brigade server on macOS arm64, 2026-12-28.

## Consequences

- A sender's messages stay unacknowledged for as long as the receiver's turn lasts. The 16th from one sender in one long
  turn, and the 61st in all, are refused where they went through before.
- The first message to a session that holds or refuses out of Brigade's sight is still answered with `accepted` alone,
  because nobody knows more yet; from about ten seconds later on, senders read that it waits.
- Brigade now rests on four forms of line in Claude Code's transcript. When a later version changes them, messages come up
  to four times and stay on the server, and the roster says `refuse`; none is lost. The experiment's script shows it, and
  is run again when Claude Code changes how it treats a peer's message.
- A second copy is still possible where Claude Code writes something, and then does not come to its inbox for more than ten
  seconds. It was not seen.
- A Claude Code that is suspended or hangs while a message comes is shown as `refuse` until it goes on, because from outside
  the two look the same. The line for its user says that a setting may be the cause.
- A watcher that is killed after it wrote a message down and before it posted it leaves that message to wait until something
  happens in the session. It is posted then.
- While a message is with Claude Code, the watcher reads what was added to the transcript once a second.

## References

Work items 726, 730 and 733; decision `Brigade R3 b411c043`; [E23](../experiments/E23-accepted-messages.md);
[docs/security.md](../security.md), sections 2, 4 and 6; `internal/harness/inbound/handover.go`,
`internal/harness/transcript/marks.go`, `internal/harness/watch/record.go`.
