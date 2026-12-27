# Update in Codex CLI

Codex installs the package from the `brigade` marketplace, which names the package of the last published
release ([What you get, and when](../install/codex.md#what-you-get-and-when)). So there is something to update
to only after a release, and Codex takes it by itself at a start. To take it at once, refresh the marketplace's
snapshot and install again:

```sh
codex plugin marketplace upgrade brigade
codex plugin add brigade@brigade
```

then start a new session and type one prompt. A running session keeps the version it started with, and nothing a
session's model can run replaces it. Between two releases the two commands change nothing in the installed
package, whatever was pushed to this repository meanwhile.

Codex asks you to review Brigade's hooks again once for the release: choose **Trust all and continue**
([Trust the hooks](../install/codex.md#trust-the-hooks)). Until you do, the plugin hooks stay off. A start that
fetched the changed package itself may not ask and show `Hook failed: plugin contents changed; hook approval
required` at your prompt instead (measured 2026-11-23): quit and start Codex again, and it asks.

The bootstrap under Codex's plugin cache carries the version in its path, so the path your terminal runs changes
with every update: run `brigade whoami` in a new session and copy its `terminal:` line
([Use brigade in a terminal](../install/terminal.md)). A `~/.local/bin/brigade` symlink from an earlier release
points at the old version; remove it. `brigade version` afterwards confirms the new pin.

If you configured the [optional status line](../install/codex.md#register-before-the-first-prompt), its
server can still start before hook trust. It has a separate versioned path. After the first prompt, change
`mcp_servers.brigade_status.command` in your Codex config to the new compiled binary as in step 1 of the
setup and restart Codex. The plugin update does not change this setting.
