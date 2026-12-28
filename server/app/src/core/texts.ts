// The texts of a work item, a requirement and a project: what each is called, the versions it has had, and how two of them differ.

import type { ItemWhole, Project, ProjectText, Requirement, Texts, TextVersion, Writer } from "../shapes.ts";
import type { Edit, TEXTS } from "./acts.ts";
import { onProject } from "./named.ts";

export type Field = (typeof TEXTS)[number];

/** What the server calls a field of what has such an id: the text of a project and of a requirement is a `description` in this tab alone. */
export const fieldAt = (id: string, field: Field): string => (field === "description" && onProject(id) ? "text" : field);

/** What such a text is called where it stands. */
export const nameOfText = (id: string, field: Field): string =>
  field === "title" ? "title" : field === "out_of_scope" ? "text on what it is not to do" : onProject(id) ? "text" : "description";
export const nameOfTexts = (id: string, field: Field): string => (field === "out_of_scope" ? "texts on what it is not to do" : `${nameOfText(id, field)}s`);

/** Which text a line of the history says was written, or settled. */
export function fieldIn(id: string, words: string): Field | undefined {
  const [of, end] = [words.replace(/ (changed|settled)$/, ""), / (changed|settled)$/.test(words)];
  const { requirement } = onProject(id) ?? {};
  if (!onProject(id)) return words === "retitled" || (end && of === "title") ? "title" : end && of === "description" ? "description" : undefined;
  if (!end) return undefined;
  if (of === "text") return "description";
  return requirement ? (of === "demand" ? "title" : undefined) : of === "what is out of scope" ? "out_of_scope" : undefined;
}

/** A text that is shown, with what stands beside it: `versions` is every one of them, the shown one first. */
export interface Standing {
  is: string;
  writer: Writer | undefined;
  beside: TextVersion[];
  versions: string[];
}

export function standingText(on: ItemWhole | Requirement | Project, id: string, field: Field): Standing {
  const at = fieldAt(id, field);
  const texts = on as unknown as Record<string, string | ProjectText | TextVersion[] | undefined>;
  const of = texts[at];
  const { text = "", version, beside = [] } = typeof of === "object" && "text" in of ? of : { text: (of as string) ?? "", version: texts[`${at}_version`] as string, beside: (texts[`${at}_beside`] as TextVersion[]) ?? [] };
  return { is: text, writer: (on as Texts).written?.[at], beside, versions: [version ?? "", ...beside.map(({ version }) => version)].filter(Boolean) };
}

/** Which text an edit settles, when it is no other edit. */
export const settledBy = (act: Pick<Edit, Field>): Field | undefined => (["title", "description", "out_of_scope"] as const).find((field) => act[field]?.settles);

/** A part of a text: `isOwn` when the other text does not have it there. */
export interface Piece {
  text: string;
  isOwn: boolean;
}
const words = (text: string): string[] => text.match(/\s+|[\p{L}\p{M}\p{N}_'’]+|./gu) ?? [];
/** Two texts with more words between their ends than this are not held against each other: all of that is another. */
const MOST_CELLS = 4_000_000;

/** A text in pieces: which of its words the other one does not have there. */
export function against(text: string, other: string): Piece[] {
  const [a, b] = [words(text), words(other)];
  let from = 0;
  while (from < a.length && a[from] === b[from]) from++;
  let end = 0;
  while (end < a.length - from && end < b.length - from && a.at(-1 - end) === b.at(-1 - end)) end++;
  const [mine, theirs] = [a.slice(from, a.length - end), b.slice(from, b.length - end)];
  const own = mine.map(() => true);
  if (mine.length * theirs.length < MOST_CELLS) {
    // The most words that the rest of both have in common, from each word of one and each of the other.
    const long = Array.from({ length: mine.length + 1 }, () => new Uint32Array(theirs.length + 1));
    for (let i = mine.length - 1; i >= 0; i--) {
      for (let j = theirs.length - 1; j >= 0; j--) long[i]![j] = mine[i] === theirs[j] ? long[i + 1]![j + 1]! + 1 : Math.max(long[i + 1]![j]!, long[i]![j + 1]!);
    }
    for (let i = 0, j = 0; i < mine.length && j < theirs.length; ) {
      if (mine[i] === theirs[j]) (own[i] = false), i++, j++;
      else if (long[i + 1]![j]! >= long[i]![j + 1]!) i++;
      else j++;
    }
  }
  const pieces: Piece[] = [];
  const put = (text: string, isOwn: boolean) => {
    const last = pieces.at(-1);
    if (last?.isOwn === isOwn) last.text += text;
    else if (text) pieces.push({ text, isOwn });
  };
  put(a.slice(0, from).join(""), false);
  // A space between two words of one's own belongs to them.
  mine.forEach((word, at) => put(word, own[at]! || (/^[^\S\n]+$/.test(word) && !!own[at - 1] && !!own[at + 1])));
  put(end ? a.slice(-end).join("") : "", false);
  return pieces;
}
