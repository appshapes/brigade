// What an act does to what is on the screen before the server has answered, what puts it back, and how it is said.

import type { Act, Assignee, Frame, Item, ItemWhole, List } from "../shapes.ts";

/** The parts of a board that an act can change. */
export interface Seen extends Frame {
  byId: ReadonlyMap<string, Item>;
}

export type ActOn<Do extends Act["do"]> = Extract<Act, { do: Do }>;

/** The work item an act is on; none for one on the lists or the roadmap's order, and for a new one. */
export function idOf(act: Act): string | undefined {
  return "id" in act ? act.id : undefined;
}

/** The key of a list that the server has not given one yet. No name has a line break in it, so it is never taken for one. */
export const keyFor = (name: string): string => `\n${name.toLowerCase()}`;
export const isKeyFor = (word: string): boolean => word.startsWith("\n");

/** The same act on the ids and the keys at the server, for a work item or a list that was added here a moment ago. */
export function withIds(act: Act, now: (id: string) => string): Act {
  const named = { ...act } as { id?: string; list?: string; lists?: string[]; was?: string[]; roadmap?: string | string[] | null };
  if (act.do === "lists") named.was = act.was.map(now);
  if (named.list) named.list = now(named.list);
  if (named.lists) named.lists = named.lists.map(now);
  if (named.id) named.id = now(named.id);
  if (typeof named.roadmap === "string") named.roadmap = now(named.roadmap);
  if (Array.isArray(named.roadmap)) named.roadmap = named.roadmap.map(now);
  if (act.do === "move" && typeof act.place === "object") {
    const place = Object.fromEntries(Object.entries(act.place).map(([word, id]) => [word, now(id)]));
    return { ...named, place } as Act;
  }
  return named as Act;
}

const hasTag = (tags: string[], tag: string): boolean => tags.some((one) => one.toLowerCase() === tag.toLowerCase());

/** The tags of a work item after an act. The board does the same. */
export function tagged(tags: string[], act: ActOn<"tag">): string[] {
  const kept = tags.filter((tag) => !hasTag(act.remove, tag));
  return [...kept, ...act.add.filter((tag) => !hasTag(kept, tag))];
}

export const keysOf = (lists: List[]): string[] => lists.map(({ key }) => key);

export const oneLine = (text: string): string => text.split(/\s+/).filter(Boolean).join(" ");

/** Whom an assignee is on the board. */
function assigned(to: Assignee, { people }: Frame): Pick<Item, "assignee" | "assignee_id"> {
  if (to === null) return {};
  if ("label" in to) return { assignee: to.label };
  return { assignee: people.find(({ id }) => id === to.person_id)?.name ?? "", assignee_id: to.person_id };
}

/** A work item as an act leaves it. */
export function after<Of extends Item | ItemWhole>(item: Of, act: Act, frame: Frame): Of {
  switch (act.do) {
    case "edit": {
      const next = { ...item };
      if (act.title) next.title = act.title.is;
      if (act.description && Array.isArray(next.comments)) (next as ItemWhole).description = act.description.is;
      return next;
    }
    case "move":
      return { ...item, list: act.list };
    case "assign": {
      const { assignee: _, assignee_id: __, assignee_may_be: ___, ...rest } = item;
      return { ...rest, ...assigned(act.to, frame) } as Of;
    }
    case "tag":
      return { ...item, tags: tagged(item.tags, act) };
    case "comment":
      return typeof item.comments === "number" ? { ...item, comments: item.comments + 1 } : item;
    case "close":
    case "reopen":
      return { ...item, closed: act.do === "close" };
    case "put": {
      const { roadmap: _, ...rest } = item;
      return (act.roadmap === null ? rest : { ...rest, roadmap: act.roadmap }) as Of;
    }
    default:
      return item;
  }
}

/** What the texts end in that an act gives its work item for a place: no other act's end so. */
export const markOf = (act_id: string): string => `!${act_id}`;
/** The mark a place ends in, when the server did not give it. */
export const markIn = (place: string): string | undefined => (place.includes("!") ? place.slice(place.lastIndexOf("!")) : undefined);

/** The place of a new work item until the server gave it a number: after every place there is, in the order they were made. */
export const placeOfNew = (count: number, act_id: string): string => `~${String(count).padStart(9, "0")}${markOf(act_id)}`;

/**
 * A place for a work item that an act moves, until the server says which it has: a text between those of its neighbours
 * there or, for an act that says no place in another list, where its number has it. None for one that changes no place.
 *
 * What the server gives has digits and letters alone. The two signs here come before them, so there is always room.
 */
export function placeFor({ id, list, place }: ActOn<"move">, { byId }: Pick<Seen, "byId">, act_id: string): string | undefined {
  if (place === undefined) {
    const item = byId.get(id);
    if (!item || item.list === list) return undefined;
    return (item.number ? `5${String(item.number).padStart(9, "0")}` : item.place) + markOf(act_id);
  }
  if (typeof place === "object" && "back" in place) return place.back;
  const others = [...byId.values()].filter((item) => item.list === list && !item.kind && item.id !== id).map((item) => item.place).sort();
  const at = (id: string | undefined) => others.indexOf((id !== undefined && byId.get(id)?.place) || "");
  let before = place === "top" ? 0 : others.length;
  if (typeof place === "object") {
    before = at(place.after) + 1 || at(place.before);
    if (before < 0) return undefined;
  }
  const [low = "", high] = [others[before - 1], others[before]];
  for (let deep = ""; ; deep += " ") {
    const text = `${low}${deep}${markOf(act_id)}`;
    if (high === undefined || text < high) return text;
  }
}

/** A new work item before the server gave it a number. */
export function added(act: ActOn<"add">, id: string, frame: Frame, at: string, place: string): Item {
  const list = act.list ?? frame.lists.find(({ hidden }) => !hidden)?.key ?? frame.lists[0]?.key ?? "";
  return {
    id, number: 0, title: act.title, list, place, tags: act.tags ?? [], state: "open", stands: "lists", closed: false,
    created_at: at, updated_at: at, comments: 0,
    ...(act.kind ? { kind: act.kind } : {}),
    ...(act.roadmap ? { roadmap: act.roadmap } : {}),
    ...assigned(act.assignee ?? null, frame),
  };
}

const bare = ({ key, name }: List): List => ({ key, name });

/** The lists, the roadmap's order and what hangs on them as an act leaves them. */
export function frameAfter(frame: Frame, act: Act): Frame {
  switch (act.do) {
    case "order":
      return { ...frame, roadmap: [...act.roadmap, ...frame.roadmap.filter((id) => !act.roadmap.includes(id))] };
    case "lists": {
      const known = [...frame.lists, ...frame.past_lists];
      const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();
      const lists = act.lists.flatMap((word) => {
        const list = known.find(({ key }) => key === word.toLowerCase()) ?? known.find(({ name }) => same(name, word));
        // One that the server refused to add is nowhere.
        return list ?? (isKeyFor(word) ? [] : { key: keyFor(word), name: word });
      });
      const past = known.filter(({ key }) => !lists.some((list) => list.key === key)).map(bare);
      return finishing({ ...frame, lists, past_lists: past });
    }
    case "rename-list": {
      const lists = frame.lists.map((list) => (list.key === act.list ? { ...list, name: act.name } : list));
      return { ...frame, lists };
    }
    case "hide-list":
    case "unhide-list": {
      const hide = act.do === "hide-list";
      const lists = frame.lists.map((list): List => {
        if (list.key !== act.list) return list;
        return hide ? { ...list, hidden: true } : bare(list);
      });
      return finishing({ ...frame, lists });
    }
    default:
      return frame;
  }
}

/** Until the server says which list is for finished work, the one it was stays, if it is there. */
function finishing(frame: Frame): Frame {
  const { finished_list, lists } = frame;
  return lists.some(({ key }) => key === finished_list) ? frame : { ...frame, finished_list: null };
}

/** The acts that put an act back, or why nothing can. */
export type Undo = { acts: Act[] } | { not: string };

/**
 * What puts `act` back, given the board before it and the board now.
 *
 * It puts back what the act itself changed. What somebody else has changed since is theirs, and stays.
 */
export function undo(act: Act, before: Seen, now: Seen, id: string | undefined): Undo {
  const [was, is] = [id ? before.byId.get(id) : undefined, id ? now.byId.get(id) : undefined];
  const since = { not: "Somebody has changed that since, so nothing was put back." };
  switch (act.do) {
    case "add":
      return id && is && !is.closed ? { acts: [{ do: "close", id }] } : { not: "It is closed already." };
    case "comment":
      return { not: "A comment cannot be taken back." };
    case "edit": {
      const back: ActOn<"edit"> = { do: "edit", id: act.id };
      if (act.title) back.title = { was: act.title.is, is: act.title.was };
      if (act.description) back.description = { was: act.description.is, is: act.description.was };
      return { acts: [back] };
    }
    case "move": {
      if (!was || is?.list !== act.list) return since;
      // One that the server answered has the place it was given. Nothing puts a roadmap item elsewhere in a list.
      if (!is.kind && typeof act.place === "object" && "back" in act.place && is.place !== act.place.back) return since;
      if (!now.lists.some(({ key }) => key === was.list)) {
        const name = before.past_lists.find(({ key }) => key === was.list)?.name ?? was.list;
        return { not: `It came from the list ${name}, which the board does not have any more. Bring that list back first.` };
      }
      // A roadmap item's order is the roadmap's, and no act gives it a place in a list.
      return { acts: [{ do: "move", id: act.id, list: was.list, ...(!was.kind && { place: { back: was.place } }) }] };
    }
    case "assign": {
      const to = assigned(act.to, now);
      if (!was || !is || is.assignee_id !== to.assignee_id || (!to.assignee_id && is.assignee !== to.assignee)) return since;
      return { acts: [{ do: "assign", id: act.id, to: assigneeOf(was) }] };
    }
    case "tag":
      if (!was) return since;
      const add = was.tags.filter((tag) => hasTag(act.remove, tag));
      // A tag that was there already was not added, so it stays, unless it was there in other letters and taken off.
      const remove = act.add.filter((tag) => !hasTag(was.tags, tag) || hasTag(act.remove, tag));
      if (add.length + remove.length === 0) return { not: "It changed nothing, so there is nothing to put back." };
      return { acts: [{ do: "tag", id: act.id, add, remove }] };
    case "close":
      return is?.closed ? { acts: [{ do: "reopen", id: act.id }] } : since;
    case "reopen":
      return is && !is.closed ? { acts: [{ do: "close", id: act.id }] } : since;
    case "put": {
      if (!was || (is?.roadmap ?? null) !== act.roadmap) return since;
      const above = was.roadmap ? now.byId.get(was.roadmap) : undefined;
      if (above?.closed) {
        return { not: `It was under ${above.number} "${above.title}", which is closed. Reopen that roadmap item first.` };
      }
      return { acts: [{ do: "put", id: act.id, roadmap: above ? above.id : null }] };
    }
    case "order":
      if (act.roadmap.some((id, at) => now.roadmap[at] !== id)) return since;
      return { acts: [{ do: "order", roadmap: before.roadmap.filter((id) => now.roadmap.includes(id)) }] };
    case "lists": {
      const stands = act.lists.length === now.lists.length && act.lists.every((word, at) => {
        const { key, name } = now.lists[at]!;
        return key === word || name.toLowerCase() === word.toLowerCase();
      });
      if (!stands) return since;
      // One that was hidden and dropped comes back shown, so it is hidden again.
      const again = before.lists.filter(({ key, hidden }) => hidden && !now.lists.some((list) => list.key === key));
      return {
        acts: [{ do: "lists", was: keysOf(now.lists), lists: keysOf(before.lists) }, ...again.map(({ key }): Act => ({ do: "hide-list", list: key }))],
      };
    }
    case "rename-list": {
      const [had, has] = [before, now].map(({ lists }) => lists.find(({ key }) => key === act.list)?.name);
      return had && has === act.name ? { acts: [{ do: "rename-list", list: act.list, name: had }] } : since;
    }
    case "hide-list":
      return { acts: [{ do: "unhide-list", list: act.list }] };
    case "unhide-list":
      return { acts: [{ do: "hide-list", list: act.list }] };
  }
}

export function assigneeOf({ assignee, assignee_id }: Item): Assignee {
  if (assignee_id) return { person_id: assignee_id };
  return assignee ? { label: assignee } : null;
}

/** Where a work item is in its list, in the board's order: an open one among the open ones, a closed one among the closed. */
function rankOf({ id, list, place, closed }: Item, { byId }: Seen): string {
  const others = [...byId.values()].filter((item) => item.list === list && !item.kind && item.closed === closed && item.id !== id);
  return `${1 + others.filter((item) => item.place < place).length} of ${others.length + 1}`;
}

/** What was done, in a few words, given the board before it and after it. */
export function said(act: Act, seen: Seen, then: Seen): string {
  const item = "id" in act ? seen.byId.get(act.id) : undefined;
  const name = item?.number ? String(item.number) : "The new work item";
  const list = (key: string) => seen.lists.find((list) => list.key === key)?.name ?? key;
  switch (act.do) {
    case "add":
      return act.kind ? `Added the roadmap item "${act.title}"` : `Added "${act.title}"`;
    case "edit":
      return `${name} edited`;
    case "move": {
      const is = then.byId.get(act.id);
      return item?.list === act.list && is ? `${name} is ${rankOf(is, then)} in ${list(act.list)}` : `${name} moved to ${list(act.list)}`;
    }
    case "assign":
      return act.to === null ? `${name} is nobody's now` : `${name} assigned to ${assigned(act.to, seen).assignee}`;
    case "tag":
      if (act.add.length === 0) return `${act.remove.join(", ")} taken off ${name}`;
      return `${name} tagged ${act.add.join(", ")}${act.remove.length > 0 ? `, and ${act.remove.join(", ")} taken off` : ""}`;
    case "comment":
      return `Commented on ${name}`;
    case "close":
      return `${name} closed`;
    case "reopen":
      return `${name} open again`;
    case "put": {
      const above = act.roadmap ? seen.byId.get(act.roadmap) : undefined;
      return above ? `${name} put under ${above.number} "${above.title}"` : `${name} is under no roadmap item now`;
    }
    case "order":
      return "The roadmap has another order";
    case "lists":
      return `The lists are ${act.lists.map(list).join(", ")}`;
    case "rename-list":
      return `A list is called ${act.name} now`;
    case "hide-list":
      return `${list(act.list)} is hidden`;
    case "unhide-list":
      return `${list(act.list)} is shown`;
  }
}
