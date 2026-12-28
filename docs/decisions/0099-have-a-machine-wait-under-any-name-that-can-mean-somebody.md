# 0099. Have a machine that joins wait under any name that can mean somebody, until the owner has spoken

- **Status:** Accepted
- **Date:** 2026-12-28
- **Supersedes:** 0091 in part (whoever waits under a given name that is taken back is no person of their own by that); 0097 in part (a machine that joins under the name of somebody who was only invited, or under a name from before, waits)

## Context

Whoever joins the team under a colleague's label waits for the owner, marked "name not confirmed" (ADR 0096), and so does whoever is invited to the board under a name that a colleague goes by or did (ADR 0097).
One side was left open, and ADR 0097 named it. Max is invited, opens the board in a browser and has no session. A machine that joins and calls its user "max" became a second person shown as "max", with no mark and no question to the owner.
An honest Max who installed Brigade later was on the board twice. The same was so of a name that a colleague was given once and gave up.

The mark could also end without the owner. A machine that waited under a given name became a person of its own, unmarked, when the colleague took another name or the owner took theirs back (ADR 0091). What it had written then read as that name's.

The owner decided on 2026-12-28, of whoever waits, that only his word ends the mark (decision `692 5e873916`), and of an invitation that a name that means somebody is marked (decision `707 83db4e22`).
This is the same promise from the other side. The leading session ruled it so under the owner's word for that night.

## Decision

- **An installation that joins waits when its label can mean somebody of the team**: whoever has it as a label, is shown by it, was given it, had it before, or was invited by it. It is the rule of ADR 0097, for a machine. Case does not count.
- **The owner is asked about each of those**, with the two answers that every such line has. After a yes the machine is that person's, and there is no second one. After "somebody new" it is a person of its own, with what it wrote while it waited.
- **Nothing is attached by a name.** As in ADR 0091, a name does not say whose a machine is: the machine is nobody's until the owner has spoken, and a confirmation of the whole list never takes a line that rests on a name alone.
- **Only the owner's word about that machine ends its waiting.** It goes on when the name is given up, taken back, changed by the owner or left behind by a join. Nor is a name forgotten among the 32 former ones that are kept while a machine waits with it.
- **The line says so when the name is one from before**: the app and `brigade board people` add "who had that name before", because the owner no longer reads it anywhere else.
- **The owner's own installation waits for no name.**
- **A label that only changes on the board carry makes no person** while it can mean somebody. Such a change reads as not confirmed.
- **A member who takes such a name as their label later is shown by the one before**, as with a colleague's label.

**How a name becomes free again.** A name that somebody gave up can mean them for as long as it is among their former names. So an honest newcomer with that name waits, once, whenever the other had it. The owner frees it for them with one answer, `No, somebody new` or `brigade board part <installation>`:
the newcomer then has the name as their label, and nothing more is asked about that machine.

## Alternatives considered

- **Leave it, and say so in `docs/security.md`.** Lost: the board would mark somebody invited as Max beside a member called max, and not a member who calls themselves max beside the Max who was invited.
- **Tie the machine to the person who was invited by that name.** Lost: anybody who has the join secret can choose a label, so it would hand them that person's place.
- **Ask only about names somebody has now.** Lost: a stranger who waits would lose the mark by a colleague's change of name, with nobody asked.
- **Let a name go free after some time.** Lost: the owner would have to know the time to read the board, and one answer does the same.

## Evidence

- On the server of `0177f597` and on the published 0.16.0: a machine that waited as `robin` was a person of its own the moment the colleague gave "Robin" up, with no mark and no line, and the colleague could not have the name back.
- No request, answer or field changes. A plugin or an app from before this shows such a machine as it shows any that waits, and prints its line without the words about the name from before. A server from before this goes on as it did.

## Consequences

- Teams see more lines than before: one for each machine that joins with the name of somebody who was invited, and one for each person whom a name can mean.
- Somebody who was invited and installs Brigade later is one person on the board after one answer.
- Machines that joined under such a name on a server from before this are persons already, and stay so. The owner can join them or leave them.
- An invitation that nobody has opened yet names nobody. A machine that joins under that name first is a person, and then whoever opens the invitation is the one who waits (ADR 0097).
- The test `a_name_that_is_given_is_no_label` keeps its rule, and its last part, which had a wait end when a name was taken back, says the opposite now.

## References

- Work item 712; work items 692 and 707 and their decisions `692 5e873916` and `707 83db4e22`.
- ADRs 0059, 0091, 0096 and 0097.
- `server/crates/brigade-core/src/people.rs`, `server/app/src/page/pages.tsx`, `internal/harness/commands/board.go`.
