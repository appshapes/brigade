// The files that are added to a work item here and go onto its card on Trello, in trial (work item 788). The server says what is so; the
// sentences are made here.

import type { BoardFile, BoardFollowed, FileGoesAt } from "../shapes.ts";
import { inBytes } from "./files.ts";
import { filesOf } from "./files-come.ts";
import { count } from "./look.ts";

/** Whether what changes here goes there, so that there is something to say of what is added here. No file goes to Jira. */
const writes = ({ tool, writes, cut }: Pick<BoardFollowed, "tool" | "writes" | "cut">): boolean => tool !== "jira" && writes !== undefined && (cut === undefined || cut.is === "closed");

/**
 * How it is with the files that are added here. `goes`: they go there too. `asks`: they do once an owner says so, because the yes that lets
 * changes go there is from before files could. `off`: an owner has files stay on both sides. None where nothing goes there at all.
 */
export function goingOf(board: Pick<BoardFollowed, "tool" | "writes" | "cut" | "files">): "goes" | "asks" | "off" | undefined {
  if (!writes(board) || !board.files) return undefined;
  return board.files.is === "no" ? "off" : board.files.goes?.since ? "goes" : "asks";
}

/** Whether the files of new work go there too. `isOn`: the team has files; nobody knows it then for a moment after the server started. */
export const filesGo = (board: Parameters<typeof goingOf>[0], isOn: boolean): "go" | "stay" | "unknown" => (isOn && !board.files ? "unknown" : goingOf(board) === "goes" ? "go" : "stay");

/** What an owner is told wherever they let files go there: those of a work item that gets its card later are from before their word. */
export const TAKES_ALONG = "A work item that gets a card there takes all its files along.";
/** The same where that is not so yet, and an owner is asked. */
export const CAN_GO = `Files that are added here from now on can go there too, and ${TAKES_ALONG[0]!.toLowerCase()}${TAKES_ALONG.slice(1)}`;

/** What is added to the switch "Files" itself, before and after it is on: which boards it reaches. */
export function trialGoes(names: readonly string[]): string | undefined {
  if (names.length === 0) return undefined;
  const from = names.length === 1 ? names[0]! : `${names.slice(0, -1).join(", ")} or ${names.at(-1)}`;
  return `What is added to a work item from ${from} goes onto its card on Trello too, where everybody who can read that board can open it. ${TAKES_ALONG}`;
}

type Its = Pick<BoardFile, "id" | "went" | "there" | "theirs" | "at" | "name" | "size" | "is_coming">;
/** Whether it hangs on the card: put there from here, or come from there, and as far as the server knows not taken off since. */
export const isOnCard = ({ id, went, there, theirs }: Pick<Its, "id" | "went" | "there" | "theirs">, off: readonly string[] = []): boolean => (!!went || (!!there && theirs?.tool === "trello")) && !off.includes(id);

export interface GoesLine {
  key: "going" | "large" | "here" | "all" | "still" | `large ${number}`;
  /** What stands before the link to the card, and behind it. */
  before: string;
  /** The words of the link, where there is one. */
  card?: string;
  after?: string;
}

/** For so long after it was added a file is said to be on its way, where the server has not said when it last went through them. */
const SOON = 2 * 60_000;

/**
 * What a work item says of its files and its card, for a board that what changes here goes to: `at` is what the server says of it, and `now`
 * its clock, by which it `judged` them last. `held`: until when nothing goes there. Without `going`, a file that was removed here and hangs
 * there still is all there is to say. `isAlong`: its card was made for it, and it takes all its files there.
 */
export function goesAt(files: readonly Its[], at: Partial<FileGoesAt>, { going, since, limit, judged, held, now, isAlong }: { going: ReturnType<typeof goingOf>; since?: string | undefined; limit?: number | undefined; judged?: string | undefined; held?: string | undefined; now: number; isAlong?: boolean | undefined }): GoesLine[] {
  const lines: GoesLine[] = [];
  const { large = [], still = 0, off } = at;
  if (going) {
    const unsent = files.filter((file) => !isOnCard(file, off)).length;
    // One with a date ahead was added by a clock that is: whether it goes is the server's to say.
    const isNew = (file: Its): boolean => !isOnCard(file) && (!!file.is_coming || (Date.parse(file.at) <= now && Date.parse(file.at) > Date.parse(since ?? "") && (judged ? Date.parse(file.at) > Date.parse(judged) : !!held || now - Date.parse(file.at) < SOON)));
    const isLarge = (file: Its): boolean => large.some(({ name, size }) => name === file.name && size === file.size);
    // Of one that takes them along all go, whenever they were added and before the server went through them.
    const toGo = isAlong ? files.filter((file) => !isOnCard(file) && !isLarge(file)).length : (at.going ?? 0) + files.filter((file) => isNew(file) && !isLarge(file)).length;
    const goes = going === "goes" ? Math.min(unsent, toGo) : 0;
    const tooLarge = Math.min(large.length, unsent - goes);
    const here = unsent - goes - tooLarge;
    if (goes > 0 && held) lines.push({ key: "going", before: `${filesOf(goes)} ${goes === 1 ? "goes" : "go"} to `, card: "the card on Trello", after: ` once ${held}.` });
    else if (goes > 0) lines.push({ key: "going", before: `${filesOf(goes)} ${goes === 1 ? "is on its" : "are on their"} way to `, card: "the card on Trello", after: "." });
    if (tooLarge > 3) lines.push({ key: "large", before: `${filesOf(tooLarge)} are only here: they are too large for Trello.` });
    else lines.push(...large.slice(0, tooLarge).map((file, nth) => ({ key: `large ${nth}` as const, before: largeSaid(file, limit) })));
    if (here > 0) lines.push({ key: "here", before: `${filesOf(here)} ${here === 1 ? "is" : "are"} only here.` });
    if (files.length > 0 && unsent === 0) lines.push({ key: "all", before: files.length === 1 ? "The file is on " : "All files of this work item are on ", card: "its card on Trello", after: " too." });
  }
  if (still > 0) lines.push({ key: "still", before: `${filesOf(still)} that ${still === 1 ? "was removed here is" : "were removed here are"} still on `, card: "the card on Trello", after: "." });
  return lines;
}
const largeSaid = ({ name, size }: { name: string; size: number }, limit: number | undefined): string =>
  `${name} is only here: ${limit ? `it has ${inBytes(size)}, and Trello takes files up to ${inBytes(limit)} on that card.` : "it is too large for Trello."}`;
/** The same of all of them, for a list of what does not go there. */
export const largeAt = ({ large = [] }: Partial<FileGoesAt>, limit: number | undefined): string =>
  large.length > 3 ? `${filesOf(large.length)} are only here: they are too large for Trello.` : large.map((file) => largeSaid(file, limit)).join(" ");

/** What a press on the button that removes a file does, as its title says it. */
export const removes = (file: Pick<BoardFile, "id" | "went" | "there" | "theirs">, board: Pick<BoardFollowed, "writes" | "cut"> | undefined, off: readonly string[] = []): string =>
  // It goes off the card also where no new file goes there any more.
  !isOnCard(file, off) ? "Remove it" : file.went && board && writes(board) ? "Remove it here and on Trello" : "Remove it here";

/** What an owner is told before nothing goes to a board there any more: how many files hang there that were put there from here. */
export const wentStays = (went = 0): string | undefined =>
  went === 0 ? undefined : `${went === 1 ? "1 file that was put on a card from here stays" : `${count(went)} files that were put on cards from here stay`} there, also when somebody removes ${went === 1 ? "it" : "one"} here later.`;
