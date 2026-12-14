# 0053. Let a command's nearest host ancestor decide its session

- **Status:** Accepted; superseded in part by 0054
- **Date:** 2026-12-14
- **Supersedes:** none
- **Corrected:** 2026-12-14: its Consequences said that a host whose model's commands run outside the process its hook runs under has them "refused beside another marker". That was measured only where such a process is reparented to pid 1 (Codex CLI's daemon, on macOS). On Linux a subreaper in the outer session's chain (`PR_SET_CHILD_SUBREAPER`) would adopt it instead, and the walk would reach the outer host and act as it; that is reasoned, not measured. The ADR now says, in its Evidence and Consequences, that it holds where such a process is reparented to pid 1, and that the subreaper case is not measured.

## Context

A harness started from another's terminal tool runs with the outer session's marker as well as its own, and so does every command its model runs (ADR 0051). Measured on 2026-12-14 with Codex CLI 0.166.0 started from a Claude Code session's shell: the Codex model's command carries the Claude Code session's `CLAUDE_PID` and the Codex thread's `CODEX_THREAD_ID`.

Before this decision, one fixed order decided whose a command was (`config.HostOf`: Claude Code, Muse Code, Codex CLI, Antigravity CLI, Grok Build). So a `brigade send`, `whoami` or `inbox` run by a Codex CLI or Muse Code started from a Claude Code session acted as that Claude Code session: it sent under its name and read its inbox. No fixed order is right in both directions. A Claude Code session started from Codex's terminal tool has the same two markers, and there the command is the Claude Code session's.

ADR 0051 made the hooks right. A hook names its host on argv, but a command does not: the model types it.

## Decision

A command whose environment carries two or more hosts' markers belongs to the session whose host process is its nearest ancestor. The host process is:

- on Claude Code, `CLAUDE_PID`;
- on a pointed host, the process its session's map keeps for liveness: the hook's parent.

The command is then handed its environment with every other host's marker taken out, so that everything after it resolves that session alone.

An inner session that never registered is a host process too, and keeps no map that names it. So an ancestor whose kernel name is one a present marker's host is known by, and which is no registered session's process, is that host's process: the command belongs to that host's session, which is not registered, and it is refused with `config`, `details.reason` `not_registered`, and a message that says which harness and why. A name only tells that such a session is there, never which one: it never hands a command a session's identity. A host is known by a name only where the name is measured or already pinned in the code (`Host.KnownProcess`, a column of the host table): Codex CLI by `codex`, Grok Build by the names `procutil.GrokName` pins. Muse Code and Antigravity CLI are known by none yet (Evidence). A name counts only for a host whose marker the command carries.

Where the ancestry shows neither, the command is refused with `config`, `details.reason` `ambiguous_host`, and a message that names the hosts and says so. `help` and `version` read no session and run regardless.

With one marker or none, nothing is read and nothing changes.

The walk reads each ancestor's kernel name and parent (`procutil.Lookup`) and stops at pid 1, at a process it cannot read, or after 64 steps (`config.MaxAncestry`). It is decided once, in `app.Run`, before the command table (`cli.DispatchIn`).

`docs/security.md` section 4 says: "A command belongs to the session whose host process is its nearest ancestor among the markers it carries; where the ancestry cannot say, a command with two markers is refused and says so." Section 17's sentence on Grok Build's place in the precedence now begins "For a hook" and ends "a command belongs to the session whose host process is its nearest ancestor (section 4)."

## Alternatives considered

- **Refuse whenever a present marker's host has no registered session (B, for the unregistered inner session).** It would refuse every command of a Claude Code session that merely inherited such a marker, for example through a tmux server started from inside another harness, which works today. A marker whose host is neither registered nor recognised by its name does not count.
- **Match registered host processes only (as first built).** An unregistered inner session's commands would walk on to the outer session and act as it, the fault this ADR is about.
- **A fixed order with a native id before `CLAUDE_PID` (C1).** It is right for a Codex CLI inside Claude Code and wrong for a Claude Code inside Codex CLI, which would act as the outer Codex session.
- **Refuse every command with two markers (C2).** Safe, but a Codex CLI or Muse Code started from a Claude Code session would have no working `brigade` command. So would every thread of a Codex daemon started inside one, threads later opened from a plain terminal included. C3 keeps C2's refusal for the case the ancestry cannot settle.

## Evidence

All measured on 2026-12-14, Codex CLI 0.166.0 on macOS 26.6 arm64, on a throwaway HOME and a local team, recorded on work item 539:

- **`codex exec` from a Claude Code session's shell.** The command's parent is the `codex` process, and that process's parent is the shell under `claude`. `/bin/ps` is refused in Codex's sandbox, but the kernel query `procutil.Lookup` makes works there: 8 parents in 0.18 to 0.35 ms.
- **The TUI in embedded mode** (forced by any command-line override, `--dangerously-bypass-hook-trust` included). The TUI is the parent of the hooks and of the model's commands. The map recorded it as `host_process_pid`, and `whoami` answered as the Codex session though the command carried `CLAUDE_PID`.
- **The TUI in daemon mode, the hooks trusted.** The app-server is the parent of the hooks and of the model's commands. The map recorded it, and `whoami` answered as the Codex session.
- **A daemon started from a Claude Code shell** is reparented to pid 1 and carries that session's `CLAUDE_PID`. With no Codex session registered (the hooks untrusted), the command's ancestry holds neither registered process, and the command was refused (as `ambiguous_host` in that run, before the name rule; under it, as `not_registered`, its nearest host ancestor being `codex`).
- **Codex CLI's kernel name.** The TUI, the app-server and `codex exec` all ran as `codex`. Linux and Windows are not measured: a name they give otherwise is not recognised, which leaves such a command as it was before this ADR.
- **Cost.** On this machine the walk read 7 parents in 0.11 ms. `TestTheAncestryWalkReadsTheRealParents` writes the same line to the step summary of every CI job, CI's windows job included.

Not measured, because on a throwaway HOME both rigs need the keychain or a sign-in, which this work's live runs may not use:

- **Muse Code's and Grok Build's shell ancestry.** For a hook, their host process is the hook's parent: the Muse process, and the Grok TUI (`docs/experiments/grok-participation-contract.md`). No report measured whether their model's commands descend from it. If they do not, such a command beside another marker is refused where its process is reparented to pid 1 (Consequences).
- **Grok Build's name above a model's command.** `procutil.GrokName`'s names were measured for the hook's parent (1.0.62 and 1.0.67 on macOS, work items 131 and 377), not yet seen above a model's command.
- **Muse Code's and Antigravity CLI's kernel names.** Muse's launcher is a script that fetches its binary, so its name cannot be read from the install; Antigravity CLI was not run.

## Consequences

- A Codex CLI started from a Claude Code session's command, or a Claude Code session started from Codex's terminal tool, sends, reads and replies as itself.
- A command whose nearest host ancestor is an unregistered Codex CLI or Grok Build session is refused as not registered, rather than handed to the outer session: Grok Build's refusal beside another marker, a Codex CLI whose hooks are not trusted, a package not installed. A command whose ancestry the walk cannot read is refused as ambiguous.
- **Open: an unregistered Muse Code or Antigravity CLI session inside another session.** Their names are not known, so the walk passes over them, and their model's commands still act as the outer session, as before this ADR. Antigravity CLI refuses to register beside another marker, so its commands there always do. Measuring each host's kernel name, and its model's commands' ancestry, and adding the name to the host table closes it for that host (`TestTheGapOfAHostWhoseNamesAreNotMeasured` pins the gap and turns around then).
- Every command with two markers reads its ancestry once. The cost is a fraction of a millisecond here, and the windows job records Windows's.
- The walk sees only the ancestors it can read. A sandbox that runs a command in a PID namespace of its own (bubblewrap's `--unshare-pid` on Linux, for one) ends it at the namespace's pid 1, so such a command with two markers is refused even where its session is registered: the ruling's refusal where the ancestry cannot say, and the message says that only the readable ancestors were searched. Whether Claude Code's or Codex CLI's Linux sandbox does this is not measured; a command with one marker is not affected.
- If a host ever runs the model's commands outside the process its hook runs under, its commands are refused beside another marker where that process is reparented to pid 1, as Codex CLI's daemon was on macOS. Under a subreaper in the outer session's chain (Linux), the walk would reach the outer host and act as it: reasoned, not measured. Either way, this rule must be measured again for that host.

## References

Work item 539 (the owner's ruling C3 of 2026-12-14); ADR 0051 (the hook half); `docs/security.md` sections 4 and 17; `internal/harness/config/command.go`; `internal/harness/config/host.go` (`processName`); `internal/app/app.go`; `internal/cli/cli.go` (`DispatchIn`); `internal/harness/config/command_test.go`; `internal/app/ancestry_test.go`; `docs/experiments/codex-queue-participation.md` §5, corrected.
