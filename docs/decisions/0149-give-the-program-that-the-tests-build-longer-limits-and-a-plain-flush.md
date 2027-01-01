# 0149. Give the program that the tests build longer limits and a plain flush

- **Status:** Accepted; superseded in part by 0153
- **Date:** 2027-01-01
- **Supersedes:** none

## Context

Brigade gives its own calls short limits: 3 s to ask an adapter what it is, 1 s to close a session, 2 s for a command of the
board. They are right for a person who waits. Many tests start the real program, and on a machine that is busy with other work
such a call runs out of time with nothing wrong. ADR 0142 made the limits of the tests themselves long; it could not reach
those inside the program, which no fixture can raise.

The second thing is the drive. In five places the program flushes what it wrote: a file put in place whole, its folder, a
pidfile, a file fetched in pieces, and the sink of a waiting message. On macOS Go's `File.Sync` is the full flush
(`F_FULLFSYNC`), which empties the drive's own cache, and everybody who writes on that machine waits for it. ADR 0146 took it
out of the server's tests; the Go tests still made one or two for each file.

The Makefile said that widening the program's limits is the owner's decision. He was asked on 2027-01-01.

## Decision

The program that our tests build differs from the one that ships in two ways, by the build tag `longlimits`: a limit that ends
a call is twenty times as long, and a written file is flushed with the plain `fsync`. What ships is unchanged.

`internal/limits` holds both. A limit is a constant with `limits.Times` in it, which is 1, and 20 with the tag. A flush goes
through `limits.Flush`, and the linter refuses another. Nothing outside the build can set either: no variable, option or file.

An interval, a pause and a window stay as they are, because they are behaviour. So do the limits that are long already: one
HTTP request of an adapter (17 s to 20 s), a SessionStart hook (55 s), and whatever has a minute or more.

Three checks hold the shipped program. `TestTheShippedLimits` reads the source and compares each limit with
`internal/limits/testdata/shipped.txt`. `TestNoBuildOfWhatShipsNamesTheLimitsTag` holds that the tag stands in the lines that
run or lint tests and nowhere else. CI's `fast` job runs one end-to-end test on the program as it ships.

This is not the end state. The tests go back to the shipped limits once they have a machine of their own: `go_limits_tag` in
the Makefile is emptied, and nothing else changes.

## Alternatives considered

- **Keep the shipped limits in the tests.** Lost for now: those tests would go on needing a turn on the shared machine. It is
  where the owner wants to go, with a testing host of their own.
- **Longer limits alone.** Lost: each file that a Go test writes would still hold up everybody else's drive.
- **A variable of the environment that the tests set.** Lost: what ships would read it, and a session's environment is not to
  be trusted with the program's limits.
- **Hold the bytes of the release to be the same before and after.** Lost: a changed source file moves the line tables, so
  they differ and the difference says nothing.

## Evidence

Measured on 2027-01-01 on the shared Mac (macOS, 18 processors), at the lowest priority, beside other sessions' work.

- One whole run of the Go tests (`make test`) made 70,686 flushes through `limits.Flush`, counted by a change that is in no commit. Before this
  decision each of them was a full one. 20,228 were the hooks' tests, 11,495 the commands', 6,936 the program's own.
- `internal/harness/hook` took 191 s without the tag and 25 s with it, one run after the other, both green.
- The times of all packages together were 857 s, and 1,097 s in the run before the change. The two did not run beside the same things, so this
  is a hint and no measurement.
- No test went red at a limit in that run.

**Not shown:** that the tests stay green on a machine that is full. `.github/workflows/go-under-load.yml` is made for that: the same tests three
times on a busy runner of GitHub's, with the longer limits and with the shipped ones. It had not run when this was written.

## Consequences

A test that starts the program no longer goes red because the machine is slow to give it a turn. A call that hangs is ended
later in a test, and one that became slow on an idle machine is no longer found by a red test, except by the one that CI runs on the shipped
limits. Whoever adds a limit writes it with `limits.Times` and adds its line to the list, or the test fails.

What is tested is not what ships, to the letter, in these two things. We accept that until the tests have a machine of their own.

## References

Work item 827; the owner's decision `827 07dfb464`; ADR 0142 (the limits of a run of ours) and ADR 0146 (the server's flush);
`docs/agent/repository/gates.md`.
