// The small marks that say what something is at a glance. Each has its word beside it or in its name.

import type { Item, List } from "../shapes.ts";
import type { Shown } from "../core/store.ts";

/** A colour that is always the same for one text. */
export function hue(text: string): number {
  let hash = 7;
  for (const character of text) hash = (Math.imul(hash, 31) + character.codePointAt(0)!) >>> 0;
  return hash % 360;
}

/** How far along a list is: an empty ring for the first, a full one for finished work. */
export function ListMark({ shown, list }: { shown: Pick<Shown, "lists" | "finished_list">; list: string }) {
  const finished = list === shown.finished_list;
  const at = shown.lists.findIndex(({ key }) => key === list);
  const end = shown.lists.findIndex(({ key }) => key === shown.finished_list);
  const part = finished ? 1 : at < 0 ? 0 : Math.max(0, Math.min(0.85, at / Math.max(1, end < 0 ? shown.lists.length : end)));
  const round = 2 * Math.PI * 3;
  return (
    <svg className={finished ? "mark finished" : "mark"} viewBox="0 0 16 16" aria-hidden="true">
      <circle cx="8" cy="8" r="6.25" fill="none" strokeWidth="1.5" stroke="currentColor" strokeDasharray={at < 0 ? "2 2" : undefined} />
      {part > 0 && (
        <circle cx="8" cy="8" r="3" fill="none" strokeWidth="6" stroke="currentColor" strokeDasharray={`${round * part} ${round}`} transform="rotate(-90 8 8)" />
      )}
    </svg>
  );
}

export function Face({ name }: { name: string | undefined }) {
  if (!name) return <span className="face nobody" aria-hidden="true" />;
  const letters = name.replace(/@.*/, "").split(/[\s._-]+/).filter(Boolean);
  const said = letters.length > 1 ? `${letters[0]![0]}${letters.at(-1)![0]}` : name.slice(0, 2);
  return <span className="face" aria-hidden="true" style={{ "--hue": hue(name) } as React.CSSProperties}>{said.toUpperCase()}</span>;
}

export function Tag({ tag }: { tag: string }) {
  return <span className="tag" style={{ "--hue": hue(tag) } as React.CSSProperties}>{tag}</span>;
}

export const listName = ({ lists, past_lists }: Pick<Shown, "lists" | "past_lists">, key: string): string =>
  [...lists, ...past_lists].find((list: List) => list.key === key)?.name ?? key;

/** A number, or that there is none yet. */
export const numbered = ({ number }: Pick<Item, "number">): string => (number > 0 ? String(number) : "new");
