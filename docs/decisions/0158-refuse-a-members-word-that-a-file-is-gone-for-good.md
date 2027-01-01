# 0158. Refuse a member's word that a file is gone for good

- **Status:** Accepted
- **Date:** 2027-01-01
- **Supersedes:** none

## Context

A file that came from Jira and is gone there is marked here as gone for good, and nobody can put it back ([ADR 0155](0155-delete-a-file-that-is-gone-in-jira-and-do-not-offer-it-back.md)). The mark is a part of a board change, and every member's machine writes board changes. So somebody could write the mark by hand, and a file would be gone for everybody. The project's owner accepted that risk, with this check named as the next piece of work (`840 bc0ac0ed`).

No plugin writes the mark. But members do push real ones: a team that moves to another server brings its whole board by the pushes of its members, with the marks that the old server made.

The answer to a push names each change that the server does not take, with one of three reasons. The contract that lists them is frozen.

## Decision

- **The server refuses a pushed change that marks a file as gone for good while it has that file's bytes.** It deletes the bytes of a file when it makes the mark itself, so a mark on a file that is here is not its own. The other changes of the push are taken.
- **It takes such a change when it does not have the file.** That mark was made by the server the team came from, and nothing is lost by it. It does not matter who brings it, or when.
- **The reason is a fourth word, `not_yours`.** Both contracts say from now on that a reader takes a reason that it does not know as refused all the same.
- **When the server cannot tell whether it has the file, it names the change in no list,** and the member's plugin pushes it again.

## Alternatives considered

- **Take the mark from members only until a team's move is done.** The server knows that only when an owner says it, and nothing makes them say it. A member who brings an old change after that would have been refused, though they did nothing wrong.
- **Keep who pushed a change beside it, and count the mark only from the server.** The board's own files would need a new form, and a real mark that came along in a move would count no more.
- **Sign the mark with the server's key.** No plugin could check it, and it would end with each move.
- **Say `path` or `not_json` as the reason.** Neither is true, and whoever reads the log would look in the wrong place.

## Evidence

- On the whole server, with a file that came from a made-up Jira: a mark by hand is refused alone, among other changes and in a change of 200 kB; the file can be put back after it was taken off; a mark on a file that is not here is taken (`brigade-server/tests/app.rs`, `a_file_of_a_space_comes_with_it_and_goes_with_it`).
- The same test of a refusal with a made-up word passes on the code of the releases 0.77.0 and 0.78.0 and on today's: the plugin writes the word to its log, goes on with the rest, and does not push the change again before its hourly check (`TestAReasonOfTomorrowIsARefusal`).

## Consequences

Only a machine whose change was written by hand ever reads `not_yours`. Every member can still take a file off a work item by hand, as before, and anybody can put it back for 30 days.

A change by hand that names a file's id on another work item still keeps that file's bytes here after it is gone in Jira.

A server of a later version may add a reason without asking this question again.

## References

Work items 840 and 900, with the decision on the word (`900 19977fa8`, by the session that leads, under the owner's `Brigade b3e1850f`); [the contract, section 3d](../backend-rest-v1.md); [the protocol, 4.4.11](../protocol-v1.md); [Security, section 23](../security.md#23-the-board-in-a-browser).
