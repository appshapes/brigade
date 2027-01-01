# 0152. Stop the monthly repository review, and keep its workflow

- **Status:** Accepted
- **Date:** 2027-01-01
- **Supersedes:** 0032 in part (that the repository review runs on the first of each month)

## Context

ADR 0032 gave the repository three jobs that run on the first of each month: the documentation refresh, the
dependency update and the repository review. The review reads what changed since its last pass, corrects it in small
steps and opens a pull request that waits for the owner.

On 2027-01-01 its scheduled run failed, and a session started it again by hand, because the workflow file had its
schedule and the rule files named three monthly jobs. The run opened pull request 157. The owner had taken the
workflow for disabled and wanted it so. He had the pull request closed without merging and the workflow turned off in
GitHub's settings. That switch is in no file, so a session that read the repository would have found a job that runs,
and could have started it once more.

## Decision

The repository review no longer runs, and the repository says so.

- `.github/workflows/review-repository.yml` has no schedule. Its start by hand stays in the file.
- The workflow stays turned off in GitHub's settings.
- Nobody turns it on, starts it by hand or gives it a schedule again but at the owner's word.
- Everything else of it stays: its steps, which are one text with the two other workflows' steps, the reviewer
  agent's mode for it, its memory file and its standing work item, 436, which stays closed.

The documentation refresh and the dependency update run each month as before.

## Alternatives considered

- **The switch in GitHub's settings alone.** It stops the schedule and the start by hand. But the rule files would go
  on naming three monthly jobs, and nothing in the repository would say why one of them never runs or that it is not
  to be turned on. The owner turned it down.
- **Remove the job altogether**, with its workflow, the reviewer's mode and its memory file. It is more work, and the
  review could not be started later either. The owner turned it down.

## Evidence

- `gh workflow list --all` on 2027-01-01 shows `review repository` as `disabled_manually`.
- Pull request 157 was closed without merging on 2027-01-01 at 12:38:29 UTC.
- `scripts/ci/scheduled_job_test.go` fails when the file gets a schedule again and when it loses its start by hand.
  Both are shown on a changed copy of the workflow.

## Consequences

- Counts, lists and paths in the pages go stale with nobody sent to look for them, beyond what the documentation
  refresh covers. What a session finds is corrected in that session's work.
- The review's file has to follow every change to the shared steps, though it does not run. That is the price of being
  able to start it again, and the test that holds the three files to one text says when it was forgotten.
- To have the review run once, the owner's word is needed, then the switch in GitHub's settings, then the start by
  hand. To have it run each month again, a new ADR, the schedule in the file and the test's list are needed besides.
- Its memory file names the commit it read last, `ca4b923` of 2026-12-01. A later run would take everything since then
  as its scope.

## References

- Work item 878 (the owner's decision of 2027-01-01) and the standing work item 436.
- [ADR 0032](0032-run-each-scheduled-job-as-one-workflow-named-by-a-standing-work-item.md).
- [Automation](../agent/repository/automation.md) and [Conventions](../agent/repository/conventions.md), which state
  the rule; [Use the repository's agents](../developer/contribute/repository-agents.md).
