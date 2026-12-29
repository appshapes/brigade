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
# The plugin is unchanged when the packages' trees are the last release's and the binary built from this source, under
# the last release's number, is the one that release published: plugin/bin/checksums.txt still says which. The server is
# unchanged when nothing that is built into it differs from the last release's tag: its crates without their tests, the
# board's app, the lock file, the toolchain, the image's file and the Teams app's.
#
# It is run with the pins as the last release left them, and it reads that release from them.
#
# POSIX sh, `shellcheck -s sh` clean.
set -eu

say() { printf 'release-sides: %s\n' "$1"; }
die() { printf 'release-sides: %s\n' "$1" >&2; exit 1; }

v=${1:-}
[ -n "$v" ] || die "usage: scripts/release-sides.sh <version>"
last=$(cat plugin/bin/VERSION)
[ "$last" != "$v" ] || { say "the tree names $v already, so its lines were held before the pins were written"; exit 0; }
git rev-parse --quiet --verify "refs/tags/v$last^{commit}" >/dev/null || { say "there is no release v$last to compare with: nothing to hold"; exit 0; }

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

server=yes
if git diff --quiet "v$last" -- server/crates server/app/built server/msteams server/Cargo.toml server/Cargo.lock server/rust-toolchain.toml server/Dockerfile \
  ':(exclude)server/crates/*/tests/*'; then server=no; fi

plugin=yes
if git diff --quiet "v$last" -- plugin muse/brigade codex/brigade grok/brigade antigravity/brigade; then
  make cross version="$last" >/dev/null || die "make cross failed"
  if cmp -s dist-cross/checksums.txt plugin/bin/checksums.txt; then plugin=no; fi
fi

hold plugin "$plugin" "Team Member"
hold server "$server" "Project Owner"
