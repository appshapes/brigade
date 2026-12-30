// What is a person's own in this browser: when they last looked, and which comments of a work item they have seen. The board
// has nothing of it. `whose` names the team and the person: two people who use one browser do not see each other's.

import type { Comment, Item, ItemWhole, Person } from "../shapes.ts";
import { personThere } from "./elsewhere.ts";

const listeners = new Set<() => void>();
export const onOwn = (listener: () => void): (() => void) => {
  listeners.add(listener);
  return () => listeners.delete(listener);
};
// Another tab of this browser opened a work item.
globalThis.addEventListener?.("storage", ({ key }) => {
  const whose = key?.startsWith("brigade-seen ") ? key.slice("brigade-seen ".length) : undefined;
  if (whose === undefined) return;
  // What was seen here stays seen, also when this browser keeps nothing more.
  seenOfAll.set(whose, together(seenOfAll.get(whose), kept(whose)));
  tell();
});

function tell(): void {
  for (const listener of listeners) listener();
}

function get(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function set(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    // A full or a forbidden store: it is not kept, and nothing else is wrong.
  }
}

/** Something small of a person's own, by its name: `undefined` where nothing is kept, or not by this app. */
const small = new Map<string, unknown>();
export function own(key: string): unknown {
  try {
    const kept = get(key);
    // What the browser does not keep holds in this tab.
    return kept === null ? small.get(key) : JSON.parse(kept);
  } catch {
    return undefined;
  }
}
export function ownIs(key: string, value: unknown): void {
  small.set(key, value);
  set(key, JSON.stringify(value));
  tell();
}

/**
 * What the person has seen of one work item: its comments, and the states of it in which they were all seen, so that nothing
 * is read again for nothing. Which comments and not how many: one that was written offline comes in between the others, and one
 * of the person's own may be refused after they saw it.
 */
export interface Seen {
  comments: readonly string[];
  states: readonly string[];
  /** How many of others' it had, for how much room Home holds and for nothing else: whose a comment is can change. */
  others?: number;
}
type SeenOfAll = Readonly<Record<string, Seen>>;
const seenOfAll = new Map<string, SeenOfAll>();

/**
 * A short name for a comment, made of what never changes in it: who wrote it is worked out anew when the owner says who
 * somebody is. Neither its text nor a person can be read from it. One that came from another tool can be written anew or deleted
 * there, which makes it no other comment: it has the id it has there.
 */
const markOf = ({ at, session, text, decision, theirs }: Comment): string => shortOf(theirs?.id ? `${theirs.tool} ${theirs.id}` : `${at} ${session} ${text}${decision?.version ?? ""}`);

/** A few letters for a text, which hold none of its words. */
export function shortOf(text: string): string {
  let mark = 0x811c9dc5;
  for (const letter of text) mark = Math.imul(mark ^ letter.codePointAt(0)!, 0x01000193) >>> 0;
  return mark.toString(36);
}

/** A comment written on a slow clock leaves the time as it was, and is one more. */
export const stateOf = (item: Pick<Item, "updated_at">, comments: number): string => `${comments} ${item.updated_at}`;
/**
 * Whether others have written more in a work item than was seen of theirs, and the person has not answered, as far as its row says.
 * What is for the person has a line of its own, and is not counted.
 */
export const hasOthers = ({ comments, commented, old_comments = 0, answered_by, notes }: Pick<Item, "comments" | "commented" | "old_comments" | "answered_by" | "notes">, seen: Seen | undefined, you: string): boolean =>
  answered_by !== you && comments - old_comments - (commented?.[you] ?? 0) - (notes?.[you] ?? []).filter(({ version, by_id }) => by_id !== you && !isNoteSeen(seen, version)).length > (seen?.others ?? 0);
/** Whether the person has opened the work item since this note is on it. */
export const isNoteSeen = (seen: Seen | undefined, version: string): boolean => !!seen?.comments.includes(version);
/** Whether everything in a work item was seen as it now is. */
export const isSeen = (item: Item, seen: Seen | undefined): boolean => !!seen?.states.includes(stateOf(item, item.comments));

/** Whether it is the person's own word, or what they wrote in another tool, which is no news to them and their word here in nothing else. */
const isTheirs = ({ by_id, theirs }: Comment, you: string, people: readonly Person[]): boolean => (theirs ? personThere(people, theirs) : by_id) === you;

/** Whether the person did it with their own hand, and no session of theirs. */
export const isBy = ({ by_id, session }: { by_id?: string; session?: string }, id: string): boolean => by_id === id && !session;

/**
 * The comment that waits for the person: the last one by somebody else that they have not seen, unless they have answered it
 * since. Where this browser has no mark, that is what the board itself says: whatever stands after their own last word.
 */
export function waitsIn(comments: readonly Comment[], seen: Seen | undefined, you: string, people: readonly Person[] = []): Comment | undefined {
  const fresh = comments.filter((comment) => !comment.theirs?.deleted && !comment.theirs?.old && !seen?.comments.includes(markOf(comment)));
  // What is for them stands on Home itself.
  const last = fresh.findLast((one) => !isTheirs(one, you, people) && !(one.version && one.for_id === you));
  return last && fresh.slice(fresh.indexOf(last)).some((one) => isTheirs(one, you, people) && !one.session) ? undefined : last;
}

const NOTHING: SeenOfAll = {};
function kept(whose: string): SeenOfAll {
  try {
    const kept: unknown = JSON.parse(get(`brigade-seen ${whose}`) ?? "{}");
    if (!kept || typeof kept !== "object") return NOTHING;
    return Object.fromEntries(Object.entries(kept).filter(([, one]) => Array.isArray(one?.comments) && Array.isArray(one.states)));
  } catch {
    return NOTHING; // Not written by this app.
  }
}

export function seenOf(whose: string): SeenOfAll {
  const seen = seenOfAll.get(whose) ?? kept(whose);
  seenOfAll.set(whose, seen);
  return seen;
}

const joined = (one: Seen | undefined, other: Seen | undefined): Seen => ({
  comments: [...new Set([...(one?.comments ?? []), ...(other?.comments ?? [])])],
  states: [...new Set([...(one?.states ?? []), ...(other?.states ?? [])])],
  others: Math.max(one?.others ?? 0, other?.others ?? 0),
});

function together(had: SeenOfAll | undefined, other: SeenOfAll): SeenOfAll {
  const all: Record<string, Seen> = { ...had };
  for (const [id, one] of Object.entries(other)) all[id] = joined(all[id], one);
  return all;
}

/**
 * Everything in these was seen. Nothing that was seen is ever taken back, so a tab that is behind does no harm. One
 * with an act laid over it that the server has not made is no state of the board's: `isAsRead` says which is one. `areOpened`: the
 * person has opened them, and so what is for them there; else that is new still.
 */
export function see(whose: string, wholes: readonly ItemWhole[], you: string, isAsRead: (whole: ItemWhole) => boolean, people: readonly Person[] = [], areOpened = true): void {
  const had = seenOf(whose);
  const all = wholes.map((whole) => [whole.id, { comments: whole.comments.flatMap((comment) => (areOpened && comment.version ? [markOf(comment), comment.version] : [markOf(comment)])), states: isAsRead(whole) ? [stateOf(whole, whole.comments.length)] : [], others: whole.comments.filter((one) => !one.theirs?.old && !isTheirs(one, you, people)).length }] as const);
  keep(whose, had, all);
}

/** The person has opened what these are, on that work item or at that place: what they were given with it, or a question. */
export function opened(whose: string, on: string, versions: readonly string[]): void {
  if (versions.length > 0) keep(whose, seenOf(whose), [[on, { comments: versions, states: [] }]]);
}

function keep(whose: string, had: SeenOfAll, all: readonly (readonly [string, Seen])[]): void {
  const isIn = (one: Seen, other: Seen | undefined) => !!other && one.comments.every((mark) => other.comments.includes(mark)) && one.states.every((state) => other.states.includes(state)) && (one.others ?? 0) <= (other.others ?? 0);
  const fresh = all.filter(([id, one]) => !isIn(one, had[id]));
  if (fresh.length === 0) return;
  // What another tab kept meanwhile is kept too.
  const now: Record<string, Seen> = { ...together(had, kept(whose)) };
  for (const [id, one] of fresh) {
    const { comments, states, others } = joined(one, now[id]);
    // Two tabs may have two states of it for a while, and neither is to write for ever over the other's.
    now[id] = { comments, states: states.slice(0, 4), others: others ?? 0 };
  }
  // It holds in this tab also when the browser keeps nothing.
  seenOfAll.set(whose, now);
  set(`brigade-seen ${whose}`, JSON.stringify(now));
  tell();
}

/** Whether questions waited for the owner the last time that this browser heard of it, and yes when it never did. */
export const hadAsks = (whose: string): boolean => get(`brigade-asked ${whose}`) !== "no";
export const keepAsks = (whose: string, has: boolean): void => set(`brigade-asked ${whose}`, has ? "yes" : "no");

const WEEK = 7 * 24 * 3600 * 1000;
/**
 * From when on what they were given is new to them, for good: from the last look of a browser that knew Home before it marked this, and
 * else a week back, or all their work of years would be new in every browser they first use.
 */
export function newSince(whose: string): string {
  const key = `brigade-given ${whose}`;
  const had = own(key);
  if (typeof had === "string") return had;
  const since = lookedAt(whose) ?? new Date(Date.now() - WEEK).toISOString();
  small.set(key, since);
  set(key, JSON.stringify(since));
  return since;
}

export const lookedAt = (whose: string): string | undefined => get(`brigade-looked ${whose}`) ?? undefined;
export const looked = (whose: string, at: string): void => set(`brigade-looked ${whose}`, at);
