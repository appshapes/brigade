#!/bin/sh
# usage: scripts/ci/release-files.sh <version> <directory> <the plugin's committed checksums>
#
# The last look at what a release carries, before its page is made (work item 740, ADR 0110): the directory holds the
# plugin's six binaries and the server's three under <version>, and nothing else. It then writes the directory's
# checksums.txt over all nine: the committed file's lines as they are, which every plugin verifies its download
# against, then the server's.
#
# POSIX sh, `shellcheck -s sh` clean.
set -eu

die() { printf 'release-files: %s\n' "$1" >&2; exit 1; }

v=${1:-}
dir=${2:-}
pinned=${3:-}
if [ -z "$v" ] || [ ! -d "$dir" ] || [ ! -s "$pinned" ]; then die "usage: scripts/ci/release-files.sh <version> <directory> <the plugin's committed checksums>"; fi
if command -v sha256sum >/dev/null 2>&1; then sum=sha256sum; else sum='shasum -a 256'; fi

server="brigade-server_${v}_darwin_arm64 brigade-server_${v}_linux_amd64 brigade-server_${v}_linux_arm64"
want=$(for f in "brigade_${v}_darwin_amd64" "brigade_${v}_darwin_arm64" "brigade_${v}_linux_amd64" "brigade_${v}_linux_arm64" \
  "brigade_${v}_windows_amd64.exe" "brigade_${v}_windows_arm64.exe" $server; do printf '%s\n' "$f"; done | LC_ALL=C sort)
have=$(for f in "$dir"/*; do printf '%s\n' "${f##*/}"; done | LC_ALL=C sort)
if [ "$have" != "$want" ]; then
  printf 'wanted:\n%s\nfound:\n%s\n' "$want" "$have" >&2
  die "the files are not the nine of $v: nothing is published"
fi
for f in "$dir"/*; do [ -s "$f" ] || die "$f is empty: nothing is published"; done

names=$(awk '{print $2}' "$pinned" | LC_ALL=C sort)
[ "$names" = "$(printf '%s\n' "$want" | grep '^brigade_')" ] || die "$pinned does not name the plugin's six files of $v"
{
  cat "$pinned"
  # shellcheck disable=SC2086  # three names and a command with its flags, split on purpose
  (cd "$dir" && $sum $server)
} > "$dir.checksums"
mv "$dir.checksums" "$dir/checksums.txt"
# shellcheck disable=SC2086  # a command with its flags
(cd "$dir" && $sum -c checksums.txt) || die "a file is not the one its checksum names: nothing is published"
printf 'release-files: the nine files of %s and their checksums are whole\n' "$v"
