# Antigravity CLI participation: an idle session wakes, from a process the agent starts (work item 531)

Date: 2026-11-27 (UTC). Work item 531, "Antigravity as a harness: test idle wake-up first".
Client: Google Antigravity CLI **1.5.18** (`agy`), macOS (Darwin 27.2.0, arm64 host, x86_64 binary).
Mode: `auto`, the default, which turns on Antigravity's command sandbox. Model: Gemini 4 Hydrogen (High).
Account: the operator's own sign-in. Nothing of it was copied or read.
Driver: by hand. One interactive `agy` session in a throwaway, gitignored workspace, three prompts typed by the
operator, a probe hook, and one script the agent ran. No driver is kept in the repository.

**Result: yes, with one condition.** A message sent with `agy agentapi send-message <conversation id> <text>`
started a turn in an idle session that nobody typed into, and the model answered with the code word the message
asked for. The condition: only a process that the agent itself starts, outside the command sandbox, has what
`agentapi` needs. A hook has not.

## 1. What a sender needs

`agy agentapi send-message` talks to the session's own local language server. It needs two values, which it reads
from its environment: `ANTIGRAVITY_LS_ADDRESS` and `ANTIGRAVITY_CSRF_TOKEN` (a per-process secret). Without them it
answers `ANTIGRAVITY_LS_ADDRESS is not set`. Given the address of the right port but no token, it answers
`unauthenticated: missing CSRF token`. The token is not on the `agy` process's command line.

## 2. Who gets those values

| Process | Variables it got (names only) |
| --- | --- |
| A hook (`SessionStart`, `PreInvocation`, `Stop`), parent the `agy` process | `ANTIGRAVITY_CONVERSATION_ID` only |
| A command the agent ran (`run_command`) | `ANTIGRAVITY_AGENT`, `ANTIGRAVITY_AGENTAPI_EXE`, `ANTIGRAVITY_APP_DATA_DIR`, `ANTIGRAVITY_CONVERSATION_ID`, `ANTIGRAVITY_CSRF_TOKEN`, `ANTIGRAVITY_LS_ADDRESS`, `ANTIGRAVITY_LS_VERSION`, `ANTIGRAVITY_PROJECT_ID`, `ANTIGRAVITY_SOURCE_METADATA`, `ANTIGRAVITY_TRAJECTORY_ID` |

So a watcher that a hook starts cannot wake the session. A process the agent starts can.

## 3. The arms

| Arm | What ran | Result |
| --- | --- | --- |
| 1 | The agent ran a script that forked a child and returned; the child was to send after 45 s. | Nothing was sent: the child left no log. The command's end stopped it. No turn. |
| 2 | The agent started the script as a background task inside the sandbox. It waited 45 s, sent, then stayed alive 10 minutes. | The send failed: `dial tcp [::1]:…: connect: operation not permitted`. No turn. |
| 3 | The same, as a background task **outside** the sandbox. Antigravity's own safety monitor flagged the request, and the operator approved it. | The send succeeded (16:08:30Z). The idle session started a turn and answered `WAKE-K9S`. The task was still alive, so its end did not cause the turn. |
| 4 | A message file in the same shape, written straight into the conversation's `messages/undelivered/` folder. | No turn in 45 s; the file stayed undelivered. It was removed. Antigravity takes a message through its API only. |

Before arm 1 the session had answered one prompt and then sat idle for minutes with no turn.

## 4. The hooks, as measured

- Hooks load from `.agents/hooks.json` in the workspace, `~/.gemini/config/hooks.json` and a plugin's `hooks.json`.
  The workspace's file loaded only after the operator trusted the folder, and its `SessionStart` ran on the
  session's second start.
- Events that ran: `SessionStart` once, `PreInvocation` before every model call (three in one short turn), and
  `Stop` at the end of each turn. The woken turn of arm 3 ran `PreInvocation` and `Stop` as a typed turn does.
  There is no session-end hook.
- The document on stdin (field names): `conversationId`, `cwd`, `workspacePaths`, `modelName`, `transcriptPath`,
  `artifactDirectoryPath`, `lastUserInput`, `hookEventName`; `PreInvocation` adds `invocationNum` and
  `initialNumSteps`; `Stop` adds `fullyIdle`, `terminationReason`, `executionNum`, `continuationActive`, `error`.
- Each hook's parent process was the `agy` process.
- What a hook may print (Antigravity's hooks page): `SessionStart` and `PreInvocation` may add steps to the
  conversation (`injectSteps`, a system or user message); `Stop` may answer `"decision": "continue"`.

## 5. The session's own record

The conversation's `transcript.jsonl` (under `~/.gemini/antigravity-cli/brain/<conversation id>/`) carries the model
and, per model call, `input_tokens`, `output_tokens` and `cache_read_tokens` (field names read; no value was
read). A sent message is kept as a JSON file under the conversation's `messages/` folder, with a `read.json` beside
it.

## 6. What this settles, and what it leaves

- An Antigravity CLI package can wake an idle session the way Grok Build's does: the agent starts Brigade's
  listener as a background task outside the sandbox, and the listener calls `agentapi` when a message arrives
  (work item 533). Until then, a message reaches the model at its next model call, through the `PreInvocation`
  hook (work item 532).
- Not measured: whether one `unsandboxed(...)` allow rule approves the listener for good; what stops it at `/new`
  or at the session's end; the Antigravity App and IDE (their sidecars get `agentapi` by design); Linux and
  Windows.

## 7. Idle wake and sandbox measurements (work item 533, 2026-12-12 and 2026-12-13)

Client: Google Antigravity CLI **1.5.30** (`agy`), macOS (arm64 host, x86_64 binary). Built `bin/brigade`
(`0.63.0-dev` and `0.64.0-dev`).

### Delivery format of `agy agentapi send-message`

In every live wake on `agy` 1.5.30 (both `--dangerously-skip-permissions` and default `auto` mode), `agy`
delivered the `agy agentapi send-message` body to the model inside a `<SYSTEM_MESSAGE>` block:

```text
[Message] timestamp=<UTC> sender=<conversation-id> priority=MESSAGE_PRIORITY_HIGH content=<notice>
```

Because `agy` presents `send-message` content as a system message, `brigade inbox wake` sends only a short fixed
factual notice (`Brigade: a team message arrived. It follows as a message your user did not type, if not already
delivered.`) with no teammate text, sender name or message id; the woken turn's `PreInvocation` hook injects the
actual `<brigade-message>` frame as a `userMessage` step.

### Idle wake and busy-turn suppression (`--dangerously-skip-permissions`, 2026-12-12 and 2026-12-13)

- **Single-instance lock:** starting a second `brigade inbox wake` for the same session exited `0` immediately
  with `Brigade: waker already running for this session.`.
- **Idle wakes (pre-revision notice):** with session `4b618` idle and no timer, `frank-brigade-fable-1` sent real
  Brigade messages at `2026-12-12T16:26:34Z`, `16:36:04Z`, `16:40:27Z`, and (after >25 hours idle)
  `2026-12-13T18:29:48Z`; the waker woke `4b618` within ~1 s each time (`16:26:35Z`, `16:36:05Z`, `16:40:28Z`,
  `18:29:49Z`), and `PreInvocation` delivered each `<brigade-message>` frame.
- **Busy-turn suppression (`turn-active`):** in live conversation `6906812d` (`agy` 1.5.30, built `bin/brigade`),
  `PreInvocation` wrote `turn-active`; a mid-turn `brigade send` (`BUSY-MIDTURN-533`) arriving during a 6 s tool
  call triggered zero waker `send-message` calls, arrived natively in the same turn, and `Stop` removed
  `turn-active` when the turn ended.

### Sandboxed execution in `auto` mode (`--mode auto --sandbox`, 2026-12-13)

- Running `bin/brigade inbox wake --log-level debug` inside Antigravity's command sandbox (`agy --mode auto
  --sandbox`) did **not** reach the startup probe: macOS Seatbelt blocked reading
  `~/.local/state/brigade/sessions/by-host/antigravity/<conversation-id>.json` (`Operation not permitted`), so
  `brigade inbox wake` exited `11` immediately (`brigade inbox failed (config): the session map could not be read`).
- Running `"$ANTIGRAVITY_AGENTAPI_EXE" agentapi get-conversation-metadata "$ANTIGRAVITY_CONVERSATION_ID"` directly
  inside the same sandbox failed fast with exit `1`:
  `rpc error: code = Unavailable desc = connection error: desc = "transport: Error while dialing: dial tcp [::1]:<port>: connect: operation not permitted"`.
  Thus the startup probe guards the case where a waker can read Brigade's state directory but cannot reach `agy`'s
  local loopback API.
- Other `brigade` commands also hit the sandbox: in default `auto` mode (below), `brigade send` failed inside
  Standard Sandbox Mode with `Operation not permitted` until run with `BypassSandbox`.

### Default `auto` mode with an existing prefix allow rule and factual notice (2026-12-13)

- In a live interactive `agy` 1.5.30 session started with plain `agy` (default `auto` mode, no
  `--dangerously-skip-permissions`, Standard Sandbox Mode active; account type not yet recorded), the operator had
  set `~/.config/brigade/dev-binary` to point to the working tree's built `bin/brigade`, and the operator's
  `~/.gemini/antigravity-cli/settings.json` (last modified 2026-12-08, prior to work item 533) already contained
  `"command(<HOME>/.gemini/config/plugins/brigade/bin/brigade)"` and `"command(brigade)"`.
- That prefix rule matched `<HOME>/.gemini/config/plugins/brigade/bin/brigade inbox wake` outside the command
  sandbox with **no interactive approval prompt**, showing two things live: (a) a `command(<binary>)` rule covers
  invocations of that binary with additional arguments (such as `inbox wake`), and (b) through `~/.config/brigade/dev-binary`,
  an allow rule for the installed launcher path also permits running the redirected binary outside the sandbox
  without a prompt.
- **Factual `WakeNotice` round-trip in `auto` mode (prompt-free start, no person at the prompt):** while that
  session (`c2bee`) sat idle, session `4b618` sent `FACTUAL-NOTICE-PROOF-533`; `c2bee`'s waker woke it at
  `2026-12-13T19:21:20Z` with the factual notice (`Brigade: a team message arrived. It follows as a message your
  user did not type, if not already delivered.`), starting a model turn with no person present. `c2bee` handled
  the `<brigade-message>` frame and replied `FACTUAL_WAKE_OK` at `19:22:04Z`, waking idle `4b618` at `19:22:05Z`
  with the same factual notice. Subsequent idle wakes on `4b618` with the factual notice succeeded in ~1 s at
  `20:18:17Z -> 20:18:18Z`, `20:18:45Z -> 20:18:45Z`, `21:05:22Z -> 21:05:23Z`, and `21:07:23Z -> 21:07:24Z`.

### Still not measured yet (open for work item 564)

- The interactive approval prompt in default `auto` mode for an unapproved waker command, the exact "always allow"
  rule written by `agy`, and whether a second `agy` session runs with no prompt under that written rule.
- `/new` in one `agy` process: what happens to the old conversation's waker and what `agy` does with a
  `send-message` notice for a conversation that is not in front.
- Business/enterprise `unsandboxed(...)` allow rules (documented in Antigravity's terminal sandbox docs only),
  `request-review` mode, Linux, and Windows.
