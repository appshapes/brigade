# 0120. Show a feature in trial to nobody until a team's owner turns it on

- **Status:** Accepted
- **Date:** 2026-12-29
- **Supersedes:** none

## Context

Brigade's owner wants to add a part to the board's app without everybody getting it at once (work item 751). The first is a page that shows the board's work
along the hours of a day (work item 752), which one person asked for and nobody has used yet. He asked for a switch that is "for everyone (team) or select people".

A team on a Brigade server has one person for what only one may do: the member who owns it. The app is built into the server, so the two always
know the same features. An operator can go back to the release before, and ADR 0117 made one entry of the log, `team.set`, for whatever an owner sets of a team.

## Decision

- **A feature in trial is off for every team.** The team's owner alone turns it on, in the app, for the whole team or for people they choose, and off again. The
  server asks at that moment whether they are the owner.
- **The server has one list** of the features in trial, `TRIALS` in `brigade-core`, each with a name, a title and one sentence that says what it shows and to
  whom. The app has the same names as a type, and a test of each side holds it to one example. Taking a feature out of its trial is taking it out of that list.
- **What is kept** is a member of the team in the server's state, and one of `team.set` in the log: by the feature's name, everybody, or the ids of the chosen
  persons. A feature that nobody turned on is not there. A name that a server does not know is passed over.
- **Persons are chosen, not labels or sessions.** Two who are said to be one have it when either was chosen, as they have the stars of both. Whoever is out of the team is taken off
  every list when they go, so they are not chosen when they come back, and a list with nobody left is off. Nobody else's coming or going changes it, nor does another owner.
- **`me` says what is on** for the person who asks, and of that whether it is on for everybody or for some. It names nobody, and says nothing of a feature that is off for them.
  The owner alone reads who is chosen, with a request of its own.
- **A request of a feature is refused by who asks**, before any work is done for it.
- **A switch decides who sees a feature in trial, and never who may read or change what is on the board.** It protects nothing. A feature that would show a chosen person what a
  member cannot read elsewhere is the owner of Brigade's question before it is built.

## Alternatives considered

- **For the whole team or not at all.** It was the first shape. Lost to the owner's word: one person who asked for a feature can try it without the others getting it.
- **A switch that each person sets for themselves.** Lost: everybody would be shown that there is something to turn on, which is what a trial is to avoid.
- **A switch of the server's operator, for every team on it.** Lost: whoever runs a server is often not in the team, and its teams differ.
- **In the project's `.brigade.json`.** Lost: a person without a session uses the app too, and whoever can commit the file would set it.
- **On for every team, with a switch to turn it off.** Lost: that is everybody getting it at once.
- **An entry of the log of its own.** Lost: the release before does not start on a kind that it does not know after a kill; a member that it does not know is passed over (ADR 0117).

## Evidence

2026-12-29: with one feature on, `me` is 25 to 35 bytes longer for each team where it is on, and as long as before where it is off. It is no request more at a page's load.

## Consequences

- Going back to a release before 0.75.0 loses the switches as it loses the pictures, with the same one case after a kill. The operator's page says so.
- The files of the app hold the code of every feature in trial, and the changelog names it. Somebody who is not chosen can know that it exists.
- A page that is open when a feature is turned off keeps what it shows until it asks for more of it, is loaded again or is come back to.
- A trial has to end: each release that carries one is the moment to ask whether it stays. The list is short on purpose.
- A team that moves to another server sets its switches again.

## References

- Work items 751 and 752, with the owner's decisions on them.
- ADRs 0087 and 0117.
- `server/crates/brigade-core/src/trials.rs`, `server/app/src/core/trials.ts`, `server/app/src/page/trials.tsx`.
