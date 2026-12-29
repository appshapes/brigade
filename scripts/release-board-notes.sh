#!/bin/sh
# usage: scripts/release-board-notes.sh <version> [<line>]
#
#   scripts/release-board-notes.sh 0.74.0           the release Brigade 0.74.0 of the board, from the page of v0.74.0
#   scripts/release-board-notes.sh 0.73.0 plugin    a release from before 0.74.0: of the plugin, from the page of v0.73.0
#   scripts/release-board-notes.sh 0.19.0 server    or of the server, from the page of server-v0.19.0
#
# Puts the notes of a release of ours on the board, where the release's panel shows them (work item 745, ADR 0116).
# The notes are the text of the release's page on GitHub without its part `## Assets`: files and checksums are for
# whoever downloads them there. Agents write that page after the release is out (release-notes.yml, some four
# minutes), and a runner has no board, so the session that cut the release runs this once it has said there that the
# release is out. It waits for the workflow, and no person is needed.
#
# Until the workflow has written the page, the page has the changelog's section, which is written for others: a run
# that ended red leaves the board without notes, and this says so. Dispatch the workflow again, then run this again.
# So does one that never started: RELEASE_NOTES_APPEAR_SECONDS after the release came out no run is waited for any
# longer. The releases with a line are from before the runs carried their tag, and their pages were written long ago:
# without a run the page is taken as it stands.
#
# The board has the last word on the text. When it refuses it, for its length or because something in it looks like a
# credential, the board's own sentence is printed, nothing is written, and the release stands there without notes.
# Run again it changes nothing, unless the page is another by then: then the notes are replaced by the page's.
#
# BRIGADE is the command to run, `brigade` without it: `BRIGADE=bin/brigade` where the installed one is from before
# 0.74.0 and has no `release notes`. RELEASE_NOTES_APPEAR_SECONDS (600), RELEASE_NOTES_WAIT_SECONDS (3600: the
# workflow's two jobs have forty minutes) and RELEASE_NOTES_POLL_SECONDS (15) are for the tests.
#
# Needs gh, logged in. POSIX sh, `shellcheck -s sh` clean.
set -eu

say() { printf 'board-notes: %s\n' "$1"; }
die() { printf 'board-notes: %s\n' "$1" >&2; exit 1; }

usage="usage: scripts/release-board-notes.sh <version> [plugin | server]"
version=${1:-}
line=${2:-}
[ $# -le 2 ] || die "$usage"
case $version in
  [0-9]*.[0-9]*.[0-9]*) ;;
  *) die "$usage   (got '$version')" ;;
esac
case $version in *[!0-9A-Za-z.-]*) die "$usage   (got '$version')" ;; esac
case $line in
  '') tag=v$version release=$version ;;
  plugin) tag=v$version release="plugin $version" ;;
  server) tag=server-v$version release="server $version" ;;
  *) die "$usage   (got the line '$line')" ;;
esac
# The board finds one of those by its version alone too, and its page is not to be written anew.
case $line$version in
  0.[0-9].*|0.[0-6][0-9].*|0.7[0-3].*) die "Brigade $version is from before 0.74.0: name its line too, plugin or server   ($usage)" ;;
esac
appear=${RELEASE_NOTES_APPEAR_SECONDS:-600}
limit=${RELEASE_NOTES_WAIT_SECONDS:-3600}
poll=${RELEASE_NOTES_POLL_SECONDS:-15}
for n in "$appear" "$limit" "$poll"; do
  case $n in ''|*[!0-9]*) die "the RELEASE_NOTES_ variables are whole numbers of seconds (got '$n')" ;; esac
done
[ "$poll" -ge 1 ] || die "RELEASE_NOTES_POLL_SECONDS is at least 1: the waits are counted in polls"
brigade=${BRIGADE:-brigade}
command -v gh >/dev/null 2>&1 || die "gh is not on PATH: the release's page is read with it (https://cli.github.com), logged in"
command -v "$brigade" >/dev/null 2>&1 || die "$brigade is no command here"

# What can only fail is asked before the wait.
"$brigade" help release 2>&1 | grep -qF 'notes <project> <release>' ||
  die "$brigade writes no notes of a release (it is older than 0.74.0): update the plugin, or build this checkout and set BRIGADE=bin/brigade"
"$brigade" release show Brigade "$release" >/dev/null ||
  die "the board does not show the release Brigade $release: nothing was written"

# The newest run of the workflow for the tag as "<id> <status> <conclusion> <url>", or nothing. A dry run, whose name
# ends otherwise, wrote no page.
lookup() {
  gh run list --workflow release-notes.yml --limit 50 --json databaseId,displayTitle,status,conclusion,url \
    --jq "[.[] | select(.displayTitle == \"release notes $tag\")] | sort_by(.databaseId) | last | select(. != null) | [(.databaseId | tostring), .status, (if (.conclusion // \"\") == \"\" then \"-\" else .conclusion end), .url] | join(\" \")"
}
# How many seconds ago the release was published.
age() { gh release view "$tag" --json publishedAt --jq '(now - (.publishedAt | fromdate)) | floor'; }

waited=0
told=""
failed_in_a_row=0
while :; do
  if ! run=$(lookup); then
    failed_in_a_row=$((failed_in_a_row + 1))
    [ "$failed_in_a_row" -lt 5 ] || die "could not ask GitHub for the runs of release-notes.yml, five times in a row (is gh logged in, is the network up?): nothing was written; run this again"
    sleep "$poll"
    continue
  fi
  failed_in_a_row=0
  if [ -z "$run" ]; then
    seconds=$(age) || die "GitHub shows no published release $tag: nothing was written"
    if [ -n "$line" ]; then
      say "GitHub has no run of release-notes.yml that names $tag, which came out before they did: its page is taken as it stands"
      break
    fi
    [ "$seconds" -lt "$appear" ] ||
      die "release-notes.yml has no run for $tag, which came out $((seconds / 60)) minutes ago: Brigade $release has no notes on the board. Start it (gh workflow run release-notes.yml -f tag=$tag), then run this again"
    [ "$told" = none ] || say "release-notes.yml has no run for $tag yet; waiting for one"
    told=none
  else
    IFS=' ' read -r id status conclusion url <<END
$run
END
    if [ "$status" = completed ]; then
      [ "$conclusion" = success ] ||
        die "the run that writes the notes of $tag ended as $conclusion ($url): Brigade $release has no notes on the board. Start it again (gh workflow run release-notes.yml -f tag=$tag), then run this again"
      break
    fi
    [ "$told" = "$id" ] || say "run $id writes the notes of $tag; waiting for it to end ($url)"
    told=$id
  fi
  [ "$waited" -lt "$limit" ] || die "the notes of $tag are not written after ${limit}s: nothing was written on the board; run this again when they are"
  sleep "$poll"
  waited=$((waited + poll))
done

page=$(gh release view "$tag" --json body --jq .body) || die "the page of $tag could not be read: nothing was written; run this again"
# The part with the files goes up to the next heading of its height, or to the end.
notes=$(printf '%s\n' "$page" | tr -d '\r' | awk '/^## /{out = ($0 ~ /^## Assets[ \t]*$/)} !out')
[ -n "$(printf '%s' "$notes" | tr -d ' \n\t')" ] || die "the page of $tag says nothing beside its files: nothing was written"
printf '%s\n' "$notes" | "$brigade" release notes Brigade "$release" ||
  die "the board did not take the notes of $tag, for the reason above: Brigade $release has none from this run"
