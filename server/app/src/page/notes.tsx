// A comment that is for somebody (work item 639, ADR 0087): it stands on their Home until they put it away or answer. Which ones a
// person put away the server keeps for them alone.

import { useSyncExternalStore } from "react";
import type { Comment, Item, NoteWaiting } from "../shapes.ts";
import { isNoteSeen, type Seen } from "../core/own.ts";
import { notesAwayOf } from "../core/stars.ts";
import type { Shown } from "../core/store.ts";
import { called, numbered } from "./looks.tsx";
import { useTeam } from "./team.tsx";

/** One that stands on the person's Home. `key` names it for the server: the work item's id and the comment's version. */
export interface Note extends NoteWaiting {
  key: string;
  item: Item;
  /** The person has not opened the work item since it is there. */
  isNew: boolean;
}

const keyOf = (id: string, version: string): string => `${id} ${version}`;

/** Which ones the person put away. */
export function useNotesAway(): readonly string[] {
  const { store } = useTeam();
  const away = notesAwayOf(store.team_ref);
  return useSyncExternalStore(away.subscribe, () => away.shown);
}

/** What stands on the person's Home of these work items. */
export const notesOn = (items: readonly Item[], you: string, away: readonly string[], seen: Readonly<Record<string, Seen>>): Note[] => {
  const all = items.flatMap((item) => (item.notes?.[you] ?? []).map((note): Note => ({ ...note, key: keyOf(item.id, note.version), item, isNew: !isNoteSeen(seen[item.id], note.version) })));
  if (all.length === 0) return all;
  const gone = new Set(away);
  return all.filter(({ key }) => !gone.has(key));
};

/** The name that puts a comment of a work item away, while it waits for whoever reads it. */
export const waitingKey = (on: string, { version, for_id, answered }: Comment, you: string, away: readonly string[]): string | undefined => {
  if (!version || for_id !== you || answered) return undefined;
  const key = keyOf(on, version);
  return away.includes(key) ? undefined : key;
};

/** Whose note it is, in the words of the message about it. */
function whoseNote(shown: Shown, by: string | undefined): string {
  if (by === shown.you) return "your note";
  const name = called(shown, shown.people.find(({ id }) => id === by)?.name);
  return name ? `${name}’s note` : "a note";
}

/** Gives the focus to what stands beside a line, or in place of a button, that goes. */
function goOn(key: string): void {
  const line = document.activeElement?.closest<HTMLElement>("[data-note]");
  if (line?.dataset.note !== key) return;
  if (line.closest(".story")) return line.focus({ preventScroll: true });
  const next = line.nextElementSibling?.querySelector("a") ?? line.previousElementSibling?.querySelector("a") ?? document.getElementById("main");
  next?.focus();
}

/** Puts one away, says so, and can be undone. */
export function usePutAway(): (key: string) => void {
  const { store } = useTeam();
  return (key) => {
    const shown = store.shown!;
    const [id = "", version] = key.split(" ");
    const item = shown.byId.get(id);
    const by = item?.notes?.[shown.you]?.find((note) => note.version === version)?.by_id;
    const away = notesAwayOf(store.team_ref);
    const say = (text: string) => store.say(text, false);
    goOn(key);
    away.put(key, away.shown.length, say);
    const what = `${whoseNote(shown, by)} on ${item ? numbered(item) : "a work item"}`;
    store.did(`Put away: ${what}`, `${what[0]!.toUpperCase()}${what.slice(1)} waits for you again`, () => away.put(key, undefined, say));
  };
}

export function PutAwayButton({ note, className, what }: { note: string; className: string; what: string }) {
  const put = usePutAway();
  return <button type="button" className={className} aria-label={`Put away: ${what}`} title="Put away (H)" onClick={() => put(note)}>Put away</button>;
}
