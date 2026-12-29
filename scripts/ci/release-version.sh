#!/bin/sh
# usage: scripts/ci/release-version.sh [<tag>]        (from the repository's root)
#
# Holds that the tree names one version everywhere a release says one, and with a tag that it is the tag's (work item
# 740, ADR 0110): the plugin's pin, the five packages' manifests and their copies of the pin, the Muse catalog, the
# server's three files, and the changelog, which has a section for it and no `## [Unreleased]` left. release.yml asks
# it before anything is built, with the tag; release-build.yml and scripts/release-prep.sh without one. It prints the
# version.
#
# It is for a tree that is about to be released. Between releases `## [Unreleased]` is there and it fails, rightly;
# what holds then is scripts/ci/checksums-check.sh, rule (a).
#
# POSIX sh, `shellcheck -s sh` clean.
set -eu

die() { printf 'release-version: %s\n' "$1" >&2; exit 1; }

tag=${1:-}
[ -r plugin/bin/VERSION ] || die "run this from the repository's root (no plugin/bin/VERSION here)"
v=$(cat plugin/bin/VERSION)
case $v in
  ''|0.0.0|*[!0-9A-Za-z.+-]*) die "plugin/bin/VERSION names no release: '$v'" ;;
esac
[ -z "$tag" ] || [ "$tag" = "v$v" ] || die "the tag is $tag and plugin/bin/VERSION says $v"

bad=0
same() { # same <what> <the version it says>
  [ "$2" = "$v" ] || { printf 'release-version: %s says %s, not %s\n' "$1" "'$2'" "$v" >&2; bad=1; }
}
# The first "version" that starts its own line, which is how every reader of a manifest in this repository reads it.
manifest() { sed -nE 's/^[[:space:]]*"version":[[:space:]]*"([^"]+)".*/\1/p' "$1" | head -n 1; }

for file in plugin/.claude-plugin/plugin.json muse/brigade/.muse-plugin/plugin.json codex/brigade/.codex-plugin/plugin.json \
  grok/brigade/.grok-plugin/plugin.json antigravity/brigade/plugin.json marketplace.json; do
  same "$file" "$(manifest "$file")"
done
for file in muse/brigade/bin/VERSION codex/brigade/bin/VERSION grok/brigade/bin/VERSION antigravity/brigade/bin/VERSION server/VERSION; do
  same "$file" "$(cat "$file")"
done
same server/Cargo.toml "$(sed -nE '/^\[workspace\.package\]/,/^\[[^w]/s/^version = "([^"]+)"$/\1/p' server/Cargo.toml | head -n 1)"
# Every crate of the workspace, which has no `source` in the lock file and is named brigade-*.
locked=$(awk '/^name = "brigade-/ { getline; gsub(/^version = "|"$/, ""); print }' server/Cargo.lock | sort -u)
same server/Cargo.lock "$locked"

grep -q "^## \[$v\]" CHANGELOG.md || { echo "release-version: CHANGELOG.md has no '## [$v]' section" >&2; bad=1; }
if grep -q '^## \[Unreleased\]' CHANGELOG.md; then
  echo "release-version: CHANGELOG.md still has a '## [Unreleased]' section: what it holds belongs to $v, or waits on a branch" >&2
  bad=1
fi
[ "$bad" = 0 ] || die "the tree does not name one version: nothing is released from it"
printf 'release-version: every package, the catalog, the server and the changelog say %s\n' "$v"
