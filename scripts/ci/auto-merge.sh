#!/bin/sh
# usage: scripts/ci/auto-merge.sh <pull request number> <full sha of the approved commit> <base branch>
#
# The merge of auto-merge.yml (work item 574, ADR 0052): a pull request labelled `auto-merge` is merged at the
# commit the reviewer agent approved, once the base branch's required checks are green on that commit, and at
# no other commit.
#
# Until 2026-12-14 the workflow armed GitHub's auto-merge (`gh pr merge --auto`), which merges whatever the head
# is when the checks turn green: a push made after the approval and before the merge could be merged without a
# review of its own. Here the merge names the approved commit (`--match-head-commit`), and GitHub refuses it
# once the head is another. The merging token is a classic token of the owner's account, which the `master`
# ruleset lets bypass its required checks, so the wait below is the one gate between an approval and the merge:
# it reads the checks of the approved commit itself, never the pull request's current head, and refuses a check
# that ended in anything but success, neutral or skipped (what the ruleset counts as passing).
#
# What it reads, each with `gh`: the base branch's required checks (`rules/branches/<base>`), the pull request's
# head, and the check runs of the approved commit. A head that moved ends the run with no merge and no failure:
# the new head is reviewed on its own, and its approval runs this again. The wait is AUTO_MERGE_WAIT_SECONDS
# (1800, inside the job's `timeout-minutes`), asked every AUTO_MERGE_POLL_SECONDS (20).
#
# It reads GITHUB_REPOSITORY and needs GH_TOKEN. auto-merge.yml runs the default branch's copy of this file,
# never the pull request's.
#
# POSIX sh, `shellcheck -s sh` clean.
set -eu

say() { printf 'auto-merge: %s\n' "$1"; }
die() { printf 'auto-merge: %s\n' "$1" >&2; exit 1; }

pr=${1:-}
sha=${2:-}
base=${3:-}
repo=${GITHUB_REPOSITORY:-}
wait_seconds=${AUTO_MERGE_WAIT_SECONDS:-1800}
poll_seconds=${AUTO_MERGE_POLL_SECONDS:-20}
case $pr in
  ''|*[!0-9]*) die "usage: scripts/ci/auto-merge.sh <pull request number> <sha> <base branch>   (got the number '$pr')" ;;
esac
case $sha in
  ''|*[!0-9a-f]*) die "usage: scripts/ci/auto-merge.sh <pull request number> <sha> <base branch>   (got the sha '$sha')" ;;
esac
[ "${#sha}" -eq 40 ] || die "pass the full 40-character sha of the approved commit, not '$sha'"
case $base in
  ''|*[!A-Za-z0-9._/-]*) die "usage: scripts/ci/auto-merge.sh <pull request number> <sha> <base branch>   (got the branch '$base')" ;;
esac
[ -n "$repo" ] || die "GITHUB_REPOSITORY is not set: this runs in auto-merge.yml"
command -v gh >/dev/null 2>&1 || die "gh is not on PATH"

# The required checks, by name, one line. None is a refusal: with none, nothing would stand between the approval
# and a merge by a token the ruleset lets bypass.
if ! required=$(gh api "repos/$repo/rules/branches/$base" --jq '[.[] | select(.type == "required_status_checks") | .parameters.required_status_checks[].context] | unique | join(" ")'); then
  die "could not read the required checks of $base: nothing is merged"
fi
[ -n "$required" ] || die "$base has no required check: nothing is merged by a token that bypasses the ruleset"
names=
for name in $required; do
  case $name in
    *[!A-Za-z0-9._-]*) die "a required check is named '$name', which this script does not quote: nothing is merged" ;;
  esac
  names="$names${names:+,}\"$name\""
done

# The verdict on the approved commit, one word and a name: `pass`, `wait <check>` (no run yet, or one not ended)
# or `fail <check>`. One line, so that the filter reads whole in a log.
verdict_filter="[$names] as \$req | .check_runs as \$runs | [\$req[] as \$n | (\$runs | map(select(.name == \$n))) as \$r | if (\$r | length) == 0 or any(\$r[]; .status != \"completed\") then \"wait \(\$n)\" elif all(\$r[]; .conclusion == \"success\" or .conclusion == \"neutral\" or .conclusion == \"skipped\") then \"pass\" else \"fail \(\$n)\" end] | (map(select(startswith(\"fail\")))[0] // map(select(startswith(\"wait\")))[0] // \"pass\")"

head_now() {
  gh pr view "$pr" --repo "$repo" --json headRefOid --jq .headRefOid
}

start=$(date +%s)
while :; do
  head=$(head_now) || die "could not read the head of #$pr: nothing is merged"
  if [ "$head" != "$sha" ]; then
    say "#$pr moved to $head after the approval of $sha: nothing is merged; the new head waits for its own review"
    exit 0
  fi
  verdict=$(gh api "repos/$repo/commits/$sha/check-runs?per_page=100" --jq "$verdict_filter") ||
    die "could not read the checks of $sha: nothing is merged"
  case $verdict in
    pass) break ;;
    fail\ *) die "the required check '${verdict#fail }' did not pass on $sha: nothing is merged" ;;
    wait\ *) ;;
    *) die "could not tell the checks of $sha apart (read '$verdict'): nothing is merged" ;;
  esac
  if [ $(($(date +%s) - start)) -ge "$wait_seconds" ]; then
    die "the required check '${verdict#wait }' had not ended on $sha after ${wait_seconds}s: nothing is merged; merge #$pr by hand once it is green, or push to have it reviewed again"
  fi
  sleep "$poll_seconds"
done

say "the required checks ($required) passed on $sha: merging #$pr at that commit"
if gh pr merge "$pr" --repo "$repo" --squash --match-head-commit "$sha"; then
  exit 0
fi
# GitHub refuses a merge whose head is not the named commit. A head that moved in the last seconds is that case
# and no failure; anything else is.
head=$(head_now) || die "the merge of #$pr was refused, and its head could not be read"
if [ "$head" != "$sha" ]; then
  say "#$pr moved to $head while it was merged at $sha: nothing is merged; the new head waits for its own review"
  exit 0
fi
die "the merge of #$pr at $sha was refused"
