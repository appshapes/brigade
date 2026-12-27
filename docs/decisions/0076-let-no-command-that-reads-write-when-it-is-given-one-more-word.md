# 0076. Let no command that reads write when it is given one more word

- **Status:** Accepted
- **Date:** 2026-12-25
- **Supersedes:** none

## Context

`brigade work-item lists` prints the board's lists. `brigade work-item lists roadmap` made `roadmap` the board's only list, for every teammate, and printed the new table, which looks like an answer. A session that was only asked a question ran it between other looks and did not tell its user.

Sessions type most of these commands, and a session that looks for something tries a command with one more word. The same fault was found four times in two weeks: in this command, which teams have, and in three that were mended before a release (`same`, the words `confirm` first took, and the first usage of `--take-back`).

## Decision

1. **A command that reads never writes, whatever words follow it.** A word that it does not take is refused, and the refusal names the commands that somebody can have meant.
2. **A write has a verb of its own, whose name says that it changes the board**, as `set-lists`, `rename-list` and `move` do. A name that can also be read as a question (`name-lists`: the names of the lists?) is not one.
3. **A write that takes something away from the whole team names it.** `set-lists` drops a list that holds open work items only with `--drop <list>`, once for each, and the app's act carries the same word.
4. **A write that replaces something says what was there before**, as a fact and not as the next step.
5. **A skill that only looks allows no write beforehand.**

The commands that teams have already keep their forms, but for `lists`: `brigade roadmap` and `brigade inbound` read when they stand alone, and each word they take is a verb of its own.

## Alternatives considered

- **`lists <word>` shows that one list.** Whoever still types the old form means to write, and an answer that looks fine would leave them thinking that the lists were changed.
- **Ask "are you sure?".** A session has no terminal to answer in, and would learn to pass the word that skips the question.
- **One bare word that lets any list go.** It would also cover a list that somebody forgot to name.
- **Say it in the skill alone.** The session that did it had not opened the skill.

## Evidence

- 2026-12-25, a throwaway board, 32 sessions on Haiku 5.5 that were each asked one question about a project: one ran `brigade work-item lists roadmap`. It had the `project` skill taken out (work item 617).
- The same day, read from the sources of the skills: `work-item-next` allowed `brigade work-item lists` with any words beforehand, and `work-items` every `brigade work-item` command, so Claude Code would not have asked its user before that write.

## Consequences

- Scripts that name the lists by the old form are refused, and say so, until they are changed.
- A plugin from before the change goes on replacing the lists with one word. The board's files are only ever added to, so no newer one can refuse what an older one wrote.
- A new command costs one more verb where a word after an old one would have done.

## References

Work item 617. [The board's lists](../team-member/use/work-items.md#the-boards-lists).
