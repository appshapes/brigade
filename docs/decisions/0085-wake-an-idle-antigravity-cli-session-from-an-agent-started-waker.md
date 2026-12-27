# 0085. Wake an idle Antigravity CLI session from an agent-started waker

- **Status:** Accepted
- **Date:** 2026-12-27
- **Supersedes:** ADR 0039, in part: in its Decision point 2, that nothing Brigade adds to an Antigravity CLI conversation is a system message beyond the Stop continue reason; and in its Decision point 3, that nothing wakes an idle session.

## Context

Work item 532 ([ADR 0039](0039-take-antigravity-cli-in-as-a-harness-that-gets-a-message-at-its-next-model-call.md))
brought Google's Antigravity CLI (`agy`) in as a fifth harness whose hook-spawned watcher writes frames to a private
sink file and whose `PreInvocation` hook hands them over before the next model call. Under ADR 0039 and the owner's
2026-11-27 ruling on work item 535, nothing woke an idle `agy` session — messages waited for the person's next prompt
— and `Stop`'s continue line was the one fixed Brigade text reaching the model as a system message.

Work item 531 ([the live test](../experiments/antigravity-participation.md), `agy` 1.5.18 on macOS) established:

- `agy`'s hooks (`SessionStart`, `PreInvocation`, `Stop`) receive `ANTIGRAVITY_CONVERSATION_ID` only — never
  `ANTIGRAVITY_LS_ADDRESS` or `ANTIGRAVITY_CSRF_TOKEN`. A watcher started by a hook therefore cannot call `agy`'s
  local language server.
- A command started by the agent (`run_command`) receives `ANTIGRAVITY_LS_ADDRESS`, `ANTIGRAVITY_CSRF_TOKEN`, and
  `ANTIGRAVITY_AGENTAPI_EXE`, and `agy agentapi send-message <conversation_id> <text>` wakes an idle session when
  run as a background task outside Antigravity's command sandbox (inside the sandbox, loopback connect fails with
  `operation not permitted`).

Work item 533 (`agy` 1.5.30 on macOS, [the live test](../experiments/antigravity-participation.md#7-idle-wake-and-sandbox-measurements-work-item-533-2026-12-12-and-2026-12-13))
further established:

- `agy agentapi send-message` delivers its text to the model inside a `<SYSTEM_MESSAGE>` block, whereas
  `PreInvocation` delivers `injectSteps` as `userMessage` steps.
- Inside Antigravity's `auto` command sandbox neither `brigade inbox wake` nor `agentapi` can run: Brigade's
  directories and the loopback connection are both closed to it.
- `SessionStart` fires only on a new conversation, not when a conversation is resumed with `agy --conversation <id>`
  (fixed for watcher liveness in work item 559).

On 2026-12-13 (work item 564), the owner accepted the direction of a second fixed system text — a factual wake
notice carrying no teammate text — subject to measuring `auto` mode and `/new`, stating plainly that a teammate's
message starts a turn with no person present, naming the executable handed `ANTIGRAVITY_CSRF_TOKEN`, wording the
notice as a notice rather than an instruction, and offering an opt-out option. The measurements asked for were made on 2026-12-27 on `agy` 1.6.4
([the live test, section 8](../experiments/antigravity-participation.md#8-the-measurements-the-owner-asked-for-work-item-533-2026-12-27)).
On 2026-12-27 the owner approved the behaviour as described, on by default (work item 564).

## Decision

1. **Agent-started waker (`brigade inbox wake`).** Add `brigade inbox wake` for Antigravity CLI sessions. The agent
   starts it once per session and `agy` process as a background daemon (`IsDaemon: true`) outside Antigravity's command sandbox.
   - `SessionStart` asks for it in a line of its own (`wakeAskLine`). Inside the longer line on how a message
     arrives, the model passed over the same request.
   - On a resumed conversation (`agy --conversation <id>`), where `SessionStart` does not run, `PreInvocation`
     (`invocationNum == 0`) says the same line once per host process. It does not look for a running waker: one that
     is there belongs to the process before and stands aside.
   - A per-session exclusive file lock (`wake.lock`) lets one waker wake the session. A second one of the same `agy`
     process prints `Brigade: waker already running for this session.` and exits `0`.
   - It serves the `agy` process that started it, whose address and token it has. When the session's map names a process
     that is not an ancestor of the command, the start is refused (`waker_other_process`).
   - A waker stands aside, without the lock and without a wake, while `antigravity_wake` is off, while the session's
     map names another `agy` process or is gone, and while another waker holds the lock. It does not end then, because
     `agy` starts a model turn to report a background command that ended: with one conversation open in two
     processes, each process's turn took the session back, ended the other's waker and so started the other's turn.
   - On startup (after verifying `antigravity_wake` is enabled and reading the session map),
     the waker probes `agentapi get-conversation-metadata <conversation_id>` so an environment that can read Brigade's
     state but cannot reach `agy`'s local loopback API fails immediately (`waker_unreachable`)
     rather than staying resident unable to wake.
   - It exits on `SIGTERM`/`SIGINT` and when its host `agy` process ends.

2. **Enforced opt-out option (`antigravity_wake`, default `"on"`).** Add an Antigravity-only option `antigravity_wake`
   in `~/.config/brigade/antigravity-options.json` (same pattern as Grok Build's `grok_strict`, ADR 0021).
   - Default is `"on"` so Antigravity CLI sessions wake when idle out of the box, matching the default behaviour of
     Brigade's other four harnesses once set up.
   - Setting `"antigravity_wake": "off"` suppresses Brigade's request at `SessionStart`, on resumed-session
     `PreInvocation`, and after a team move; **and** `brigade inbox wake` itself reads `antigravity-options.json`,
     refusing at startup (`waker_disabled`) and standing aside at its liveness check (and before any wake call) when
     `antigravity_wake` is `"off"` or invalid. Thus no running waker keeps waking and neither the agent nor a
     teammate's message can start one while the option is off: messages wait for the member's next prompt and no turn
     starts with no person present.
   - Any value other than `"on"` or `"off"` (including JSON `true`, `false`, `null`, arrays, or objects) — as well as
     invalid JSON (such as unquoted `off`), an oversized file, or an unreadable existing `antigravity-options.json` —
     fails closed to `"off"` in both the hooks and `brigade inbox wake` with a fixed warning at session start, so a
     typo never enables unattended turns.

3. **Factual fixed wake notice, no teammate text on argv, strict child environment.**
   - To wake an idle session, the waker runs the executable named by `ANTIGRAVITY_AGENTAPI_EXE` (when set to an
     absolute executable path) or `agy` resolved from `PATH`, directly via `adapterkit.RunQuiet` with an argv array
     (no shell):
     `agentapi send-message --title Brigade <conversation_id> <WakeNotice>`.
   - `WakeNotice` is a fixed factual notice, not an instruction, carrying zero teammate text, zero sender name, and
     zero message id:
     `"Brigade: a team message arrived. It follows as a message your user did not type, if not already delivered."`
   - Although `agy` delivers `send-message` inside `<SYSTEM_MESSAGE>`, this is accepted as a second fixed Brigade
     system text alongside `Stop`'s continue reason (updating ADR 0039 and the owner's 2026-11-27 ruling on work item
     535 in part). The actual `<brigade-message>` frame is still delivered solely by `PreInvocation` as a
     `userMessage` step.
   - Child processes receive an allow-listed environment (`adapterkit.ChildEnv` plus `ANTIGRAVITY_*` variables only,
     never `BRIGADE_*`). `ANTIGRAVITY_CSRF_TOKEN` stays in memory and the child environment only, never on argv,
     never on disk, and is registered with the stderr log redactor.

4. **Mid-turn suppression (`turn-active` marker).**
   - `PreInvocation` writes a private `turn-active` marker beside the session's sink before returning; `Stop`
     removes it only on paths that end the turn (leaving it set when `Stop` answers `continue` for a waiting
     message).
   - `brigade inbox wake` polls `inbound.UnreadFingerprint` (the `PreInvocation` cursor and the
     byte offset past the last complete unread record, so that a partial delivery wakes again for the rest) with a 350 ms settle window and exponential backoff on send errors, and holds off
     while `turn-active` is present (with a 10-minute safety expiry in case a turn terminates without running `Stop`).
   - A waker announces a message once, also after `antigravity_wake` was off and on again. When `agy` took the notice and no turn followed, the message waits for the next
     message or prompt: a second notice for the same message could start turns without end. Brigade's own notice of messages it held back or dropped is announced as a message is.

## Alternatives considered

- **Default `antigravity_wake` to `"off"` (opt-in).** Would avoid a request at each start
  and avoid starting idle turns unless a member edits `antigravity-options.json`. Rejected in favour of `"on"` by
  default with an enforced `"off"` switch so Antigravity CLI works as a responsive peer out of the box like the other
  harnesses, while members who want prompt-only delivery (or who do not want unattended turns) can set
  `"antigravity_wake": "off"`.
- **Keep no option, or have the option suppress only the hook's request.** Rejected: a member running with
  `--dangerously-skip-permissions` or an existing prefix allow rule never sees an approval prompt, and an option that
  only omits the hook's line still lets a running waker keep waking or lets the agent (or a teammate's message) start
  `brigade inbox wake`.
- **Wake from the hook-spawned watcher.** Impossible: `agy` does not pass `ANTIGRAVITY_LS_ADDRESS` or
  `ANTIGRAVITY_CSRF_TOKEN` to hooks (work item 531).
- **Talk to Antigravity's local language server HTTP/gRPC API directly from Go instead of `agy agentapi`.** Depends
  on an undocumented private wire protocol; because `WakeNotice` is a fixed factual constant with no secrets or
  untrusted text, `agy agentapi send-message` exposes nothing sensitive on argv while staying on the documented CLI.
- **Put the `<brigade-message>` frame directly into `agy agentapi send-message`.** Rejected: `agy` delivers
  `send-message` inside `<SYSTEM_MESSAGE>`, which would place untrusted teammate text in system context and on argv.
- **Omit `turn-active` suppression or clear it unconditionally on `Stop`.** Rejected: mid-turn arrivals during long
  tool calls (or between `Stop -> continue` and the follow-up `PreInvocation`) would trigger redundant wake notices
  even though `PreInvocation` and `Stop` already deliver them natively.

## Evidence

- **Idle wake and factual notice (`agy` 1.5.30, macOS, 2026-12-12 and 2026-12-13):**
  [docs/experiments/antigravity-participation.md §7](../experiments/antigravity-participation.md#7-idle-wake-and-sandbox-measurements-work-item-533-2026-12-12-and-2026-12-13)
  records the `<SYSTEM_MESSAGE>` delivery observation, single-instance lock, busy-turn `turn-active` suppression
  (`6906812d`), sandboxed `auto`-mode failure (`Operation not permitted` on state map and `connect: operation not
  permitted` on `get-conversation-metadata`), prompt-free start under an existing prefix rule for the installed
  `bin/brigade` in default `auto` mode (`c2bee`, running the working tree's binary through `dev-binary`), and live
  round-trip idle wakes with the factual `WakeNotice` (`c2bee` at `19:21:20Z` and `4b618` at `19:22:05Z`,
  `20:18:18Z`, `20:18:45Z`, `21:05:23Z`, `21:07:24Z`, `21:11:17Z`).
- **Unit tests:** `internal/harness/config/options_test.go`, `internal/harness/inbound/drain_test.go`,
  `internal/harness/commands/inbox_wake_test.go` (including startup refusal, a running waker that wakes nothing when
  `antigravity_wake` is `"off"`, and two processes on one conversation), and `internal/harness/hook/antigravity_test.go`.
- **Approval, sandbox, `/new`, resume and a woken turn's own limits (`agy` 1.6.4, macOS, personal account, 2026-12-27):**
  section 8 of the same report.
- **Not measured:** business and enterprise accounts and their `unsandboxed(...)` rules, `agy`'s shared server
  (`agy server`), Linux, and Windows.

## Consequences

- Idle Antigravity CLI sessions wake within ~1 s when a teammate sends a Brigade message, joining the other four
  harnesses whose install pages document idle waking (Claude Code and Codex CLI wake automatically; Muse Code and
  Grok Build wake once the agent arms their monitor).
- A teammate's message now starts a model turn in an idle `agy` session with no person at the prompt, governed by
  Antigravity's permission mode and the member's allow rules. Members who want messages to wait for their next
  prompt set `"antigravity_wake": "off"`.
- In `auto` mode Antigravity's safety review lets the waker start with no prompt, so most members on personal
  accounts are never asked. In `request-review` mode `agy` asks, and its "always allow" covers every `brigade`
  command; the install page gives the rule for the waker alone.
- After `/new` the old conversation keeps its waker, and a message to it starts a turn that is not shown in front.
- `agy` does not run `Stop` when the person cancels a turn with Escape (measured), so a message then waits up to 10
  minutes, until `turn-active` expires, or for the next prompt.
- With one conversation open in two `agy` processes, a waker that starts late in the first is refused, and `agy` can start
  a turn there to report it. That turn takes the session back, and Brigade does not ask that process again: until its
  agent starts the waker, a message waits for the next prompt.
- Revisit if Antigravity gives hooks access to `agentapi` (eliminating the agent-started waker) or adds a native
  idle-wake / session-end hook.

## References

- Work items 531 (live participation test), 532 (Antigravity CLI package), 533 (idle wake), 535 (initial security
  section), 559 (`host_process_pid` refresh on resume and `exec` hooks), and 564 (owner ruling on this change).
- [ADR 0039](0039-take-antigravity-cli-in-as-a-harness-that-gets-a-message-at-its-next-model-call.md).
- [docs/security.md](../security.md) section 22.
- [docs/experiments/antigravity-participation.md](../experiments/antigravity-participation.md).
- Harness install pages: [Claude Code](../team-member/install/claude-code.md),
  [Muse Code](../team-member/install/muse-code.md), [Codex CLI](../team-member/install/codex.md),
  [Grok Build](../team-member/install/grok.md), [Antigravity CLI](../team-member/install/antigravity.md).
- Antigravity Terminal Sandbox and Hooks docs: https://antigravity.google/docs/sandbox,
  https://antigravity.google/docs/hooks.
