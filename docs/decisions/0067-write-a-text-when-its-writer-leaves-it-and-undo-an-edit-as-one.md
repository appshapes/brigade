# 0067. Write a text when its writer leaves it, and undo an edit as one

- **Status:** Accepted
- **Date:** 2026-12-24
- **Supersedes:** none

## Context

A title and a description are edited in the app where they stand, with nothing to press to save them (work item 602). So the app decides when a text goes to the board.

Each write of a text is one more change file that holds the whole text. It goes to every member's folder and stays there, sessions read it, and an account may write 64 MiB in an hour ([ADR 0066](0066-judge-an-act-on-the-folded-board-and-take-it-only-if-the-board-still-stands.md)). A description may be 64 KiB. A half-written sentence on the board is read by sessions as if it were meant. On the other side, somebody who writes in the app and then asks a session about the work item expects the session to know the text.

What is typed is not at risk between two writes: every key goes to the tab's own storage, which outlives a reload and a sign-in that ended.

## Decision

1. **A text is written at three moments**: when the person leaves the text; when they leave the window or the tab; and after 30 seconds without a key. Never at each short pause.
2. **Escape leaves the text and keeps it**, as a click somewhere else does. It throws nothing away.
3. **All that is written from entering a text to leaving it is one edit.** It is told of once, when the text is left, and one undo puts back the text from before the edit, with one write; what of it was not on the board yet does not come there any more. An edit also ends where somebody else's text comes in between and the person writes on from that one: an undo never takes away what somebody else wrote.
4. **A write names the text it goes on from**, and the next one names what that one put on the board. One write of a text is on its way at a time.
5. **While another text than that is on the board, nothing is sent** for as long as the person writes; a line says so. Both texts are shown when they leave theirs.
6. **The draft stays until the server has answered.** After a page is gone in the middle of a write, the text on the board says whether that write arrived, and the next page of the tab writes what did not, once it has that team's board open.
7. **An act goes out in a request that outlives its page**, as far as a browser allows that, 64 KiB. An edit carries the text from before beside the new one, so a description may be about half as long. For a longer one the browser asks before it closes the tab.
8. **Signing out waits for a write that is on its way**, five seconds at the most, and stops once when a text did not get to the board.

## Alternatives considered

- **Write at each short pause**, as editors for documents do. They send what changed, to readers who watch the page. Here each pause would be a whole text in every member's folder, and sessions would read the halves.
- **Write only when the text is left.** Somebody who writes for an hour, or goes to a session in another window and leaves the cursor where it is, would have a text that nobody else can see.
- **Escape takes back what was typed.** It is what a form does. With the text already on the board by then, taking it back would be one more write that nobody asked for, and a key pressed by habit would lose an hour's work. Undo does it, on purpose.
- **An undo for each write.** Where a write falls depends on when the person looked at another window, so the steps would mean nothing to them.
- **Keep Save and Cancel.** Nothing is ever half-written on the board. A text that somebody forgets to save is on nobody's board, and that was the reason for the work item.

## Evidence

All of 2026-12-24, against the app's stand-in server.

- **One long edit writes little**: twenty words with 20 seconds between two of them, seven minutes in all, wrote the description not once; the half minute after them wrote it once, and five more minutes without a key not again (`app.test.ts`).
- **What was typed arrives when the tab goes**: closed, left for another address and loaded again, in Chromium, Firefox and WebKit of Playwright, with nobody held back by a question. A text of 64,900 characters has the browser ask (`look.test.ts`).
- **An agent's two reviews found 22 faults** in the first two versions, eight of which lost a text or a click: a press moves away from under the pointer when leaving a text changes the page, and an undo, a refusal and another person's text each meet a write that is still on its way. The tests that hold their mends are the last group of `app.test.ts`.
- Not measured: how often people leave a window while they write, and so how many writes an edit has in a team's use.

## Consequences

- A session can read a text that its writer has not finished, when they looked at another window in the middle of it.
- Leaving the text by accident writes it. Undo is the way back.
- A description that somebody edits all day, going back and forth between windows, is written each time it has changed. When a team's board grows by that, the third moment and the second are what to look at.
- A description of more than about 30,000 bytes can be lost from the board, never from the tab, by whoever closes the tab over the browser's question.

## References

Work item 602, whose comments have the advisor's rulings; `server/app/src/page/keeping.ts`; [Open the board in a browser](../team-member/use/board-in-a-browser.md); ADRs [0063](0063-serve-the-app-from-the-servers-own-binary.md) and [0066](0066-judge-an-act-on-the-folded-board-and-take-it-only-if-the-board-still-stands.md).
