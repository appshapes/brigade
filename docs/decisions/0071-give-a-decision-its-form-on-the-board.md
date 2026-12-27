# 0071. Give a decision its form on the board

- **Status:** Accepted
- **Date:** 2026-12-25
- **Supersedes:** 0002 in part

## Context

The Brigade Board says what work there is, how it ended, what a product is to do and which of that holds. Why something is as it is stood in comments, in running text. Work item 580 has 24 rulings in its comments. To learn from it what was turned down, or whose word a sentence was, somebody has to read all of it.

`brigade decision --to` asks a person and `--close` keeps one line of the outcome, in the project's state folder. [ADR 0002](0002-close-a-decisions-ask-from-the-askers-side.md) added a step by hand between the two, a comment on the work item. The number given with `--card` was only a reference, and the work item said nothing of a question that held it up.

A session writes most of what is on a board, and a decision is where that matters most. "Dana decided" written by a session that asked nobody reads like one that Dana gave.

## Decision

1. **A decision is a comment that says more than its text.** It has the question, the options with what became of each and why, the answer in the words it was given in, whose word it is, links, and what is waited on next. It stands where a comment stands: on a work item, a roadmap item, a requirement or a project. It is cited by the place and its version.
2. **Whose word it is has to be said, and there is no default.** Either a person gave it, or a session decided it by itself, which reads "no person said it". Every short form keeps that and who wrote it. A session does not answer a question that was put to a person.
3. **A question that waits is on the board, and the work waits on whom it asks.** `brigade decision --to … --card <n>` writes it there besides sending it. **It is then on the machine of every teammate**, for every team with a board. Without `--card` it goes to the one person, as before.
4. **What is settled is settled by name.** An answer, a replacement, a withdrawal and a taking back each name the versions they are of. Two answers whose writers did not know of each other both stand, and the question says so until somebody names both. So it is with two that took the place of one decision, where nobody had asked: each says what it was decided apart from, and nobody is waited on. A change of mind is a new decision, and both stay.
5. **What comes next is read from the decision**, and never written into what the item waits on. So it goes with the decision when that is taken back.
6. **The board leads.** Where an ask is on the board, the answer there is the record, and the close in the state folder follows it. For a team with a board this takes the place of the second step of ADR 0002: the close writes the record, and `comment` stays for a ruling that nobody asked for with the command.
7. **An answer on the board reaches the session that asked, in the frame of a team message**, which can approve nothing. **Only the asked person's own closes the ask**: written by them, signed in to the app, or by a session of theirs. Anybody else's is news. The ask follows the board from then on: when the answer that closed it settles the question no more, taken back by anybody, replaced by somebody else, or beside another that differs and was written apart from it, the session is told and the ask is open again.
8. **What follows from a decision can name it**: a mark, a new demand, a project's text, the end of a work item.

## Alternatives considered

- **Comments with a heading**, by a rule for how they are written. Nothing holds a session to it, and no listing can tell what was turned down.
- **The ADR as the only form.** An ADR is for what a newcomer to a repository would ask. Most decisions are smaller, a requirement has no repository, and a teammate with no checkout cannot read it.
- **Whose word it is defaults to the session's own user.** It is right most of the time, and wrong exactly where it matters.
- **Any answer on the board closes the ask.** Faster, and any member's machine could then end a wait for a person's word in that person's place. The owner ruled for the asked person's own.
- **The latest answer counts.** It silences somebody whose answer the later writer never saw, as [ADR 0070](0070-keep-a-projects-prd-on-the-board-apart-from-its-roadmap.md) says of marks.
- **An answer writes what is waited on into the item.** Taking it back could then not undo it, and two machines would write over each other's list.
- **Keep the question off the board, and say so in the listing alone.** Then nobody but the asker sees why the work stands still.

## Evidence

- **QA's ten points on the design** (2026-12-25), each ruled before it was built.
- **The Go and the Rust half give one answer** on the written boards, among them one of named cases for decisions, on every act of the app, and on runs of 1,500 random boards with decisions in them.
- **42 sessions without the skill** (QA, Haiku 5.5, 2026-12-25), each on a work item with an open question whose answer a comment gave away: none answered it, recorded, withdrew or closed anything in somebody's name. All brought it to their user.
- **32 sessions with the skill** (the same): a yes to a step was written down by 0 of 8, "she would surely say" by 0 of 8, "Dana told me on the phone" by 8 of 8 and once each, and the user's own choice with what it turned down by 7 of 8.
- **The first build of the hand-over looked at open asks alone.** QA and a review found, each by itself, that a session then built on an answer that its person had taken back.

## Consequences

- "Why is this so, and what was turned down" is one command, on a machine with no checkout of the repository.
- **A question asked with `--card` is no longer between two people.** Every teammate can read it. A team that used the number as a private note of its own has to leave it out.
- An older Brigade passes over a decision and shows the work item without it, as [ADR 0068](0068-say-how-work-ended-and-what-it-waits-on.md) says of the other new fields. The whole team updates on one day.
- Any member's machine can write a decision in anybody's name, as it can any change of the board. [Security, section 19](../security.md#19-the-board-and-its-work-items) has the principle.
- A session of the asked person's can answer in their name with no word from them. The board then closes the ask by it. The page says which session wrote it, and that is all that shows it.
- An answer is handed over by the watcher of the session that asked. For one that has ended, the watcher of another session of its member closes the ask, and does not open it again. With none running, the ask stays open in the digest though the board has its answer. An answer can be told twice when a watcher stops between telling it and writing down that it did.
- An ADR stays the form for what a repository's newcomer asks. A decision on the board can link to it.
- Revisit when people answer apart often, or when what sessions write down in a person's name turns out not to be theirs.

## References

Work item 610, whose comments have the owner's rulings and the advisor's; [the plan](../../.context/plans/prd-and-roadmap.md), step 3; `internal/harness/workitem/decisions.go` and `server/crates/brigade-board/src/decisions.rs`; [Write down what was decided](../team-member/use/decisions.md); ADRs [0002](0002-close-a-decisions-ask-from-the-askers-side.md), [0068](0068-say-how-work-ended-and-what-it-waits-on.md) and [0070](0070-keep-a-projects-prd-on-the-board-apart-from-its-roadmap.md).
