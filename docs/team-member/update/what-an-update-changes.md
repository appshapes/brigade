# Know what an update changes

## What you have to do

A version's section in [CHANGELOG.md](../../../CHANGELOG.md) opens with "Who must act": one line each for a
Team Member, a Team Admin and a Project Owner. Yours says what to do before or after the update, for which
harness and by when, or `nothing`; the entries below it have the detail. When an update skips releases, read
the line of each section between your version and the new one. The sections up to 0.57.0 have no such lines:
read their `Changed` entries.

## What your sessions share

An update can change what your sessions share, and the version's section in [CHANGELOG.md](../../../CHANGELOG.md)
says so. Two examples that already shipped: from 0.10.0 every session reports its Brigade version to the roster;
the release that added `brigade doing` lets your session's model publish one sentence about its work, where your
permission settings let Brigade ask ([What teammates see about your session](../use/your-session-on-the-roster.md)).

## Who is behind

The VERSION column of `brigade sessions` shows each session's plugin version. The moments where it matters:

- **Before a project commits a `sync` or a `polling` member**, every member's plugin must be 0.11.0 or later. An
  older plugin reads `.brigade.json` against a closed schema and refuses the whole file: its sessions say
  `Brigade: not connected (config: team_file_unknown_field): fix .brigade.json.` and connect to nothing until that
  member updates.
- **Before a project names a state folder** (`sync.state`, 0.43.0), members on an older plugin still connect and
  sync the folder, but keep no state entry and are listed roster-only in the digest; 0.43.1 is the first
  release whose digest reaches a person on Slack by their email address, and 0.44.0 the first where anyone
  subscribes to it from their own session (`brigade report subscribe`; the 0.43 file with one manager keeps
  reading, and `brigade report configure` is gone), and 0.45.0 the first that accepts a state folder inside a
  synced folder (`"folders": [".brigade"], "state": ".brigade/state"`): an earlier plugin reads that shape as
  `state_not_listed` and syncs nothing, not even the folder, until that member updates; 0.45.1 is the first that
  marks the commits a session made in its own checkout, so a commit pulled into another is credited to the maker
  alone, while an earlier member's commits are credited to every session that lists them, as before.
- **Before a project turns its board on** (`sync.board`), every member's plugin must be newer than 0.49.0: an
  older one ignores the member, syncs the listed folders as before and has no board
  ([Turn on the Brigade Board](../../team-admin/configure/board.md)).
- **On a team on a Brigade server that keeps boards** (server 0.11.0 or later), a plugin newer than 0.65.0 exchanges the
  team's board with the server, and an older one goes on with file sync alone. The two meet: a member on the new one
  hands on to the server what file sync brought them. A session that was running before the update exchanges nothing
  with the server until a new session starts.
- **Your team's server may be older or newer than your plugin.** Both orders work. `brigade whoami` says the server's version,
  and a command that needs a later one says which.
- **Around 0.16.0**, which changed how a synced folder's id is made: members on either side of it do not exchange
  files until the last one has updated ([Sync folders](../use/sync-folders.md)).
- **Before a team moves to a Brigade server**, a member's plugin must be 0.55.0 or later for their next session
  to follow the team with no command of theirs, and 0.56.0 or later for a session that is running to follow. A
  team that leaves a Brigade server for another is followed from 0.57.0, the first plugin that reads a server's
  record of where a team went. An older one does not follow, and its member updates or joins the server with the
  secret file ([When your team moves](../join/follow-a-move.md)).

## Plugin versions and migrations are independent

A migration only ever appends RPC parameters with defaults, so an older adapter works unchanged on a migrated
project, and a newer adapter works on a project not migrated yet: it names a new parameter only when it has a value
for it, and when the project refuses one it sends the call again without it, drops that value rather than the call,
says so once on stderr, and tries again every ten minutes. What you lose until the owner migrates is only what the
migration adds, per migration: the MODEL and CONTEXT columns, the VERSION column, the label fill, the sync peer.
A blank VERSION cell is therefore an answer too: that plugin predates 0.10.0, or the project lacks the migration
that stores it.
