// Whether work that is made here goes on a board of another tool too, in trial (work item 762): nothing does before an owner of the team
// lets what changes here go to that board; then it goes by the team's switch for new work, or by what somebody said of the one item.

import type { BoardFollowed, Event, Item, ItemWhole, ListKey } from "../shapes.ts";
import { barOf } from "./in-step.ts";

/** Whether new work can go to a board. While the board waits, so does the work. */
export const takesNew = ({ is, writes, cut }: BoardFollowed): boolean => is === "here" && writes !== undefined && (cut === undefined || cut.is === "closed");

/** The board that new work goes to where nobody says another thing. */
export const usualOf = (boards: readonly BoardFollowed[]): BoardFollowed | undefined => boards.find((board) => board.new_work !== undefined && takesNew(board));

/** The first list there, where none stands for the one that the work is in here. */
export const otherList = ({ writes }: BoardFollowed, list: ListKey): string | undefined => (writes?.to && writes.to.lists[list] === undefined ? writes.to.first : undefined);

/** Where a work item goes that has no card yet. */
export interface Going {
  board: BoardFollowed;
  /** Nothing goes there now, for as long as that is so. */
  waits: boolean;
}
export function goingTo({ created_at }: Pick<Item, "created_at">, { goes_to: said, history }: Pick<ItemWhole, "goes_to" | "history">, boards: readonly BoardFollowed[]): Going | undefined {
  if (said && !said.board_id) return undefined;
  const board = said ? boards.find(({ id }) => id === said.board_id) : usualOf(boards);
  if (!board || !takesNew(board)) return undefined;
  // What was meant for it before the owner's yes stays here, as every change from before does.
  const [at, since] = said ? [saidAt(history), board.writes!.since] : [created_at, board.new_work!.since];
  if (at !== undefined && Date.parse(at) <= Date.parse(since)) return undefined;
  return { board, waits: !!(board.paused || board.cut || barOf(board)) };
}
/** When somebody put it on a board there last. Nothing where that was a moment ago, in this tab. */
const saidAt = (history: readonly Event[]): string | undefined => history.findLast(({ what }) => what.split("; ").some((one) => /^put it on (the board .+|a board elsewhere) too$/.test(one)))?.at;

/** Who reads what goes there, and where on that board it goes when no list there stands for its own. */
export const readBy = (board: BoardFollowed, list: ListKey): string => `Everybody who can read ${board.name} on Trello reads it too.${toOther(board, list)}`;
const toOther = (board: BoardFollowed, list: ListKey): string => {
  const other = otherList(board, list);
  return other ? ` It goes to ${other} there.` : "";
};

/** What becomes of a work item that is here already once it goes on one of these boards: who reads it then, its list there, its number and its comments. */
export function becomes({ list, number, comments }: Pick<Item, "list" | "number" | "comments">, boards: readonly BoardFollowed[]): string {
  const [only, ...others] = boards;
  if (!only) return "";
  const reads = others.length > 0 ? "Everybody who can read a board on Trello reads what goes there." : `On ${only.name}, everybody who can read that board reads it too.${toOther(only, list)}`;
  // The cards of a board that came beside another have numbers of their own here, and so has this one.
  const changes = number && boards.some(({ anew }) => !anew) ? ` It gets the number of its card then. ${number} goes on finding it.` : "";
  return reads + changes + (comments ? " Its comments so far stay here." : "");
}
