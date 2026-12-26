# 0042. Open the board's page in the member's browser, and show a work item in a dialog

- **Status:** Accepted; superseded in part by 0082
- **Date:** 2026-11-29
- **Supersedes:** none

## Context

`brigade work-item page` writes the Brigade Board as one read-only HTML page on the member's machine (ADR 0012).
Until now it printed the page's `file:` URL, and the member opened that URL by hand. A member who asks a session
for "the board in a browser" got a line to copy. On the page, a click on a card unfolded the work item in its
column, which is 300 pixels wide: a long description was hard to read there.

Commit 4c94fde4 (2026-11-26, work item 349) added a dialog that shows a work item over the board. The same
commit added the usage of each agent to the page. Commit b0534d9f (2026-11-27, work item 537, ADR 0040) removed
the usage work, and the dialog with it. No release had the dialog. The owner's ruling of 2026-11-28, a comment on
work item 537, was "Leave it out", with the code kept in commit 4c94fde4, "and Frank can propose it as a work
item of his own if he misses it". Work item 548 is that proposal, at Frank's word of 2026-11-29.

A command that opens a browser is a default that every team gets, so it needs an ADR
([conventions.md](../agent/repository/conventions.md), "Decisions"). It also starts a program, and shipped code
never starts one through a shell ([invariants.md](../agent/repository/invariants.md)).

## Decision

1. `brigade work-item page` opens the page that it wrote in the default browser of the machine. This is the
   default, in a session and in a terminal, with and without `--json`.
2. `--no-open` writes the page and opens nothing.
3. A page that `--out` names is never opened. A member who names a file wants the file.
4. The opener is the platform's own program, started as an argument array and never through a shell:
   `/usr/bin/open <path>` on macOS, `xdg-open <file URL>` from `PATH` on Linux, and
   `rundll32.exe url.dll,FileProtocolHandler <file URL>` under `SystemRoot` on Windows. It starts detached, and
   the command does not wait for it. Its environment is built from scratch: the allow-list of
   `adapterkit.ChildEnv`, plus the names that a browser on a desktop needs, each with its reason in
   `internal/harness/commands/workitem_page_open.go`. The session's messaging token, every `BRIGADE_*` variable
   and `BROWSER` stay out. `DBUS_SESSION_BUS_ADDRESS` is kept only when each address in it is a Unix socket:
   D-Bus has a transport, `unixexec:`, that starts the program its address names, and a variable alone must
   never choose a program to run.
5. When the opener cannot be started, the command prints one line on stderr that says so and why. It still
   prints its two lines on stdout, and it exits 0: the page is written.
6. The second line on stdout says that the command asked the browser to open the page. When nothing was opened
   it keeps its earlier words, which tell the member to open the page. The `--json` result has a member
   `opened`: true when the opener started.
7. On the page, a click on a card opens the work item in a dialog over the board: its number and title, its
   assignee, list and tags, its description, its comments and the time of its last change. Enter and Space open
   it from the keyboard. Escape, the Close control and a click outside the dialog close it, and the card has the
   focus again. A card with no description and no comment opens nothing, as before. The card no longer unfolds
   in its column.
8. The dialog returns as a change of its own, with nothing of usage, cost, limits or agents (ADR 0040). The page
   stays one file, and its Content-Security-Policy stays as ADR 0012 has it.

## Alternatives considered

- **Print the URL and open nothing**, as before. It lost: the member's aim is the page in a browser, and the
  command can do the last step. `--no-open` keeps this form for a script.
- **Open only with a flag, `--open`.** It lost: the common case would need the flag, and the `work-items` skill
  would have to pass it.
- **`cmd /c start` on Windows, or `sh -c` with a list of browsers on Linux.** They lost to the rule that shipped
  code starts no shell. `rundll32` and `xdg-open` do the same from an argument array.
- **Open the page that `--out` names too.** It lost: that page is a file the member asked for, often for
  another person or another tool.
- **Find `xdg-open` and `rundll32.exe` in a fixed list of system directories**, and not through `PATH` and
  `SystemRoot`. The review of this change asked for it, because a repository's settings `env` block can set
  both. It lost to the model that `docs/security.md` already has: such a block is folder trust, "because such a
  repository can already run arbitrary project hooks". Shipped code already finds `syncthing`, `codex` and the
  notifiers through `PATH`, and each child keeps `PATH`, `HOME` and `XDG_*`. A fixed list would also stop the
  opener on a system that keeps `xdg-open` in another place.
- **Exit with an error when no browser starts.** It lost: the page is written, and a machine with no desktop
  still gets a correct file and a clear line.
- **Keep the card that unfolds in its column.** It lost: a description of many lines is hard to read at 300
  pixels, and a long one moves the column's other cards out of view.

## Evidence

- `internal/harness/commands/workitem_page_open_test.go`: the opener is called one time with the page's path;
  not with `--no-open`; not with `--out`; an opener that fails gives one line on stderr and exit 0. The argument
  array of each platform is a pure function, held for macOS, Linux and Windows on every platform. The opener's
  environment drops the messaging token, `BRIGADE_*` and `BROWSER`, and a bus address with any transport that
  is not a Unix socket.
- `TestWorkItemPageScriptDialog` runs the page's whole script under Node with a small document: the click, the
  keys, the close control, the click outside, the focus, and the same dialog in the view by roadmap item.
  `TestWorkItemPageHasTheDialog` holds the markup and the policy.
- No test starts a browser: the package's `TestMain` replaces the opener for every test, and
  `TestNoTestOpensABrowser` holds that.
- The proof of 2026-11-29 on macOS, with the built binary and the team's board of 310 work items (row P106-93
  of the execution log). In headless Chromium, a click on a card with a description of 6,836 characters opened a
  modal dialog 760 pixels wide that scrolls. Escape, Close and a click outside closed it, with the focus back on
  the card. The page's policy refused a `fetch`.
- No live run on Linux or on Windows was made for this decision.

## Consequences

- A member asks for the board and sees it. A session that runs `/brigade:work-items page` opens a browser page
  on the member's machine.
- A script or a scheduled job that runs `brigade work-item page` without `--out` must add `--no-open`, or each
  run opens a page. The changelog's "Who must act" says so.
- `opened` and the second line say that the opener started. They do not say that a browser showed the page: the
  command does not wait.
- Brigade now maintains one argument array for each platform and one list of environment names. Revisit this
  when a platform's opener changes, or when a live run on Linux or on Windows shows that a browser needs a name
  that the list does not have.
- No test may start the opener. A new test of `page` in another package must use `--no-open` or set
  `Deps.OpenPage`.

## References

Work item 548, at Frank's word of 2026-11-29. Work item 537 and the owner's ruling of 2026-11-28 in its comment.
Commits 4c94fde4 and b0534d9f. ADR 0012 (the page) and ADR 0040 (usage stays out of Brigade).
`docs/team-member/use/work-items.md`, "See the board in a browser".
