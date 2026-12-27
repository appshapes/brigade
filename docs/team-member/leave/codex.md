# Uninstall from Codex CLI

1. [Leave the team](leave-the-team.md), steps 1 and 2, for each team on this machine, in a terminal.
2. If you set up the [optional status line](../install/codex.md#register-before-the-first-prompt), remove
   `[mcp_servers.brigade_status]` and its entries from your Codex config. Remove the Brigade
   `status_line_provider` setting under `[tui]` or restore your previous choice. Restart Codex.
3. `codex plugin remove brigade@brigade`; `codex plugin marketplace remove brigade` removes the marketplace too.
4. Remove a `~/.local/bin/brigade` symlink if you made one (earlier releases prescribed it).
5. [Leave the team](leave-the-team.md), steps 3 and 4: the state, the cached binaries, then the credential store.
   `~/.config/brigade/codex-options.json` goes with the credential store.

A Codex session that is still open keeps its watcher until the session ends; nothing arrives once the watcher has
closed the session.
