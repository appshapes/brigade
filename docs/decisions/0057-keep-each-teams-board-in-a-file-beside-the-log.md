# 0057. Keep each team's board in a file beside the log

- **Status:** Accepted
- **Date:** 2026-12-23
- **Supersedes:** none

## Context

The server keeps everything in memory, in an ordered log, and in a snapshot of the whole state every 2,000 entries, after which the log lets go of what the snapshot covers. A board does not fit that. Messages and sessions come and go, so the state stays small; a change of a board is kept for good. Our own board is 4 MB after six weeks, and nothing caps a team's.

An entry of the log holds 104 KiB, a bound that the server checks at its start (`LONGEST_ENCODED_BYTES`). A change may be 1 MiB.

## Decision

**The changes of each team's board are in one file of its own**, appended to, under `boards/` in the data directory: one line of JSON for each change, in the order of their positions. There is no database.

1. **The log makes a change durable.** Every change goes through it whole before the server answers, as `board.changed` records, or as `board.piece` records when it is longer than an entry; it counts as accepted with its last piece. A standby that follows the log has the boards with it.
2. **The snapshot names, for each team, the file, the position and the running hash.** The files are synced before the snapshot is written.
3. **A start holds each file against the snapshot**, cuts off what follows that position, and writes it again from the log. A file that does not match stops the start with a sentence that names it.
4. **A file has a random name**, and a removed team's is deleted once no kept snapshot has the name in it: a start may use an older snapshot.
5. **The snapshot is of format 5 once a team has a board**, and of the format before it otherwise. A server before 0.11.0 refuses format 5 and refuses the log's records of a board, so it never starts without the boards in silence.
6. **The server folds no board yet.** Nothing in it reads one. The first work item that does brings the fold.

## Alternatives considered

- **The boards in the snapshot.** Nothing new to keep in step, but every snapshot would write every board again: with ten boards like ours, 40 MB every 2,000 entries to keep a few hundred new changes.
- **The boards in the log alone**, which would then never let go. The log also holds every message and heartbeat, and each start would read all of it.
- **SQLite or another embedded database.** It would bring its own log and its own sync beside the server's, two orders to hold together, and a dependency larger than what it replaces: the only questions are "is this path here" and "what follows this position".
- **One file for each change**, as on a member's machine. Each push would sync as many files and their directories, and the server would list a directory of every team's changes at each start.
- **Start with a board's file missing or damaged, and let the members push it again.** They would, but until then the server would show and hand on half a board, and no one would be told.
- **Always write format 5.** Simpler by one line, and no operator could go back after an update, though no board had been pushed.

## Evidence

Measured on 2026-12-23 on one Mac, a release build on the Cavalry log.

- Our own board, 2,759 changes and 3.7 MB, was pushed in 1.4 s and read back in 0.02 s, 6 requests each; a start took 0.16 s.
- 35,100 changes, 54 MB: pushed in 2.1 s and read back in 0.25 s, 71 requests each; 57 MB of memory after it; a start from a snapshot that names them took 0.18 s.
- A test copies the data directory after each step of nine pushes with a snapshot after every third entry, some of the changes in pieces, cuts the unsynced end off the boards' files of a second copy, and starts a server on every copy: each has every change that was answered for. Another kills the real process while it is pushed to, eight times on each log.
- Server 0.10.2 and this build started in turn on one directory without a board, on both logs. After one pushed change 0.10.2 refused the directory, killed or stopped, with the two sentences that the operator's page quotes.

## Consequences

- The server's backup is now also the board's. The directory is copied whole, as before; a snapshot without its `boards/` starts nothing.
- A push that fails to be written ends the process, as a failed append does.
- The boards are on the disk in plain text, as the snapshots and the messages in them are. The directory is its owner's alone.
- A start reads every board's file once, and memory holds a path and two hashes for each change.
- No power cut on a real disk has been tried, as for the log.
- We would revisit this if a board had to be searched on the server by more than its path, or if one team's file grew past what a start can read in a few seconds.

## References

- Work item 583; `.context/plans/brigade-board-web-app.md`, section 2.
- `docs/developer/change/server.md`, "The boards"; `docs/project-owner/server/keep-the-server.md`, for the operator.
- [ADR 0004](0004-bound-one-principal-on-a-server-with-the-reference-backends-numbers.md), [ADR 0011](0011-remove-a-team-from-a-server-by-the-operators-command.md), [ADR 0016](0016-strike-the-promise-of-a-new-log-started-from-a-snapshot.md), [ADR 0056](0056-exchange-the-board-as-a-union-of-change-files-by-position.md).
