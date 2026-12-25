# 0070. Keep a project's PRD on the board, apart from its roadmap

- **Status:** Accepted
- **Date:** 2026-12-24
- **Supersedes:** 0027 in part, 0046 in part

## Context

The Brigade Board says what work there is, and since [ADR 0027](0027-keep-the-roadmap-as-work-items-of-another-kind-in-one-order.md) which goals it serves. It did not say what a product is to do, which of that holds today, or what a release brought. That stood in plans, changelogs and people's heads, in six repositories, and a session with no checkout of one of them could not read it.

Work ends and a demand does not. A roadmap item that is done says that a goal was reached once. Whether the product still does it a year later, after three more changes, nobody could look up.

A roadmap item also had a list, which was to say how far the goal is. On our own board it said that by hand and mostly wrongly: goals stood in Todo while their work was in progress. And whoever cut a release closed the finished work by hand, by reading each landing comment ([ADR 0046](0046-a-release-closes-the-done-work-items-it-carries.md)).

The owner asked for a PRD and a roadmap that a team can work by, in the shape that is best, with no bound on change, since the board had only our own uses (2026-12-24, work item 579).

## Decision

1. **A project is a thing of its own on the board, and so is each of its requirements and each of its releases.** They have directories of their own, `projects`, `requirements` and `releases`, beside `items`. None is a work item of another kind: they are in no list and have no number. A requirement is cited by its project and a label that is given once.
2. **Work says what it is for.** A work item or a roadmap item `serves` a requirement, or `breaks` it. What a roadmap item serves, the work under it serves.
3. **Only a person's word says that a requirement holds.** It is a mark: holds, in part, does not hold, or dropped, with since when. Finished work marks nothing. All marks are kept, with who said each, and one that was wrong is corrected by another.
4. **The board says when a mark may not be so any more.** A mark, and the answer "nothing changed", write down how each piece of work that counts stood. Doubt is what stands otherwise now than at the last answer. **An answer settles only what its writer had seen**: a doubt whose cause they did not know of stays, on every machine, until somebody who has it answers. An answer given over how the work stands settles it, by whatever way the work came to stand so. So an answer also writes which answers its writer had, and how far they had read each piece of work. The mark still reads as it was said, and the question goes to a person.
5. **Asking for something else is a new requirement**, which replaces the old one once it holds. Other words for the same are an edit, and the editor says which of the two it is.
6. **A release says which finished work it carried**, each with the change after which that stood as done. Work that every release it names has carried is off the lists by itself. What was said of a requirement ahead of a release counts once a person confirms it after the release is out. The board releases nothing.
7. **A roadmap item is in no list.** Where it is, is read from the work under it: to settle, now, next or later. This takes the place of ADR 0027's "a list" and "Its list says how far the goal is". A list it had from before counts until somebody says its state.
8. **Where a project's releases are kept on the board, `release publish` takes the place of closing by hand** (ADR 0046). A team, or a repository, that keeps none goes on as before.
9. **A team with no project is asked nothing** and sees nothing of this.

## Alternatives considered

- **The PRD as a level above the roadmap**, a third kind of work item. It was begun and parked. A requirement would have had a list, an assignee and an end, and it has none of them.
- **A document**, in the repository or on the board. It says what is wanted, and no work can point at a sentence of it, nor can anyone ask it what holds.
- **A requirement holds when the work that serves it is done.** It is no more to do for anybody, and it says "done" where the truth is "nobody looked".
- **A mark lists the changes that its writer had seen**, and doubt is every change that is not in the list. This was the plan. A thing that was put off and taken up again then asks for nothing, the hiding of a list makes no change on the work it puts off, and the list grows with every change. How each stood is smaller and asks about what is different.
- **The last answer counts, whatever its writer had seen.** It was built so first, and QA found two ways in which a question went away on every machine though nobody who had it had answered: of two answers given apart the later counted alone, and a change made beside an answer was read as if the answer had known it.
- **Every change says which answers or changes it was made over.** It would tell the same, and every ordinary command would write more for it. The sequence that each change has already tells it, for the changes of older builds too.
- **Order marks and causes by their clocks.** A machine whose clock is ahead would answer questions that nobody has asked yet.
- **Keep the list of a roadmap item** beside the parts. Two places that say how far a goal is, one by hand and one by reading, disagree.
- **A release takes everything in Done.** Work that landed after the build, or ships in the other of two release lines, would be called released.

## Evidence

- **QA's twenty situations** (2026-12-24), each answered by the plan or named as left out; its reading turned down the marks and the releases as they were first written, for two ways a doubt went away with nobody's answer, and for work that is done twice.
- **The Go and the Rust half give one answer** on 169 written boards, on every act of the app, and on runs of 1,500 random boards with projects, marks and releases in them.
- **The released 0.65.0 on a board of this form** (2026-12-24): it does not open the new directories, ignores the new fields of an item, and shows a roadmap item with a list as before. One with **no** list it does not see at all, and gives its number out again; the next command of a newer Brigade mends the number.
- **What settling only what was seen costs**, measured by QA (2026-12-25) on 120 random boards with releases, where three machines met 1,236 times: 1,630 questions stood at a meeting before it, 1,897 with it. Of these, 153 and 382 were asked although somebody who had seen the change had answered. Three people changed seven pieces of work all at once there, so a real board asks less. On one machine the questions were the same after every act.
- Not measured: whether people answer the questions or let them stand, and how a page of several hundred requirements reads.

## Consequences

- The whole team updates on one day, as [ADR 0068](0068-say-how-work-ended-and-what-it-waits-on.md) already asks.
- A script that moved a roadmap item to a list, or gave `roadmap add` a `--list`, is refused, with the commands that say it now.
- **The price of settling only what was seen is a question more**, when two people change one piece of work at the same moment and one of them answers, or answer apart. One answer from somebody who has everything ends all of it. A comment beside an answer asks nobody again by itself; after one, a later change of how the work stands does, also by somebody who had read everything, because the two cannot be told apart.
- A change that was made over exactly what an answer had read counts as made after it, also when the two did not know of each other: the board stands as if the answer had been given first.
- **One limit is left**: a list that is hidden or shown beside an answer counts as seen by it. To read how far the lists had come would ask everybody again when a list is renamed.
- A page asks people for something. If they answer "nothing changed" nearly always, the causes of doubt are what to look at.
- Any member's machine can write any of it, as it can any work item: a forged change can say that a requirement holds. [Security, section 19](../security.md#19-the-board-and-its-work-items) says so.
- Every member's machine works out all of it by itself, so a rule here is written in two languages and held by one set of boards ([ADR 0055](0055-write-the-boards-rules-in-rust-too-held-to-go-by-one-set-of-test-boards.md)).
- Why a demand is what it is has no form yet: a comment carries it until work item 610.

## References

Work item 579, whose comments have the owner's word and the advisor's rulings; [the plan](../../.context/plans/prd-and-roadmap.md), step 2; `internal/harness/workitem/marks.go`, `releases.go` and `changed.go` with their halves in `server/crates/brigade-board/src`; [Say what a product is to do](../team-member/use/projects.md); ADRs [0027](0027-keep-the-roadmap-as-work-items-of-another-kind-in-one-order.md), [0046](0046-a-release-closes-the-done-work-items-it-carries.md), [0068](0068-say-how-work-ended-and-what-it-waits-on.md) and [0069](0069-keep-both-texts-when-two-people-write-one-at-once.md).
