# Does an idle session wake on a team message, on each harness's latest version? (work item 679)

Date: 2026-12-27. Host: macOS on arm64, one machine. Team: a real one, on a Brigade server. Brigade: a build of
`master` whose wake code is that of 0.68.0; the Muse Code package was 0.68.0. Each harness's version was its newest
on that day, and ran on the operator's own account.

**Result: yes in Codex CLI, Antigravity CLI and Grok Build after one ordinary prompt. In Muse Code only once the
model has armed its monitor, which it did by itself in 1 of 4 new sessions. With a `Stop` hook that asks for the
monitor it did in each of 9 new sessions, so Brigade's package has that hook now (ADR 0088).**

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
| Muse Code | 1.5.5 | auto-review | 3.1 s, with its monitor armed | not measured |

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
So each half is measured: Muse with the packaged hook, and the model with Brigade's answer. The two together, in a
member's installed package, are not.

**A headless run.** Under `muse exec` the probe's ask took the place of the answer: the run printed "Let me know what
you'd like to work on." and not its "Hello!". Nothing in the hook's document or environment tells such a run from an
open session. The process that runs the hook does: `muse … serve --per-run-startup-input …` for an open session (a
plain start, one with a prompt on the command line, `--yolo`, `resume`), and `muse … exec …` for a headless one.
Brigade's hook asks in the first form only, and `muse exec` then printed its own answer. An open session with
`--provider echo`, which is for tests, runs its hooks from a plain `muse …` and is not asked.

## 4. Not measured

Muse Code's hook in an installed release. Linux and Windows. Stricter approval modes, where the start of a monitor or a waker can ask the person first. A reply
sent through Brigade from a woken turn. More than 300 s of quiet. The injection test set.
