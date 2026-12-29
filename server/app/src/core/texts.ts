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

/** Whether an edit gives a project another name, which is typed in a window and not on its page. */
export const isRenamed = (act: Pick<Edit, Field> & { id: string }): boolean => !!act.title && !settledBy(act) && !!onProject(act.id) && !onProject(act.id)!.requirement;

/** A part of a text: `isOwn` when the other text does not have it there. */
export interface Piece {
  text: string;
  isOwn: boolean;
}
const words = (text: string): string[] => text.match(/\s+|[\p{L}\p{M}\p{N}_'’]+|./gu) ?? [];
const lines = (text: string): string[] => text.match(/[^\n]*\n|[^\n]+/g) ?? [];
/** Two texts that differ in more words than this are held against each other by their lines first. */
const MOST_APART = 2000;

/** The most that both have in common, in their order: where each is in one, and in the other. None is said of two that are further apart. */
function inBoth(a: string[], b: string[]): [number, number][] | undefined {
  // How far one gets with so many words that only one of them has: for each difference of their places, the furthest place in `a`.
  const far = new Int32Array(2 * MOST_APART + 3);
  const at = (of: Int32Array, middle: number, apart: number, k: number) => (k === -apart || (k !== apart && of[middle + k - 1]! < of[middle + k + 1]!) ? k + 1 : k - 1);
  const steps: Int32Array[] = [];
  for (let apart = 0; apart <= MOST_APART; apart++) {
    const middle = MOST_APART + 1;
    steps.push(far.slice(middle - apart - 1, middle + apart + 2));
    for (let k = -apart; k <= apart; k += 2) {
      const from = at(far, middle, apart, k);
      let i = far[middle + from]! + (from < k ? 1 : 0);
      while (i < a.length && i - k < b.length && a[i] === b[i - k]) i++;
      far[middle + k] = i;
      if (i < a.length || i - k < b.length) continue;
      const both: [number, number][] = [];
      for (let [d, k, end] = [apart, a.length - b.length, a.length]; d >= 0; d--) {
        const from = at(steps[d]!, d + 1, d, k);
        const start = steps[d]![d + 1 + from]! + (from < k ? 1 : 0);
        for (let i = end - 1; i >= start; i--) both.push([i, i - k]);
        end = steps[d]![d + 1 + from]!;
        k = from;
      }
      return both.reverse();
    }
  }
  return undefined;
}

/** The words of a text, and whether each is its own. */
function ownWords(text: string, other: string): [word: string, isOwn: boolean][] {
  const mine = words(text);
  const both = inBoth(mine, words(other));
  if (!both) return mine.map((word) => [word, true]);
  const shared = new Set(both.map(([i]) => i));
  return mine.map((word, at) => [word, !shared.has(at)]);
}

function byLines(text: string, other: string): [word: string, isOwn: boolean][] {
  const [mine, theirs] = [lines(text), lines(other)];
  let [i, j] = [0, 0];
  return [...(inBoth(mine, theirs) ?? []), [mine.length, theirs.length] as const].flatMap(([toI, toJ]) => {
    const between = ownWords(mine.slice(i, toI).join(""), theirs.slice(j, toJ).join(""));
    [i, j] = [toI + 1, toJ + 1];
    return [...between, ...words(mine[toI] ?? "").map((word): [string, boolean] => [word, false])];
  });
}

/** A text in pieces: which of its words the other one does not have there. */
export function against(text: string, other: string): Piece[] {
  const all = ownWords(text, other);
  const mine = all.some(([, isOwn]) => !isOwn) ? all : byLines(text, other);
  const pieces: Piece[] = [];
  const put = (text: string, isOwn: boolean) => {
    const last = pieces.at(-1);
    if (last?.isOwn === isOwn) last.text += text;
    else if (text) pieces.push({ text, isOwn });
  };
  // A space between two words of one's own belongs to them.
  mine.forEach(([word, isOwn], at) => put(word, isOwn || (/^[^\S\n]+$/.test(word) && !!mine[at - 1]?.[1] && !!mine[at + 1]?.[1])));
  return pieces;
}
