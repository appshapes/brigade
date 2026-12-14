# 0047. Write the board's page again at the heartbeat, and let it reload itself

- **Status:** Accepted
- **Date:** 2026-12-13
- **Supersedes:** ADR 0012, in part: the last sentence of its Decision point 3, and its consequence "The page is a
  snapshot".
- **Corrected:** 2026-12-14: the Consequences said that a newer page under an older watcher is written again only
  when the board changes; that is so of an older watcher that has the rewrite, and a watcher of 0.64.0 or before
  never writes the page. It now says so.

## Context

`brigade work-item page` writes the Brigade Board as one HTML file under `pages/` in Brigade's state directory
(ADR 0012) and opens it in the member's browser (ADR 0042). Until now the page was a snapshot: for a later change
the member ran the command again. On 2026-12-13 a page written at 21:43 UTC still showed 28 work items in Done
after the release's close pass at 21:58 UTC had closed them. The owner expects an open page to show the board as
it is, on every teammate's machine (work item 501).

The page cannot read the board itself: its Content-Security-Policy refuses every fetch (ADR 0012, decision 2).
Every machine already holds the board folder, which file sync keeps; the watcher of each session of the team
runs a heartbeat, and the sync engine stops with the machine's last session, so the folder does not change while
no watcher runs. The store never writes a change file's name twice: each change is a new file.

## Decision

1. At its heartbeat, every session's watcher writes the board's page again when the board changed since the page
   was written, and only then. Only the page under the state directory, and only once it exists: a member who
   never ran the command has none written, and the heartbeat costs them one check that the file is absent.
   Deleting the page stops the rewrites, and the command starts them again. A page `--out` names is the
   member's own file and is never written again.
2. "Changed" is held against the page on disk. The page carries the board's state, a hash of its change files'
   names and the team's name, and the page's format, a number that rises when its script, its style or its
   markup changes. A watcher writes when the state differs, or when the page's format is lower than its own; it
   never writes over a higher format for the format alone. So a watcher that starts after a quiet spell writes at
   its first heartbeat, several watchers agree, and two binaries of different versions do not take turns.
3. One writer at a time: the write takes a lock beside the page and gives up when it is held, checks the page
   again under the lock, and replaces the file by a rename, so a reader never sees half a page. A failure
   leaves the old page whole, never stops the watcher, and is logged once for each reason. The rewrite runs
   beside the heartbeat, opens nothing, sends nothing and prints nothing.
4. The page reloads itself: its own hashed script loads its file again about every 30 seconds while its tab is
   visible, and at once when a tab older than that becomes visible again. It never reloads while a work item's
   dialog is open, while a filter that has the focus was used in the last minute (a select keeps the focus
   after a choice), or while text is selected. A reload keeps the filters, which are in the page's address,
   and the scroll position, which it keeps in `sessionStorage` under the page's path as numbers only; a browser
   that refuses the storage still reloads, and one that refuses to put the filters in the address does not
   reload while filters are set.

ADR 0012's decisions 2 and 4 stand unchanged: the page loads nothing, its data is escaped JSON put in as text,
and it lives only under the state directory, outside every synced folder.

## Alternatives considered

- **A plugin option to turn it on.** The owner's answer of 2026-12-13 was no option: a member who made the page
  wants it current, and deleting it stops the work.
- **A meta refresh.** It reloads in the middle of reading a work item's dialog or choosing a filter, loses the
  scroll position, and runs while the tab is hidden. The page's own script can wait for all of these.
- **Folder events instead of the heartbeat.** One more watch per machine and a platform's event API for every
  harness, for a change that reaches a member at most one heartbeat sooner. The heartbeat already runs.
- **A shared HTML file in a synced folder** (work item 501's way 1 as first put). Every machine already has the
  board, so it brings no data; each member writing one file makes conflict copies; and a page in a synced folder
  is a file any teammate's machine can write, whose script then runs in the member's browser.
- **The page asks for the board itself.** The policy refuses every fetch, and loosening it is a change to what
  the page can load from a folder a teammate can write.

## Evidence

Measured on 2026-12-13 on this repository's board, 333 work items and 2,454 change files, on an Apple
silicon laptop:

- A quiet heartbeat (the board's state and the page's first kilobyte): 13 ms. It lists the change folders and
  reads no change file's content.
- A rewrite: 0.19 s and 2.9 MB, growing with the board, because the closed work items are in the page.
- 2026-12-13 had 299 changes in 118 of the day's 2,880 half-minute heartbeats: 118 rewrites on a machine where
  the page exists and a session ran all day, about 22 s of work and 340 MB written.
- Headless Chromium, Firefox and WebKit (Playwright) on the page this board gave: the reload, the filters and
  the scroll position kept, a rewritten file shown, no reload with the dialog open, a filter focused, text
  selected or the tab hidden, and a reload with no change leaving what is on screen the same.

## Consequences

- A teammate's change reaches a member's open tab with no act of the member, after file sync, a heartbeat and a
  reload: about a minute.
- A visible tab reloads every 30 seconds whether or not the board changed; a reload with no change shows the
  same screen.
- A member who made the page once and no longer opens it still pays a rewrite for each heartbeat in which the
  board changed (above). Deleting the page ends it.
- Two binaries on one machine: a page written by an older Brigade's command has no reload, and its open tab stops
  reloading until a newer watcher writes the page again and the member reloads once; the same holds for a tab
  open across an update. A newer page under an older watcher that has the rewrite is written again only when the
  board changes; a watcher of 0.64.0 or before never writes the page.
- A change to the page's script, style or markup raises its format (a test holds them to it), and the first
  heartbeat of every machine then writes the page again once.
- Revisit this when the page is too large to rewrite at a heartbeat, or when work item 345 hosts the page on the
  server.

## References

- Work item 501, its comments of 2026-12-13 22:41 and 22:46 UTC, and the owner's answer recorded at 22:54 UTC.
- ADR 0012 (the page), ADR 0042 (opening it).
- `internal/harness/commands/workitem_page_refresh.go`, `internal/harness/watch/boardpage.go`,
  `internal/harness/workitem/state.go`; the page's script in `internal/harness/commands/workitem_page.go`.
- `docs/team-member/use/work-items.md`, section "See the board in a browser".
