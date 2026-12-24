# 0056. Exchange the board as a union of change files, by position

- **Status:** Accepted
- **Date:** 2026-12-23
- **Supersedes:** none

## Context

A team's Brigade Board is a folder of change files, and a file is never changed once it is written. Until now file sync alone carried it between the members' machines. A team on a Brigade server is to have its board through the server (roadmap item 580), so that a machine with no sync engine has it, a session that was offline catches up, and an app in a browser can show it.

Machines are offline, hold half a folder, run versions of different age, and any of them can overwrite a file in its folder. The server can be put back from an older copy of its disk. Whatever the exchange is, none of that may lose a change or leave two machines with different boards.

## Decision

The contract gets two requests (its section 3d). A member **pushes** files, each a path and a content, and **reads** what is new after a cursor. The server keeps the union of all it was given, in the order it came.

1. **The first content of a path stays.** A push of the same content is `known`; of another one, `differs`, with the server's own, which the caller takes. So all copies end the same.
2. **The server judges a file's form and not what it says**: the path, the size, and that the content is one whole JSON document. It hands on what it cannot read, so an older server never stands between two newer members. A file that a crash cut short is refused, because the first content stays for good.
3. **A cursor is a position with a running hash** of the paths and contents up to it. A server that does not know it says `reset` and answers from the beginning, and the caller pushes what the server lacks. A caller believes that the server has what it read from it up to its cursor, and not what it pushed: a server put back from an older copy knows an older cursor and says no `reset`.
4. **The server writes no change of its own from what a board seems to lack.** Nobody can say that a board is whole.
5. `receive`, which every session's watcher already holds open, also answers when the board has moved past a cursor (`board_after`).
6. A connection is kept after these two requests and `receive`, and after no other. A request on a connection that is just being closed may have been carried out and has to be made again, so a client sends on a kept connection only what does no harm when it is made twice.
7. A server may leave the section out. It names `board.exchange` in `/v1/info` and in the answer to a registration.

One principal may push 64 MiB of new files in an hour, counted in memory. A principal whose pushes are all known or refused makes no record and is not counted. What bounds it is what bounds every request that changes nothing: 1 MiB of content in a push, a body of 8 MiB, eight bodies over 1 MiB read at once on the whole server and only for a caller it knows, no more read from the disk than an answer holds, and one engine that answers in turn.

## Alternatives considered

- **Send the acts and let the server make the changes.** The server would then be the only writer, and a machine that is offline could change nothing, which a member can do today.
- **Compare the two sides by a list or a tree of hashes.** It finds any difference at once, but each exchange costs in proportion to the board, or several round trips. A position costs one short string, and the whole list is sent only after a reset.
- **A cursor that is a number alone.** After a restore the server would give the same numbers to other changes, and a machine would pass over them without a word. The hash is what tells the two apart.
- **Refuse a shape the server does not know.** Every release of the plugin that adds a member would then need the server updated first.
- **Refuse an empty file and nothing else**, the first proposal. A file cut short or filled with NUL bytes is not empty, would take its path for good, and would be written over every good copy.
- **Keep every connection.** Each request after the first would save a round trip, or three with TLS, but a send or a join would now and then fail with no answer, and a client that repeats it does it twice.

## Evidence

Measured on 2026-12-23.

- With the prototype of work item 581, at a simulated round trip of 58 ms, an act on a kept connection took 72 ms and on a new one 194 ms (the plan's section 9).
- With this change, on one Mac with the Cavalry log and no distance: our own board, 2,759 changes and 3.7 MB, was pushed in 1.4 s and read back in 0.02 s, 6 requests each.
- The 62 test boards of ADR 0055, each pushed whole to one team and backwards in two overlapping halves to another, fold to the same board, and neither holds a file that was not pushed.
- One list of questions, `TestTheBoardsRequests`, passes on the stand-in server and on `brigade-server`.

## Consequences

- The contract, the server and the stand-in change together from now on. The adapter's commands come with work item 584, and no server release is made before it, so the section can still change with what the adapter needs.
- A path that got a wrong content first keeps it. The remedy is a later change, as for any mistake on the board.
- Nothing caps what a team's board adds up to, as ADR 0004 has it.
- A proxy in front of a server has to let a body of 8 MiB through, where 1 MiB was enough.
- We would revisit this if a board grew so large that a reset, which sends all of it both ways, became a burden.

## References

- Work item 583; its comment of 2026-12-24, 02:10 UTC, has the advisor session's answers on what the plan left open. Roadmap item 580 has the owner's rulings.
- `.context/plans/brigade-board-web-app.md`, sections 1, 7.1 and 9; [the contract](../backend-rest-v1.md), section 3d; [ADR 0004](0004-bound-one-principal-on-a-server-with-the-reference-backends-numbers.md); [ADR 0057](0057-keep-each-teams-board-in-a-file-beside-the-log.md), where the server keeps it.
