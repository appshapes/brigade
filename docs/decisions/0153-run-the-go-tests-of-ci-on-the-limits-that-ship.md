# 0153. Run the Go tests of CI on the limits that ship

- **Status:** Accepted
- **Date:** 2027-01-01
- **Supersedes:** 0149 in part: where the tests have the longer limits, and the one test that CI ran on the shipped ones

## Context

ADR 0149 gave the program that our tests build limits twenty times as long, because on the shared Mac a call could run out of time
with nothing wrong. The build tag stands in one place of the Makefile, so CI's tests got the longer limits too. CI then held the
shipped program with a single end-to-end test.

CI does not have the Mac's trouble. Each job of `ci.yml` has a machine to itself, and ADR 0149 says itself that the tests go back to the
shipped limits once they have a machine of their own.

## Decision

The `fast` job of `ci.yml` runs the Go tests on the limits that ship: its `make build test` has `go_limits_tag=`. The step that ran one
end-to-end test on the shipped limits goes, because all of them do now.

Everywhere else the longer limits stay: on a developer's machine, in the jobs `server` and `supabase`, and in the workflows that
run `make test` for an agent. So each push is still tested with them by the chain that makes it, and the linter still reads
the tests' build for all three systems.

## Alternatives considered

- **Leave CI on the longer limits.** Lost: what CI tests would not be what ships, for a trouble that CI does not have.
- **Both ways in `fast`.** Lost: the job takes about ten minutes as it is, and the second run would test what no user has.
- **`server` and `supabase` as well.** Not now: how often they were red, and why, has not been read for this.

## Evidence

All 422 runs of `ci.yml` on `master` from 2026-11-22 to 2027-01-01, read from GitHub, the first tries of repeated runs too. All but the last
two or three ran on the shipped limits. Those before 2026-12-04 ran on Blacksmith's machines and not on GitHub's (ADR 0043).

| The job `fast` | Count | Why |
| --- | --- | --- |
| red at the end | 6 | four for what a test found or a tool that was missing, one at `make vuln`, one for a child process whose arguments could not be read yet |
| red at first, green when repeated | 1 | a test that hung for 4.5 minutes, ended by `go test -timeout` |
| cancelled | 7 | all on 2026-11-23 and 24; the logs name no test, and some ended at the job's own limit of then |

None names one of the program's limits. Six runs of pull requests that were not green were not read.

`go-under-load.yml` (run 53157806292, on `968700b3`) ran the tests three times with each set of limits on four cores, at a load of 14 to 18.
The three rounds on the shipped limits were green. Of the three with the longer ones, one had a red test, for a race of its own and not for a limit.

## Consequences

A call of the program that becomes too slow for its limit on an idle machine turns CI red again, and the red names the test. A slow runner
can do that too one day: then the test and the limit are looked at, and the limit is not raised unread.

A test can now be green in the chain and red in CI at a limit. That is the price of the two sets, until the developers' runs have a machine
of their own as well.

## References

Work item 827; ADR 0149; ADR 0142, which holds the conformance suite's limits in CI the same way; `docs/agent/repository/gates.md`;
`scripts/ci/limits_tag_test.go`, which fails when the job's line loses `go_limits_tag=`.
