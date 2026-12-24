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
const listeners = new Set<() => void>();
const changed = () => {
  for (const listener of listeners) listener();
};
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
  }
}

export const isWriting = (): boolean => [...drafts.values()].some(isWritten);
