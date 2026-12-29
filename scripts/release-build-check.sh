#!/bin/sh
# usage: scripts/release-build-check.sh <full commit sha>
#
# Has GitHub build everything a release carries from a commit, before that commit is tagged (work item 740, ADR 0110).
# It starts release-build.yml on the commit and waits for the run to end: exit 0 when it was green, 1 otherwise. That
# workflow publishes nothing. scripts/release-prep.sh calls this between the release commit's green CI and the tag: a
# release tag can be neither moved nor deleted, and nothing else builds the server for macOS or for ARM.
#
# A commit that has a green run already is not built again, so a `make release` that stopped after this step goes on at
# once. A red one is: a runner can fail for reasons of its own. When it is red again the tree is at fault. Nothing
# overrides it, because a release whose files cannot be built publishes nothing.
#
# The run is started on `master`, whose workflow file is the release commit's or newer, and checks the commit out by
# its sha. It is found by its title, "Build <sha>", among the runs started on `master`: one started on another branch ran
# that branch's workflow file, which may build less.
#
# Two numbers a caller or a test may set, in seconds: RELEASE_BUILD_WAIT_SECONDS (how long to wait for the run to end,
# 2700: the longest job's own limit is thirty minutes; the server's releases took four at most) and
# RELEASE_BUILD_POLL_SECONDS (15, at least 1).
#
# POSIX sh, `shellcheck -s sh` clean.
set -eu

say() { printf 'release-build: %s\n' "$1"; }
die() { printf 'release-build: %s\n' "$1" >&2; exit 1; }

workflow=release-build.yml
sha=${1:-}
limit=${RELEASE_BUILD_WAIT_SECONDS:-2700}
poll=${RELEASE_BUILD_POLL_SECONDS:-15}
case $sha in
  ''|*[!0-9a-f]*) die "usage: scripts/release-build-check.sh <full commit sha>   (got '$sha')" ;;
esac
[ "${#sha}" -eq 40 ] || die "pass the full 40-character commit sha, not '$sha'"
for n in "$limit" "$poll"; do
  case $n in
    ''|*[!0-9]*) die "RELEASE_BUILD_WAIT_SECONDS and RELEASE_BUILD_POLL_SECONDS are whole numbers of seconds (got '$n')" ;;
  esac
done
[ "$poll" -ge 1 ] || die "RELEASE_BUILD_POLL_SECONDS is at least 1"
command -v gh >/dev/null 2>&1 || die "gh is not on PATH: the build is started and read with it (https://cli.github.com), logged in"

# The newest run that built the commit as one line, "<id> <status> <conclusion> <url>", or nothing.
lookup() {
  gh run list --workflow "$workflow" --branch master --event workflow_dispatch --limit 50 \
    --json databaseId,displayTitle,status,conclusion,url \
    --jq 'map(select(.displayTitle == "Build '"$sha"'")) | sort_by(.databaseId) | last | select(. != null) | [(.databaseId | tostring), .status, (if (.conclusion // "") == "" then "-" else .conclusion end), .url] | join(" ")'
}
read_line() {
  IFS=' ' read -r id status conclusion url <<EOF
$1
EOF
}

before=0
line=$(lookup) || die "could not ask GitHub for the runs of $workflow (is gh logged in, is the network up?): not tagging blind"
if [ -n "$line" ]; then
  read_line "$line"
  if [ "$status" = completed ] && [ "$conclusion" = success ]; then
    say "$sha was built already: success (run $id, $url)"
    exit 0
  fi
  # One that ended red is built again; one still going is waited for.
  [ "$status" != completed ] || before=$id
fi
if [ -z "$line" ] || [ "$before" != 0 ]; then
  gh workflow run "$workflow" --ref master -f commit="$sha" || die "could not start $workflow on $sha"
  say "started $workflow on $sha: every file of the release is built, and nothing is published"
fi

waited=0
told=''
failed_in_a_row=0
while :; do
  if line=$(lookup); then
    failed_in_a_row=0
  else
    failed_in_a_row=$((failed_in_a_row + 1))
    [ "$failed_in_a_row" -lt 5 ] || die "could not ask GitHub for the runs of $workflow, five times in a row: not tagging blind"
    line=''
  fi
  if [ -n "$line" ]; then
    read_line "$line"
    if [ "$id" != "$before" ]; then
      [ "$status" != completed ] || break
      if [ "$told" != "$id" ]; then
        say "run $id is $status; waiting for it to end ($url)"
        told=$id
      fi
    fi
  fi
  [ "$waited" -lt "$limit" ] || die "the build of $sha has not ended after ${limit}s: run the same command again when it has"
  sleep "$poll"
  waited=$((waited + poll))
done
say "$workflow on $sha: $conclusion (run $id, $url)"
[ "$conclusion" = success ] || die "what the release carries cannot be built from $sha"
