# Turn on the Brigade Board

```json
"sync": { "folders": [".context/plans"], "board": true }
```

The **Brigade Board** is a team's board of work items. A team that sets `"board": true` in the `sync` member of
`.brigade.json` keeps its work in Brigade itself: work items in the lists of one board, read and changed with
`brigade work-item` ([Keep the team's work on the Brigade Board](../../team-member/use/work-items.md)). The board is the team's, not a
repository's. It needs no listed folder: `"sync": { "board": true }` alone is a project that syncs nothing but
the board.

## The rules

- **Every repository of the team** that should see the board carries the member in its own `.brigade.json`. A
  session reads the file of the checkout it started in; a repository whose file has no `board` has sessions with
  no board, beside teammates who have one.
- `board` is `true` or `false`. Anything else makes the whole `sync` member unusable (`board_invalid`): the
  session connects, without file sync, and says why.
- **Every member's plugin must be newer than 0.49.0.** An older one ignores the member, says so at session start
  (`.brigade.json carries members this version does not define (sync.board); ignored`), syncs the listed folders
  as before and has no board; with no listed folder it says `file sync off (no folders listed)`.
- **On a Brigade server of 0.11.0 or later the server carries the board**, for every member whose plugin is newer than
  0.65.0. No machine needs `syncthing` for it, and a member whose `sync` option is off has it too. There is no switch
  for this: the whole board is then kept on the server as well, and whoever runs the server can read it
  ([Security, section 19](../../security.md#19-the-board-and-its-work-items)). A team that does not want that turns
  the board off before its members update.
- **On every other backend, and on a server before 0.11.0, each machine needs `syncthing` on its PATH**, as for any synced folder
  ([Set the folders to sync](sync-folders.md)), and a member whose `sync` option is off has no board.
- **There the server knows people, not only labels**, from the same two versions on: each person has an id, so a
  changed label loses nobody their work, and you say who is who where a label cannot
  ([Say who is who on the board](../members/people.md)).
- **There it can be opened in a browser**, once the server's operator has set up sign-in: by members, and by people without a
  session whom a member invited ([Say who opens the board in a browser](../members/app.md)).
- **Nothing to apply to the backend.** No migration and no table: a server that keeps boards says so by itself, and any
  other backend is asked nothing.

## Where it is

The board is one folder per team on each member's machine, under `boards/` in Brigade's state directory
(`~/.local/state/brigade` on macOS and Linux, `%LOCALAPPDATA%\brigade` on Windows) and named after the team's
reference, outside every checkout: the sessions of every repository of the team on one machine read and write
the one folder, and it stays where it is when the team file is pointed at another backend URL. When that is a Brigade
server, the first session of each member there hands the server what the member's machine has. The board's sync folder id is
derived from the team alone, so every machine arrives at it without exchanging anything:

```
"brigade-" + first 8 characters of team_ref with its dashes removed + "-" + first 12 hex digits of SHA-256("/board")
```

Team `6f0f2b41-5a3c-…` gives `brigade-6f0f2b41-10ec23840280`. The folder is shared with the machine of every
teammate's online session, whatever repository that session is in; a project's listed folders stay with the
sessions of its own repository. `brigade sync status` shows the board as `team board`.

A sync adapter of the team's own gets the board in `apply` as a folder marked `"team": true`, with the team's
peers in `team_peers` and the checkout's toplevel in `root` ([Writing a sync adapter](../../sync-adapters.md#apply)).

## The lists

A board starts with `Todo`, `Doing` and `Done`. The lists are the team's own: any member names them anew, as a
whole and in order, and renames one without moving a work item
([The board's lists](../../team-member/use/work-items.md#the-boards-lists)):

```bash
brigade work-item set-lists Backlog Doing Review Done
brigade work-item rename-list review 'In review'
brigade work-item hide-list backlog          # left out of the listing; --all shows it
```

A hidden list is the team's way to keep parked or finished work out of every listing without closing it: what is open
in one stands as put off, but for the list for finished work
([Hide a list from the listing](../../team-member/use/work-items.md#hide-a-list-from-the-listing)). It is kept
on the board, so it needs no change to `.brigade.json` and is the same in every repository; a member on 0.50.0
sees every list.

A list is a state with a key, set once from its first name and never changed, and a name, which can change.
Up to 24 lists, each name up to 64 characters. A work item in a list the new ones leave out stays where it is.
A board holds 20,000 work items, 200 projects, 5,000 requirements and 5,000 releases, and each of them 2,000 changes; past either, `brigade work-item` refuses
(`conflict`, `board_full`) rather than write what would not be read.

## What the folder holds

Changes, never a work item as a file. Each act — adding a work item, moving it, a comment — is one small JSON
file, written once and never rewritten: `items/<id>/<sequence>-<time>-<random>.json`, and
`lists/<sequence>-<time>-<random>.json` for the board's lists: the lists named, one renamed, one hidden or shown;
and `roadmap/<sequence>-<time>-<random>.json` for the order of the roadmap items, which are work items of
another kind under `items/`. What a product is to do is in `projects/<id>/`, `requirements/<id>/` and `releases/<id>/`, in
change files of the same form. On a Brigade server that knows people, the server adds `people/<id>/`, one directory for each
person, with the name to show and the labels. A work item is what its changes add up to, the
last change of a field winning. Two machines therefore never write the same file, and the sync engine makes no
conflict copy. Nothing is ever removed: a closed work item stays in the folder, and so does every change.

## When it travels

On a Brigade server that keeps boards, a change is at the server as soon as it is made and on every machine that runs a
session within a second; a machine that was off has it after its next session starts. By file sync, on every other
backend, two machines exchange work items only while both run a session at the same time, as for any synced folder. A
team whose members are never online together converges through a machine that overlaps them: one that keeps a
session open, in any checkout of the team, is the always-on node.

## Turning it off

Remove the member, or set `"board": false`, and commit. Sessions started afterwards have no board and
`brigade work-item` refuses (`config`, `no_board`). The folder and its files stay on every machine, and what a Brigade
server has of the board stays on the server until its operator removes the team. A sync
engine that already shares the folder goes on carrying it while it runs for another folder.
