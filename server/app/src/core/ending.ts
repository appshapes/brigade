// The comment that was written when a work item was moved to the list for finished work. In a long one it can stand far down, with
// more after it. That it was written then is all the board knows: whether it says how the work ended is for its reader to see.

import type { Comment, Event, Frame, ItemWhole, List } from "../shapes.ts";

/** With fewer comments than this it is found by the eye. */
const LONG = 5;
/** This near the move it was written with it. On our own board 301 of the 312 that are done have one, most of them within ten seconds. */
const NEAR = 10 * 60_000;

export interface AtMove {
  comment: Comment;
  /** How many comments the page has below it. */
  after: number;
}

const time = ({ at }: Comment | Event): number => Date.parse(at);
const isBySame = (one: Comment, other: Event): boolean => (one.by_id ?? one.by) === (other.by_id ?? other.by) && one.session === other.session;

/** The last move of a work item, when it went to this list. */
function moveTo(history: readonly Event[], list: List | undefined): Event | undefined {
  const said = ({ what }: Event) => `; ${what}; `;
  const last = history.findLast((event) => said(event).includes("; moved to "));
  // What this page did itself is not in the history before the server's answer: until then the last move there is another one.
  return last && list && said(last).includes(`; moved to ${list.name}; `) ? last : undefined;
}

/** That comment of a long work item that is done, where others stand after it. */
export function commentAtMove({ stands, list, comments, history }: Pick<ItemWhole, "stands" | "list" | "comments" | "history">, { lists, finished_list }: Pick<Frame, "lists" | "finished_list">): AtMove | undefined {
  if (stands !== "done" || list !== finished_list || comments.length < LONG) return undefined;
  const move = moveTo(history, lists.find(({ key }) => key === list));
  if (!move) return undefined;
  // In the order of the page. A decision is no word on the move: it stands on the page as what it is.
  const all = [...comments].sort((a, b) => time(a) - time(b));
  const near = all.filter((one) => !one.decision && isBySame(one, move) && Math.abs(time(one) - time(move)) <= NEAR);
  const comment = near.findLast((one) => time(one) <= time(move)) ?? near[0];
  const after = comment ? all.length - 1 - all.indexOf(comment) : 0;
  return comment && after > 0 ? { comment, after } : undefined;
}
