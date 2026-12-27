# E20: A Claude Code install of Brigade pinned to a release's commit (work item 543)

**Corrected** 2026-12-13, the same day, after `qa-brigade-rjae` held the report against its kept output (work
item 543): answer 10 said the second clone was made once per update that changes the version, and the
driver's own traces show it at every update check, a release or not; answer 5 said the cache was `v0.63.0`'s
byte for byte and that the session loaded the new plugin, and the kept output shows the record only and no
load; "What follows" named three update routes as measured where one was; and the main driver's git traces
each held the steps after their own, which the driver now prevents. The answers below say what holds.

**Date** 2026-12-13. **Drivers** `scripts/experiments/E20-claude-code-install-pin.sh` (parts A to E, one run) and
`scripts/experiments/E20-claude-code-install-pin-session-start.sh` (part F, one run with a setup token; part G,
two runs signed in at a browser by the owner), plus probe sessions by hand that are named below. After the runs, a review
added two things to both drivers, neither of which touches what was measured: an exit trap that ends the sessions
and deletes the branches when a run stops early, and a wait that counts an install as moved only on a record it
could read. **Machine** this one: macOS, Claude Code 2.1.346, tmux. **Repository** this one,
public, reached over https: two measurement branches on origin, `measure-543-pinned` and `measure-543-relative`
(and `measure-543-start` for parts F and G), written only by the drivers and the steps by hand, and deleted
afterwards. Nothing on `master`
changed.

## Why

Brigade's Claude Code marketplace entry names `./plugin` on the default branch. An install takes everything in
`plugin/` but the binary from `master` as it stands when the member installs or updates, and only the binary
from the release, by `plugin/bin/VERSION`. Work item 543 asks whether the entry can name the plugin at the last
release's commit instead, as the Codex CLI and Grok Build entries do (ADR 0030), with nothing new for a member
to do. Its Evidence section asks five things. Tally's experiment E5 (appshapes/tally,
`docs/experiments/E5-how-an-install-takes-a-plugins-files.md`, Claude Code 2.1.332, a private repository over
ssh, a probe plugin) answered two of them in another form; this run measures all five on Brigade's own plugin,
in the form its entry would have.

The gap is still open as this is written: the 0.63.0 install in one of the owner's profiles records the commit
`0ea1da6e` (work item 548, after the tag `v0.63.0`), whose `work-items` skill offers a page the 0.63.0 binary
does not open.

## The rig

- Every Claude Code command runs in a configuration directory of its own (`CLAUDE_CONFIG_DIR`) under a scratch
  directory, with a throwaway `HOME` and `GIT_SSH_COMMAND=false`: a member with no ssh key for GitHub. Claude
  Code tries ssh first for a `owner/repo` marketplace, prints `SSH clone failed, retrying with HTTPS`, and clones
  over https; the pinned entry names an https URL, so the second clone is https for every member.
- Parts A to E use no account and call no model: `claude plugin marketplace add|update`, `claude plugin
  install|update|list|validate`, and two interactive sessions that sit at the prompt, "Not logged in", and are
  sent nothing.
- Part G, the one part with an account: the owner signed a throwaway profile in with `/login` at a browser, in
  a session the driver opened for him and sent nothing. That session ran with the real `HOME`, because under a
  throwaway one Claude Code cannot reach the login keychain and the sign-in is not kept (G's first run). Its
  configuration directory was still a throwaway one, and git still https only. The sign-in added one keychain
  item, `Claude Code-credentials-<8 hex>`, deleted by its name afterwards, and rewrote the `claude-cli://`
  handler under `~/Applications` with the same bytes it held.
- The entry under test is Brigade's own, with its `source` replaced by
  `{"source": "git-subdir", "url": "https://github.com/appshapes/brigade.git", "path": "plugin", "sha": "<commit>"}`:
  the Codex CLI entry's form, with this package's directory.
- The commits are real releases: `v0.62.0` (`4657151`) and `v0.63.0` (`3a75f68`), and `origin/master` when the run
  began (`978a7a1`), whose `plugin/` is version 0.63.0 and differs from `v0.63.0` in three files: the launcher,
  the Windows launcher and the `work-items` skill. So a cache that is `v0.63.0`'s byte for byte is not master's.
- The main driver kept a git trace for A1, A3 and B1. In the run reported here the trace variable stayed set
  after each traced command, so `trace-A1.log` also holds A2, and `trace-A3.log` also holds A4 and the
  marketplace adds of B1; the list printed straight after A1 is A1's alone. The driver now clears it after each
  traced command.
- After each step the drivers print the version and commit Claude Code recorded in `installed_plugins.json`, and
  compare the cached plugin with `git archive <commit> plugin` byte for byte and mode for mode (23 files; Claude
  Code adds an empty `.in_use` directory of its own, left out of the comparison).

## The answers

| # | Question (543's Evidence) | Answer | What showed it |
| --- | --- | --- | --- |
| 1 | Does an entry with `git-subdir` and a `sha`, naming this repository, public, over https, install? | **Yes.** | A1: on a branch whose own `plugin/` is master's (0.63.0 and later work), with the entry pinned to `v0.62.0`: `Successfully installed`, version 0.62.0. |
| 2 | Which commit does `installed_plugins.json` record? | **The pinned commit.** | A1: `gitCommitSha` `4657151…` (`v0.62.0`), `entryDeclarations` `{"sourceIsExternal": true, "strict": true}`; the relative entry records `{"relativeSource": "./plugin", "strict": true}`. |
| 3 | Are the cached skills that commit's, byte for byte? | **Yes, the whole `plugin/`,** skills, hooks, launchers, `bin/VERSION` and `checksums.txt`, byte for byte and mode for mode. | A1 (`v0.62.0`), A3 and B3 (`v0.63.0`, not master's three changed files). |
| 4 | Does an install made from today's relative entry move to the pinned form at an ordinary update, with nothing done by the member? | **Yes.** | B1: installed from `"./plugin"` at `v0.62.0`. B2: the branch's entry became a pin to `v0.63.0` while its own `plugin/` became master's. B3: `marketplace update`, `plugin update`: `updated from 0.62.0 to 0.63.0`, commit `v0.63.0`, cache `v0.63.0`'s byte for byte, entry now `sourceIsExternal`. |
| 5 | Does Claude Code's own update at a session's start do the same? | **Yes, in a session that has been sent a message.** About eight minutes after the first message the session refreshed the marketplace and moved the install from the relative entry at `v0.62.0` to the pin at `v0.63.0`, with nothing else done. A session that is sent nothing never runs that update. | G, by hand, in the signed-in profile of G's second run, with `autoUpdate` true. A session sent `Say ok.` at 21:58:05 UTC, then nothing. The log: `Marketplace checkout probe: local 465715104064 remote cce255b9c6e3 — re-cloning` (22:05:54), `Successfully refreshed marketplace: brigade` (22:06:02), `Plugin autoupdate notification: 1 plugin(s) updated (0 re-resolved), 0 installed, 0 skipped (pinned, deferred or refused)` and `Plugin autoupdate notice plugin-autoupdate-restart for: brigade` (22:06:03). The record: version 0.63.0, `gitCommitSha` `3a75f68…` (`v0.63.0`), `sourceIsExternal`. The cache was compared with `v0.63.0`'s `plugin/` by hand after the pass and found equal, but only that comparison's lists of executable files were kept; the record is what the kept output shows. The pass replaced the files on disk; the session had no further turn, and the new plugin loads at `/reload-plugins` or at the next launch, as Claude Code's documentation and Brigade's update page say. Before it, six sessions with `autoUpdate` true and an update waiting were sent nothing, and none ran the update: three with no account (two probes by hand, 12 minutes each, the second with `FORCE_AUTOUPDATE_PLUGINS=1`; B4, 12 minutes), one with a setup token (F3, 15 minutes: `[Bootstrap] Skipped: 403 for OAuth token without profile scope`), and two signed in at the browser (G's second run, 15 minutes; then, by hand, five minutes with the marketplace's `lastUpdated` set back 25 hours, ended when the documented trigger below was found). Claude Code's documentation (`plugins/loading`, "When auto-update runs") says the same: the update runs after the first message of an interactive session, after a random delay of up to ten minutes. |
| 6 | Does an update still come when the version changes, and only then? | **Yes.** | A3: the pin moved from `v0.62.0` to `v0.63.0`: `updated from 0.62.0 to 0.63.0 … Restart to apply changes`. A4: the pin moved to master's commit, a later commit with the same version 0.63.0: `already at the latest version (0.63.0)`, the cache still `v0.63.0`'s. |
| 7 | What does a member see between a release's publication and the pin's commit? | **The release before, whole, and no sign of the new one.** | A2: the branch held the newer plugin (0.63.0) and the entry still named `v0.62.0`. `marketplace update` and `plugin update`: `already at the latest version (0.62.0)`; `plugin list`: `Version: 0.62.0`. The files and `bin/VERSION`, so the binary too, stay the release before's. |
| 8 | Does `make plugin-dev` still load the checkout's plugin? | **Yes.** It never reads the marketplace file. | E4: `make -n plugin-dev` runs `claude --plugin-dir ./plugin`; that command in a fresh profile, on the pinned branch, read `hooks.json` from the checkout's `plugin/`. |
| 9 | Does `make plugin-check` hold the new entry? | **It passes, and holds nothing about the entry.** `claude plugin validate .` passes. `scripts/ci/manifests_test.go` fails, as the build must change it. | E1: `plugin-check: all checks passed`. E2: `✔ Validation passed`. E3: `TestManifests/f_marketplace`: `"source" is map[string]interface {}, want a string`. |
| 10 | What does the second clone cost? | **About 2 MiB and one to six seconds over this network, at the install and at every update check of the plugin, whether or not a release came.** | The trace of A1 also holds A2 (see the traces below): A2's `plugin update`, with the pin and the version unchanged, cloned and fetched again; so did A4's, in the trace of A3. QA measured it again the same day on a local copy of the pinned entry: two `plugin update` runs that answered "already at the latest version (0.62.0)", 1,670 ms and 1,878 ms, each with one clone and one fetch, and an install of 6,220 ms. A1: the install took 1,602 ms against 199 ms for the relative entry (B1), which runs no git at all and copies from the marketplace's clone. The trace: `git clone --depth 1 --filter=tree:0 --no-checkout`, `sparse-checkout set --cone plugin`, `fetch --depth 1 origin <sha>`, `read-tree`, and two `fetch --filter=blob:none`. By hand (D1): 4,739 ms over this network, a `.git` of 1,972 KiB and a working tree of 2,452 KiB, against the marketplace's own depth-1 clone's `.git` of 9,480 KiB. Claude Code removed its temporary clone after the install. |
| 11 | An install with no network? | **The pin needs the network at the install and at each update; a cached install still loads.** | `sandbox-exec` with the network denied. C1: the relative entry installs with no network once the marketplace is added (which needed it). C2: the pinned entry does not: `Failed to clone repository for git-subdir source … Could not resolve host: github.com`, and nothing is recorded. C3: an install that is there: `marketplace update` and `plugin update` fail with their messages, the record stays at 0.63.0, and a session started with no network read the plugin's `hooks.json` from the cache. |

Also seen: `claude plugin marketplace add` writes no `autoUpdate` for a third-party marketplace (Claude Code's
documented default, off). One of the owner's profiles has `"autoUpdate": true` on Brigade's marketplace.

## Taken from Tally's E5, and measured here

E5's answers 5 to 8 (a pin to a commit of the marketplace's own repository installs that commit; a pin that moves
to a new version updates; one that moves to the same version does not; an install from a relative entry moves to
the pin at an ordinary update) are measured again here in Brigade's form: public, https, the real plugin, real
release commits. Nothing in this run disagrees with them. E5's answers 1 to 4 (a marketplace added at a branch)
are about an alternative the owner's condition rules out, and were not run again. Its answer 9 (no account is
needed for these commands) holds here too.

## What follows

- A pinned entry gives a Claude Code install the last release's `plugin/` exactly, and master's later work never
  reaches it. An install that exists moves to the pin at its next ordinary update, with nothing new done by the
  member. That is the owner's condition, for the update a member runs: `claude plugin update` was measured,
  `/brigade:update` runs the same commands (reasoned), and the `/plugin` screens were not measured.
- Claude Code's own update does the same (answer 5). In a member's session with `autoUpdate` on, as a team
  that commits `"autoUpdate": true` has it, the pass runs within ten minutes of the first message, moves an
  install made from today's entry to the pin, and the new plugin loads at `/reload-plugins` or at the next
  launch. The member does
  nothing new. A session that is never sent a message gets no update, today as with the pin.
- An install moves when the plugin's version at the pinned commit differs from the one it has: Claude Code
  takes the version from `plugin.json` first (`plugins/loading`, "How Claude Code computes the version"), so the
  pin's `sha` alone moves nobody (A4). Each release changes `plugin.json`'s version, so each release moves
  every install once.
- Between a release's publication and the pin's commit a member stays on the release before, files and binary
  together: the same state as the Codex CLI and Grok Build members are in at that moment today.
- The second clone costs about 2 MiB and one to six seconds at the install and at every update check of the
  plugin, a release or not; with `autoUpdate` on, that is presumably every session's pass after its first
  message (reasoned, not measured). It makes the install and the update need the network a second time; a
  member with no network keeps the install they have.
- The build changes `scripts/ci/manifests_test.go`'s rule (f), and nothing in `make plugin-check` or
  `make plugin-dev`.

## Not measured

The notice a member sees when Claude Code's own update moves the install: the log names
`plugin-autoupdate-restart`, and the session's screen, read after the wait, showed no line of it. The update
at a session's start with a `lastUpdated` that had not been set back: the one run that measured it had it set
back 25 hours by hand, kept from the session before; no session with a recent `lastUpdated` was sent a message. A member whose network allows ssh to GitHub but not
https (the pinned clone is https only, as the Codex CLI entry's is). Linux and Windows. A version of Claude Code
other than 2.1.346. The `/plugin` screens: only the command line was used. An install at project scope.

## What stayed

The drivers' scratch directories (outside the repository): the profiles that had no account, their git traces
and debug logs. The signed-in profile of part F and its debug log were removed after its run. Before any line
of that log was printed, the driver searched the log and every file of the profile (3,609 files) for the token
and its last 24 characters and found neither. The signed-in profile of part G was removed after its last
session, and its keychain item was deleted by name. No session of the owner's asked him to sign in again afterwards, as
far as he had reported by the time of the report. Before the profile was removed, the scratch was searched
for `sk-ant-`: the 17 files that hold it are source files of the two public marketplace clones, and none is a
file Claude Code wrote. In the real `HOME`, the URL handler, the `claude` link and the installed versions were
the same after part G as before it. G's first run, under a throwaway `HOME`, registered a second URL handler at
that `HOME`'s `Applications`, which was unregistered and removed with it. The three branches are deleted from origin.
