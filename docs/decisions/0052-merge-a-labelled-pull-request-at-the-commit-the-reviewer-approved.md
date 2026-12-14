# 0052. Merge a labelled pull request at the commit the reviewer approved, and accept the agents' other reach

- **Status:** Accepted
- **Date:** 2026-12-14
- **Supersedes:** none

## Context

A pull request labelled `auto-merge` is merged by `auto-merge.yml` when the reviewer agent, `claude[bot]`,
approves its head. The merge uses a classic token of the owner's account, and the `master` ruleset lets that
account bypass the required checks. Until this decision, the workflow armed GitHub's auto-merge
(`gh pr merge --auto`), which merges whatever the head is when the checks pass, not the commit that was approved.
A push after the approval and before the merge, such as the fixer answering a routine `@claude` at that minute,
could then be merged without a review of its own. The workflow also matched the label by searching the label
names joined into one string, so any label whose name contained `auto-merge` armed it.

Work item 574 asked how the fixer agent could reach `master` and how to close it. The design on the work item
found more than the two faults above. An agent on a pull request can reach `master` by other routes, through the
tokens its jobs hold and the code those jobs run. Each finding was read or reasoned, and none was tried. The
detail is on the work item, not here, because this repository is public. One finding was cheap to close: the
reviewer's job ran its guard script from the pull request's own tree, in a job that can mint a Claude App token.

The owner was asked which of the design's changes to build, and answered on 2026-12-14: "I am fine with your
recommendation, but I want to register that securing CI jobs is not a worry of mine. If there is a simpler
solution because of that then let's go with it."

## Decision

`auto-merge.yml` merges a labelled pull request at the commit the reviewer approved, and at no other. It waits
until the base branch's required checks have passed on that commit, then merges it with `--match-head-commit`,
never `--auto`. A head that moved after the approval is not merged, and its own review decides it. The wait is
the gate, since the merging token bypasses the ruleset. Its body is `scripts/ci/auto-merge.sh`, read from the
default branch.

The label is matched by its whole name.

The reviewer's guard, `pr-guard.sh`, runs from the base commit's copy, never from the pull request's tree.

Everything else that work item 574 found the agents' jobs can reach is accepted on the owner's word of
2026-12-14. Securing the CI jobs further is not his concern. ADR 0033's rules for an agent's token, and the
table of the jobs that hold the Claude App's token, stay as they are.

## Alternatives considered

The design weighed five further changes. None was built, on the owner's word that securing the CI jobs is not
his concern and that the simpler build should go ahead:

- **A merge job that acts on the reviewer's own verdict**, instead of on any approval from the reviewer's login.
  It closed the most, and cost a new job.
- **The fixer's push made by a job with no agent**, from a commit the agent left, limited to the pull request's
  own branch and refusing the workflow and agent configuration paths.
- **The fixer on its job's own token**, out of the table of jobs that hold the Claude App's token. It would have
  changed who signs the fixer's comments.
- **No agent job able to mint a Claude App token**, with the merge and the fixer started from the default
  branch's workflows, and the owner's token kept behind an environment limited to `master`. This was the size
  of work item 433.
- **A ruleset that lets only an admin update `master`.** It was cheap, but closes nothing on its own while the
  owner's token is reachable from a workflow.

The same word kept the three scheduled jobs' `land` as it is: it already arms its merge with
`--match-head-commit` on the commit it pushed.

## Evidence

- **Merges before this decision.** Pull request #139 was merged by `auto-merge.yml` three seconds after `ci.yml`
  ended (merge step run 49212830437, `ci.yml` run 49212639789, 2026-12-14). So the merge was armed while CI still
  ran, and it took the head at the time the checks passed.
- **The required checks** were read on 2026-12-14 from `rules/branches/master`: `fast`, `lint`, `supabase`,
  `e2e` and `server`, not strict. The bypass is the repository admin role, always.
- **The new behaviour is held by tests.** `scripts/ci/auto_merge_test.go` runs the script against a stand-in
  `gh`, through a real `jq`, on recorded answers of that shape. It shows four things:
  - the merge is asked for only at the approved commit, and only once every required check on that commit
    passed;
  - a failed, cancelled or timed-out check is never merged;
  - a head that moved before or during the wait is not merged;
  - the workflow lines for the label and the guard.

  Nine mutations of the script each fail it. A pull request shows the everyday path (work item 574's landing
  comment names it). A push that lands between an approval and its merge cannot be timed on a real pull request,
  so the test is what shows that case.
- **What the design found** is on work item 574, held by the QA session over four rounds. None of it was tried
  on GitHub.

## Consequences

- An approval no longer merges a commit it did not see. A labelled pull request whose head moves after its
  approval waits for its next review.
- The merge job now runs as long as CI, up to its 35-minute limit, where before it ended at once. If CI takes
  longer than the wait, the job fails without merging, and the pull request is merged by hand.
- A required check that fails ends the job with nothing merged, and a re-run of the check starts nothing: no
  review event follows it. Where `--auto` stayed armed and merged once a re-run passed, such a pull request is now
  merged by hand, or after a push that is reviewed again. Starting the merge again on CI's end would cost a
  second trigger and its own conditions; it was left out as the simpler build.
- The two scripts are read from the base, but the workflow files are not: a pull request's events run the
  workflow files of the pull request's own tree. That is among what is accepted.
- The agents' other reach stays open, as accepted. Revisit this if the owner's view of CI security changes, if
  the repository's agents gain a new token or job, or if the repository stops being one owner's: the design on
  work item 574 is the starting point.

## References

- Work item 574 on the Brigade Board: the design, QA's verdicts, and the owner's ruling of 2026-12-14.
- `.github/workflows/auto-merge.yml`, `scripts/ci/auto-merge.sh`, `.github/workflows/review-pull-request.yml`,
  `scripts/ci/auto_merge_test.go`.
- ADR 0033, the jobs that hold the Claude App's token; ADR 0032, the scheduled jobs' `land`.
- `docs/agent/repository/automation.md`.
