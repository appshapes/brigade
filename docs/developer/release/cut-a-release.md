# Cut a release

```sh
make release version=0.32.0 work_item=110     # on a clean master, with bin/goreleaser and bin/golangci-lint (make setup)
```

A release is the plugin, the server and its app under one number: one tag on one commit, and one page with every file
([ADR 0110](../../decisions/0110-release-the-plugin-the-server-and-its-app-under-one-number.md)).

When one is cut, the session that leads the others decides
([ADR 0122](../../decisions/0122-let-the-advisors-session-cut-releases-and-write-to-people.md)).

`work_item` is the number of the release's work item on the team's Brigade Board. `card=<n>`, its earlier name,
is still accepted with the same meaning; given both, they must agree. `scripts/release-prep.sh` does, in order:

0. **Preconditions**: a version token, a clean tree (untracked files included: step 4 stages everything), the
   expected branch, the manifests, `bin/goreleaser`, `bin/golangci-lint` (step 4 lints), the Muse catalog `marketplace.json` current
   (`brigade-muse-digest check`) and no file git does not track under `muse/brigade/` (step 4 rewrites the
   catalog's digest, which counts every file there; no Muse Code is needed since card 114), a
   selectable `go<go.mod line>` toolchain, a `## [<v>]` section in `CHANGELOG.md` and no `## [Unreleased]` left (that section
   is given the version and the date; read its "Who must act" lines against its entries first, because they are what
   a member reads before an update and what the release-notes email's "Before you update" is taken from; give what they ask of
   somebody its row in the two tables of [What the releases between ask of you](../../project-owner/server/keep-the-server.md#what-the-releases-between-ask-of-you), which
   an operator reads who updates over several releases at once; and read
   each harness's `status` in `docs/harnesses.json` against what happened since the last release, a live session
   that passed or failed, a gap closed or found, because the install pages show it and no check can judge it:
   ADR 0022),
   `make docs-check` green, no
   tag `v<v>` yet, here or on origin, `git pull --no-edit`, and a head that origin has. Then **the commit's CI**: `ci.yml`'s run on the commit the release
   starts from must be green ([The two CI checks](#the-two-ci-checks)); otherwise it stops with nothing changed. Last, **who must act**
   (`scripts/release-sides.sh`): where the plugin or the server is as it was in the release before, the line of its readers says that no
   update is needed, and where it changed the line does not ([The two sides](#the-two-sides)).
1. **Bump the pins**: `plugin/bin/VERSION`, `plugin/.claude-plugin/plugin.json`, `muse/brigade/.muse-plugin/plugin.json`,
   `codex/brigade/.codex-plugin/plugin.json`, `grok/brigade/.grok-plugin/plugin.json`, `antigravity/brigade/plugin.json`,
   and the server's `server/VERSION`, `server/Cargo.toml` and `server/Cargo.lock`.
2. **Reproducible build**: `make cross version=<v>` builds the six targets (darwin, linux and windows, amd64 and
   arm64) with `GOTOOLCHAIN` forced, `CGO_ENABLED=0`, `-trimpath`, `-buildvcs=false` and a version-only `-X`, so
   the bytes do not depend on the commit.
3. **Cross-check**: goreleaser's own build of the same six targets must produce an identical `checksums.txt`.
4. **Commit**: `cp dist/checksums.txt plugin/bin/checksums.txt`, the same into `muse/brigade/bin/`,
   `codex/brigade/bin/`, `grok/brigade/bin/` and `antigravity/brigade/bin/`,
   `go run ./cmd/brigade-muse-digest write` (the digest Muse computes over the final `muse/brigade/`, and the
   version, into `marketplace.json`), then `make push message="<work item>: Release <v>"` (typecheck, pull, lint, build, test with the
   documentation gate, commit, push).
5. **The release commit's CI, the build, then the tag**: it waits for `ci.yml`'s run on the commit step 4 pushed, about as
   long as CI takes, and over a green one has GitHub build everything that the release carries from that commit, with nothing published
   (`scripts/release-build-check.sh`, about four minutes). Only when that is green too it runs `git tag -a v<v> <that commit> && git push origin v<v>`.
6. **The Claude Code, Codex CLI and Grok Build packages**: `scripts/release-pin.sh <v>` waits until
   `release.yml` has published the release, writes the tag's commit into `.claude-plugin/marketplace.json`,
   `.agents/plugins/marketplace.json` and `.grok-plugin/marketplace.json` (`go run ./cmd/brigade-packages pin
   <commit>`), and pushes that through the same chain as `<work item>: Point the Claude Code, Codex CLI and Grok
   Build packages at <v>`
   ([The last step](#the-last-step)). A pre-release moves nothing.
7. **The server's directory**, a command of its own that step 6 prints: `work_item=<n> scripts/release-stored.sh <v>`
   ([The directory of the released server](#the-directory-of-the-released-server)). The other sessions hold their pushes until it is on `master`.

`release.yml` then has three jobs, each waiting for the one before:

- **`guard`**: the tag is not published already, the CI check is asked again ([The workflow asks again](#the-workflow-asks-again)),
  and every package, the Muse catalog, the server's three files and the changelog name the tag's version
  (`scripts/ci/release-version.sh`).
- **`build`**: `release-build.yml`, the same that step 5 ran. The plugin's six binaries, by `make cross` and by goreleaser, both equal to the
  committed checksums (`scripts/ci/release-verify.sh`), with the package checks, the catalog's digest and `make docs-check`; the server's Linux binaries on
  Debian 12, so that they start on glibc 2.36 and later; its macOS binary; and `server/Dockerfile` on a runner of each architecture.
- **`publish`**: only when all of that is there. The nine files and one `checksums.txt` (`scripts/ci/release-files.sh`) go into a draft whose text is
  the changelog's section; the image is pushed as `ghcr.io/appshapes/brigade-server:<v>`; the draft is published; the image's `latest`
  follows; and the release-notes workflow is dispatched.

A failure before `publish` leaves nothing anywhere. The page and the image are two systems, so a stop inside `publish` can leave an image with no
page: [Publishing stopped halfway](#publishing-stopped-halfway) says what to do.

The release-notes workflow (`release-notes.yml`) writes the release's notes behind a lint and a review. The
notes open with one sentence and then with the section's "who must act" lines as the changelog has them, which
the lint holds word for word (work item 418): read those lines before the release, because the release page
shows them at its top, right after that sentence. Then it tells the members: one issue titled `<v> is out — run /brigade:update`, unless the changelog says that the plugin did not change. The same step closes the announcement of
each release before, so the one open announcement is the newest release's and the repository's open issues are
the ones that need an answer. `scripts/ci/announce-release.sh plan` shows what it would open and close
([scripts/ci/README.md](../../../scripts/ci/README.md)).

## Publishing stopped halfway

You see that the `release` run of the tag is red in its job `publish`. `make release` says so when it stopped before the page. When it stopped after the page, `make release`
ends well, because the release is out: so look at the run too, `gh run list --workflow release.yml --branch v<v>`. The tag is there, everything was built, and some of it may be out. Nobody has been told of the release yet: that is the job's last step. So nothing is urgent, and nothing has to be taken back.

1. Find the run and read why it stopped: `gh run list --workflow release.yml --branch v<v>`, then `gh run view <id> --log-failed`.
2. Run the job again: `gh run rerun <id> --failed`. It builds nothing again. It takes the files the run kept, removes the draft that was left, pushes the image over itself and
   publishes the page. Every step of it may run twice, and one that is done already says so.
3. When it is green, look: `gh release view v<v>` prints nine binaries and `checksums.txt`, and `docker buildx imagetools inspect ghcr.io/appshapes/brigade-server:<v>` prints two
   architectures. Then go on with the last step, `make release-pin version=<v> work_item=<n>`.

What is out in the meantime:

| It stopped | What anybody can see |
| --- | --- |
| before the image | nothing; a draft that only we see |
| after the image, before the page | the image `:<v>` can be pulled by whoever knows the number. It is the right one. `:latest` is the release before |
| after the page, before the image's `latest` or the notes | the whole release; whoever pulls `:latest` still gets the server before it, and the page has the changelog's words and no notes |

If it stops again at the same place, do not delete the tag (GitHub refuses it), and make no release by hand. The kept files last five days: after that, run the whole workflow again with `gh run rerun <id>`, which builds
everything anew from the same commit. That does nothing when the page is out already, because a run that finds the page ends at once. What is missing then is done by hand, the
first only when `<v>` is the newest release:

```sh
docker buildx imagetools create --tag ghcr.io/appshapes/brigade-server:latest ghcr.io/appshapes/brigade-server:<v>
gh workflow run release-notes.yml -f tag=v<v>
```

When the fault is in the workflow itself, a tag's run keeps the workflow file of its tag, so this number cannot be finished: mend the workflow on `master` and release the next version.
Its section takes over the one of `<v>`, heading and all: a section with no page reaches nobody, and neither do its "Who must act" lines.

## The two sides

Every release carries the plugin and the server. Where one is as it was, its readers are told that they need no update, in the changelog's
opening lines, which the release page and the email repeat. `scripts/release-sides.sh <v>` reads both sides against the last release that came out, the commit that the marketplace files name, and
stops when the lines and the code do not agree. A number that was tagged and never published, or a pre-release, is not what the readers have, so nothing is compared with it:

| Side | It did not change when | The line that then says so |
| --- | --- | --- |
| the plugin | the five packages are the same but for their number, and a build under the last number gives that release's checksums | `**Team Member:** nothing; the plugin did not change, so no update is needed.` |
| the server | its crates without `tests/`, the app as built, `server/msteams`, the lock file, the toolchain and the Dockerfile are the same | `**Project Owner:** nothing; the server did not change, so no update is needed.` |

A change to a test inside a crate's source counts as a change: the line then says `nothing` alone.

## The last step

Claude Code, Codex CLI and Grok Build read their marketplace file from `master`, and each file names its
package at one commit: the commit of the last published release (work items 424 and 543,
[ADR 0030](../../decisions/0030-pin-the-codex-cli-and-grok-build-packages-to-the-last-release-in-their-marketplace-files.md),
[ADR 0048](../../decisions/0048-pin-the-claude-code-plugin-to-the-last-release-in-its-marketplace-file.md)).
So a push changes nothing for their members, and neither do steps 1 to 5. Step 6's commit is what gives them
the release, and it comes after the publication because the package's bootstrap downloads the release's binary.
A Claude Code member gets it at their next update: Claude Code's own, after a session's first message, or
`/brigade:update`.

The step is its own script, `scripts/release-pin.sh`, and runs by itself as
`make release-pin version=<v> work_item=<n>`:

| What it finds | What it does |
| --- | --- |
| a version that is not the one `origin/master`'s `plugin/bin/VERSION` pins | refuses: the pin never goes back to an older release |
| `origin/master` names the tag's commit in the three files | says so and ends |
| the release is a draft, or not there yet | waits for it, 30 minutes at most |
| `release.yml`'s run on the tag's commit ended in anything but success | stops at once |
| `gh` cannot ask (logged out, no network) | asks again, and stops after five times in a row, with `gh`'s words |
| the release is published | writes the commit, then `make push`, unless the tree took another change meanwhile |
| the three files written and not committed, from a run whose chain failed | commits and pushes them |
| the commit made and not pushed, because origin refused it | `make pull`, then `git push` |

A stop in it, or a release whose step 6 never ran, leaves the release published and the members of the three
harnesses on the release before. `make release` ends with a line that says so, the package checks print
`behind:` and the two versions on every run without failing, the next `make release` prints the same line
when it starts, and `make release-pin` finishes it. Never write the commit by hand: the package checks refuse a
commit that is not a release tag's, and files that name two commits.

The pointer commit is an ordinary commit: `ci.yml` runs on it, it changes no release pin, and nothing in the
release workflows waits for it. Ask the other sessions to hold their pushes until it is on `master`, as for
step 4: its chain is the same, and origin can move under it.

## The directory of the released server

Every later build is held to what a released server left on a disk
([`server/testdata/stored/README.md`](../../../server/testdata/stored/README.md)). `ci.yml`'s job `server` asks for the directory of a release from the first
change on that puts work under `## [Unreleased]` after it. After 0.74.0 nobody had written it, and that first change was red. So whoever cuts the release brings it, as soon as the packages point
at the release:

```sh
work_item=<n> scripts/release-stored.sh <v>
```

It downloads the released server for the machine it runs on, holds its checksum, has it write the directory, adds the line to that README, runs the tests that read the directories, and pushes
through the usual chain. A release whose server did not change leaves none, and the script says so. It needs `cargo`, and a Mac with Apple's chip or Linux.

| It stops with | What to do |
| --- | --- |
| ``has the record `<kind>`, and nothing in the scenario makes one`` | add what makes one to `server/crates/brigade-server/tests/stored.rs`, take away the directory and its line, then run it again |
| `the released server did not write its directory` | something for the next release has landed since the tag, and the scenario asks for it: write it by hand from the tag's own tree, with its line, as that README says |
| `without its line`, or a line without its directory | a run was stopped in between: take away what is there of the two, then run it again |
| ``landed after <v>, and NEW_AFTER … says <version>`` | the change that brought the kind was written before this release and landed after its tag: write <v> beside the kind in `NEW_AFTER` in `server/crates/brigade-core/tests/stored.rs`, then run it again |
| `a test that reads the kept directories fails` | this build does not read what the release wrote: mend the build before anything else lands, then run it again. It goes on with the directory that is written |

## The two CI checks

`scripts/release-ci-check.sh <full sha>` reads the newest run of `ci.yml` on a commit and prints it:

```text
release-ci: ci.yml on <sha>: run <id> is in_progress; waiting for it to end (<url>)
release-ci: ci.yml on <sha>: success (run <id>, <url>)
```

| The run | What the release does |
| --- | --- |
| in progress | waits for it, in every case, then reads it |
| green: every job of `ci.yml`, `windows` too | goes on |
| red: any other conclusion | stops, and prints `release_over_ci=<the run's id>` |
| none: the commit has no run | stops, and prints `release_over_ci=missing:<the commit's sha>` |
| GitHub cannot be asked (`gh` missing, logged out, no network), five times in a row | stops; the override does not apply |

`release_over_ci` is the override, on the command line of the same `make release`: it is the owner's to allow,
and its value has to name what was found, one run or one commit, so it covers neither the other of the
release's two checks nor another release. The rule is in
[releasing.md](../../agent/repository/releasing.md) and the decision in
[ADR 0015](../../decisions/0015-stop-a-release-over-a-red-or-missing-ci-run-with-an-override.md).

A stop at the first check changes nothing. A stop at the second leaves the release commit pushed and no tag:
when its run is green (`gh run rerun <id> --failed` for a flake), or with the override, run the same command
again. Step 1 is then a no-op, steps 2 and 3 build again, step 4 says there is nothing to commit, and the
sequence goes on from the check.

### The workflow asks again

`release.yml` runs `scripts/ci/release-guard.sh <the tag's commit> <the tag>` before
it builds or publishes anything (work item 416,
[ADR 0028](../../decisions/0028-ask-the-ci-check-again-in-the-release-workflows-with-the-override-in-the-tags-message.md)):

1. The tag's commit is on `master`: `ci.yml` runs for a pull request too, so a commit that was never merged can
   have a green run of its own.
2. `ci.yml` is green on it, by `scripts/release-ci-check.sh`, waiting one minute for a run to appear and three
   for one in progress.
3. An override is read from the tag's message. `make release` writes the
   `release_over_ci` it was given into the message of the tag it makes, as a line of its own; the guard
   reads it from the tag on GitHub and the check takes it only where it names this commit's run or this commit.

For a release the scripts made, the run is green and has ended, and the guard costs four lookups. A tag pushed
by hand over a red or a missing run, or on a commit `master` does not hold, publishes nothing. When the guard
stops because a run had not ended in its three minutes, run the workflow's run again once it has
(`gh run rerun <id>`).

## Recovery

- If the release job fails and nothing in the tagged tree is at fault (a runner, GitHub, a run of `ci.yml` that
  had not ended), run the workflow's run again: `gh run rerun <id>`. If the tagged tree is at fault, fix it on
  `master` and release the next patch version: a release tag can be neither deleted nor moved, published or not
  (the ruleset `protect-release-tags`, read on 2026-11-23; this page said until then to delete a tag that was
  never published, which origin refuses).
- When step 4's push chain fails (a lint finding, a test), nothing was pushed and the pins are in your working tree. Put them back with `git restore .`, fix the
  fault on `master`, and run the same command again: it refuses a tree with changes.
- When the build before the tag is red (step 5), no tag was made. A fault of a runner: the same `make release` again builds once more. A fault in
  the tree: fix it on `master`, and the same command goes on from there, because the number is not spent.
- After a stop between the release commit and its tag, a rerun of `make release` has nothing to commit at step 4
  and goes on to the CI check and the tag (until work item 399 it died there, and step 5 was done by hand). Until
  the release is published keep every fix to non-Go files: a Go change makes `checksums-check`'s fresh build
  differ from the committed file.
- By hand the tag still follows the check: `scripts/release-ci-check.sh "$(git rev-parse HEAD)" && git tag -a v<v>
  -m v<v> && git push origin v<v>`. The workflow asks again, and over a red or a missing run a tag made this way
  publishes nothing: an override is the scripts' to write into the tag's message, on the owner's word.
- After a stop in step 6 the release is out: `make release-pin version=<v> work_item=<n>`, not `make release`,
  which refuses a version that is tagged ([The last step](#the-last-step)).
- `DRY_RUN=1 work_item=<n> scripts/release-prep.sh <v>` does steps 1 to 3 for real and prints 4 to 6. It asks
  the first CI check once, without waiting for a run in progress, and goes on whatever it says. On a branch
  other than `master` (`branch=<name>`) a dry run is all the script does: the workflow publishes nothing for a
  tag whose commit `master` does not hold, and the tag could not be removed.
- `make release-dry-run` is goreleaser's check and a local release without publishing.

## After

Both Claude Code personas on a developer's machine update like any member's; the `make plugin-dev` pointer is
unaffected. Comment the release's work item with the version and move it to Done; the next section takes it off the
lists with the others. When the changelog
names a migration or a gateway change, the Project Owners apply it
([Apply a release](../../project-owner/update/apply-a-release.md)).

A tree in which `make release` has not run carries the pre-release `0.0.0` and an empty checksums file, and its
plugin has nothing to download.

## Write the release on the board

A work item stays open in Done until a release of this repository takes it off the lists
([ADR 0046](../../decisions/0046-a-release-closes-the-done-work-items-it-carries.md)). The release to come
stands on the board already, with the landed work that waits for it
([ADR 0095](../../decisions/0095-keep-the-next-release-of-each-line-on-the-board.md)). It has no line: `plugin` and `server` are the lines of the
releases up to 0.73.0 and 0.19.0. Whoever cut a release does the
following, one command at a time. As soon as its tag is out:

```sh
brigade release Brigade                               # the one to come has `no` under OUT
brigade release rename Brigade <its number> <v>       # when this release took another number
brigade release add Brigade <next>                    # the next one: the next minor version; what lands now goes there
```

Once it is published:

```sh
brigade release show Brigade <v>                      # the work in it: each one's commits are in its tag
brigade work-item list --list done --tag brigade      # the work items in Done
brigade work-item release <n> Brigade <v>             # for each one that this release carries and is not in it
brigade release publish Brigade <v>                   # it is out: what it carried leaves the lists, with no close
brigade work-item close <n> done                      # for each one whose landing comment says that nothing ships
brigade roadmap --project Brigade                     # the roadmap items: read each one under `to settle`
scripts/release-board-notes.sh <v>                    # its notes, for the board's app: start it and leave it running
brigade release carried Brigade <v> <n>               # the release's own work item, once that is in Done
```

`make release` prints the step at its end (in `scripts/release-pin.sh`, which `make release-pin` also runs) and does not run it: which release carries a work item is read from its landing comment, and a
runner has no board. A `make release-pin` run again after the pin is already on `master` says so and ends without it.

- **The notes come last and by themselves** (work item 745, [ADR 0116](../../decisions/0116-keep-a-releases-notes-with-the-release-on-the-board.md)).
  Agents write the text of the release's page after it is out (`release-notes.yml`, some four minutes), and a runner has no board. So
  `scripts/release-board-notes.sh` waits for that run and then puts the page's text on the board, without its table of files and checksums; nothing waits
  for the script. A session starts it in the background. It ends in one of three ways:
  - `written: the notes of …`: the release's panel in the app shows them.
  - The run of `release-notes.yml` ended red, or never started: the release stands on the board without notes, and the page has the changelog's section still. Start the
    run as the script says, then the script.
  - The board refuses the text (`too_long`, `secret_shaped`): it stands without notes. Correct the page at GitHub, then run the script again.
  The command has to know `release notes`: with a plugin from before 0.74.0, `make build` and `BRIGADE=bin/brigade scripts/release-board-notes.sh <v>`.
- **The notes of a release from before 0.74.0** are written with the line it is on, `scripts/release-board-notes.sh 0.73.0 plugin` or `0.19.0 server`.
- **Which release has a commit** is said by `git tag --contains <commit> --sort=v:refname 'v*'`: the
  first tag printed, and with none the next release. No command holds the board's word against the tag, and `publish`
  writes down every finished work item in the release as carried.
- **To move a work item to another release**, put it into that one and take it out of this one, because the first does
  not do the second: `brigade work-item release <n> Brigade <next>`, then
  `brigade work-item release <n> Brigade <v> --not`.
- **A rename keeps the work that is in the release.** A second release added under the new number would leave that work
  in one that never comes out. When the number to be replaced has a tag (`git tag -l`), it came out and was never
  written here: rename nothing, add this release, move to it what the older tag does not have, and publish the older
  one with its day (`--published <day>`).
- **`publish` is refused (`unfinished`)** while a work item in the release is not done, or a roadmap item in it has not ended. Finish it, or ask the owner
  where it goes, and move it. `--unfinished <next>` moves every such work item at once.
- **A roadmap item in the release brings all the finished work under it**, also what landed after the tag or ships nothing
  ([ADR 0140](../../decisions/0140-take-the-work-under-a-roadmap-item-into-its-release.md)). `release show` prints that work under it: hold each against the tag before
  `publish`, and put one that the tag does not have into the next release.
- **A release that is out** takes a forgotten work item with `brigade release carried`, once that is in Done. One that
  it did not carry needs two commands: `brigade release carried Brigade <v> <n> --not`, and
  `brigade work-item release <n> Brigade <v> --not`. With the first alone it stays on the lists for good,
  also when another release has carried it.
- `publish` prints a line `in doubt:` for each requirement that the release may have changed. What is so is the
  owner's to say; a session passes the question on with what it checked, and marks nothing on its own reading.
- A work item of which a part waits on another repository's release goes into that release as well
  (`brigade work-item release <n> <project> <release>`): nothing else keeps it on the lists once this one is out, its
  tags least of all. While the board has no such release, keep it out of this one, and say so on the work item.
- Close a roadmap item of the project that stands under `to settle` once every work item under it has ended
  (`brigade work-item show <n>` prints how each stands). `brigade roadmap` counts a work item in Done as done, so its
  count with 0 on the lists is not the test: one under it may wait for a release.
- A pre-release writes nothing on the board. The standing work items 434, 435 and 436 are closed already and never
  reopened.
- Outside a release, closing is the owner's word.
