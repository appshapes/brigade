// Entries on the work items of the test server at the times that a test says, as the timeline draws them.

import type { Board, Whole } from "../standin/board.ts";

export interface Entry {
  on: Whole;
  at: string;
  /** Which of the board's people, and in which session: none for what was done in the app. */
  by?: number;
  session?: string | undefined;
  /** What was changed, or the text of a comment. */
  what?: string;
  text?: string;
}

/** Puts them into the histories, which stay in the order of time. */
export function writes(board: Board, ...entries: Entry[]): void {
  for (const { on, at, by = 0, session, what = "commented", text } of entries) {
    const person = board.people[by]!;
    const whole = board.held.get(on.id)!.whole;
    const said = { at, by: person.name, by_id: person.id, ...(session && { session }) };
    whole.history.push({ ...said, what });
    if (what.split("; ").includes("commented")) whole.comments.push({ ...said, text: text ?? "It is so." });
    whole.history.sort((a, b) => Date.parse(a.at) - Date.parse(b.at));
    whole.comments.sort((a, b) => Date.parse(a.at) - Date.parse(b.at));
  }
}

/** Open work items of a board, in the order of their numbers. */
export const openOnes = (board: Board, many: number): Whole[] =>
  [...board.held.values()].map(({ whole }) => whole).filter(({ kind, state }) => !kind && state === "open").slice(0, many);
