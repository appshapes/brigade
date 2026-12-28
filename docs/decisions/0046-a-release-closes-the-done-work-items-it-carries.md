# 0046. A release closes the Done work items it carries

- **Status:** Accepted; superseded in part by 0070 and 0095
- **Date:** 2026-12-13
- **Supersedes:** none

## Context

Since work item 265 (2026-11-13) this repository's rules have said that a finished work item is moved to Done and
never closed: "closing is the owner's" (`docs/agent/repository/conventions.md`, its README, and the contributor
pages). Nothing in the rules said when the owner closes one, so work items piled up in Done: on 2026-12-13
there were 86 open work items in Done across the team's board, 22 of them this repository's.

The owner first took it as given that a work item closes when it moves to Done. Shown that the rule files and
skills say the opposite, he said on 2026-12-13, in the conversation of his advisor session: "Your findings
reverse my input to you. I can see that it is meaningful to leave work items in done. And each project (repo)
will have different workflows that transition work items to done. Usually an `appshapes` repo release should
transition Done work items to closed." Then he chose "Close them, and write the rule (Recommended)", with
"Cavalry will use the same rule" (work item 569).

This repository has two releases, the plugin's (`make release`) and the server's (`make server-tag`), and a work
item's landing comment already says which release carries its work, or that nothing ships. Roadmap items sit in
Done too, and `brigade work-item list` leaves them out.

## Decision

A finished work item moves to Done and stays open there. Whoever cuts a release of this repository closes, once it
is published, each of this repository's work items in Done (tagged `brigade`, or with no tag before work item 289)
whose landing comment says this release carries its work or that nothing ships. A work item whose work waits for
the other release (a server change at a plugin release, or the reverse) stays until that release, and so does one
that also carries another repository's tag while part of its work waits on that repository's release. A roadmap
item in Done tagged `brigade`, read with `brigade roadmap`, closes with them when every work item under it is
closed. A pre-release closes nothing. Outside a release, closing is still the owner's word.

`make release` (at its last step, `scripts/release-pin.sh`) and `make server-tag` end by printing this step and
its commands. Neither runs it.

## Alternatives considered

- **The scripts close the work items themselves.** Which work item a release carries is read from each one's
  landing comment, which a script cannot judge; a mistaken close is quiet; and the step needs a member's board,
  which the release workflows on a runner do not have. Printing the step at the end of the command that cuts the
  release puts it in front of whoever cut it, at the moment it is due.
- **A work item closes when it moves to Done.** The owner judged that Done has a use of its own: it shows what is
  finished and waits for a release.
- **Leave closing to the owner, as before.** That is what left 22 work items open in Done.

## Evidence

None measured. The counts (86 open work items in Done across the board, 22 of them `brigade`'s) are from
`brigade work-item list` on 2026-12-13, as given on work item 569. The first close by this rule was made by
hand the same day, after plugin 0.64.0 and server 0.10.2, by the owner's advisor session: 22 work items and the
six roadmap items 426 to 431, as its comment on work item 569 lists. It took the listing by tag, `brigade
roadmap` for the roadmap items, and a look at work item 552, which also carries `cavalry` and `muster` and has
nothing waiting on their releases; the step as written covers all three.

## Consequences

- The board shows, in Done, what is finished and not yet released, and a closed work item is one that members
  have.
- Whoever cuts a release reads the landing comments of the work items in Done. That is one more step for every
  release, and it is not checked by any gate: a release that skips it leaves them for the next one.
- The product's own `work-item-start` skill still says a work item is closed only on the user's word. That is
  every team's default, and this repository's rule governs it here, as the skill itself allows.
- Cavalry takes the same rule by the owner's word, in its own repository.

## References

- Work item 569, which carries the owner's words and the question he answered; work item 570 (the tags of the
  roadmap items).
- `docs/agent/repository/conventions.md` (the rule), `docs/developer/release/cut-a-release.md` ("Close the Done
  work items"), `docs/developer/change/server.md` ("Release it").
- `scripts/release-pin.sh` and `scripts/server-tag.sh`, which print the step.
