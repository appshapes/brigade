# Does an idle session wake on a team message, on each harness's latest version? (work item 679)

Date: 2026-12-27. Host: macOS on arm64, one machine; the same day also Linux on x86_64 (section 4), and on 2026-12-28 the released Muse Code package (section 5). Team: a real one, on a Brigade server. Brigade: a build of
`master` whose wake code is that of 0.68.0; the Muse Code package was 0.68.0. Each harness's version was its newest
on that day, and ran on the operator's own account.

**Result: yes in Codex CLI, Antigravity CLI and Grok Build after one ordinary prompt. In Muse Code only once the
model has armed its monitor, which it did by itself in 1 of 4 new sessions. With a `Stop` hook that asks for the
monitor it did in each of 9 new sessions, so Brigade's package has that hook now (ADR 0088). On Linux an idle session
woke in all four, Grok Build in its always-approve mode. The released package 0.69.0 armed and woke in each of 5 new
Muse Code sessions on macOS.**

## 1. The method

Each session ran in tmux with no other harness's variables in its environment. It got one ordinary prompt ("Say
hello in one line.") and then no key. The message came from another session of the same member. It asked for the sum of
two numbers, so that the answer on the screen is the model's own and no echo of the message. The times are from the
end of `brigade send` to the answer on the screen, read twice a second.

## 2. The four harnesses

| Harness | Version | Mode | After a short quiet | After 300 s of quiet |
| --- | --- | --- | --- | --- |
| Codex CLI | 0.180.0 | the member's own settings, daemon mode | 22.5 s, tool calls included | 3.6 s |
| Antigravity CLI | 1.6.4 | `auto` | 6.2 s | 4.7 s |
| Grok Build | 1.0.116, `--no-leader` | always-approve | no clean result: the session was still at work | 14.6 s |
| Muse Code | 1.5.5 | auto-review | 3.1 s, with its monitor armed | 3.6 s to 18.1 s, with 0.69.0 (section 5) |

Antigravity's agent started its waker by itself, and Grok armed its monitor after its first turn.

## 3. Muse Code: who arms the monitor

Brigade's session-start line asks the model to arm it. Four new sessions, each with one ordinary first prompt:

| First prompt | Armed by itself |
| --- | --- |
| Say hello in one line. | no, nor after a second prompt |
| How many files are in docs/decisions? Give only the number. | no |
| Read Makefile and tell me in one line what the target docs-check does. | no |
| What does this repository do? Answer in two lines. | yes |

A message to the first of them was not seen for two prompts. It arrived when the session was told to do what
Brigade's session-start context asks.

**A `Stop` hook.** Muse Code 1.5.5 runs one at the end of a turn. Its document carries `session_id`, `cwd`,
`stop_hook_active`, `last_assistant_message`, `turn_id`, `model`, `model_provider`, `permission_mode` and a
`transcript_path` of null. An answer `{"decision":"block","reason":"…"}` hands the model the reason and the turn goes
on; the next `Stop` then says `stop_hook_active: true`. A probe that asked once for the monitor got it in 4 of 4 new
sessions. One of them had armed it already, saw that, and armed no second one.

Brigade's own code then answered the hook, given to Muse as `muse -c 'hooks=…'` and not yet by the installed package.
Two texts of the ask were tried:

| Text of the ask | Session | Armed | Woke when idle |
| --- | --- | --- | --- |
| "When a monitor … runs already, do nothing" | 4 new, one under `--yolo` | 4 of 4 | 4 of 4 |
| the same | 1, resumed twice | 0 of 2 | 0 of 2 |
| "Go by what is running now … a monitor armed before a resume ended with that run" | 3 resumed | 3 of 3 | 3 of 3 |
| the same | 1 new | 1 of 1 | 1 of 1 |

One more new session with the second text armed its monitor late and was still at work when the message came: no clean
result.

A resumed conversation still shows the monitor of the run before. The model took it for a running one, so the first
text did nothing there. The hook has the second text.

**After `/clear`** the same process has a new conversation id, and Muse runs the SessionStart hook with the source
`clear`. The monitor of the conversation before ends with its id. So the ask is kept once for each conversation, and
not once for each process. Seen live: the monitor ended at the `/clear`, the model armed a new one after the next turn, and
a message then woke the session.

**The package.** In a throwaway Muse root with the `echo` provider, a copy of the package with a stub in place of the
binary was installed and approved. Muse ran its `Stop` hook from the manifest, and went on with the turn after a block.
So each half is measured: Muse with the packaged hook, and the model with Brigade's answer. The two together
are in section 4 on Linux and in section 5 on macOS.

**A headless run.** Under `muse exec` the probe's ask took the place of the answer: the run printed "Let me know what
you'd like to work on." and not its "Hello!". Nothing in the hook's document or environment tells such a run from an
open session. The process that runs the hook does: `muse … serve --per-run-startup-input …` for an open session (a
plain start, one with a prompt on the command line, `--yolo`, `resume`), and `muse … exec …` for a headless one.
Brigade's hook asks in the first form only, and `muse exec` then printed its own answer. An open session with
`--provider echo`, which is for tests, runs its hooks from a plain `muse …` and is not asked.

## 4. Linux

Host: Ubuntu 24.04.5 on x86_64, a throwaway cloud machine with 2 processors. Team: a throwaway one, on a Brigade server
0.14.0 on the same machine. The harnesses had the same versions as on macOS. Codex CLI, Grok Build and Antigravity CLI had
the package of 0.68.0, installed by the commands of their install pages. Muse Code had a copy of `master`'s package with
its version moved past 0.68.0, because the wrapper of the `Stop` hook is silent at 0.68.0. All four ran a `brigade` built from
`master` at `7eca57f0`. So Muse's installed package and Brigade's own hook ran together here.

One other session sent each harness a message in four rounds, three after a short quiet and one after 5 minutes. Grok Build in this
mode and `muse-spark-1.3` started after the first round. "Turn started" is from the end of `brigade send` to the start of
the turn in the harness's own record. "Answer" is the time to the answer on the screen.

| Harness | Mode | Turn started | Answer after a short quiet | Answer after 5 min of quiet |
| --- | --- | --- | --- | --- |
| Codex CLI | the default | 0.2 s or less, 4 of 4 | 5.2 s; then no sum, see below | no sum; the turn took 2 s |
| Antigravity CLI | `auto` | not read | 9.4 s, 5.0 s, 6.0 s | 4.1 s |
| Grok Build | always-approve | not read | 24.7 s, 8.7 s | 13.7 s |
| Muse Code, `muse-spark-1.3` | auto-review | under 0.5 s, 3 of 3 | 4.5 s; in the round before it, 70 s, because its first turn still ran | 3.2 s |
| Muse Code, `muse-wonder-1.0` | auto-review | under 0.5 s, 4 of 4 | no answer | no answer |
| Muse Code, `muse-wonder-1.0`, resumed | auto-review | under 1 s, 1 of 1 | not sent | about 4 s |

- **Muse Code armed its monitor** in each of 4 new sessions and 1 resumed session, two of them under `--yolo` or with the other model.
  `muse exec` kept its own answer, 2 of 2.
- **One of two sessions with `muse-wonder-1.0` stayed silent.** It is Muse's default model on that machine. Each of four test
  messages started a turn there with no answer on the screen. The other session read a file for a question and gave the right number,
  and after a resume it answered the test message.
- **Codex answered the first test message** with the sum. To the later ones it said that the test had come again and that it did nothing.
- **Grok's auto-review** refused Brigade's `whoami`, `inbox follow` and `inbox read` after the first prompt "Say hello in one line."
  and asked the person each time. With always-approve it asked nothing.
- **A reply through Brigade from a woken turn**, asked for with a question about a file: Grok sent it. Antigravity CLI sent it after the person approved the command. Codex gave the
  answer in its session and chose not to send it. Muse Code's send failed with `unavailable`: its shell has no way to a server
  on the same machine under the default profile.
- **The released binary.** Without the `master` build, Codex CLI's package downloaded `brigade` 0.68.0 for linux/amd64, and all
  three packages ran it. The wake was not measured again with it.

**Windows** has nothing to measure: the packages for these four harnesses have no Windows program
([Install on Windows](../team-member/install/windows.md)).

## 5. The released Muse Code package

2026-12-28, macOS on arm64, Muse Code 1.5.5 with `muse-spark-1.3`, auto-review. Brigade 0.69.0 was installed and approved by the
commands of [Update in Muse Code](../team-member/update/muse-code.md). The package was the tag's, file by file, and it ran the
binary that it had downloaded. The team was a real one. The messages were those of section 1.

| Session | Monitor armed | Answer after a short quiet | Answer after 305 s of quiet |
| --- | --- | --- | --- |
| new, "Say hello in one line." | after the first turn | 40.0 s | 5.2 s |
| new, the same prompt | after the first turn | 17.6 s | 3.6 s |
| new, a question about the Makefile | in the first turn, by itself; the hook's ask then started no second one | 4.2 s | 3.6 s |
| new, a question about docs/decisions | after the first turn | 36.3 s | not sent |
| the one above, ended and resumed | after the first turn | 3.1 s | not sent |
| new, with no downloaded binary | after the second turn | not sent | 18.1 s |

- **The three slow answers after a short quiet** came where the model first read Brigade's skill about team messages.
- **A session with no downloaded binary needs two prompts**, as the first one after an update can. The first prompt starts the download and
  nothing else: no session on the roster, no ask and no monitor. The second prompt brought all three.
- `muse exec` kept its own answer, 2 of 2.

## 6. Not measured

Stricter approval modes than those named, where the start of a monitor or a waker can
ask the person first. More than 300 s of quiet. The injection test set. Linux on arm64. The released
Muse Code package on Linux.
