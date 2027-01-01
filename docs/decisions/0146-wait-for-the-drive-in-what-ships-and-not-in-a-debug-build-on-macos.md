# 0146. Wait for the drive in what ships, and not in a debug build on macOS

- **Status:** Accepted
- **Date:** 2027-01-01
- **Supersedes:** none

## Context

A Brigade server answers a request once what it wrote is on the disk. In Rust that is `File::sync_all` and
`File::sync_data`, and on macOS both are `F_FULLFSYNC`: the drive empties its whole queue, whoever wrote what is in it,
before the call returns. macOS's own `fsync` hands the data to the drive and does not wait for that.

Every test of the server starts servers of its own, which sync as a real one does. Several teams' runs share one Mac,
and there these tests and everybody else's wait for the same queue. On 2027-01-01 another team's suite took 13.1 minutes
beside our server's gate and 8.1 alone, with two thirds of the processor idle: what waited were the starts of its
database servers, which sync as well (work item 827).

## Decision

Every sync of the server goes through one module, `brigade_log::disk`, and `server/clippy.toml` refuses one that does
not. It asks for `sync_all` and `sync_data`, as before, in every build but one: a debug build on macOS asks for the
plain `fsync`.

Nothing that ships is a debug build. There is no option and no variable, so there is nothing that an operator could
set. A debug build on macOS says at its start that it does not wait for the drive and is not for real data.

## Alternatives considered

- **An option or a variable of the server.** Lost: an operator could set it, and lose messages when the power goes.
- **`cfg(test)`.** Lost: it reaches the unit tests of one crate alone, and neither the log below them nor a server that
  runs as a process.
- **A cargo feature.** Lost: every command would have to name it, and one that forgets it says nothing.
- **A disk in memory for the tests' folder.** Lost: it takes memory from every team, and a killed run leaves the volume
  on the developer's machine.

## Evidence

All on 2027-01-01, on the Mac that the teams share.

The follower's 187 tests, once each way, one run after the other beside another push's tests:

| Sync | How many | The tests took |
| --- | --- | --- |
| full, as before | 33,488 | 118 s |
| plain | 33,484 | 31 s |

None of them was Cavalry's: these tests run on the file log. They were counted with a change that is in no commit: each
call of `disk` added a byte to a file, whose size is the number, and a copy of Cavalry did the same with its own.

`make server-test` with the plain sync, counted the same way: 47,741 syncs of ours and 5,513 of Cavalry's, which stay full.
So about one in ten is still a full one, in `brigade-log`'s tests, the tests on the feed and the conformance suite's second
pass. The server's 519 unit tests had 40,598 of ours and none of Cavalry's. The target took 7 min 26 s, and 9 min 8 s with
the full sync an hour before; the unit tests 37 s and 119 s. What else ran on the Mac was not the same in the two runs.
The syncs of the Go programs in it, which Go makes full ones too, were not counted.

The other team counted how long its database servers took to start, as the reason for all this:

| Its suite ran | Starts over 8 seconds | The longest |
| --- | --- | --- |
| beside our gate with the full sync | 42 | 55 s |
| beside our gate with the plain one | 9 of 231 | 11.8 s |
| on a quiet machine | 7 | 11.4 s |

Its tests took 13.1, 9.35 and 8.1 minutes. Of the nine, one was among the 105 starts beside Cavalry's full syncs, and seven
fell within 16 seconds of the Go programs' part.

Cavalry's team measured single syncs there, in one run of a script, as the median in milliseconds:

| What | Alone | Beside four that sync fully | Beside four that sync plainly |
| --- | --- | --- | --- |
| a recording's two syncs, plain | 0.04 | 8.00 | 0.10 |
| the same two, full | 7.99 | 15.99 | not measured |
| a neighbour's one full sync | 3.97 | 8.01 | 4.99 |

So a plain sync waits behind any full one on the same drive: a run that has some full ones in it, its own or a neighbour's,
is not free of waits, and a neighbour is helped in any case. Not known: why two waits of 47 and 48 ms came beside four
plain writers, and only there.

Every build that ships is made with `cargo build --release`: `.github/workflows/release-build.yml` (two lines),
`.github/workflows/deploy-development.yml`, `server/Dockerfile` and the Makefile's `server-build`. `cargo test`, the Go
tests against the built server and the app's end-to-end tests run `target/debug`.

No test proved more before. A test ends a process, and what that process wrote is there afterwards either way; what the
plain `fsync` leaves out matters when the power goes, which no test of ours tries.

## Consequences

The server's tests wait less for other runs on a Mac, and other runs wait less for them. CI's `server` job runs every
test with the full sync, because it runs on Linux. On a Mac one unit test asks for the full one itself, of a file and of
a directory, and the checks of versions apart that run a released server ask for it in every sync: they go on weighing
on the disk as the server's tests did (about 10,000 small transfers a second for a minute, measured on 2027-01-01).

What is given up: on a developer's Mac nothing shows any longer how the server behaves where a sync takes long. Whoever
keeps real data on a debug build on a Mac can lose the last of it when the power goes, and is told so at each start.

Go's `File.Sync` is the full one on macOS too, so the `brigade` binary and the Go tests still weigh on a shared Mac. That is
what is left, and it is not decided here.

Cavalry, the log that the feed is recorded in, makes its syncs itself, and they stay full in our tests: about one in ten. It
is a library, whose debug build is every user's, so it does not go by the build. Beside those the other team had one slow
start in 105, so nothing is asked of it. Its team offers a setting that a test's harness would turn on, if that changes.

We would come back to this if something that ships were ever built for debugging.

## References

Work item 827 (lot H1), and its decision `76c52a84`. `server/crates/brigade-log/src/disk.rs`, `server/clippy.toml`,
ADR 0142. Apple's page of `fsync(2)`, which describes `F_FULLFSYNC`.
