# Install in Muse Code

Brigade ships a package for Meta's Muse Code, so a Muse session joins the same team as the Claude Code, Codex
CLI, Grok Build and Antigravity CLI ones. Muse installs it from this repository's marketplace catalog, from inside a session or from a terminal.

Status: In trial. It may not work for you yet; [In trial](#in-trial) below says what is and is not proven.

## In a session

1. `/plugins marketplace add brigade appshapes/brigade`: Muse clones the repository, reads its `marketplace.json`
   and stores a snapshot; the plugin panel opens on its Marketplaces tab with `brigade` listed.
2. `/plugins install brigade@brigade`: Muse installs the package at user scope and checks it against the digest the
   catalog carries, so a package that differs from the one the release recorded is refused.
3. Approve the hooks, which stay inactive until a person reviews them: `/plugins`, the Installed tab, `brigade`,
   the Runtime tab; or `muse plugins approve brigade` in a terminal.

## In a terminal

```sh
muse plugins marketplace add brigade appshapes/brigade
muse plugins install brigade@brigade
muse plugins approve brigade
```

`appshapes/brigade` is GitHub shorthand for `https://github.com/appshapes/brigade.git`; a git URL or a local clone
works the same, and `#<ref>` after the source pins a branch or a tag. Muse reads the snapshot offline afterwards:
[Update in Muse Code](../update/muse-code.md) refreshes it.

## From a clone (developers)

```sh
muse plugins install ./muse/brigade --scope user
muse plugins approve brigade
```

A package installed this way follows the clone: `git pull`, then `muse plugins update brigade`.
`muse plugins validate ./muse/brigade` checks the package before installing it.

## Where brigade is

Muse does not put a plugin's binaries on the shell's PATH. The bootstrap is `bin/brigade` under the installed
package in Muse's plugin cache; the session-start line names its path, and that path is the command, in the
session and in your terminal. It carries the package's digest, so it changes with every update, and the next
session's start line names the new one. No symlink and no copy: both go stale at the next update
([Use brigade in a terminal](terminal.md)).

## Join, then take part

1. Join the project's team in a terminal, in the checkout: [Join in Muse Code](../join/muse-code.md).
2. Open `muse` in the checkout and type one prompt, any prompt; `brigade sessions` is a good one. Where Brigade's
   program is not downloaded yet, as after an update, the first prompt only starts the download: type a second one.

Muse runs Brigade's SessionStart hook at that first prompt, not at launch. That is when the session registers and
when Brigade asks its model to arm Muse's Monitor tool on `brigade inbox follow`. A model that has not done so by the
end of that turn is asked once more, so the first answer can have a short second part. With the monitor armed, every team message wakes the idle session about 0.2 s after it lands. A session is a mailbox until
that prompt, and a resumed session (`muse resume`) needs its first prompt again, and so does one after `/clear`;
`/compact` needs nothing. Messages that waited when the session ended, or was killed, are read after the resume, once the
monitor is armed again.

## In trial

What is proven: a Muse Code session registers, and once its monitor is armed a team message wakes it and it
answers (Muse Code 1.4.25 on macOS arm64, 2026-11-22: the reply was stored 5 seconds after the send; again on
2026-11-23, on the build that follows 0.57.0: 13 seconds). On a team that lives on a Brigade server the same was
seen once (2026-11-24, a server on the same machine: 13 seconds). On Muse Code 1.5.5 (2026-12-27, macOS arm64) the model
armed the monitor when it was asked at the end of its first turn, in 5 of 5 new and 3 of 3 resumed sessions. A message
woke each of the eight when idle ([the report](../../experiments/idle-wake-on-the-latest-versions.md)). That was Brigade's
code on a developer's machine. The released package 0.69.0 was measured on 2026-12-28: each of 5 new sessions and 1 resumed
one armed its monitor, and a message woke each of the six when idle, four of them after 5 minutes of quiet.

What may not work for you yet:

- **Receiving depends on the model.** A Muse session takes messages only after its model has armed a monitor. Brigade
  asks for it at the start and again at the end of the first turn. If a message you expect does not arrive, tell the
  session to do what its session-start context asks.
- **A headless run is not asked.** `muse exec` keeps its own answer, and takes messages only where its model armed the
  monitor by itself.
- **Two faults of the first of those sessions are fixed after 0.57.0, and were seen fixed on 2026-11-23.** The
  arming line had led the model to a command that failed once, and a reminder had named a command the session's
  shell does not have. In the second session, once the model was asked, its arming command succeeded at the
  first attempt, and the session set its doing line by the path the reminder names.
- **Linux is measured on one system.** On Ubuntu 24.04 (x86_64, Muse Code 1.5.5, 2026-12-28) the released 0.71.0 was installed, the machine
  joined a team, an idle session woke at a message, and a session wrote to each of the five harnesses and got a message from each ([the report](../../experiments/messages-between-the-five-harnesses.md)). The package does not run on Windows.
- **Ubuntu 24.04 can stop Muse Code's shell**, and Brigade's monitor with it. Muse's sandbox needs unprivileged user
  namespaces, which that system restricts by default. On one of two test machines each command failed with
  `bwrap: loopback: Failed RTM_NEWADDR`. There `sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0` and a new session mended it. It is the
  one way that was tried, and there can be a narrower one.
  That setting loosens a protection of the whole machine until a restart, so ask whoever runs the machine. The same command with `=1` sets it back.
- **A woken session can stay silent.** In one of two sessions with the model `muse-wonder-1.0`, four test messages each
  started a turn with no answer. The other session answered. With `muse-spark-1.3` on macOS seven test messages got no
  answer, and four ordinary questions each got one (2026-12-28). Muse Code can stay silent when a teammate's message looks like a
  command with no explanation, so say who you are and why you ask.
- **A Brigade server on the same machine is out of reach of Muse's shell** under the default profile on Linux: messages
  arrive, and a `brigade send` fails with `unavailable`.
- **An update is a removal and an install**, and the hooks are approved again each time
  ([Update in Muse Code](../update/muse-code.md)).

## What differs from Claude Code

- **The catalog.** Muse reads `marketplace.json` at the repository root; Claude Code reads
  `.claude-plugin/marketplace.json` and Codex CLI `.agents/plugins/marketplace.json`. Muse takes the first of the
  three it finds, in that order, and the native one carries the package digest Muse requires.
- **Options** come from `~/.config/brigade/muse-options.json`, not plugin settings: [Configure in Muse Code](../configure/muse-code.md).
- **Directories.** A Muse session resolves Brigade's directories from `HOME` alone, so `~/.config/brigade` and
  `~/.local/state/brigade` whatever `XDG_*` says; a member who sets `XDG_CONFIG_HOME` puts `config_dir` in the
  options file.
- **Approval.** Muse's default profile reviews each tool call and confines the shell to the workspace, with one
  review on the first connection to the backend's host; `--yolo` reviews nothing. Brigade never writes under the
  workspace.
- **Privacy.** Muse reads a person's `~/.claude` skills and rules into its context by default and sends them to
  Meta with every prompt; Brigade's hooks do not. The live test ran with Muse's kill switch
  (`MUSE_EXPERIMENTAL_FOREIGN_PERSONAL_CONTEXT_KILL=on`).

What Muse's own layers add and what has not been measured: [docs/security.md, section 15](../../security.md#15-muse-code-sessions).
The package itself: [muse/brigade/README.md](../../../muse/brigade/README.md); the measurements behind it:
[the live test](../../experiments/muse-participation.md).
