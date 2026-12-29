#!/bin/sh
# usage: work_item=<n> scripts/release-prep.sh <version> [branch]   (run by `make release version=0.1.0 work_item=<n> [branch=<name>]`)
#        DRY_RUN=1 work_item=<n> scripts/release-prep.sh <version> [branch]   -- steps 1-3 for real, then stop and PRINT 4-6
#        card=<n> is still accepted in place of work_item=<n>, with the same meaning
#        release_over_ci=<run id | missing:<sha>> ...   -- the owner's override of one CI check (below)
#
# The release sequence of plan 7.7. plugin/bin/checksums.txt must already be in the commit the tag points at (a
# plugin installed from that commit verifies the downloaded binary against it), but the release workflow builds
# the binaries from the tag afterwards. The resolution is reproducibility: with the toolchain forced
# (GOTOOLCHAIN), CGO_ENABLED=0, -trimpath, -buildvcs=false and a version-only -X, the bytes do not depend on the
# commit, so the checksums can be computed here, committed, and re-verified by the release job.
#
#   preconditions   a version token, the repository root, a clean tree, the expected branch, the plugin
#                   manifest, bin/goreleaser, bin/golangci-lint, and a selectable go<go.mod line> toolchain
#   0  the commit's CI      ci.yml's run on the commit the release starts from, waited for and read
#   0b who must act         the section's lines say so where the plugin or the server is as it was in the release
#                           before, and only there (scripts/release-sides.sh; work item 740, ADR 0110)
#   1  bump the pins        plugin/bin/VERSION, the five manifests, and the server's VERSION, Cargo.toml and Cargo.lock:
#                           a release is the plugin, the server and its app under one number
#   2  reproducible build   make cross version=<v>  ->  dist-cross/{brigade_<v>_<os>_<arch>,checksums.txt}
#   3  cross-check          goreleaser's own build of the same six targets; the two checksums.txt must be
#                           identical, which is what stops .goreleaser.yaml and the Makefile drifting apart
#   4  commit               cp dist/checksums.txt plugin/bin/checksums.txt (and the two copies), rewrite
#                           marketplace.json's digest; make push message="<work item>: Release <v>"
#   4b the release's CI     ci.yml's run on the release commit, waited for and read: the tag follows a green one
#   4c the build            release-build.yml on the release commit: GitHub builds every file the release carries and
#                           publishes nothing (scripts/release-build-check.sh; work item 740, ADR 0110)
#   5  tag                  git tag -a v<v> && git push origin v<v>  ->  release.yml builds, verifies, publishes
#   6  the three packages   scripts/release-pin.sh <v>: once the release is published, one more commit on the
#                           branch points the Claude Code, Codex CLI and Grok Build packages at the tag's commit
#
# Step 6 (work items 424 and 543, ADRs 0030 and 0048). Claude Code, Codex CLI and Grok Build read their
# marketplace file from the default branch, and each names its package at the commit of the last published
# release. So nothing a push or steps 1 to 5 change reaches their members; step 6's commit does. It comes after the tag and is no part of the release
# commit: the tag's commit, its message and what the release workflows read are as they were. When it stops, or
# never runs, the release is out and those members stay on the release before; this script's start then says so
# at the next release, the package checks say so on every run, and `make release-pin version=<v>
# work_item=<n>` runs the step by itself. A pre-release moves nothing.
#
# The two CI steps (work item 399, ADR 0015; scripts/release-ci-check.sh does the looking). Until 2026-11-22 the
# sequence never looked: step 5 followed step 4's push by about thirty seconds, CI takes about four minutes, and
# v0.6.6 and v0.43.0 went out over a red job. Step 0 stops before anything is changed when the commit the
# release starts from is red or has no run, so that no release commit is put on a branch that was not green.
# Step 4b waits for the run of the release commit itself, the commit the tag will point at, and stops over a
# red or a missing one WITH THE RELEASE COMMIT ALREADY PUSHED. The owner's ruling is stop, with an override:
# `release_over_ci=<the red run's id>`, or `release_over_ci=missing:<the commit>`, releases anyway; it is the
# owner's to allow, a session passes it only on his word, and it names one run or one commit, so the word for
# step 0 is not a word for step 4b. After a stop at 4b, run the same command again once the run
# is green (`gh run rerun <id> --failed` for a flake) or with the override: step 1 is then a no-op, steps 2 and 3
# build again, step 4 finds nothing to commit and goes on from 4b.
#
# POSIX sh, no process substitution, `shellcheck -s sh` clean (`make plugin-check` enforces it). Never
# `CDPATH= cd` -- that empty prefix assignment is SC1007; this script does not cd at all.
#
# Failure and recovery (7.7): release.yml publishes only when everything is built and verified, so a failure before
# its last job publishes nothing; one inside that job is finished by `gh run rerun <id> --failed`. A release tag can be neither deleted nor moved, published or not (the ruleset
# `protect-release-tags`, read on 2026-11-23, work item 416; until then this said to delete a never-published
# tag, which origin refuses): where nothing in the tagged tree is at fault, run the workflow's run again; where
# the tree is, fix it on master and release the next patch version.
#
# The workflow-only fix. If the failure was in release.yml (or in
# anything else this script does not build), a re-run of `make release version=<v>` has nothing to commit: the
# pins are already <v>, so step 1 is a no-op, and no built byte changed, so the cp is a no-op too. Since work
# item 399 step 4 says so and goes on to 4b and 5 (until then it died there, at `make push`'s "nothing to
# commit", and step 5 was done by hand, past every check). By hand it is still
#   scripts/release-ci-check.sh "$(git rev-parse HEAD)" && git tag -a v<v> -m v<v> && git push origin v<v>
# release.yml triggers on `v*` and on nothing else -- there is no workflow_dispatch -- so a release cannot be
# driven without a tag. And note that a release commit whose release is not published pins <v> against
# checksums no published release backs, so until it is keep every fix to non-Go files -- a Go source change
# makes checksums-check's fresh build differ from the committed file and turns the `fast` job red.
set -eu

die() { printf 'release-prep: %s\n' "$1" >&2; exit 1; }
say() { printf 'release-prep: %s\n' "$1"; }

# The CI check lives beside this script, wherever this script was started from (the tests start it by its
# absolute path from a fixture tree). `sh <file>`, so it needs no executable bit.
ci_check_script=$(dirname "$0")/release-ci-check.sh
# ci_check <full sha> <seconds to wait for a run to appear>: 0 when the release may stand on the commit.
ci_check() {
  RELEASE_CI_APPEAR_SECONDS=${RELEASE_CI_APPEAR_SECONDS:-$2} release_over_ci=${release_over_ci:-} sh "$ci_check_script" "$1"
}

plugin_json=plugin/.claude-plugin/plugin.json
version_file=plugin/bin/VERSION
committed=plugin/bin/checksums.txt
# The Muse Code package (card 88) and the Codex CLI package (card 107) carry the same pin: their manifests are bumped
# with the Claude one and their three bin/ assets are copies of plugin/bin's, which `make muse-plugin-check`,
# `make codex-plugin-check` and checksums-check.sh rule (a) hold.
# Where the Claude Code, Codex CLI and Grok Build packages are pinned to a release, and the script that moves the pin
# (step 6), beside this one like the CI check.
codex_market=.agents/plugins/marketplace.json
pin_script=$(dirname "$0")/release-pin.sh
muse_json=muse/brigade/.muse-plugin/plugin.json
muse_bin=muse/brigade/bin
codex_json=codex/brigade/.codex-plugin/plugin.json
codex_bin=codex/brigade/bin
grok_json=grok/brigade/.grok-plugin/plugin.json
grok_bin=grok/brigade/bin
agy_json=antigravity/brigade/plugin.json
agy_bin=antigravity/brigade/bin

v=${1:-}
# The commit message's work item: `<work item>: Release <v>` is the house rule, the number being the one the
# release's work item has on the team's Brigade Board. `make release work_item=<n>` passes it in the environment,
# like DRY_RUN, because the second positional is already the optional branch. `card=<n>` is the name the number
# had until work item 265 and is still accepted with the same meaning, so nothing a person or a script types
# breaks; the preconditions refuse the two when they disagree. Nothing is pinned here: no work item, no release.
work_item=${work_item:-}
card=${card:-}
# `make release` passes $(branch), which is EMPTY when the caller did not set it, so an empty second argument
# has to mean the default too -- ${2:-master} alone would leave want_branch empty and no branch would match.
want_branch=${2:-}
[ -n "$want_branch" ] || want_branch=master
# DRY_RUN is a switch, not a number: `DRY_RUN=true` must not silently perform a REAL release (commit, push,
# tag, push the tag). Anything but unset/empty/0/no/false turns the dry run ON, so a typo fails SAFE.
case ${DRY_RUN:-0} in
  ''|0|no|false) dry_run=0 ;;
  *)             dry_run=1 ;;
esac

# ---- preconditions -------------------------------------------------------------------------------------------
[ -n "$v" ] || die "usage: scripts/release-prep.sh <version> [branch]   (make release version=X.Y.Z work_item=<n> [branch=<name>])"
case $v in
  v*)                   die "pass the version without the leading 'v' (got '$v'); the script tags v<version> itself" ;;
  # `make release` with no version= does NOT hit the Makefile's `test -n "$(version)"` guard: `version ?=
  # $(plugin_version)` has already defaulted it to whatever plugin/bin/VERSION pins. 0.0.0 is the pre-release
  # sentinel checksums-check.sh requires an EMPTY checksums.txt at, so releasing it would poison every later
  # commit's fast job. Refuse it here, where the mistake is still cheap.
  0.0.0)                die "0.0.0 is the pre-release sentinel (checksums-check.sh requires $committed to be EMPTY there), so it cannot be released: pass make release version=X.Y.Z" ;;
  *[!0-9A-Za-z.+-]*)    die "not a version token: '$v'" ;;
  [0-9]*.[0-9]*.[0-9]*) ;;
  *)                    die "not a MAJOR.MINOR.PATCH version: '$v'" ;;
esac
# The number is also a crate's version, an image's tag and a git tag the workflow's guard reads (work item 740): a fourth
# part or a leading zero is refused by cargo once the release commit is on master, and a `+` by the guard once the tag is out.
printf '%s\n' "$v" | grep -Eq '^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-[0-9A-Za-z.-]+)?$' || die "not a version a release can have: '$v' (MAJOR.MINOR.PATCH, or that with -<pre-release>)"
if [ -n "$work_item" ] && [ -n "$card" ] && [ "$work_item" != "$card" ]; then
  die "work_item='$work_item' and card='$card' disagree: card=<n> is the earlier name of work_item=<n>, so pass one of them (make also takes either from a variable exported in your shell: unset the one you did not mean)"
fi
[ -n "$work_item" ] || work_item=$card
case $work_item in
  '')        die "usage: make release version=X.Y.Z work_item=<n> [branch=<name>]: work_item is the number of the work item on the team's Brigade Board that the release belongs to (the commit reads '<work item>: Release X.Y.Z'); card=<n> is still accepted with the same meaning" ;;
  *[!0-9]*)  die "work_item must be a work item's number (got '$work_item')" ;;
esac

if [ ! -f go.mod ] || [ ! -f "$version_file" ]; then
  die "run this from the repository root (no go.mod / $version_file here)"
fi
git rev-parse --git-dir >/dev/null 2>&1 || die "not a git repository"

# `git diff`/`git diff --cached` see TRACKED changes only. Step 4's `make push` runs `git add --verbose :/ .`,
# so an untracked file would be swept into the release commit and the tag would point at a commit carrying work
# nobody reviewed. --porcelain covers staged, unstaged, unmerged AND untracked; the explicit
# --untracked-files=normal defeats a local `status.showUntrackedFiles=no`. Ignored files stay ignored.
dirty=$(git status --porcelain --untracked-files=normal)
if [ -n "$dirty" ]; then
  printf '%s\n' "$dirty" >&2
  die "tree not clean: commit or discard your changes first (step 4's 'make push' runs 'git add :/ .')"
fi

branch=$(git branch --show-current)
[ "$branch" = "$want_branch" ] || die "release from $want_branch, not '$branch' (pass branch=<name> only for a rehearsal)"
# A rehearsal on another branch is a dry run, and nothing more (work item 416): release.yml publishes only a tag
# whose commit is on master, and a release tag can be neither deleted nor moved, so a tag from '$branch' would
# publish nothing and spend its version for good.
[ "$branch" = master ] || [ "$dry_run" = 1 ] || die "a release is tagged from master: on '$branch' only a rehearsal is possible, with DRY_RUN=1, which stops before the commit and the tag (release.yml publishes nothing for a tag whose commit master does not hold, and a release tag cannot be removed)"

# A version that is tagged is released, or was tried: nothing below may run on it. Checked here, before anything
# is mutated, and it matters more since work item 399, because a re-run with nothing to commit now goes on to
# the tag instead of dying at step 4. (Step 5's `git tag -a` refused an existing tag all along, after steps 1 to
# 4 had run.)
if git rev-parse --quiet --verify "refs/tags/v$v" >/dev/null; then
  die "the tag v$v exists already: a published tag is never rewritten (bump the patch version), and a never-published one is deleted first (this script's header has the two commands)"
fi

# The manifest is checked BEFORE anything is mutated: `checksums-check.sh` rule (a) requires plugin.json's
# "version" to equal VERSION, so a release without a manifest would commit a pin nothing can verify. Until
# P3-1 lands the manifest, a real run stops here (the P2-12 rehearsal writes a throwaway one on its branch).
[ -f "$plugin_json" ] || die "$plugin_json does not exist: the plugin manifest must exist and carry a \"version\" before a release (it lands with P3-1)"

for file in server/VERSION server/Cargo.toml server/Cargo.lock; do
  [ -f "$file" ] || die "$file does not exist: a release carries the server under the same number"
done

[ -x bin/goreleaser ] || die "bin/goreleaser is missing or not executable: run 'make setup-goreleaser'"
# Step 4's `make push` lints since work item 423. Held here, before anything is changed: without the linter the
# run would stop at step 4 with the pins already written, and the next run would refuse the tree as not clean.
[ -x bin/golangci-lint ] || die "bin/golangci-lint is missing or not executable: run 'make setup-lint' (step 4's 'make push' runs 'make lint')"

# The Muse marketplace catalog (card 115): marketplace.json at the root carries the package digest Muse computes
# over muse/brigade/, which every release changes (step 1 and step 4 rewrite the package's bin/). Step 4 rewrites it
# with cmd/brigade-muse-digest, which computes the same value without Muse (card 114), so the release machine needs
# no Muse Code. What step 4 needs is held here, before anything is mutated: the catalog exists; the package holds no
# file git does not track (Muse and the digest count every file, an ignored .DS_Store included, and the clean-tree
# check above does not see ignored files, so the release's digest would match no clone); and the catalog is
# already what `brigade-muse-digest write` writes for this tree, which also proves the write can be done at all
# (one "digest" line and one "version" line, a package Muse would accept).
if [ -f "$muse_json" ]; then
  [ -f marketplace.json ] || die "marketplace.json is missing: the Muse marketplace catalog (card 115)"
  stray=$(git ls-files --others -- muse/brigade) || die "git ls-files failed"
  [ -z "$stray" ] || die "muse/brigade/ holds files git does not track, which would enter the Muse catalog's digest and exist in no clone: $(printf '%s' "$stray" | tr '\n' ' ')-- delete them first"
  go run ./cmd/brigade-muse-digest check >/dev/null || die "marketplace.json is not what 'make muse-digest' writes for this tree: fix that on its own commit before releasing (step 4 rewrites the catalog for $v)"
fi

# The documentation gate (card 110) runs here, before anything is mutated, and again inside step 4's `make push`
# (through `make test`) once the pins carry <v>: the changelog must already have the `## [<v>]` section a release
# ships with, and the tree must pass every other rule. Checked by name first so the failure says what is missing.
grep -q "^## \[$v\]" CHANGELOG.md || die "CHANGELOG.md has no '## [$v]' section: write the release's section before releasing it"
if grep -q '^## \[Unreleased\]' CHANGELOG.md; then
  die "CHANGELOG.md still has a '## [Unreleased]' section: give it the heading '## [$v]', or move its entries there"
fi
make docs-check >/dev/null || die "the documentation gate failed: run 'make docs-check' and fix what it names before releasing"

go_line=$(sed -n 's/^go //p' go.mod | head -n 1)
[ -n "$go_line" ] || die "go.mod declares no 'go' line: cannot pin the toolchain"
# Forced, not `auto`: `auto` uses the local toolchain whenever it is at least as new as the go line, so a
# developer one patch release ahead would build different bytes than CI and the checksums would not reproduce.
have=$(GOTOOLCHAIN="go$go_line" go env GOVERSION) || die "cannot run 'go env GOVERSION' under GOTOOLCHAIN=go$go_line"
[ "$have" = "go$go_line" ] || die "cannot select toolchain go$go_line (go env GOVERSION says '$have')"

say "preparing v$v on $branch with GOTOOLCHAIN=go$go_line"

if [ "$dry_run" = 1 ]; then
  # A rehearsal branch has no upstream, and a dry run must not move the tree it was pointed at anyway.
  say "DRY_RUN=1: skipping 'git pull --no-edit'"
else
  git pull --no-edit
  # Two things only origin can say, now that it was asked. The tag: the check above saw this clone's tags, and a
  # release tagged from another machine is one only origin has. And the head: a release starts from a commit
  # origin has, because ci.yml has a run of no other; an unpushed commit would read below as "no run" and ask
  # for an override of what is only a push that did not happen.
  git fetch --quiet --tags origin
  if git rev-parse --quiet --verify "refs/tags/v$v" >/dev/null; then
    die "the tag v$v exists on origin: a published tag is never rewritten (bump the patch version)"
  fi
  [ "$(git rev-parse HEAD)" = "$(git rev-parse "origin/$branch")" ] || die "HEAD is not origin/$branch's head: push it first, so that ci.yml has a run of the commit this release starts from"
fi

# Where the Claude Code, Codex CLI and Grok Build packages stand (work items 424 and 543), after the pull and the fetch of the tags
# the reading needs: a release whose step 6 never ran left them on the release before, and this line is where
# the next release says so. A pin that breaks its rules is fixed on its own commit first.
[ ! -f "$codex_market" ] || go run ./cmd/brigade-packages pin || die "the pin of the Claude Code, Codex CLI and Grok Build packages breaks its rules: fix it on its own commit before releasing; nothing was changed"

# ---- 0. the CI of the commit the release starts from -------------------------------------------------------------
# After the pull, so that it is the commit the release commit will sit on. A run in progress is waited for. A
# dry run asks once and reports, and goes on whatever the answer: a rehearsal branch has no run at all, and a
# rehearsal does not sit through a run in progress.
start=$(git rev-parse HEAD)
if [ "$dry_run" = 1 ]; then
  RELEASE_CI_WAIT_SECONDS=0 ci_check "$start" 0 || say "DRY_RUN=1: a real run waits for a run in progress, and stops here unless the run is green, with nothing changed"
else
  ci_check "$start" 30 || die "ci.yml is not green on $start, the commit this release starts from: nothing was changed"
fi
say "0. read ci.yml's run on $start"

# Who must act (work item 740, ADR 0110): every release carries the plugin and the server, and where one of them is as it
# was, the section says that its readers need no update. Asked while the pins are still the last release's.
sh "$(dirname "$0")/release-sides.sh" "$v" || die "the section '## [$v]' and the code do not say the same about who must update: nothing was changed"

# ---- 1. bump the pins ------------------------------------------------------------------------------------------
# The MANIFEST is bumped and verified FIRST; $version_file is written only once that took. release.yml and
# checksums-check.sh both read the manifest with this same anchored sed, so a "version" that is not at the
# start of its own line reads as "declares no version" -- and on such a manifest the sed below is a no-op, so
# failing here leaves the tree as it was found instead of stranding a bumped VERSION beside a stale manifest.
sed -i.bak -E "s/^([[:space:]]*\"version\":[[:space:]]*)\"[^\"]+\"/\1\"$v\"/" "$plugin_json"
rm -f "$plugin_json.bak"
manifest=$(sed -nE 's/^[[:space:]]*"version":[[:space:]]*"([^"]+)".*/\1/p' "$plugin_json" | head -n 1)
[ "$manifest" = "$v" ] || die "the bump did not take in $plugin_json (its version reads as '$manifest'): \"version\" must start its own line"
printf '%s\n' "$v" > "$version_file"
if [ -f "$muse_json" ]; then
  sed -i.bak -E "s/^([[:space:]]*\"version\":[[:space:]]*)\"[^\"]+\"/\1\"$v\"/" "$muse_json"
  rm -f "$muse_json.bak"
  muse_manifest=$(sed -nE 's/^[[:space:]]*"version":[[:space:]]*"([^"]+)".*/\1/p' "$muse_json" | head -n 1)
  [ "$muse_manifest" = "$v" ] || die "the bump did not take in $muse_json (its version reads as '$muse_manifest')"
  cp "$version_file" "$muse_bin/VERSION"
  cp plugin/bin/brigade "$muse_bin/brigade"
fi
if [ -f "$codex_json" ]; then
  sed -i.bak -E "s/^([[:space:]]*\"version\":[[:space:]]*)\"[^\"]+\"/\1\"$v\"/" "$codex_json"
  rm -f "$codex_json.bak"
  codex_manifest=$(sed -nE 's/^[[:space:]]*"version":[[:space:]]*"([^"]+)".*/\1/p' "$codex_json" | head -n 1)
  [ "$codex_manifest" = "$v" ] || die "the bump did not take in $codex_json (its version reads as '$codex_manifest')"
  cp "$version_file" "$codex_bin/VERSION"
  cp plugin/bin/brigade "$codex_bin/brigade"
fi
if [ -f "$grok_json" ]; then
  mkdir -p "$grok_bin"
  sed -i.bak -E "s/^([[:space:]]*\"version\":[[:space:]]*)\"[^\"]+\"/\1\"$v\"/" "$grok_json"
  rm -f "$grok_json.bak"
  grok_manifest=$(sed -nE 's/^[[:space:]]*"version":[[:space:]]*"([^"]+)".*/\1/p' "$grok_json" | head -n 1)
  [ "$grok_manifest" = "$v" ] || die "the bump did not take in $grok_json"
  cp "$version_file" "$grok_bin/VERSION"
  cp plugin/bin/brigade "$grok_bin/brigade"
fi
if [ -f "$agy_json" ]; then
  mkdir -p "$agy_bin"
  sed -i.bak -E "s/^([[:space:]]*\"version\":[[:space:]]*)\"[^\"]+\"/\1\"$v\"/" "$agy_json"
  rm -f "$agy_json.bak"
  agy_manifest=$(sed -nE 's/^[[:space:]]*"version":[[:space:]]*"([^"]+)".*/\1/p' "$agy_json" | head -n 1)
  [ "$agy_manifest" = "$v" ] || die "the bump did not take in $agy_json"
  cp "$version_file" "$agy_bin/VERSION"
  cp plugin/bin/brigade "$agy_bin/brigade"
fi
# The server's three files (work item 740, ADR 0110). The lock file names each crate of the workspace with the
# workspace's version; they are the packages called brigade-*, and nothing else in it changes, so no cargo is needed
# here. ci.yml's `server` job builds with --locked, which refuses a lock file that does not match.
printf '%s\n' "$v" > server/VERSION
sed -i.bak -E '/^\[workspace\.package\]/,/^\[[^w]/s/^version = "[^"]+"$/version = "'"$v"'"/' server/Cargo.toml
rm -f server/Cargo.toml.bak
awk -v v="$v" '/^name = "/ { ours = /^name = "brigade-/ } ours && /^version = "/ { $0 = "version = \"" v "\""; ours = 0 } { print }' server/Cargo.lock > server/Cargo.lock.new
mv server/Cargo.lock.new server/Cargo.lock
[ "$(sed -nE '/^\[workspace\.package\]/,/^\[[^w]/s/^version = "([^"]+)"$/\1/p' server/Cargo.toml)" = "$v" ] || die "the bump did not take in server/Cargo.toml"
[ "$(awk '/^name = "brigade-/ { getline; print }' server/Cargo.lock | sort -u)" = "version = \"$v\"" ] || die "the bump did not take in server/Cargo.lock"
say "1. pinned $version_file, $plugin_json, $muse_json, $codex_json, $grok_json, $agy_json and the server's VERSION, Cargo.toml and Cargo.lock to $v"

# ---- 2. the reproducible build ---------------------------------------------------------------------------------
make cross version="$v"
[ -f dist-cross/checksums.txt ] || die "make cross produced no dist-cross/checksums.txt"
say "2. built dist-cross/ with the release flags"

# ---- 3. goreleaser must agree ----------------------------------------------------------------------------------
# --skip=validate bypasses goreleaser's dirty-tree and tag checks (the tag does not exist yet, and step 1 just
# dirtied the tree); --snapshot is NOT usable, it rewrites the version to <v>-SNAPSHOT-<commit> and so changes
# the bytes. With `formats: [binary]` dist/ holds brigade_<os>_<arch>_<v1|v8.0>/brigade DIRECTORIES -- the
# name_template applies to the uploads only -- so compare the checksum FILES, never dist/brigade_*.
GORELEASER_CURRENT_TAG="v$v" GOTOOLCHAIN="go$go_line" bin/goreleaser release --clean --skip=publish,validate,announce
diff dist/checksums.txt dist-cross/checksums.txt || die "goreleaser and 'make cross' disagree: .goreleaser.yaml and the Makefile have drifted apart"
say "3. goreleaser reproduces dist-cross/checksums.txt byte for byte"

if [ "$dry_run" = 1 ]; then
  say "DRY_RUN=1: stopping before the commit. A real run would now:"
  say "  4. cp dist/checksums.txt $committed"
  [ ! -f "$muse_json" ] || say "  4. go run ./cmd/brigade-muse-digest write   (marketplace.json's digest and version)"
  say "  4. make push message=\"$work_item: Release $v\""
  say "  4b. wait for ci.yml's run on the release commit, and stop over a red or a missing one"
  say "  4c. scripts/release-build-check.sh <the release commit>   (GitHub builds every file of the release and publishes nothing)"
  say "  5. git tag -a v$v -m v$v && git push origin v$v   (the message also carries release_over_ci when it was given)"
  [ ! -f "$codex_market" ] || say "  6. work_item=$work_item scripts/release-pin.sh $v   (waits for v$v to be published, then: make push message=\"$work_item: Point the Claude Code, Codex CLI and Grok Build packages at $v\")"
  exit 0
fi

# ---- 4. commit the checksums goreleaser produced -----------------------------------------------------------------
cp dist/checksums.txt "$committed"
[ ! -f "$muse_json" ] || cp "$committed" "$muse_bin/checksums.txt"
[ ! -f "$codex_json" ] || cp "$committed" "$codex_bin/checksums.txt"
[ ! -f "$grok_json" ] || cp "$committed" "$grok_bin/checksums.txt"
[ ! -f "$grok_json" ] || go run ./cmd/brigade-packages check grok
[ ! -f "$agy_json" ] || cp "$committed" "$agy_bin/checksums.txt"
[ ! -f "$agy_json" ] || go run ./cmd/brigade-packages check antigravity
# The package's bin/ is final now, so its digest is the release's (card 115); step 4's `make push` verifies the
# written catalog again through `make test`.
[ ! -f "$muse_json" ] || go run ./cmd/brigade-muse-digest write
if [ -n "$(git status --porcelain --untracked-files=normal)" ]; then
  make push message="$work_item: Release $v"     # typecheck -> pull -> lint -> build -> test -> add -> commit -> push
  say "4. committed $committed and marketplace.json"
else
  # Nothing to commit: HEAD pins $v already and the build reproduces its checksums. That is a run that stopped
  # at 4b after its push, or a failed release job's re-run (the header's workflow-only fix). The tag must point
  # at a commit origin has, so say where HEAD stands before going on.
  git fetch --quiet origin "$branch"
  [ "$(git rev-parse HEAD)" = "$(git rev-parse "origin/$branch")" ] || die "nothing to commit, and HEAD is not origin/$branch's head: push it first"
  say "4. nothing to commit: HEAD pins $v already, as origin/$branch does; going on from its CI run"
fi

# ---- 4b. the CI of the release commit ------------------------------------------------------------------------------
# The commit the tag will point at. Its run began with step 4's push, so this waits about as long as CI takes;
# before work item 399 the tag was pushed here, some four minutes ahead of the answer.
release_commit=$(git rev-parse HEAD)
ci_check "$release_commit" 180 || die "v$v is NOT tagged, and its release commit $release_commit is pushed: ci.yml is not green on it. Run the same command again when its run is green, or with release_over_ci on the owner's word; it goes on from here"
say "4b. read ci.yml's run on the release commit $release_commit"

# ---- 4c. everything the release carries is built once before the tag ------------------------------------------------
# A tag can be neither moved nor deleted, and nothing before it builds the server on macOS or on ARM (work item 740,
# ADR 0110). release.yml builds it all again for the tag; what this proves is that it can be.
sh "$(dirname "$0")/release-build-check.sh" "$release_commit" || die "v$v is NOT tagged, and its release commit $release_commit is pushed: what the release carries was not built from it. Run the same command again for a fault of a runner; for a fault in the tree, fix it on master first, and the same command goes on from there"
say "4c. built everything v$v carries from $release_commit"

# ---- 5. tag the commit that now carries VERSION + checksums --------------------------------------------------------
# The tag names the commit whose run was read, not HEAD: step 4b waited for minutes, and in a checkout that
# another session shares HEAD may have moved meanwhile.
# The override, when one was given, goes into the tag's message as a line of its own (work item 416, ADR 0028):
# release.yml asks the same check again before it publishes, and a tag push carries no input, so the message is
# where the workflow reads the owner's word. The check takes it only where it names the tag's commit or its run.
tag_message="v$v"
[ -z "${release_over_ci:-}" ] || tag_message="v$v

release_over_ci=$release_over_ci"
git tag -a "v$v" -m "$tag_message" "$release_commit"
git push origin "v$v"
say "5. pushed v$v; release.yml now builds the plugin, the server and its image, and publishes them together"

# ---- 6. point the Claude Code, Codex CLI and Grok Build packages at the release --------------------------------------
# After the tag, and after the release is published: the script waits for that. A stop here leaves the release
# out and the members of those three harnesses on the release before.
case $v in
  *-*) pre_release=1 ;;
  *)   pre_release=0 ;;
esac
if [ -f "$codex_market" ] && [ "$pre_release" = 1 ]; then
  say "6. v$v is a pre-release: the Claude Code, Codex CLI and Grok Build packages stay at the last release"
elif [ -f "$codex_market" ]; then
  work_item=$work_item sh "$pin_script" "$v" || die "v$v is tagged, and the Claude Code, Codex CLI and Grok Build packages are NOT moved to it: their members stay on the release before. Run 'make release-pin version=$v work_item=$work_item' once v$v is published"
  say "6. pointed the Claude Code, Codex CLI and Grok Build packages at v$v"
  # ADRs 0046 and 0095: the release is out, and the step on the board is the last thing said, so that whoever cut
  # it cannot miss it. release-pin.sh said it too; it is said again here because step 6's line follows.
  minor=${v#*.}
  next=${v%%.*}.$((${minor%%.*} + 1)).0
  say "7. by hand now: write v$v on the board (docs/developer/release/cut-a-release.md#write-the-release-on-the-board): brigade release add Brigade $next, if it is not there yet; brigade release publish Brigade $v; brigade work-item close <n> done for each one in Done that ships nothing"
fi
