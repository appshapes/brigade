# 0132. Keep a board's files beside the board, and delete what no work item names

- **Status:** Accepted
- **Date:** 2026-12-30
- **Supersedes:** none

## Context

A work item gets files (roadmap item 780). What a file is called, how large it is and its SHA-256 are a change of the board, which every member's machine has. The bytes are too large for that: a change holds 1 MiB, and every change of a board is on every
machine for good.

The server that keeps them is one program on a small machine. Its log and its snapshots are read at each start, its nightly copy stops it while it runs, and a full disk ends it. Any member's machine can write any change of the board, under any name
([Security, section 19](../security.md#19-the-board-and-its-work-items)), so what a change says of a file proves nothing, and neither does a change that takes one away.

The owner decided that the operator says where files are kept (decision `780 ebf94211`), and that a removed file is "Closed at once, deleted after 30 days" (`780 9b94d0a9`).

## Decision

- **The server's side alone has the bytes, and passes them itself.** One file each, in a folder: `files/` in the data directory, or another that `--files` names. `--files off` keeps none.
- **The folder is the list.** No entry of the log and no snapshot says which files there are, so an older server starts on the directory as before. A file's id is made of the team, the account and the upload, and a file that is there is never written again.
- **One rule deletes:** a file that no work item has had for 30 nights goes. It covers a removed file, an upload that nobody finished with, and a board that was put back from an older copy. The server counts the nights on which it looked and the file had no work item, so a
  server that was off for a month deletes nothing on its first day.
- **Whoever may read the board may open its files,** asked at every request. A file that no work item has is given to nobody.
- **What a file is, its bytes say:** PNG, JPEG, GIF and WebP by their first bytes are pictures, and everything else is a download without a type. The name decides nothing.
- **A file comes in pieces of at most 512 KB,** in the requests that the app makes already, so no operator changes a proxy. An upload that broke off goes on where it was.
- **Limits, each an option:** 25 MB a file, 5 GB a team, 250 MB for a person in an hour. No file is taken that would leave less than 2 GB of the disk free, or a tenth of a smaller one.
- **The files are in no copy that has to stop the server.** A file that is there never changes, so it is copied afterwards, with the server running. `server-update.sh` leaves the folder out of its copy and takes it along when it puts another directory in place.
- **The server notes which folder has its files,** by a mark in the folder and the same one in the data directory, and does not start on another one. A disk that is not there is then no board without files, and the 30 nights do not begin.
- **The nights are counted beside the files,** and not in the data directory: put back from a copy, that one would bring an old count for a file that a work item has had again since. One server at a time uses a folder, and a copy of a data directory has no hold on the files of the first.

## Alternatives considered

- **The bytes in the log, or on the board as changes.** Both are one place and one copy, and both are kept for good, on every machine or in every snapshot.
- **A list of files in the server's state.** It would say at once what is there. It is a second truth beside the folder and the board, and an entry that the release before does not know.
- **Deleting at once when a file is removed.** Turned down by the owner's answer: one forged change could then end a team's files for good.
- **A folder beside the data directory by default.** The nightly copy would be short without any step. The server's user may not write there, so an update would stop until the operator made one.
- **A signed address that the browser asks a store for.** It works for whoever has it until it ends, and carries none of our headers.

## Evidence

- Eight kinds of file were opened in eleven ways in Chromium, Firefox and WebKit on 2026-12-30 ([the research for 780](../research/work-item-files.md)): with no protection they ran as the app, and with the headers of this decision nothing did.
- The first real board that we counted has 7 files on its open cards, 465 KB together, and gains 35 to 110 a month, 66 KB each on average.
- Tests hold the pieces, a stop in the middle, the limits, the nights by a clock that they move, the mark, the headers for each kind, and that an update and a way back leave the files where the running server looks (`store.rs`, `tests/app.rs`, `server_update_test.go`). How long a copy takes was not measured.

## Consequences

An older server passes over the folder and gives out no file; after the next update all are there again. An operator who leaves the copy as it is has everything in it and waits longer for it. One who puts a copy back must put the files' folder back too, and the server says so.

A file that was removed is on the disk for 30 nights more, and in the operator's copies for as long as those are kept. A forged change can hide a file from everybody, for 30 days with a way back and after that for good.

A second place to keep files, such as an S3 bucket, does what this folder does: take, give, count, delete. We look at this again when a team's files do not fit on one disk.

## References

Work item 782 of roadmap item 780; decisions `780 ebf94211` and `780 9b94d0a9`; the plan, [`.context/plans/files-on-work-items.md`](../../.context/plans/files-on-work-items.md), sections 1 to 5 and 8; [Run the server](../project-owner/server/run-the-server.md#files-on-work-items) and
[Keep the server](../project-owner/server/keep-the-server.md#back-it-up).
