# E24. Are the messages that wait in a killed Muse Code or Grok Build session read after it is resumed? (work item 733)

Date: 2026-12-28. The live runs were made by a teammate's session on the teammate's own accounts and Mac (arm64), by a walk
written for them. Each used a home of its own and a team in a folder, with no server. Each build was made from its commit.

**Result for Muse Code 1.5.5: with ADR 0106 all 17 messages were read once. With 0.72.0 three of them were lost, and six
came three times. A `/clear` lost all three that waited with 0.72.0, and none with ADR 0106.**

**Result for Grok Build 1.0.121: with ADR 0106 all 13 messages were read once. With 0.72.0 the eight that waited at a kill
were lost, in two runs.**

## 1. The method

One live session is asked to arm its monitor. A made-up session of the same member, in which no model runs, sends to it. Each
message carries a mark of its own, and the host's own record says how often it was put before the model: in Muse Code the
lines `inbox_item_drained` of `session.jsonl`, in Grok Build the lines `tool_result` of `chat_history.jsonl`. No answer of the
model decides anything.

- **Part A, a busy session.** One message is read. Five come while a long command runs, and the process is killed (`-9`). Two
  come while it is dead. It is resumed, prompted once and gets one more. Then three wait at a kill, and it is resumed at
  once. Then it is killed and resumed with nothing waiting, and gets a last one.
- **Part B, a monitor that ended.** The monitor's command is ended, three messages come, the process is killed, one more comes, and it
  is resumed. The three are in Brigade's file and nowhere in Muse's journal.

`scripts/experiments/E24-waiting-after-a-kill/sitting.py` runs both, part B for Muse Code alone, and with `--case` the two forms of section 3.

## 2. Muse Code 1.5.5

Model `muse-spark-1.3`, with `--yolo`. The numbers say how often each message was read.

| Messages | 0.72.0 | ADR 0106, first try | ADR 0106 |
| --- | --- | --- | --- |
| Read before the first kill (1) | 1 | 1 | 1 |
| Waiting at the first kill (5) | 1 each | **2 each** | 1 each |
| Sent while the session was dead (2) | **3 each** | 1 each | 1 each |
| Sent after the resume (1) | **3** | 1 | 1 |
| Waiting at the second kill, resumed at once (3) | **3 each** | **2 each** | 1 each |
| Sent after the last resume (1) | 1 | 1 | 1 |
| Part B, only in Brigade's file at the kill (3) | **0 each** | 1 each | 1 each |
| Part B, sent while the session was dead (1) | 1 | 1 | 1 |

Part A ran twice with 0.72.0, with the same numbers. Everything else ran once. The session of the team stayed the same after every resume.

- **Muse's own queue outlives the kill.** What the monitor had printed was queued in Muse's journal before the kill, and Muse
  gave it to the model after the resume, before the monitor ran again. We had taken the queue to end with the process, and
  nobody had measured it. So the first try carried a second copy of eight messages. Since then a message that waits whole in the queue
  of the resumed conversation is not carried over.
- **The loss is what the monitor had not printed.** In part B with 0.72.0 the three were in the file of the watcher that was
  killed, the fourth in the newest one, and Muse's journal has no line of the three. With ADR 0106 the watcher's log says that it carried
  three over, and the monitor printed the four some seconds later.
- **0.72.0 also repeats.** After each resume the monitor printed the newest file from its start. That ends too, because a new
  watcher begins a file of its own.

## 3. A `/clear` in Muse Code while messages wait

Three messages waited in Muse's queue at a `/clear`, and the first conversation was resumed later. One run of each. The second
try of ADR 0106 (commit `d73afaff`) had passed the walk of section 2 again, 17 of 17.

| | 0.72.0, no kill: Esc and `/clear` during a long command | Second try, the same | Second try: killed, resumed, `/clear` before any prompt |
| --- | --- | --- | --- |
| Read in the new conversation (3) | **0 each** | **0 each** | **0 each** |
| Read after the first conversation was resumed (3) | **0 each** | **0 each** | **0 each** |
| The session for its team after the `/clear` | another one | another one | another one |

So the loss is an old one, and it needs no kill.

- **Muse discards its queue at a `/clear`** and never gives it. The journal of the first conversation gets one line for each
  item, `inbox_delivery_anomaly` with the reason `discarded_by_session_switch`. Its `item_id` is not the id of the line that put
  the item there.
- The messages were still in Brigade's file. Brigade took them for waiting, so it carried nothing.

- **The new conversation's journal names the one before it**, in its one `session.started` line (`previous_session_stream`), in each
  of four `/clear`s. That line stands there before Muse runs the start hook at the first prompt.

**With the mend, nothing was lost and nothing came twice.** One run of each case on the last commit, `0c5f9f0c`:

| Case | Accepted | Read once | Lost | Read twice |
| --- | --- | --- | --- | --- |
| The walk of section 2 | 17 | 17 | 0 | 0 |
| `/clear`, no kill | 6 | 6 | 0 | 0 |
| Killed, resumed, `/clear` before any prompt | 6 | 6 | 0 | 0 |

- In both `/clear`s Muse discarded its queue (24 and 25 lines). The three that waited were read once each in the new conversation, and not
  again after the return to the first one. The other three are one sent before, one in the new conversation and one after the return.
- The session for its team stayed the same after each kill, after the `/clear` and after the return.
- In a session that runs, the first conversation's monitor and its watcher were both gone about three seconds after the `/clear`.
- An earlier commit, `8d07c4cc`, had passed both `/clear` cases as well.

Seen beside it, with 0.72.0 too: the monitor's command `brigade inbox follow` can outlive a Muse Code that was killed, while no
message comes. It loses nothing.

## 4. Grok Build

Model `grok-4.7`, with `--no-leader --always-approve`, part A. The numbers say how often each message was read.

| Messages | 0.72.0, Grok 1.0.116 | 0.72.0, Grok 1.0.121 | ADR 0106, Grok 1.0.121 |
| --- | --- | --- | --- |
| Read before the first kill (1) | 1 | 1 | 1 |
| Waiting at the first kill (5) | **0 each** | **0 each** | 1 each |
| Sent while the session was dead (2) | 1 each | 1 each | 1 each |
| Sent after the resume (1) | 1 | 1 | 1 |
| Waiting at the second kill, resumed at once (3) | **0 each** | **0 each** | 1 each |
| Sent after the last resume (1) | 1 | 1 | 1 |

Each column is one run. Grok Build updated itself after the first, so 0.72.0 ran once more. The session of the team stayed the
same after every resume. With 0.72.0 the lost messages lie in the folders of the two processes that were killed. A message
that is being read at a kill can come twice (ADR 0106); no kill met one here.

## 5. What was not measured

In both: Linux, and the released program itself, since 0.72.0 was built from its tag. In Muse Code: a session without `--yolo`, and a `/clear`
while messages are only in Brigade's file. In Grok Build: its default permission mode, and a kill
while a message is being read. What waited at the second kill was not counted just before it. In Muse Code its times in the
journal show that it was read after the resume. Nobody watched whether the monitor was armed before the new messages were in the file. In part B the last message was sent four seconds after the kill, and the files show that
it went to the new watcher.
