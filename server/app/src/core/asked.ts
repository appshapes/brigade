// What waits on the person who reads, as lines of a page they look at: nothing moves there for what somebody else does.

/** What waits for something from them, in somebody's words: a work item by its id, and what a question is of as the server names it. */
export interface Asked {
  id: string;
  words: string;
  /** The version of the question they are asked, when that is what it is. */
  question?: string;
}

export interface AskedLine extends Asked {
  key: string;
  /** `over`: it waits no more, and its line says so. `gone`: they took it off themselves, and see it again if they undo that. */
  is: "waits" | "over" | "gone";
}

const fresh = (asked: Asked): AskedLine => ({ ...asked, key: crypto.randomUUID(), is: "waits" });
/** Whether it is the same: a question by its version, and anything else by its words. */
const isSame = (a: Asked, b: Asked): boolean => a.id === b.id && a.question === b.question && a.words === b.words;
export const linesOf = (all: readonly Asked[]): AskedLine[] => all.map(fresh);

/** What waits now, with nothing of what is over. A line that waits as before stays the one it was, with the focus that is on it. */
export function takenIn(lines: AskedLine[], all: readonly Asked[]): AskedLine[] {
  const now = follow(lines, all, () => true).lines.filter(({ is }) => is === "waits");
  return all.map((one) => now.splice(now.findIndex((line) => isSame(line, one)), 1)[0]!);
}

/**
 * The lines of before with what waits now, and how much of that is news to them. `isOwn` says of which work items they have just
 * changed something themselves, which is no news, and `isBack` which questions ask again because they undid their answer, or it was
 * refused.
 */
export function follow(lines: AskedLine[], all: readonly Asked[], isOwn: (id: string) => boolean, isBack: (question: string) => boolean = () => false): { lines: AskedLine[]; news: number } {
  const left = [...all];
  const find = (line: AskedLine) => left.findIndex((one) => isSame(line, one));
  // By its words first, and those that wait before those that are over.
  const kept = new Set<AskedLine>();
  for (const line of [...lines].sort((a, b) => Number(a.is !== "waits") - Number(b.is !== "waits"))) {
    if (line.is === "gone" && !isOwn(line.id) && !(line.question && isBack(line.question))) continue;
    const at = find(line);
    if (at < 0) continue;
    left.splice(at, 1);
    kept.add(line);
  }
  const next = lines.map((line): AskedLine => {
    if (kept.has(line)) return line.is === "waits" ? line : { ...line, is: "waits" };
    if (line.is !== "waits") return line;
    // One that went and one that came are the same with other words. Of more nobody can tell which is which.
    // A question that went was answered, and another one is news.
    const [came, ...others] = line.question ? [] : left.filter(({ id, question }) => id === line.id && !question);
    const went = lines.filter((one) => one.id === line.id && !one.question && one.is === "waits" && !kept.has(one));
    if (came && others.length === 0 && went.length === 1) {
      left.splice(left.indexOf(came), 1);
      return { ...line, words: came.words };
    }
    return { ...line, is: isOwn(line.id) ? "gone" : "over" };
  });
  const own = left.filter(({ id }) => isOwn(id));
  const isAsBefore = own.length === 0 && next.every((line, at) => line === lines[at]);
  return { lines: isAsBefore ? lines : [...next, ...own.map(fresh)], news: left.length - own.length };
}
