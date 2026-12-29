# 0117. Keep a team's picture with the team, in the format that is there

- **Status:** Accepted
- **Date:** 2026-12-29
- **Supersedes:** none

## Context

A team's owner can choose a picture that stands beside the team's name in the board's app (work item 749). It has to be kept
somewhere, every member's page has to get it, and nobody else may. A Brigade server has two places for what it keeps of a team: its state,
which is the log and its snapshots, and the team's board, a file of changes that every member's machine has too.

An operator can go back to the release before (`docs/project-owner/server/keep-the-server.md`). A server passes over a snapshot of a format later than
its own, and does not start when the log no longer holds what that snapshot covered.

## Decision

- The picture is one more member of the team in the server's state, and choosing one or taking it away is one entry of the log, `team.set`. It is thus in
  every copy of the data directory, and goes with the team when the team is removed.
- **The snapshot keeps its format.** The member is left out where there is none, and an older server drops it as it reads. The entry is one that an older server
  does not know, as `person.awaited` was in 0.17.0: after a normal stop it starts, and after a kill the newer server is started and stopped once before.
- **`team.set` is for whatever the owner sets of the team**, each thing a member of its own. A server passes over a member that it does not know, and refuses a kind that it does not know: what is set later becomes one more
  member, and going back to 0.75.0 from there has no such case.
- The browser makes the square, 128 by 128 pixels and at most 32 KB, a PNG or, when that is long, a JPEG. The server looks at the first bytes for the kind and the size,
  and refuses every other. It decodes no picture, and links no module that does.
- The picture comes with `me`, the request that every page makes first and when somebody comes back to it, and is no address of its own. A page names those it has by a hash, and is sent only what it lacks: at
  first the picture of the team that opens, and the others of that person once the board is there.
- Only the member who owns the team sets it, asked at that moment and not by what the page believed. Whoever is let in to the team's board is given it.
- There is no command for it, and the plugin does not know of it.

## Alternatives considered

- **A new snapshot format.** Lost: the release before would pass over every snapshot written since the update, whether or not any team had a picture, and would not start. A picture is not worth
  a server that cannot go back.
- **An entry for the picture alone**, `team.pictured`, as it was built first. Lost: each thing that an owner can set later would be one more kind that the release before does not start on after a kill.
- **In the team's board.** Lost: the frozen contract carries the board as text to every member's machine, where nothing shows a picture, and each older plugin would hold a change that it does not know.
- **A file beside the state.** Lost: a second thing to copy, to remove with the team and to keep in step with the log, for a few kilobytes.
- **An address of its own for the picture.** Lost: it would need the sign-in at a second place, and could be sent on. With `me` the one check that is there holds.
- **The file as it was chosen, made small by the server.** Lost: the server would read pictures made by anybody, with a module for each kind.
- **A command.** Left out: a picture is chosen by looking at it.

## Evidence

2026-12-29, on a developer's machine: the five made-up logos of the design's sheet are 2, 5, 10, 10 and 18 KB as they are sent, 45 KB together. The first
`me` of a fresh page carries one of them. After that `me` carries 64 characters a team.

## Consequences

- Going back keeps everything but the pictures. The operator's page says so, and what to do after a kill.
- A picture that was replaced stays in the older snapshots and the log until those are let go, as what is there of an account does. `docs/security.md` says so.
- A team that moves to another server sets its picture again.
- A page that stays open shows the old one until somebody comes back to it.
- A picture anywhere else, in a mail or on Slack, would need an address that is open to nobody signed in: that is a decision of its own.

## References

- Work item 749; the owner's idea and the designer's drawing are described there.
- ADRs 0016, 0072 and 0112.
- `server/crates/brigade-core/src/picture.rs`, `server/app/src/core/pictures.ts`, `server/app/src/page/picture.tsx`.
