# 0044. Run the docs gate's history tests weekly and when the check changes, not on every commit

- **Status:** Accepted
- **Date:** 2026-12-07
- **Supersedes:** none

## Context

Since ADR 0043 every job runs on GitHub's `ubuntu-24.04` runner, and `fast` takes about nine minutes there,
where the goal for each job of `ci.yml` is under five. On run 47375170901 (2026-12-04, the first on `master` after
the move) `fast`'s test step took 411 s. Every package but one was done 154 s into it; `scripts/ci` took 244 s and
ended the step alone. Most of that package's time is one file, `scripts/ci/docs_decisions_test.go`, the tests of the
half of the documentation gate's `decisions` check that reads git (ADR 0001, work item 309). Each of their cases
runs the whole gate on a copy of the tree that is a git repository, to read what one of its checks found. Measured
on the owner's Mac with `-race`: the file's five tests 316 s of the package's 458 s of test time; without them the
package's slowest test is 36 s.

Cavalry's work item 553 (its ADR 0183, 2026-12-06) took the tests that start cluster members off its per-commit
runner: they run in `just test` on a developer's machine, on a self-hosted host each night and before a release,
and the hosted job runs the rest. The owner asked for Brigade's jobs to be held against that.

## Decision

`ci.yml`'s `fast` job no longer runs `scripts/ci/docs_decisions_test.go`. Its test step sets
`BRIGADE_DOCS_HISTORY_ELSEWHERE`, and each of the file's tests skips first where that is set. A workflow of its own,
`docs-history.yml`, runs the file's tests each Monday, by hand, and on a push to `master` that changes
`internal/docscheck`, `internal/adapterkit` (through which the check runs git), `internal/testutil`, `go.mod` or
`go.sum`, the file, the helpers of `docs_check_test.go` and `checks_test.go` it calls, or the workflow.
It is no required check: the `master` ruleset is unchanged. Nothing else sets the variable, so `make test` on a
developer's machine, and so every `make push`, and an agent's gate on a runner still run the file.
`make docs-check` itself still runs in `fast` on every push. `scripts/ci/docs_history_test.go`, which `fast` runs,
holds the workflow's `-run` pattern to the file's tests, each test to its skip, and `fast`'s test step to being the
one place that sets the variable: no other line of `ci.yml`, no other workflow, no script under `scripts/` and no
agent's brief under `.claude/agents/`.

## Alternatives considered

- **Weekly only.** The owner's first proposal. Lost to the trigger on a change of the check: a pull request an
  agent writes on a runner never goes through `make push`, so a fault it brought into the check could have waited
  up to a week to show. The trigger costs nothing on the commits that do not change the check.
- **Make the tests run only the check they test.** Each case would still build a repository and run git; the
  estimate was `fast` at about seven minutes, not five, and the owner chose to move the file.
- **Split `scripts/ci` into a job of its own in `ci.yml`.** It changes the `master` ruleset, and every pull request
  would still wait for the file.
- **Leave `fast` at nine minutes.**

## Evidence

The owner's ruling, 2026-12-07, asked whether the docs check's history tests should leave `fast`: "Can we move those
docs-check tests to weekly, thus moving them to their own job at the same time?", then, of the triggers, "Weekly +
when the check changes (Recommended)" (work item 556). The times are run 47375170901's and the Mac's, above. Each
property `docs_history_test.go` holds was broken once by hand (a test left out of the pattern, another file's test
taken in, a push path dropped, `fast`'s variable dropped, a test that no longer skips first, another workflow, another
job of `ci.yml` and a script under `scripts/` setting the variable), and the test failed each time, naming it; with
`fast`'s `env` written as a block mapping, the control, it passed. The five tests passed by the workflow's own
command on the owner's Mac in 119 s.

## Consequences

A push's `fast` job no longer waits for the file. Its time after the change is measured on `master` and recorded on
work item 556. A fault in the check that a commit brings in without changing the check's code (a change to the
tree the tests copy, a Go release) shows at the next Monday's run rather than on that commit. A red run of
`docs-history.yml` is GitHub's mail to the owner, and no pull request waits on it. Revisit if `fast` is still over
five minutes, or if the file's tests stop being most of `scripts/ci`'s time.

## References

Work item 556 on the Brigade Board; ADR 0001 and work item 309 (the history check); ADR 0043 (the runners); Cavalry's
work item 553 and ADR 0183; `.github/workflows/docs-history.yml`; `.github/workflows/ci.yml`;
`docs/agent/repository/gates.md`, "CI's shape".
