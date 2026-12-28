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

A team message starts a turn in an idle `agy` session, with nobody at the prompt. What that turn can do is decided by
Antigravity's permission mode and your allow rules. To have messages wait for your next prompt instead, set
`"antigravity_wake": "off"` ([Configure in Antigravity CLI](../configure/antigravity.md#idle-wake-antigravity_wake)).

- **The agent starts a small background process**, `brigade inbox wake`, outside the command sandbox: Brigade asks for
  it at the start of a session, and once when you resume a conversation in a new `agy`. Inside the sandbox it cannot
  run. `agy` lists it below the prompt as a running task.
- **It wakes the session with a short fixed notice**, which has no message text and no sender's name. The message
  itself follows as a user message. While a turn runs the waker holds off, because the message comes at the next model
  call anyway.
- **It ends with the `agy` process.** A second one in the same `agy` changes nothing. If you stopped it or declined
  it, ask the agent to run `~/.gemini/config/plugins/brigade/bin/brigade inbox wake` as a background daemon outside
  the sandbox.
- **After `/new`, the old conversation still wakes.** Its turn runs in the background and the conversation in front
  does not show it.
- **After you cancel a turn with Escape**, a message can wait up to 10 minutes before it wakes the session. The same is
  true when one command or approval prompt stays open for more than 10 minutes: the message can then wait for your next
  prompt.

### Approve the waker once

In `auto` mode, the default on a personal account, Antigravity checks the command itself and started the waker with no
prompt (agy 1.6.4, macOS). On Linux one of two sessions asked. In `request-review` mode `agy` asks. Its choice "always allow" writes a rule for **every**
`brigade` command, `brigade send` included, so a woken turn can then send messages with no prompt.

To allow the waker alone, choose "Yes" there and put this rule (Antigravity's documented form; only the rule for the
whole binary was measured) in `~/.gemini/antigravity-cli/settings.json`, with
your home directory for `/Users/<you>`:

```json
{
  "permissions": {
    "allow": [
      "command(/Users/<you>/.gemini/config/plugins/brigade/bin/brigade inbox wake)"
    ]
  }
}
```

On a business or enterprise account, Antigravity's documentation has `unsandboxed(...)` in the place of
`command(...)`. That form was not measured.

## In trial

The measurements are on agy 1.5.18, 1.5.30 and 1.6.4 on macOS, and on 1.6.4 on Linux
([the live test](../../experiments/antigravity-participation.md)). These parts are not proven or not done:

- **The roster shows no context yet** (work item 534). It shows the model, which the hook gives.
- **Only the CLI was tested.** The Antigravity App and the Antigravity IDE were not tested.
- **Linux is measured on one system.** On Ubuntu 24.04 (x86_64, agy 1.6.4, 2026-12-28) the released 0.71.0 was installed, the machine
  joined a team, an idle session woke at a message, and a session wrote to each of the five harnesses and got a message from each ([the report](../../experiments/messages-between-the-five-harnesses.md)). That machine allowed
  unprivileged user namespaces, which Ubuntu 24.04 restricts by default. The package does not run on Windows.
- **The injection test set was not run** against Antigravity's models.
- **The sandbox can ask for approval.** In `auto` mode, Antigravity's command sandbox applies to the commands
  of the agent. A `brigade send` that the agent runs has to run outside the sandbox, which can ask for your
  approval. A turn that a message started waits at that prompt until you come back.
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
