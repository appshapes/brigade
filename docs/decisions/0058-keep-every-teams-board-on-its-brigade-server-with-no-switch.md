# 0058. Keep every team's board on its Brigade server, with no switch

- **Status:** Accepted
- **Date:** 2026-12-23
- **Supersedes:** none

## Context

File sync alone carried a team's Brigade Board. It needs an engine on every machine and two machines that are on at the same time, and the `sync` option set to `off` took the board away with it. A team that was never told how to install the engine had a board on each machine that reached nobody. Since ADRs 0056 and 0057 a Brigade server can keep a team's board and hand it on.

What is on the board is the team's own text: titles, descriptions, comments, names. Until now none of it left the members' machines, and `docs/security.md` said so. On a server, whoever runs it can read it.

## Decision

Every team on a Brigade server that keeps boards, and whose board is on, has its board there. There is no setting for it.

1. **Three things decide**, and a session asks no request to learn them: the team is on a Brigade server, its team file has `sync.board`, and the answer to the session's own registration names `board.exchange`. The session keeps the answer for as long as it runs. A team on another backend, on an older server or with no board sends nothing it did not send before.
2. **File sync is no longer needed for the board there.** A machine with no engine has it, and so has a member whose `sync` option is `off`: that option says that no engine starts and no connection to a teammate's machine opens, and both stay true. Where file sync is on it goes on beside the server, unchanged.
3. **One watcher of a machine does the exchange for a team**, the one that holds a file lock the system lets go of when the process ends. It gives the lock up while its own connection to the server is gone, so that a command reads for itself then. It follows the board on the message watch it has open. It keeps a list of what it has read from the server, for each server and team, so a team that moves to another server starts a new list and its board is pushed there whole.
4. **A command does its work in the folder first.** `brigade work-item` reads what is new before that only when no watcher does, pushes what it wrote, and gives the server two seconds in all, the last 0.7 of them for its own change. On a machine that has the board, its change is made whatever the server says; one that has nothing of it yet refuses, because the number it would give a new work item is another's.
5. **The folder is made to agree with the server**, and not the reverse: a file that is gone comes back, and one with another content than the server's is written over.

A team that does not want its board on the server turns `sync.board` off. The changelog says that under "Who must act", before the update that begins it.

## Alternatives considered

- **A switch in the team file, off unless a team sets it.** Nothing would leave a machine without a word from the team. The owner ruled against it: "A team on Brigade Server simply gets it." The team chose the server and trusts whoever runs it with every message already, and a switch that is off leaves the team that most needs this, the one with no engine, with a board that reaches nobody.
- **Leave the board to file sync, and let the server be a peer of it.** The server would need the engine, its ports and its discovery, and a browser still could not read the board.
- **Take the board away with `sync: off`, as before.** It would keep the option's old effect and not its meaning.
- **Every session exchanges for itself.** Four sessions on a machine would send each change four times and write the same files at once.
- **A command that leaves the exchange to the watcher.** A session with no watcher would never see a teammate's change, and the measured push of a command costs 0.2 seconds at 58 ms.

## Evidence

Measured on 2026-12-23 on one Mac, with the release build of the server, TLS, and the real hooks, watchers and commands of two members, by `scripts/experiments/E21-board-exchange.py` ([the report](../experiments/E21-board-exchange.md)). At a simulated round trip of 58 ms, a change was in the other machine's folder 275 ms after it was in the first one's (the median of 40; 329 ms at the 90th percentile). With no distance it was 36 ms. The hosted server itself was not measured: that is done after the server release that carries this.

`internal/harness/e2e/rest_board_test.go` runs the same as processes: a machine with no engine and a member with `sync: off`, both offline, a session with no watcher, a change of 1 MiB made of quotes, files deleted by hand, a team that moves, and that nothing is asked of a server that keeps no boards.

## Consequences

- Whoever runs the server can read the board, and `docs/security.md`, sections 2, 19 and 20, says so. The server keeps it with no time limit.
- A text that should not have been written cannot be taken back from the server. It could not be taken back from the teammates' machines either.
- A session that was running before its plugin was updated does not exchange the board until a new session starts, because its registration was answered before the plugin knew to look.
- A file that reaches a machine from the server is written without waiting for the disk when many come at once. A machine that loses power then may lose some; the check that reads every file, at a watcher's start and once an hour, finds them and reads them again.
- Two members on different plugin versions meet: file sync goes on where it is on, and the one on the newer version hands on what came by it.
- We would revisit this if teams came to use a server whose operator they do not trust with their work.

## References

- Work item 584, and the owner's rulings on roadmap item 580. The advisor session confirmed what the plan left open on 2026-12-24.
- `.context/plans/brigade-board-web-app.md`, sections 1.3 to 1.5 and 7.
- [ADR 0056](0056-exchange-the-board-as-a-union-of-change-files-by-position.md), [ADR 0057](0057-keep-each-teams-board-in-a-file-beside-the-log.md); [the protocol](../protocol-v1.md), section 4.4.11.
