// How several boards of another tool stand together, in trial (work item 764): one sentence for all of them, and one line for each, with
// those that wait for an owner's yes and those that were left there.

import type { BoardFollowed, BoardLeftThere, FollowedAnswer, PersonId } from "../shapes.ts";
import { stopsBy } from "./followed.ts";
import { ago } from "./from-trello.ts";
import { barOf, isBehind, isCut, readAt, sinceIt, standsOf, timeOf, TOLD_FOR, whenIt, whyBehind } from "./in-step.ts";
import { count, tellsOf } from "./look.ts";
import { dayOf } from "./project.ts";
import { nearDay } from "./sayings.ts";

/** What whoever looks can press on a board's line: see how it looks here, the same or leave it there, bring it back, have it go on, or let go of it. */
export type RowAct = "look" | "says" | "back" | "go on" | "let go";
export interface BoardRow {
  id: string;
  name: string;
  link: string;
  says: string;
  /** What stands before it. `left`: it is on Trello alone. */
  is: "here" | "waits" | "stopped" | "left";
  /** When something changed on it last. */
  at?: string;
  act?: RowAct;
}
export interface AllStand {
  title: string;
  says: string;
  is: "in step" | "asking" | "moving" | "behind" | "paused" | "stopped" | "barred";
  /** Those that go on with one press. */
  paused: string[];
  rows: BoardRow[];
}

/** Whether what goes to a board waits now: it is paused, closed there, or Brigade may only read it. */
export const goesLater = (board: BoardFollowed): boolean => goesThere(board) && (board.paused !== undefined || board.cut !== undefined || barOf(board) !== undefined);

/** Whether what changes here goes there. A board that was cut off asks its owner anew once it is back, but for one that is only closed there. */
export const goesThere = ({ writes, cut }: Pick<BoardFollowed, "writes" | "cut">): boolean => writes !== undefined && (cut === undefined || cut.is === "closed");
const cardsOf = (n: number, card = "card"): string => `${count(n)} ${card}${n === 1 ? "" : "s"}`;
/** The day of something, as it ends a sentence. */
const onDay = (at: string, now: number): string => nearDay(at, now) ?? `on ${dayOf(at)}`;

/** An id at Trello begins with the second in which the board was made. */
const madeAt = (id: string): number => (/^[0-9a-f]{24}$/.test(id) ? Number.parseInt(id.slice(0, 8), 16) * 1000 : 0);
/** Whether a board was made about when the server saw it first. One from before was opened again, or can be seen by the workspace since. */
const isNewThere = ({ id, since }: BoardLeftThere): boolean => Date.parse(since) - madeAt(id) < 24 * 60 * 60_000;

/** Why a board is not read any more, in its line. */
function cutSaid({ cut, tool }: BoardFollowed, now: number, isWhole: boolean, isYours: boolean): string {
  const { is, since } = cut!;
  const by = isYours ? "you bring" : "an owner of your team brings";
  // Of a space of Jira we do not see why.
  if (tool === "jira") switch (is) {
    case "taken_off": return `Brigade cannot open it any more since ${sinceIt(since, now)}. We see only that, and not why. Its work stays here as it was then.`;
    case "added_again": return `For a while Brigade could not open it, and now it can again. Its work stays here as it was then, and nothing more comes before ${by} it back.`;
    case "way_lost": return `This server lost how to read it. Its work stays here as it was then.${isYours ? " Let go of it, then bring it again: nothing comes twice." : ""}`;
  }
  switch (is) {
    case "taken_off": return isWhole
      ? `Brigade cannot see it any more since ${sinceIt(since, now)}. Its work stays here as it was then. Somebody took Brigade off, or made the board private.`
      : `Brigade was taken off it ${whenIt(since, now)}. Its work stays here as it was then.`;
    case "added_again": return `${isWhole ? "Brigade could not see it for a while, and can again." : "Brigade was taken off it, and can see it again."} Its work stays here as it was then, and nothing more comes before ${by} it back.`;
    case "moved_away": return `Moved to another workspace on Trello ${onDay(since, now)}. Its work stays here as it was then.${isYours ? " Move it back there, and bring it back here." : ""}`;
    case "moved_back": return `It is in its workspace again. Its work stays here as it was, and nothing more comes before ${by} it back.`;
    case "closed": return `Closed on Trello ${onDay(since, now)}. Its work stays here. Opened again there, it goes on.`;
    default: return "It is not read any more. Its work stays here as it was then.";
  }
}

/** What is said of a board that is not here, to an owner of the team. */
function leftSaid(one: BoardLeftThere, now: number, nameOf: (id: PersonId) => string): string {
  if (!one.left) return `${isNewThere(one) ? "New there" : "Open to Brigade"} since ${sinceIt(one.since, now)}. It waits for your yes, and no card of it is here yet.`;
  const [who, day] = [nameOf(one.left.by), onDay(one.left.since, now)];
  if (one.stayed === undefined) return `Left on Trello by ${who === "You" ? "you" : who} ${day}. Nothing of it is here.`;
  return `${who} let go of it ${day}. ${one.stayed === 1 ? "Its one work item stays here." : `Its ${count(one.stayed)} work items stay here.`}`;
}

/**
 * How all of them stand together. `at`: the time now, by the server's clock. `nameOf`: what a person is called, "You" for whoever looks.
 * `isYours`: they are an owner of the team.
 */
export function allStand(answer: FollowedAnswer, at: number, nameOf: (id: PersonId) => string, isYours: boolean): AllStand {
  const { boards, others = [], workspace } = answer;
  const t = tellsOf(boards[0]!);
  const isWhole = answer.is_whole === true;
  const all = isWhole && workspace ? workspace : undefined;
  const stays = boards.filter(({ is }) => is !== "leaving");
  const here = stays.filter(({ is }) => is === "here");
  const coming = stays.filter(({ is }) => is === "arriving");
  const stopped = coming.filter((one) => stopsBy(one)?.isStopped);
  const moving = coming.filter((one) => !stopped.includes(one));
  const paused = here.filter(({ paused }) => paused);
  const cut = here.filter(({ paused, cut }) => !paused && cut);
  const closed = cut.filter(({ cut }) => cut!.is === "closed");
  const off = cut.filter((one) => !closed.includes(one));
  const behind = here.filter((one) => isBehind(one, answer));
  const barred = here.filter((one) => !behind.includes(one) && barOf(one));
  const isRead = here.filter((one) => !one.paused && !one.cut && !behind.includes(one));
  const goes = stays.some(goesThere);
  // What is brought together is one arrival. A board that comes to others which are here long is one of its own.
  const isFirst = here.length === 0 || here.some(({ since }) => moving.some((one) => one.since === since));

  /** Some of the boards as the subject of a sentence, and whether they are several. */
  const subject = (some: readonly BoardFollowed[]): [who: string, isMany: boolean] => {
    if (some.length === stays.length && all) return [all, false];
    if (some.length === 1) return [some[0]!.name, false];
    if (some.length === stays.length) return [some.length === 2 ? `Both ${t.board}s` : `All ${count(some.length)} ${t.board}s`, true];
    return [`${count(some.length)} ${t.board}s`, true];
  };
  const are = (some: readonly BoardFollowed[], what: string): string => {
    const [who, isMany] = subject(some);
    return `${who} ${isMany ? "are" : "is"} ${what}`;
  };
  /** That the others are in step, where they are. */
  const rest = (some: readonly BoardFollowed[]): string => {
    const others = stays.length - some.length;
    if (others === 0 || isRead.filter((one) => !some.includes(one)).length !== others) return "";
    return `The other ${t.board}${others === 1 ? "" : "s"}${all ? ` of ${all}` : ""} ${others === 1 ? "is" : "are"}. `;
  };
  const times = (of: (board: BoardFollowed) => string | undefined): number[] => isRead.flatMap((one) => of(one) ?? []).map((time) => Date.parse(time));
  const reads = times(({ read }) => read);
  const readSaid = reads.length > 0 ? `Read from ${t.tool} ${ago(at - Math.min(...reads))}.` : "";
  const changes = times(({ changed }) => changed);

  const head = (): Pick<AllStand, "title" | "says" | "is"> => {
    if (stays.length === 0) return { is: "moving", title: `${all ?? `${count(boards.length)} ${t.board}s`} ${!all && boards.length > 1 ? "are" : "is"} being let go of`, says: "" };
    if (paused.length > 0 && paused.length === stays.length) {
      return { is: "paused", title: are(paused, "paused"), says: standsOf(paused[0]!, answer, at, nameOf(paused[0]!.paused!.by)).says };
    }
    if (off.length > 0) return { is: "stopped", title: are(off, "not in step"), says: `${rest(off)}${readSaid}` };
    if (moving.length > 0) {
      const many = moving.length > 1;
      if (!isFirst) return { is: "moving", title: many ? `${count(moving.length)} ${t.board}s are on their way` : `${moving[0]!.name} is on its way`, says: `${many ? "They come by themselves" : "It comes by itself"}, also when you close this page. The other ${t.board}${stays.length - moving.length === 1 ? " goes" : "s go"} on as before.` };
      const far = here.length === 0 ? `None of ${count(stays.length)} ${t.board}s is here yet.` : `${count(here.length)} of ${count(stays.length)} ${t.board}s ${here.length === 1 ? "is" : "are"} here.`;
      return { is: "moving", title: all ? `${all} is on its way` : `Your ${t.board}s are on their way`, says: `${far} It goes on by itself, also when you close this page.` };
    }
    if (stopped.length > 0) {
      const [who, isMany] = subject(stopped);
      return { is: "stopped", title: `${who} stopped on ${isMany ? "their" : "its"} way`, says: `${here.length > 0 ? "What is here goes on. " : ""}${readSaid}` };
    }
    if (behind.length > 0) {
      const [who, isMany] = subject(behind);
      const since = behind.map((one) => readAt(one)!).sort((a, b) => Date.parse(a) - Date.parse(b))[0]!;
      return { is: "behind", title: `${who} ${isMany ? "have" : "has"} been behind since ${sinceIt(since, at)}`, says: whyBehind(behind[0]!.held, tellsOf(behind[0]!)) };
    }
    if (paused.length > 0) return { is: "paused", title: are(paused, "paused"), says: `What changes there comes here once ${paused.length === 1 ? "it goes" : "they go"} on. ${readSaid}` };
    if (barred.length > 0) {
      const from = stays.length === isRead.length ? (stays.length === 1 ? "" : stays.length === 2 ? ` from both ${t.board}s` : ` from all ${count(stays.length)} ${t.board}s`) : "";
      return { is: "barred", title: `Changes to ${barred.length === 1 ? barred[0]!.name : `${count(barred.length)} ${t.board}s`} wait`, says: `What changes ${t.at} comes here${from}. ${readSaid}` };
    }
    if (closed.length > 0 && closed.length === stays.length) return { is: "paused", title: `${are(closed, "closed on Trello")}`, says: `What is here stays here. Opened again there, ${closed.length === 1 ? "it goes" : "they go"} on.` };
    if (reads.length === 0) return { is: "asking", title: `${all ?? subject(stays)[0]} ${!all && stays.length > 1 ? "are" : "is"} here`, says: `Brigade is asking ${t.tool} what changed since.` };
    const back = isRead.flatMap(({ back }) => (back && back.cards > 0 && at - Date.parse(back.at) < TOLD_FOR ? [back] : []));
    const cards = back.reduce((sum, one) => sum + one.cards, 0);
    const came = back.map((one) => one.at).sort((a, b) => Date.parse(b) - Date.parse(a))[0];
    const last = came !== undefined ? `It was behind, and what changed on ${cards === 1 ? `one ${t.card}` : cardsOf(cards, t.card)} came in at ${timeOf(came)}.`
      : changes.length > 0 ? `The last change came ${ago(at - Math.max(...changes))}.` : "Nothing has changed there since it came.";
    // One that is closed there is no fault: the others are in step.
    const title = all ? `${all} is in step` : are(stays.filter((one) => !closed.includes(one)), "in step");
    return { is: "in step", title, says: `${readSaid} ${last}` };
  };

  const stand = head();
  const rowOf = (board: BoardFollowed): BoardRow => {
    const { id, name, link, is, cards, of, changed, writes, tool } = board;
    const row = (says: string, is: BoardRow["is"] = "here", act?: RowAct | false): BoardRow => ({ id, name, link, says, is, ...(act && { act }) });
    if (is === "leaving") return row("It is being let go of.");
    const stops = stopsBy(board);
    if (is === "arriving") {
      if (stops?.isStopped) return row(`${stops.is} ${stops.isForOperator || isYours ? stops.then : "An owner of your team can see to it."}`, "stopped", isYours && !stops.isForOperator && "let go");
      const far = cards === 0 ? (of === undefined ? "Not here yet" : `${cardsOf(of, t.card)}, not here yet`) : of === undefined ? `${cardsOf(cards, t.card)} ${cards === 1 ? "is" : "are"} here` : `${count(Math.min(cards, of))} of ${cardsOf(of, t.card)} ${of === 1 ? "is" : "are"} here`;
      return row(stops ? `${far}. ${stops.is} ${stops.then}` : far, "waits");
    }
    if (off.includes(board)) return row(cutSaid(board, at, isWhole, isYours), "stopped", isYours && (board.cut!.is in BACK ? "back" : "let go"));
    if (closed.includes(board)) return row(cutSaid(board, at, isWhole, isYours));
    if (barred.includes(board)) return row(`Brigade may only read it now. What is changed here waits, and goes once ${tool === "jira" ? "Brigade may change work items there again" : writes!.bar === "key_only_reads" ? "whoever runs this server gives it a key that writes" : "Brigade is added to that board on Trello"}.`, "waits");
    const has = cardsOf(cards, t.card);
    if (behind.includes(board) && behind.length < stays.length) return row(`${has}. Behind since ${sinceIt(readAt(board)!, at)}.`, "waits");
    if (board.paused && paused.length < stays.length) return row(`${has}. ${nameOf(board.paused.by)} paused it ${whenIt(board.paused.since, at)}.`, "waits", isYours && stand.is !== "paused" && "go on");
    // Which of them it is is said once there is a difference.
    const where = !goes ? "" : goesThere(board) ? ". Changes made here go there too." : `. Changes made here stay here.${board.only_reads ? " Brigade may only read it." : ""}`;
    return { ...row(`${has}${where}`), ...(changed && { at: changed }) };
  };
  const ofLeft = (one: BoardLeftThere): BoardRow => ({
    id: one.id, name: one.name, link: one.link, says: leftSaid(one, at, nameOf), is: one.left ? "left" : "waits", ...(isYours && { act: one.left ? "look" as const : "says" as const }),
  });
  // One that the first sentence names is not to be looked for.
  const named = moving.length === 1 && !isFirst ? moving : [];
  const rows = boards.filter((one) => !named.includes(one)).map(rowOf);
  // Behind it what somebody has to see to comes first, and what is not here last.
  return {
    ...stand,
    paused: paused.map(({ id }) => id),
    rows: [
      ...named.map(rowOf),
      ...others.filter(({ left }) => !left).map(ofLeft),
      ...rows.filter(({ is }) => is === "stopped"), ...rows.filter(({ is }) => is === "waits"), ...rows.filter(({ is }) => is === "here"),
      ...others.filter(({ left }) => left).map(ofLeft),
    ],
  };
}
/**
 * What stands behind the name of the page in the side bar, in the colour of the sign at the top of that page: red where a board has stopped,
 * amber where the tool does not answer, or where only the changes made here wait.
 */
export function dotOf(answer: FollowedAnswer): { says: string; isStopped: boolean } | undefined {
  const { boards } = answer;
  const isOne = boards.length === 1 && !answer.is_whole;
  if (boards.some((one) => stopsBy(one)?.isStopped)) return { says: "stopped on its way", isStopped: true };
  // Among several one that was closed there is no fault.
  if (boards.some((one) => isCut(one) && (isOne || one.cut!.is !== "closed"))) return { says: "stopped", isStopped: true };
  if (boards.some((one) => isBehind(one, answer))) return { says: "behind", isStopped: false };
  return boards.some(barOf) ? { says: "changes wait", isStopped: false } : undefined;
}

/** What an owner can bring back. */
const BACK = { taken_off: true, added_again: true, moved_away: true, moved_back: true };

/** The one line on Home for the boards that wait for an owner's yes; nothing where none does. */
export function boardsWait({ others = [] }: Pick<FollowedAnswer, "others">): { ids: string[]; title: string; says: string } | undefined {
  const all = others.filter(({ left }) => !left);
  const [first] = all;
  if (!first) return undefined;
  const ids = all.map(({ id }) => id);
  if (all.length === 1) return { ids, title: `${first.name} is ${isNewThere(first) ? "a new board" : "open to Brigade now"} on Trello`, says: "It waits for your yes. No card of it is here yet." };
  return { ids, title: `${count(all.length)} boards on Trello wait for your yes`, says: "No card of them is here yet." };
}

/** The names of some boards in a button or a sentence: one by its name, and of more how many they are. */
export const namesOf = (boards: readonly { name: string }[], board = "board"): string => (boards.length === 1 ? boards[0]!.name : `${count(boards.length)} ${board}s`);

/** Who reads what goes to a board, as its line in the question says it. */
export function readersSaid(readers: "anybody" | "workspace" | { workspace: number } | { board: number } | undefined, workspace: string): string {
  const people = (n: number): string => (n === 1 ? "1 person" : `${count(n)} people`);
  if (readers === undefined) return "";
  if (readers === "anybody") return "Anybody on the web can read it there";
  if (readers === "workspace") return `Everybody in ${workspace || "its workspace"}`;
  return "workspace" in readers ? `Everybody in ${workspace || "its workspace"}, ${people(readers.workspace)}` : `${people(readers.board)} can read it there`;
}
