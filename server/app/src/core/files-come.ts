// The files that hang on the cards of a board of another tool, in trial (work item 786): how many come, when, and why one does not. The
// server says what is so; the sentences are made here.

import type { BoardFollowed, FileStays, FilesAt, FilesCome } from "../shapes.ts";
import { count } from "./look.ts";

/** How large something is, as it is read: "465 KB", "4.8 GB". */
export function sizeOf(bytes: number): string {
  if (bytes < 1000) return bytes === 1 ? "1 byte" : `${bytes} bytes`;
  let [size, unit] = [bytes / 1000, 0];
  // What would be read as 1,000 of one is 1 of the next.
  while (size >= 999.5 && unit < 2) [size, unit] = [size / 1000, unit + 1];
  return `${size < 9.95 ? Number(size.toFixed(1)) : count(Math.round(size))} ${["KB", "MB", "GB"][unit]}`;
}

export const filesOf = (n: number): string => (n === 1 ? "1 file" : `${count(n)} files`);
const cardsOf = (n: number): string => (n === 1 ? "1 open card" : `${count(n)} open cards`);
/** "7 files on 5 open cards, 465 KB together": one file alone is not together. */
export const manyOf = ({ files, cards, bytes }: Pick<FilesCome, "files" | "cards" | "bytes">): string => `${filesOf(files)} on ${cardsOf(cards)}, ${sizeOf(bytes)}${files === 1 ? "" : " together"}`;

/** Nobody has said yet whether they come. */
export const isUnsaid = ({ is }: Pick<FilesCome, "is">): boolean => is === "unsaid" || is === "seen";
/** There is less room than they need, so that none comes before an owner says so. */
export const isOver = (files: Pick<FilesCome, "is" | "bytes" | "here_bytes" | "room">): boolean => isUnsaid(files) && files.bytes - files.here_bytes > files.room;

const HOUR = 60 * 60_000;
/** When they begin to come, by the server's clock. */
export function beginsIn(begins: string, now: number): "tomorrow" | "later today" | "within the hour" {
  if (Date.parse(begins) - now < HOUR) return "within the hour";
  return new Date(begins).toDateString() === new Date(now).toDateString() ? "later today" : "tomorrow";
}

export interface FilesSaid {
  says: string;
  /** Nothing more comes until somebody made room. */
  isFull?: true;
}
/** What the page Trello says of the files of a board that is here. */
export function filesSaid(files: FilesCome, { paused, cut }: Pick<BoardFollowed, "paused" | "cut">, now: number): FilesSaid {
  const { is, files: all, here, bytes, here_bytes, room, begins, full } = files;
  const rest = all - here;
  if (is === "no") {
    if (all === 0) return { says: "What is attached to a card stays on Trello." };
    if (here === 0) return { says: `${filesOf(all)} on ${cardsOf(files.cards)} ${all === 1 ? "stays" : "stay"} on Trello, and so does what is attached there later.` };
    return { says: `${filesOf(here)} ${here === 1 ? "is here and stays" : "are here and stay"}. ${rest > 0 ? `${count(rest)} more ${rest === 1 ? "stays" : "stay"} on Trello, and so does what is attached there later.` : "What is attached there later stays on Trello."}` };
  }
  if (all === 0) return { says: "No open card has a file now. What is attached there later comes too." };
  if (isOver(files)) return { says: `${manyOf(files)}. There is room here for ${sizeOf(room)} of them. Turn this on, and the cards that changed last come first, until there is no more room.` };
  if (is === "unsaid") return { says: `${manyOf(files)}. They come a day after an owner has seen this.` };
  if (is === "seen" && begins && Date.parse(begins) > now) return { says: `${manyOf(files)}. ${all === 1 ? "It comes" : "They begin to come"} ${beginsIn(begins, now)}.` };
  if (rest <= 0) return { says: `${filesOf(all)} ${all === 1 ? "is" : "are"} here, ${sizeOf(bytes)}${all === 1 ? "" : " together"}. What is attached there later comes too.` };
  const some = `${count(here)} of ${filesOf(all)} ${here === 1 ? "is" : "are"} here`;
  const [others, wait] = rest === 1 ? ["The other one", "waits"] : ["The others", "wait"];
  if (full === "disk") return { isFull: true, says: `${some}. ${others} ${wait}: the server has no room left. Whoever runs it can give it more.` };
  if (full) return { isFull: true, says: `${some}. ${others} ${wait}: there is no more room for ${rest === 1 ? "it" : "them"}. Remove some files here, or ask whoever runs the server for more room.` };
  if (paused || cut) return { says: `${some}. ${others} ${rest === 1 ? "comes" : "come"} once it goes on.` };
  if (here === 0) return { says: `${manyOf(files)}. ${all === 1 ? "It is on its way" : "They come one after the other"}.` };
  return { says: `${some}, ${sizeOf(here_bytes)} of ${sizeOf(bytes)}. ${rest === 1 ? "The other one comes next." : "The others come one after the other."}` };
}

/** What an owner is told on Home before files come that nobody has spoken of yet. */
export interface FilesWait {
  title: string;
  says: string;
  /** They would need more room than there is. */
  isOver: boolean;
  /** The boards that it is about: a press is for all of them. */
  boards: string[];
}
/** Boards that wait for an owner's look or their word. Those with too much for the room are said alone, because theirs is another question. */
export function filesWait(boards: readonly BoardFollowed[], now: number): FilesWait[] {
  const all = boards.flatMap(({ id, name, is, paused, cut, files }) => (is === "here" && !paused && !cut && files && files.files > files.here && isUnsaid(files) ? [{ id, name, files }] : []));
  const over = all.filter(({ files }) => isOver(files)).map(({ id, name, files }): FilesWait => ({
    isOver: true, boards: [id], title: `${filesOf(files.files)} on ${name} ${files.files === 1 ? "is" : "are"} more than there is room for`,
    says: `On ${cardsOf(files.cards)} at Trello, ${sizeOf(files.bytes)}${files.files === 1 ? "" : " together"}. There is room here for ${sizeOf(files.room)}. None comes until an owner says so.`,
  }));
  const others = all.filter(({ files }) => !isOver(files) && !(files.begins && Date.parse(files.begins) <= now));
  if (others.length === 0) return over;
  const sum = { files: 0, cards: 0, bytes: 0 };
  for (const { files } of others) (sum.files += files.files), (sum.cards += files.cards), (sum.bytes += files.bytes);
  // The first look begins the day for all of them, and the first that comes is what the line speaks of.
  const begins = others.map(({ files }) => files.begins).filter((at) => at !== undefined).sort()[0];
  const when = begins === undefined ? "tomorrow" : { tomorrow: "tomorrow", "later today": "today", "within the hour": "within the hour" }[beginsIn(begins, now)];
  const from = others.length === 1 ? others[0]!.name : `${count(others.length)} boards on Trello`;
  return [...over, {
    isOver: false, boards: others.map(({ id }) => id), title: `${filesOf(sum.files)} ${sum.files === 1 ? "comes" : "come"} from ${from} ${when}`,
    says: `On ${cardsOf(sum.cards)} at Trello, ${sizeOf(sum.bytes)}${sum.files === 1 ? "" : " together"}.`,
  }];
}

/** Why files stay there: one that is named beside it, or so many. `most`: how large one may be. */
function whyStays(why: FileStays["why"], n: number, size: number | undefined, most: number): string {
  const isNamed = size !== undefined;
  const [some, them, waits, stays] = [isNamed ? "It" : filesOf(n), n === 1 ? "it" : "them", n === 1 ? "waits" : "wait", n === 1 ? "stays" : "stay"];
  switch (why) {
    case "too_large": return `${some} ${stays} on Trello: ${isNamed ? `it has ${sizeOf(size)}, and ` : ""}this server takes files up to ${sizeOf(most)}.`;
    case "harmful": return `${some} ${stays} on Trello, which marks ${them} as harmful.`;
    case "too_many": return `${some} ${stays} on Trello: a work item here has no place for more files.`;
    case "team_full": return `${some} ${waits} on Trello: the team has no room for ${them}.`;
    case "disk_full": return `${some} ${waits} on Trello: the server has no room left.`;
    case "not_given": return `Trello did not give ${isNamed ? "it" : some}. ${n === 1 ? "It is" : "They are"} tried again within the hour.`;
    case "never_given": return `Trello does not give ${isNamed ? "it" : some}.`;
    default: return `${some} ${stays} on Trello.`;
  }
}

export interface FileLine {
  key: string;
  /** The file's name, where the line is one file's. */
  name?: string;
  says: string;
}
/** What a work item says of the files of its card that are not here. `here`: how many of them are. */
export function filesAt({ coming = 0, strangers = 0, stay = [] }: Partial<FilesAt>, here: number, most: number): FileLine[] {
  const lines: FileLine[] = [];
  if (coming > 0) lines.push({ key: "coming", says: here > 0 ? `${count(coming)} more ${coming === 1 ? "is on its" : "are on their"} way from Trello.` : `${filesOf(coming)} ${coming === 1 ? "is on its" : "are on their"} way from Trello.` });
  for (const { why, count: n, files = [] } of stay) {
    // The server names them where they are few.
    if (files.length === n) lines.push(...files.map(({ name, size }, nth) => ({ key: `${why} ${nth}`, name, says: whyStays(why, 1, size, most) })));
    else lines.push({ key: why, says: whyStays(why, n, undefined, most) });
  }
  if (strangers > 0) lines.push({ key: "strangers", says: `${filesOf(strangers)} by ${strangers === 1 ? "somebody who is" : "people who are"} not on that board stayed on Trello.` });
  return lines;
}
