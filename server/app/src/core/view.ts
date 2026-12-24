// Which work items a page shows: all of it is in the address, so an address that is sent shows the same.

import type { Item, List } from "../shapes.ts";
import type { Shown } from "./store.ts";

export const NOBODY = "nobody";
export const NONE = "none";

const SORTS = ["number", "changed"] as const;
export type Sort = (typeof SORTS)[number];

export interface View {
  /** Within one of these any fits; all that are named have to. */
  list?: string[];
  assignee?: string[];
  tag?: string[];
  roadmap?: string[];
  /** Without it, the open ones. */
  state?: "closed" | "all";
  /** Words in the title, or a number. */
  words?: string;
  /** Without it, columns. */
  as?: "list";
  /** Without it, the board's own order. */
  sort?: Sort;
  /** The hidden lists too. */
  hidden?: true;
}

const MANY = ["list", "assignee", "tag", "roadmap"] as const;
export type Many = (typeof MANY)[number];

/** A view from the members of an address, whatever they say. */
export function viewOf(asked: Record<string, unknown>): View {
  const view: View = {};
  for (const name of MANY) {
    const values = [asked[name]].flat().filter((value): value is string => typeof value === "string" && value !== "");
    if (values.length > 0) view[name] = [...new Set(values)];
  }
  if (asked.state === "closed" || asked.state === "all") view.state = asked.state;
  if (typeof asked.words === "string") view.words = asked.words;
  if (asked.as === "list") view.as = "list";
  const sort = SORTS.find((sort) => sort === asked.sort);
  if (sort) view.sort = sort;
  if (asked.hidden === "1" || asked.hidden === true) view.hidden = true;
  return view;
}

/** An address's query as members, one that is there several times as an array: `?tag=web&tag=mail`. */
export function parsed(query: string): Record<string, unknown> {
  const members: Record<string, string | string[]> = {};
  for (const [name, value] of new URLSearchParams(query)) {
    const had = members[name];
    members[name] = had === undefined ? value : [had, value].flat();
  }
  return members;
}

/** A view as one address, however it was come to: the same filters are the same star. */
export function asStar({ words, ...view }: View): string {
  const sorted = Object.entries(view).map(([name, value]) => [name, Array.isArray(value) ? [...value].sort() : value] as const);
  return written({ ...Object.fromEntries(sorted.sort(([a], [b]) => (a < b ? -1 : 1))), ...(words?.trim() ? { words: words.trim() } : {}) });
}

export function written(members: Record<string, unknown>): string {
  const query = new URLSearchParams();
  for (const [name, value] of Object.entries(members)) {
    for (const one of [value].flat()) if (one !== undefined) query.append(name, one === true ? "1" : String(one));
  }
  const text = query.toString();
  return text ? `?${text}` : "";
}

export function isFiltered(view: View): boolean {
  return MANY.some((name) => view[name]) || view.words !== undefined;
}

/** A view without its filters. */
export function unfiltered({ as, sort, hidden, state }: View): View {
  return { ...(as && { as }), ...(sort && { sort }), ...(hidden && { hidden }), ...(state && { state }) };
}

/** A view in the board's own order. */
export function inOrder({ sort: _, ...view }: View): View {
  return view;
}

/** The person an id is by now. */
export function personNow({ people }: Pick<Shown, "people">, id: string): string {
  return people.find((person) => person.id === id || person.former_ids?.includes(id))?.id ?? id;
}

/** The roadmap item a work item is under, when the board has it as one. */
export function above(shown: Shown, item: Item): Item | undefined {
  if (item.kind || !item.roadmap) return undefined;
  const found = shown.byId.get(item.roadmap);
  return found?.kind ? found : undefined;
}

export function isFinished({ finished_list }: Pick<Shown, "finished_list">, item: Item): boolean {
  return item.closed || item.list === finished_list;
}

/** Whether every word is in the title, or the words are the item's number or one it had. */
export function hasWords(item: Item, words: string): boolean {
  const asked = words.toLowerCase().split(/\s+/).filter(Boolean);
  const number = asked.length === 1 ? Number(asked[0]!.replace(/^#/, "")) : Number.NaN;
  if (item.number === number || item.former_numbers?.includes(number)) return true;
  const title = item.title.toLowerCase();
  return asked.every((word) => title.includes(word));
}

/** What each order compares. The board's own is of the texts as they are: another language's rules would change it. */
const lastChanged = (a: Item, b: Item): number => (a.updated_at < b.updated_at ? 1 : -1);
const byPlace = (a: Item, b: Item): number => (a.place < b.place ? -1 : 1);

/** Why the work items of a list are not in the board's own order, where one can be put before another. */
export function notByPlace({ finished_list }: Pick<Shown, "finished_list">, view: View, list: string): Sort | "finished" | undefined {
  return list === finished_list ? "finished" : view.sort;
}

/** How many work items each value of one filter would leave beside the others that are on. */
export function tally(shown: Shown, view: View, by: Many): Map<string, number> {
  const { [by]: _, ...others } = view;
  const counts = new Map<string, number>();
  const one = (key: string) => counts.set(key, (counts.get(key) ?? 0) + 1);
  for (const item of seenIn(shown, others)) {
    if (by === "list") one(item.list);
    else if (by === "tag") item.tags.forEach(one);
    else if (by === "roadmap") one(above(shown, item)?.id ?? NONE);
    else if (item.assignee_id || item.assignee_may_be) [...new Set([item.assignee_id, ...(item.assignee_may_be ?? [])])].forEach((id) => id && one(id));
    else if (!item.assignee) one(NOBODY);
  }
  return counts;
}

/** Whether a work item is assigned to a person, or may be: a label that two people have had says no more. */
export const isOf = (item: Item, id: string): boolean => item.assignee_id === id || !!item.assignee_may_be?.includes(id);

/** The work items of a view, in its order. */
export function seenIn(shown: Shown, view: View): Item[] {
  const people = view.assignee?.map((id) => (id === NOBODY ? id : personNow(shown, id)));
  const fits = (item: Item): boolean => {
    if (item.kind) return false;
    if (view.state !== "all" && item.closed !== (view.state === "closed")) return false;
    if (view.list && !view.list.includes(item.list)) return false;
    if (view.tag && !view.tag.some((tag) => item.tags.includes(tag))) return false;
    if (view.roadmap && !view.roadmap.includes(above(shown, item)?.id ?? NONE)) return false;
    if (people && !people.some((id) => (id === NOBODY ? !item.assignee && !item.assignee_id : isOf(item, id)))) return false;
    return view.words === undefined || hasWords(item, view.words);
  };
  const items = shown.items.filter(fits);
  if (view.sort === "number") return items.reverse();
  return items.sort(view.sort === "changed" ? lastChanged : byPlace);
}

export interface Column {
  list: List;
  items: Item[];
  /** The board has this list no more, and only what is still in it keeps it here. */
  past: boolean;
}

/**
 * The lists of a view with what is in each. A work item is never missing because its list is. In the board's own order the
 * list for finished work has the last changed first: what was finished last is what is looked for there.
 */
export function columns(shown: Shown, view: View): Column[] {
  const byList = new Map<string, Item[]>();
  for (const item of seenIn(shown, view)) {
    const items = byList.get(item.list);
    if (items) items.push(item);
    else byList.set(item.list, [item]);
  }
  if (!view.sort && shown.finished_list) byList.get(shown.finished_list)?.sort(lastChanged);
  const asked = ({ key, hidden }: List) => (view.list ? view.list.includes(key) : !hidden || view.hidden);
  const now = shown.lists.filter(asked).map((list) => ({ list, items: byList.get(list.key) ?? [], past: false }));
  const gone = [...byList].filter(([key]) => !shown.lists.some((list) => list.key === key));
  const past = gone.map(([key, items]) => ({
    list: shown.past_lists.find((list) => list.key === key) ?? { key, name: key },
    items,
    past: true,
  }));
  return [...now, ...past];
}
