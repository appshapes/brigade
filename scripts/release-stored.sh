#!/bin/sh
# usage: work_item=<n> scripts/release-stored.sh <version>
#
# Keeps the directory that the released server of <version> leaves on a disk, server/testdata/stored/<version>, which
# every later build is held to (work items 385 and 746; server/testdata/stored/README.md). It is a step of the cut, once
# the packages point at the release: until the directory is on master, the first change that puts work under
# `## [Unreleased]` is red in ci.yml's job `server`, whoever it is from.
#
#   preconditions   a version and a work item's number, the repository root, master, cargo, gh, the tag v<version>, and a
#                   tree with no change but the directory, its README and the tests that write and read it
#   nothing to do   the directory is on origin/master, or the changelog says that the server did not change: exit 0
#   1  download     the release's server for this machine, held to the release's checksums.txt
#   2  write        that server runs the scenario of crates/brigade-server/tests/stored.rs, and the README gets its line
#   3  hold         each kind of record that is new in the release is in what it wrote: otherwise it stops, because only a
#                   person or a session can add what makes one to the scenario. Then the tests that read every kept directory
#   4  push         make push message="<work item>: Keep the directory that the released server <version> leaves"
#
# After a stop it is run again: it goes on with a directory that is written and not committed.
# POSIX sh, `shellcheck -s sh` clean. It does not cd.
set -eu

say() { printf 'release-stored: %s\n' "$1"; }
die() { printf 'release-stored: %s\n' "$1" >&2; exit 1; }

v=${1:-}
work_item=${work_item:-}
usage="usage: work_item=<n> scripts/release-stored.sh X.Y.Z"
case $v in
  *-*) say "v$v is a pre-release: its directory is nobody's"; exit 0 ;;
  *[!0-9.]* | '') die "$usage   (got '$v')" ;;
  [0-9]*.[0-9]*.[0-9]*) ;;
  *) die "$usage   (got '$v')" ;;
esac
case $work_item in '' | *[!0-9]*) die "$usage: the number of the release's work item (got '$work_item')" ;; esac

stored=server/testdata/stored
tests=server/crates/brigade-core/tests/stored.rs
at=$stored/$v
if [ ! -f go.mod ] || [ ! -f "$tests" ] || [ ! -f "$stored/README.md" ]; then die "run this from the repository root"; fi
[ "$(git branch --show-current)" = master ] || die "the directory is committed on master, not on '$(git branch --show-current)'"
only_its_own() {
  other=$(git status --porcelain --untracked-files=all |
    grep -v -e "^.. $at/" -e "^.. $stored/README.md\$" -e '^.. server/crates/brigade-core/tests/stored.rs$' -e '^.. server/crates/brigade-server/tests/stored.rs$' || true)
  [ -z "$other" ] || { printf '%s\n' "$other" >&2; die "the tree has other changes, and the push takes every one: commit or discard them first"; }
}
only_its_own
command -v gh >/dev/null 2>&1 || die "gh is not on PATH: the release's server is downloaded with it (https://cli.github.com), logged in"
command -v cargo >/dev/null 2>&1 || die "cargo is not on PATH: the tests of server/ write the directory and read it"
git fetch --quiet --tags origin master || die "could not fetch master and the tags from origin"
commit=$(git rev-parse --quiet --verify "refs/tags/v$v^{commit}") || die "there is no tag v$v"

if git cat-file -e "origin/master:$at/entries.jsonl" 2>/dev/null; then
  say "origin/master has the directory of $v already: nothing to do"
  exit 0
fi
# The Project Owner's line of the release's section, with its line breaks taken out, as the tests read it.
owner=$(git show "$commit:CHANGELOG.md" | awk -v head="## [$v]" '
  index($0, "## [") == 1 { on = index($0, head) == 1; next }
  on && /^###/ { exit }
  on && index($0, "- **Project Owner:**") == 1 { of = 1 }
  on && of && $0 == "" { exit }
  on && of { printf "%s ", $0 }' | tr -s ' ')
[ -n "$owner" ] || die "the changelog of v$v has no line for the Project Owner in the section of $v"
case $owner in
  *'he server did not change'*) say "the server of $v is the one before under another number: it leaves no directory of its own"; exit 0 ;;
esac

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
trap 'exit 1' HUP INT TERM

# The line is written after the directory, so that a directory with its line is whole.
has_its_line() { grep -q -F -- "- \`$v\`:" "$stored/README.md"; }
if [ -d "$at" ]; then
  has_its_line || die "$at is there without its line in $stored/README.md, as a stop in between leaves it: remove the directory, then run this again"
  say "$at is written already and not committed: it goes on from there"
else
  if has_its_line; then die "$stored/README.md has a line for $v, and $at is not there: take the line away, then run this again"; fi
  case $(uname -s)-$(uname -m) in
    Darwin-arm64) system=macOS file=brigade-server_${v}_darwin_arm64 ;;
    Linux-x86_64) system=Linux file=brigade-server_${v}_linux_amd64 ;;
    Linux-aarch64 | Linux-arm64) system=Linux file=brigade-server_${v}_linux_arm64 ;;
    *) die "no release has a server for this machine ($(uname -s) $(uname -m))" ;;
  esac
  gh release download "v$v" --pattern "$file" --pattern checksums.txt --dir "$work" || die "the server of v$v could not be downloaded: is the release published?"
  line=$(grep -F "  $file" "$work/checksums.txt") || die "checksums.txt of v$v does not name $file"
  if command -v sha256sum >/dev/null 2>&1; then sum=$(sha256sum "$work/$file"); else sum=$(shasum -a 256 "$work/$file"); fi
  [ "${sum%% *}" = "${line%% *}" ] || die "$file is not the file of the release: its sha256 is ${sum%% *}, and checksums.txt says ${line%% *}"
  chmod +x "$work/$file"
  say "1. $file is the release's"

  BRIGADE_RELEASED_SERVER="$work/$file" BRIGADE_STORED_OUT="$work/whole" \
    cargo test --quiet --manifest-path server/Cargo.toml --locked -p brigade-server --test stored -- --ignored write_the_directory ||
    die "the released server did not write its directory: nothing is kept. When the scenario on master asks for what $v does not have, something landed since the tag that belongs to the next release: write it from the tag's own tree ($stored/README.md)"
  [ -s "$work/whole/entries.jsonl" ] || die "the released server left no entries: nothing is kept"
  count() { grep -c '' "$1"; }
  newest=$(find "$work/whole/data/snapshots" -name '*.json' | sort | tail -n 1)
  snapshots=$(find "$work/whole/data/snapshots" -name '*.json' | grep -c '')
  format=$(sed -n '1s/.*"format":\([0-9]*\).*/\1/p' "$newest")
  end=$(sed -n '1s/.*"position":\([0-9]*\).*/\1/p' "$work/whole/feed-end.json")
  recordings=$(find "$work/whole/feed-data/feed" -name '*.idx' | sed 's|.*/||; s|\.idx$||' | sort -n | paste -s -d ' ' -)
  cp -R "$work/whole" "$at"
  # The list is the page's last part, so the line goes to its end.
  cat >>"$stored/README.md" <<LINE
- \`$v\`: written on $(date -u +%Y-%m-%d) by the published \`$file\` of the release \`v$v\`
  (commit \`$(printf '%.8s' "$commit")\`), whose sha256 is its line of \`checksums.txt\`, on $system, ${file##*_}, by \`scripts/release-stored.sh\`. On the
  file log, $(count "$work/whole/entries.jsonl") entries and $snapshots snapshots of format $format. On the feed: recordings ${recordings%% *} to ${recordings##* }, counted from 0, with the last live,
  and the feed's end at position $end.
LINE
  say "2. wrote $at, and its line in $stored/README.md"
fi

# The tests name each kind that is new, with the last release that does not have it: ("team.set", "0.74.0"). They cannot
# ask what this release has, and its own source can say it.
new=$(awk '/^const NEW_AFTER/ { on = 1 } on { print } on && /;$/ { exit }' "$tests" | grep -o '("[a-z_.]*", *"[0-9.]*")' | tr -d '(" )' || true)
for entry in $new; do
  kind=${entry%%,*} after=${entry#*,}
  if grep -q -F "\"kind\":\"$kind\"" "$at/entries.jsonl"; then continue; fi
  if git grep -q -F "\"$kind\"" "$commit" -- server/crates/brigade-core/src/record.rs; then
    die "$v has the record \`$kind\`, and nothing in the scenario makes one: add what does to server/crates/brigade-server/tests/stored.rs, remove $at and its line in the README, then run this again"
  fi
  [ "$after" = "$v" ] || die "\`$kind\` landed after $v, and NEW_AFTER in $tests says $after: write $v there, then run this again"
done
cargo test --quiet --manifest-path server/Cargo.toml --locked -p brigade-core -p brigade-server --test stored || die "a test that reads the kept directories fails: nothing is pushed"
say "3. this build reads it, and every kind of record that $v can write is in a kept log or is named as one that never is"

only_its_own
make push message="$work_item: Keep the directory that the released server $v leaves"
say "4. pushed: whoever lands next meets no red master over it. ci.yml runs on it as on any commit"
