// Which work items a page shows: all of it is in the address, so an address that is sent shows the same.

import type { Item, List, ReleaseName, Stands, Wait } from "../shapes.ts";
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
  /** The board on Trello that its card is on, by its name. */
  board?: string[];
  /** Those alone that are urgent now. */
  urgent?: true;
  /** Without it, what is on the board: neither put off nor ended. */
  state?: (typeof STATES)[number];
  /** Words in the title, or a number. */
  words?: string;
  /** Without it, columns. */
  as?: "list";
  /** Without it, the board's own order. */
  sort?: Sort;
  /** The hidden lists too. */
  hidden?: true;
}

const STATES = ["later", "ended", "all"] as const;
const MANY = ["list", "assignee", "tag", "roadmap", "board"] as const;
export type Many = (typeof MANY)[number];

/** A view from the members of an address, whatever they say. */
export function viewOf(asked: Record<string, unknown>): View {
  const view: View = {};
  for (const name of MANY) {
    const values = [asked[name]].flat().filter((value): value is string => typeof value === "string" && value !== "");
    if (values.length > 0) view[name] = [...new Set(values)];
  }
  if (asked.urgent === "1" || asked.urgent === true) view.urgent = true;
  // An address from before the board said how something ended.
  const state = asked.state === "closed" ? "ended" : STATES.find((state) => state === asked.state);
  if (state) view.state = state;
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
  return MANY.some((name) => view[name]) || !!view.urgent || view.words !== undefined;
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

/** Whether two lines name one person: by who they are, and by the name alone where neither says that. */
export const isOnePerson = (shown: Parameters<typeof personNow>[0], one: { name: string | undefined; id: string | undefined }, other: { name: string | undefined; id: string | undefined }): boolean =>
  one.id === undefined && other.id === undefined ? one.name === other.name : one.id !== undefined && other.id !== undefined && personNow(shown, one.id) === personNow(shown, other.id);

/** The roadmap item a work item is under, when the board has it as one. */
export function above(shown: Pick<Shown, "byId">, item: Item): Item | undefined {
  if (item.kind || !item.roadmap) return undefined;
  const found = shown.byId.get(item.roadmap);
  return found?.kind ? found : undefined;
}

/** Whether somebody said that it ended, whatever they said of how: it is off the board. */
export const hasEnded = ({ state }: Pick<Item, "state">): boolean => state === "done" || state === "dropped" || state === "ended";

/** Whether the board leaves it out: it ended, or it is done and a release carried it. */
export const isOff = (item: Pick<Item, "state" | "shipped">): boolean => hasEnded(item) || !!item.shipped;

/** Whether it is work now, wherever it is. */
export const isWork = ({ stands }: Pick<Item, "stands">): boolean => stands === "lists";

/**
 * Whether it is urgent now: it is marked so, and is work or put off. The mark stays on what is over, and counts again once that
 * is opened. A roadmap item takes none.
 */
export const isUrgent = (item: Pick<Item, "urgent" | "kind" | "stands">): boolean => !!item.urgent && canBeUrgent(item);
export const canBeUrgent = ({ kind, stands }: Pick<Item, "kind" | "stands">): boolean => !kind && (stands === "lists" || stands === "later");

/** The urgent ones before the others, and each of the two in the order they had: for what is short. On the board the mark moves nothing. */
export const urgentFirst = (items: Item[]): Item[] => [...items.filter(isUrgent), ...items.filter((item) => !isUrgent(item))];

/**
 * The roadmap with an item at a place among some others of it: right before the one that is there, or right after the last. The
 * roadmap has one order, so what is not among them keeps its place.
 */
export function reordered(roadmap: string[], id: string, others: string[], place: number): string[] {
  const rest = roadmap.filter((other) => other !== id);
  const at = place < others.length ? rest.indexOf(others[place]!) : rest.indexOf(others.at(-1)!) + 1;
  return rest.toSpliced(at, 0, id);
}

/** Where an open roadmap item stands on the roadmap. */
export type Part = "settle" | "now" | "next" | "later";
export const PART_NAMES: Record<Part, string> = { settle: "To settle", now: "Now", next: "Next", later: "Later" };

export interface Roadmap {
  /** The work items under each roadmap item. */
  under: Map<string, Item[]>;
  parts: Record<Part, Item[]>;
}

const roadmaps = new WeakMap<object, Roadmap>();

/** The open roadmap items by where each stands, which only its work says and nobody writes, in the roadmap's order. */
export function roadmapOf(shown: Pick<Shown, "items" | "byId" | "roadmap" | "lists" | "finished_list">): Roadmap {
  const had = roadmaps.get(shown);
  if (had) return had;
  const under = new Map<string, Item[]>();
  for (const item of shown.items) {
    const id = above(shown, item)?.id;
    if (id === undefined) continue;
    const items = under.get(id);
    if (items) items.push(item);
    else under.set(id, [item]);
  }
  const parts: Roadmap["parts"] = { settle: [], now: [], next: [], later: [] };
  for (const id of shown.roadmap) {
    const goal = shown.byId.get(id);
    if (goal?.stands === "later") parts.later.push(goal);
    if (!goal || !isWork(goal)) continue;
    const all = under.get(id) ?? [];
    const work = all.filter(isWork);
    const part = all.length > 0 && work.length === 0 ? "settle" : work.some((item) => isInProgress(shown, item)) ? "now" : "next";
    parts[part].push(goal);
  }
  roadmaps.set(shown, { under, parts });
  return { under, parts };
}

/** Where a roadmap item stands; nothing for one that is over. */
export const partOf = (shown: Parameters<typeof roadmapOf>[0], id: string): Part | undefined =>
  (["settle", "now", "next", "later"] as const).find((part) => roadmapOf(shown).parts[part].some((item) => item.id === id));

/** How many items stand in each way. */
export type Counts = Record<Stands, number>;

export const NO_COUNTS: Readonly<Counts> = { done: 0, dropped: 0, later: 0, ended: 0, lists: 0 };

export function countsOf(items: Iterable<Pick<Item, "stands">>): Counts {
  const counts: Counts = { ...NO_COUNTS };
  for (const { stands } of items) counts[stands] += 1;
  return counts;
}

/** Counts in the words of every listing: done and on the lists always, the others when there are any. */
export function inWords({ done, dropped, later, ended, lists }: Counts): string {
  const some = [[dropped, "dropped"], [later, "later"], [ended, "ended, not said how"]].flatMap(([count, word]) => (count ? [`${count} ${word}`] : []));
  return [`${done} done`, ...some, `${lists} on the lists`].join(", ");
}

/** What says how an item stands: the lists, and the roadmap item it is under. */
type Around = Pick<Shown, "lists" | "finished_list" | "byId">;

/** Whether work in a list is under way: in Doing, and from there to the list for finished work. */
function isUnderWay({ lists, finished_list }: Around, list: string): boolean {
  const shown = lists.filter(({ hidden }) => !hidden).map(({ key }) => key);
  const [here, doing, end] = [list, "doing", finished_list].map((key) => shown.indexOf(key ?? ""));
  return here! >= 0 && (here === doing || (here! > Math.max(doing!, 0) && here! < (end! < 0 ? shown.length : end!)));
}

/** The roadmap items that one stands with, itself among them, in their order: of one project alone, where the page shows no other. */
export const besideOf = (shown: Parameters<typeof roadmapOf>[0], id: string, project?: string): string[] =>
  Object.values(roadmapOf(shown).parts).map((part) => part.filter((item) => !project || item.in_project === project).map((item) => item.id)).find((ids) => ids.includes(id)) ?? [];

/**
 * A roadmap item that nobody said is over or put off, and is, because of a list it was in when a roadmap item had one. To say
 * that it is open takes it out of that list.
 */
export const isByItsList = ({ kind, state, stands }: Pick<Item, "kind" | "state" | "stands">): boolean => !!kind && state === "open" && stands !== "lists";

export const isInProgress = (around: Around, item: Pick<Item, "stands" | "list">): boolean => isWork(item) && isUnderWay(around, item.list);

/** How an item stands, as the server counts it (ADR 0068): for what this tab did, until the server's answer is there. */
export function standsOf(around: Around, { state, list, kind, roadmap }: Pick<Item, "state" | "list" | "kind" | "roadmap">): Stands {
  if (state === "done" || state === "dropped" || state === "later") return state;
  if (list === around.finished_list) return "done";
  if (state === "ended") return state;
  if (around.lists.some(({ key, hidden }) => hidden && key === list)) return "later";
  const goal = !kind && roadmap ? around.byId.get(roadmap) : undefined;
  return goal?.kind && !isUnderWay(around, list) && standsOf(around, goal) === "later" ? "later" : "lists";
}

/** What an item waits on now: nothing once it is over, and nothing that is done. */
export function waitsOf(shown: Pick<Shown, "byId" | "projects">, { state, stands, waits_on = [] }: Item): Wait[] {
  if (stands === "done" || hasEnded({ state })) return [];
  return waits_on.filter((wait) => {
    if ("item" in wait) return shown.byId.get(wait.item)?.stands !== "done";
    if (!("release" in wait)) return true;
    // One that the board has no more is of a project that was dropped, and so is everything that hung on it.
    const on = releaseOf(shown, wait.release);
    return !!on && (!on.published || !!on.dropped);
  });
}

/** A release by its id, and the name of its project. */
export function releaseOf({ projects = [] }: Pick<Shown, "projects">, id: string): (ReleaseName & { project: string }) | undefined {
  for (const { name: project, releases = [] } of projects) {
    const found = releases.find((one) => one.id === id);
    if (found) return { ...found, project };
  }
  return undefined;
}

/**
 * The releases that an item is in, and by what: by `its own` name, `with` its roadmap item, which nobody writes on it, or because one
 * `carried` it that it does not name. `isAsked` when it is out and nobody has said whether it was in it. Nothing where there is no
 * release to say. A name of its own that a release carried before the item was opened again counts no more once its roadmap item is in another.
 */
export interface GoesOut {
  releases: ReleaseName[];
  by: "own" | "roadmap" | "carried";
  isAsked: boolean;
}

/** The releases still to come of the project that an item is in, the next one first. */
export const toCome = ({ projects }: Pick<Shown, "projects">, item: Pick<Item, "in_project">): ReleaseName[] =>
  projects?.find(({ id }) => id === item.in_project)?.releases?.filter(({ dropped, published }) => !dropped && !published) ?? [];

/** Whether an item can go out: what is put off, dropped, or ended with nobody saying how goes out in nothing. */
export const canGoOut = ({ stands }: Pick<Item, "stands">): boolean => stands === "lists" || stands === "done";

export function goesOutIn(shown: Pick<Shown, "byId" | "projects">, item: Item): GoesOut | undefined {
  const named = (ids: readonly string[] = []) => ids.flatMap((id) => releaseOf(shown, id) ?? []).filter(({ dropped }) => !dropped);
  const all = named(item.releases);
  const how = (id: string) => item.in_releases?.[id];
  const counts = all.filter(({ id }) => how(id) !== "earlier");
  // One that came out without it is left out while another is still to come. After that it is why the item is still on the lists.
  const without = counts.filter(({ id }) => how(id) === "without");
  const own = without.length === 0 ? counts : counts.some(({ published }) => !published) ? counts.filter((one) => !without.includes(one)) : without;
  if (own.length > 0) return { releases: own, by: "own", isAsked: own.length === 1 && !!own[0]!.published && how(own[0]!.id) === "unsaid" };
  const carried = item.shipped ? named(item.carried_by) : [];
  if (carried.length > 0) return { releases: carried, by: "carried", isAsked: false };
  const over = above(shown, item);
  const said = item.with_roadmap ?? {};
  const ofItsProject = item.project && new Set(shown.projects?.find(({ id }) => id === item.project)?.releases?.map(({ id }) => id));
  // What somebody just did is here before the server has said what follows; what was closed is as the server says.
  const follows = canGoOut(item) && over && canGoOut(over) && !item.shipped
    ? named(over.releases).filter(({ id, published }) => (published ? said[id] === "unsaid" : hasEnded(item) ? said[id] === "planned" : !ofItsProject || ofItsProject.has(id)))
    : [];
  if (follows.length > 0) return { releases: follows, by: "roadmap", isAsked: follows.length === 1 && !!follows[0]!.published };
  if (all.length > 0) return { releases: all, by: "own", isAsked: false };
  return shown.projects?.find(({ id }) => id === item.in_project)?.releases?.some(({ dropped }) => !dropped) ? { releases: [], by: "own", isAsked: false } : undefined;
}

/**
 * All that is written of what an item waits on, with one wait more. What is over for now stays written, because it is back once
 * that is opened again, and goes only where there is no room.
 */
export function withWait(shown: Pick<Shown, "byId" | "projects" | "limits">, item: Item, wait: Wait): Wait[] {
  const all = item.waits_on ?? [];
  const holds = waitsOf(shown, item);
  const isFull = all.filter((one) => !isAsked(one)).length >= shown.limits.waits;
  return [...(isFull ? all.filter((one) => holds.includes(one)) : all), wait];
}

/** Whether it is an open question that somebody is asked: the answer ends that wait, and nobody takes it off. */
export const isAsked = (wait: Wait): boolean => "question" in wait && !!wait.question;

/** Whether what a wait is on will not come, so that a person says whether it is still needed. */
export function isLost(shown: Pick<Shown, "byId" | "projects">, wait: Wait): boolean {
  if ("release" in wait) return !!releaseOf(shown, wait.release)?.dropped;
  const on = "item" in wait ? shown.byId.get(wait.item) : undefined;
  return on?.stands === "dropped" || on?.stands === "ended";
}

/** Whether every word is in the title, or the words are the item's number, one it had or its card's. */
export function hasWords(item: Item, words: string): boolean {
  const asked = words.toLowerCase().split(/\s+/).filter(Boolean);
  const number = asked.length === 1 ? Number(asked[0]!.replace(/^#/, "")) : Number.NaN;
  if (asked.length === 1 && [item.key, ...(item.former_keys ?? [])].some((key) => key?.toLowerCase() === asked[0])) return true;
  if (item.number === number || item.number_there === number || item.former_numbers?.includes(number)) return true;
  const title = item.title.toLowerCase();
  return asked.every((word) => title.includes(word));
}

/** `text` in parts, and of each whether it is one of `words` or in one. Letter case is no difference. */
export function marked(text: string, words: string): [part: string, is: boolean][] {
  // As the server compares them: one letter stays one, so that a place in the one text is that place in the other.
  const as = (is: string, letter: string) => (is.length === letter.length ? is : letter);
  const plain = (text: string) => [...text].map((letter) => (letter === "İ" ? "i" : as(as(letter.toUpperCase(), letter).toLowerCase(), letter))).join("");
  const all = plain(text);
  const is = new Array<boolean>(all.length).fill(false);
  for (const word of new Set(plain(words).split(/\s+/).filter(Boolean))) {
    for (let at = all.indexOf(word); at >= 0; at = all.indexOf(word, at + 1)) is.fill(true, at, at + word.length);
  }
  const parts: [string, boolean][] = [];
  for (let from = 0, at = 1; at <= all.length; at++) {
    if (at < all.length && is[at] === is[from]) continue;
    parts.push([text.slice(from, at), is[from]!]);
    from = at;
  }
  return parts;
}

/** What each order compares. The board's own is of the texts as they are: another language's rules would change it. */
const upwards = (a: string, b: string): number => (a < b ? -1 : a > b ? 1 : 0);
/** Of two that changed in one moment the one with the lower id is first, as in the server's search. */
export const lastChanged = (a: Item, b: Item): number => upwards(b.updated_at, a.updated_at) || upwards(a.id, b.id);
const byPlace = (a: Item, b: Item): number => upwards(a.place, b.place) || upwards(a.id, b.id);

/** Why the work items of a list are not in the board's own order, where one can be put before another. */
export function notByPlace({ finished_list }: Pick<Shown, "finished_list">, view: View, list: string): Sort | "finished" | undefined {
  return list === finished_list ? "finished" : view.sort;
}

/** The values of one filter that a work item has. */
function valuesOf(shown: Shown, item: Item, by: Many): string[] {
  if (by === "list") return [item.list];
  if (by === "tag") return [...new Set(item.tags)];
  if (by === "roadmap") return [above(shown, item)?.id ?? NONE];
  if (by === "board") return [item.board_there || NONE];
  const people = [item.assignee_id, ...(item.assignee_may_be ?? [])].filter((id) => id !== undefined);
  return people.length > 0 ? [...new Set(people)] : item.assignee ? [] : [NOBODY];
}


const ofBoards = new WeakMap<object, string[]>();
/** The boards on Trello and the spaces of Jira that work here is from, those with the most first: also one that was let go of, whose work stays. */
export function boardsThere(shown: Pick<Shown, "items">): string[] {
  const had = ofBoards.get(shown.items);
  if (had) return had;
  const counts = new Map<string, number>();
  for (const item of shown.items) {
    const name = item.kind ? undefined : item.board_there;
    if (name) counts.set(name, (counts.get(name) ?? 0) + 1);
  }
  const names = [...counts].sort(([a, many], [b, more]) => more - many || a.localeCompare(b)).map(([name]) => name);
  ofBoards.set(shown.items, names);
  return names;
}
/** What one of them is called, and several: work with a key is from a space of Jira. */
export function boardThere({ items }: Pick<Shown, "items">): { one: string; many: string } {
  const from = items.filter(({ kind, board_there }) => !kind && board_there);
  const keyed = from.filter(({ key }) => key).length;
  if (keyed === 0) return { one: "Trello board", many: "Trello boards" };
  return keyed === from.length ? { one: "Jira space", many: "Jira spaces" } : { one: "Board or space", many: "Boards and spaces" };
}
/** What the board can be filtered by: by what it is from only where that tells one from another. */
export const filtersOf = (shown: Pick<Shown, "items">, view: View): Many[] => MANY.filter((by) => by !== "board" || !!view.board || boardsThere(shown).length > 1);

/** The values of one filter that are chosen, a person by who they are now. */
export const chosenOf = (shown: Shown, view: View, by: Many): string[] => (view[by] ?? []).map((key) => (by === "assignee" ? personNow(shown, key) : key));

/**
 * How many work items of the board each value of one filter has, beside the other filters that are on. With one of its values
 * chosen another adds to it, and has how many it would add.
 */
export function tally(shown: Shown, view: View, by: Many): Map<string, number> {
  const { [by]: _, ...others } = view;
  const chosen = chosenOf(shown, view, by);
  const counts = new Map<string, number>();
  // A list that is chosen is shown though it is hidden: of those each counts what it holds.
  for (const item of by === "list" ? seenIn(shown, others) : onBoard(shown, others)) {
    const values = valuesOf(shown, item, by);
    const isThere = values.some((key) => chosen.includes(key));
    for (const key of values) if (!isThere || chosen.includes(key)) counts.set(key, (counts.get(key) ?? 0) + 1);
  }
  return counts;
}

/** The work items that the board shows of a view: those of the lists that are on it. */
export const onBoard = (shown: Shown, view: View): Item[] => columns(shown, view).flatMap(({ items }) => items);

/** Whether a work item is assigned to a person, or may be: a label that two people have had says no more. */
export const isOf = (item: Item, id: string): boolean => item.assignee_id === id || !!item.assignee_may_be?.includes(id);

/** The work items of a view, in its order. */
export function seenIn(shown: Shown, view: View): Item[] {
  const people = view.assignee?.map((id) => (id === NOBODY ? id : personNow(shown, id)));
  // What a hidden list holds stands as put off, and is left out with the list alone.
  const hidden = new Set(shown.lists.filter((list) => list.hidden).map(({ key }) => key));
  const inState = (item: Item): boolean => {
    if (view.state === "all") return true;
    if (view.state === "ended" || isOff(item)) return view.state === "ended" && isOff(item);
    return (view.state === "later") === (item.stands === "later" && (view.state === "later" || item.state === "later" || !hidden.has(item.list)));
  };
  const fits = (item: Item): boolean => {
    if (item.kind || !inState(item)) return false;
    if (view.list && !view.list.includes(item.list)) return false;
    if (view.urgent && !isUrgent(item)) return false;
    if (view.tag && !view.tag.some((tag) => item.tags.includes(tag))) return false;
    if (view.roadmap && !view.roadmap.includes(above(shown, item)?.id ?? NONE)) return false;
    if (view.board && !view.board.includes(item.board_there || NONE)) return false;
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
  const asked = ({ key, hidden }: List) => (view.list ? view.list.includes(key) : !hidden || view.hidden || view.state === "later");
  const now = shown.lists.filter(asked).map((list) => ({ list, items: byList.get(list.key) ?? [], past: false }));
  const gone = [...byList].filter(([key]) => !shown.lists.some((list) => list.key === key));
  const past = gone.map(([key, items]) => ({
    list: shown.past_lists.find((list) => list.key === key) ?? { key, name: key },
    items,
    past: true,
  }));
  return [...now, ...past];
}
