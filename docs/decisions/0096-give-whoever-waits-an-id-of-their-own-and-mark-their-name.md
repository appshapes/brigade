# 0096. Give whoever waits for the owner an id of their own, and mark their name as not confirmed

- **Status:** Accepted; superseded in part by 0097
- **Date:** 2026-12-27
- **Supersedes:** nothing

## Context

Somebody who joins a team with a label that is a colleague's, or that reads as a colleague's given name, waits until the team's owner says who they are (ADR 0059).
They can write meanwhile, and the board showed what they wrote under the label they typed. So a line of theirs and a line of the colleague's read alike in "decided by",
in a work item's story and in the app; only the colour of the face differed. ADR 0091 said so and left it.

What they write carries the label and no person's id. So a second thing was missing: once the owner has said "somebody new", nothing told those lines from what the colleague
wrote with an older plugin, and a mark on them could never have gone.

## Decision

- **Wherever the board says who wrote, decided or marked something, or who was asked, a name that is no person's of the board has `(name not confirmed)` after it**, in the app and in the
  commands, for everybody. In the app the face is a dashed ring without a colour. An assignee and what a work item waits for have none: nobody's word stands there. A board without people,
  on Supabase, in a folder or before its first push to a server, has none and prints what it did.
- **The server gives each installation that waits an id to wait with.** It is random, has a person's form, is told to that installation alone as `waiting_id` in the answer to a session's registration,
  never beside `person_id`, and stays the same until the owner has spoken.
- **A session writes it as `waiting_id` in every change, in a member of its own** beside the label, and as `given_by_waiting_id` where the writer says that a decision is their own.
- **Once the owner has spoken, the id leads to a person.** Somebody new gets that very id as theirs. For anybody else the server writes a person's file under it that says `into` whom it leads.
  Then all that was written while waiting is that person's, on every reader, with no mark.
- **Signing in to the app while waiting does not end it**, with an account that is nobody's yet. ADR 0060 makes such a member a person at once, with the label they typed, so that they can be let in. That person's file now says `"waits": true`, and their name has the mark until the owner says that they are the one
  the label names, or somebody new. The owner had no way to say the second: `board part` of the installation, and `No, two people` in the app, now say it and leave them the person they are, with every installation of theirs. The same holds of whoever
  ties their installation to an account that was invited in the colleague's name. With an account that is somebody's already they are that person, and are shown as them. It ends with the owner's word on that person, and with no word about another.
- **A member who takes a label that a colleague goes by, or went by, is still shown by the one they had**, unless the board showed them by it before and without the mark, so that whoever changes their label can change it back. ADR 0091 held this for given names alone. Else whoever waits could join again under a free label, and then again under the colleague's.
- **No file of a member's makes the id lead anywhere.** Everybody reads it in the changes, so a member could write a person's file under it. The server writes one of its own after such a file, which says that they wait. It cannot after a file with the highest number there is, which is so of every person's file.
- **What the app makes of an address counts as a label.** It shows `bob@example.com` as "bob", so whoever joins as `bob` waits for the owner, a member who is known is not shown by it, and it is `name_taken` for somebody else. Of two who have such an address the team's owner can give it to one: anybody can take a label, so nobody says it of themselves.
- **Whoever turned out to be one who waits, waits as they do**, and their file says so: another server reads the two apart until its owner has spoken, and would show the one without the mark.
- **Until it leads to somebody, a change that carries one is nobody's**, though one person alone may have the label. A team can move to another server before the owner has spoken, and there the label alone would name the colleague.
- **A team that has moved in keeps the mark until its owner has confirmed who is who.** The owner is told so on Home and on the page People, with the one act that ends it. Everybody else who has seen the mark finds on People what it means.
- **A given name is compared with the labels of everybody who turned out to be a person too**, when it is given and when two persons are joined: ADR 0091 compared it with the labels of the one that stays.
- **The two frozen contracts gain one optional member**, `waiting_id`, in the result of `session register` (4.4.2) and in the answer of `/v1/session/register`. A person's file on the board gains `waits`, which an older reader ignores. Nothing that was there changes.

## Alternatives considered

- **The installation's id on each change, and in a person's file which installations are theirs.** Lost: `docs/security.md` keeps for the owner alone which installation is which person, and every teammate reads a person's file.
- **The waiting id in `by_id`, where a person's id stands.** Lost: plugin 0.69.0 compares ids before labels, so an answer from a member's second machine that waits would have left the question open for each teammate on it until the owner had spoken.
- **Give a person who was parted every line with the bare label from the time they waited.** Lost: a colleague's line from an older plugin would read as theirs.
- **Leave the mark on those lines for good.** Lost: "not confirmed" would be untrue once the owner has spoken.
- **No mark while a team is still moving in**, with the server writing into the board that it is. Lost: it hides somebody who takes a colleague's label just then, and the design lane found the mark quiet enough with every name marked.
- **A pill, or the words "not confirmed" alone.** Lost with the design lane: the pill looks like a tag or a button, and the two words read as said of the decision.

## Evidence

- Plugin 0.69.0 and the app of server 0.15.0, the published binaries, read a board with such lines on 2026-12-27: before the owner spoke, after "somebody new", after a confirmation and after a sign-in from that installation. Both read every line. Before the owner
  spoke they showed the label as they always did.
- One thing they do not have: the app of server 0.15.0, on a board that moved there before the owner spoke, shows such a line as the colleague's, by the label. It does so today with a line that has no id.
- Go and Rust read 1,500 random boards alike at each of four seeds, and a held case, `people-waiting.json`.
- Server 0.15.0 starts on this server's data directory after a normal stop. After a kill it does not, until this server was started and stopped once.

## Consequences

- By the id a reader can tell that several changes came from one member who waits, and afterwards whose they are. The id alone does not say which installation that is.
- What a plugin from before this wrote while its member waited carries no id. It has the mark, and keeps it where the owner said that they are somebody new.
- What somebody wrote while they waited on a server that the team left before the owner spoke keeps the mark on the next one: its id leads nowhere there.
- Each installation that waited and was then tied to a person with another id leaves a person's file that says `into` whom. It counts towards the 1,000 persons of a team; where there is no room it is not written, and those lines keep the mark.
- When such a team moves to another server, each of those files is a line for its owner, confirmed by itself, because a file that says one person is another never counts without that (ADR 0059). Until then those lines read as a second person of the same name, with the mark only where the person had it on the server before.
- Whoever signed in while they waited on a server from before this has no mark, though a line waits for them: a server cannot tell them for certain from a person of whom a board's file or a second machine says such a thing, and a member could have had the owner marked by it. `board part` settles them all the same.
- Somebody who waited, came with the board to another server and never joins there has no installation to part. The owner can say that they are the colleague, or leave the mark.
- Somebody whom a member invites in a colleague's name, and who has no session, is a person with that name and no mark, as before. The owner sees who invited them.
- The mark says what the board knows of a name. It is no proof that a line without it is genuine: any member's machine can still write any change (`docs/security.md`, section 19).
- `pageFormat` of `brigade work-item page` goes from 8 to 9, because the page says something else of the same board.

## References

- Work item 692, its decision `692 66cfd609` and the design lane's words on it; work items 585 and 674.
- ADRs 0055, 0059, 0062 and 0091.
- `server/crates/brigade-core/src/people.rs`, `server/crates/brigade-board/src/people.rs`, `internal/harness/workitem/people.go`, `server/app/src/core/called.ts`.
