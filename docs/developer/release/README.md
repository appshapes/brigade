# Release

The current release is the one `plugin/bin/VERSION` pins. A release is one command on a clean `master`, verified
and published by the workflow the tag triggers. What comes before and after it, and which steps wait for the owner's
word, is in [Releasing](../../agent/repository/releasing.md).

## If you want to

| If you want to | Go to |
| --- | --- |
| cut a release | [Cut a release](#cut-a-release) |
| know how the release-notes email is made and sent | [Send the release notes](#send-the-release-notes) |
| take a release to our own server | [Update our own server](#update-our-own-server) |

## Cut a release

1. Write the `## [<v>] — <date>` section of `CHANGELOG.md`, which opens with who must act, and read each
   harness's status in `docs/harnesses.json` against the evidence since the last release; `make docs-check` must pass.
2. `make release version=<v> work_item=<n>`: reads `ci.yml`'s run on `master`'s head, pins the five packages and the Muse catalog's digest, builds reproducibly, commits `<n>: Release <v>`, waits for that commit's run, tags `v<v>`, pushes. Over a red or missing run it stops.
3. `release.yml` guards, builds, verifies against the committed checksums, publishes, dispatches the notes.
4. `make release` waits for that publication, then commits `<n>: Point the Claude Code, Codex CLI and Grok Build packages at <v>`:
   their members get a release with this commit. After a stop there: `make release-pin version=<v> work_item=<n>`.
5. On the board: the next release as soon as the tag is out, `brigade release add Brigade <next>`; then
   `brigade release publish Brigade <v>`, close the work items in Done that ship nothing, and leave
   `scripts/release-board-notes.sh <v>` running: it brings the release's notes to the board when they are written.

Details: [Cut a release](cut-a-release.md).

## Send the release notes

1. `send-release-notes.yml` emails the releases published since the last email, weekly, to a list kept in a secret.
2. A change a reader needs to see gets one picture, made before the release by `make email-picture`.

Details: [Send the release notes](release-notes.md).

## Update our own server

1. `scripts/server-update.sh check <v>`: what runs there, whether the release is out, and what it says of going back.
2. `scripts/server-update.sh update <v> <place> <decision>`, the decision being the owner's word for that version. It
   copies the data first, and goes back by itself when the new version does not answer.
3. A team on a hosted Supabase project: [Apply a release](../../project-owner/update/apply-a-release.md).

Details: [Update it with the script](../../project-owner/server/keep-the-server.md#update-it-with-the-script).
