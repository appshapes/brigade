# 0106. Read what waited in a killed Muse Code or Grok Build session after its resume

- **Status:** Accepted
- **Date:** 2026-12-28
- **Supersedes:** none

## Context

ADR 0105 closed the ways in which Claude Code loses an accepted message, and left two harnesses where a session that is
killed can still lose what waits in it: Muse Code and Grok Build (work item 733, for requirement R3). In both, Brigade's
watcher puts a message into a file on the session's machine and acknowledges it. The model reads the file through a
monitor or in pages. When the session is killed first, the message stays in the file, and after the resume nobody opens
that file: Muse Code's monitor reads only the newest watcher's file, and a Grok Build process only a folder of its own.
In Muse Code this loses only what the monitor had not printed yet, because it was not armed or had ended. What it had
printed is in Muse's own queue, which outlives the kill: Muse gives it after the resume (live, Muse Code 1.5.5).

Reading the old files again from the start is no answer: the model would get every message of the session a second time.
Something has to say which of them it was given.

## Decision

The message stays acknowledged when it is in the file, and the file is not left behind.

- **In Muse Code, a new watcher begins its own file with what the older files hold that the model was not given.** Muse's
  journal of the session says what it was given: it writes a line with the text of each monitor event that went into a
  model's turn. A file beside the sinks names the conversations each was written for, so that the right journals are read
  after a `/clear`. Muse makes an event of each line that is printed, so a message counts when the line after its last
  one is there too. Where no journal is found nothing says what was read, and nothing is carried over.
- **What waits in Muse's own queue of the resumed conversation is not carried over**, because Muse gives it by itself and a
  second copy would be read twice. The journal has a line for each event that was put there. Brigade does not let go of the message before the
  journal shows that the model had it.
- **A `/clear` in Muse Code loses nothing.** Muse empties the queue then, writes in the journal that it discarded the items, and
  never gives them (live, 1.5.5). Brigade's watcher is stopped then as at a session's end.
  So what stood in the queue before such a line does not wait any more and is carried over. The new conversation gets a
  file of its own, begun with what the model was not given, because a monitor that is armed anew reads the newest file from its
  beginning. And the start of the new conversation takes the session of the one before it, which the first lines of its journal
  name; until now it became a new session of the team, and the old one was left with its inbox. A wish to hold or refuse messages goes with it, though not back when the user returns to the first conversation.
- **In Grok Build, `brigade inbox read` writes down how far the model has read in each file**, when the model hands back the
  cursor of a message's last page, which it can only do with a page it had. A resume in a new process moves the unread files of the session's ended
  processes into its own folder, as a resume in the same process did already, and a reading with no cursor goes on from
  there. Grok Build's own history is not read.
- **The monitor's command prints a message once**, though it stands in two files.
- **A session that holds or refuses team messages is carried nothing** until it takes them again.
- **What a Brigade before this one wrote is left alone**, because nothing says what of it was read.
- **A session that is resumed at once stays the same session.** Its old watcher notices the end of the process after some
  seconds. A start that found it alive took a new Brigade session, and what waited for the old one waited for ever. Now it
  stops that watcher first when the process it served is gone, and closes the session where the server still has it as live.
  This holds in every harness. A process counts as gone only by a map that was written on this machine since it was
  started and, on Linux, in the same pid namespace: in a home that a container or another machine shares, a number that no
  process has here can be a running session there. In Muse Code a session that no map names counts as free too, because
  a session's end takes the map away, and so does a `/clear`. In a home that was copied to another machine, one conversation that is
  open on both therefore moves to the one that started it last. Of two starts of one conversation at once, the first takes the session,
  and the second finds it taken and takes a new one, because two processes never read one inbox (protocol 4.5.8).

## Alternatives considered

- **Acknowledge when the model has the message, as in Claude Code.** Lost: in Muse Code the journal would have to be read
  at each message instead of once at a start, in Grok Build the last page of a reading is never confirmed until the next
  one begins, and a session whose monitor is not armed would fill its sixty places and turn senders away.
- **Have the monitor's command write down what it printed.** Lost: a printed line is not yet a line the model was given,
  and Muse Code runs the command in a shell that may write nothing.
- **Read Grok Build's `chat_history.jsonl`.** Lost: the cursor says the same, and `docs/security.md` promises that no Grok
  history is read.
- **Give everything again and let the model leave out what it knows.** Lost: the owner's decision is that nothing is read
  twice.

## Consequences

- What waited is read once after the resume, in both, also what waited through several kills.
- In Muse Code a message can come twice when the monitor was printing it at the kill.
- After a `/clear` in Muse Code the session keeps its SESSION cell, as in Claude Code. What waited is read in the new conversation, once
  its monitor is armed.
- In Grok Build the message that was being read at a kill, or had just been read, comes again: its last cursor was not
  handed back. The security page says so, and the skill tells the model to leave out a message whose id it had.
- In Muse Code the whole journal of the session's conversations is read at each start of a watcher that follows another
  one and at each `/clear`, line by line, on the machine. It is Muse's format: when it changes, a message that was read could be given a second
  time. Where Muse keeps its data in another place, a session is as it was before this ADR.
- A session that is never resumed keeps what waited in its files. Nobody tells the sender: its message was accepted, and
  its reader never came back.

## References

- Work items 733, 730 and 726; the project's requirement R3 and its decision `b411c043`.
- [ADR 0105](0105-count-a-message-as-arrived-when-the-sessions-record-shows-it.md).
- [E24](../experiments/E24-waiting-after-a-kill.md): the live runs.
- [docs/security.md](../security.md), sections 4, 15 and 17.
