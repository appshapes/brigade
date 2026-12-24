// What somebody is writing and has not sent. It outlives the part of the page it is written in, and while there is any,
// the page never loads itself anew.

import { useCallback, useSyncExternalStore } from "react";

interface Draft {
  text: string;
  /**
   * The text it was begun on. The server holds a change against this one, however long the draft has waited: held against
   * the newest text, an old draft would replace what somebody else wrote meanwhile, and nobody would hear of it.
   */
  of: string;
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
 * Takes up what this person wrote in this tab before, and lets go of what anybody else did. It returns the texts that have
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
        if (UNNAMED.test(key)) left.push(draft.text);
        else drafts.set(key, draft);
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

const UNNAMED = /^\S+ new-/;
const CONFLICT = / conflict \d+ /;
/** Where the texts of an edit wait that somebody else's came before. */
export const conflictKey = (team_ref: string, id: string, key: number): string => `${team_ref} ${id} conflict ${key}`;

export const onDraft = (listener: () => void): (() => void) => {
  listeners.add(listener);
  return () => listeners.delete(listener);
};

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
  if (texts.some(({ key }) => isWritten(drafts.get(key)))) return false;
  for (const { key, text, of } of texts) drafts.set(key, { text, of });
  changed();
  return true;
}

export const hasDraft = (key: string): boolean => drafts.has(key);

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

export const isWriting = (): boolean => [...drafts.values()].some(isWritten);
