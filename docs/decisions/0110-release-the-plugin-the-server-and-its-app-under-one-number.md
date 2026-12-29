# 0110. Release the plugin, the server and its app under one number

- **Status:** Accepted
- **Date:** 2026-12-29
- **Supersedes:** 0015 in part, 0028 in part, 0095 in part

## Context

Brigade had two releases. The plugin's, with the `brigade` binary, went out under tags `v*` (the last is 0.73.0), and the server's, with the board's app inside it, under `server-v*` (the last is 0.19.0). Each had a
command, a workflow, a page on GitHub and a list of changes of its own.

Customers begin to run different versions of Brigade. What one of them runs was two numbers, and nothing said which plugin and which server belong together. On 2026-12-29 the owner decided: "One version, from the next
release", which is 0.74.0.

A release tag can be neither moved nor deleted. `ci.yml` builds the server for Linux on one architecture and builds no image, so a server that cannot be built for macOS or for ARM shows only after its tag is out. With one
tag, that would cost the plugin its number too.

## Decision

Brigade has one release. One number, one tag `v<version>` on one commit, one page with every file and one `checksums.txt`, and one list of changes, `CHANGELOG.md`.

- **Every release carries all of it**, also where one side is as it was. The changelog's opening lines then tell that side's readers that they need no update, and `make release` refuses when those lines and the code do not agree.
- **The server goes from 0.19.0 to 0.74.0.** Its tags and its own changelog end at 0.19.0 and stay as they are. No second tag is made for the old download address.
- **All or nothing.** `release.yml` builds everything first, in jobs that publish nothing and hold a token that only reads. Its last job publishes, and starts only when every file is there.
- **It is built once before the tag.** After the release commit's green CI, `make release` has GitHub run the same build on that commit. Only a green one is tagged, and nothing overrides a red one.
- **CI is asked as before** (ADR 0015 and ADR 0028), by one command and one workflow where there were two.
- **The board has one line of releases**, with no name, in place of `plugin` and `server`. What ADR 0095 says of keeping the next release there holds for it.

## Alternatives considered

- **To leave two releases, and write which belong together.** Lost: the owner's decision. A customer would still have two numbers to say.
- **One number on two tags,** so that `server-v0.74.0` exists too and old download addresses go on. Lost: two pages for one release, for as long as Brigade is released, to save an operator one change of a script.
- **To release only the side that changed,** and skip numbers on the other. Lost: "which server belongs to this plugin" would again need a table.
- **To publish each side as soon as it is built.** Lost: a server that fails leaves a release that is half there, under a tag that cannot be used again.
- **To build before the tag on the machine that releases.** Lost: it has one architecture and one system, and the server's files are built on four runners.

## Evidence

- The last thirteen runs of `server-release.yml` took 154 to 248 seconds and the plugin's `release.yml` 33 to 152 seconds, read from GitHub on 2026-12-29. The build before the tag adds about the first of these to a release.
- A server started on the directory that 0.19.0 left is a test of every build (`server/crates/brigade-server/tests/stored.rs`): the number is compared nowhere.
- `scripts/ci/release_one_test.go` runs the scripts against a stand-in for GitHub: a half that is missing, a build that is red or does not end, a tag that is not the tree's, a side that did not change.

## Consequences

- Whoever is asked "which Brigade" answers with one number.
- A script that downloads a server from `releases/download/server-v<version>` has to name `v<version>` from 0.74.0 on. The Project Owner's line of 0.74.0 says so, and so does the page on installing the server.
- A fix to the server alone gives every member a plugin release that changes nothing for them, and the other way round.
- The page on GitHub and the image's registry are two systems. A stop between them leaves an image with no page, and running the failed job again finishes it.
- A release waits about four minutes more, before its tag.
- Revisit when the two sides have to be released at different paces.

## References

Work item 740; the owner's decision `4583b62a` on the project Brigade; `docs/agent/repository/gates.md`; [Cut a release](../developer/release/cut-a-release.md).
