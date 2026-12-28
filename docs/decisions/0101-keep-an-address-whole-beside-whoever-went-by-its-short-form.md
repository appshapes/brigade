# 0101. Keep an address whole beside whoever goes or went by its short form

- **Status:** Accepted
- **Date:** 2026-12-28
- **Supersedes:** 0099 in part (the app goes on showing an address whole when the colleague beside it takes another label)

## Context

The board's app shows an address by what stands before its at sign, and whole where somebody else goes by that. ADR 0099 has a machine wait, marked, when it joins by an address whose short form a colleague went by before. It left the other order: `robin@example.org` joins while Sam's computer calls its user "robin", is shown whole, and nobody is asked. When that computer later calls its user "samuel", the app cut the address down to "robin", with no mark, though "robin" had been Sam until then.

Whoever joined by the address did nothing, and could not bring it about.

## Decision

- **An address is never cut down to a name that somebody else goes by or went by**, whichever of the two came first. It stands whole before and after the colleague takes another label.
- **A name counts whichever way somebody had it**: as a label, as a name that was given to them, or as the one they were invited by. The board has them all in what was written of each person.
- **The server says so with the person** (`whole` in what it tells its own app), because the app is not told the labels of others from before. It says that the address is not to be cut, and not whose label it was.
- **Nobody is marked and nobody is asked** because a colleague took another label.
- A label that was the person's own, or of somebody who turned out to be them, changes nothing.

## Alternatives considered

- **Mark them "name not confirmed", and ask the owner.** Lost: the mark would fall on somebody who did nothing, and the owner would have to answer for a colleague's change of a computer's name.
- **Tell the app everybody's labels from before.** Lost: a label is often an address, and only the owner reads those of others.
- **Show every address whole.** Lost: a board is read faster with short names, and nearly all of them mean one person.

## Evidence

QA found it on `d55e6afa`, over and over in 600 random teams, and it is so in server 0.17.0. A first form of this read labels alone, and QA and a review each found a given name that had been taken back. `an_address_is_whole_beside_whoever_had_the_short_form` in `server/crates/brigade-board/tests/view.rs` and the test of the same case in `server/app/test/called.test.ts` hold the rule.

## Consequences

- No frozen document changes: the field is between the server and the app in its own binary.
- An address can stand whole beside nobody who has the short form today. That is meant: somebody had it.
- Who waits is as ADR 0099 says. Somebody invited as Max, whose computer joins as `max@example.com` beside another person labelled "max", is still on the board twice until the owner joins the two.

## References

Work item 724, found by QA of work item 712; ADRs 0096, 0097 and 0099.
