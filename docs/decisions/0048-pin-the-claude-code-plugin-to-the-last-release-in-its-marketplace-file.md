# 0048. Pin the Claude Code plugin to the last release in its marketplace file

- **Status:** Accepted
- **Date:** 2026-12-14
- **Supersedes:** none

## Context

- Brigade's Claude Code marketplace entry (`.claude-plugin/marketplace.json`) named `./plugin` on the default
  branch. An install or an update copied `plugin/` from `master` as it stood at that moment; only the binary came
  from the release, by `plugin/bin/VERSION`. Claude Code updates an install only when the version in `plugin.json`
  changes, at a release, so a member who updated days later, or installed fresh, got `master`'s later skills with
  the release's binary.
- It happened twice: 0.61.0 installs took the unreleased skills of work item 346 (commit 57b659c8, repaired by
  0.62.0, work item 537); and on 2026-12-13 the 0.63.0 install in one of the owner's profiles recorded 0ea1da6e
  (work item 548, after the tag), whose `work-items` skill offers a page the 0.63.0 binary does not open. There was
  also a window at every release: from the moment the release commit is on `master` until `release.yml` has
  published, an update took `bin/VERSION` of a release whose binary could not be downloaded yet (reasoned from the
  release sequence, not measured).
- The Codex CLI and Grok Build packages did not have the gap: their marketplace files name the package at the last
  release's commit, and only `scripts/release-pin.sh` moves it
  ([ADR 0030](0030-pin-the-codex-cli-and-grok-build-packages-to-the-last-release-in-their-marketplace-files.md)).
- The owner's condition (2026-11-28): what a release ships is delivered the same way as before. A member adds the
  same marketplace and runs the same update, and does nothing new.

## Decision

`.claude-plugin/marketplace.json` names the plugin at one commit, the commit of the last published release, as the
Codex CLI and Grok Build files do, and only a release moves it.

- The entry's `source` is `{"source": "git-subdir", "url": "https://github.com/appshapes/brigade.git", "path":
  "plugin", "sha": "<commit>"}`. Its other members (name, description, repository, category, keywords) stay.
- `scripts/release-pin.sh` writes the tagged commit into the three marketplace files in one commit, after the
  release is published. Nobody edits the commit by hand.
- The package checks hold the Claude Code entry to that form, and to the same commit as the other two, a release
  tag's.
- The marketplace a member adds (`appshapes/brigade`) and every update command stay as they are. An install made
  before the pin moves to it at its next update.

## Alternatives considered

- **Members add the marketplace at a branch or tag that moves only at a release** (`appshapes/brigade#<ref>`). It
  works (Tally's E5, answers 1 to 4). Lost: every member re-adds the marketplace, which the owner's condition rules
  out, and a member who leaves the ref out is back on `master`.
- **A rule that a change under `plugin/` needing a new binary does not stay on `master` unreleased.** Lost: it is
  what failed with work item 346, and 548 broke it again. It also leaves the release window above.
- **A tag's name in the entry in place of the commit.** Lost as in ADR 0030: one form for the three files, and a
  commit cannot move.

## Evidence

[E20](../experiments/E20-claude-code-install-pin.md), Claude Code 2.1.346, macOS, 2026-12-13, this repository over
https, profiles of their own, real release commits (v0.62.0, v0.63.0):

- The pinned entry installs; `installed_plugins.json` records the pinned commit; the cached `plugin/` is that
  commit's byte for byte and mode for mode, though the branch holding the marketplace file has `master`'s later
  `plugin/`.
- An install from the relative entry moves to the pin at an ordinary `marketplace update` and `plugin update`:
  v0.62.0 to v0.63.0, that commit's files, nothing else done.
- An update comes when the version changes and only then: a pin moved to a later commit with the same version
  changes nothing.
- Between publication and the pin's commit a member sees the release before, whole: "already at the latest
  version", files and `bin/VERSION` of the release before.
- The second clone: shallow, tree-less, sparse to `plugin/`, about 2 MiB, made at the install and at every update
  check of the plugin, whether or not a release came: an update that answered "already at the latest version"
  cloned and fetched as well. It took between one and six seconds over that network. With no network a pinned
  install or update fails with a clear message; an existing install keeps loading from the cache.
- `make plugin-dev` (`claude --plugin-dir ./plugin`) never reads the marketplace file and loads the checkout's
  plugin. `make plugin-check` and `claude plugin validate .` pass.
- Claude Code's own update in a session, which is how a member with the committed `"autoUpdate": true` updates,
  does the same: a session sent one short prompt refreshed the marketplace 7 min 49 s later and moved the install
  from the relative entry at v0.62.0 to the pin at v0.63.0. The pass replaces the files on disk; the new plugin
  loads at `/reload-plugins` or at the next launch. Sessions sent nothing never ran the pass. Claude Code documents
  the same: it runs after a session's first message, after a random delay of up to ten minutes. That run had the
  marketplace's `lastUpdated` set back by hand, a difference from a member's machine that the report names.
- Tally's E5 (Claude Code 2.1.332, ssh) found the same for the ordinary update.

## Consequences

- A Claude Code install has exactly the last release's `plugin/`; work on `master` reaches members at the next
  release and not before, and the window in which an update names an unpublished binary closes.
- A release whose last step does not run leaves Claude Code members on the release before, as it already does the
  Codex CLI and Grok Build members; `make release-pin` finishes it.
- Each install, and each update check of the plugin, makes one more small clone, whether or not a release came,
  and needs the network for it. With `autoUpdate` on, that is presumably every session's pass after its first
  message (reasoned from the measurements above, not measured): one to six seconds, in the background.
- The entry's URL is https. A member whose network reaches GitHub by ssh only, which today's marketplace serves
  over ssh, its first try, would add the marketplace and then get no install or update of the plugin (not
  measured). Such a member is already without the binary: the launcher (`plugin/bin/brigade`) downloads it over
  https from GitHub's releases, unless `BRIGADE_RELEASE_BASE_URL` points it elsewhere or the binary is put in place
  by hand (reasoned from the launcher, not measured). So what the pin takes from that member is the plugin's files,
  not a working install.
- The pin is one more file that only `scripts/release-pin.sh` writes. A change to it, to the guard or to the pin's
  rules is made only just after a release ([gates.md](../agent/repository/gates.md)); this one landed just after
  0.64.0, whose commit is the first pin.
- What would make us revisit: Claude Code refusing `git-subdir` on the marketplace's own repository (its
  documentation describes it for "some other repository"; E20 and Tally's E5 measured that it works on the
  marketplace's own), or a later Claude Code treating a pinned entry differently at its own update.

## References

Work item 543 (the owner's ruling "Pin to the release", 2026-12-13); experiment E20 and Tally's E5;
[ADR 0030](0030-pin-the-codex-cli-and-grok-build-packages-to-the-last-release-in-their-marketplace-files.md); work
items 537, 548 and 424; `internal/packagecheck/pin.go`, `scripts/release-pin.sh`,
[gates.md](../agent/repository/gates.md)'s release pins.
