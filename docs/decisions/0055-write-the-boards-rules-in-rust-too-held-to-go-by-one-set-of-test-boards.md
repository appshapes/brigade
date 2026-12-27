# 0055. Write the board's rules in Rust too, held to Go by one set of test boards

- **Status:** Accepted
- **Date:** 2026-12-23
- **Supersedes:** none
- **Corrected:** 2026-12-23: the Consequences said that Go has no text for a work item with a time outside the years 0 to 9999; it has, with the offset the time came with. They also gave the cost of nesting, about 5 ms, as that of any
  1 MiB change; the slowest one measured since takes 121 ms

## Context

A team on a Brigade server is to have its board on that server (roadmap item 580): the server keeps the change files, gives the board to an app in a browser, and writes a change when a person acts there. So the server has to make a board out of change files, and change files out of acts. Until now only `internal/harness/workitem` did, in Go, on each member's machine. The server is written in Rust and shares no code with the Go side.

Both sides read the same files, and a member's machine goes on making its own board of them. If the two copies of the rules differ, a person in the app and a session see different boards and nothing says so. The rules are many and small: the order of changes, nine fields, the lists and their hiding, the numbers two machines took at once, sixteen caps, and what is done to every text, which leans on Unicode's tables.

## Decision

The board's rules are written a second time, in the crate `server/crates/brigade-board`. It has no I/O, no clock and no randomness of its own. `internal/harness/workitem` stays the first copy: a rule is changed there, and the crate follows in the same commit.

One set of test boards holds the two together. A case is a board's files, acts upon that board, and what the Go code makes of both: the board, and for each act the file it writes, to the byte, or why it is refused.

1. **The committed cases**, one rule each, are JSON files in `internal/harness/workitem/testdata/boards`. `make board-cases` writes Go's answers into them. `make test` makes the answers again and fails when a committed one differs, so a changed rule lands with its cases. The crate's tests read the same files and fail while Rust answers otherwise, so a rule changed in Go alone turns CI's `server` job red.
2. **The random cases** are 1,500 new boards in each run of `make server-test`, with two random acts on each. The run prints its seed, and a case that fails is made again from the seed and its number, cut down, and committed beside the others.
3. **The facts of Unicode** that the rules lean on are held for every character, by one hash for each fact. The case-folding and format-character tables of the crate are generated from Go's, and `unicode-normalization` is pinned to the release with Go's version of Unicode. It moves when Go's does.

No Go test reads anything under `server/`, and no Go package depends on it.

## Alternatives considered

- **Run the Go code on the server**, as a child process of the Rust one. One copy of the rules, but a second program to build for each platform, ship, start, watch and restart, in a server that is one binary by design, and a round trip between two processes for each change.
- **Compile the Go code to WebAssembly** and run it inside the server. One copy again, but a WebAssembly runtime is a far larger dependency than 1,300 lines of rules, and the server names each crate it links for that reason.
- **Let the server relay the files and fold nothing**, with the rules in the browser. The app would then hold a third copy, in TypeScript, and each page would fetch every change of the team to show one list.
- **Tests on each side alone.** Each would say what its author believed the rule to be. The differences below were all in what nobody had thought of.

## Evidence

Measured on 2026-12-23, on the working tree that this ADR lands with.

- The team's own board (343 work items) and 4,500 random boards folded the same on both sides in the prototype of work item 581.
- The cases of this change then found four differences that those boards had not shown: Go reads `-0` as a whole number and serde does not; Go's NFC puts a joiner after thirty combining characters in a row, counted over the compatibility form and with the later letters of a Hangul syllable among them; the newest `unicode-normalization` has Unicode 18.0 where Go has 17.0; and the prototype wrote a change of the lists or of the roadmap past the 2,000 that a reader folds.
- Eighty-three faults were planted in the crate, one at a time, and run against the committed cases and the test beside them. Eighty-one were found. The other two change no board: a first composing whose work a second one repeats, and a vertical tab in a credential, which is removed before the test for one.
- The committed cases take 1 s in Rust and about 7 s in Go, most of it for the one board of 20,002 work items. The random ones take about 25 s, most of it writing small files.

## Consequences

- A change of the board's rules costs a second one, in Rust, and a run of `make board-cases`. So does a change of `protocol.Sanitize` or of `doing.CarriesCredential`, which the rules stand on.
- A new version of Unicode in the Go toolchain needs `make board-cases` and a `unicode-normalization` that has the same version. Until both are there the tests fail.
- The files come from any member's machine, so the crate's cost has to follow their size, which the Go side, on a member's own machine, need not mind. A 1 MiB change takes about 5 ms however deep it nests, other hostile ones measured took 13 to 121 ms, the slowest being one with 250,000 tags, and what lies past a reader's cap is kept by its name alone.
- Three things are in no case. Go refuses a comment that is not UTF-8, and Rust cannot be handed one. A time whose offset takes it outside the years 0 to 9999 is folded alike by both; Go writes it with the offset it came with, and Rust, which writes every time in UTC, writes the nearest time that RFC 3339 can say there. A file named `lists`, `roadmap` or `items` where the directory belongs counts as skipped in Go; the crate is handed files below those directories and passes over any other.
- We would revisit this if the rules began to change often, or if the server could run the Go code without a second program.

## References

Work item 582, under roadmap item 580; the design in `.context/plans/brigade-board-web-app.md`, section 3 (work item 581). `docs/developer/change/server.md` says how the cases are used. ADR 0016 (the log), ADR 0047 (the board's state from its names).
