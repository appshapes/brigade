# 0142. Let a time limit in our own runs only end a hang

- **Status:** Accepted
- **Date:** 2027-01-01
- **Supersedes:** none

## Context

Several lanes and teams share one developer's machine. A test that holds something to a few seconds goes red there
when the machine is busy, with nothing wrong. So that such tests stay green, every heavy run has had to wait for its
turn. The owner asked on 2026-12-31 that this end, as soon as is convenient (work item 827).

The conformance suite is the clearest case. The protocol promises that a message reaches a watch within 5 s and that
a watch is gone within 5 s of being told to (BAP/1, 4.4.9), and the suite judges any adapter by those numbers, other
people's too. Our own tests run the same suite: `TestMutantsFailExactlyTheirCases` runs five of them side by side, to
ask whether the suite finds a broken adapter. It was red twice on 2026-12-31, at C-08, and stopped a release.

## Decision

A time limit in a test or a run of ours ends a hang and does nothing else, so it is long: a minute, where a second is
what one expects. A number that is itself a promise is held where the run has a machine to itself, which is CI.

For the conformance suite: it has an option, `--limits-at-least`, which makes each limit on a watch the longer of the
protocol's own number and the option's. Without it the protocol's numbers stand, so whoever judges an adapter does so
as before. Our own Go tests of the suite and the two conformance lines of `make test` pass a minute. CI's `fast` job
passes `conformance_limits=0s` and its `supabase` job passes nothing, so that the `fs`, `rest` and `supabase` adapters
are each held to the protocol's numbers on every push. The gates of the monthly jobs have the minute of `make test`:
`fast` holds the numbers on the pull request that such a job opens.

A wait in which nothing may come keeps its own short number, because it is waited out on every run. The first limit
that runs out spends the option: the rest of that run has the protocol's numbers, so a hang costs a minute once. A
report of a run with longer limits says so, in its first line and in its JSON, and names the case in which the first
of them ran out.

## Alternatives considered

- **Raise the suite's 5 s for everybody.** Lost: the number is the protocol's, and an adapter that is too slow would
  then pass.
- **Run such a test again when it is red.** Lost: a test that is run until it passes hides the fault it is there for.
- **Go on taking turns.** Lost: it costs every lane its waiting, and a machine that is busy for another reason turns
  the same tests red.
- **Pass the minute in CI as well.** Lost: the `fs` adapter would then be held to the protocol's numbers nowhere, and
  a slow adapter would be found by nobody.

## Evidence

The two red runs of 2026-12-31 are on work item 827: two of five, at C-08, with about a third of the cores busy.

Runs of 2027-01-01 on that machine, which has 18 cores:

- The `fs` adapter with each watch started 6 s late, ten watch cases. With the protocol's limits nine were red, each
  because nothing came within 5 s; the tenth, C-37, has 10 s. With a minute all ten were green.
- The `fs` adapter with a watch that never says anything, the whole suite, with a minute: the first watch case took
  60 s, the nine others 5 to 10 s each, and the run 128 s. The report named all ten and the case whose limit ran out.
- The package's own tests under the race detector, twice, beside other teams' suites: green in 78 s and in 80 s, and
  each broken adapter failed exactly its cases, the five suites side by side in about 50 s each. None of them waits a
  limit out, so the minute made no run longer. The load was 6.3 at most, so these runs do not show that the tests
  pass on a full machine.

That proof, with every core busy, is a done criterion of work item 827 and had not been made when this was written.

## Consequences

A busy machine no longer turns these tests red. What is given up: an adapter that becomes slow is seen in CI and no
longer by `make test` on a developer's machine. When a limit has run out, the cases after it have the short ones
again, so on a busy machine they can be red for no other reason: read the first failure first. Whoever writes a test with a time limit asks which of the two it is, a promise or the end
of a hang. We would come back to this if CI's runners became too busy to hold the protocol's numbers.

## References

Work item 827, and its decision `5445a886`. `internal/conformance/t.go` (`Limit`), the Makefile's
`conformance_limits`, `.github/workflows/ci.yml` (`fast`), [BAP/1](../protocol-v1.md) 4.4.9.
