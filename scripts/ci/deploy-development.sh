#!/bin/sh
# usage: scripts/ci/deploy-development.sh pick | push <binary> <commit> <version> | wait <version> <since>
#
# What .github/workflows/deploy-development.yml does beside the build (work item 737, ADR 0111): the development
# server at development-brigade.appshapes.com runs what is on master. Nothing here reaches that server. A build is put
# under one tag of the public registry, the server looks there each minute (server/development/brigade-follow), and
# what became of the build is read from its page /build.
#
#   pick   the newest commit of master, from the checkout, whose run of ci.yml for a push is green. It writes
#          `commit` and `version` to GITHUB_OUTPUT, and `commit` empty when the registry has that build already. The
#          newest, and not the commit whose run started this one: runs of ci.yml end in any order, and an older
#          commit must not replace a newer one.
#   push   the binary as an image of that one file, under the tag `development`. Three tries: a registry that does not
#          answer is not the push's fault, so after the third it says so and ends well, with `pushed=no`. One that
#          refuses this workflow ends it red, because no later push would go through either. `since` is when it began.
#   wait   until /build names the version, tried after `since`: a job that is run again would otherwise read the
#          first try's answer. Only a build that the server took and went back from fails here. When the page says
#          nothing of this build in ten minutes, that is a warning, and the page or the machine is to be looked at.
#
# It asks GitHub with `gh`, and signs in to the registry, both with GH_TOKEN: `actions: read` for `pick`,
# `packages: write` for `push`.
#
# POSIX sh, `shellcheck -s sh` clean.
set -eu

image=ghcr.io/appshapes/brigade-server:development
page=https://development-brigade.appshapes.com/build
limit=${DEPLOY_WAIT_SECONDS:-600}
pause=10

say() { printf 'deploy-development: %s\n' "$1"; }
die() { printf 'deploy-development: %s\n' "$1" >&2; exit 1; }
warn() { printf '::warning title=Development server::%s\n' "$1"; }
out() { printf '%s\n' "$1" >>"$GITHUB_OUTPUT"; }

pick() {
  green=$(gh api "repos/$GITHUB_REPOSITORY/actions/workflows/ci.yml/runs?branch=master&event=push&status=success&per_page=50" \
    --jq '.workflow_runs[].head_sha') || {
    warn "GitHub did not say which runs of ci.yml are green: nothing is deployed. Run this workflow again by hand."
    out "commit="
    return 0
  }
  commit=
  # Children before their parents, so the first with a green run is the newest there is.
  for sha in $(git rev-list --topo-order --max-count=500 HEAD); do
    case "
$green
" in *"
$sha
"*) commit=$sha; break ;; esac
  done
  [ -n "$commit" ] || die "none of master's last 500 commits has a green run of ci.yml"
  released=$(git show "$commit:server/VERSION")
  version="$released-dev+$(printf %.12s "$commit")"
  there=$(docker buildx imagetools inspect "$image" --format '{{json .Image}}' 2>/dev/null |
    jq -r '.config.Labels["org.opencontainers.image.version"] // empty') || there=
  if [ "$there" = "$version" ]; then
    say "the registry has $version already"
    commit=
  else
    say "$version is to be built (the registry has ${there:-none})"
  fi
  out "commit=$commit"
  out "version=$version"
}

push() {
  [ "$#" -eq 3 ] || die "usage: scripts/ci/deploy-development.sh push <binary> <commit> <version>"
  dir=$(mktemp -d)
  cp "$1" "$dir/brigade-server"
  printf 'FROM scratch\nCOPY --chmod=0755 brigade-server /brigade-server\n' >"$dir/Dockerfile"
  docker build --provenance=false --sbom=false --platform linux/amd64 --tag "$image" \
    --label "org.opencontainers.image.source=https://github.com/$GITHUB_REPOSITORY" \
    --label "org.opencontainers.image.description=The newest build of master, for AppShapes' development server. Not a release." \
    --label "org.opencontainers.image.revision=$2" --label "org.opencontainers.image.version=$3" "$dir"
  out "since=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  n=1
  signed=no
  while :; do
    [ "$signed" = yes ] || ! printf '%s' "$GH_TOKEN" | docker login ghcr.io --username "$GITHUB_ACTOR" --password-stdin || signed=yes
    if [ "$signed" = yes ]; then
      ! docker push "$image" >"$dir/said" 2>&1 || { cat "$dir/said"; break; }
      cat "$dir/said"
      ! grep -Eqi 'denied|forbidden|unauthorized' "$dir/said" ||
        die "the registry refuses this workflow: see who may write to the package brigade-server"
    fi
    if [ "$n" -ge 3 ]; then
      warn "the registry took no build in three tries: the development server stays on the one before. Run this workflow again by hand."
      out "pushed=no"
      return 0
    fi
    n=$((n + 1))
    sleep "$pause"
  done
  out "pushed=yes"
}

await() {
  [ "$#" -eq 2 ] || die "usage: scripts/ci/deploy-development.sh wait <version> <since>"
  end=$(($(date +%s) + limit))
  while :; do
    said=$(curl -q -fsS --max-time 10 "$page" 2>/dev/null) || said=
    result=$(printf '%s' "$said" | jq -r --arg version "$1" --arg since "$2" \
      'select(.tried == $version and .at >= $since) | .result // empty' 2>/dev/null) || result=
    case $result in
      '') ;;
      running) say "the development server runs $1"; return 0 ;;
      *) die "the development server took $1 and it did not answer ($result). It runs '$(printf '%s' "$said" | jq -r .running)' now: look at this build" ;;
    esac
    [ "$(date +%s)" -lt "$end" ] || break
    sleep "$pause"
  done
  warn "the development server says nothing of $1 at $page. The build is in the registry; look at the page and at the server."
}

case ${1:-} in
  pick) shift; pick "$@" ;;
  push) shift; push "$@" ;;
  wait) shift; await "$@" ;;
  *) die "usage: scripts/ci/deploy-development.sh pick | push <binary> <commit> <version> | wait <version> <since>" ;;
esac
