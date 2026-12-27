# 0066. Judge an act on the folded board, and take it only if the board still stands there

- **Status:** Accepted
- **Date:** 2026-12-24
- **Supersedes:** none
- **Corrected:** 2026-12-24: point 1 of the Decision says that past the eight tries the person reads that the board keeps changing and to try again, and the Consequences said that the bound is looked at again when a person reads that on a real board. No person reads it: the server gives that answer, and the app sends the act again by itself, under the same id, and shows nobody the refusal. The server's log has a line each time now, and the Consequences name that line as the sign.

## Context

The app shows a team's board ([ADR 0063](0063-serve-the-app-from-the-servers-own-binary.md)), and a person is to change in it everything that `brigade work-item` and `brigade roadmap` change. A change of the board is one more file, whose content depends on the board as it is: the next number, the list's key, whether the text was changed meanwhile. On a member's machine a lock on the folder holds the board still while the command reads and writes.

On the server the folded board is kept beside the engine, because folding ours takes 78 ms and the engine is one thread that every message of every team waits for. The engine alone writes. So between reading the board and writing the file, a member's push, another person's act or a removal can come. A browser also sends an act again when the answer was lost, for up to an hour, and the server may have started anew in between.

The rules are written twice already, and [ADR 0055](0055-write-the-boards-rules-in-rust-too-held-to-go-by-one-set-of-test-boards.md) holds what the board reads as to Go. What an act refuses, and what it writes, was in the commands alone.

## Decision

1. **An act is judged on the folded board, beside the engine, and becomes one change file at the most.** The engine takes the file only when the board still stands at the place it was judged at and the browser is let in at that moment, as the person it was judged for. The two conditions and the writing are one step of the engine. When the board has moved, the act is judged again on the newer board, eight times at the most; past that the person reads that the board keeps changing and to try again.
2. **An act that is sent again finds its own file.** The last eight hexadecimal characters of the file's name, and the id of a new work item, come from a hash of the person's id, the team and the act's id. An act whose file is on the board already, with that ending, that person's id and no session, is answered as done, with the board as it is by then. For somebody whom the owner has joined to another person since, the ids they had before are looked for too. The board itself is the record, so nothing else is kept and nothing runs out.
3. **An act that wrote nothing, or was refused, is judged anew** when it comes again, since it left no file.
4. **The change is signed with the person's name of now and their id, and carries no session.** The time is the server's clock.
5. **The rules of an act are held to the commands.** `internal/harness/workitem/testdata/acts.json` has boards, acts and answers. The answers come from the real commands, by `make board-cases`; a Go test fails when they differ from what the commands do, and a Rust test when they differ from what the server does. No answer is written by hand.
6. **A title, a description and the board's lists carry what the browser had read**, cleaned as the board cleans it. When the board has another by then, the act is refused and the person sees both. Every other field is the last one's to write, as with the commands.
7. **An account may write 64 MiB of new changes in an hour**, as a member's installation may. A person with several accounts has as many times that. No limit by number is added.
8. **What only the team's owner may do in the app**, to confirm the list, to join two persons and to part an installation, is what `brigade board` does, with the owner's account in the place of the owner's installation. The engine asks at that moment whether the account is the owner's.

## Alternatives considered

- **Judge on the engine's thread.** It would need no second look at where the board stands. The engine would have to hold every open board folded, and each act would hold up every team.
- **Lock the board while an act is judged.** Members push all the time, and a push would wait for a person's act, on a lock that spans two threads.
- **Take the file without looking whether the board moved.** The board is made to be merged, so nothing would break. Two new work items would take one number, and a text would be written over one that the person never saw.
- **Keep a list of the acts that were done.** It would answer one that wrote nothing as the first time too. It is a second record beside the board, has to outlive a restart, and has to be thrown away some day.
- **Write the server's rules for an act from the commands' source alone, with tests of their own.** The two would part with the first change of either.
- **Send only what changed and let the later text win.** It is simpler, and loses what a colleague wrote without a word.
- **A limit on the number of acts.** A tab that runs wild could fill a work item's 2,000 changes in an hour. A person who is let in is a member of the team or was invited by one, and a removal ends it.

## Evidence

All of 2026-12-24.

- **91 acts on made-up boards**, refusals included, come out of the server as out of the commands, byte for byte in what the file says (`crates/brigade-board/tests/acts.rs`, `internal/harness/commands/workitem_acts_test.go`).
- **Once and no more**: an act sent twice with a colleague's change and a killed server between them is one file; two people with 25 comments each at one work item, while a member pushes 60 changes, are 50 comments (`crates/brigade-server/tests/app.rs`).
- **Read back by the command**: what two people do in their browsers, each act sent twice, `brigade work-item show` prints once with who did it (`internal/harness/e2e/rest_app_test.go`, through the built server and the built `brigade`).
- **In the page**, in Chromium, Firefox and WebKit on the built server: two people who edit one description, an invited person who invites another, the owner's list (`server/app/test/server.test.ts`).
- **Not measured:** how often an act is judged twice on a real team's board, and eight times in a row on any.

## Consequences

- A change to what a command writes or refuses is made in Go and in Rust in one commit, with `make board-cases`.
- An act costs a fold's lock for as long as judging takes, so two acts on one board go one after the other.
- An act that wrote nothing and is sent again late, after somebody else's change, may write then. The person asked for exactly that.
- Two files of one work item can end in the same eight characters by chance. The person's id is looked at as well, so nobody's change passes for somebody else's; one person's own two acts would have to meet in 32 bits on one work item.
- Whoever is let in by a link now writes texts that sessions read. [Security, section 23](../security.md#23-the-board-in-a-browser) says what follows.
- We would revisit the bound of eight when a real server's log says that a team's board changed during each of the eight tries. The app sends the act again and shows nobody the refusal, so the log is where it is seen.

## References

- Work item 588, with the advisor session's rulings of 2026-12-24.
- `.context/plans/brigade-board-web-app.md`, section 6.1; `server/app/src/shapes.ts`; `server/crates/brigade-board/src/act.rs`; `server/crates/brigade-server/src/app/board.rs`.
- [ADR 0055](0055-write-the-boards-rules-in-rust-too-held-to-go-by-one-set-of-test-boards.md), [ADR 0057](0057-keep-each-teams-board-in-a-file-beside-the-log.md), [ADR 0063](0063-serve-the-app-from-the-servers-own-binary.md).
