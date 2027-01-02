// The boards of another tool whose work is on the team's board, in trial (work item 759): what the server says of them, by team, and what
// is said while one comes.

import { Failed } from "./ask.ts";
import type { BoardFollowed, BoardTold, FollowedAnswer, OfBoard } from "../shapes.ts";
import { wereCopies } from "./copies.ts";
import { count, tellsOf, TRELLO } from "./look.ts";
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
const clocks = new Map<string, number>();
/** How far the server's clock is ahead of this one's. */
export const clockOf = (team_ref: string): number => clocks.get(team_ref) ?? 0;
/** What the server said last of a team's boards, or nothing before it did. */
export const followedOf = (team_ref: string): FollowedAnswer | undefined => its.get(team_ref);

export const NO_COLOURS: Readonly<Record<string, string>> = {};
const colours = new Map<string, Readonly<Record<string, string>>>();
/** The colours that the tags have there: the same object until they change. */
export const coloursOf = (team_ref: string): Readonly<Record<string, string>> => colours.get(team_ref) ?? NO_COLOURS;

/** Whether the server says something else than it did: that its clock went on is nothing. */
export const isNews = (team_ref: string, { now: _, ...answer }: FollowedAnswer): boolean => {
  const { now: __, ...had } = its.get(team_ref) ?? {};
  return JSON.stringify(had) !== JSON.stringify(answer);
};
const failures = new Map<string, string>();
/** Why the server has not said it, where it was asked last and did not. */
export const failureOf = (team_ref: string): string | undefined => failures.get(team_ref);
export function notHeard(team_ref: string, why: string): void {
  if (failures.get(team_ref) === why) return;
  failures.set(team_ref, why);
  tells();
}

/** The tool whose work is here, as a team follows one: Trello where there is none. */
export const toolOf = (answer: Pick<FollowedAnswer, "boards"> | undefined): "trello" | "jira" => (answer?.boards[0]?.tool === "jira" ? "jira" : "trello");

/** Whether something more of that tool can come: a team follows one tool, and so many spaces of Jira. */
export const canCome = (tool: "trello" | "jira", answer: Pick<FollowedAnswer, "boards" | "most"> | undefined): boolean =>
  !answer?.boards.length || (toolOf(answer) === tool && answer.boards.length < (answer.most ?? Infinity));

/** What an act on a board that is here says of which it is. */
export const askOf = (team_ref: string, { id, tool }: { id: string; tool?: BoardFollowed["tool"] | undefined }): OfBoard => ({ team_ref, board: id, ...(tool === "jira" && { tool: "jira" }) });

/** What whoever brought a board in this tab is told once it is all here: how many of its cards are archived there, by the team and the board. */
const brought = new Map<string, { archived: number }>();
export const isBringing = (team_ref: string, board: string, archived: number): void => void brought.set(`${team_ref} ${board}`, { archived });
/** The server refused it. */
export const isNotBringing = (team_ref: string, board: string): void => void brought.delete(`${team_ref} ${board}`);

/** The boards whose archived cards somebody has come too, in this tab, and when some of them came before. */
const archived = new Map<string, string | undefined>();
export const isBringingArchived = (team_ref: string, { id, archived: its }: BoardFollowed): void => void archived.set(`${team_ref} ${id}`, its?.came?.at);
/** The server refused it. Where nobody knows whether it did, they can come all the same. */
export const isNotBringingArchived = (team_ref: string, board: string, error: unknown): void => {
  if (error instanceof Failed && error.reason !== undefined) archived.delete(`${team_ref} ${board}`);
};
/** What whoever pressed for them is told once they are here. */
function archivedCame(team_ref: string, board: BoardFollowed): string[] {
  const { id, name, archived: its } = board;
  const { old, at } = tellsOf(board);
  const key = `${team_ref} ${id}`;
  if (!its?.came || !archived.has(key) || archived.get(key) === its.came.at) return [];
  archived.delete(key);
  const { items, of } = its.came;
  if (items === 0) return [of === 1 ? `The ${old} of ${name} did not come. It was deleted ${at}, or could not be read.` : `None of the ${old}s of ${name} came. They were deleted ${at}, or could not be read.`];
  return [items === 1 ? `1 ${old} of ${name} is here. It is on the board under Ended.` : `${count(items)} ${old}s of ${name} are here. They are on the board under Ended.`];
}

/** Takes what the server says now, and gives what there is to tell whoever brought a board that is here since. */
export function heardFollowed(team_ref: string, answer: FollowedAnswer): string[] {
  const said = [...broughtCame(team_ref, answer), ...answer.boards.filter(({ is }) => is === "here").flatMap((board) => archivedCame(team_ref, board))];
  // It says none at all while it has not read them, as after a start.
  if (answer.boards.length === 0) colours.delete(team_ref);
  else if (answer.colours && JSON.stringify(answer.colours) !== JSON.stringify(coloursOf(team_ref))) colours.set(team_ref, answer.colours);
  clocks.set(team_ref, Date.parse(answer.now) - Date.now());
  if (failures.delete(team_ref) || JSON.stringify(its.get(team_ref)) !== JSON.stringify(answer)) {
    its.set(team_ref, answer);
    tells();
  }
  return said;
}

/** What whoever brought boards in this tab is told: of those that came by one press one sentence, once the last of them is here. */
function broughtCame(team_ref: string, { boards, workspace, is_whole }: FollowedAnswer): string[] {
  const mine = boards.filter(({ id }) => brought.has(`${team_ref} ${id}`));
  return [...new Set(mine.map(({ since }) => since))].flatMap((since) => {
    const its = mine.filter((one) => one.since === since);
    // One that cannot go on is no reason to say nothing of the others.
    if (its.some((one) => one.is === "arriving" && !stopsBy(one)?.isStopped)) return [];
    const here = its.filter(({ is }) => is === "here");
    const archived = here.map(({ id }) => brought.get(`${team_ref} ${id}`)!.archived).reduce((sum, one) => sum + one, 0);
    for (const { id } of here) brought.delete(`${team_ref} ${id}`);
    if (here.length < 2) return here.map((one) => arrived(one, archived));
    const cards = here.reduce((sum, one) => sum + one.cards, 0);
    return [is_whole && workspace && here.length === boards.length ? arrived({ name: workspace, cards }, archived, here.length) : severalCame(here.length, cards, archived)];
  });
}
const stillThere = (archived: number): string => (archived === 0 ? "" : archived === 1 ? " One archived card is on Trello still." : ` ${count(archived)} archived cards are on Trello still.`);
const severalCame = (boards: number, cards: number, archived: number): string => `${count(boards)} boards are here, with ${many(cards, "card")}.${stillThere(archived)}`;

const many = (n: number, one: string): string => (n === 1 ? `one ${one}` : `${count(n)} ${one}s`);

/** A board is here, or a workspace with so many. */
export function arrived({ name, cards, tool, space }: Pick<BoardFollowed, "name" | "cards" | "tool" | "space">, archived: number, boards?: number): string {
  if (boards !== undefined) return `${name} is here: ${count(boards)} boards with ${many(cards, "card")}.${stillThere(archived)}`;
  const { card, old, at } = tellsOf({ tool });
  // Of a space, what was finished lately has come: what is there still is not all of what it finished.
  const rest = archived === 0 ? "" : tool === "jira" ? ` ${archived === 1 ? `One ${old} is` : `${count(archived)} ${old}s are`} ${at} still.` : archived === 1 ? ` Its one ${old} is ${at} still.` : ` Its ${count(archived)} ${old}s are ${at} still.`;
  return `${name} is here, with ${many(cards, card)}.${wereCopies({ space }, true)}${rest}`;
}

/** What is told of in one line: a board, or all of those that came with a workspace by one press. */
export interface ToldOfOne extends BoardTold {
  /** How many they were. */
  boards?: number;
}
export function toldInOne(all: readonly BoardTold[]): ToldOfOne[] {
  const lines = new Map<string, ToldOfOne>();
  for (const one of all) {
    const key = one.is === "archived" ? `${one.id} archived` : one.with && one.is !== "let_go" ? `${one.with.workspace} ${one.with.since}` : one.id;
    const had = lines.get(key);
    if (!had) lines.set(key, { ...one, id: key });
    else lines.set(key, { ...had, id: key, name: one.with!.workspace, is: "came", at: had.at > one.at ? had.at : one.at, items: had.items + one.items, boards: (had.boards ?? 1) + 1 });
  }
  return [...lines.values()];
}

/** What happened to a board last, behind the name of whoever pressed for it; nothing for a word that this page does not know. */
export function happened({ is, items, tool, boards }: Pick<ToldOfOne, "is" | "items" | "boards"> & Partial<Pick<BoardTold, "tool">>): string | undefined {
  if (boards !== undefined) return `brought it here · ${count(boards)} boards, ${items === 1 ? "1 work item" : `${count(items)} work items`}`;
  const work = items === 1 ? "1 work item" : `${count(items)} work items`;
  const beside = (words: string) => (items > 0 ? ` · ${words}` : "");
  switch (is) {
    case "came": return `brought it here${beside(work)}`;
    case "archived": return `brought its ${tool === "jira" ? "finished work" : "archived cards"} too${beside(work)}`;
    case "came_again": return `brought it here again${beside(work)}`;
    case "let_go": return `let go of it${beside(`${work} ${items === 1 ? "stays" : "stay"} here`)}`;
    default: return undefined;
  }
}

/** How far one is that is on its way: nothing while the server has not begun to count. */
export const howFar = ({ cards, of, tool }: Pick<BoardFollowed, "cards" | "of" | "tool">): string | undefined =>
  of === undefined ? undefined : `${count(Math.min(cards, of))} of ${many(of, tellsOf({ tool }).card).replace(/^one/, "1")} ${of === 1 ? "is" : "are"} here.`;

/** How long after an answer it is asked for again: often while cards come in, and less and less while none do. */
export const SOON = 1500;
export const LATER = 60_000;
const SELDOM = 15_000;
/** Whoever looks at the page of the tool sees within a few seconds what changed. */
const WATCHED = 10_000;
export function nextIn(answer: FollowedAnswer, isNews: boolean, before: number, isWatched = false): number {
  const next = ofMoving(answer, isNews, before);
  return isWatched && answer.boards.length > 0 ? Math.min(WATCHED, next) : next;
}
function ofMoving(answer: FollowedAnswer, isNews: boolean, before: number): number {
  // The archived cards of one that is here come as a board does.
  const past = ({ paused, cut, archived }: BoardFollowed) => (!paused && !cut && archived?.comes ? [{ is: "arriving", held: archived.comes.held }] : []);
  const moving = answer.boards.flatMap((board): Moving[] => (board.is === "here" ? past(board) : [board]));
  if (moving.length === 0) return LATER;
  // The server itself tries one that it could not go on with after a minute at the earliest.
  if (moving.every((one) => stopsBy(one)?.isStopped)) return LATER;
  if (moving.every(({ held }) => held)) return SELDOM;
  return isNews ? SOON : Math.min(SELDOM, Math.max(SOON, before) * 1.5);
}
/** And how long after it was not answered. */
export const againIn = (wait: number | undefined, failures: number): number => Math.min(LATER, Math.max(wait ?? 0, SOON * 2 ** Math.min(failures, 6)));

interface Stops {
  /** What is so. */
  is: string;
  /** What comes of it by itself, or what can be done, which is the owner's. */
  then: string;
  /** Whether nothing more comes until somebody did something. */
  isStopped: boolean;
  /** Letting go mends nothing: it is for whoever runs the server. */
  isForOperator?: boolean;
}

const BY_ITSELF = "It is tried again by itself.";
const ONCE_MORE = "let go of it here and bring it again";
type Moving = Pick<BoardFollowed, "is" | "tool"> & { held?: BoardFollowed["held"] | undefined };
/** Why a board that is on its way does not go on. */
export function stopsBy({ held, is, tool: of }: Moving): Stops | undefined {
  if (is !== "arriving" || held === undefined) return undefined;
  const t = tellsOf({ tool: of });
  const { tool, at, board, card, that } = t;
  const stopped = (is: string, then: string): Stops => ({ is, then, isStopped: true });
  const waits = (is: string, then = BY_ITSELF): Stops => ({ is, then, isStopped: false });
  switch (held) {
    // A space that was deleted, moved to the bin or closed to Brigade looks the same.
    case "gone": return t === TRELLO
      ? stopped("Brigade is not on that board on Trello any more.", `Add it there again, then ${ONCE_MORE}: the rest comes then.`)
      : stopped(`Brigade cannot open that ${board} ${at} any more.`, `We see only that, and not why. If it is still there, let Brigade into it again, then ${ONCE_MORE}: the rest comes then.`);
    case "added_again": return stopped(`Brigade was taken off that ${board} ${at} and added again.`, `To go on, ${ONCE_MORE}.`);
    case "lists_changed": return stopped(`The lists on the board here changed before the first ${card} came.`, `To go on, ${ONCE_MORE}.`);
    case "closed": return stopped(`That ${board} is closed ${at}.`, "It goes on once somebody opens it there again. Or let go of it here.");
    case "no_room": return stopped(`The rest of its ${card}s have no room on the board here.`, "Let go of it here, and what has come stays.");
    case "too_large": return stopped(`There is more ${that} than Brigade can read.`, "Let go of it here, and what has come stays.");
    case "no_account": return { ...stopped(`This server has no account at ${tool} any more.`, "Whoever runs the server can say why. It goes on once that is put right."), isForOperator: true };
    case "refused": return waits(`${tool} does not let Brigade in at the moment.`, `Whoever runs this server can see why. ${BY_ITSELF}`);
    case "busy": return waits(`${tool} asks Brigade to wait a moment.`);
    case "late": case "down": return waits(`${tool} does not answer at the moment.`);
    case "hour": return waits("A great deal has come in the last hour.", "The rest comes by itself within the next one.");
    default: return waits("Something went wrong on the server.");
  }
}

/** How many of the people are known from another tool. They come with a board first, so another number is the word that something comes. */
export const known = ({ people }: Pick<Shown, "people">): number => people.filter(({ elsewhere }) => !!elsewhere?.length).length;
