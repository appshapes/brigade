# 0129. Let a team have several owners, all equal

- **Status:** Accepted
- **Date:** 2026-12-30
- **Supersedes:** none

## Context

A team had one owner, and the owner was one computer: the installation that made the team, took it in or was handed it. What waits for the owner, such as who somebody is or whether a Trello board is brought, waited while that one person was away, and the
way to share the place was to give it away. Somebody who only signs in in a browser could not have it at all.

ADR 0059 made people of a board's labels, and ADR 0060 let them sign in. So the server can say of a person what it could only say of a computer.

What it changes is a promise of `docs/security.md`: nobody but the owner and whoever runs the server could take the place from them, and what an account could do ended before the team's secret, its members and the team itself. The owner of the project was asked with the
designer's sheet before him, and answered "Yes, equal owners, in the app".

## Decision

- **An owner is a person of the board.** What they sign in with has the owner's place, and so has every installation that is theirs for certain. A label gives nobody the place. The installation that made the team owns it as before, also while nobody has said whose it is.
- **Owners are equal.** None is the first, and there is no further role. An owner makes another one and takes the place from another or from themselves, in the app on the page People and with `brigade team owner add|remove <person>`. The app and the command ask whoever does it first, and name what the person signs in with. The person is not asked, and whoever it is about and the other owners are told on Home.
- **A team keeps an owner who can act**, who is signed in or has a computer in the team: no word about who owns it, or about whose a computer is, and no sign-in leaves it without one. An owner who parts the computer that made the team stays one, and that computer is none. An owner can leave a team, as before, also as its last.
- **An owner is put out of the team in two steps.** Nobody removes or revokes an owner, and a revocation by version leaves out all of them. The ownership is taken away first. It rests on nobody's invitation.
- **What would make somebody an owner in passing wants a yes of its own**: a computer that is said to be an owner's, and two persons who are said to be one when either is an owner. The line says so, and a yes to the whole list leaves it out, but where the computer that owns the team is all that person has: nothing comes to anybody then, and it is what every move ends with. The page of a member's own link says it as well, before an owner says that the computer is theirs.
- **A computer that was put out, or left, and comes back** is its person's for certain, and has the place of an owner, once they sign in from it or an owner says so, where they can act without it. It may be in other hands. This holds for every member's, because its person can be made an owner later.
- **`team transfer` gives the place of whoever runs it**, and the others stay. **The operator's `--set-owner` names the only owner**, because it is the way back from a wrong one, and says who is none any more.
- **`team owner` is refused in a session**, as `transfer` and `revoke-member` are: a message that a session reads must not talk it into a second owner, which nobody would miss anything by.
- **A move to another server carries one owner**: whoever moves the team. `brigade team move` prints who the others were and the command for each. A team on Supabase, or in a folder, keeps one owner.

## Alternatives considered

- **Whoever made the team keeps it, whatever the others do.** Lost by the owner's word: the person who made a team is often the first to leave it, and two kinds of owner have to be explained to everybody.
- **Name owners by a command alone.** Lost by the owner's word: most of those who would be named, and many who would name them, never open a terminal.
- **Keep one owner and let them lend single rights.** Lost: each right would need its own word, page and refusal, and what waits today needs nearly all of them.
- **Write the owners into the board's files, so that they move with the team.** Lost: any member pushes files, so any member could write themselves in.
- **Require a second owner's yes to take the place from somebody.** Lost: a team of two could never put out the one who is gone or whose account is in other hands.

## Evidence

2026-12-30, on a developer's machine. The rules are held by the tests of `server/crates/brigade-core/tests/people/owners.rs`, by `any_order.rs` beside it, which does 60 drawn acts in each of 300 teams (8,000 were tried once), and by case C-60 of the conformance suite, through the bundled adapter against the server. The released server 0.75.0 starts on what this one leaves after a normal stop
(`crates/brigade-server/tests/stored.rs`), and knows one owner then: the installation in `created_by`.

## Consequences

- A team goes on when its owner is away or has left.
- An account that an owner signs in with is worth the whole team. Whoever gets into one can name another owner, and another owner or whoever runs the server has to notice.
- An owner can be put out by another owner, without being asked.
- What an owner alone does is answered by `is_owner_person` and `is_owner_installation` of the engine, and nothing else may compare with `created_by`. Where no installation owns the team by itself, `created_by` names one of an owner's for a server from before 0.76.0 and is no owner here.
- We would look at it again if teams asked for somebody who can do some of it, such as saying who is who, and not the rest.

## References

- Work item 773, its decision `773 2e0c66f2`; ADRs 0059, 0060 and 0096.
- `server/crates/brigade-core/src/owners.rs`; [BAP/1, 4.4.10 and 4.4.12](../protocol-v1.md#4412-the-people-of-a-board); [The REST backend, section 3e](../backend-rest-v1.md); [Security, sections 19 and 20](../security.md).
