# 0140. Take the work under a roadmap item into its release

- **Status:** Accepted
- **Date:** 2026-12-31
- **Supersedes:** none

## Context

A release says which work goes out in it, and each work item had to name it by itself ([ADR 0070](0070-keep-a-projects-prd-on-the-board-apart-from-its-roadmap.md), rule 6). A roadmap item could name a release too, and that said nothing of the work under it. Whoever planned a release by its goals wrote the same thing twice, once on the goal and once on each piece of work, and work that was added to the goal later was in no release until somebody saw it.

The page of a release was one list of work. It did not say which goals that release is for, nor whether a goal goes out whole or in part.

## Decision

This adds to rule 6 of ADR 0070 and takes nothing of it away.

1. **A work item goes out in the release of its roadmap item**, as long as it names none of its own that counts. A release that carried it before it was opened again counts no more, and one that was dropped does not count. One that came out without it does: it keeps the work on the lists until somebody takes that name off it, and the app does so when another release is picked. A release of its own is the exception, for the work that goes out earlier or later than the rest.
2. **It is worked out by reading, and never written on the work item.** Work that is put under the roadmap item, or taken off it, is in the release or out of it at once. It holds for a release of the work item's own project only, for what is on the lists or done, and not for work that was closed before the last release of that line came out.
3. **`release publish` carries the finished work under its roadmap items**, and writes each on the release, as it does for work that names it. A roadmap item that has not ended is asked for like unfinished work: close it, or say where it goes on. Its finished work goes out now either way, and the rest goes where it goes. One that names another release still to come as well is asked nothing, and goes on in that one.
4. **What a release carried is written down before anything moves on**, and its day last. A call that stops half way is sent again.
5. **A release that a Brigade from before this published says nothing of the work under its roadmap items.** Where the roadmap item had ended and went out with it, that work reads "nobody has said whether it came out with it", until somebody says so with `release carried`. Where the roadmap item went on to another release, the work goes on with it.
6. **A requirement's mark is asked about as before**, by the releases that work names itself.

The page of a release, in the app and from the command, shows its work by the roadmap item it is under.

## Alternatives considered

- **Write the release on every work item under the roadmap item.** Older versions would read it at once. But work that is added later is missed again, and when the goal moves to another release, every work item has to follow, also those that somebody had put in that release on purpose.
- **A roadmap item with a release takes all of its work, and no work item can differ.** A goal is often reached over several releases, and the first piece of it would then hold back the rest.
- **Take the finished work and let the roadmap item stand in the release that is out**, without a question. The page of that release would name a goal that was not reached with it.
- **Work out for a release that is out already what it carried.** Which work was done when a release from before this came out can be read. Whether the build had it cannot, and only a person's word counts for that.
- **Count these releases for requirements too.** A mark that waits for a release would be asked about anew wherever a roadmap item is given one, on boards where nobody did anything about the requirement.

## Evidence

- The Go and the Rust half give one answer on the written boards, one of them for this rule, on every act of the app, and on 1,500 random boards (2026-12-31). The random boards did not reach the rule at first; since the generator puts roadmap items into releases, 123 work items of a run are in a release by it.
- The appshapes board (2026-12-31): none of its roadmap items names a release, in four projects with 37 releases. The first publish after the update takes nothing off its lists that it would not have taken before.
- Not measured: how other teams' boards use a release on a roadmap item.

## Consequences

- Planning a release is one word for each goal.
- A team that named a release on a roadmap item before sees its work there after the update, without having written anything. When it publishes that release, the finished work leaves the lists with it.
- **Work goes out with the first of its roadmap item's releases that comes out once it is done.** On one line of releases that is so. In a product that is released in parts, on several lines, it may not be: a roadmap item in a release of each line has all of its finished work go out with whichever comes first. There, a work item names the release of its own part, or both where it is in both, as it had to before this.
- An older plugin or server on the same board does not show this work in a release to come. What a newer one published it reads as carried, because the release says so by itself.
- The rule is written in two languages and once more in the app, which has to be right before the server answers. The boards hold the first two together, and the app's own tests the third.

## References

Work item 819; `WithRoadmap` in `internal/harness/workitem/releases.go` and `with_roadmap` in `server/crates/brigade-board/src/releases.rs`; `goesOutIn` in `server/app/src/core/view.ts`; [Keep its releases](../team-member/use/projects.md#keep-its-releases); ADRs [0070](0070-keep-a-projects-prd-on-the-board-apart-from-its-roadmap.md) and [0095](0095-keep-the-next-release-of-each-line-on-the-board.md).
