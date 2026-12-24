# 0068. Say how work ended and what it waits on, and read the rest

- **Status:** Accepted
- **Date:** 2026-12-24
- **Supersedes:** 0027 in part
- **Corrected:** 2026-12-24: the Evidence said that a released 0.65.0 shows no wrong number, and the Consequences only that it shows ended work as open. An item that was closed before and is opened again by a newer Brigade stays closed there. Both say so now.

## Context

A work item of the Brigade Board was open or closed, and a roadmap item counted what was "finished": closed, or in the list for finished work ([ADR 0027](0027-keep-the-roadmap-as-work-items-of-another-kind-in-one-order.md)). Closing was the one way to take a work item off the lists, so work that was given up or put off was closed too. On our own board the hundred work items under Cavalry's twelve roadmap items read as nearly all finished: 62 stood as done, 35 were closed elsewhere, of which most were put off and not done (2026-12-24).

What a work item waits on was a sentence in its description or a comment. A session that looked for the next work item had to read each one, and nothing said when the wait was over.

The board is a folder of changes that every member's machine reads by itself, and a Brigade from before a field ignores it. The owner asked for the shape that is best and set no bound on change, since the board had only our own uses (2026-12-24, work items 579 and 608).

## Decision

1. **A change says a state: `open`, `later`, `done` or `dropped`.** `done` is work that was done, `dropped` work that is not going to be done, `later` work that is not for now and has not ended. `closed` is read as before and no command writes it. Where nobody said how something ended, the board says so.
2. **How an item stands is read, never written.** What was said of it counts first; then the list for finished work reads as done; then a hidden list, and a roadmap item that is put off, read as put off. What is in progress stands on the lists whatever its roadmap item. One rule, `Stands`, answers for every listing, count and act.
3. **`close` takes `done` or `dropped`**, and is refused with neither. Putting off is a command of its own, `later`. A move takes up what was put off.
4. **A count is words**: `2 done, 10 later, 0 on the lists`. "Finished" is no word of a count any more.
5. **What an item waits on is a list in its changes**, written whole: other items by their ids, and members with what for. A wait on an item is over by itself once that one stands as done. When it was dropped, the board asks a person whether the wait is still needed.
6. **A close from a Brigade that knows no state takes no word back**: over `done` or `dropped` it changes nothing.
7. **Every line that a change prints says how the item stands after it**, and names the others it touched.

## Alternatives considered

- **`close --as later`.** One verb fewer. What is put off is not closed, and "close 41 later" reads as a promise to close it.
- **A list for each of the three**, `Dropped` and `Later` beside `Done`. The lists are the team's own, renamed and dropped at will, and a list says where work is, which `later` should keep.
- **Write `later` on every work item under a roadmap item that is put off.** One act would be 13 changes on our board, and taking it up again could not tell which of them had been put off for themselves.
- **End a wait when what it is on was dropped.** It is simpler, and it offers work whose ground is gone.
- **Write `closed` beside the state**, for older readers. Two fields that say one thing can disagree. Everybody updates on one day instead.
- **Keep reading waits from words.** It costs a session the whole board each time, and it was the state of things.

## Evidence

- **Our own board, on a copy, through the built commands** (2026-12-24): after 53 states, four roadmap items put off and six waits, Cavalry's hundred read 64 done, 1 dropped, 33 later and 2 on the lists, as a count by hand has them; no work item ended without a word.
- **The Go and the Rust half give one answer** on 115 written boards, on every act, and on three runs of 1,500 random boards.
- **The released 0.65.0 on a board of this form** (2026-12-24): an item with a state and no `closed` reads as open there, in its list, and waits are ignored. One that was closed before and is opened again by a newer Brigade stays closed there.
- Not measured: whether sessions use `waits` by themselves when they are blocked.

## Consequences

- Every script and habit that closes with no word breaks once, on purpose.
- A member on an older Brigade sees ended work as open, and may be offered it, and does not see work that was closed before and is opened again. The whole team updates on one day.
- What a hidden list holds is no longer "open and on the board". A team that hid a list for another reason than putting work off sees its work counted as later.
- An act on one item can change how many others stand, so a reader that keeps answers, as the server does, works them out again for each change of a list or of a roadmap item.
- The app shows `closed` until its own part lands; the server has the state, the waits and the acts for it.
- If people answer "is it still needed?" with yes nearly always, the fifth point is what to look at.

## References

Work items 608 and 609, whose comments have the owner's word and the advisor's rulings; `internal/harness/workitem/stands.go` and `server/crates/brigade-board/src/stands.rs`, which hold the rule; [Say how it ended, or put it off](../team-member/use/work-items.md#say-how-it-ended-or-put-it-off); ADRs [0027](0027-keep-the-roadmap-as-work-items-of-another-kind-in-one-order.md), [0046](0046-a-release-closes-the-done-work-items-it-carries.md) and [0055](0055-write-the-boards-rules-in-rust-too-held-to-go-by-one-set-of-test-boards.md).
