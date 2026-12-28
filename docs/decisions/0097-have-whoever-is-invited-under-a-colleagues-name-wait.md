# 0097. Have whoever is invited under a colleague's name wait for the owner, and let the owner say of a person that they are nobody else

- **Status:** Accepted; superseded in part by 0099
- **Date:** 2026-12-28
- **Supersedes:** 0091 in part (an invitation in a name that somebody was given is no longer refused); 0096 in part (whoever is invited in a colleague's name is marked, and the owner can say "somebody new" of a person with no installation)

## Context

Any member can invite somebody to the board under any name. Whoever opened such a link, and has no session, was a person shown by that name with no mark, even where a colleague goes by it. ADR 0096 marks
everybody who joins with a session under a colleague's name, and named this as what it does not cover. Only an invitation in a name that somebody was given was refused, with `name_taken`; and `brigade board invite`
refused the team's owner, who alone can list the people, any name that somebody goes by.

The owner decided on 2026-12-28 that such an invitation goes through and the person waits, marked. Then he must be able to answer. He could say "yes, it is them" by the line. He could not say "somebody new": `board part` takes an
installation, and somebody who was invited has none. The same was so of somebody who waited, came with the board from another server and never joined the new one.

## Decision

- **An invitation in a name that means somebody of the team already goes through, and whoever opens it waits for the owner's word**, as an installation that joins so does: the same mark for everybody, the same line for the owner, the same two answers.
  A name means somebody who has it as a label, whom the app shows by it (`bob` of `bob@example.com`), who was given it, who was called so before, or who was invited so. Case does not count.
- **Nobody is refused for the name.** A second Sam can be invited.
- **Whose invitation it is makes no difference**, the owner's included: a link lets in whoever opens it first, and its name is what its maker typed.
- **It is judged when the link is opened**, against who is there then.
- **Whoever makes the invitation is told**: the answer of `board invite` has `"waits": true` when the name means somebody at that moment. The command and the app say so in words.
- **`board part` takes a person as well as an installation**, `person_id` in place of `principal_ref`, the team's owner alone. The person is somebody of their own from then on: they keep their id, all they did and every installation of theirs, and wait no more. The server remembers that the owner said so, and
  asks nobody again when a first installation of theirs comes. Of somebody who does not wait it changes nothing. Somebody who turned out to be another is not parted again.
- **They wait until the owner has spoken, also when the name is that colleague's no more.** The server keeps whom the owner was asked about. A name that somebody had stays theirs in this, and a team that moves to another server brings it along in the files its people had. Of somebody whom the new server knows by itself already, such as the owner, no file says a former name, because any member can write one; and a name that only a file says marks whoever is invited by it, and is refused to nobody.
- **They take no name from the colleague**, who can change the way it is written, give it up and have it again, while the owner has not spoken.
- **Somebody invited in a colleague's name who signs in from that colleague's own machine is asked about once**, as whether the two are one, and is not marked.
- **The two frozen contracts gain two optional members**: `person_id` in what `board part` takes (4.4.12), where exactly one of the two is given, and `waits` in the result of `board invite` (4.4.13). `principal_ref` in the result of `board part` is there where it was asked with. Nothing that was there changes.

## Alternatives considered

- **Leave it, since the owner sees on People who invited whom.** Turned down by the owner: a reader of the board sees a colleague's name.
- **Refuse such an invitation.** Turned down by the owner: it would also turn away a second Sam.
- **No `waits` in the answer, and one general sentence at every invitation.** Lost: it is said to everybody, whether or not it is so, and is soon read by nobody.
- **Let the owner's own invitation stand for his word.** Lost: the link can be passed on, and he may have meant the colleague, whom `--person` lets in as who they are.
- **A verb of its own for a person.** Lost: `part` is what the owner knows for "that is somebody else".

## Evidence

- A server from before this answers a `board part` with a person `invalid_input` naming `principal_ref`, and the command then says that the server is older. A plugin from before this ignores `waits` in the answer of `board invite`.
- A reader from before this shows such a person as anybody who waits: the person's file has `"waits": true`, which ADR 0096 added.

## Consequences

- By `waits` a member learns whether a name is somebody's in the team, or was. They learn as much today: `name me` refuses such a name, the board shows its names to everybody who reads it, and until now an invitation in a given name was refused.
- Whoever was let in under a colleague's name before a server had this has no mark. The first installation that comes to them asks the owner, as before.
- The other way round stays as it was: whoever joins with a session under a name that a colleague was only invited by, or was given once and has no more, is a person of their own with that name and no mark; and an installation that waits under a given name is a person of its own once the colleague has another. Only a label, or a name that is given now, says whose an installation can be (ADR 0091). `docs/security.md` says so.
- Two people invited under one name: the first who opens a link has the name, and the second waits.
- Every line that says one person is another now has a "no" in the app, those of a sign-in and of a board that moved in too.

## References

- Work item 707 and its decisions `707 83db4e22`, `707 dd299643` and, of the field in the answer of `board invite`, `707 0328e002`; work item 692.
- ADRs 0059, 0060, 0062, 0091 and 0096.
- `server/crates/brigade-core/src/people.rs`, `server/crates/brigade-core/src/access.rs`, `internal/protocol/people.go`, `internal/harness/commands/board.go`.
