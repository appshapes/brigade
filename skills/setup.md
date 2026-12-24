{{if in "claude"}}---
name: setup
description: >-
  How a HUMAN creates or joins a Brigade team — `team create` with the `!` prefix inside a session or from a
  terminal, `/brigade:join <path>` to join — and how to leave and uninstall: the server form and the Supabase form of
  `team create` (which writes the project's committed `.brigade.json`), the one-line `/brigade:join <path>`, and
  the removal order. Use when someone asks how to set Brigade up, join a team, add a teammate, leave, or remove
  the plugin. It never asks anyone to paste a join secret into the chat.
user-invocable: true
---

{{end}}{{if in "muse"}}---
name: setup
description: >-
  How a HUMAN creates or joins a Brigade team — `team create` from a terminal, the `join` skill (or `brigade team
  join --secret-file <path>` in a terminal) to join — and how to leave and uninstall: the server form and the Supabase form of
  `team create` (which writes the project's committed `.brigade.json`), the one-line join, and
  the removal order. Use when someone asks how to set Brigade up, join a team, add a teammate, leave, or remove
  the plugin. It never asks anyone to paste a join secret into the chat.
user-invocable: true
---

{{end}}{{if in "codex" "antigravity"}}---
name: setup
description: >-
  How a HUMAN creates or joins a Brigade team — `team create` from a terminal, `{{invoke "join"}} <path>` (or `brigade team
  join --secret-file <path>` in a terminal) to join — and how to leave and uninstall: the server form and the Supabase form of
  `team create` (which writes the project's committed `.brigade.json`), the one-line join, and
  the removal order. Use when someone asks how to set Brigade up, join a team, add a teammate, leave, or remove
  the plugin. It never asks anyone to paste a join secret into the chat.
---

{{end}}{{if in "grok"}}---
name: setup
description: >-
  How a HUMAN creates or joins a Brigade team for direct Grok Build monitor sessions — `team create` from a
  terminal, `/brigade:join <path>` (or `brigade team join --secret-file <path>` in a terminal) to join — and how to
  leave and uninstall: the server form and the Supabase form of `team create` (which writes the project's committed
  `.brigade.json`), the one-line join, the inbox monitor's one setup attempt, and the removal order. Use when
  someone asks how to set Brigade up, join a team, add a teammate, leave, or remove the plugin. It never asks
  anyone to paste a join secret into the chat.
---

{{end}}# Setting Brigade up

A Brigade team belongs to a **project**: a committed file, `.brigade.json`, at the repository's top level names the
team every session in that checkout talks to. It carries only public values, so it is safe in version control; the
join secret is never in it. The administrator writes the file once; each member runs one command in their checkout.
The file may carry optional members the project commits by hand: `sync` (folders to keep in step), `gateway` (how
people without a session reach the team) and `polling` (how often sessions check in with the backend, to stay
inside a plan's request budget, and how long a session the VS Code extension started may stay idle before it
closes itself). `docs/team-admin/configure/team-file.md` in the Brigade repository describes each.

{{if in "claude"}}Every command below is the **person's** to run. Inside a Claude Code session the `!` prefix runs it on the Bash
tool's PATH, where `brigade` already is, and its output lands in the conversation — never a secret. In a terminal
the same command runs through the binary at `${CLAUDE_PLUGIN_ROOT}/bin/brigade`, the path `brigade whoami` prints
on its `terminal:` line: give the person that path with the command after it, never a symlink or a copy (both go
stale at the next plugin upgrade). The join secret is a bearer capability:
**never paste it into a Claude Code chat**, a commit, an issue or a log — it lives in the file `team create` wrote,
saved outside the repository, and `--secret-file` names that file (its mode and owner are never checked). Two team commands run in a terminal only — `team revoke-member`
and `team transfer` — and so does the release of a held message (`docs/team-member/use/held-messages.md`).

{{end}}{{if in "muse"}}Every command below is the **person's** to run, in their own terminal, through the package's bootstrap: the
`bin/brigade` under Muse's plugin cache for `brigade` (the session-start line names its path): give the person
that path with the command after it, never a symlink or a copy (both go stale at the next update). This is a Muse
Code session: it has no `!` prefix that runs a command on the person's behalf, so when the person wants to run one
of these, give them the command to paste into their terminal. The join secret is a bearer capability:
**never paste it into a Muse Code chat**, a commit, an issue or a log — it lives in the file `team create` wrote,
saved outside the repository, and `--secret-file` names that file (its mode and owner are never checked). Two team commands run in a terminal only — `team revoke-member`
and `team transfer` — and so does the release of a held message (`docs/team-member/use/held-messages.md`).

{{end}}{{if in "codex"}}Every command below is the **person's** to run, in their own terminal, through the package's bootstrap: the
`bin/brigade` under Codex's plugin cache for `brigade` (the session-start line names its path): give the person
that path with the command after it, never a symlink or a copy (both go stale at the next update). This is a Codex
CLI session: when the person wants to run one of these, give them the command to paste into their terminal. The
join secret is a bearer capability: **never paste it into a Codex chat**, a commit, an issue or a log — it lives in the file `team create` wrote,
saved outside the repository, and `--secret-file` names that file (its mode and owner are never checked). Two team commands run in a terminal only — `team revoke-member`
and `team transfer` — and so does the release of a held message (`docs/team-member/use/held-messages.md`).

{{end}}{{if in "grok"}}Every command below is the **person's** to run, in their own terminal, through the package's bootstrap: the
installed package's absolute `bin/brigade` for `brigade` (`grok plugin details brigade` locates the package;
`brigade whoami` prints the path on its `terminal:` line): give the person that path with the command after it,
never a symlink or a copy (both go stale at the next update). This is a Grok Build session: when the person
wants to run one of these, give them the command to paste into their terminal. The pages this skill names are in
the Brigade repository, `https://github.com/appshapes/brigade`, and not on the member's machine: say so when you
point at one. The
join secret is a bearer capability: **never paste it into a Grok chat**, a commit, an issue or a log — it lives in the file `team create` wrote,
saved outside the repository, and `--secret-file` names that file (its mode and owner are never checked). Two team commands run in a terminal only — `team revoke-member`
and `team transfer` — and so does the release of a held message (`docs/team-member/use/held-messages.md`).

{{end}}{{if in "antigravity"}}Every command below is the **person's** to run, in their own terminal, through the package's bootstrap: the
installed package's absolute `bin/brigade` for `brigade`. The package is in `~/.gemini/config/plugins/brigade/`,
and `brigade whoami` prints the path of the command on its `terminal:` line. Give the person that path with the
command after it. Do not give a symlink or a copy, because the next update makes them stale. This is an
Antigravity CLI session: when the person wants to run one of these commands, give them the command to paste into
their terminal. The pages that this skill names are in the Brigade repository, `https://github.com/appshapes/brigade`,
not on the member's machine: tell the person this when you name a page. The join secret is a bearer capability:
**never paste it into an Antigravity chat**, a commit, an issue or a log. It is in the file that `team create` wrote,
outside the repository, and `--secret-file` names that file (Brigade does not check its mode or owner). Two team
commands run in a terminal only, `team revoke-member` and `team transfer`. The release of a held message also runs
in a terminal only (`docs/team-member/use/held-messages.md`).

{{end}}## 1. Administrator: create a team

A team lives on a backend the project owner runs. A new team starts on a **Brigade server**, a program the
project owner runs on a machine of their own. A Supabase project is the other backend: it stays supported for
the teams on one, and its form of the command follows this one.

{{if in "claude"}}**On a Brigade server.** The project owner gives you the server's URL, and where they apply the fingerprint of
its certificate and a file that holds a creation token. `docs/team-admin/create/create-on-a-server.md` in the
Brigade repository is the administrator's page, and `docs/project-owner/server/README.md` the project owner's.
Run this **in the project checkout** (drop the `!` in a terminal):

```sh
!brigade team create --adapter rest --url https://<host>:8743 \
  --name <team> --secret-file ~/brigade-<team>.secret
```

{{end}}{{if in "muse" "codex" "grok" "antigravity"}}**On a Brigade server.** The project owner gives you the server's URL, and where they apply the fingerprint of
its certificate and a file that holds a creation token. `docs/team-admin/create/create-on-a-server.md` in the
Brigade repository is the administrator's page, and `docs/project-owner/server/README.md` the project owner's.
Run this **in the project checkout**, in a terminal:

```sh
brigade team create --adapter rest --url https://<host>:8743 \
  --name <team> --secret-file ~/brigade-<team>.secret
```

{{end}}`--adapter rest` is what says the backend is a Brigade server, and there is no `--key`: a server has none. Add
`--certificate sha256:…` when the project owner gave you a fingerprint (leave it out for a certificate from a
public authority), and `--create-token-file <path>` when they gave you a creation token: the token is read from
the file and is never an argument. Every member's plugin must be 0.52.0 or later. Then commit `.brigade.json`,
as below. The server is one instance with no standby yet; a standby on a second node is planned.

**In a Supabase project.** For a first Supabase setup, `docs/project-owner/install/README.md` in the Brigade repository is the project
owner's ordered procedure, and `docs/team-admin/create/create-the-team.md` the administrator's. The publishable key is under Project Settings → API Keys and starts with `sb_publishable_`;
the `sb_secret_` key on the same page is never used. The short form follows.

The bundled adapter keeps a team in a Supabase project, so create a **single-purpose** project for it first:
enable anonymous sign-ins under Authentication > Sign In / Providers; leave CAPTCHA off (a command-line client
cannot solve a browser challenge); do not enable the Pro session time-box or inactivity limits (they silently kill
idle principals); turn "Allow public access" off in the Realtime settings; and apply the migrations from this
repository's `supabase/` directory to the project. Members ever receive only two values, and both are non-secret:
the **project URL** and the **publishable key** — and the committed file already carries both. A project that
already holds a Brigade team can hold another: run `team create` with the same URL and key and skip this setup.
Anyone who can read the project's database can read every team in it.

{{if in "claude"}}Run this **in the project checkout** (drop the `!` in a terminal):

```sh
!brigade team create --url https://<ref>.supabase.co --key sb_publishable_… \
  --name <team> --secret-file ~/brigade-<team>.secret
```

{{end}}{{if in "muse" "codex" "grok" "antigravity"}}Run this **in the project checkout**, in a terminal:

```sh
brigade team create --url https://<ref>.supabase.co --key sb_publishable_… \
  --name <team> --secret-file ~/brigade-<team>.secret
```

{{end}}then `git add .brigade.json && git commit && git push`. `team create` writes `.brigade.json` at the repository top
level and stores your credential locally so your sessions attach at once. `--secret-file` is required and must be
an absolute path outside the repository; it holds the join secret at mode 0600 instead of your terminal scrollback
or the conversation.

`team create` runs only inside a git checkout, because that is where sessions look for the file. With no checkout
of the project on this machine, run it in an empty `git init` directory and copy the `.brigade.json` it writes into
each repository. One team can span several repositories: commit the same file in each (section 2).

To keep folders in step between the members' checkouts, add a `sync` member to `.brigade.json` by hand and commit
it:

```json
"sync": { "folders": [".brigade"] }
```

`team create --force` carries it into the file it rewrites. Add each listed folder to `.gitignore`, or a teammate's
edit shows in your `git status` as a change of yours. Every member's plugin must be 0.16.0 or later before the
project commits the member. `docs/team-admin/configure/sync-folders.md` in the Brigade repository has the rules.

Then send each member the join secret **over a password-grade channel** — a password manager share, not chat and
not email. The secret is a bearer capability: anyone holding it can join and pick any label.

{{if in "claude"}}By default a member's label is **the email address of the Claude account their install is signed in to**, so the
roster you and every other member see will hold those addresses — and so will the backend you run. A member who
would rather not can set the `label` plugin option to `none` or to any text before joining; tell them so when you
send the secret if that matters to your team. The same default applies to you: `team create` sends your account
email as your own label and names it in its output (`sent your display label: …`, the line after `created team …`),
so you can see what it published. A label is unverified free text either way: the principal reference beside it is
the identity.

Your credential directory (`~/.config/brigade/teams/<key>`, or under the `config_dir` plugin option) is the
team's only administrative credential. Keep a 0700 backup of it somewhere you control; without it nobody can
rotate the secret or administer the team. Rotating the join secret runs in a session or a terminal
(`brigade team rotate-secret --secret-file <path>`, the file outside the repository); revoking a member and
transferring the team are terminal-only administrative commands that refuse inside a session. The procedure is in
`docs/team-admin/members/README.md` in the Brigade repository.

A team in a Supabase project, or on a Brigade server, can **move to a Brigade server** with its join secret, and
its members run no command: each one's next session follows, and a session that is already running follows at its
next prompts, from plugin 0.56.0 (a Grok Build session, when it next starts). A team that leaves a Brigade server
is followed from plugin 0.57.0.
`/brigade:move` (the `move` skill) asks you for the server's URL and
the path of the team's secret file and runs the one command, `brigade team move --to <url> --secret-file <path>`,
in a session or a terminal. `docs/team-admin/members/move-the-team.md` in the Brigade repository has the procedure.

{{end}}{{if in "muse"}}By default a member's label is **the email address of the Claude account their install is signed in to**, so the
roster you and every other member see will hold those addresses — and so will the backend you run. A member who
would rather not can set the `label` plugin option to `none` or to any text before joining; tell them so when you
send the secret if that matters to your team. The same default applies to you: `team create` sends your account
email as your own label and names it in its output (`sent your display label: …`, the line after `created team …`),
so you can see what it published. A label is unverified free text either way: the principal reference beside it is
the identity.

Your credential directory (`~/.config/brigade/teams/<key>`, or under the `config_dir` plugin option) is the
team's only administrative credential. Keep a 0700 backup of it somewhere you control; without it nobody can
rotate the secret or administer the team. Rotating the join secret runs in a session or a terminal
(`brigade team rotate-secret --secret-file <path>`, the file outside the repository); revoking a member and
transferring the team are terminal-only administrative commands that refuse inside a session. The procedure is in
`docs/team-admin/members/README.md` in the Brigade repository.

A team in a Supabase project, or on a Brigade server, can **move to a Brigade server** with its join secret, and
its members run no command: each one's next session follows, and a session that is already running follows at its
next prompts, from plugin 0.56.0 (a Grok Build session, when it next starts). A team that leaves a Brigade server
is followed from plugin 0.57.0.
The `move` skill asks you for the server's URL and
the path of the team's secret file and runs the one command, `brigade team move --to <url> --secret-file <path>`,
in a session or a terminal. `docs/team-admin/members/move-the-team.md` in the Brigade repository has the procedure.

{{end}}{{if in "codex" "antigravity"}}By default a member's label is **the email address of the Claude account their install is signed in to**, so the
roster you and every other member see will hold those addresses — and so will the backend you run. A member who
would rather not can set the `label` plugin option to `none` or to any text before joining; tell them so when you
send the secret if that matters to your team. The same default applies to you: `team create` sends your account
email as your own label and names it in its output (`sent your display label: …`, the line after `created team …`),
so you can see what it published. A label is unverified free text either way: the principal reference beside it is
the identity.

Your credential directory (`~/.config/brigade/teams/<key>`, or under the `config_dir` plugin option) is the
team's only administrative credential. Keep a 0700 backup of it somewhere you control; without it nobody can
rotate the secret or administer the team. Rotating the join secret runs in a session or a terminal
(`brigade team rotate-secret --secret-file <path>`, the file outside the repository); revoking a member and
transferring the team are terminal-only administrative commands that refuse inside a session. The procedure is in
`docs/team-admin/members/README.md` in the Brigade repository.

A team in a Supabase project, or on a Brigade server, can **move to a Brigade server** with its join secret, and
its members run no command: each one's next session follows, and a session that is already running follows at its
next prompts, from plugin 0.56.0 (a Grok Build session, when it next starts). A team that leaves a Brigade server
is followed from plugin 0.57.0.
`{{invoke "move"}}` (the `move` skill) asks you for the server's URL and
the path of the team's secret file and runs the one command, `brigade team move --to <url> --secret-file <path>`,
in a session or a terminal. `docs/team-admin/members/move-the-team.md` in the Brigade repository has the procedure.

{{end}}{{if in "grok"}}By default a member's label is **the email address of the Claude account their install is signed in to**, so the
roster you and every other member see will hold those addresses — and so will the backend you run. A member who
would rather not can set the `label` option to `none` or to any text before joining; tell them so when you
send the secret if that matters to your team. The same default applies to you: `team create` sends your account
email as your own label and names it in its output (`sent your display label: …`, the line after `created team …`),
so you can see what it published. A label is unverified free text either way: the principal reference beside it is
the identity.

Your credential directory (`~/.config/brigade/teams/<key>`, or under the `config_dir` option) is the
team's only administrative credential. Keep a 0700 backup of it somewhere you control; without it nobody can
rotate the secret or administer the team. Rotating the join secret runs in a session or a terminal
(`brigade team rotate-secret --secret-file <path>`, the file outside the repository); revoking a member and
transferring the team are terminal-only administrative commands that refuse inside a session. The procedure is in
`docs/team-admin/members/README.md` in the Brigade repository.

A team in a Supabase project, or on a Brigade server, can **move to a Brigade server** with its join secret, and
its members run no command: each one's next session follows, and a session that is already running follows at its
next prompts, from plugin 0.56.0, except in Grok Build, where it follows when it next starts. A team that leaves
a Brigade server is followed from plugin 0.57.0.
`/brigade:move` (the `move` skill) asks you for the server's URL and
the path of the team's secret file and runs the one command, `brigade team move --to <url> --secret-file <path>`,
in a session or a terminal. `docs/team-admin/members/move-the-team.md` in the Brigade repository has the procedure.

{{end}}## 2. Member: join

{{if in "claude"}}Clone the project, save the secret file your administrator sent you outside the repository, open a Claude Code
session in the checkout, and join:

```
/brigade:join ~/brigade-<team>.secret
```

That runs `brigade team join --secret-file ~/brigade-<team>.secret` and relays the output. `team join` reads the
project's `.brigade.json`, prints the team and backend host it is joining (invoking it is the consent), reads the
secret from the file and joins; its output never carries the secret, and this session attaches at your next prompt
(one already attached to another team stays there until a new session, or until it is exited and resumed).
Delete the file once every machine
that needs it has joined.

**The join sends your Claude account email as your display label**, unless you say otherwise. Brigade reads the
address from Claude Code's own configuration, read-only, and sends it once — with this join — so every member of
the team, and whoever runs its backend, will see it beside your sessions. To opt out, set the `label` plugin
option **before you join**: `none` sends no label at all (your sessions are listed by their principal reference
alone), and any other text is used as your label instead. `--label <text>` on the command overrides the option for
that one join. It is not prompted for, so choose it first.

**One machine is one member, whatever the Claude profile.** The credential store is per machine user
(`~/.config/brigade`), not per Claude profile: every profile on the machine, whatever `CLAUDE_CONFIG_DIR` it runs
under, is the same member, and its sessions carry the label of the profile that joined, even when they are signed in
to another account. `brigade whoami` in a session prints that label, when it was sent and where it was read from,
and whether this session's own Claude account is it. To make a profile a member of its own, set its `config_dir`
plugin option to a directory of its own before joining from it: it gets its own principal and its own label, and
teammates see it as another member.

{{end}}{{if in "muse"}}Clone the project, save the secret file your administrator sent you outside the repository, open a Muse Code
session in the checkout, and ask it to join with the `join` skill, naming the file:

```
use the join skill with ~/brigade-<team>.secret
```

That runs `brigade team join --secret-file ~/brigade-<team>.secret` and relays the output. `team join` reads the
project's `.brigade.json`, prints the team and backend host it is joining (invoking it is the consent), reads the
secret from the file and joins; its output never carries the secret, and this session attaches at your next prompt
(one already attached to another team stays there until a new session). Delete the file once every machine
that needs it has joined.

**The join sends your Claude account email as your display label** where a Claude account is on this machine,
unless you say otherwise: Brigade reads the address from Claude Code's own configuration, read-only, as it does in a
Claude Code session, and every member of the team, and whoever runs its backend, will see it beside your sessions.
To opt out, set the `label` option in `~/.config/brigade/muse-options.json` **before you join**: `none` sends no label
at all (your sessions are listed by their principal reference alone), and any other text is used as your label
instead. On a machine with no Claude account the default sends no label. `--label <text>` on the command overrides
the option for that one join. It is not prompted for, so choose it first.

{{end}}{{if in "codex"}}Clone the project, save the secret file your administrator sent you outside the repository, open a Codex
session in the checkout, and ask it to join with `$brigade:join`, naming the file:

```
$brigade:join ~/brigade-<team>.secret
```

That runs `brigade team join --secret-file ~/brigade-<team>.secret` and relays the output. `team join` reads the
project's `.brigade.json`, prints the team and backend host it is joining (invoking it is the consent), reads the
secret from the file and joins; its output never carries the secret, and this session attaches at your next prompt
(one already attached to another team stays there until a new session). Delete the file once every machine
that needs it has joined.

**The join sends your Claude account email as your display label** where a Claude account is on this machine,
unless you say otherwise: Brigade reads the address from Claude Code's own configuration, read-only, as it does in a
Claude Code session, and every member of the team, and whoever runs its backend, will see it beside your sessions.
To opt out, set the `label` option in `~/.config/brigade/codex-options.json` **before you join**: `none` sends no label
at all (your sessions are listed by their principal reference alone), and any other text is used as your label
instead. On a machine with no Claude account the default sends no label. `--label <text>` on the command overrides
the option for that one join. It is not prompted for, so choose it first.

{{end}}{{if in "grok"}}Install the package through Grok's native marketplace and its normal trust flow, in a terminal (a machine
where `grok plugin marketplace list` already shows `brigade` skips the first command):

```sh
grok plugin marketplace add appshapes/brigade
grok plugin install brigade --trust
grok plugin enable brigade
grok --no-leader
```

Leader-backed TUIs are unsupported: start every session that should take part with `--no-leader`. Do not change
trust files or permission policies to work around a refusal.

Clone the project, save the secret file your administrator sent you outside the repository, open a
`grok --no-leader` session in the checkout, and ask it to join with `/brigade:join`, naming the file:

```
/brigade:join ~/brigade-<team>.secret
```

That runs `brigade team join --secret-file ~/brigade-<team>.secret` and relays the output. `team join` reads the
project's `.brigade.json`, prints the team and backend host it is joining (invoking it is the consent), reads the
secret from the file and joins; its output never carries the secret, and this session attaches at your next prompt
(one already attached to another team stays there until a new session). Delete the file once every machine
that needs it has joined.

**The join sends your Claude account email as your display label** where a Claude account is on this machine,
unless you say otherwise: Brigade reads the address from Claude Code's own configuration, read-only, as it does in a
Claude Code session, and every member of the team, and whoever runs its backend, will see it beside your sessions.
To opt out, set the `label` option in `~/.config/brigade/grok-options.json` **before you join**: `none` sends no label
at all (your sessions are listed by their principal reference alone), and any other text is used as your label
instead. On a machine with no Claude account the default sends no label. `--label <text>` on the command overrides
the option for that one join. It is not prompted for, so choose it first.

{{end}}{{if in "antigravity"}}Install the package from one release, in a terminal. Put the release's tag in the URL:

```sh
agy plugin install https://github.com/appshapes/brigade/tree/v<version>/antigravity/brigade
```

The command puts the plugin in `~/.gemini/config/plugins/brigade/`. The package has no marketplace entry. After
the install, start a new `agy` session, because `agy` loads the hooks when a session starts.

Clone the project, save the secret file your administrator sent you outside the repository, open an `agy`
session in the checkout, and ask it to join with `/brigade:join`, naming the file:

```
/brigade:join ~/brigade-<team>.secret
```

That runs `brigade team join --secret-file ~/brigade-<team>.secret` and relays the output. `team join` reads the
project's `.brigade.json`, prints the team and backend host it is joining (invoking it is the consent), reads the
secret from the file and joins; its output never carries the secret, and this session attaches at your next prompt
(one already attached to another team stays there until a new session). Delete the file once every machine
that needs it has joined.

**The join sends your Claude account email as your display label** where a Claude account is on this machine,
unless you say otherwise: Brigade reads the address from Claude Code's own configuration, read-only, as it does in a
Claude Code session, and every member of the team, and whoever runs its backend, will see it beside your sessions.
To opt out, set the `label` option in `~/.config/brigade/antigravity-options.json` **before you join**: `none` sends no label
at all (your sessions are listed by their principal reference alone), and any other text is used as your label
instead. On a machine with no Claude account the default sends no label. `--label <text>` on the command overrides
the option for that one join. It is not prompted for, so choose it first.

{{end}}In your own terminal,
`brigade team join` alone shows what the file names, asks you to confirm, then reads the secret without echo.
Either way the secret never reaches your scrollback, your shell history or a chat. There is no `--profile`, no
`--url` and no `--key`: the project file supplies all of that.

- The URL in the file must be `https://`; the adapter refuses anything else except a loopback host.
{{if in "claude"}}- If your Claude Code sessions run with the Bash sandbox on, add the host of the URL in the project file to
  `sandbox.network.allowedDomains`, or the first send is refused: `<ref>.supabase.co` for a Supabase project,
  the server's name for a team on a Brigade server.
- Joined from a terminal, start a Claude Code session in the checkout; one you already have there that is on
  no team attaches at a prompt within a minute. Joined from a session, it attaches at your next prompt. The
  session-start line names your team, this session's name and id, and the inbound policy.
{{end}}{{if in "muse"}}- Under Muse's default profile the shell reaches the network through Muse's proxy, which reviews the first
  connection to the project host (`<ref>.supabase.co`) once; under `--yolo` nothing is reviewed.
- Joined from a terminal, start a Muse Code session in the checkout and type one prompt — Muse runs Brigade's
  session start at the first prompt; joined from a session, it attaches at your next prompt. The session-start
  line names your team, this session's name and id, and the inbound policy, and asks the model to arm the
  monitor that delivers team messages.
{{end}}{{if in "codex"}}- Under Codex's default profile the model's shell runs in a sandbox with the network off, so a `brigade`
  command that reaches the backend (`send`, `sessions`, `join`) asks for your approval; under
  `--dangerously-bypass-approvals-and-sandbox` nothing is asked. Brigade's hooks and its watcher run outside the
  sandbox either way, so team messages arrive under both.
- Joined from a terminal, start a Codex session in the checkout and type one prompt — Codex runs Brigade's
  session start at the first prompt; joined from a session, it attaches at your next prompt. The session-start
  line names your team, this session's name and id, and the inbound policy, and says where the `brigade` command
  is; from then on every team message arrives as a turn of its own.
{{end}}{{if in "grok"}}- Joined from a terminal, start a `grok --no-leader` session in the checkout; joined from a session, it attaches
  at your next prompt. The session-start notice is UI-only: the model sees none of it.
- Membership joining and monitor readiness are separate. A completed turn offers one monitor setup attempt
  using normal command permission, with explicit user retry after a refusal or a failure; the `team-messaging`
  skill defines exact monitor setup and receiving. A membership or a watcher on the roster does not prove the
  model is receiving events: `brigade whoami` shows the last native monitor observation.
- Grok options are in `~/.config/brigade/grok-options.json`: a JSON object whose keys are the option names. A
  missing file is the defaults.
{{end}}{{if in "antigravity"}}- Joined from a terminal, start a new `agy` session in the checkout. Joined from a session, the session
  attaches at your next prompt. The session-start line names your team, the name and id of this session, and
  the inbound policy. It also tells the model where the `brigade` command is.
- A team message gets to the model before its next model call, or at the end of a turn. Nothing wakes an idle
  session yet: a message that arrives during an idle time waits for your next prompt.
- Each `agy` conversation is one Brigade session. `/new` starts a new conversation and so a new Brigade session.
  The old session stays on the roster until `agy` stops.
{{end}}- A second checkout of the same project on this machine needs `team join` once too, but no secret. One team can
  span several repositories: commit the same `.brigade.json` in each and join each checkout once; a different
  `.brigade.json` is a different team. Either way, `cd` between checkouts — nothing is shared or switched.
{{if in "claude"}}- A project whose `.brigade.json` lists folders to sync, or has a board that no Brigade server keeps, needs
  Syncthing on your `PATH`:
  `brew install syncthing` on macOS, `sudo apt install syncthing` on Debian or Ubuntu, `winget install
  Syncthing.Syncthing` on Windows. Without it the session joins all the same and says file sync is off.
- On Windows, Brigade runs natively in Claude Desktop's Code tab and in Claude Code, with Git for Windows
  installed (the Bash tool runs through its Git Bash; without it the commands in these skills do not run). Its
  files live under `%APPDATA%\brigade` and `%LOCALAPPDATA%\brigade`; the secret file path is
  `C:\Users\<you>\brigade-<team>.secret`, which Git Bash spells `~/brigade-<team>.secret`. No message sound and
  no desktop notification on Windows.
{{end}}{{if in "muse" "codex" "grok" "antigravity"}}- A project whose `.brigade.json` lists folders to sync, or has a board that no Brigade server keeps, needs
  Syncthing on your `PATH`:
  `brew install syncthing` on macOS, `sudo apt install syncthing` on Debian or Ubuntu. Without it the session
  joins all the same and says file sync is off.
{{end}}- The project file's `adapter` field names the backend's kind. `supabase` (or no name) and `rest`, a Brigade
  server, are bundled with Brigade; any other name resolves to a command through your own `adapters.json` (an
  absolute path or a JSON array); `docs/adapter-authors.md` in the Brigade repository explains the forms. `brigade team status`, run in the
  checkout, names the team and its adapter.

## 3. Leaving and uninstalling

The order matters. Every step is optional except step 3 when the goal is to remove the plugin.

{{if in "claude" "muse" "codex"}}1. `brigade team leave`{{say "muse" "" "*" " (with `!` in a session)"}} closes your open sessions in that team and revokes the
   membership; teammates stop seeing your sessions immediately. Skip it and the membership stays active
   indefinitely while your sessions merely go offline after the lease expires.
{{end}}{{if in "grok" "antigravity"}}1. `brigade team leave` closes your open sessions in that team and revokes the
   membership; teammates stop seeing your sessions immediately. Skip it and the membership stays active
   indefinitely while your sessions merely go offline after the lease expires.
{{end}}2. `brigade team reset` revokes the credential family on the backend and deletes the
   local credential. **Run step 1 first:** after a reset the membership and its sessions can no longer be closed
   from this machine, and a later rejoin mints a new principal that teammates see as a new person.
{{if in "claude"}}3. Uninstall `brigade` from `/plugin`, the plugin manager inside a session; that removes the plugin itself.
4. `rm -rf ~/.local/state/brigade ~/.local/share/brigade` (or the `XDG_STATE_HOME`/`XDG_DATA_HOME` equivalents)
   removes the session maps, pidfiles, logs and the cached binaries. Keep
   `~/.local/state/brigade/sessions/by-native` if a later reinstall should resume your old Brigade sessions.
{{end}}{{if in "muse"}}3. `muse plugins remove brigade` removes the plugin itself; `muse plugins marketplace remove brigade` drops the
   catalog snapshot it was installed from.
4. `rm -rf ~/.local/state/brigade ~/.local/share/brigade` (or the `XDG_STATE_HOME`/`XDG_DATA_HOME` equivalents)
   removes the session maps, pidfiles, logs and the cached binaries. Keep
   `~/.local/state/brigade/sessions/by-native` if a later reinstall should resume your old Brigade sessions.
{{end}}{{if in "codex"}}3. `codex plugin remove brigade@brigade` removes the plugin itself (`codex plugin marketplace remove brigade`
   removes the marketplace too).
4. `rm -rf ~/.local/state/brigade ~/.local/share/brigade` (or the `XDG_STATE_HOME`/`XDG_DATA_HOME` equivalents)
   removes the session maps, pidfiles, logs and the cached binaries. Keep
   `~/.local/state/brigade/sessions/by-native` if a later reinstall should resume your old Brigade sessions.
{{end}}{{if in "grok"}}3. `grok plugin uninstall brigade` removes the plugin itself. `grok plugin marketplace remove brigade` removes
   the marketplace too, and uninstalls its plugins: only where the person added that marketplace to Grok Build
   themselves and no other plugin needs it. Where Claude Code has the `brigade` marketplace on the machine, Grok
   Build lists that one, and in Grok Build 1.0.92 the command takes it out of Claude Code's own list as well, so
   it is left alone there. Grok Build leaves the plugin's name in the `[plugins]` table of its `config.toml`
   (`~/.grok/config.toml` unless `GROK_HOME` names another directory), in `enabled` or in `disabled`: the
   person takes it out of that list in an editor.
4. `rm -rf ~/.local/state/brigade ~/.local/share/brigade` (or the `XDG_STATE_HOME`/`XDG_DATA_HOME` equivalents)
   removes the session maps, pidfiles, logs and the cached binaries. Steps 4 and 5 are left out while a Claude
   Code, Muse Code, Codex CLI or Antigravity CLI package on this machine still uses Brigade: the five share that
   state and the credential store. Keep
   `~/.local/state/brigade/sessions/by-native` if a later reinstall should resume your old Brigade sessions.
{{end}}{{if in "antigravity"}}3. `agy plugin uninstall brigade` removes the plugin itself.
4. `rm -rf ~/.local/state/brigade ~/.local/share/brigade` (or the `XDG_STATE_HOME`/`XDG_DATA_HOME` equivalents)
   removes the session maps, pidfiles, logs and the cached binaries. Do not do steps 4 and 5 while a Claude Code,
   Muse Code, Codex CLI or Grok Build package on this machine uses Brigade: the five share that state and the
   credential store. Keep
   `~/.local/state/brigade/sessions/by-native` if a later reinstall should resume your old Brigade sessions.
{{end}}5. `rm -rf ~/.config/brigade` (or the directory named by the `config_dir` option) removes every team's credential.
   Do this only after step 2 for each team: a deleted credential whose family was never revoked stays usable by
   any copy of it.

If you **created** the team, step 2 ends secret rotation, revocation and transfer for it, permanently (step 1 alone
does not: a rejoin with the current secret restores administration). Transfer the team to another active member
*before* step 1, and keep that 0700 backup of the credential directory either way.
