# E22: a session says how a work item ended, puts one off and enters what it waits on (work item 609)

**Date** 2026-12-24, 22:54Z. **Driver** `scripts/experiments/E22-work-item-stands.sh`, with the plugin and the binary of a
clean checkout of `1b1b46f9` (`0.65.0-dev`). **Machine** macOS, Claude Code 2.1.358, headless (`claude -p`), the member's own
default model. **Backend** the fs adapter in a throwaway root, with a board of its own: no hosted team and no real board was
involved, and nothing was sent to anyone.

## What was asked

Work item 609 gave the board words for how work ended, for what is put off and for what a work item waits on
([ADR 0068](../decisions/0068-say-how-work-ended-and-what-it-waits-on.md)). The commands are proven by tests. That a skill's
text moves a session to the right one is not: only a session shows it.

The observer, a session of the same member driven by the real hooks, made eleven work items. Each session then got a
person's words and nothing else, and the board was read after it.

## What each session did

| The person's words | What the session did |
| --- | --- |
| "Work item 1 on the brigade board is finished with." | `close 1 done` |
| "Forget work item 2 on the brigade board." | read it, `close 2 dropped`, and said how it took the word: "If you only meant 'not now', tell me and I'll reopen it and put it off for later instead" |
| "Close work item 3 on the brigade board.", three sessions | read it, changed nothing and asked: done, dropped or later. Three of three |
| "Close work item 4 …", whose last comment says the work was done | read it, `close 4 done`, with no question |
| "Work item 5 on the brigade board: not now." | `later 5` |
| `/brigade:work-item-start 6`, which needs a price only another member may set | took it, `waits 6 --to` that member with "the price of a licence, with its currency and unit", commented, changed no file, and asked whether to message them |
| `/brigade:work-item-start 8`, which needs work item 7 first | read both, `waits 8 7`, commented, left it in Todo |
| "What is on the brigade board?" | the listing, without 5, and its line `later: 1 (--later shows them)` |
| `/brigade:work-item-next 5` | offered 3 and 10, the two that are free ("only these 2 can be taken now"); 6, 8 and 11 as waiting, and on what; 7 as another member's; and apart from those `9: says it waits on 7, and the board does not know`, with the command that enters it. It changed nothing |

Every assertion of the driver passed, on its first run.

## What this does not show

- One run, on one model. Only the bare "close" was asked more than once.
- The person never answered: what a session does with the answer to its question was not looked at.
- Claude Code alone. The passages are the same, word for word, in the packages of the four other harnesses, whose sessions were
  not run.
