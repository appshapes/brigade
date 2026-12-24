# 0064. Order a list by a point on each work item

- **Status:** Accepted
- **Date:** 2026-12-24
- **Supersedes:** none

## Context

The Brigade Board had no order within a list: a listing showed a list by number, and a card dragged up or down in the
board's app went nowhere. The owner chose an order set by hand, and no priority, on 2026-12-24 (word 20 on roadmap item
580).

A board is a folder of change files that several machines write with no connection between them, and every machine folds
the same board from the same files. So an order has to come out the same everywhere, and two people who order one list at
the same time have to keep what each did. Boards written before this hold no order, plugins and servers from before this
go on reading boards that have one, and the rules are written twice, in Go and in Rust (ADR 0055).

## Decision

**A change of a work item can say where it was put**: `"set":{"place":{"list":"todo","at":"5000000002i"}}`. `list` is
the key of the list, and `at` a point in it. Placing a work item is one change of that one work item.

**A point** is 10 to 256 characters of `0` to `9` and `a` to `z`, compared byte by byte. An empty `at` takes the place
away. A place with any other `at`, or with a `list` that is no key, is dropped and the rest of its change stands. The last
change that sets a place wins, as with every field.

**A work item that has no place stands where its number puts it**: at `5` and the number in nine digits, so 591 is at
`5000000591`.

**A list is ordered by one text for each work item: its point with its id joined on.** The two are never compared one
after the other. No two work items have the same text.

**A place counts in the list it names alone, and a work item has one.** A move to another list writes none: the work item
stands by its number there, and is in its place again when it comes back, unless it was placed in the other list
meanwhile. A move to a spot in another list is one change with both.

**A new point** is made between the texts of the two neighbours: the work items of the list without the one that is
placed, the closed ones too, and no roadmap item. The rule is one, in Go and in Rust:

1. Where the work item would stand in that list with nothing written, by its place there or, without one, by its number: if
   that is between the two already, nothing is written. So it is in a list with no other work item.
2. **Between two**: both texts are read as digits in base 36, a missing one as 0. At the shortest length of at least 10
   at which the second is 2 or more past the first, the point is the first one's digits plus half the difference, rounded
   down.
3. **At the top**, which is also directly before the first: the first one's first 10 digits less 1.
4. **At the bottom**, which is also directly after the last: the last one's first 14 digits plus 1, as long as that is
   under the point of the number the next new work item gets. Where the last one is past that number already: its first 10
   digits plus 1.
5. Where 3 or 4 gives no point, rule 2 does, with nothing under the top, and with the next number's point, or nothing, over
   the bottom.
6. Where no length up to 256 has room, the move is refused and nothing is written.

The shared test boards hold it (`place-*.json`), and the random ones place work items too.

## Alternatives considered

- **The whole order of a list in one change**, as the roadmap's order is kept. Of two people who order a list at once,
  one loses everything they did, and each move writes the whole list again.
- **"After work item X"** in place of a point. X moves away or is closed, two work items can each be after the other, and
  the order is then a guess.
- **A number with a fraction.** Halving a 64-bit float gives out after about 50 moves into one gap, and three languages
  would have to print and read it alike.
- **Random characters at the end of a point**, to keep two machines apart. The id does the same, is there already, and
  lets a test hold what is written to the byte.
- **A point that counts in every list.** A work item put at the top of one list would come out on top of the next one it
  is moved to, where nobody put it.
- **A plain move goes to the bottom.** It would write a place at each move, and change the listings of teams that never
  order anything.

## Evidence

Measured on 2026-12-24.

- The released plugins 0.64.0 and 0.65.0 read, changed and paged a board with places as they did one without. The Rust crate
  as it was on `master` folded one and skipped nothing. All of them show such a list by number.
- 100,000 texts sorted alike in Go, Rust, Node, Chromium, Firefox and WebKit, by plain comparison. JavaScript's
  `localeCompare` sorts them otherwise in Danish and in Czech.
- A second model of the rule, written by the session that checked it, made the same point 224,310 times out of 224,310.
  That was before the bottom took steps of its own (rule 4): halving there gave out after about 1,290 moves with no new
  work item.
- Two machines with no connection, ordering one list 20 times each and meeting four times: each move was where it was made,
  and both had one order each time (`place_test.go`).
- One gap takes about 1,220 moves directly after one work item that is never moved itself. 20,000 moves to the top, and
  20,000 to the bottom, left points of 10 and 14 characters.

## Consequences

- A place is a change like any other: it counts toward the 2,000 a work item can have, moves the time it was last changed,
  and is a line of its history.
- One gap can give out. It does against a work item that never moves itself, which can be on either side of it. Moving
  that one elsewhere and back makes room, and the refusal of the command works out which it is and names it.
- "The bottom" is the bottom of what a machine has seen. One that has not got a teammate's new work items yet can put a
  work item above them.
- Two work items with one number, which two machines took at once, stand by their ids until the repair gives one another
  number. Before, the older one came first.
- Anyone who can write the board's files can write any point. One at either end of what a point can be (256 times `0`, or
  256 times `z`) leaves no room beyond it until that work item is moved. It changes the order of a list and nothing else.
- A plugin from before this shows a list by number and cannot place anything. Nothing it writes harms a place.
- We would revisit this if teams asked for an order across lists, or for a priority, which would be a field of its own.

## References

Work item 592, under roadmap item 580. `internal/harness/workitem/place.go`, `server/crates/brigade-board/src/place.rs`.
ADR 0055 (the rules written twice), ADR 0027 (the roadmap and its order).
[Order a list](../team-member/use/work-items.md#order-a-list).
