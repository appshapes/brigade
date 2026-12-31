# 0134. Let a session open and add files through the adapter, by path

- **Status:** Accepted
- **Date:** 2026-12-31
- **Supersedes:** none

## Context

From work item 782 on a server keeps files on the work items of a team's board (ADR 0132), and from 783 on a person in the app adds, opens and removes them. A session had no part in it: `brigade work-item show` did not name a file, and work whose
description says "see the picture" could not be done by the session that took it.

Both contracts a session goes through are frozen: the adapter protocol BAP/1 and the REST contract. BAP/1 said in 4.8 that it has no file transfer. An adapter answers on stdout with one JSON document, which is read whole, and a request to a server has at most 1 MiB, for which its reader has 15 seconds.

A file on a work item is also a way out of a machine and a way into a session. What a session adds, the whole team can read, people who only sign in among them. What it opens was written by anybody who may write on the board.

## Decision

- **Two adapter commands, `file push` and `file read`, under one capability, `board.files`.** Each is given a path. The adapter reads the file there, or writes it there, whole or not at all, with mode 0600; no byte of a file passes over stdin or stdout. Which work item has a file stays a change of the board, which the harness writes.
- **Two paths of the REST contract, `/v1/file/push` and `/v1/file/read`, with a file in pieces of 512 KiB.** They are section 3g, which a server may leave out. An upload is named by its caller, so a piece can be sent twice and an upload that broke off goes on.
- **A server gives out a file only while a work item has it**, judged at every piece, to a member's credential as to an account.
- **The trial holds for sessions too.** A team that has files not turned on is refused both, with `files_not_on`: otherwise a session could put on a work item what nobody in the team sees in the app.
- **A session adds a file without its user's word, within bounds that the harness holds**: a regular file whose real place is in the session's checkout or in a scratch folder of Claude Code's, with no symbolic link that leads out, and nothing readable in it that has a credential's form or is a private key. Brigade's own folders are no part of a checkout that has them in it. The bound is on the path: what a session can copy into its checkout it can add too. What was looked at is copied to a private folder first, and the adapter is given the copy, so that nothing can be exchanged in between.
- **A session opens a file outside every checkout**: `file get` writes it under Brigade's state directory, under the work item's number and a name cleaned to letters, digits, `.`, `-` and `_`, and prints the path. The number is there because a harness takes some files for its user's instructions by their names, such as `CLAUDE.md`, also below the folder it works in: no file keeps the bare name that a teammate gave it. It is deleted 7 days after it was last fetched. `file show` prints a text of up to 64 KB, with the marks and control characters taken out as from a comment. Brigade opens and runs none.
- **An installation's hour is its own**, 250 MB as an account's is.

## Alternatives considered

- **The bytes in the command's JSON, in base64.** Lost: a file of 25 MB would be read whole into the memory of three processes, and the 8 MiB that the board's commands may answer would have to be five times as large for all adapters.
- **An address with a key in it, from which the harness fetches the file itself.** Lost: the harness speaks to no backend but through its adapter, so the server's certificate, its address and its refusals would have to be known in two places, and such an address works for whoever sees it in a transcript.
- **Plain bytes in the body of a request, as the app gets them.** Lost: every answer of the contract is one JSON envelope, and every adapter and stand-in counts on it. Base64 costs a third more on the way.
- **Ask the user before a session adds a file.** Lost by the ruling of the session that leads this one: sessions that work unattended could then add none, and the bounds refuse what a user would refuse.
- **A file of the session's temporary folder, whatever it is.** Lost: every program's temporary files are there. Claude Code's scratch folders are known by their place, `claude…/…/scratchpad`, and no harness tells a command which one is its own; in other harnesses a session copies the file into its checkout.
- **Change only the names that a harness is known to read.** Lost: each harness has its own, on a Mac in any case of letters, and the next release of one can add another. In the first build a fetched `CLAUDE.md` was obeyed 4 of 4 times by a real session whose project was the home folder.
- **Take out of a photo where it was taken, as the app does.** Lost for now: that code runs in the browser, and a session seldom adds a photo. The command says that a file goes as it is.

## Evidence

2026-12-31, on a developer's machine. Case C-61 of the conformance suite holds the two commands through the bundled adapter against the stand-in server: a file of 1.3 MB there and back, by whom, and while a work item has it. On `brigade-server`, where a new team has the trial off, the case holds the refusal alone, and
`TestFilesOfTheBuiltServer` does the rest with the built programs: refused, turned on by the owner in the app, a file of 1.2 MB from one machine to another, removed and put back, and what a session may not add. The bounds have tests of their own, `TestOwnFile`, `TestName` and `TestNoFetchedFileIsAnInstruction`.

## Consequences

- An adapter of somebody else's needs nothing: without the capability the harness says that the team's backend keeps no files.
- A server older than 0.77.0 answers `not_found`, and the adapter says so. A plugin older than that has no command, and shows no file.
- Nothing in a picture, a PDF or an archive is looked through before a session sends it, and a scratch folder of another session of the same user's counts as well.
- A server without the app keeps no files, for sessions neither. We would look at it again when somebody runs one so and wants them, or when a harness tells its commands where the session's scratch folder is.
- A backend for S3 (work item 784) changes nothing in either contract.

## References

- Work item 785 and the roadmap item 780, its decisions `780 ebf94211`, `780 9b94d0a9` and `780 d1a2af46`; ADRs 0120 and 0132; [the plan](../../.context/plans/files-on-work-items.md).
- [BAP/1, 4.4.14](../protocol-v1.md#4414-the-files-of-work-items); [The REST backend, section 3g](../backend-rest-v1.md#3g-the-files-of-a-teams-work-items); [Security, section 23](../security.md#23-the-board-in-a-browser).
- `internal/adapters/rest/files.go`, `internal/harness/commands/workitem_files.go`, `server/crates/brigade-server/src/app/filed.rs`.
