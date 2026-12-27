# 0051. Let a Codex or Muse hook be its own inside another harness's session

- **Status:** Accepted
- **Date:** 2026-12-14
- **Supersedes:** none

## Context

A session's process passes its host's marker to every process it starts: `CLAUDE_PID`, `MUSE_SESSION_ID`, `CODEX_THREAD_ID`, `GROK_SESSION_ID` or `ANTIGRAVITY_CONVERSATION_ID`. So a harness started from another's terminal tool runs with the outer session's marker as well as its own, and its hooks inherit both.

Before this decision, one fixed order decided whose a hook was (`config.HostOf`: Claude Code, Muse Code, Codex CLI, Antigravity CLI, Grok Build). The review of work item 532 found two faults (work item 539, tests B and J of that review):
- A Codex CLI hook under `CLAUDE_PID` ran as the Claude Code session. The start set the Claude Code session's conversation id to the Codex thread's, and sent a heartbeat for that session, and the Codex session never joined. A Muse Code hook did the same.
- A Codex CLI hook under `GROK_SESSION_ID` spoke Grok Build's protocol and registered nothing.

An exception for one pair was already in place: a Codex CLI started from an Antigravity CLI command is Codex's (the owner's ruling of 2026-11-27, work item 532).

Grok Build's and Antigravity CLI's own hooks refuse beside another host's marker. Each says once that Brigade is off, and leaves the outer session untouched. `docs/security.md` argues that refusal as part of their identity proof (section 17, and the Antigravity section's "Beside another harness's marker, nothing").

## Decision

A hook whose argv names Codex CLI or Muse Code is that host's, whatever other harness's marker its environment carries.
- Before anything resolves, the hook drops every other host's marker from its environment (`config.WithoutOtherMarkers`). The host table marks the two hosts with `argvDecides`.
- Muse Code's three hook wrappers pass `--host muse`, as Codex CLI's `hooks.json` passes `--host codex`, from the first release whose binary accepts the flag. Muse reads its package from `master`, and an older binary refuses `--host muse` with a usage error, so the wrappers change only once such a release is published; until then a Muse Code hook names no host on argv and keeps the order below.
- Grok Build's and Antigravity CLI's hooks keep their refusal.
- A Claude Code hook carries no `--host`, so nothing relabels a Claude Code session's own hooks.

`docs/security.md`'s Codex CLI row says: "A hook of this package names its host on argv; inside another harness's session it is this host's session, and the other's marker is ignored for it." Its Muse Code row says the same once Muse Code's wrappers pass `--host muse`. No other sentence of that file changes.

This decides the hook only. Which session a command belongs to when it carries two markers is decided in its own ADR, under the same work item.

## Alternatives considered

- **Argv decides for every package that names its host (H-a).** A Grok Build or Antigravity CLI session started inside another's would join as itself. Lost: their refusal is part of their identity proof, it was ruled on deliberately, and it already leaves the outer session untouched.
- **The hook serves nothing beside another marker (H-b).** A Codex CLI or Muse Code session started inside another's would have no Brigade. Lost:
  - it takes Brigade from those sessions for no gain in safety;
  - it undoes the owner's ruling of 2026-11-27 for a Codex CLI started from an Antigravity command;
  - it would change section 17 of `docs/security.md` in two places.
- **A fixed order with the native ids first.** Lost: no order is right in both nestings, since Claude Code inside Codex CLI needs the opposite of Codex CLI inside Claude Code.

## Evidence

- The two faults, reproduced on `master` at 73e3cf26, 2026-12-14, and recorded on work item 539:
  - test J: the Claude Code session's conversation id became the Codex thread's, and a heartbeat went out for it;
  - test B: a Codex hook under `GROK_SESSION_ID` registered nothing.
- `internal/harness/hook/nested_test.go` covers three cases: Codex CLI inside Claude Code, Muse Code inside Claude Code (its hook given `--host muse` by hand, as the wrappers will pass it), and Codex CLI inside Grok Build.
  - In each, the inner session registers as its argv's host.
  - The outer session's state directory (or its planted map and pointer) stays byte for byte, and its adapter record gains no call.
  - Run with the marker drop taken out, all three fail: the inner session registers nothing, and the outer Claude Code session's start file changes.
- A model can already set or unset these markers (`docs/security.md`, the Muse row: "as strong as `CLAUDE_PID` and no stronger"). So letting argv decide gives a model nothing it does not have.
  - The argv is the package's own, written at install, and nothing a message reaches.
- The owner's ruling, 2026-12-14, recorded on work item 539: "Codex and Muse join (Recommended)".

## Consequences

- A Codex CLI session started from any other harness's session joins its team as itself, and the outer session's map, pointer and roster line are untouched. A Muse Code session does the same once its wrappers pass `--host muse`.
- A command the inner session's model runs still carries both markers. Which session such a command belongs to is the other ADR of work item 539; until it lands, a command keeps the fixed order.
- Such a session resolves its directories from `HOME`, as every Codex CLI and Muse Code session does; before, it took the outer Claude Code session's.
- A Muse Code package whose wrappers name no host keeps the old behaviour until the member updates the package.
- The special case of work item 532 in `spokenHost` is now the general rule for Codex CLI, and the code no longer names it.
- Revisit if Grok Build's or Antigravity CLI's identity proof stops resting on the refusal, or if a host comes to pass its marker to hooks under another name.

## References

Work items 539 and 532; ADR 0039; `docs/security.md`, the Muse Code and Codex CLI rows and section 17; `internal/harness/config/host.go`; `internal/harness/hook/hook.go` and `dialect.go`; `internal/harness/hook/nested_test.go`.
