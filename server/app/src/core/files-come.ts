// The files that hang on the cards of a board of another tool, in trial (work item 786): how many come, when, and why one does not. The
// server says what is so; the sentences are made here.

import type { BoardFollowed, FileStays, FilesAt, FilesCome, HangsThere } from "../shapes.ts";
import { goingOf } from "./files-go.ts";
import { inBytes } from "./files.ts";
import { count, type Said } from "./look.ts";

/** The most files that a work item has (`MAX_FILES` in `brigade-board`). */
export const FILES_ON_ONE = 100;

/** How much of it: "180 of 465 KB", and with both units where they are two. */
function partOf(some: number, all: number): string {
  const [part, whole] = [inBytes(some), inBytes(all)];
  const [n, unit] = part.split(" ");
  return `${whole.endsWith(` ${unit}`) ? n : part} of ${whole}`;
}

export const filesOf = (n: number): string => (n === 1 ? "1 file" : `${count(n)} files`);
const cardsOf = (n: number): string => (n === 1 ? "1 open card" : `${count(n)} open cards`);
/** "7 files on 5 open cards, 465 KB together": one file alone is not together. */
export const manyOf = ({ files, cards, bytes }: Pick<FilesCome, "files" | "cards" | "bytes">): string => `${filesOf(files)} on ${cardsOf(cards)}, ${inBytes(bytes)}${files === 1 ? "" : " together"}`;

/** Nobody has said yet whether they come. */
export const isUnsaid = ({ is }: Pick<FilesCome, "is">): boolean => is === "unsaid" || is === "seen";
type Needs = Pick<FilesCome, "is" | "bytes" | "here_bytes" | "room" | "wanted">;
const needs = (files: Needs): number => files.bytes - files.here_bytes;
/** There is less room than they need, with what the team's other boards want of it, so that none comes before an owner says so. */
export const isOver = (files: Needs): boolean => isUnsaid(files) && needs(files) > files.room - (files.wanted ?? 0);

const HOUR = 60 * 60_000;
/** When they begin to come, by the server's clock. */
export function beginsIn(begins: string, now: number): "tomorrow" | "later today" | "within the hour" {
  if (Date.parse(begins) - now < HOUR) return "within the hour";
  return new Date(begins).toDateString() === new Date(now).toDateString() ? "later today" : "tomorrow";
}

export interface FilesSaid {
  says: string;
  /** Nothing more comes until somebody made room: what they can do about it. */
  then?: string;
}
/** What the page Trello says of the files of a board that is here, with what becomes of those that are added here. */
export function filesSaid(files: FilesCome, board: Pick<BoardFollowed, "writes" | "paused" | "cut" | "went">, now: number, beside: readonly string[] = []): FilesSaid {
  const { is, files: all, here } = files;
  const going = goingOf({ ...board, files });
  const said = filesCome(files, board, going === "goes", now, beside);
  if (going === undefined) return said;
  if (going === "off") {
    if (all === 0) return { says: "What is attached there stays there, and what is added here stays here." };
    if (here === 0) return { says: `${filesOf(all)} on ${cardsOf(files.cards)} ${all === 1 ? "stays" : "stay"} on Trello. Nothing goes either way.` };
    const stay = `${filesOf(here)} ${here === 1 ? "is here and stays" : "are here and stay"}`;
    const went = board.went ? "until somebody removes it here" : undefined;
    if (all > here) return { says: `${stay}, and ${count(all - here)} more ${all - here === 1 ? "stays" : "stay"} on Trello.${went ? ` What went there from here stays ${went}.` : ""} Nothing new goes either way.` };
    return { says: `${stay}${went ? `, and what went to Trello stays there ${went}` : ""}. Nothing new goes either way.` };
  }
  if (going === "asks") return { ...said, says: `${said.says} What is added here stays here.` };
  // All that is to come is here: one sentence for both ways.
  const isAll = !isOver(files) && all <= here && is !== "unsaid" && is !== "seen" || all === 0;
  if (isAll && all === 0 && board.went) return { says: "What is attached there comes here, and what is added here goes there." };
  if (isAll) return { says: `${said.says.split(". ")[0]}. What is attached there comes here, and what is added here goes there.` };
  return { ...said, says: `${said.says} What is added here goes there${!(board.paused || board.cut) ? "" : isOver(files) ? " once it goes on" : " then too"}.` };
}
function filesCome(files: FilesCome, { paused, cut, went }: Pick<BoardFollowed, "paused" | "cut" | "went">, goes: boolean, now: number, beside: readonly string[]): FilesSaid {
  const { is, files: all, here, bytes, here_bytes, room, begins, full } = files;
  const rest = all - here;
  if (is === "no") {
    if (all === 0) return { says: "What is attached to a card stays on Trello." };
    if (here === 0) return { says: `${filesOf(all)} on ${cardsOf(files.cards)} ${all === 1 ? "stays" : "stay"} on Trello, and so does what is attached there later.` };
    return { says: `${filesOf(here)} ${here === 1 ? "is here and stays" : "are here and stay"}. ${rest > 0 ? `${count(rest)} more ${rest === 1 ? "stays" : "stay"} on Trello, and so does what is attached there later.` : "What is attached there later stays on Trello."}` };
  }
  if (all === 0) return { says: `${went ? "" : "No open card has a file now. "}What is attached there later comes too.` };
  // The switch is on already for those that go there, so the word is another press.
  const press = goes ? "None comes until an owner says so." : "Turn this on, and the cards that changed last come first, until there is no more room.";
  if (isOver(files) && needs(files) <= room) {
    const [wanted, theirs] = [files.wanted ?? 0, beside.length === 1 ? beside[0]! : "your other boards on Trello"];
    return { says: `${manyOf(files)}. There is room here for ${inBytes(room)}, and the files of ${theirs} need ${inBytes(wanted)}${wanted < room ? " of it" : ""}. ${press}` };
  }
  if (isOver(files)) return { says: `${manyOf(files)}. There is room here for ${inBytes(room)} of them. ${press}` };
  if (is === "unsaid") return { says: `${manyOf(files)}. They come a day after an owner has seen this.` };
  if (is === "seen" && begins && Date.parse(begins) > now) return { says: `${manyOf(files)}. ${all === 1 ? "It comes" : "They begin to come"} ${beginsIn(begins, now)}.` };
  if (rest <= 0) return { says: `${filesOf(all)} ${all === 1 ? "is" : "are"} here, ${inBytes(bytes)}${all === 1 ? "" : " together"}. What is attached there later comes too.` };
  const some = `${count(here)} of ${filesOf(all)} ${here === 1 ? "is" : "are"} here`;
  const [others, wait] = rest === 1 ? ["The other one", "waits"] : ["The others", "wait"];
  if (full === "disk") return { says: `${some}.`, then: `${others} ${wait}: the server has no room left. Whoever runs it can give it more.` };
  if (full) return { says: `${some}.`, then: `${others} ${wait}: there is no more room for ${rest === 1 ? "it" : "them"}. Whoever runs the server can give your team more. A file that is removed here still takes its room for 30 days.` };
  if (paused || cut) return { says: `${some}. ${others} ${rest === 1 ? "comes" : "come"} once it goes on.` };
  if (here === 0) return { says: `${manyOf(files)}. ${all === 1 ? "It is on its way" : "They come one after the other"}.` };
  return { says: `${some}, ${partOf(here_bytes, bytes)}. ${rest === 1 ? "The other one comes next." : "The others come one after the other."}` };
}

/** The boards beside one whose files are on their way, or will be, by their names. */
export const othersBring = (boards: readonly BoardFollowed[], beside: string): string[] =>
  boards.flatMap(({ id, name, is, paused, cut, files }) => (id !== beside && is === "here" && !paused && !cut && files && files.is !== "no" && needs(files) > 0 ? [name] : []));

/** What an owner is told on Home before files come that nobody has spoken of yet. */
export interface FilesWait {
  title: string;
  says: string;
  /** They would need more room than there is. */
  isOver: boolean;
  /** The boards that it is about: a press is for all of them. */
  boards: string[];
}
type Its = Pick<BoardFollowed, "id" | "name"> & { files: FilesCome };
/** To leave them there is a no for both ways. */
const alsoStays = (all: readonly { goes: boolean }[]): string => (all.some(({ goes }) => goes) ? " If you leave them there, what is added here stays here too." : "");
const sumOf = (all: readonly Its[]): { files: number; cards: number; bytes: number } =>
  all.reduce((sum, { files: { files, cards, bytes } }) => ({ files: sum.files + files, cards: sum.cards + cards, bytes: sum.bytes + bytes }), { files: 0, cards: 0, bytes: 0 });
const together = ({ files, cards, bytes }: ReturnType<typeof sumOf>): string => `On ${cardsOf(cards)} at Trello, ${inBytes(bytes)}${files === 1 ? "" : " together"}.`;

/** Boards that wait for an owner's look or their word: one line for all whose files come, and one for all that have too many. */
export function filesWait(boards: readonly BoardFollowed[], now: number): FilesWait[] {
  const all = boards.flatMap((board) => {
    const { id, name, is, paused, cut, files } = board;
    return is === "here" && !paused && !cut && files && files.files > files.here && isUnsaid(files) ? [{ id, name, files, goes: goingOf(board) === "goes" }] : [];
  });
  const lines: FilesWait[] = [];
  const over = all.filter(({ files }) => isOver(files));
  if (over.length > 0) {
    const sum = sumOf(over);
    // What boards want that are none of these is not free for them.
    const [first] = over;
    const theirs = over.slice(1).reduce((all, { files }) => all + needs(files), 0);
    const room = Math.max(0, first!.files.room - Math.max(0, (first!.files.wanted ?? 0) - theirs));
    const on = over.length === 1 ? first!.name : `${count(over.length)} boards at Trello`;
    lines.push({ isOver: true, boards: over.map(({ id }) => id), title: `${filesOf(sum.files)} on ${on} ${sum.files === 1 ? "is" : "are"} more than there is room for`, says: `${together(sum)} There is room here for ${inBytes(room)}. None comes until an owner says so.${alsoStays(over)}` });
  }
  const others = all.filter(({ files }) => !isOver(files) && !(files.begins && Date.parse(files.begins) <= now));
  if (others.length > 0) {
    const sum = sumOf(others);
    // The first that comes is what the line speaks of.
    const begins = others.flatMap(({ files }) => files.begins ?? []).sort()[0];
    const when = begins === undefined ? "tomorrow" : { tomorrow: "tomorrow", "later today": "today", "within the hour": "within the hour" }[beginsIn(begins, now)];
    lines.push({ isOver: false, boards: others.map(({ id }) => id), title: `${filesOf(sum.files)} ${sum.files === 1 ? "comes" : "come"} from ${others.length === 1 ? others[0]!.name : `${count(others.length)} boards on Trello`} ${when}`, says: `${together(sum)}${alsoStays(others)}` });
  }
  return lines;
}
/** The same line once somebody has said it: what became of the boards that it was about, and who said so. */
export function filesDecided(boards: readonly BoardFollowed[], of: readonly string[]): { title: string; by?: string } | undefined {
  const all = boards.flatMap(({ id, name, files }) => (of.includes(id) && files && !isUnsaid(files) ? [{ id, name, files }] : []));
  const [first] = all;
  if (!first || all.length < of.length) return undefined;
  const { files } = sumOf(all);
  const come = all.some(({ files }) => files.is === "yes");
  const title = come ? `${filesOf(files)} ${files === 1 ? "comes" : "come"} from ${all.length === 1 ? first.name : `${count(all.length)} boards on Trello`} now` : `${filesOf(files)} ${files === 1 ? "stays" : "stay"} on Trello`;
  return { title, ...(first.files.by && { by: first.files.by }) };
}

/** Why files stay there: one that is named, beside it or as `it`, or so many. `most`: how large one may be. */
function whyStays(why: FileStays["why"], n: number, size: number | undefined, most: number, it = "It"): string {
  const isNamed = size !== undefined;
  const [some, them, waits, stays] = [isNamed ? it : filesOf(n), n === 1 ? "it" : "them", n === 1 ? "waits" : "wait", n === 1 ? "stays" : "stay"];
  switch (why) {
    case "too_large": return `${some} ${stays} on Trello: ${isNamed ? `it has ${inBytes(size)}, and ` : ""}this server takes files up to ${inBytes(most)}.`;
    case "harmful": return `${some} ${stays} on Trello, which marks ${them} as harmful.`;
    case "too_many": return `${some} ${stays} on Trello: a work item takes up to ${FILES_ON_ONE} files.`;
    case "no_size": return `${some} ${stays} on Trello, which does not say how large ${n === 1 ? "it is" : "they are"}.`;
    case "no_changes": return `${some} ${stays} on Trello: this work item was changed as often as one can be.`;
    case "team_full": return `${some} ${waits} on Trello: the team has no room for ${them}.`;
    case "disk_full": return `${some} ${waits} on Trello: the server has no room left.`;
    case "not_given": return `Trello did not give ${isNamed && it === "It" ? "it" : some}. ${n === 1 ? "It is" : "They are"} tried again within the hour.`;
    case "never_given": return `Trello does not give ${isNamed && it === "It" ? "it" : some}.`;
    default: return `${some} ${stays} on Trello.`;
  }
}

export interface FileLine {
  key: string;
  /** The file's name, where the line is one file's. */
  name?: string;
  says: string;
  /** It does not stay there for good. */
  waits?: true;
}
/** Those that come by themselves later, or may. */
const WAITS: readonly FileStays["why"][] = ["team_full", "disk_full", "not_given"];
/** What a work item says of the files of its card that are not here, those on their way last. `here`: how many of them are. */
export function filesAt({ coming = 0, strangers = 0, stay = [] }: Partial<FilesAt>, here: number, most: number): FileLine[] {
  const lines: FileLine[] = [];
  for (const { why, count: n, files = [] } of stay) {
    const waits = WAITS.includes(why) && { waits: true as const };
    // The server names them where they are few.
    if (files.length === n) lines.push(...files.map(({ name, size }, nth) => ({ key: `${why} ${nth}`, name, says: whyStays(why, 1, size, most), ...waits })));
    else lines.push({ key: why, says: whyStays(why, n, undefined, most), ...waits });
  }
  if (strangers > 0) lines.push({ key: "strangers", says: strangersStay(strangers) });
  if (coming > 0) lines.push({ key: "coming", says: `${here > 0 ? `${count(coming)} more` : filesOf(coming)} ${coming === 1 ? "is on its" : "are on their"} way from Trello.` });
  return lines;
}
const strangersStay = (n: number): string => `${filesOf(n)} by ${n === 1 ? "somebody who is" : "people who are"} not on that board stayed on Trello.`;
/** What the page Trello says at a card of its files that stay there, each in a line. What only waits is said once for all of them, at the switch. */
export const filesStay = ({ stay = [], strangers = 0 }: Partial<FilesAt>, most: number): string =>
  [
    ...stay.flatMap(({ why, count: n, files = [] }) => (WAITS.includes(why) ? [] : files.length === n ? files.map(({ name, size }) => whyStays(why, 1, size, most, name)) : [whyStays(why, n, undefined, most)])),
    ...(strangers > 0 ? [strangersStay(strangers)] : []),
  ].join("\n");

/** What the first look says of the files on the cards, beside the switch. None where no card has one that could come. */
export function filesFirst({ files, bytes, room, comes }: NonNullable<HangsThere["files"]>, tool: string): string | undefined {
  if (files === 0) return undefined;
  if (!comes) return `${filesOf(files)} ${files === 1 ? "stays" : "stay"} on ${tool}. You can let ${files === 1 ? "it" : "them"} come later, on the page ${tool}.`;
  const from = `${filesOf(files)} from its open cards, ${inBytes(bytes)}${files === 1 ? "" : " together"}.`;
  if (bytes > room) return `${from} There is room here for ${inBytes(room)} of them: the cards that changed last come first, and the rest waits on ${tool}.`;
  return `${from} ${files === 1 ? "It comes" : "They come"} after the cards.`;
}

/** What of the files does not come though the others do: each a sentence that begins with what it is. */
export function hangsSaid({ files }: HangsThere, tool: string): Said[] {
  // With the files off, all of them stay for that one reason.
  if (!files?.comes) return [];
  const most = inBytes(files.most);
  return (files.stay ?? []).map(({ why, count: n, size }) => {
    const stays = n === 1 ? `It stays on ${tool}.` : `They stay on ${tool}.`;
    switch (why) {
      case "too_large": return n === 1 ? { what: "1 file is too large.", then: `It has ${inBytes(size)}, and this server takes files up to ${most}. ${stays}` } : { what: `${filesOf(n)} are too large.`, then: `This server takes files up to ${most}. ${stays}` };
      case "harmful": return { what: filesOf(n), then: `that ${tool} marks as harmful. ${stays}` };
      case "stranger": return { what: filesOf(n), then: `by ${n === 1 ? "somebody who is" : "people who are"} not on the ${tool} board. ${stays}` };
      case "too_many": return { what: filesOf(n), then: `on a card that has more than ${FILES_ON_ONE}. A work item takes up to ${FILES_ON_ONE}, so ${n === 1 ? "it stays" : "they stay"} on ${tool}.` };
      case "no_size": return { what: filesOf(n), then: `of which ${tool} does not say how large ${n === 1 ? "it is" : "they are"}. ${stays}` };
      case "no_changes": return { what: filesOf(n), then: `on a work item that was changed as often as one can be. ${stays}` };
      default: return { what: filesOf(n), then: `${n === 1 ? "stays" : "stay"} on ${tool}.` };
    }
  });
}
/** What becomes of the links on the cards. */
export function linksSaid({ links = 0, links_here: here = 0 }: HangsThere): Said | undefined {
  if (links === 0) return undefined;
  const lead = here === 0 ? "" : links === 1 ? " It leads to a card of this board, and opens the work item here." : here === links ? " They lead to cards of this board, and open the work items here." : here === 1 ? " 1 of them leads to a card of this board, and opens the work item here." : ` ${count(here)} of them lead to cards of this board, and open the work items here.`;
  return { what: links === 1 ? "1 link" : `${count(links)} links`, then: `${links === 1 ? "comes as a link" : "come as links"}.${lead}` };
}
