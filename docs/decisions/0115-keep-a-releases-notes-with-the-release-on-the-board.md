# 0115. Keep a release's notes with the release on the board

- **Status:** Accepted
- **Date:** 2026-12-29
- **Supersedes:** none

## Context

A release on the board had a name, the day it came out and the work it carried. What changed for whoever uses the product stood
elsewhere, for Brigade on a page at GitHub, which somebody who reads the board in a browser does not know of. The owner wants to press a
release on a project's page and read there what it brought (work item 742 drew it, 745 builds it).

A project's page has every release of the project. Brigade's own notes since 0.67.0 have up to 7,600 bytes a release, and a project may have hundreds. A
server and its members' plugins are updated at different times, and a server from 0.11.0 on is promised to work with every later plugin
([ADR 0112](0112-test-each-change-with-the-last-release-on-the-other-side.md)). The page at GitHub is written by agents after
the release is out, on a runner, which has no board.

## Decision

- **A release keeps its notes itself**: `notes`, a text in Markdown of up to 65,536 characters, in the release's own change files. It is a text like
  the opening text of a project: a change says which version it was written over, and of two that were written at once both are kept.
- **A project's page says only that a release has notes.** What they say is asked for one release at a time. `brigade release <project> --json` does the same.
- **They are written with the command and read in the app**, as everything of a release is: `brigade release notes` takes them on stdin, `release publish
  --notes-file` with the publishing, and `release show` prints them. The app says when two texts stand there, and settles nothing.
- **Brigade's own notes come from the release's page at GitHub**, without its table of files and checksums. The session that cut the release runs
  `scripts/release-board-notes.sh`, which waits until the workflow has written the page. The publishing on the board does not wait for it.

## Alternatives considered

- **A link to the page at GitHub.** It leads away from the board, a private repository's page opens for few of a team's people, and a product
  need not have such a page.
- **The notes in the project's page.** With 200 releases like ours the page would carry about a megabyte that nobody opened.
- **A kind of file of its own beside the releases.** It would keep a release small in the log. But an older server refuses a file in a
  directory that it does not know, so the notes of a team on such a server would reach nobody.
- **The workflow writes the board.** It needs a member's credential on a runner of a public repository, for the board of the whole team.
- **The changelog's section in place of the page.** It is there at once and needs no wait. It is written with the work, for who works on Brigade
  too; the page is the text that a reviewer held to what shipped, and the one that everybody else reads.
- **Writing them in the app.** Nothing else of a release is written there, and the notes come out of the work that made the release, which a session does.

## Evidence

On 2026-12-29 the pages of all 122 published releases passed the board's checks for length and for a credential's shape, whole and without their files; the
longest has 15,197 bytes. The 16 that the board has as out went through the script and the command onto a made-up board, and each line came
back as it was written. The released plugin 0.73.0 showed, renamed and published a release with notes, which it does not know, and the notes stood
afterwards. This commit's plugin sent notes from one machine to another over the released servers 0.19.0 and 0.11.1.

## Consequences

Somebody with no session reads what a release brought. A plugin or a server from before this shows the release without notes, and hands them on as they came, so they are
there once it is updated. A change that publishes a release with its notes can be 860 KB at the caps, under the megabyte that a change may have. Whoever changes the heading
of the files on our release page, or the name of the workflow's runs, changes the script: `scripts/ci/release_board_notes_test.go` holds the
two together. The notes of our releases before this one are written with the same script.

## References

Work items 745, 742, 744 and 746; `internal/harness/workitem/releases.go`; `server/crates/brigade-board/src/releases.rs`; the pages
[Keep a project's page](../team-member/use/projects.md#keep-its-releases) and [Cut a release](../developer/release/cut-a-release.md#write-the-release-on-the-board).
