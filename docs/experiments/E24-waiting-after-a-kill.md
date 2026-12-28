# E24. Are the messages that wait in a killed Muse Code or Grok Build session read after it is resumed? (work item 733)

Date: 2026-12-28. The live runs were made by a teammate's session on the teammate's own accounts and Mac (arm64), by a walk
written for them. Each used a home of its own and a team in a folder, with no server. Each build was made from its commit.

**Result for Muse Code 1.5.5: with ADR 0104 all 17 messages were read once. With 0.72.0 three of them were lost, and six
came three times.**

**Result for Grok Build: not in yet.** With 0.72.0 the eight messages that waited at a kill were lost.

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

`scripts/experiments/E24-waiting-after-a-kill/sitting.py` is part A as a driver.

## 2. Muse Code 1.5.5

Model `muse-spark-1.3`, with `--yolo`. The numbers say how often each message was read.

| Messages | 0.72.0 | ADR 0104, first try | ADR 0104 |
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
  nobody had measured it. So the first try carried a second copy of eight messages. A message that waits whole in the queue
  of the resumed conversation counts as given since.
- **The loss is what the monitor had not printed.** In part B with 0.72.0 the three were in the file of the watcher that was
  killed, the fourth in the newest one, and Muse's journal has no line of the three. With ADR 0104 the watcher's log says that it carried
  three over, and the monitor printed the four some seconds later.
- **0.72.0 also repeats.** After each resume the monitor printed the newest file from its start. That ends too, because a new
  watcher begins a file of its own.

## 3. What was not measured

Linux; a session that was cleared (`/clear`) before the kill; Muse Code without `--yolo`; the released program itself, since
0.72.0 was built from its tag. What waited at the second kill was not counted just before it: its times in the journal show
that it was read after the resume. In part B the last message was sent four seconds after the kill, and the files show that
it went to the new watcher.
