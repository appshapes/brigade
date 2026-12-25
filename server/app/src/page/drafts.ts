// What somebody is writing and has not sent. It outlives the part of the page it is written in, and while there is any,
// the page never loads itself anew.

import { useCallback, useSyncExternalStore } from "react";
import { oneLine } from "../core/acts.ts";

export interface Draft {
  text: string;
  /**
   * The text it was begun on. The server holds a change against this one, however long the draft has waited: held against
   * the newest text, an old draft would replace what somebody else wrote meanwhile, and nobody would hear of it.
   */
  of: string;
  // The rest is a title's and a description's, which keep themselves: `keeping.ts`.
  /** What is on its way to the board. */
  sent?: string;
  /** Names the write that carries it. */
  write?: string;
  /** What was on its way when the page was loaded anew: whether it arrived is for the board to say. */
  tried?: string;
  /** The edit it belongs to, which is told of and put back as one. */
  edit?: string;
  /** Its writer is done with it, and it stays only until it is answered. */
  left?: boolean;
  /** Its writer left the window while a write was on its way: the rest is due once that is answered. */
  due?: boolean;
  /** The board had somebody else's text when some of it was written, so no more of it is until it is left. */
  met?: boolean;
  /** What the board did not take, and why. */
  refused?: { text: string; why: string };
}

const drafts = new Map<string, Draft>();
/** What was chosen beside a text that is not sent: a list, tags. */
const choices = new Map<string, object>();
const listeners = new Set<() => void>();
const changed = () => {
  store();
  for (const listener of listeners) listener();
};

// The tab's own storage has them too, for a phone that drops the page of a tab nobody looks at, and for a sign-in that
// leads away and back. They are one person's: nobody else who signs in in the tab gets them.

const STORED = "brigade-drafts";
let writer: string | undefined;

function store(): void {
  if (writer === undefined) return;
  try {
    if (drafts.size + choices.size === 0) sessionStorage.removeItem(STORED);
    else sessionStorage.setItem(STORED, JSON.stringify({ writer, drafts: [...drafts], choices: [...choices] }));
  } catch {
    // A full storage is no reason to stop anybody from writing: the page has the text.
  }
}

/**
 * Takes up what this person, by their account's id, wrote in this tab before, and lets go of what anybody else did. It returns the texts that have
 * no box any more.
 */
export function writes(person: string): string[] {
  if (writer === person) return [];
  writer = person;
  drafts.clear();
  choices.clear();
  const left: string[] = [];
  const stored = sessionStorage.getItem(STORED);
  if (stored) {
    const had = JSON.parse(stored) as { writer: string; drafts: [string, Draft][]; choices: [string, object][] };
    if (had.writer === person) {
      for (const [key, choice] of had.choices) choices.set(key, choice);
      const waited = had.drafts.filter(([key]) => CONFLICT.test(key));
      for (const [key, draft] of had.drafts) {
        if (CONFLICT.test(key)) continue;
        // The page that is gone had not heard which id the server gave the new work item.
        const { sent, write: _, left: __, ...rest } = draft;
        if (UNNAMED.test(key)) left.push(draft.text);
        else drafts.set(key, sent === undefined ? rest : { ...rest, tried: sent });
      }
      // The two texts of a conflict were shown by the page that is gone: this one goes on with the edit, and the server
      // finds the conflict again. One edit has one text, so a second one is told of.
      for (const [key, draft] of waited) {
        const edit = key.replace(CONFLICT, " ");
        if (drafts.has(edit)) left.push(draft.text);
        else drafts.set(edit, draft);
      }
    }
  }
  changed();
  return left.filter((text) => text.trim() !== "");
}

/** Whose texts these are. A tab that was loaded while nobody was signed in has them in its storage alone. */
export function writerNow(): string | undefined {
  if (writer !== undefined) return writer;
  const stored = sessionStorage.getItem(STORED);
  return stored ? (JSON.parse(stored) as { writer: string }).writer : undefined;
}

/** Lets go of everything: the person signs out. */
export function forgetDrafts(): void {
  drafts.clear();
  choices.clear();
  // Also in a tab that does not know whose they are, because it was loaded while nobody was signed in.
  sessionStorage.removeItem(STORED);
  changed();
}

/** Takes the texts that were written on something that is gone. */
export function takeDrafts(on: string): string[] {
  const all = [...drafts].filter(([key]) => key.startsWith(on));
  for (const [key] of all) drafts.delete(key);
  if (all.length > 0) changed();
  return all.map(([, draft]) => draft).filter(isWritten).map(({ text }) => text);
}

/** What the keys of written texts that begin like this end with. */
export const writtenOn = (begins: string): string[] =>
  [...drafts].flatMap(([key, draft]) => (key.startsWith(begins) && isWritten(draft) ? key.slice(begins.length) : []));

const UNNAMED = /^\S+ (?:requirement:\S+:)?new-/;
const CONFLICT = / conflict \d+ /;
/** Where the texts of an edit wait that somebody else's came before. */
export const conflictKey = (team_ref: string, id: string, key: number): string => `${team_ref} ${id} conflict ${key}`;

export const onDraft = (listener: () => void): (() => void) => {
  listeners.add(listener);
  return () => listeners.delete(listener);
};

export const draftOf = (key: string): Draft | undefined => drafts.get(key);
export const useDraftOf = (key: string): Draft | undefined => useSyncExternalStore(onDraft, () => drafts.get(key));
/** The texts of a team that were on their way when the page was loaded anew. */
export const triedOn = (team_ref: string): string[] =>
  [...drafts].filter(([key, { tried }]) => tried !== undefined && key.startsWith(`${team_ref} `)).map(([key]) => key);
export function putDraft(key: string, draft: Draft | undefined): void {
  if (draft) drafts.set(key, draft);
  else drafts.delete(key);
  changed();
}

/** A draft, what sets it, and the text it was begun on: `of`, when there is no draft yet. */
export function useDraft(key: string, of = ""): [draft: string | undefined, set: (text: string | undefined) => void, of: string] {
  const draft = useSyncExternalStore(onDraft, () => drafts.get(key));
  const set = useCallback(
    (text: string | undefined) => {
      if (text === undefined) drafts.delete(key);
      else drafts.set(key, { text, of: drafts.get(key)?.of ?? of });
      changed();
    },
    [key, of],
  );
  return [draft?.text, set, draft?.of ?? of];
}

/** Everything that is written and not sent, for a page that cannot show it where it belongs. */
let written: string[] = [];
export function useWritten(): string[] {
  return useSyncExternalStore(onDraft, () => {
    const now = [...drafts.values()].filter((draft) => isWritten(draft) && draft.text !== draft.of).map(({ text }) => text);
    if (now.length !== written.length || now.some((text, at) => text !== written[at])) written = now;
    return written;
  });
}

export const chosen = <Of extends object>(key: string): Partial<Of> => (choices.get(key) as Partial<Of>) ?? {};
export function choose(key: string, choice: object | undefined): void {
  if (choice) choices.set(key, choice);
  else choices.delete(key);
  store();
}

const isWritten = (draft: Draft | undefined): boolean => !!draft && draft.text.trim() !== "";

/** Keeps texts as drafts, all of them or none: none when another is being written in the place of one. */
export function keep(texts: { key: string; text: string; of: string }[]): boolean {
  if (texts.some(({ key, text }) => isWritten(drafts.get(key)) && drafts.get(key)!.text.trim() !== text.trim())) return false;
  for (const { key, text, of } of texts) drafts.set(key, { ...drafts.get(key), text, of });
  changed();
  return true;
}

/** The drafts of a work item go with it when it gets another id. */
export function moved(from: string, to: string): void {
  if (from === to) return;
  for (const [key, draft] of [...drafts]) {
    if (!key.startsWith(from)) continue;
    drafts.delete(key);
    drafts.set(to + key.slice(from.length), draft);
    store();
  }
}

/** Whether there is a text that is nowhere but here: one that is on its way is the act's that carries it. */
export const isWriting = (): boolean =>
  [...drafts.values()].some(({ text, of, sent }) => oneLine(text) !== oneLine(sent ?? of));

/** The boxes of texts that keep themselves, for as long as each is on the page: what has the text in it kept. */
const boxes = new Set<() => void>();
export function box(keep: () => void): () => void {
  boxes.add(keep);
  changed();
  return () => {
    boxes.delete(keep);
    changed();
  };
}
export const hasBox = (): boolean => boxes.size > 0;
/** Somebody leaves the window: what they typed so far is on the board when they, or a session they ask, look there. */
export const keepBoxes = (): void => boxes.forEach((keep) => keep());

/** Whether a text that keeps itself is not on the board: refused, or beside another one that nobody has chosen from yet. */
const isLeftOver = (): boolean =>
  [...drafts].some(([key, { text, of, sent }]) => /^\S+ (?!new )\S+(?: conflict \d+)? (?:title|description|out_of_scope)$/.test(key) && oneLine(text) !== oneLine(sent ?? of));

/**
 * Waits until every text that is on its way has been answered, for as long as somebody waits gladly. False when one of them
 * is not on the board.
 */
export async function whenAnswered(): Promise<boolean> {
  const waits = () => [...drafts.values()].some(({ sent }) => sent !== undefined);
  for (const end = Date.now() + 5000; waits() && Date.now() < end; ) {
    // What is written after an answer is on its way by the time this goes on.
    await new Promise<void>((then) => {
      const done = () => {
        clearTimeout(timer);
        off();
        then();
      };
      const timer = setTimeout(done, end - Date.now());
      const off = onDraft(done);
    });
  }
  return !waits() && !isLeftOver();
}
