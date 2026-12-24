# 0059. Give a person an id, and let the server, not the board, hold who is who

- **Status:** Accepted; superseded in part by 0062
- **Date:** 2026-12-24
- **Supersedes:** none

## Context

A change of the Brigade Board names its writer and its assignee by a label, which is what a member typed when they joined. A member can join again under another label, and then none of their work is theirs. Two members can type the same one, and then each one's work is both's. A team's leaders are to open the board in a browser (roadmap item 580). They have no installation and no label, and a browser that lets somebody in has to know who it lets in.

The board is a folder on every member's machine, and any of them can write any file into it. Its files are claims, for display ([ADR 0058](0058-keep-every-teams-board-on-its-brigade-server-with-no-switch.md)). A Brigade server knows more: which credential, and so which installation, each request came with.

## Decision

A person of a team has an id that never changes. The server makes it, and holds which installation is which person. The board carries the ids, the names and the labels, for display alone.

1. **The server makes the persons with the first push of a team's board**: one for each different label of its members, those who left included, and of the board's changes. Such a person's id is made from the team's reference and the label, so another server makes the same one. Every other id is random. A team whose board is not on a server has no persons and is asked nothing.
2. **Each person is a file of the board**, `people/<id>/`, written by the server, with the name and the labels. A change carries the ids beside the labels, `by_id` and `assignee_id`, and an older reader goes by the labels. No old file is changed. A change with a label alone is read as a person's when that person alone went by the label at its time. Else it shows its label, and a filter by anyone it may mean finds it.
3. **A label never gives anyone a person's past, but once.** When the persons are made, a label ties the installations that have it, unless a member who left had it too. From then on it ties only an installation whose label nobody has or ever had. Any other waits for the team's owner, and until then writes its label alone.
4. **A team that moved in is settled by its owner.** A label ties nobody there until the owner has said so, because who arrives first says nothing. A team that a server kept before it knew people counts as one that moved in: the server cannot tell.
5. **No file changes a tie**, nor the name or the labels of a person who has one, and the server writes its own word over a file that says otherwise. While a team is moving in, the persons its files name are taken over as names. That one of them turned out to be another is shown to the owner as a line, and is a claim until the owner confirms it. The owner alone changes one, with `brigade board confirm`, `join` and `part`, and `brigade board people` shows what waits. A line that could mean two persons is never confirmed with the whole list.
6. **`confirm` and `join` refuse inside a session**, as `team transfer` does. `people` and `part` run there.

## Alternatives considered

- **Go on with the label.** It costs nothing until two people have one, or somebody signs in. A sign-in that goes by a label lets in whoever typed it.
- **Take the installation's reference as the person's id.** It exists already. One person has several, a reset or a new machine makes another, and none of them goes along when the team moves.
- **Let the members' files say who is who.** Every machine would have it without a request. Any member could then say that they are somebody else, and be let in as them.
- **Tie an installation by its label whenever it joins.** Most members would never wait. Whoever took a label that somebody gave up would get that person's work and, with the app, their account.
- **Have the owner confirm everyone.** No gap would be left. In a team that was created on the server and in which nobody shares a label, that is work for nothing.
- **Let all four commands run in a session.** The owner of a team lives in sessions, and Brigade is open where it can be. But a member can take the owner's label, which puts a line for them beside the owner's person, and one message that talks the owner's session into confirming that line gives them the owner's place in the app. `part` ends a tie and takes no account back, and `join` cannot be undone. This part of the decision is the advisor session's of 2026-12-24, made while the owner was away and after the pattern of `team transfer`. The other way is one line in `internal/harness/commands/board.go`.

## Evidence

`server/crates/brigade-core/tests/people.rs` holds each rule on the engine: a label changed, given up or left behind, two members with none, what a label did before its installation joined, a team that moves in with its members in any order, a team moved between two servers, and files that try to change a tie, a name or whom a person is. The board's test cases hold that Go and Rust read persons alike. `internal/harness/e2e/rest_people_test.go` runs two members under one label with the real binaries and the real server. None was measured with a team of people: no release has carried it.

## Consequences

- One gap is left: a member who already had somebody's label when the persons were made is taken for that person until the owner parts them.
- The owner of a team that moved in, or that was on a server before, has one list to confirm.
- A session that runs while its member is tied writes its label alone until it ends.
- After a move, two persons that the owner had joined at the old server are two again until the owner confirms the line that says they are one. A forged claim of that kind leaves a line that stays; it does nothing.
- After a move the owner waits like anybody else when the arriving files give the owner's person a second label or another name, a legitimate one included.
- A team has at most 1,000 persons, at most half of them made for what only the board knows. Over that a label of the board makes nobody, and somebody who joins with it later is not told that others had it.
- **A forged file can still change what the board shows**, as a forged change of a work item can: one with the highest number a file can have, 999,999,999, is the last word about that person's name for good, because the server has no number after it. The tie, and so the id a session writes and whom a sign-in lets in, stays right.
- A server restored from an older copy takes no person from the files that come back, and writes over them what it knows: an installation that was parted since waits again, and is parted again.
- When somebody joins with a person's label and leaves again unconfirmed, what a session without an id writes under that label stays nobody's in particular.
- A label of the past that no member has stays a person nobody is. That is right for somebody who left before the board came.
- We would revisit the refusal inside a session when the app shows the list, which is then the owner's ordinary way.

## References

- Work item 585, with the advisor session's two comments of 2026-12-24, and the owner's rulings on roadmap item 580.
- `.context/plans/brigade-board-web-app.md`, section 4; [the contract](../backend-rest-v1.md), section 3e; [the protocol](../protocol-v1.md), section 4.4.12.
- [Say who is who on the board](../team-admin/members/people.md); [Security, section 19](../security.md#19-the-board-and-its-work-items).
