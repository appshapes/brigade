# 0069. Keep both texts when two people write one at once

- **Status:** Accepted
- **Date:** 2026-12-24
- **Supersedes:** none

## Context

A work item's title and description are the last that somebody wrote. Two members who change one description at the same moment each have a machine that does not know the other's change yet, and when the two meet, the later one is shown. The earlier is in the history, and nothing says that its writer's words were never read by the one who replaced them.

A project's PRD is about to be kept on the board, texts that several people and their sessions write ([the plan](../../.context/plans/prd-and-roadmap.md), step 2). There a paragraph that goes from sight unseen is a demand nobody will build.

The board is a folder of change files that each machine reads by itself. No machine can ask another, and a Brigade from before a field ignores it.

## Decision

1. **A change of a title or a description says what it was written over**: for each text it sets, versions of it, each by the eight characters that end the name of the change that wrote it (`"over": {"description": ["3f2a90c1"]}`). By itself that is the one version shown at that moment, and never one that stands beside it.
2. **A text has the versions that nobody has written over.** The latest is shown and the others stand beside it until somebody settles it. Eight stand there at most; an older one is in the history alone and does not come back. The same words are no other version, and who read them from one writer has read them from the other.
3. **Settling is an act of its own**, `edit --settle <versions>`, which names each version its writer read and is refused when another stands there. An edit without it leaves the others where they are, and the command says after each edit that they are there.
4. **A change that says nothing of it** takes away every version before it, as each change did before.
5. **An edit can name the version it was made from**, `edit --over <version>`, and is refused when another is shown now.

## Alternatives considered

- **Name every version the machine had**, not only the one shown. Shorter to say, and it loses a text unseen: two write at once, a third is shown one of them, writes over it, and the other is gone as well (found by QA on 2026-12-24, before this was built).
- **Merge the two texts line by line.** The machines have to make the same text of them with nobody looking, and two demands that contradict one another would stand as one.
- **Refuse the second write.** The machine that writes cannot know of the first.
- **Compare the clocks of the two changes** and call them simultaneous when they are near. A member who worked offline for a day wrote over an old text all the same, and clocks differ.

- **Let `--settle` name whatever the machine has when it runs.** Built first. Between reading the two texts and settling them a person is asked, and a third text that arrives meanwhile went from sight with no word (found by the review on 2026-12-24).

## Evidence

The committed boards `texts-at-once`, `texts-title`, `texts-odd` and `texts-settled`, and 1,500 random boards in each run of the server's tests, on which the Go and the Rust half answer alike. The first try of the random boards found times written in two ways, in the harness and not in the rules.

Not measured: how often two people write one text at once. Our board has had few writers at a time.

## Consequences

- Two texts written on two machines that did not know of each other both stay, until somebody who read both says which stands. An edit without `--over` still takes the place of what is shown when it runs, which may have come after its writer last looked; the skill gives `--over` each time. In return a text can have two versions for as long as nobody settles it, and every reader is told.
- Each change of a text is 30 to 70 bytes longer.
- The rule is written twice, in Go and in Rust, as all rules of the board are.
- A member on an older Brigade sees the later text and no word of the other, and their next edit of it settles it without their knowing. The history has both.
- The board's app is given the versions and has to show them; until it does, an edit there leaves the others standing.
- A text of a project or a requirement is to use the same `over`.

## References

Work item 579, step 2, part 1; the plan's section "The text a change started from"; `internal/harness/workitem/texts.go` and `server/crates/brigade-board/src/versions.rs`; [what a member does](../team-member/use/work-items.md#when-two-people-change-one-text-at-once); [ADR 0066](0066-judge-an-act-on-the-folded-board-and-take-it-only-if-the-board-still-stands.md).
