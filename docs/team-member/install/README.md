# Install

Brigade installs into the harness your sessions run in. Nothing is compiled and no server is started: the package
downloads one pinned, checksum-verified binary on first use. The five harnesses are not equally far along, and
each section below opens with its status: Primary; Supported, with known gaps; or In trial.

## If you want to

| If you want to | Go to |
| --- | --- |
| install Brigade in Claude Code | [Install in Claude Code](#install-in-claude-code) |
| install Brigade in Muse Code | [Install in Muse Code](#install-in-muse-code) |
| install Brigade in Codex CLI | [Install in Codex CLI](#install-in-codex-cli) |
| install Brigade in Grok Build | [Install in Grok Build](#install-in-grok-build) |
| install Brigade in Antigravity CLI | [Install in Antigravity CLI](#install-in-antigravity-cli) |
| install Brigade on Windows | [Install on Windows](#install-on-windows) |
| run `brigade` in your own terminal, or build it from source | [Use brigade in a terminal](#use-brigade-in-a-terminal) |

## Install in Claude Code

Status: Primary. Brigade is built and proven on Claude Code first.

1. Open Claude Code in a project that uses Brigade and trust the folder when it asks.
2. Type `/plugin install brigade@brigade`. When it asks where to install, choose **user**.
3. Type `/reload-plugins`.

If step 2 shows Brigade's options instead of asking where to install, Brigade is already installed. The first
machine of a project runs `/plugin marketplace add appshapes/brigade` first.

Details: [Install in Claude Code](claude-code.md).

## Install in Muse Code

Status: In trial. It may not work for you yet: [what is not proven](muse-code.md#in-trial).

1. In a Muse session: `/plugins marketplace add brigade appshapes/brigade`, then `/plugins install brigade@brigade`.
2. Approve the hooks: `/plugins`, Installed, `brigade`, Runtime; or `muse plugins approve brigade` in a terminal.
3. Join in a terminal, then type one prompt in the session.

The same in a terminal: `muse plugins marketplace add brigade appshapes/brigade`, then `muse plugins install brigade@brigade`.

Details: [Install in Muse Code](muse-code.md).

## Install in Codex CLI

Status: Supported, with known gaps. It works, and [its gaps are named](codex.md#known-gaps).

1. In a terminal: `codex plugin marketplace add appshapes/brigade`, then `codex plugin add brigade@brigade`.
2. The next `codex` asks to trust the plugin's hooks: choose Trust all and continue (or `/hooks`, then `t`, later).
3. Join in a terminal, then open `codex` in the checkout and type one prompt.

Details: [Install in Codex CLI](codex.md).

## Install in Grok Build

Status: Supported, with known gaps. It works, and [its gaps are named](grok.md#known-gaps).

1. In a terminal: `grok plugin marketplace add appshapes/brigade`, then `grok plugin install brigade --trust` and
   `grok plugin enable brigade`. Leave the first out where `grok plugin marketplace list` already shows `brigade`.
2. Join in a terminal, then start `grok --no-leader` in the checkout and type one prompt.
3. After that first turn the session asks to arm its inbox monitor: approve the one command.

Details: [Install in Grok Build](grok.md).

## Install in Antigravity CLI

Status: In trial. It may not work for you yet: [what is not proven](antigravity.md#in-trial).

1. In a terminal: `agy plugin install https://github.com/appshapes/brigade/tree/v<version>/antigravity/brigade`,
   with a release number from the repository's Releases page.
2. Join in a terminal, then start a new `agy` session from a plain terminal in the checkout and type one prompt.
3. Approve `brigade inbox wake` outside the command sandbox (once via an allow rule in `settings.json`) so team
   messages wake the session when it is idle.

Details: [Install in Antigravity CLI](antigravity.md).

## Install on Windows

1. Install [Git for Windows](https://git-scm.com/downloads/win); Claude Code's Bash tool runs through its Git Bash.
2. In Claude Desktop's Code tab or Claude Code in a terminal, the two commands above: `/plugin install brigade@brigade`
   (choose **user**), then `/reload-plugins`.
3. If the project syncs folders: `winget install Syncthing.Syncthing`, or `syncthing.exe` from the zip on `PATH`.
4. If Windows blocks Brigade (its executables are unsigned), in PowerShell, then a new session:
   `Unblock-File -Path "$env:USERPROFILE\.claude\plugins\cache\brigade\brigade\*\bin\brigade.exe"` and
   `Unblock-File -Path "$env:LOCALAPPDATA\brigade\bin\brigade-*.exe"`; the second again once a session has
   downloaded that binary, and both after each update ([when Windows blocks Brigade](windows.md#when-windows-blocks-brigade)).

Details: [Install on Windows](windows.md).

## Use brigade in a terminal

1. In a session, `brigade whoami`; copy its `terminal:` line.
2. Run that path in your terminal with the command after it, such as `<that path> inbox release --all`. No
   symlink and no copy: both go stale at the next upgrade.
3. `go install github.com/appshapes/brigade/cmd/brigade@latest` builds the command-line tool alone: no hooks, no
   watcher, no session integration.

Details: [Use brigade in a terminal](terminal.md).
