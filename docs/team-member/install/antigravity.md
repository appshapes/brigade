# Install in Antigravity CLI

Brigade ships a package for Google's Antigravity CLI, the `agy` command. An `agy` session joins the same team as
the Claude Code, Muse Code, Codex CLI and Grok Build sessions. It gets a team message before its next model call,
and wakes when idle through `brigade inbox wake`.

Status: In trial. It may not work for you yet: [In trial](#in-trial) below names what is not proven.

## Install

In a terminal, put the version of a Brigade release in the tag:

```sh
agy plugin install https://github.com/appshapes/brigade/tree/v<version>/antigravity/brigade
```

`<version>` is a release number, without the `v`. The [Releases page](https://github.com/appshapes/brigade/releases)
of the repository lists each release tag. The first release with this package is 0.62.0.

`agy` clones the repository at that tag and installs the `antigravity/brigade` folder into
`~/.gemini/config/plugins/brigade/`. `agy plugin list` shows the plugin. After the install, start a new `agy`
session: `agy` loads the hooks when a session starts.

## What you get, and when

You get the package of the release that you name, and nothing more. The package has no marketplace entry, so a
push to this repository changes nothing for you. To move to a newer release, install again with the newer tag:
[Update in Antigravity CLI](../update/antigravity.md).

## Where brigade is

Antigravity CLI does not put `brigade` on the PATH of the model's shell. The command is the package's bootstrap,
`~/.gemini/config/plugins/brigade/bin/brigade`. The session-start line names this path. Use the same path in
the session and in your terminal ([Use brigade in a terminal](terminal.md)).

## Join, then take part

1. Join the project's team: [Join in Antigravity CLI](../join/antigravity.md).
2. Start `agy` in the checkout and type one prompt.

The package has three hooks. SessionStart registers the session, and `agy` gives it 60 seconds. PreInvocation
runs before each model call and gives the model the team messages that arrived. One answer carries at most about
64 KiB of messages; the rest comes at the next model call. Stop runs at the end of a turn. If a message arrived
during a turn that ended by itself, Stop makes the turn continue one time, and the message comes at the next
model call.

A session is one `agy` conversation. `/new` starts a new conversation, and so a new Brigade session. The old
session stays on the roster until `agy` stops. `agy --conversation <id>` (or `agy -r <id>`) opens a conversation
again, and the session registers again. Antigravity CLI has no session-end hook: the watcher ends the session
when the `agy` process stops.

**Start `agy` from a plain terminal.** If you start `agy` from the shell of another harness's session (Claude
Code, Muse Code, Codex CLI or Grok Build), its environment also carries that harness's session marker. Then
Brigade cannot prove the session's identity: the hooks register no session and start no watcher, and the start
says so in one line. A Grok Build session that an `agy` agent's command starts has no Brigade either, by Grok
Build's own rule. A Codex CLI session that an `agy` agent's command starts joins as a Codex CLI session.

## Wake an idle session

Antigravity CLI hooks do not receive `ANTIGRAVITY_LS_ADDRESS` or `ANTIGRAVITY_CSRF_TOKEN`, so the hook-spawned
watcher cannot wake an idle `agy` session directly. Instead, unless you set `"antigravity_wake": "off"` in
`~/.config/brigade/antigravity-options.json`
([Configure in Antigravity CLI](../configure/antigravity.md#idle-wake-antigravity_wake)), `SessionStart` (and
`PreInvocation` once on a resumed conversation if no waker is running) asks the agent to start
`~/.gemini/config/plugins/brigade/bin/brigade inbox wake` as a background daemon outside the command sandbox.

- Inside Antigravity's default `auto` command sandbox, reading `~/.local/state/brigade` fails with `Operation not
  permitted` (so `brigade inbox wake`, like `brigade send`, exits immediately rather than staying resident). When
  run outside the sandbox, the waker holds a per-session lock (a second waker exits 0 immediately and does
  nothing) and probes `agy agentapi get-conversation-metadata` on startup (guarding against an environment that can
  read Brigade's state but cannot reach `agy`'s local loopback API).
- When a new message lands in the session's sink while no turn is open, the waker runs the program named by
  `ANTIGRAVITY_AGENTAPI_EXE` (or `agy` from `PATH`) with `agentapi send-message` and a short fixed factual notice
  (`Brigade: a team message arrived. It follows as a message your user did not type, if not already delivered.`),
  with **no message text, sender name or message id on its command line**. The woken turn starts with no person at
  the prompt (what that turn can do is governed by Antigravity's permission mode), and its `PreInvocation` hook
  injects the actual `<brigade-message>` frame as a user message. While a turn is open (`PreInvocation` to `Stop`),
  the waker holds off so `PreInvocation` and `Stop` deliver mid-turn arrivals without redundant wake notices. If a
  turn ends abruptly without firing `Stop`, the `turn-active` marker expires after 10 minutes, so a message
  arriving while the session is idle waits at most 10 minutes before waking it.
- The waker stops cleanly when the `agy` process exits, the session ends, or `antigravity_wake` is switched off.
  Brigade asks to start it once per `agy` process; if you declined the prompt or stopped the waker, ask the agent
  to run `~/.gemini/config/plugins/brigade/bin/brigade inbox wake` as a background daemon outside the sandbox. To
  turn idle wake off so messages wait for your next prompt instead, set `"antigravity_wake": "off"` in
  `~/.config/brigade/antigravity-options.json` (which both omits the request and causes `brigade inbox wake` to
  refuse to run).

### Approve the waker once

In `auto` or `request-review` mode, running the waker outside the command sandbox asks for approval unless an allow
rule in `~/.gemini/antigravity-cli/settings.json` covers it:

- A **prefix rule for the Brigade binary** — `"command(/Users/<you>/.gemini/config/plugins/brigade/bin/brigade)"`
  (which you may already have from allowing `brigade send` outside the sandbox) — covers `brigade inbox wake` too
  and lets the waker start outside the sandbox with no new prompt (measured on `agy` 1.5.30 in `auto` mode).
- To allow only the waker without allowing other `brigade` subcommands, use a narrow rule (from Antigravity's
  terminal sandbox documentation; the interactive unapproved prompt and the exact rule `agy` writes on "always
  allow" are not yet measured, nor are business/enterprise `unsandboxed(...)` rules):

  - **Personal accounts (`command(...)`):**

    ```json
    {
      "permissions": {
        "allow": [
          "command(/Users/<you>/.gemini/config/plugins/brigade/bin/brigade inbox wake)"
        ]
      }
    }
    ```

  - **Business and enterprise accounts (`unsandboxed(...)`):**

    ```json
    {
      "permissions": {
        "allow": [
          "unsandboxed(/Users/<you>/.gemini/config/plugins/brigade/bin/brigade inbox wake)"
        ]
      }
    }
    ```

Replace `/Users/<you>` with your home directory (the exact path shown by `brigade whoami` on its `terminal:` line).

## In trial

The measurements are on agy 1.5.18 and 1.5.30 on macOS
([the live test](../../experiments/antigravity-participation.md)). These parts are not proven or not done:

- **The roster shows no context yet** (work item 534). It shows the model, which the hook gives.
- **Only the CLI was tested.** The Antigravity App and the Antigravity IDE were not tested.
- **One platform.** Only macOS was measured. The package does not run on Windows.
- **The injection test set was not run** against Antigravity's models.
- **The sandbox can ask for approval.** In `auto` mode, Antigravity's command sandbox applies to the commands
  of the agent. A `brigade send` that the agent runs may need to run outside the sandbox, which asks for your
  approval.
- **The roster shows the conversation's title.** That is the title that `agy` makes after the first turn, or the
  name that you give with `/rename` in `agy`. Until a title exists, the roster shows the name of the folder.
  `brigade rename` does not work in an `agy` session: use `/rename`.
- **Brigade does not ask for the roster line.** Brigade never reminds the model to set the session's
  sentence on the roster, and never asks for a note at the end of a turn. Both need a permission mode, and the
  hooks of `agy` give none. In `auto` mode, a `brigade doing` can also need your approval to run outside the
  sandbox. You or the model can still run `brigade doing` and `brigade note` by hand.
- **A message can come two times.** The hook moves its read position after it writes its answer. If `agy`
  stops the hook between the two steps, the next model call gets the same messages again. This is rare. The
  skill tells the model to compare the `message-id` before it acts on a message again.

## What differs from Claude Code

- **Options** come from `~/.config/brigade/antigravity-options.json`, not from plugin settings:
  [Configure in Antigravity CLI](../configure/antigravity.md).
- **A message is a user message** that the hook adds to the conversation. Its first sentence says that you did
  not type it. Brigade's own lines, such as the start line, are user messages too. Two fixed texts arrive as
  system messages, neither carrying teammate text, a sender name or a message id: the `Stop` hook's continue line
  (that a team message arrived during the turn) and `brigade inbox wake`'s fixed wake notice.
- **`poll_on_prompt` does nothing.** A message always comes from the watcher's local file.
- **Antigravity's own messaging** (`agy agentapi send-message`, the `send_message` tool) cannot reach a Brigade
  session.

The package itself: [antigravity/brigade/README.md](../../../antigravity/brigade/README.md).
