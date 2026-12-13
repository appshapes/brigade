# 0043. Run every job on GitHub's own runners, and none on Blacksmith's

- **Status:** Accepted
- **Date:** 2026-12-04
- **Supersedes:** none

## Context

From P5-17 (2026-09-05) every job of this repository's workflows ran on Blacksmith's runner,
`blacksmith-4vcpu-ubuntu-2404`, except the `windows` job, which runs on GitHub's `windows-latest` because Blacksmith
has no Windows image, and, until work item 245 dropped it on 2026-11-10, a `macos` job on Blacksmith's macOS
runner. Cavalry and Muster used the same labels. Blacksmith bills each minute of a job, a macOS minute at ten times a
Linux one, and the organization pays one bill for the three repositories.

The organization's Blacksmith bill for November 2026 was one the owner cannot pay again. Seventy per cent of it was
macOS minutes, about 88 per cent of it was Cavalry's runs, and about 11 per cent this repository's: its `ci` runs,
and its `macos` job until 2026-11-10. Blacksmith offers no limit that stops jobs at a spend: its one control is an
email when a month's spend passes a threshold (docs.blacksmith.sh, "Settings", "Spending Alerts"), and it has no
concurrency limit. This repository is public, and GitHub's standard runners cost nothing on a public repository:
the `windows` job's 702 minutes of November billed nothing.

## Decision

Every job of this repository's workflows runs on a runner of GitHub's own: `ubuntu-24.04` where it ran on
`blacksmith-4vcpu-ubuntu-2404`, and `windows-latest` as before. No workflow names a Blacksmith label. Once Cavalry
and Muster have done the same, the owner uninstalls Blacksmith's GitHub App from the organization, so that a
Blacksmith label anywhere waits for a runner that never comes and costs nothing. The jobs, their names, the ruleset
and what each runs are unchanged. `make test` is slower there, so the `go test` bound that `fast` and the three
scheduled jobs' gates pass goes from 5 to 10 minutes, and `fast`'s job bound from 15 to 25, by the sum work item
400's rule gives (`ci.yml`, beside each); the other jobs of `ci.yml` ran inside their bounds there. The shellcheck
pin stays at 0.9.0, which GitHub's image carries too.

## Alternatives considered

- **Keep Blacksmith for Linux, and move macOS to GitHub's runners.** Lost: it removes seventy per cent of the bill
  and leaves no limit on the rest.
- **Suspend Blacksmith's app first, and move after.** Lost: every job on a Blacksmith label would wait until its file
  moved, and no pull request could merge meanwhile.
- **Split `fast` so that each job is under five minutes again.** Not decided here: the jobs cost nothing on GitHub's
  runners however many there are, but a new job changes the `master` ruleset (gates.md), and the owner's word on the
  run's length comes first.

## Evidence

The owner's ruling, 2026-12-04, asked with the three options (leave Blacksmith; suspend it today, then move; keep it
for Linux only): "Leave Blacksmith (Recommended)" (work item 552).

`ci.yml` on GitHub's runners, on the branch `measure-552-github-runners`: run 47367674381 had `fast` ended by its
5-minute `go test` bound in `scripts/ci` (`TestDocsGateHoldsACommittedADR` 4 min 57 s in, on a cold cache); run
47369702877, with the bound at 12 minutes, was green: `fast` 12 min 10 s (9 min 17 s to its last step, then setup-go's
save of a new cache key), its test step 7 min 03 s with `scripts/ci` 251 s; `lint` 1 min 23 s, `supabase` 3 min 56 s,
`e2e` 4 min 06 s, `server` 3 min 32 s, `windows` 3 min 38 s. The 10-minute bound is about 2.4 times the slowest
package's warm time there; the first run of `ci.yml` on `master` with it is this ADR's commit's own. On Blacksmith's
runner `scripts/ci` took 159 s and
`fast` 5 min 09 s (run 46641200476, 2026-12-01). The image inventory on GitHub's runner printed shellcheck 0.9.0,
jq 1.7, curl 8.5.0, Docker 28.0.4 and gh 2.106.0.

## Consequences

CI costs nothing however often it runs. A push's run takes about nine minutes, `fast`'s length, where it took about
five. The organization's GitHub Actions budget stops metered use at zero since 2026-12-04, so a future job on a
metered runner (a larger runner, or this repository made private) stops rather than bills. Revisit if GitHub starts
to meter a public repository's standard runners.

## References

Work item 552 on the Brigade Board; work item 245 (the `macos` job dropped); work item 400 (the bound's sum);
`.github/workflows/ci.yml`; `docs/agent/repository/gates.md`, "CI's shape" and "shellcheck is pinned".
