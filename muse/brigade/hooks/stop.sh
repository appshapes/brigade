#!/bin/sh
# brigade: the Muse Code stop hook (work item 679). Muse runs each hook as an argv array with no shell and refuses two
# hooks that share one source file, so every event has this one-line wrapper of its own; it execs the package's
# bootstrap (bin/brigade, the same file the Claude Code plugin ships) with the hook's subcommand, stdin untouched.
# POSIX sh only (dash-clean; sh -n, bash -n, zsh -n). $0 is the installed wrapper's path: Muse rewrites it.
set -u
case $0 in */*) dir=${0%/*} ;; *) dir=. ;; esac
# Muse installs this package from master, so this hook can reach a member before the binary that knows the ask. The
# binary of 0.68.0 would put another question here, in a headless run too: silent until the next release moves the pin.
read -r pinned < "$dir/../bin/VERSION" || exit 0
[ "$pinned" != 0.68.0 ] || exit 0
exec "$dir/../bin/brigade" hook stop --host muse "$@"
