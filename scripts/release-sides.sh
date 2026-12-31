#!/bin/sh
# usage: scripts/release-sides.sh <version>        (from the repository's root)
#
# A release carries the plugin and the server, and one of them may be as it was in the release before (work item 740,
# ADR 0110). Then its readers need no update, and the changelog's "Who must act" lines have to say so: this script
# holds the lines of the section <version> to the code, both ways, before scripts/release-prep.sh changes anything.
#
#   the plugin did not change     the Team Member's line says "the plugin did not change"
#   the server did not change     the Project Owner's line says "the server did not change"
#   the side changed              its line does not say that
#
# "The release before" is the last one that came OUT, which is what the readers have: the commit the marketplace files
# name (scripts/release-pin.sh writes it once a release is published, and never for a pre-release). Not the number the
# tree pins: that can be one that was tagged and never published, or a pre-release, and against it a plugin that no
# member has yet reads as unchanged, its line would have to say so, and the release would be announced to nobody.
#
# The plugin is unchanged when the packages' trees are that release's, but for the numbers a release writes, and the
# binary built from this source under its number is the one it published. The server is unchanged when nothing that is
# built into it differs, but for its number: its crates without their tests, the board's app, the lock file, the
# toolchain, the image's file and the Teams app's.
#
# POSIX sh, `shellcheck -s sh` clean.
set -eu

say() { printf 'release-sides: %s\n' "$1"; }
die() { printf 'release-sides: %s\n' "$1" >&2; exit 1; }

v=${1:-}
[ -n "$v" ] || die "usage: scripts/release-sides.sh <version>"
market=.agents/plugins/marketplace.json
[ -f "$market" ] || { say "there is no $market, so no release came out yet: nothing to hold"; exit 0; }
base=$(sed -nE 's/^[[:space:]]*"sha":[[:space:]]*"([0-9a-f]{40})".*/\1/p' "$market" | head -n 1)
[ -n "$base" ] || die "$market names no commit: it is always the last published release's"
case $base in
  *[!0]*) ;;
  *) say "$market names no release yet: nothing to hold"; exit 0 ;;
esac
git rev-parse --quiet --verify "$base^{commit}" >/dev/null || die "the commit $market names, $base, is not in this clone: fetch the tags first"
last=$(git show "$base:plugin/bin/VERSION")

# A line of the section's opening, unwrapped, in lower case.
line_of() {
  awk -v want="## [$v]" -v who="- **$1:**" '
    index($0, want) == 1 { on = 1; next }
    on && /^## \[/ { exit }
    on && /^###/ { exit }
    on && index($0, who) == 1 { found = 1; text = $0; next }
    on && found && /^(- |$)/ { exit }
    on && found { text = text " " $0 }
    END { print tolower(text) }
  ' CHANGELOG.md | tr -s ' '
}

hold() { # hold <side> <changed: yes|no> <reader>
  text=$(line_of "$3")
  [ -n "$text" ] || die "the section $v of CHANGELOG.md has no line for the $3: a section opens with who must act (docs/agent/repository/documentation.md)"
  case $text in
    *"the $1 did not change"*) says=no ;;
    *) says=yes ;;
  esac
  if [ "$2" = no ] && [ "$says" = yes ]; then
    die "the $1 is as it was in $last, and the $3's line of $v does not say so. Write: - **$3:** nothing; the $1 did not change, so no update is needed."
  fi
  if [ "$2" = yes ] && [ "$says" = no ]; then
    die "the $3's line of $v says that the $1 did not change, and it did since $last"
  fi
  if [ "$2" = no ]; then say "the $1 did not change since $last, and $v says so"; else say "the $1 changed since $last"; fi
}

# Whether nothing under the paths differs from the last release, but for the line of a version. A hunk with anything else
# in it counts, so a crate that was updated does: its checksum or its source stands beside its version.
same() {
  differs=$(git diff --no-color --no-ext-diff -I '^[[:space:]]*"?version"?[[:space:]]*[=:][[:space:]]*"[^"]*",?$' "$base" -- "$@") || die "git diff failed"
  [ -z "$differs" ]
}

server=yes
if same server/crates server/app/built server/msteams server/Cargo.toml server/Cargo.lock server/rust-toolchain.toml server/Dockerfile \
  ':(exclude,glob)server/crates/*/tests/**' ':(exclude)server/crates/brigade-scratch'; then server=no; fi

plugin=yes
if same plugin muse/brigade codex/brigade grok/brigade antigravity/brigade \
  ':(exclude,glob)**/bin/VERSION' ':(exclude,glob)**/bin/checksums.txt'; then
  make cross version="$last" >/dev/null || die "make cross failed"
  if git show "$base:plugin/bin/checksums.txt" | cmp -s - dist-cross/checksums.txt; then plugin=no; fi
fi

hold plugin "$plugin" "Team Member"
hold server "$server" "Project Owner"
