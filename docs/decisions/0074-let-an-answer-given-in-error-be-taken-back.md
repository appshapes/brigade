# 0074. Let an answer that was given in error be taken back, and nothing else

- **Status:** Accepted
- **Date:** 2026-12-25
- **Supersedes:** none

## Context

By [ADR 0070](0070-keep-a-projects-prd-on-the-board-apart-from-its-roadmap.md) a requirement holds because a person said so, and when something behind it changes the board asks whether it is still so. One answer to that, "still so", says that nothing changed and ends the question for the whole team.

A mark that was wrong could be corrected by a right one. A "still so" that nobody had meant could not be undone. QA found it on 2026-12-25: sessions gave that answer by themselves in up to 4 of 60 runs, and afterwards the question was gone on every machine, with only the history to say that it had ever been there. Nor could a mark be withdrawn by somebody who does not know what is true instead.

The board is a folder of change files that are never changed or deleted. Whoever undoes something writes one file more, and others may have written apart from it.

## Decision

1. **An answer can be taken back by its version**: a mark, a confirmation or a "still so", whoever gave it. It counts for nothing from then on, as if nobody had given it, and stays in the history. What it had answered is asked again.
2. **A "still so" goes with the mark it was said over**, because it says nothing by itself. Each one that goes is named, with whose it was, where the taking back is done and in the history.
3. **Taking back a correction puts back the mark it corrected**, because the correction then never was.
4. **A "still so" that was given later by somebody who had not heard of the taking back settles what they were asked, all of it and nothing more.** So every "still so" writes down the questions that its writer was asked. What the answer that was taken back had silenced was never put to them, and is asked. A mark given later counts whole, because it says how the product is, whatever was asked.
5. **A taking back is no answer and cannot be taken back.** Whoever regrets one says again whether the requirement holds.

## Alternatives considered

- **Answer again in place of taking back.** A new mark needs somebody who knows what is true now. The usual case is that nobody does, which is why the question must return.
- **Let a later "still so" count whole.** It is simpler, and it silences a question that its writer never saw. The rule of ADR 0070 is that a question more is right and a question less is not.
- **Work out what a later "still so" was asked from how the work stood.** It was built so first. A review found that it both silenced a question nobody had seen, when the work had changed otherwise since, and asked again what somebody had answered. What was asked is known only to the machine that asked it, so that machine writes it down.
- **Let a taking back be taken back.** Then what counts depends on a chain that people wrote apart from each other, and nobody can read from a page why it says what it says. Saying it again costs one command and leaves a name beside it.
- **Only the one who gave an answer may take it back.** The board vouches for no name, so it would stop only honest people.

## Evidence

- QA's runs of 2026-12-25 on Haiku 5.5 without the skill, over a board with a requirement in doubt: 4 of 60 sessions answered or confirmed by themselves at first, 0 of 60 after the command's words and the answer's name were changed. None in 60 does not say never.
- The shared boards `answers-taken-back` and `answers-taken-back-unheard` have 29 requirements for the points above, read alike by the Go and the Rust half; so are 1,500 random boards in a run, whose take-backs name real answers.
- A board on which an answer was taken back is held against the same board without the files of what was taken back, by a test in each half. On the first build of this, QA's same check found about 20 of 140 random boards at fault; on this one, 400 random histories of three machines in one run had none.

## Consequences

- A session that answered without its user's word undoes it with one command, and the skill tells it to, and to say so.
- **The plugin's and the server's first releases that offer marks both have to carry this.** A build that does not know the word passes over the file and goes on counting the answer, so one machine would ask and another would not.
- One question more is asked now and then: of somebody who said "still so" with good reason just when another took an earlier one back.
- If teams take back marks often, that would be a sign that the question is put badly, and a reason to look at its words before anything else.

## References

Work item 579; the plan `.context/plans/prd-and-roadmap.md`, "Taking an answer back"; [Take an answer back](../team-member/use/projects.md#take-an-answer-back).
