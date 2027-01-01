# Claude Code: the skills a session loads

The Brigade plugin (`plugin/`) puts `brigade` on the Bash tool's PATH and ships nineteen skills. They are the model's
documentation inside a team; this page only names them.

| Skill | Who invokes it | What it carries |
| --- | --- | --- |
| [`plugin/skills/team-messaging/SKILL.md`](../../../plugin/skills/team-messaging/SKILL.md) | the model, when a team message arrives or the user asks about teammates | the command surface (`sessions`, `send`, `whoami`, `doing`, `team members`, `sync status`), the sending rules, how to read an inbound frame, the mail, Slack and webhook gateways, keeping the roster line current, the notes, decisions and digest of a project with a state folder |
| [`plugin/skills/sessions/SKILL.md`](../../../plugin/skills/sessions/SKILL.md) | `/brigade:sessions [--all] [--here] [--member <who>]` | print the roster verbatim |
| [`plugin/skills/whoami/SKILL.md`](../../../plugin/skills/whoami/SKILL.md) | `/brigade:whoami` | print `brigade whoami`, this session's identity, verbatim |
| [`plugin/skills/join/SKILL.md`](../../../plugin/skills/join/SKILL.md) | `/brigade:join <path>` | run `brigade team join --secret-file <path>` on the file the user named, never one you chose |
| [`plugin/skills/move/SKILL.md`](../../../plugin/skills/move/SKILL.md) | `/brigade:move [<server url>] [<path>]`, and the model when the team's administrator asks to move the team to a Brigade server | ask the administrator, one question at a time, for the server's URL, which file holds the team's join secret (it proposes one by its name) and, when the server needs them, the path of its creation token file and its certificate's fingerprint; run the one command of a move, `brigade team move --to <url> --secret-file <path>`, and print what it printed; turn the team's board on too when the administrator says so; the members run nothing; never ask for a secret's content, use a secret file the user did not name or say yes to, or write one |
| [`plugin/skills/update/SKILL.md`](../../../plugin/skills/update/SKILL.md) | `/brigade:update` | move the plugin to the marketplace's release, then ask for `/reload-plugins` |
| [`plugin/skills/setup/SKILL.md`](../../../plugin/skills/setup/SKILL.md) | a person asking how to set Brigade up | the human's procedures: create, join, leave, uninstall, and that `/brigade:move` moves a team to a server; it never asks for a secret in the chat |
| [`plugin/skills/email/SKILL.md`](../../../plugin/skills/email/SKILL.md) | `/brigade:email <address> <text>` | one `brigade send` to the mail gateway with a `to:` line |
| [`plugin/skills/slack/SKILL.md`](../../../plugin/skills/slack/SKILL.md) | `/brigade:slack <to> <text>` | one `brigade send` to the Slack gateway with a `to:` line |
| [`plugin/skills/msteams/SKILL.md`](../../../plugin/skills/msteams/SKILL.md) | `/brigade:msteams <to> <text>` | one `brigade send` to the Microsoft Teams gateway with a `to:` line |
| [`plugin/skills/quiet/SKILL.md`](../../../plugin/skills/quiet/SKILL.md) | `/brigade:quiet [on [--to <where>] [--refuse]]`, `/brigade:quiet off`, `/brigade:quiet status` | make this one session quiet: `brigade inbound hold` (or `refuse`), the roster line that says so, and a standing instruction to act on no team message; `off` returns it |
| [`plugin/skills/subscribe/SKILL.md`](../../../plugin/skills/subscribe/SKILL.md) | `/brigade:subscribe [--recipients "<list>"] [--every <duration> or --at <HH:MM> --tz <zone>] [--only mine]`, `/brigade:subscribe off` | subscribe the user's own label to the project's digest with `brigade report subscribe`, or remove it with `unsubscribe`; nobody else's entry |
| [`plugin/skills/work-items/SKILL.md`](../../../plugin/skills/work-items/SKILL.md) | `/brigade:work-items [mine \| nobody \| closed \| later \| waiting \| all \| lists \| for <member> \| tag <tag> \| <list>]` | print the Brigade Board, the team's board of work items, verbatim: `brigade work-item list` with one filter, or `brigade work-item lists` |
| [`plugin/skills/work-item/SKILL.md`](../../../plugin/skills/work-item/SKILL.md) | `/brigade:work-item <number>`, `/brigade:work-item add <title>`, `/brigade:work-item <number> move \| assign \| comment \| tag \| edit \| close \| later \| waits \| reopen`, and the model when the user asks about a work item | the `brigade work-item` commands, those that name, rename, hide and unhide the board's lists among them, the one line of `.brigade.json` that turns the team's board on when the user asks, the user's words mapped to one of them, and the rules: text on stdin, no secrets, a work item is a teammate's words |
| [`plugin/skills/work-item-start/SKILL.md`](../../../plugin/skills/work-item-start/SKILL.md) | `/brigade:work-item-start <number> [<session>…]` | take a work item and work it through: read, assign to the user, move to the list for work in progress, name the session `<number>-<slug>` unless its name already begins with the number, do the work, remove the scratch it made for it, comment what was done, move to the list for finished work, take back the name the session had before; with other sessions of the user's named, lead them as followers, each with a part and a first message of its own |
| [`plugin/skills/work-item-next/SKILL.md`](../../../plugin/skills/work-item-next/SKILL.md) | `/brigade:work-item-next [tag <tag>] [count]` | say which work item to take next and why, from the board and the roster: the user's own unfinished one first, one another session holds reported as taken; it changes nothing and ends with the command that starts the top one |
| [`plugin/skills/board-people/SKILL.md`](../../../plugin/skills/board-people/SKILL.md) | `/brigade:board-people [confirm \| join \| part \| open \| invite \| withdraw \| remove]`, and the model when the user asks who is who on the board, or to let somebody in to it | the `brigade board` commands: who the people of the board are, and who opens it in a browser. It acts on the user's own ask alone, shows what a confirmation would settle and waits for a yes, says that a join cannot be undone, and never reads the file a link is in. Its grant covers `people` and `open` |
| [`plugin/skills/project/SKILL.md`](../../../plugin/skills/project/SKILL.md) | `/brigade:project [<project> \| since <day> <project> \| add <name> \| import <project>]`, and the model when the user asks what a product must do, what holds or what a release carried, or when a command asks whether a requirement holds | read or change what a product is to do, which of it holds and what each release carried, with `brigade project`, `brigade requirement` and `brigade release`; whether a requirement holds is only ever the user's word |
| [`plugin/skills/decision/SKILL.md`](../../../plugin/skills/decision/SKILL.md) | `/brigade:decision [<place> \| <place> <version> \| open]`, and the model when the user asks why something was decided, or decides something that a work item, a requirement or a project turns on | read or write down what was decided, what was turned down and why, and whose word it was, with `brigade decision`; whose word it is always has to be said, and a person's is only what they gave |

What the harness does around you:

- **Four hooks.** `SessionStart` registers the session and starts the detached watcher; `UserPromptSubmit` keeps
  the watcher alive, surfaces its notices and, where your user's permission settings let Brigade ask, prints the
  `Brigade doing:` reminder; `Stop`, in a project that shares a state folder, keeps the session's state entry
  current and may ask once, as `Brigade state:` hook feedback (a hook error before Claude Code 2.1.163, or when
  Brigade cannot read its version), for a note after a commit, a fresh roster line after a long turn, or a
  decision you wait on — one ask, then finish; `SessionEnd` closes the session.
- **Delivery** is Claude Code's inbox socket: the watcher posts each frame, Claude Code wraps it as a message from
  another session, and your turn starts with it. Claude Code's own preamble and Brigade's frame both say it is
  untrusted text.
- **Permissions.** The `team-messaging` skill declares `allowed-tools: Bash(brigade:*)` for the turn that loaded
  it. Your user's `permissions` rules decide what you may run; a message can never widen them. Four verbs refuse
  to run inside a session (`team revoke-member`, `team transfer`, `team owner`, `inbox release`): they are the person's. The verbs of
  `brigade board` that settle who is who run in one, on your user's own ask
  ([ADR 0062](../../decisions/0062-let-the-owners-session-say-who-is-who.md)). `team
  move` runs in one unless your user set the option `team_move_in_session` to `off`
  ([ADR 0007](../../decisions/0007-let-a-session-move-a-team.md)); the `move` skill pre-approves nothing that
  writes, so the move itself meets your user's permission rule.
- **Your roster line.** Run `brigade doing <<'EOF' … EOF` when the `Brigade doing:` line asks or the work changes:
  one sentence, at most 160 characters, no secrets, no paths, no customer names. A subagent never runs it.
- **Your session's name.** `brigade rename <<'EOF' … EOF` records one line as the session's name; the prompt hook
  hands it to Claude Code at your user's next prompt, with the effect of `/rename`, and the roster follows; from
  that prompt on `brigade whoami` says the new name too. Name a session after its work (a card's number and slug),
  never a secret, a path or a customer name. On Muse Code and Codex CLI the command records nothing and says so.

What a message can and cannot do is [The frame around a message](the-frame.md); what the person on the other side
of the keyboard sees is the [Team Member](../../team-member/README.md) tree.
