# Muse Code: the skills a session loads, and how it is woken

`brigade sessions` follows `session.name.changed` events in Muse's own session journal on the next heartbeat,
matching the exact session ID. CONTEXT is the latest `model_completed` prompt count, including cache once,
not cumulative session or child usage. For older records without that count, native Meta input tokens are used
only with a matching run-provider record; unknown conventions stay blank. MODEL still comes from the hook-written
map. The reader uses `$HOME/.local/share/muse/sessions`: Muse strips `XDG_*` from plugin hooks, so custom data
directories are unsupported. Missing/unsupported records preserve the last known name and leave unobserved
context blank. See [format evidence, validation limits and read bounds](../../research/host-session-facts.md).

The Muse Code package (`muse/brigade/`) ships the same eighteen skills, worded for Muse. They are the model's
documentation inside a team; this page names them and says what differs from Claude Code.

| Skill | Who invokes it | What it carries |
| --- | --- | --- |
| [`muse/brigade/skills/team-messaging/SKILL.md`](../../../muse/brigade/skills/team-messaging/SKILL.md) | the model, when a team message arrives or the user asks about teammates | the command surface, the sending rules, the inbound frame, the gateways, the roster line, the notes, decisions and digest of a project with a state folder |
| [`muse/brigade/skills/sessions/SKILL.md`](../../../muse/brigade/skills/sessions/SKILL.md) | the sessions command | print the roster verbatim |
| [`muse/brigade/skills/whoami/SKILL.md`](../../../muse/brigade/skills/whoami/SKILL.md) | the whoami command | print `brigade whoami`, this session's identity, verbatim |
| [`muse/brigade/skills/join/SKILL.md`](../../../muse/brigade/skills/join/SKILL.md) | the join command | run `brigade team join --secret-file <path>` on the file the user named |
| [`muse/brigade/skills/move/SKILL.md`](../../../muse/brigade/skills/move/SKILL.md) | the move command, and the model when the team's administrator asks to move the team to a Brigade server | ask the administrator for the server's URL and the paths it needs, never a secret's content; run the one command of a move, `brigade team move --to <url> --secret-file <path>`, and print what it printed; turn the team's board on too when the administrator says so; the members run nothing |
| [`muse/brigade/skills/update/SKILL.md`](../../../muse/brigade/skills/update/SKILL.md) | the update command | refresh the marketplace, remove and reinstall the package (the person approves the hooks), then a new session; a clone install pulls and updates |
| [`muse/brigade/skills/setup/SKILL.md`](../../../muse/brigade/skills/setup/SKILL.md) | a person asking how to set Brigade up | the human's procedures, and that the `move` skill moves a team to a server |
| [`muse/brigade/skills/email/SKILL.md`](../../../muse/brigade/skills/email/SKILL.md) | the email command | one `brigade send` to the mail gateway |
| [`muse/brigade/skills/slack/SKILL.md`](../../../muse/brigade/skills/slack/SKILL.md) | the slack command | one `brigade send` to the Slack gateway |
| [`muse/brigade/skills/msteams/SKILL.md`](../../../muse/brigade/skills/msteams/SKILL.md) | the msteams command | one `brigade send` to the Microsoft Teams gateway |
| [`muse/brigade/skills/quiet/SKILL.md`](../../../muse/brigade/skills/quiet/SKILL.md) | the quiet command | make this one session quiet with `brigade inbound hold`, the roster line and a standing instruction; `off` returns it |
| [`muse/brigade/skills/subscribe/SKILL.md`](../../../muse/brigade/skills/subscribe/SKILL.md) | the subscribe command | subscribe the user's own label to the project's digest with `brigade report subscribe`, or remove it with `unsubscribe`; nobody else's entry |
| [`muse/brigade/skills/work-items/SKILL.md`](../../../muse/brigade/skills/work-items/SKILL.md) | the work-items command | print the Brigade Board, the team's board of work items, verbatim |
| [`muse/brigade/skills/work-item/SKILL.md`](../../../muse/brigade/skills/work-item/SKILL.md) | the work-item command, and the model when the user asks about a work item | read, add or change one work item, name, rename, hide or unhide the board's lists, or turn the team's board on when the user asks, with one `brigade work-item` command |
| [`muse/brigade/skills/work-item-start/SKILL.md`](../../../muse/brigade/skills/work-item-start/SKILL.md) | the work-item-start command | take a work item and work it through, then remove its scratch, comment and move it; with other sessions of the user's named after the number, lead them as followers, each with a part of its own |
| [`muse/brigade/skills/work-item-next/SKILL.md`](../../../muse/brigade/skills/work-item-next/SKILL.md) | the work-item-next command | say which work item to take next and why, from the board and the roster; it changes nothing |
| [`muse/brigade/skills/board-people/SKILL.md`](../../../muse/brigade/skills/board-people/SKILL.md) | the board-people command, and the model when the user asks who is who on the board | say who the people of the board are and who opens it in a browser, with the `brigade board` commands, on the user's own ask alone |
| [`muse/brigade/skills/project/SKILL.md`](../../../muse/brigade/skills/project/SKILL.md) | the project command, and the model when the user asks what a product must do or what holds | read or change what a product is to do, which of it holds and what each release carried, with `brigade project`, `brigade requirement` and `brigade release`; whether a requirement holds is only ever the user's word |
| [`muse/brigade/skills/decision/SKILL.md`](../../../muse/brigade/skills/decision/SKILL.md) | the decision command, and the model when the user asks why something was decided or decides something | read or write down what was decided, what was turned down and why, and whose word it was, with `brigade decision`; whose word it is always has to be said, and a person's is only what they gave |

What differs from Claude Code:

- **The first prompt.** Muse runs Brigade's SessionStart hook at the first prompt of a session, not at launch. That
  prompt registers the session and prints two lines: the session's name and team, and an instruction to arm Muse's
  Monitor tool, once, persistent, immediate wake, on `brigade inbox follow`. Arm it. The end of the first turn asks once
  more: when the monitor runs already, do nothing. Where Brigade's program is not
  downloaded yet, the first prompt only starts the download, and the next one does all this. Until it is armed, the session is a mailbox; a resumed session (`muse resume`) needs its first prompt again, and so does one after
  `/clear`; `/compact` needs nothing. After a resume, and after a `/clear`, the monitor also brings what waited before it.
- **Delivery is a file.** The watcher appends each frame to `~/.local/state/brigade/inbox/<session>/<watcher>.ndjson`
  and `brigade inbox follow` prints each record between a `Brigade: team message <id> follows` line and a
  `Brigade: end of message <id>` line. The monitor wakes the session about 0.2 s after a record lands. The frame is
  the same as Claude Code's but for one sentence: Muse's own session messaging cannot reach a Brigade session.
- **The command.** `brigade` is the bootstrap the session-start line names (under Muse's plugin cache): run it by
  that path; the bare word works only where the person put it on PATH themselves. Options come from
  `~/.config/brigade/muse-options.json`, not from plugin settings.
- **Approval.** What a message can make you do is decided by Muse's approval policy: the approval judge and the
  sandbox under the default profile, nothing under `--yolo`. The hooks see no Claude settings, so the
  `crossSessionInbound` layer does not exist here; `team_inbound` in the options file is the one knob.
- **Measured limits** are in [docs/security.md, section 15](../../security.md#15-muse-code-sessions): the injection
  test set has not been run against Muse's model.
