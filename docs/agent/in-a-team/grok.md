# Grok Build: skills and the inbox monitor

The package serves main-session direct TUIs launched with `grok --no-leader`. SessionStart registers a full
native UUID, canonical cwd and actual TUI PID/start token. A new native session or load creates a fresh
receiver incarnation; repeated new hooks and watcher-only replacement keep the same receiver and monitor state.
Grok hook transactions are serialized by actual TUI PID and native UUID, including initial prompt retry.
Startup `systemMessage` is UI-only. UserPromptSubmit maintains registration/watcher state and prints no frames.
A genuine Stop offers one setup continuation; its marker and recursion guard prevent repeated attempts.

The package (`grok/brigade/`) ships the same eighteen skills as the other four, worded for Grok Build; a user
invokes one as `/brigade:<name>`. `team-messaging`, `setup` and `update` are the other packages' text since
work item 383, with Grok Build's own monitor sections kept. Where `brigade whoami` prints `strict: on`, the
member set the option `grok_strict`, and the three skills hold back as they did before work item 377: a doing
line is published only when Brigade asks for one, a gateway send is one the user authorized, and an update runs
when the user requests it ([ADR 0021](../../decisions/0021-open-grok-builds-unmeasured-refusals-behind-one-option.md)).

| Skill | Purpose |
| --- | --- |
| [`grok/brigade/skills/team-messaging/SKILL.md`](../../../grok/brigade/skills/team-messaging/SKILL.md) | team messaging: the command surface with `send --member`, the sending rules and what `brigade send` prints, the roster line, notes, decisions and the digest, the gateways, arming the inbox monitor and reading a frame in pages, the inbound frame, and the errors |
| [`grok/brigade/skills/sessions/SKILL.md`](../../../grok/brigade/skills/sessions/SKILL.md) | sessions: print the roster verbatim |
| [`grok/brigade/skills/whoami/SKILL.md`](../../../grok/brigade/skills/whoami/SKILL.md) | whoami: print `brigade whoami`, this session's identity, verbatim |
| [`grok/brigade/skills/join/SKILL.md`](../../../grok/brigade/skills/join/SKILL.md) | join: run `brigade team join --secret-file <path>` on the file the user named |
| [`grok/brigade/skills/move/SKILL.md`](../../../grok/brigade/skills/move/SKILL.md) | move: ask the team's administrator for the server's URL and the paths it needs, never a secret's content, then run the one command of a move, `brigade team move --to <url> --secret-file <path>`, and print what it printed; turn the team's board on too when the administrator says so; the members run nothing |
| [`grok/brigade/skills/update/SKILL.md`](../../../grok/brigade/skills/update/SKILL.md) | update: refresh the marketplace and update the plugin, then have the user reload or start a new session |
| [`grok/brigade/skills/setup/SKILL.md`](../../../grok/brigade/skills/setup/SKILL.md) | setup: how a person creates a team, installs the package, joins, leaves and uninstalls, with every command and never a secret in the chat |
| [`grok/brigade/skills/email/SKILL.md`](../../../grok/brigade/skills/email/SKILL.md) | email: send a text to an email address through the team's mail gateway |
| [`grok/brigade/skills/slack/SKILL.md`](../../../grok/brigade/skills/slack/SKILL.md) | slack: send a text to a person or a channel through the team's Slack gateway |
| [`grok/brigade/skills/msteams/SKILL.md`](../../../grok/brigade/skills/msteams/SKILL.md) | msteams: send a text to a person or a channel through the team's Microsoft Teams gateway |
| [`grok/brigade/skills/quiet/SKILL.md`](../../../grok/brigade/skills/quiet/SKILL.md) | quiet: make this one session quiet, and return it |
| [`grok/brigade/skills/subscribe/SKILL.md`](../../../grok/brigade/skills/subscribe/SKILL.md) | subscribe: the user's own opt-in to the digest, and `off` |
| [`grok/brigade/skills/work-items/SKILL.md`](../../../grok/brigade/skills/work-items/SKILL.md) | work-items: print the Brigade Board, the team's board of work items, verbatim |
| [`grok/brigade/skills/work-item/SKILL.md`](../../../grok/brigade/skills/work-item/SKILL.md) | work-item: read, add or change one work item, name, rename, hide or unhide the board's lists, or turn the team's board on when the user asks |
| [`grok/brigade/skills/work-item-start/SKILL.md`](../../../grok/brigade/skills/work-item-start/SKILL.md) | work-item-start: take a work item and work it through; with other sessions of the user's named after the number, lead them as followers, each with a part of its own |
| [`grok/brigade/skills/work-item-next/SKILL.md`](../../../grok/brigade/skills/work-item-next/SKILL.md) | work-item-next: say which work item to take next and why, from the board and the roster; it changes nothing |
| [`grok/brigade/skills/board-people/SKILL.md`](../../../grok/brigade/skills/board-people/SKILL.md) | board-people: say who the people of the board are and who opens it in a browser, on the user's own ask alone |
| [`grok/brigade/skills/project/SKILL.md`](../../../grok/brigade/skills/project/SKILL.md) | project: read or change what a product is to do, which of it holds and what each release carried, with `brigade project`, `brigade requirement` and `brigade release`; whether a requirement holds is only ever the user's word |
| [`grok/brigade/skills/decision/SKILL.md`](../../../grok/brigade/skills/decision/SKILL.md) | decision: read or write down what was decided, what was turned down and why, and whose word it was, with `brigade decision`; whose word it is always has to be said, and a person's is only what they gave |

Use `brigade whoami --json` to obtain this incarnation's safely quoted absolute `monitor_command` and exact
`monitor_description`. Inspect native tasks before arming; only an exact running monitor command confirms
readiness. Installed task snapshots lack the command; even an exact incarnation description remains unverified.
A clipped description, another monitor, an ARMED banner or an attempt marker proves nothing.
Call the native monitor with only `command`, `description`, `persistent:true`; do not assume `wake_delay_ms`.
Normal permissions may ask once. If denied, failed, paused or unverified, report the state and wait for the
user's explicit retry; do not loop, grant trust, change permissions or substitute a different command.

The watcher locally injects by private sink append/close, with protocol-v1 ACK parity with Muse. This can
happen while unarmed. Each receiver incarnation has its own retained sink directory; the follower drains all
its watcher files in order. Hints contain no bodies and coalesce at most once per five seconds. Use the verified
bootstrap's `inbox read [--cursor <last_next_cursor>]`; keep reading until `caught_up:true`, including after a
frame ends. Issue one bounded read per tool call and read its entire unfiltered response, including every
`frame_chunk`, in model context before requesting the next page. No shell/script loops, batching, piping,
filtering, metadata-only summaries or temporary-file/grep/regex shortcuts may replace reading the full
untrusted frame in order. Each complete JSON envelope is at most 1,800 UTF-8 bytes, including its newline.
This leaves margin below the measured native 2,000-column wrap: a 17,547-byte frame was read whole in 24
pages under it ([measured](../../experiments/grok-participation.md#installed-package-acceptance-checkpoint)).
Check `page_complete`, frame ID/digest, length and byte offsets; handle a frame only after reading all its
ordered chunks.
Retry a clipped page with the same cursor; do not guess content or advance. Keep the EOF cursor for future
appends. Reads never release held messages or ACK. Dropped intermediate hints do not lose retained records;
a lost final hint may delay retrieval until another hint or explicit retry. The installed package was accepted
with this hint and read envelope on macOS arm64, and a message was read and answered on Linux. On macOS
a session woke after 67 minutes of quiet. A deliberate loss of hints is not measured.

The generated command restores the native UUID missing from monitor children. The helper is read-only,
checks registration, actual TUI liveness and bounded process ancestry, and stops on identity replacement or
closed output. `inbox read` writes down each frame whose final cursor you handed back, and a read with no cursor goes on
after them, also after a resume: the next frame can come again, so deduplicate by message ID within the conversation. Never claim
exactly-once processing or interpret ACK as model read. A resume takes over what the session's ended processes had not
read, whether they were closed or killed. What a Brigade before ADR 0106 wrote stays where it is.
Hold/refuse still prevent append/ACK. No native leader transport or history restoration is used.
