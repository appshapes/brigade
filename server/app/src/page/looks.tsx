// The small marks that say what something is at a glance. Each has its word beside it or in its name.

import type { Item, List } from "../shapes.ts";
import type { Shown } from "../core/store.ts";

/** A colour that is always the same for one text. */
export function hue(text: string): number {
  let hash = 7;
  for (const character of text) hash = (Math.imul(hash, 31) + character.codePointAt(0)!) >>> 0;
  return hash % 360;
}

/** How far along a list is: a card that fills, empty for the first list, and full with a tick for finished work. */
export function ListMark({ shown, list }: { shown: Pick<Shown, "lists" | "finished_list">; list: string }) {
  const finished = list === shown.finished_list;
  const at = shown.lists.findIndex(({ key }) => key === list);
  const end = shown.lists.findIndex(({ key }) => key === shown.finished_list);
  const part = finished ? 1 : at < 0 ? 0 : Math.max(0, Math.min(0.85, at / Math.max(1, end < 0 ? shown.lists.length : end)));
  const high = 8 * part;
  return (
    <svg className={finished ? "mark finished" : part >= 0.4 ? "mark under-way" : "mark"} viewBox="0 0 16 16" aria-hidden="true" fill="none">
      <rect x="2.25" y="1.75" width="11.5" height="12.5" rx="3" strokeWidth="1.5" stroke="currentColor" fill={finished ? "currentColor" : "none"} strokeDasharray={at < 0 ? "2.5 2" : undefined} />
      {finished && <path d="m5.1 8.3 2.05 2.05 3.8-4.3" className="tick-of" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" />}
      {!finished && part > 0 && <rect x="4.5" y={12 - high} width="7" height={high} rx="1" fill="currentColor" />}
    </svg>
  );
}

const short = (name: string): string => name.replace(/(.)@.*/, "$1");
const shorts = new WeakMap<Shown["people"], Map<string, number>>();

/**
 * What a person is called where they are named in passing: whoever has no name but an address, by what is before the at sign,
 * unless that is somebody else's too.
 */
export function called<Name extends string | undefined>({ people }: Shown, name: Name): Name {
  if (name === undefined) return name;
  let times = shorts.get(people);
  if (!times) {
    shorts.set(people, (times = new Map()));
    for (const one of new Set(people.map(({ name }) => name))) times.set(short(one), (times.get(short(one)) ?? 0) + 1);
  }
  return ((times.get(short(name)) ?? 0) > 1 ? name : short(name)) as Name;
}

export function Face({ name }: { name: string | undefined }) {
  if (!name) return <span className="face nobody" aria-hidden="true" />;
  const letters = name.replace(/@.*/, "").split(/[\s._-]+/).filter(Boolean);
  const said = letters.length > 1 ? `${letters[0]![0]}${letters.at(-1)![0]}` : name.slice(0, 2);
  return <span className="face" aria-hidden="true" style={{ "--hue": hue(name) } as React.CSSProperties}>{said.toUpperCase()}</span>;
}

export function Dot({ tag }: { tag: string }) {
  return <span className="dot" aria-hidden="true" style={{ "--hue": hue(tag) } as React.CSSProperties} />;
}

export function Tag({ tag }: { tag: string }) {
  return <span className="tag"><Dot tag={tag} />{tag}</span>;
}

export const listName = ({ lists, past_lists }: Pick<Shown, "lists" | "past_lists">, key: string): string =>
  [...lists, ...past_lists].find((list: List) => list.key === key)?.name ?? key;

/** A number, or that there is none yet. */
export const numbered = ({ number }: Pick<Item, "number">): string => (number > 0 ? String(number) : "new");
