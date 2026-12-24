// What is a person's own in this browser: what they starred, and when they last looked. The board has nothing of it.
// A star is an address in the team, from its page on: `board?tag=web`, or `board/0123456789abcdef`. What it is called is never kept
// here: it is the team's, and this stays when somebody signs out.

const listeners = new Set<() => void>();
export const onOwn = (listener: () => void): (() => void) => {
  listeners.add(listener);
  return () => listeners.delete(listener);
};
// Another tab of this browser starred something.
globalThis.addEventListener?.("storage", ({ key }) => {
  if (key === null || key.startsWith("brigade-stars ")) heard();
});

const read = new Map<string, string[]>();
const NONE: string[] = [];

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

/** `whose` names the team and the person: two people who use one browser do not see each other's. */
export function starsOf(whose: string): string[] {
  const had = read.get(whose);
  if (had) return had;
  let stars = NONE;
  try {
    const kept: unknown = JSON.parse(get(`brigade-stars ${whose}`) ?? "[]");
    if (Array.isArray(kept)) stars = kept.filter((one) => typeof one === "string");
  } catch {
    // Not written by this app.
  }
  read.set(whose, stars);
  return stars;
}

/** Stars it, the newest first, or takes the star away. */
export function star(whose: string, one: string): void {
  const had = starsOf(whose);
  const left = had.filter((to) => to !== one);
  set(`brigade-stars ${whose}`, JSON.stringify(left.length < had.length ? left : [one, ...had]));
  heard();
}

export const lookedAt = (whose: string): string | undefined => get(`brigade-looked ${whose}`) ?? undefined;
export const looked = (whose: string, at: string): void => set(`brigade-looked ${whose}`, at);
