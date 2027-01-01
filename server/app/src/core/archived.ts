// What is said of the cards that were archived on a board of another tool before it came here (work item 768).

import type { BoardFollowed } from "../shapes.ts";
import { stopsBy } from "./followed.ts";
import { isCut } from "./in-step.ts";
import { count, tellsOf, TRELLO } from "./look.ts";

/** Whether there is a line for them: some are not here, or are on their way. */
export const isArchived = ({ archived }: BoardFollowed): boolean => archived !== undefined && (archived.there > 0 || archived.comes !== undefined);

/** The line for them. `isOne`: it is the only board that is here, so its name need not be said. */
export function archivedSaid(board: BoardFollowed, isYours: boolean, isOne = true): { title: string; says: string; isMoving?: true } {
  const { name, tool, archived = { here: 0, there: 0, can_come: 0 }, paused } = board;
  const t = tellsOf(board);
  const cards = (n: number): string => `${count(n)} ${t.old}${n === 1 ? "" : "s"}`;
  const of = isOne ? "" : ` of ${name}`;
  const { here, there, can_come, stays, comes, came } = archived;
  if (comes) {
    const far = `${count(comes.cards)} of ${count(comes.of)} ${comes.of === 1 ? "is" : "are"} here.`;
    const stops = stopsBy({ is: "arriving", ...(tool && { tool }), ...(comes.held && { held: comes.held }) });
    const rest = paused || isCut(board) ? `The rest comes once ${name} goes on.`
      : stops ? (stops.isStopped && !stops.isForOperator ? stops.is : `${stops.is} ${stops.then}`)
      : `The rest comes by itself${isYours ? ", also when you close this page" : ""}.`;
    return { title: `${t !== TRELLO && comes.of === 1 ? `One ${t.old}` : cards(comes.of)}${of} ${comes.of === 1 ? "is on its way" : "are on their way"}`, says: `${far} ${rest}`, isMoving: true };
  }
  const [theyWere, stay, them, these] = there === 1 ? ["It was", "stays", "it", "This one stays"] : ["They were", "stay", "them", "These stay"];
  const title = `${cards(there)}${of}`;
  if (can_come === 0 && stays === "most") return { title, says: `The ${count(here)} that changed last are here. ${these} ${t.at}.` };
  if (can_come === 0) return { title, says: `${there === 1 ? "It stays" : "They stay"} ${t.at}. The room that is left on the board here is kept for new work.` };
  // They can be tried again: whoever made one too large to be read can mend it there.
  if (there <= (came?.unread ?? 0)) return { title, says: `${there === 1 ? "It" : "They"} could not be read, and ${stay} ${t.at}.` };
  const brings = isYours ? "" : ` An owner of the team can bring ${them}.`;
  if (t !== TRELLO) return { title, says: `${there === 1 ? "It" : "They"} would have left the lists before the ${t.board} came, so ${there === 1 ? "it stays" : "they stay"} ${t.at}.${brings}` };
  // One that was made and archived there since the board came, before anybody looked, is among them too.
  return { title, says: `${theyWere} archived before ${there === 1 ? "it" : "they"} could come here, and ${stay} ${t.at}.${brings}` };
}

/** What an owner of the team is asked, and what a press does. */
export function archivedAsked(board: BoardFollowed, team: string) {
  const { name, archived = { here: 0, there: 0, can_come: 0 } } = board;
  const { at, board: whole, card, old } = tellsOf(board);
  const { here, there, can_come: many, stays } = archived;
  const left = there - many;
  const [one, all] = [many === 1, there === 1];
  return {
    asks: `Bring the ${board.tool === "jira" ? "finished work" : `${old}${all ? "" : "s"}`} of ${name} too?`,
    comes: `${one ? `One ${card} comes, with its` : `${count(many)} ${card}s come, each with its`} text and its comments. ${one ? "It is" : "They are"} work that has ended, so the lists of open work stay as they are. Everybody in ${team} can read ${one ? "it" : "them"} then, by search and on the board under Ended.`,
    stays: left > 0 ? [
      left === 1 ? `The one that changed longest ago stays ${at}.` : `The ${count(left)} that changed longest ago stay ${at}.`,
      stays === "most" ? `At most ${count(here + many)} ${old}s of a ${whole} can come.` : "The room that is left on the board here is kept for new work.",
    ] as const : undefined,
    after: `This cannot be undone. Once here, ${one ? "it stays" : "they stay"}, also if you let go of ${name}. Nothing changes ${at}.`,
    not: all ? "Leave it there" : "Leave them there",
    yes: one ? `Bring one ${card}` : `Bring ${count(many)} ${card}s`,
  };
}

/** How many of a board's work items they are, at the end of the sentence that says how many it has. */
export const ofArchived = ({ archived, cards, tool }: BoardFollowed): string => {
  const old = tellsOf({ tool }).old;
  const here = archived?.here ?? 0;
  return here === 0 ? "" : cards === 1 ? `, ${tool === "jira" ? "a" : "an"} ${old}` : here === 1 ? `, one of them from ${tool === "jira" ? "a" : "an"} ${old}` : `, ${count(here)} of them from ${old}s`;
};
