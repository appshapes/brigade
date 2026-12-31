# 0136. Bring a moved team's files by the fingerprint its board has

- **Status:** Accepted
- **Date:** 2026-12-31
- **Supersedes:** none

## Context

A team that moves to another server takes its board along on its members' machines: every machine has all of it, and the first session on the new server gives it there (ADR 0058). The files of the work items are not on those machines. They are on the server alone (ADR 0132), so after a move the board would name files that nobody can open, and once the old server is gone they would be lost.

A server that takes a file gives it an id of its own. The board of a moved team has the ids already, in changes that nobody can alter, and with each id the file's size and its fingerprint, a SHA-256.

## Decision

- **A server takes the bytes of a file that the board names, under the id that the board has**, when their fingerprint is the one that the board gives. Every work item that has the file has to give the same one. `/v1/file/push` and `file push` have an optional `file_id` for it.
- **No right is needed for that beside being an active member.** Whoever brings the bytes can bring only those that the board describes, so there is nothing to gain by it that a change written by hand does not give already. Who may open the file is asked as for every other.
- **The server says which files it lacks**, in `/v1/file/missing` and `file missing`. So nobody keeps a list of what was copied: a copy that broke off goes on where it was, from any machine.
- **`brigade team move` copies them, after the move is done and said to be done**, through the machine that it runs on, one at a time. What becomes of the files does not undo a move. The command says how many are left, why, and what brings them, which is always the same command once more.
- **Files that were removed are not copied**, and the command says so before it asks, with how many could still be put back.
- **Until a file is there, the app says that it is not on this server yet**, and shows it by itself once it is.
- **The hour's bound does not hold up a move**, for a list of files that is made once. When an owner of the team first asks the new server what it lacks, while the move is open there, the server writes down which files those are. An owner brings these without the hour's bound, and each is off the list when it is there. So is one that can never come, because it is too large or the old server has it no more: the command says which, to the owner and to the server. When the list is empty, that is over for good, and the command says so. The largest file, the team's room and the disk's bound hold as for everybody, and the hour's for every other file and every other member (the owner's decision on work item 787).

## Alternatives considered

- **From server to server, with no machine in between.** The new server would need a right on the old one, and the two may be in networks that do not reach each other. The machine that moves the team reaches both, because it has just moved it.
- **The files on every member's machine, as the board is.** Up to 5 GB on each, for something that happens once.
- **New ids on the new server.** Each work item would need a change that names the new id, and every text that a picture stands in too. A member who had not followed yet would go on naming the old ones.
- **The hour's bound for a move too.** A team with 3 GB of files would take 12 hours, with somebody who runs the command each hour, or an operator who raises the bound for everybody meanwhile.
- **No hour's bound for an owner at any time.** More than a move needs.
- **No hour's bound for as long as the move is open.** That is 30 days, in which every file that an owner names on the board would be free of it.
- **Taking bytes for an id without looking at the fingerprint.** Then any member could put another picture under a name that people trust.
- **The files before the move is recorded.** The new server judges each file by the board, which arrives with the move, and a team with much to copy would stand between two servers for as long as it takes.
- **An archive that the two operators hand over.** It would need both of them, and a team that moves needs no operator today.

## Evidence

- `TestAMovedTeamsFilesComeWithIt`, with two built servers: a copy that breaks off in the middle, the same command that goes on with what is left, and every file opened on the new server by a member who followed.
- `a_team_that_moves_brings_its_files_in_one_go` at the server: the list is made by an owner alone, once, nothing is added to it, and it is over when it is empty, also after a restart.
- `a_file_that_the_board_names_already_is_brought_after_it` at the server: another file under the id, an id that no work item has, and two work items that differ about a file are refused.
- `TestWhatAMoveReadsOfTheServerItLeaves`: the old server is given nothing that was written after the move, and while its board cannot be read the command does not say that every file is there.
- C-61 of the conformance suite holds an adapter to it.

## Consequences

The new server cannot tell a move from an owner who adds files: it knows that the asker owns the team there, that the board names the very file, that its bytes are the ones the board describes, and that it does not have it yet. An owner who wrote made-up files onto the board before the first copy could so fill the team's room at once and not in a day, one time. What another member's machine brings of the board after that is not on the list, and its files come within the hour's bound. The old server has to stay up until every member has followed and the command, run once more, says that every file is on the new one.

The id of a file that comes from another tool can be worked out beforehand by a member who knows the file there, so that member could bring other bytes under it, with a change that describes them, before the server fetches the file. Any member can write such a change without this too: what the board says of a file is a member's text.

Files are in trial, so an owner turns them on at the new server before they can be copied. The command says that too.

We look at this again when teams with many files move often, or when somebody has to move a team whose old server is gone.

## References

Work item 787 of roadmap item 780; the owner's decision `787 6a017260` on the hour's bound; ADRs 0058, 0132 and 0134; the plan, [`.context/plans/files-on-work-items.md`](../../.context/plans/files-on-work-items.md), section 8; [Move the team to a server](../team-admin/members/move-the-team.md#the-files-on-its-work-items); [The REST backend, section 3g](../backend-rest-v1.md#3g-the-files-of-a-teams-work-items).
