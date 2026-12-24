// What is a person's own in this browser: what they starred, and when they last looked. The board has nothing of it.

/** An address in the team, from its page on: `board?tag=web`, or `board/0123456789abcdef`. */
export interface Star {
  to: string;
  /** What it was called when it was starred, for when the board has it no more. */
  name: string;
}

const listeners = new Set<() => void>();
export const onOwn = (listener: () => void): (() => void) => {
  listeners.add(listener);
  return () => listeners.delete(listener);
};
// Another tab of this browser starred something.
globalThis.addEventListener?.("storage", ({ key }) => {
  if (key === null || key.startsWith("brigade-stars ")) heard();
});

const read = new Map<string, Star[]>();
const NONE: Star[] = [];

function heard(): void {
  read.clear();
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

const isStar = (one: unknown): one is Star => typeof (one as Star)?.to === "string" && typeof (one as Star).name === "string";

/** `whose` names the team and the account: two people who use one browser do not see each other's. */
export function starsOf(whose: string): Star[] {
  const had = read.get(whose);
  if (had) return had;
  let stars = NONE;
  try {
    const kept: unknown = JSON.parse(get(`brigade-stars ${whose}`) ?? "[]");
    if (Array.isArray(kept)) stars = kept.filter(isStar);
  } catch {
    // Not written by this app.
  }
  read.set(whose, stars);
  return stars;
}

/** Stars it, the newest first, or takes the star away. */
export function star(whose: string, one: Star): void {
  const had = starsOf(whose);
  const left = had.filter(({ to }) => to !== one.to);
  set(`brigade-stars ${whose}`, JSON.stringify(left.length < had.length ? left : [one, ...had]));
  heard();
}

export const lookedAt = (whose: string): string | undefined => get(`brigade-looked ${whose}`) ?? undefined;
export const looked = (whose: string, at: string): void => set(`brigade-looked ${whose}`, at);
