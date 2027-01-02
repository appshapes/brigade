// Whether work that is made here goes on a board of another tool too, in trial (work item 762): nothing does before an owner of the team
// lets what changes here go to that board; then it goes by the team's switch for new work, or by what somebody said of the one item.

import type { BoardFollowed, Item, ItemWhole, ListKey } from "../shapes.ts";
import { goingOf } from "./files-go.ts";
import { aKind, barOf } from "./in-step.ts";
import { count } from "./look.ts";
import { listed } from "./project.ts";

/** Whether new work can go to a board. While the board waits, so does the work. In a space of Jira it becomes a work item of one type, which Brigade may make there. */
export const takesNew = ({ tool, is, writes, cut }: BoardFollowed): boolean => is === "here" && writes !== undefined && (cut === undefined || cut.is === "closed") && (tool !== "jira" || (writes.new_as !== undefined && !writes.lacks?.includes("make")));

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
export function goingTo({ created_at }: Pick<Item, "created_at">, { goes_to: said, goes_to_at }: Pick<ItemWhole, "goes_to" | "goes_to_at">, boards: readonly BoardFollowed[]): Going | undefined {
  if (said && !said.board_id) return undefined;
  const board = said ? boards.find(({ id }) => id === said.board_id) : usualOf(boards);
  if (!board || !takesNew(board)) return undefined;
  // What was meant for it before the owner's yes stays here, as every change from before does. What was said in this tab a moment ago has no time yet.
  const [at, since] = said ? [goes_to_at, board.writes!.since] : [created_at, board.new_work!.since];
  if (at !== undefined && Date.parse(at) <= Date.parse(since)) return undefined;
  return { board, waits: !!(board.paused || board.cut || barOf(board)) };
}
/** Who reads what goes there, and where on that board it goes when no list there stands for its own. */
export const readBy = (board: BoardFollowed, list: ListKey): string =>
  board.tool === "jira" ? `Everybody who can read ${board.name} in Jira reads it too, and that can be your whole company.${asWhat(board)}` : `Everybody who can read ${board.name} on Trello reads it too.${toOther(board, list)}`;
/** The same where it can go to several of them. */
export const readByAny = (tool: BoardFollowed["tool"]): string =>
  tool === "jira" ? "Everybody who can read a space in Jira reads what goes there, and that can be your whole company." : "Everybody who can read a board on Trello reads what goes there.";
/** What it becomes in a space, where the server has read what that is called. */
const asWhat = ({ writes }: BoardFollowed): string => (writes?.new_as?.name ? ` It becomes ${aKind(writes.new_as.name)} there.` : "");
const toOther = (board: BoardFollowed, list: ListKey): string => {
  const other = otherList(board, list);
  return other ? ` It goes to ${other} there.` : "";
};

/** The choice that has it go there, beside "Only here". */
export const thereToo = ({ tool, name }: Pick<BoardFollowed, "tool" | "name">): string => `${tool === "jira" ? "In" : "On"} ${name} too`;

/** What becomes of a work item that is here already once it goes on one of these boards: who reads it then, its list there, its number, its comments and its files. `hasFiles`: the team has files on. */
export function becomes({ list, number, comments, files }: Pick<Item, "list" | "number" | "comments" | "files">, boards: readonly BoardFollowed[], hasFiles = true): string {
  const [only, ...others] = boards;
  if (!only) return "";
  const isJira = only.tool === "jira";
  const reads = others.length > 0 ? readByAny(only.tool) : isJira ? `In ${only.name}, everybody who can read that space reads it too, and that can be your whole company.${asWhat(only)}` : `On ${only.name}, everybody who can read that board reads it too.${toOther(only, list)}`;
  // The cards of a board that came beside another have numbers of their own here, and so has this one.
    const changes = number && boards.some(({ anew }) => !anew) ? ` It gets ${isJira ? "its key from Jira" : "the number of its card"} then. ${number} goes on finding it.` : "";
  // No file goes to Jira.
  const its = files ? takesAlong(files, boards, hasFiles && !isJira) : undefined;
  const stay = its?.stay ? `${its.says}${comments ? ", and its comments so far" : ""}.` : (its?.says ?? "") + (comments ? " Its comments so far stay here." : "");
  return reads + changes + stay;
}
/**
 * Whether its files go onto the card too, or `stay` on every one of the boards; the sentence is open then for what stays as well. That one is too
 * large there is known once it was tried, and is said under the files then. Right after the server started it is not known yet where files go, and none goes where the team has files off.
 */
function takesAlong(files: number, boards: readonly BoardFollowed[], hasFiles: boolean): { says: string; stay: boolean } {
  const isOne = files === 1;
  const its = isOne ? "file" : `${count(files)} files`;
  const goes = `its ${its} ${isOne ? "goes" : "go"} onto the card too.`;
  if (hasFiles && boards.some(({ files }) => !files)) return { says: ` I${goes.slice(1, -1)} if an owner of the team lets files go there.`, stay: false };
  const to = boards.filter((board) => goingOf(board) === "goes");
  if (to.length === 0) return { says: ` Its ${its} ${isOne ? "stays" : "stay"} here`, stay: true };
  if (to.length === boards.length) return { says: ` I${goes.slice(1)}`, stay: false };
  const others = boards.filter((board) => !to.includes(board));
  const [rest, isOneBoard] = others.length === 1 ? [others[0]!.name, true] : ["The others", false];
  const none = isOne ? `${isOneBoard ? "does" : "do"} not get it` : `${isOneBoard ? "gets" : "get"} none of them`;
  return { says: ` On ${listed(to.map(({ name }) => name))} ${goes} ${rest} ${none}.`, stay: false };
}
