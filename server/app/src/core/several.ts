// Several work items at once: which are chosen, what one deed is on each of them, and how it is said of all.

import type { Assignee, Item } from "../shapes.ts";
import { assigneeOf, type Act, type Seen } from "./acts.ts";
import { numbered } from "./elsewhere.ts";
import { canBeUrgent, hasEnded, isUrgent, type Column } from "./view.ts";

/** One thing that is done to every one of them. */
export type Deed =
  | { do: "state"; is: "open" | "later" | "done" | "dropped" }
  | { do: "move"; list: string }
  | { do: "assign"; to: Assignee }
  | { do: "put"; roadmap: string | null }
  | { do: "urgent"; is: boolean };

export const manyItems = (count: number): string => (count === 1 ? "1 work item" : `${count} work items`);

/** The acts of a deed, and why others have none: they are as it would have them, or have ended. In the words that say it. */
export function actsOf(deed: Deed, items: Item[], seen: Seen): { acts: Act[]; out: string[] } {
  const acts: Act[] = [];
  const out = new Map<string, number>();
  const leave = (why: string) => void out.set(why, (out.get(why) ?? 0) + 1);
  for (const item of items) {
    const { id } = item;
    switch (deed.do) {
      case "state":
        if (deed.is === "open") item.state === "open" ? leave("open already") : acts.push({ do: "state", id, is: "open" });
        // How it ended is somebody's word, and is not written over with those of many. Of what a release carried nobody has said it.
        else if (hasEnded(item)) leave("ended already");
        else if (item.state === deed.is) leave("put off already");
        else acts.push({ do: "state", id, is: deed.is });
        break;
      case "move":
        // What a release carried would be back on the board by it.
        if (item.shipped) leave("ended already");
        else if (item.list === deed.list) leave(`in ${listOf(seen, deed.list)} already`);
        // They stand at the end, in the order they had. Where finished work goes, the last changed is the first in any case.
        else acts.push({ do: "move", id, list: deed.list, ...(deed.list !== seen.finished_list && { place: "bottom" as const }) });
        break;
      case "assign":
        if (JSON.stringify(assigneeOf(item)) === JSON.stringify(deed.to)) leave(deed.to ? `${toWhom(seen, deed.to)} already` : "assigned to nobody already");
        else acts.push({ do: "assign", id, to: deed.to });
        break;
      case "put":
        if ((item.roadmap ?? null) === deed.roadmap) leave(deed.roadmap ? "under it already" : "under none already");
        else acts.push({ do: "put", id, roadmap: deed.roadmap });
        break;
      case "urgent":
        // It is not shown on what is over, so nobody means that with it.
        if (!canBeUrgent(item)) leave("ended already");
        else if (isUrgent(item) === deed.is) leave(deed.is ? "urgent already" : "not urgent already");
        else acts.push({ do: "urgent", id, is: deed.is });
    }
  }
  return { acts, out: [...out].map(([why, count]) => `${count} ${why.startsWith("ended") ? "had" : count === 1 ? "was" : "were"} ${why}`) };
}

const listOf = ({ lists, past_lists }: Seen, key: string): string => [...lists, ...past_lists].find((list) => list.key === key)?.name ?? key;
const toWhom = ({ people }: Seen, to: NonNullable<Assignee>): string =>
  `assigned to ${"label" in to ? to.label : (people.find(({ id }) => id === to.person_id)?.name ?? "somebody")}`;

/** What was done to them: "closed as done". The same words say what was not done to those that were refused. */
export function doneTo(deed: Deed, seen: Seen): string {
  switch (deed.do) {
    case "state":
      return { open: "opened again", later: "put off", done: "closed as done", dropped: "closed as dropped" }[deed.is];
    case "move":
      return `moved to ${listOf(seen, deed.list)}`;
    case "assign":
      return deed.to ? toWhom(seen, deed.to) : "assigned to nobody";
    case "put": {
      const goal = deed.roadmap === null ? undefined : seen.byId.get(deed.roadmap);
      return deed.roadmap === null ? "taken off their roadmap items" : `put under ${goal ? `${numbered(goal)} "${goal.title}"` : "a roadmap item"}`;
    }
    case "urgent":
      return deed.is ? "marked as urgent" : "no longer urgent";
  }
}

/** What is still to be said of those that were taken up, or moved, and are no work now all the same. */
export function staysOff(deed: Deed, ids: string[], then: Seen): string[] {
  if (deed.do !== "move" && !(deed.do === "state" && deed.is === "open")) return [];
  const isHidden = (list: string) => then.lists.some(({ key, hidden }) => hidden && key === list);
  const off = ids.filter((id) => {
    const item = then.byId.get(id);
    return item?.stands === "later" && !isHidden(item.list);
  }).length;
  return off > 0 ? [`${off} ${off === 1 ? "is" : "are"} put off still, with the roadmap item above`] : [];
}

export const sentences = (all: string[]): string => all.map((one) => `${one}.`).join(" ");

/**
 * The work items that somebody chose. It is held against what the page shows of the board, drawn or not (`among`): one that the
 * filters or somebody else took away is let go, and is not chosen again when it comes back.
 */
export class Choice {
  private ids: ReadonlySet<string> = new Set();
  /** Where the next run begins, and what was chosen before it did: a run that is made shorter lets go only of its own. */
  private run: { from: string; to: string; before: ReadonlySet<string> } | undefined;
  private listeners = new Set<() => void>();
  private readonly now: (id: string) => string;

  constructor(now: (id: string) => string) {
    this.now = now;
  }

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };
  /** Another object whenever another one is chosen. */
  all = (): ReadonlySet<string> => this.ids;

  private put(ids: ReadonlySet<string>, run: Choice["run"]): void {
    this.run = run;
    if (ids.size === 0 && this.ids.size === 0) return;
    this.ids = ids;
    for (const listener of this.listeners) listener();
  }

  /** Those that are chosen, in the order of the page. */
  among(all: Column[]): Item[] {
    if (this.ids.size === 0) return [];
    const ids = new Set([...this.ids].map(this.now));
    return all.flatMap(({ items }) => items.filter(({ id }) => ids.has(id)));
  }

  /** Lets go of what the page does not show any more. */
  settle(all: Column[]): void {
    if (this.ids.size === 0) return;
    const now = this.among(all);
    if (now.length === this.ids.size) return;
    const ids = new Set(now.map(({ id }) => id));
    // Nor does a run that goes on from here bring it back.
    this.put(ids, this.run && { ...this.run, before: new Set([...this.run.before].map(this.now).filter((id) => ids.has(id))) });
  }

  /** Chooses one, or lets it go. */
  turn(id: string): void {
    const ids = new Set([...this.ids].map(this.now));
    if (!ids.delete(id)) ids.add(id);
    this.put(ids, { from: id, to: id, before: ids });
  }

  /**
   * Chooses all from the last one that was chosen, or let go, to this one, where both are in one list; else it begins anew here.
   * `from` is where a key goes on from: a run that did not end there is another one.
   */
  runTo(id: string, all: Column[], from?: string): void {
    const items = all.find(({ items }) => items.some((one) => one.id === id))?.items ?? [];
    const at = (one: string) => items.findIndex(({ id }) => id === this.now(one));
    const had = this.run && at(this.run.from) >= 0 && (from === undefined || this.now(this.run.to) === from) ? this.run : undefined;
    const run = had ?? { from: from ?? id, before: this.ids };
    const [first, last] = [at(run.from), at(id)].sort((a, b) => a - b) as [number, number];
    if (first < 0) return;
    const ids = new Set([...run.before].map(this.now));
    for (const item of items.slice(first, last + 1)) ids.add(item.id);
    this.put(ids, { ...run, to: id });
  }

  /** All of a list, or none of it when all are. */
  turnAll(items: Item[]): void {
    const ids = new Set([...this.ids].map(this.now));
    const isAll = items.every(({ id }) => ids.has(id));
    for (const { id } of items) isAll ? ids.delete(id) : ids.add(id);
    this.put(ids, undefined);
  }
  addAll(items: Item[]): void {
    this.put(new Set([...[...this.ids].map(this.now), ...items.map(({ id }) => id)]), undefined);
  }

  /** Chooses these again, unless something else was chosen meanwhile. */
  again(ids: string[]): void {
    if (this.ids.size === 0) this.put(new Set(ids), undefined);
  }

  letGo(): void {
    this.put(new Set(), undefined);
  }
}

/** What the mark is to be on all that are chosen: on, while one that can have it has it not. Nothing where none can. */
export function markFor(items: Item[]): boolean | undefined {
  const can = items.filter(canBeUrgent);
  return can.length === 0 ? undefined : !can.every(isUrgent);
}

/** Whether what is chosen has any that can be closed, and any that can be opened again. */
export const canBe = (items: Item[]): { closed: boolean; opened: boolean } => ({
  closed: items.some((item) => !hasEnded(item)),
  opened: items.some(({ state }) => state !== "open"),
});
