#!/bin/sh
# A customer's server and its members' plugins are updated at different times (work item 741). This runs the end-to-end
# tests of a team on a server with one side of this commit and the other of the last release:
#
#   versions-apart.sh plugin          this commit's plugin on the last released server, which is downloaded and checked, and that
#                                     server on the data directory that this commit's leaves: an operator can go back (work item 749)
#   versions-apart.sh plugin <tag>    the same on the server of that release, server-v0.11.1 for example
#   versions-apart.sh server <file>   the last released plugin's own tests, from its tag, on the server in <file>
#
# The tests are the ones that `make server-test` runs in the Makefile of the side they come from. Each side is tested
# by its own tests, so a red run here says that a member or an operator who updates first meets a fault.
#
# A test of something that the last released server does not have says so itself, with needsServer("<the version that
# brings it>") in internal/harness/e2e: it is skipped here, named in the output, and runs again by itself once that
# version is out. Nothing is left out for the released plugin: what its tests expect of a server, its users have.
#
# Needs git, go, cargo, gh (GH_TOKEN in CI), and sha256sum or shasum. BRIGADE_APART_TIMEOUT is the tests' -timeout, 15m without it.
set -eu

repository=appshapes/brigade
root=$(git rev-parse --show-toplevel)

say() { printf 'versions-apart: %s\n' "$*"; }
stop() {
  say "$*" >&2
  exit 1
}

# The tests that a Makefile's server-test runs on the built server, as one pattern for `go test -run`.
tests_of() {
  sed -n '/^server-test:/,/^$/p' "$1/Makefile" |
    sed -n "s/^.*BRIGADE_E2E_SERVER=.*-run '^(\(Test[A-Za-z0-9|]*\))\$\$' \.\/internal\/harness\/e2e\/\$/\1/p" | paste -s -d '|' -
}

# The build tag that a Makefile gives its tests (internal/limits, ADR 0149): empty in a release from before it.
limits_of() {
  sed -n 's/^go_limits_tag *:= *//p' "$1/Makefile"
}

# The newest published release that $1 accepts, a jq filter over one release, as "<tag>".
newest() {
  gh api "repos/$repository/releases?per_page=100" --jq "
    [.[] | select((.draft or .prerelease) | not) | select($1)] | sort_by(.published_at) | last | .tag_name // empty"
}

# run <directory> <server> <version of the server, empty for one that is not released> <the pair, in words>
run() {
  tests=$(tests_of "$1")
  [ -n "$tests" ] || stop "$1/Makefile names no test for a server; has the line of server-test changed?"
  say "$4: $(printf '%s\n' "$tests" | tr '|' '\n' | wc -l | tr -d ' ') tests"
  status=0
  (cd "$1" && BRIGADE_E2E_SERVER=$2 BRIGADE_E2E_SERVER_RELEASE=$3 \
    go test -v -count=1 -tags "$(limits_of "$1")" -timeout "${BRIGADE_APART_TIMEOUT:-15m}" -run "^($tests)\$" ./internal/harness/e2e/) >"$work/output" 2>&1 || status=$?
  if [ "$status" -ne 0 ]; then
    cat "$work/output"
    stop "FAILED: $4"
  fi
  # Which were left out, and why.
  grep -E '^--- SKIP|^    [a-z_]+_test[.]go:[0-9]+: needs ' "$work/output" || :
  tail -n 1 "$work/output"
  say "ok: $4"
}

commit=$(git rev-parse --short=12 HEAD)
work=$(mktemp -d)
work=$(cd "$work" && pwd -P)
# The worktree of the second pair is the repository's to know: an interrupted run leaves none behind.
clean() {
  [ ! -d "$work/released" ] || git worktree remove --force "$work/released" || :
  rm -rf "$work"
}
trap clean EXIT
trap 'exit 1' HUP INT TERM

case "${1:-}" in
  plugin)
    [ $# -le 2 ] || stop "usage: versions-apart.sh plugin [<tag>]"
    case "$(uname -s)" in Darwin) system=darwin ;; Linux) system=linux ;; *) stop "no server is released for $(uname -s)" ;; esac
    case "$(uname -m)" in arm64 | aarch64) machine=arm64 ;; x86_64) machine=amd64 ;; *) stop "no server is released for $(uname -m)" ;; esac
    tag=${2:-}
    [ -n "$tag" ] || tag=$(newest "any(.assets[]; .name | test(\"^brigade-server_[0-9.]+_${system}_${machine}\$\"))")
    [ -n "$tag" ] || stop "no release has a server for $system $machine"
    version=${tag##*v}
    file=brigade-server_${version}_${system}_${machine}
    gh release download "$tag" --repo "$repository" --dir "$work" --pattern "$file" --pattern checksums.txt
    grep -F "  $file" "$work/checksums.txt" >"$work/expected" || stop "the checksums of $tag do not name $file"
    if command -v sha256sum >/dev/null 2>&1; then
      (cd "$work" && sha256sum -c expected)
    else
      (cd "$work" && shasum -a 256 -c expected)
    fi
    chmod 755 "$work/$file"
    run "$root" "$work/$file" "$version" "the plugin of $commit on the released server $version"
    if [ $# -eq 1 ]; then
      say "back to the released server $version, on what the server of $commit left"
      (cd "$root/server" && BRIGADE_RELEASED_SERVER="$work/$file" cargo test -q --locked -p brigade-server --test stored -- \
        --ignored --nocapture the_last_released_server_starts_on_what_this_build_left) >"$work/output" 2>&1 || {
        cat "$work/output"
        stop "FAILED: back to $version"
      }
      # A name that no test has any more is no failure of cargo's.
      grep -q '^test result: ok[.] 1 passed' "$work/output" || stop "FAILED: no test of going back ran"
      grep '^on the ' "$work/output" | cut -c 1-250
      say "ok: back to $version"
    fi
    ;;
  server)
    { [ $# -eq 2 ] && [ -x "$2" ]; } || stop "usage: versions-apart.sh server <the built server>"
    server=$(cd "$(dirname "$2")" && pwd -P)/$(basename "$2")
    tag=$(newest '.tag_name | test("^v[0-9]+[.][0-9]+[.][0-9]+$")')
    [ -n "$tag" ] || stop "no plugin is released"
    git rev-parse -q --verify "refs/tags/$tag" >/dev/null || {
      # In a clone with its whole history a fetch with a depth would cut that history off, for every worktree.
      depth=
      [ "$(git rev-parse --is-shallow-repository)" = false ] || depth=--depth=1
      git fetch -q ${depth:+"$depth"} origin "refs/tags/$tag:refs/tags/$tag"
    }
    git worktree add -q --detach "$work/released" "$tag"
    run "$work/released" "$server" "" "the released plugin ${tag#v} on the server of $commit"
    ;;
  *) stop "usage: versions-apart.sh plugin [<tag>] | server <the built server>" ;;
esac
