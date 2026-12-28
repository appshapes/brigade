// What somebody wrote and has not sent, in the browser's own storage (work item 620): it is there after a closed tab and a
// restart, and after a crash of the whole browser but for the last seconds, which some browsers write to the disk later. Each page has an entry of its own, so that two tabs do not write over each other's, and says by a lock that it
// is still there. An entry whose page is gone is taken up by the next page of the same person.
//
// An entry is one person's, by their account's id. It goes when what is in it is sent or put away, when its person signs out,
// and 30 days after it was written. The pages before the board let go of it too, where somebody can sign out with no board open.

import type { DecisionOption } from "../shapes.ts";
import type { Act } from "./acts.ts";

const BEGINS = "brigade-drafts ";
/** The page that this tab had before, whose lock can still be held in the moment it is loaded anew. */
const BEFORE = "brigade-page";
/** The same, said by that page as it went. A tab that was made as a copy of another one has the name, and not this. */
const GONE = "brigade-page-gone";
export const KEPT_FOR = 30 * 24 * 60 * 60 * 1000;

/** `at` is when it was written, in milliseconds. */
export interface KeptAct {
  team_ref: string;
  act_id: string;
  act: Act;
  at: number;
  /** The act that it puts back. */
  undoes?: string;
  /** Where its writer had it, when what it is on has several such places. */
  draft?: string;
}
export interface Entry<Draft> {
  writer: string;
  drafts: [key: string, draft: Draft, at: number][];
  choices: [key: string, choice: object, at: number][];
  /** What was sent, and not answered yet. */
  acts: KeptAct[];
  /** What has no place on the board any more, until its writer has read it. */
  left: [text: string, at: number][];
}

const read = <Draft>(name: string): Entry<Draft> | undefined => {
  try {
    const entry = JSON.parse(localStorage.getItem(name) ?? "null") as Partial<Entry<Draft>> | null;
    if (typeof entry?.writer !== "string") return undefined;
    return { writer: entry.writer, drafts: entry.drafts ?? [], choices: entry.choices ?? [], acts: entry.acts ?? [], left: entry.left ?? [] };
  } catch {
    // Something else wrote there. It is nobody's text.
    return undefined;
  }
};
const isEmpty = ({ drafts, choices, acts, left }: Entry<unknown>): boolean => drafts.length + choices.length + acts.length + left.length === 0;
const names = (): string[] => Object.keys(localStorage).filter((name) => name.startsWith(BEGINS));

/** Lets go of all that is older than 30 days, whoever wrote it, and of what cannot be read. */
export function dropOld(now = Date.now()): void {
  for (const name of names()) {
    const entry = read<unknown>(name);
    if (!entry) {
      localStorage.removeItem(name);
      continue;
    }
    const isNew = (at: number) => now - at < KEPT_FOR;
    const next = {
      ...entry,
      drafts: entry.drafts.filter(([, , at]) => isNew(at)), choices: entry.choices.filter(([, , at]) => isNew(at)),
      acts: entry.acts.filter(({ at }) => isNew(at)), left: entry.left.filter(([, at]) => isNew(at)),
    };
    if (isEmpty(next)) localStorage.removeItem(name);
    else if (JSON.stringify(next) !== JSON.stringify(entry)) localStorage.setItem(name, JSON.stringify(next));
  }
}

/** Lets go of everything of one person in this browser: they signed out. */
export function letGoOf(writer: string): void {
  for (const name of names()) if (read(name)?.writer === writer) localStorage.removeItem(name);
}

/** Whether anybody's text is kept in this browser. Whose it is, and what it says, is not told. */
export const isAnyKept = (): boolean => names().length > 0;

/** What somebody wrote in an act. */
export const wordsOf = (act: Act): string[] =>
  Object.entries(act).flatMap(([name, value]) => {
    // What was chosen in an answer, or decided and turned down, each with why.
    if (name === "options") return (value as DecisionOption[]).flatMap(({ text, why }) => [text, ...(why ? [why] : [])]);
    // An edit has the text it takes the place of as well, which is on the board.
    const text: unknown = typeof value === "object" && value !== null && "is" in value ? value.is : value;
    return ["title", "description", "text", "name", "does", "does_not", "question", "answer", "why"].includes(name) && typeof text === "string" && text ? [text] : [];
  });

/** Those that stand: neither what was put back, which nobody misses, nor what puts it back, whose text was on the board before. */
export const standing = (acts: KeptAct[]): KeptAct[] => acts.filter(({ act_id, undoes: back }) => back === undefined && !acts.some(({ undoes }) => undoes === act_id));

/** Everything that one person wrote in this browser and that is not on the board, for a page that has no board. */
export const textsOf = (writer: string): string[] => [...new Set(names().flatMap((name) => {
  const entry = read<{ text: string; of?: string }>(name);
  if (entry?.writer !== writer) return [];
  return [...entry.drafts.flatMap(([, { text, of }]) => (text.trim() !== "" && text !== of ? [text] : [])), ...entry.left.map(([text]) => text), ...standing(entry.acts).flatMap(({ act }) => wordsOf(act))];
}))];

/** The entry of this page. */
export class OwnEntry<Draft> {
  private readonly name = BEGINS + crypto.randomUUID();
  private before: string | null = null;
  private isGone = false;
  /** Lets go of the lock: another page of its person may take it up. */
  leave: () => void = () => {};

  constructor() {
    try {
      this.before = sessionStorage.getItem(BEFORE);
      this.isGone = this.before !== null && sessionStorage.getItem(GONE) === this.before;
      sessionStorage.setItem(BEFORE, this.name);
      const says = (is: boolean) => () => void (sessionStorage.getItem(BEFORE) === this.name && sessionStorage.setItem(GONE, is ? this.name : ""));
      addEventListener("pagehide", says(true));
      // One that the browser kept, and shows again.
      addEventListener("pageshow", says(false));
    } catch {
      // A browser that keeps nothing keeps no text either.
    }
    const isOver = new Promise<void>((over) => (this.leave = over));
    // Held until the page is gone.
    if ("locks" in navigator) void navigator.locks.request(this.name, () => isOver).catch(() => {});
  }

  /** Whose text the page had that was in this tab before. */
  get writerBefore(): string | undefined {
    return this.before ? read(this.before)?.writer : undefined;
  }

  /** Writes what the page has. False when the browser does not take it. */
  write(entry: Entry<Draft>): boolean {
    try {
      if (isEmpty(entry)) localStorage.removeItem(this.name);
      else localStorage.setItem(this.name, JSON.stringify(entry));
      return true;
    } catch {
      return false;
    }
  }

  forget(): void {
    localStorage.removeItem(this.name);
  }

  /**
   * What this person wrote on the page that was in this tab before. What anybody else did there stays theirs. A page that never said
   * that it went can be open still, in the tab that this one is a copy of: `ofGone` finds out by its lock.
   */
  ofTab(writer: string, take: (entry: Entry<Draft>) => void): void {
    const { before } = this;
    const entry = before && this.isGone ? read<Draft>(before) : undefined;
    if (entry?.writer !== writer) return;
    this.before = null;
    take(entry);
    localStorage.removeItem(before!);
  }

  /** What this person wrote on pages that are gone, one after the other. */
  async ofGone(writer: string, take: (entry: Entry<Draft>) => void): Promise<void> {
    if (!("locks" in navigator)) return;
    for (const name of names()) {
      if (name === this.name || read(name)?.writer !== writer) continue;
      await navigator.locks.request(name, { ifAvailable: true }, (lock) => {
        const entry = lock && read<Draft>(name);
        if (!entry || entry.writer !== writer) return;
        take(entry);
        localStorage.removeItem(name);
      });
    }
  }
}
