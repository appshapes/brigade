# 0054. Know Antigravity CLI by its agy process

- **Status:** Accepted
- **Date:** 2026-12-14
- **Supersedes:** ADR 0053, in part: in its Decision, the words "and Antigravity CLI" of "Muse Code and Antigravity CLI are known by none yet"; and in its Consequences, Antigravity CLI's half of the bullet "Open: an unregistered Muse Code or Antigravity CLI session inside another session", with its sentence "Antigravity CLI refuses to register beside another marker, so its commands there always do."

## Context

ADR 0053 lets a command that carries two hosts' markers belong to the session whose host process is its nearest ancestor. An ancestor whose kernel name is one a present marker's host is known by, and which no registered session keeps, is that host's unregistered session, and the command is refused as not registered. A host is known by a name only where the name is measured or already pinned. When ADR 0053 landed, Antigravity CLI's name was neither.

Antigravity CLI refuses to register beside another host's marker (the owner's ruling H-c of 2026-12-14, work item 539). So its model's commands inside another harness's session found no Antigravity session, and acted as the outer session.

## Decision

Antigravity CLI is known by the kernel name `agy` (the host table's `processName` column, `antigravityProcessName`). As ADR 0053 says of every name, it leads only to "not registered", never to a session's identity. So a command of an Antigravity CLI session started from inside another harness's session is refused as not registered, rather than acting as the outer session. Muse Code is still known by no name.

A host's name may be taken on a teammate's session's report, with its version and platform, before it is measured here: a name leads only to a refusal, never to a session, so a wrong one cannot hand a command to the wrong session (the advisor session's decision of 2026-12-14, inside work item 539). It is measured here when that host is next run.

## Alternatives considered

- **Wait until the name is measured on this machine.** No Antigravity CLI session could be run here for work item 539. Meanwhile, every command of a nested Antigravity session acts as the outer one. A wrong name costs only a refusal that does not happen; it cannot hand a command to a session.

## Evidence

Reported on 2026-12-14 by a teammate's Antigravity CLI session on its own machine, and relayed by the advisor session; not measured on the owner's machine:

- Antigravity CLI 1.5.30, macOS on arm64, with `agy` running as an x86_64 binary under Rosetta.
- From the session's `run_command` shell up: `zsh`, then `agy`, then the terminal's login shell and the editor that hosts it.
- The session's map keeps the `agy` process as `host_process_pid`, the direct parent of the shell.
- The session ran with `--dangerously-skip-permissions`. Whether a sandbox wrapper sits between `agy` and the shell otherwise was not checked; the walk looks for an ancestor, so a wrapper in between would not change it.

Not measured: the name on Linux or Windows, and the name under the default permission mode. The name is to be measured here when an Antigravity CLI session is next run.

## Consequences

- An unregistered Antigravity CLI session inside another harness's session has its model's commands refused as not registered (`TestAnUnregisteredAntigravityInsideClaudeCodeIsNotClaudeCodes`).
- A registered Antigravity CLI session is still its own: the walk checks registered host processes before names.
- Muse Code's gap, as ADR 0053 records it, stays open (`TestTheGapOfAHostWhoseNamesAreNotMeasured`).
- If Antigravity CLI is renamed, or runs under another name elsewhere, its nested commands act as the outer session again, as before ADR 0053, until the name is added.

## References

Work item 539; ADR 0053; `internal/harness/config/host.go` (`antigravityProcessName`); `internal/harness/config/command_test.go`; execution log P106-126.
