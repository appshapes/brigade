# 0086. Offer early Codex registration through the status line

- **Status:** Accepted
- **Date:** 2026-12-27
- **Supersedes:** none

## Context

Codex CLI runs SessionStart on the first turn. A teammate cannot send that turn through Brigade until the
session registers. The queue already accepts a message for the idle thread. Codex starts a configured MCP
server even when the person declines hook trust.

## Decision

Keep first-turn registration by default. A person can configure a local Brigade MCP server and select its
status line separately. Allow that process to run before hook trust and check consent locally. Use only the
thread id and working directory from status data. Discard unrelated fields without logging or forwarding them.

Require the local daemon that started the provider, an idle interactive thread in the same trusted workspace,
the user's provider selection and all three trusted, enabled Brigade plugin hooks for that thread before
contacting a team. On uncertainty leave registration to the hooks. Use the same session key, watcher, inbound
policy and end handling. Neither install the provider automatically nor grant trust.

## Alternatives considered

We requested a native attach event. Waiting for it leaves idle terminals unreachable. A daemon observer sees
other threads and a quit terminal can still look idle. A launcher could not resume an empty thread. Sending a
dummy prompt would start a model turn.

## Evidence

On 2026-12-27, in an isolated home on macOS with Codex CLI 0.180.0, the selected provider saw distinct ids in
two terminals in one checkout. Resume kept the id and /new changed it. Declining hook trust left the roster
empty. A real message through a local REST test team reached the intended idle terminal before a typed prompt.
The watcher pid survived the first turn. Stopping the isolated daemon took the sessions offline. No model
credentials were used. Linux was not measured. Windows has no peer check here and skips early registration.

## Consequences

The provider takes the custom footer and sees extra account, usage, model and workspace data. Local checks
can also receive configuration and thread previews. A teammate can start the first turn under the person's
existing permissions before they type. Quitting a terminal still need not end its thread. Changes to the
local control socket, response fields or plugin commands can disable early registration. Prefer a native
trusted attach event when available.

## References

- Work item 662 and work item 663, owner decision 7101c529 approving the proposal as described.
- [Security, section 16](../security.md) and [Codex installation](../team-member/install/codex.md).
- [Request to OpenAI](https://github.com/openai/codex/issues/52907#issuecomment-8122803115).
