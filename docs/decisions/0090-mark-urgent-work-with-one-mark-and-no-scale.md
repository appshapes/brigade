# 0090. Mark urgent work with one mark, and no scale

- **Status:** Accepted
- **Date:** 2026-12-27
- **Supersedes:** [0089](0089-tell-a-person-of-the-work-they-were-given.md) in part: what stands first in "Your work" on Home

## Context

A list of the Brigade Board has an order that the team sets by hand, and no priority (ADR 0064). That order says what comes first
within one list. It does not say which work cannot wait, and nobody sees it on Home, in a search or under a roadmap item, where work of
several lists stands together. ADR 0064 left the door open: a priority "would be a field of its own".

The owner asked for that on 2026-12-27 and chose one mark over a scale (decision `675 9927611b`). The board's rules are written
twice (ADR 0055), and machines and servers with an older Brigade go on reading boards that have the mark.

## Decision

**A work item is urgent or it is not.** A change can say so: `"set":{"urgent":true}`, or `false`. The last change that sets it wins, as with
every field. Anybody on the team can put it on and take it off, and the history says who did and when.

**The mark counts while the work is on the lists or put off.** On what is done, dropped or carried by a release it stays unseen, and it counts
again when that work is reopened. A roadmap item takes none.

**It moves nothing on the board or in a search.** In two short views, which would otherwise leave urgent work out, it stands first: "Your
work" on Home, and the work under a roadmap item, where urgent work that nobody has begun is shown too (decision `677 fe06579a`).
In "Your work" what is new (ADR 0089) comes after it: what is new and does not fit is counted under the list, and urgent work would only be gone.

**It interrupts nobody.** No message is sent, no session is woken. A session reads it, and `brigade:work-item-next` proposes urgent work before the
other work that nobody has begun, and says who marked it.

**A sign and a word carry it**, `!` and `Urgent`, the same everywhere. The colour only helps.

## Alternatives considered

- **A scale**: low, medium, high, urgent. Lost: every work item asks for a level, the levels in the middle say nothing that the order of a list does
  not say, and what is urgent is one of four signs in place of the only one.
- **A tag called `urgent`.** Works today. Lost: a tag is any team's own word, so no page and no session can give it a meaning, and it stands among the others. A team's own
  tag of that name stays a tag.
- **Urgent work first in every list.** Lost: the order of a list is what the team set by hand, and a mark would undo it.
- **Only a counter at a roadmap item**, "1 urgent", in place of the work itself. Lost: the owner chose to see the work (decision `677 fe06579a`).
- **A mark that goes when the work is done.** Lost: work that was closed too early and is opened again would have lost it, with nobody having said so.
- **A message to whoever has the work.** Lost: whoever wants to reach a person has a comment for them (ADR 0087).

## Evidence

On 2026-12-27, on macOS, the published plugin 0.68.0 and this change's build were two members of one team, once on the published server 0.14.0 and
once on this change's. The released one showed the marked work item as any other and moved, tagged, closed and reopened it. The new one then still
read it as urgent, with who marked it. Go and Rust read 1,500 random boards that have the mark alike.

## Consequences

- The board's rules changed in Go and in Rust together, with the shared case `urgent.json`. Neither frozen contract changed.
- An older plugin or server reads a board that has the mark, shows none, and loses none: a change file is never written again, and what it
  writes itself says nothing of the mark. A change that has the mark alone gives it no line in the history. The board's app needs the
  server's release that has it.
- Nothing stops a team from marking everything. Then the mark says nothing, and the filter's count shows it.
- We would revisit this if teams asked for a second level.

## References

- Work item 677 with its decisions `ec2de9a0` and `fe06579a`, and decision `675 9927611b`. The design is described on 677.
- ADRs 0027, 0055, 0064, 0066 and 0087.
- `internal/harness/workitem/urgent.go`, `server/crates/brigade-board/src/item.rs`, `server/app/src/core/view.ts`.
- [Mark it as urgent](../team-member/use/work-items.md#mark-it-as-urgent).
