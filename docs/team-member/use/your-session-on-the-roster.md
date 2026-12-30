# Know what teammates see about your session

Every active member of the team, and whoever runs its backend, sees each session's name, state, your label, its
model identity and context occupancy, its Brigade version, the repository name, and one sentence about its work.
Never sent: your host's native session id, your working directory, your hostname, your username, your transcript or
the path to it.

## The sentence under your row

Your session's **own model** writes it with `brigade doing`: one present-tense sentence of at most 160 characters
on stdin, refused when empty, not UTF-8, longer than that, shaped like a credential or naming a path on your
machine; `brigade doing --clear` removes it. Brigade reads nothing about your work for it: not your prompts, not
your transcript. What keeps the model at it is a fixed line the prompt hook prints, at most once per ten minutes,
saying the line is blank or due again only if the work has changed. You never see that line as it happens; the
first thing you see is a `brigade doing` call in your transcript, like any other command the model runs.

The line lives inside one conversation: blank after a new session, `claude --resume` and `/clear`; kept across
`/compact` and a watcher restart; kept on the closed record for the backend's retention (7 days) once the
session ends, where `brigade sessions --all` shows it as `offline`.

**In the board's app** the sentence is read by people too. On a Brigade server whose team opens
[the board in a browser](board-in-a-browser.md), it stands under your name on the page `People`, and on each open work item in Doing whose number it names, with whose session it is
and how long ago it was written, for everybody who is let in there, with a session or without. So begin it with the number: `41: the export is
written; its test waits for the new server.` It goes from the work item when the sentence turns to other work or the work item leaves Doing, and from both when the session
ends. `People` shows every sentence of yours, also one that names no work item, and counts a session that has none. While the
board does not know yet who you are, which an owner of the team settles, your sessions are not on that page.

**Where Brigade asks the model.** Only where the settings it can read say the call will neither raise a dialog
nor be denied: always in `bypassPermissions`; in `default`, `acceptEdits` and `dontAsk` only under an `allow`
rule that covers the verb exactly (`Bash(brigade:*)` or `Bash(brigade doing:*)`); never in `plan`, `auto` or
`claude -p`, and never where an ask or deny it can see matches `brigade doing`. So a Manual-mode member with no
rule is never asked and has a blank line, and one line in your user settings changes that:

```json
{ "permissions": { "allow": ["Bash(brigade doing:*)"] } }
```

**In Codex CLI** the hook is given the same words (measured on Codex CLI 0.166.0): `bypassPermissions` under
"Full Access" of `/permissions` and in a session launched with `--dangerously-bypass-approvals-and-sandbox`, and
`default` under "Ask for approval", which is the default profile, under "Approve for me" and under "Read Only".
Brigade reads no setting of Codex's, so no rule can stand for an `allow` there: a Codex CLI session is reminded of
its sentence under `bypassPermissions` alone. There, in a project that shares a state folder, it is also asked at
its next prompt for a note after a commit, or to refresh a sentence gone stale over a long turn: Codex CLI runs
no hook at the end of a turn. Under the other three choices its line stays blank unless you ask the model to set
it.

**In Grok Build** the words are the same again (measured on Grok Build 1.0.92): `bypassPermissions` under
always-approve, `default` where no mode is shown, `plan`, and `auto` under auto-review. Grok Build shows the
model nothing that a prompt hook prints, so there the line comes at the end of a turn, as the answer of
Brigade's Stop hook: under always-approve, once the first turn has armed the inbox monitor, at most once in ten
minutes, and each time it takes one more turn of the model. In a project that shares a state folder a turn's
end says one thing, the ask for a note when that is due, else this line. Under the other three modes the line
stays blank unless you ask the model to set it
([ADR 0034](../../decisions/0034-say-the-roster-line-reminder-from-grok-builds-stop-hook.md)).

**In Antigravity CLI** Brigade never asks. The hook documents of `agy` carry no permission mode, so Brigade
cannot tell whether the call will prompt. In `auto` mode a `brigade doing` can also need approval to run outside
the sandbox. The line stays blank unless you ask the model to set it.

**To stop it:** set `share_doing` to `false` (from the next session start the line is blanked, the reminders stop
and `brigade doing` refuses), run `brigade doing --clear`, put an ask or deny on `Bash(brigade doing*)` in your
settings, or answer No to the harness's dialog where one is raised. What the refusals cannot recognise (a
hostname, a person's or a customer's name, your account email when `label` is `none`) and the settings Brigade
cannot see: [docs/security.md, section 2](../../security.md#2-the-person-who-runs-the-backend-can-read-everything)
and [section 5](../../security.md#5-sending-what-the-ask-and-deny-rules-stop-and-what-they-miss).

## Names, models and context by host

The watcher reads local host records at each heartbeat. Claude Code supplies model and context from its
transcript and the name from its session registry. From the transcript Brigade also reads what became of its own
messages; nothing of that is sent but that a message arrived, and that the session holds or refuses them. Muse Code and Codex CLI supply names and context from their
own history, matched by exact native session ID; their model still comes from the hook-written session map.
Grok Build supplies the name from that session's `summary.json` title and the model from that file's
`current_model_id`, matched by the same native session id and the working directory the session was launched
in. Its context stays blank.
Antigravity CLI supplies the name from the conversation's title in its `annotations/<conversation id>.pbtxt`
and the context from the token counts in the conversation's own transcript. Its model comes from the hook's document.
Only the roster name and the two derived facts, model and context, are shared. File contents and paths stay local.

| Host | Name changes | CONTEXT |
| --- | --- | --- |
| Claude Code | Registry updates, including `/rename` | Latest assistant input plus cache creation and cache reads |
| Muse Code | Journal `session.name.changed`, next heartbeat | Latest model completion's counted-once prompt tokens; native Meta input count as a fallback |
| Codex CLI | Thread title index, next heartbeat | Latest rollout `token_count` input tokens, including cache once |
| Grok Build | `summary.json` `generated_title`, at registration and the next heartbeat | Blank |
| Antigravity CLI | `annotations/<conversation id>.pbtxt` title, including `/rename`, next heartbeat | Latest model response's input plus cache reads |

CONTEXT is the last reported input context, not lifetime usage, output tokens or a percentage of the model's
window. Compaction can reduce it. Until a supported usage record exists it stays blank; temporarily missing
records keep the last known values. Reads are bounded, so unusually large or unsupported records may be skipped.
Codex 0.163.0's paginated mode still writes the supported rollout events; page-only/database-only histories are
unsupported. Muse custom data directories are unsupported because its plugin hooks do not receive the original
XDG data setting. Details: [Muse](../../agent/in-a-team/muse-code.md), [Codex](../../agent/in-a-team/codex.md).

Codex CLI's terminal title is not the session's name. By default Codex titles the tab with the thread's name,
then ` | ` and the folder name of the repository's root (of the working directory, outside a repository): a session
renamed to `reviewer` in a checkout folder `brigade` is titled `reviewer | brigade` there and listed as `reviewer`
here. Codex stores the name alone, and that is what the roster carries. The REPO column is Brigade's own label
([below](#the-repository-name)), by default the `origin` remote's name, so it can differ from Codex's folder name
in a checkout that is not named after its remote. `/title` in Codex, or `tui.terminal_title` in its
`config.toml`, chooses what the title shows (`["thread-name"]` is the name alone); Brigade neither reads nor sets
it. Measured in [the terminal title experiment](../../experiments/codex-terminal-title.md).

## Naming your session from inside it

A Claude Code session is named by you: `/rename <name>` while it runs, or `claude -n <name>` when you start it. Its
model can ask for a name too. `brigade rename` takes one line on stdin, at most 200 characters (Claude Code's own
cap), refused when empty, not UTF-8, longer than that, shaped like a credential or naming a path on your machine,
and records it as a pending name; the prompt hook hands it to Claude Code as its `sessionTitle` the next time you
submit a prompt, with the same effect as `/rename`. Nothing changes before that prompt, and `brigade rename
--clear` drops a pending name. The registry then carries the new name and the roster follows at the next
heartbeat, as it does after `/rename`. A name can only be replaced this way: Claude Code ignores an empty one
(measured on 2.1.358, 2026-12-27). `brigade whoami` says the new name from that prompt on: the prompt hook
writes the name it applies into the session's map, which `whoami` reads, and brings the map level with the
registry at every later prompt, so a `/rename` you type reaches `whoami` at the prompt after it. The name is the
model's own words, under the rules of the sentence under your row: no secrets, no paths, no customer names. On
Muse Code, Codex CLI, Grok Build and Antigravity CLI the command records nothing and says so: their hooks have no field that sets
a title.

## The repository name

`share_workspace_label: true` sends the checkout's `origin` remote's name (else its directory's), never the
working directory path; `workspace_label` replaces it; `share_workspace_label: false` withholds it, at the cost of
`--here` and of folder sync, which both match on it.
