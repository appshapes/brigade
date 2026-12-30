// The boards of another tool whose work is on the team's board, in trial (work item 759): what the server says of them, by team, and what
// is said while one comes.

import type { BoardFollowed, FollowedAnswer } from "../shapes.ts";
import { count } from "./look.ts";
import type { Shown } from "./store.ts";

const its = new Map<string, FollowedAnswer>();
const listeners = new Set<() => void>();
const tells = (): void => {
  for (const listener of listeners) listener();
};
export const onFollowed = (listener: () => void): (() => void) => {
  listeners.add(listener);
  return () => void listeners.delete(listener);
};
/** What the server said last of a team's boards, or nothing before it did. */
export const followedOf = (team_ref: string): FollowedAnswer | undefined => its.get(team_ref);

/** What whoever brought a board in this tab is told once it is all here: how many of its cards are archived there, by the team and the board. */
const brought = new Map<string, { archived: number }>();
export const isBringing = (team_ref: string, board: string, archived: number): void => void brought.set(`${team_ref} ${board}`, { archived });

/** Takes what the server says now, and gives what there is to tell whoever brought a board that is here since. */
export function heardFollowed(team_ref: string, answer: FollowedAnswer): string[] {
  const said = answer.boards.filter(({ is }) => is === "here").flatMap((board) => {
    const its = brought.get(`${team_ref} ${board.id}`);
    return its && brought.delete(`${team_ref} ${board.id}`) ? [arrived(board, its.archived)] : [];
  });
  if (JSON.stringify(its.get(team_ref)) !== JSON.stringify(answer)) {
    its.set(team_ref, answer);
    tells();
  }
  return said;
}

const many = (n: number, one: string): string => (n === 1 ? `one ${one}` : `${count(n)} ${one}s`);

/** A board is here. */
export function arrived({ name, cards }: Pick<BoardFollowed, "name" | "cards">, archived: number): string {
  const rest = archived === 0 ? "" : archived === 1 ? " Its one archived card is on Trello still." : ` Its ${count(archived)} archived cards are on Trello still.`;
  return `${name} is here, with ${many(cards, "card")}.${rest}`;
}

/** How far one is that is on its way: nothing while the server has not begun to count. */
export const howFar = ({ cards, of }: Pick<BoardFollowed, "cards" | "of">): string | undefined =>
  of === undefined ? undefined : `${count(Math.min(cards, of))} of ${many(of, "card").replace(/^one/, "1")} ${of === 1 ? "is" : "are"} here.`;

/** Whether the server is at work on any of them. */
export const isMoving = (answer: FollowedAnswer | undefined): boolean => !!answer?.boards.some(({ is }) => is !== "here");

/** How many of the people are known from another tool. They come with a board first, so another number is the word that something comes. */
export const known = ({ people }: Pick<Shown, "people">): number => people.filter(({ elsewhere }) => !!elsewhere?.length).length;
