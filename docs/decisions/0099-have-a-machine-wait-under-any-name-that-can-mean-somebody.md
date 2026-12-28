# 0099. Have a machine that joins wait under any name that can mean somebody, until the owner has spoken

- **Status:** Accepted; superseded in part by 0101
- **Date:** 2026-12-28
- **Supersedes:** 0091 in part (whoever waits under a given name that is taken back is no person of their own by that); 0097 in part (a machine that joins under the name of somebody who was only invited, or under a name from before, waits)

## Context

Whoever joins the team under a colleague's label waits for the owner, marked "name not confirmed" (ADR 0096), and so does whoever is invited to the board under a name that a colleague goes by or did (ADR 0097).
One side was left open, and ADR 0097 named it. Max is invited, opens the board in a browser and has no session. A machine that joins and calls its user "max" became a second person shown as "max", with no mark and no question to the owner.
An honest Max who installed Brigade later was on the board twice. The same was so of a name that a colleague was given once and gave up.

The mark could also end without the owner. A machine that waited under a given name became a person of its own, unmarked, when the colleague took another name or the owner took theirs back (ADR 0091). What it had written then read as that name's.

The owner decided on 2026-12-28, of whoever waits, that only his word ends the mark (decision `692 5e873916`), and of an invitation that a name that means somebody is marked (decision `707 83db4e22`).
This is the same promise from the other side, and the owner decided it so the same day (decision `712 8bac2cec`).

## Decision

- **An installation that joins waits when its label can mean somebody of the team**: whoever has it as a label, is shown by it, was given it, had it before, or was invited by it. It is the rule of ADR 0097, for a machine. Case does not count.
- **So does one whose label is an address, when what stands before its at sign is such a name, or a label that somebody went by before, and nobody goes by that as their label now**, and whoever is invited by such an address. A label is the address of the member's account unless they choose another, so this is how somebody who was invited as "Max" comes back with a session: as `max@example.com`.
  Beside somebody who goes by that label, an address still waits for nobody, because the app shows it whole. The app knows the label that a person goes by now and not those from before. So it shows the address whole only while somebody goes by the label: once they go by another, it shows the part before the at sign, with no mark, and nobody is asked.
- **The owner is asked about each of those**, and about people who wait themselves only where there is nobody else, with the two answers that every such line has. After a yes the machine is that person's, and there is no second one. After "somebody new" it is a person of its own, with what it wrote while it waited.
- **Nothing is attached by a name.** As in ADR 0091, a name does not say whose a machine is: the machine is nobody's until the owner has spoken, and a confirmation of the whole list never takes a line that rests on a name alone.
- **What ends its waiting is the owner's word about that machine, or an act of its own that shows it as nobody else:** a label that means nobody, by which it is then shown, or a sign-in to the board's app from it by somebody whom the board knows already and who does not wait themselves, by which it is that person's, under their own name. A sign-in with an account that is nobody's yet does not end it, and nothing else does. It goes on when the name is given up, taken back, changed by the owner or left behind by a join. Whatever becomes of the name, also when the server keeps the last 32 of a person and drops this one, it stays a name of whoever the owner was asked about.
- **The line says so when the name is one from before**: the app adds "who had that name before", because the owner no longer reads it anywhere else. `brigade board people` adds "who had that name before, or was invited under it": its answer does not have the name of an invitation where the person was given another.
- **The owner's own installation waits for no name that somebody only had or was invited by.**
- **After "somebody new" the label is the machine's from that moment.** What was signed with the label alone before that stays nobody's, because nothing says whose it was.
- **Somebody invited by a name keeps being shown by it** when the owner says that a machine is theirs, as when they sign in from it themselves.
- **A label that only changes on the board carry makes no person** while it can mean somebody. Such a change reads as not confirmed.
- **A member who takes such a name as their label later is shown by the one before**, as with a colleague's label, also when the one who has the name waits themselves.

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
- An item that an older plugin assigned to a name, before anybody had it as a label, may be that person's and is not theirs after a yes. Before this it was the second person's.
- The app counts names without case, and the labels of those who were given a name, when it cuts an address at its at sign: `max@example.com` beside "Max" is shown whole.
- Somebody who was invited and installs Brigade later is one person on the board after one answer.
- Going back to an older server is not free: it makes persons, with no mark, of the machines that wait by this rule, and they stay so when the newer one runs again.
- Machines that joined under such a name on a server from before this are persons already, and stay so. The owner can join them or leave them.
- An invitation that nobody has opened yet names nobody. A machine that joins under that name first is a person, and then whoever opens the invitation is the one who waits (ADR 0097).
- The test `a_name_that_is_given_is_no_label` keeps its rule, and its last part, which had a wait end when a name was taken back, says the opposite now.

## References

- Work item 712 and its decision `712 8bac2cec`; work items 692 and 707 and their decisions `692 5e873916` and `707 83db4e22`.
- ADRs 0059, 0091, 0096 and 0097.
- `server/crates/brigade-core/src/people.rs`, `server/app/src/page/pages.tsx`, `internal/harness/commands/board.go`.
