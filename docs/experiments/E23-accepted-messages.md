# E23. Is a message that Brigade accepted ever lost, on a Brigade server? (work item 726)

Date: 2026-12-28. Host: macOS 26.6.1 on arm64, one machine. The published binaries of plugin 0.72.0 and server 0.18.0, and
Claude Code 2.1.358 on the operator's own account. The team, its members and its server were made for each run.

**Result: a cut loses nothing. The network cut, the server killed and the receiver killed: 3 messages accepted and 3 read
each time, none twice. Accepted messages are still lost in four other cases: more than about 46 of them during one turn;
those that wait in Claude Code's queue when the session is killed; a session whose `crossSessionInbound` is at `hold` or `refuse` on the command line; and a session that is off for more than
7 days.**

**After work item 730 (ADR 0103) the first three of the four lose nothing: section 8.** Sections 2 to 7 are the state before it.

## 1. The method

`scripts/experiments/E23-accepted-messages/sitting.py` starts one real Claude Code session in tmux and four made-up members
who send to it through the real hooks. The live session reaches the server through a relay that can be cut while the
senders still reach it. Each message carries a marker of its own. It counts as **read** when its marker stands in the
session's transcript in a line that goes to the model, and as read twice when it stands in two such lines. No answer of the
model decides anything.

`retention.py` beside it runs no model. Made-up sessions with an inbox of their own go off, and the released server is
stopped and started on the same data with its wall clock moved ahead (`clock.c`, macOS alone).

What could have made a cut look green: while the relay was cut, the driver looked after 45 seconds and found none of the
three messages read. The same count finds the 14 of section 3 missing.

## 2. The three cuts

| What was cut | Runs | Accepted in each | Read | Read twice |
| --- | --- | --- | --- | --- |
| The receiver's network, for 45 seconds | 4 | 3 | 3 | 0 |
| The receiver's network, and the server killed (`-9`) and started on the same data | 2 | 3 | 3 | 0 |
| The receiver killed (`-9`), and the same session resumed | 3 | 3 | 3 | 0 |

The first run of each did not count what was read twice; the runs after it did, but for the receiver's second, whose
transcript was read by hand.

## 3. Sixty messages during one turn

60 messages were accepted in 1.1 seconds while the session was in one turn. In each of three runs 46 were read and 14 never.

- Brigade acknowledged all 60: about 40 it handed over at once, the rest 81 seconds later, in the same turn, because of its own
  rate limit. So none of the 14 comes later.
- Claude Code keeps 50 waiting and drops the rest. Four of the 50 places went to Brigade's own notices, "1 message from
  checkout held back for rate limiting".
- The receiving user sees one line for all 14: "Dropped a peer message from @checkout (unknown): this session has too many
  undelivered peer messages queued." On 2.1.261, in September, neither side was told. The model and the senders still are not.

## 4. Messages that wait when the turn is cut short

5 messages were accepted during one turn. 8 seconds later all 5 stood in Claude Code's queue, none had been read, and Brigade
had acknowledged them. Then the turn was cut short. Three runs of each, on the same day.

| How the turn ended | Accepted in each | Read | Read twice |
| --- | --- | --- | --- |
| Escape | 5 | 5 | 0 |
| The session killed (`-9`), and the same session resumed and prompted once more | 5 | 0 | 0 |

The receiver of section 2 was killed **before** the messages were sent, so they waited on the server and came. Here they had
left it. The queue is Claude Code's own and does not outlive its process.

## 5. `crossSessionInbound` at hold and at refuse

One run of each, in a new session, with one message.

| Where it stands | Value | What the sender reads | What the receiving user sees | Read after a resume without the setting |
| --- | --- | --- | --- | --- |
| `--settings` on the command line | `hold` | accepted; `inbound accept` | "Held peer message" | no |
| `--settings` on the command line | `refuse` | accepted; `inbound accept` | nothing | no |
| the project's `.claude/settings.local.json` | `hold` | accepted; "the recipient refuses team messages; this one waits, unread, while it does" | nothing when the message came | yes |
| the project's `.claude/settings.local.json` | `refuse` | the same | nothing when the message came | yes |

Brigade reads the project's file and leaves the message on the server. It cannot see the command line, so it acknowledges the
message, and Claude Code holds or drops it, as [docs/security.md](../security.md) says in section 6.

## 6. A session that is off

| Off for | The message was accepted | The session comes back as | Read |
| --- | --- | --- | --- |
| 3 days | 3 days before | the same | yes |
| 6 days 20 hours | 6 days 20 hours before | the same | yes |
| 6 days 20 hours | 20 hours before | the same | yes |
| 7 days 1 hour | 25 hours before | another | no |
| 8 days | 8 days before | another | no |
| 8 days | 2 days before | another | no |

The same in four runs, two of them on server 0.17.0 with plugin 0.71.0. The 7 days count from when the session went off and
not from the message. The sender hears nothing; only another message to that session is refused, with `not_found`.

A message that a session **held** for 8 days is gone from the server too. `brigade inbox` says so, and
`brigade inbox release` still answers "released 1 message … the watcher delivers them within a few seconds".

## 7. Limits

- One Mac and a relay on loopback, never two machines or a real network. Linux and Windows were not run.
- Supabase was not run with this release; the other harnesses, a headless session and managed settings not at all.
- The turn of sections 3 and 4 was 90 seconds long, and what waited in section 4 was 5 messages. How often a real session gets 46 messages in one turn was not measured.
- In section 6 the server's clock was moved and the machines' were not, and no Claude Code session was in it.

## 8. The same after work item 730

Date: 2026-12-28, the same Mac and Claude Code 2.1.358, server 0.18.0 with work item 719. Brigade was built from the branch of
work item 730: it acknowledges a message when the session's transcript shows that the model was given it (ADR 0103). One run of each.

| What happened | Accepted | Read | Read twice | Before |
| --- | --- | --- | --- | --- |
| 60 messages during one turn | 60 | 60 | 0 | 46 of 60 |
| 5 waited in Claude Code's queue, and the session was killed and resumed | 5 | 5 | 0 | 0 of 5 |
| 5 waited, and the turn was ended by Escape | 5 | 5 | 0 | 5 of 5 |
| The receiver's network cut for 45 seconds | 3 | 3 | 0 | 3 of 3 |
| The network cut, and the server killed and started on the same data | 3 | 3 | 0 | 3 of 3 |
| The receiver killed, and the same session resumed | 3 | 3 | 0 | 3 of 3 |
| `/clear` typed while 3 waited | 3 | 3 | 0 | 3 of 3 |
| `/compact` typed while 3 waited | 3 | 3 | 0 | 3 of 3 |

With `crossSessionInbound` on the command line, one message each:

| Value | Read while it was set | The roster says it | Read after a resume without the setting |
| --- | --- | --- | --- |
| `hold` | no | `hold`, 1 second after the message | yes |
| `refuse` | no | `refuse`, 10 seconds after the message | yes |

From the project's file both stay as in section 5. The sender of that one message still reads `accepted` alone.

A headless session that keeps no transcript (`-p --no-session-persistence`) had 2 messages acknowledged between 5 and 25
seconds after they were handed over, as "no record; the hand-over counts". Whether its model used them was not looked at.

The parts `/clear`, `/compact` and the session without a transcript are not in the script: they were run from a copy of it.
