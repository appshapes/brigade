// What waits on the person who reads, as lines of a page they look at: nothing moves there for what somebody else does.

/** What a work item waits for from them, in somebody's words. */
export interface Asked {
  id: string;
  words: string;
}

export interface AskedLine extends Asked {
  key: string;
  /** `over`: it waits no more, and its line says so. `gone`: they took it off themselves, and see it again if they undo that. */
  is: "waits" | "over" | "gone";
}

const fresh = ({ id, words }: Asked): AskedLine => ({ id, words, key: crypto.randomUUID(), is: "waits" });
export const linesOf = (all: readonly Asked[]): AskedLine[] => all.map(fresh);

/** What waits now, with nothing of what is over. A line that waits as before stays the one it was, with the focus that is on it. */
export function takenIn(lines: AskedLine[], all: readonly Asked[]): AskedLine[] {
  const now = follow(lines, all, () => true).lines.filter(({ is }) => is === "waits");
  return all.map(({ id, words }) => now.splice(now.findIndex((line) => line.id === id && line.words === words), 1)[0]!);
}

/**
 * The lines of before with what waits now, and how much of that is news to them. `isOwn` says of which work items they have just
 * changed something themselves, which is no news.
 */
export function follow(lines: AskedLine[], all: readonly Asked[], isOwn: (id: string) => boolean): { lines: AskedLine[]; news: number } {
  const left = [...all];
  const find = ({ id, words }: AskedLine) => left.findIndex((one) => one.id === id && one.words === words);
  // By its words first, and those that wait before those that are over.
  const kept = new Set<AskedLine>();
  for (const line of [...lines].sort((a, b) => Number(a.is !== "waits") - Number(b.is !== "waits"))) {
    if (line.is === "gone" && !isOwn(line.id)) continue;
    const at = find(line);
    if (at < 0) continue;
    left.splice(at, 1);
    kept.add(line);
  }
  const next = lines.map((line): AskedLine => {
    if (kept.has(line)) return line.is === "waits" ? line : { ...line, is: "waits" };
    if (line.is !== "waits") return line;
    // One that went and one that came are the same with other words. Of more nobody can tell which is which.
    const [came, ...others] = left.filter(({ id }) => id === line.id);
    const went = lines.filter((one) => one.id === line.id && one.is === "waits" && !kept.has(one));
    if (came && others.length === 0 && went.length === 1) {
      left.splice(left.indexOf(came), 1);
      return { ...line, words: came.words };
    }
    return { ...line, is: isOwn(line.id) ? "gone" : "over" };
  });
  const own = left.filter(({ id }) => isOwn(id));
  const isSame = own.length === 0 && next.every((line, at) => line === lines[at]);
  return { lines: isSame ? lines : [...next, ...own.map(fresh)], news: left.length - own.length };
}
