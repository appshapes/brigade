// What changed for a project since a day, as its page tells it.

import type { Cause, Changed, Comment, Mark, Project } from "../shapes.ts";
import { textOf } from "./decided.ts";
import { causeWords, labelOf, releaseName } from "./project.ts";

const two = (number: number): string => String(number).padStart(2, "0");
const asDay = (date: Date): string => `${date.getFullYear()}-${two(date.getMonth() + 1)}-${two(date.getDate())}`;

/** The day that was so many days ago, on the reader's own calendar. */
export function daysAgo(days: number, now = new Date()): string {
  return asDay(new Date(now.getFullYear(), now.getMonth(), now.getDate() - days));
}

/** Whether a text is a day that has begun, as 2026-12-24. */
export const isDay = (text: unknown): text is string =>
  typeof text === "string" && /^\d{4}-\d\d-\d\d$/.test(text) && asDay(startOf(text)) === text && text <= daysAgo(0);

function startOf(day: string): Date {
  const [year, month, date] = day.split("-").map(Number) as [number, number, number];
  return new Date(year, month - 1, date);
}

/**
 * The day to ask the server for, whose days are those of UTC: the one before the reader's begins. A release that was said to be
 * out on a day, before that had begun in UTC, is of the day before to the server. `byDay` leaves out what is too early.
 */
export const askedFor = (day: string): string => new Date(startOf(day).getTime() - 86_400_000).toISOString().slice(0, 10);

const MARKED: Record<Mark["is"] | "same" | "taken_back", string> = { same: "was said to be still so", holds: "was said to hold", in_part: "was said to hold in part", does_not_hold: "was said not to hold", dropped: "was dropped", taken_back: "had an answer taken back" };
const ENDED: Record<string, string> = { done: "is done", dropped: "was dropped" };

/** What somebody wrote on the project itself, which its page has: a comment, or another text. */
interface Own extends Pick<Comment, "at" | "by" | "by_id" | "session"> {
  what: "commented" | "written";
  says: string;
}
/** One line of what changed. */
export type Told = Changed | Own;

/** What the history of a project says of its texts, and what a reader is told. */
const WRITTEN: Record<string, string> = {
  created: "The project was added", renamed: "It has another name", "text changed": "What it is for was changed", "what is out of scope changed": "What it is not to do was changed",
  dropped: "The project was dropped", "taken back": "The project was taken up again",
};

function ownOf({ comments, history }: Project): Own[] {
  const said = comments.map(({ text, decision, ...by }): Own => ({ ...by, what: "commented", says: textOf({ ...by, text, ...(decision && { decision }) }, comments) }));
  const written = history.flatMap(({ what, ...by }) => what.split("; ").flatMap((one): Own[] => (WRITTEN[one] ? [{ ...by, what: "written", says: WRITTEN[one] }] : [])));
  return [...said, ...written];
}

/** One thing that changed, in words, with the title of what it is about. Nothing for one that this app does not know. */
export function changedWords(project: Project, change: Told): { says: string; title: string } | undefined {
  if ("says" in change) return { says: change.says, title: "" };
  const { what, requirement, is, item, release } = change;
  const one = project.requirements.find(({ id }) => id === requirement);
  const label = one ? labelOf({ label: one.label, title: { text: "a requirement" } }) : "a requirement";
  const out = project.releases.find(({ id }) => id === release);
  const name = out ? releaseName(out) : "a release";
  const number = item ? String(item.number) : "a work item";
  const title = item?.title ?? one?.title.text ?? "";
  switch (what) {
    case "marked": return { says: `${label} ${MARKED[is as keyof typeof MARKED] ?? "was marked"}`, title };
    case "in_doubt": return { says: `${label} is in doubt`, title: `after ${causeWords(project, { ...change, cause: is as Cause["cause"] })}` };
    case "demanded": return { says: is === "new" ? `${label} is new` : `${label} asks for something else`, title };
    case "ended": return { says: `${number} ${ENDED[item?.stands ?? ""] ?? "ended"}`, title };
    case "put_off": return { says: `${number} was put off`, title };
    case "slipped": return { says: out?.published ? `${number} did not go out in ${name}` : `${number} is not to go out in ${name} any more`, title };
    case "published": return { says: `${name} came out`, title: "" };
    case "broken": return { says: `${number} breaks ${label}`, title };
    default: return undefined;
  }
}

/** What changed from a day on, by the reader's own days, the latest first. Where the server had `more` than it sent, nothing is told that is older than what it did send. */
export function byDay(project: Project, changed: readonly Changed[], from: string, more = 0): { day: string; changed: Told[] }[] {
  const days = new Map<string, Told[]>();
  // Another demand that put a mark in doubt is told once, as that.
  const isTold = (one: Changed) => one.what === "demanded" && changed.some(({ what, is, requirement, at }) => what === "in_doubt" && is === "demand" && requirement === one.requirement && at === one.at);
  const last = more > 0 ? Math.min(...changed.map(({ at }) => Date.parse(at))) : -Infinity;
  const own = ownOf(project).filter(({ at }) => Date.parse(at) >= last);
  const all: Told[] = [...changed.filter((one) => !isTold(one)), ...own].sort((a, b) => Date.parse(b.at) - Date.parse(a.at));
  for (const one of all) {
    // A release that says a day alone came out on that day everywhere.
    const published = !("says" in one) && one.what === "published" ? project.releases.find(({ id }) => id === one.release)?.published : undefined;
    const day = published?.length === 10 ? published : asDay(new Date(one.at));
    if (day < from || !changedWords(project, one)) continue;
    const had = days.get(day);
    if (had) had.push(one);
    else days.set(day, [one]);
  }
  return [...days].sort(([a], [b]) => (a < b ? 1 : -1)).map(([day, changed]) => ({ day, changed }));
}
