# 0100. Let a settled text stay settled, and keep every earlier one readable in the app

- **Status:** Accepted
- **Date:** 2026-12-28
- **Supersedes:** none

## Context

When two people change one text at the same time, and neither had the other's, the board keeps both: the later one is shown, and the other stands beside it until somebody settles which one is to stand. A session shows both with `brigade work-item show <n> --beside` and settles them with `brigade work-item edit <n> --settle`.
The board's app was sent the second text and showed it nowhere, so somebody with no session never learned that there was one. The app now shows both and settles them (work item 719).

Every act of the app has an Undo, for a press that was wrong. A settling cannot have the same. It is a change written over every version that stood there, and nothing in the log says "these stand again": an Undo could write one text, under the name of whoever undid it, and the other would still be gone from the page.
What a wrong press costs is a colleague's words, which they may not have anywhere else. The app could not show them either: its history said "description changed" and never what the description had been.

## Decision

- **A settling in the app has no Undo.** The window says so before the press, by what becomes of the other text: "The other one leaves the board. It can still be read in the history." The first press of the key `z` afterwards says the same and puts nothing back; the next one is for what was done before the settling, as it is after any act that cannot be put back.
- **The app shows every text that a title, a description, a requirement or a project has had**, each with its writer and its time, latest first, with what each one brought underlined and a button that copies it. The words of the history that say a text was changed or settled lead there, and so does the notice after a settling.
- **A text that was kept word for word stays its writer's**, and is there once: whoever settled is named as who kept it. One written from both is the settler's own. One that was not kept says so, and one that still waits says that it is not settled yet.
- **What a text brought is told by the text its writer had before them**, which the change names, and by the one before it in time only where a change does not name one. Of two written at once, neither writer is said to have written, or taken away, what the other did.
- **The server gives them on request, a part at a time**, from the change files it has folded already. Nothing new is written to the board, and the frozen protocol and the frozen REST contract are as they were: the request `texts` is the app's own.

## Alternatives considered

- **An Undo that writes the board's old text again.** It brings back one of the two, under the wrong name, and says that it took the settling back.
- **A new rule of the board that lets versions stand again.** It would be written twice, in the command and in the server, and a Brigade from before would read such a change as an edit. That is a lot to carry for a press that is rare, when what matters of it is that no words are lost.
- **To say before the press that it cannot be undone, and no more.** True, and it leaves a colleague's words where only a session, or somebody who reads the board's files, can find them.
- **To put the texts into the answer for a work item.** Each could be as long as a description may be, for every work item that somebody opens, and nearly nobody asks for them.

## Evidence

The rules are held by `server/crates/brigade-board/tests/texts.rs`, and the pages by `server/app/test/both.test.ts` in Chromium, Firefox and WebKit. How often two people write one text at once on a real board was not measured: the board does not count it.

## Consequences

A wrong press in the window is put right by copying the other text out of the history and writing it again, under one's own name.

Whoever is let in to the board in a browser can now read there what somebody wrote over. That was in the files on every member's machine and in the history that `docs/security.md` promises them; the page names it now. A text written over is not a text deleted, and a secret that was once on the board has to be changed.

We would come back to this if people settle wrongly often enough to ask for an Undo.

## References

Work item 719, under the roadmap item 717; the advisor session's ruling of 2026-12-28 on it, that there is no Undo and that the text not kept can be read; [ADR 0066](0066-judge-an-act-on-the-folded-board-and-take-it-only-if-the-board-still-stands.md), on how the app's acts are taken; [Open the board in a browser](../team-member/use/board-in-a-browser.md).
