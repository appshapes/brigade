# 0158. Refuse a member's word that a file is gone for good

- **Status:** Accepted
- **Date:** 2027-01-01
- **Supersedes:** none

## Context

A file that came from Jira and is gone there is marked here as gone for good, and nobody can put it back ([ADR 0155](0155-delete-a-file-that-is-gone-in-jira-and-do-not-offer-it-back.md)). The mark is a part of a board change, and every member's machine writes board changes. So somebody could write the mark by hand, and a file would be gone for everybody. The project's owner accepted that risk, with this check named as the next piece of work (`840 bc0ac0ed`).

No plugin writes the mark. But members do push real ones: a team that moves to another server brings its whole board by the pushes of its members, with the marks that the old server made.

The answer to a push names each change that the server does not take, with one of three reasons. The contract that lists them is frozen.

## Decision

- **The server refuses a pushed change that marks a file as gone for good while it has that file's bytes.** It deletes the bytes of a file when it makes the mark itself, so a mark on a file that is here is taken not to be its own. The other changes of the push are taken.
- **It takes such a change when it does not have the file.** That mark was made by the server the team came from, and nothing is lost by it. It does not matter who brings it, or when.
- **The reason is a fourth word, `not_yours`.** Both contracts say from now on that a reader takes a reason that it does not know as refused all the same.
- **Where nobody can tell so far, the change waits:** it is named in no list, and the member's plugin pushes it again. That is so
  - for any file that is not here while the team moves here, and after the move for one that is still on the server's list of what is to come. An owner's change does not wait for these, because an owner moves the team and has the old server's own marks;
  - while the server cannot look: a folder that cannot be read, a disk or a bucket that is not there, or files that the operator turned off after the server had some.
- **Nothing that goes wrong with such a change is the answer to the push.** The rest of it is on the board by then.
- **The id of a file that the server fetches from another tool has the files' mark in it.** That is a random value that the server has kept since 0.77.0, in `file-place.json` in its data directory and in the files' folder or bucket, to tell that the two belong together. Before, the id could be worked out from the team's id and the tool's number of the file, so somebody could have marked a file before it was here.

## Alternatives considered

- **Take the mark from members only until a team's move is done.** The server knows that only when an owner says it, and nothing makes them say it. A member who brings an old change after that would have been refused, though they did nothing wrong.
- **Keep who pushed a change beside it, and count the mark only from the server.** The board's own files would need a new form, and a real mark that came along in a move would count no more.
- **Sign the mark with the server's key.** No plugin could check it, and it would end with each move.
- **Say `path` or `not_json` as the reason.** Neither is true, and whoever reads the log would look in the wrong place.

## Evidence

- On the whole server, with a file that came from a made-up Jira: a mark by hand is refused alone, among other changes and in a change of 200 kB; the file can be put back after it was taken off; a mark on a file that is not here is taken (`brigade-server/tests/app.rs`, `a_file_of_a_space_comes_with_it_and_goes_with_it`).
- While a team moves, a member's mark on a file that is still to come waits, and after the move's end while it is on the list; it is refused once the file is here, and taken once the move has ended and the file cannot come (`nobody_says_of_a_file_that_it_is_gone_for_good_before_it_has_come`). A folder that cannot be read and a disk that is not there are tried too.
- A push with a mark goes through for a team that has files off, and a mark on a file that is on the disk waits while the operator has files off (`a_file_is_not_gone_for_good_because_files_are_off`). The review of the first version found both wrong.
- Nothing new is stored, so going back is free. A file that the server had fetched before this change kept its id and was not fetched again, neither by the changed server, nor by the released 0.78.0 on the same directory, nor by the changed one after that. Each time, the files opened. Whether a file is here is told by the tool's own number of it, never by our id.
- The same test of a refusal with a made-up word passes on the code of the releases 0.77.0 and 0.78.0 and on today's: the plugin writes the word to its log and goes on with the rest. Its watcher does not push the change again before its hourly check (`TestAReasonOfTomorrowIsARefusal`). Each `brigade work-item` command on that machine does, and prints the warning again, as with every refused change before this one.

## Consequences

Two machines can read `not_yours`: one whose change was written by hand, and one whose server was put back from an older copy, with files that it had marked and deleted since. There the files are here again, and the server marks those that it still follows anew at its next look.

While a move is open, which is 30 days unless an owner ends it or says otherwise, a real mark that a member has waits on that member's machine, and so it does as long as an owner does not finish bringing the files. Nothing of it is lost, and the file is not here in any case.

Whoever has the files' mark can work out the id of a file before it comes. They can read the server's data directory or its files already.

On a server that had files once and whose operator has them off, a real mark waits until they are on again, an owner's too. A `team move` to such a server stops there with its board copied in part, and goes on when it is run again after that. Where such a server has also lost `file-place.json` and its files are in a folder or a bucket of their own, it does not know that it had any, and takes the mark.

**What is left open:** after the move's end, a mark by hand on a file that is not here and not on the list is taken, though somebody could still have brought that file. There is no list where no owner asked what is lacking while the move was open, and it has no file that a work item named only later. The server cannot tell such a mark from one of the old server's.

Every member can still take a file off a work item by hand, as before, and anybody can put it back for 30 days.

A change by hand that names a file's id on another work item still keeps that file's bytes here after it is gone in Jira.

A server of a later version may add a reason without asking this question again.

## References

Work items 840 and 900, with the decision on the word (`900 19977fa8`, by the session that leads, under the owner's `Brigade b3e1850f`); [the contract, section 3d](../backend-rest-v1.md); [the protocol, 4.4.11](../protocol-v1.md); [Security, section 23](../security.md#23-the-board-in-a-browser).
