// What changed for a project since a day, as its page tells it.

import type { Cause, Changed, Comment, Finished, Mark, PersonId, Project, ProjectSinceAnswer, Release } from "../shapes.ts";
import { textOf } from "./decided.ts";
import { numbered } from "./elsewhere.ts";
import { outcomeOf } from "./lines.ts";
import { causeWords, labelOf, listed, releaseName } from "./project.ts";
import type { Shown } from "./store.ts";
import { hasEnded } from "./view.ts";

const two = (number: number): string => String(number).padStart(2, "0");
const asDay = (date: Date): string => `${date.getFullYear()}-${two(date.getMonth() + 1)}-${two(date.getDate())}`;

/** The day that was so many days ago, on the reader's own calendar. */
export function daysAgo(days: number, now = new Date()): string {
  return asDay(new Date(now.getFullYear(), now.getMonth(), now.getDate() - days));
}

/** Whether a text is a day that has begun, as 2026-12-24. */
export const isDay = (text: unknown): text is string =>
  typeof text === "string" && /^\d{4}-\d\d-\d\d$/.test(text) && asDay(startOf(text)) === text && text <= daysAgo(0);

/** When a day begins for the reader. */
export function startOf(day: string): Date {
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

/** What somebody wrote on the project itself, which its page has in whole. */
interface Own extends Pick<Comment, "at" | "by" | "by_id" | "session"> {
  what: "commented";
  says: string;
}
/** Whoever did it, as the board says it. */
export type By = { by?: string | undefined; by_id?: PersonId | undefined };

/**
 * One line of what changed. Work that was put off or dropped can have left releases by that, which `leaves` names. The comments of
 * one day on a requirement are one line: `count` of them, and `all_by` whoever wrote them, the last one first.
 */
export type Told = (Changed & { leaves?: string[]; count?: number; all_by?: By[] }) | Own;

const PROJECT: Record<string, string> = {
  new: "The project was added", renamed: "It has another name", text: "What it is for was changed", out_of_scope: "What it is not to do was changed",
  dropped: "The project was dropped", taken_back: "The project was taken up again",
};
/** What of the decisions the server tells of: the others are told by their words, with the comments. */
const TOLD: readonly string[] = ["answer", "decision", "withdrawn", "ended", "taken_back"];

/** How the page calls somebody whose word it is. */
export type NameOf = (who: string, id: string | undefined) => string;

const ownOf = ({ comments }: Project, name?: NameOf): Own[] =>
  comments.filter(({ decision }) => !decision || !TOLD.includes(decision.kind))
    .map(({ text, decision, ...by }) => ({ ...by, what: "commented", says: textOf({ ...by, text, ...(decision && { decision }) }, comments, name) }));

function decidedWords({ is, line }: Changed, on: string): string {
  const of = line && outcomeOf(line);
  if (is === "withdrawn") return `A question on ${on} was withdrawn`;
  if (is === "ended") return line?.how === "default" ? `Nobody answered a question on ${on}, and what was recommended was done` : `A question on ${on} was closed without an answer`;
  if (is === "taken_back") return line?.took === "withdrawn" || line?.took === "ended" ? `A question on ${on} is asked again` : `What was decided on ${on} was taken back`;
  const what = is === "answer" ? "answered" : "decided";
  return of ? `“${of}” was ${what} on ${on}` : is === "answer" ? `A question on ${on} was answered` : `Something was decided on ${on}`;
}

/** One thing that changed, in words, with the title of what it is about. Nothing for one that this app does not know. */
export function changedWords(project: Project, change: Told): { says: string; title: string } | undefined {
  if ("says" in change) return { says: change.says, title: "" };
  const { what, requirement, is, item, release } = change;
  const one = project.requirements.find(({ id }) => id === requirement);
  const label = one ? labelOf({ label: one.label, title: { text: "a requirement" } }) : "a requirement";
  const out = project.releases.find(({ id }) => id === release);
  const name = out ? releaseName(out) : "a release";
  const number = item ? numbered(item) : "a work item";
  const title = item?.title ?? one?.title.text ?? "";
  const leaves = change.leaves ? `, and is not to go out in ${listed(change.leaves)}` : "";
  switch (what) {
    case "marked": return { says: `${label} ${MARKED[is as keyof typeof MARKED] ?? "was marked"}`, title };
    case "in_doubt": return { says: `${label} is in doubt`, title: `after ${causeWords(project, { ...change, cause: is as Cause["cause"] })}` };
    case "demanded": {
      const before = is === "new" ? project.requirements.find(({ id }) => id === one?.replaces) : undefined;
      return { says: is === "new" ? `${label} is new${before ? `, in the place of ${labelOf(before)}` : ""}` : `${label} asks for something else`, title };
    }
    case "ended": return { says: `${number} ${ENDED[item?.stands ?? ""] ?? "ended"}${leaves}`, title };
    case "put_off": return { says: `${number} was put off${leaves}`, title };
    case "slipped": return { says: out?.published ? `${number} did not go out in ${name}` : `${number} is not to go out in ${name} any more`, title };
    case "published": return { says: cameOut(name), title: "" };
    case "not_out": return { says: notOut(name), title: "" };
    case "broken": return { says: `${number} breaks ${label}`, title };
    case "commented": return { says: change.count ? `${label} has ${change.count} new comments` : `${label} has a new comment`, title };
    case "decided": return { says: decidedWords(change, requirement ? label : item ? number : "the project"), title: change.line?.question ?? title };
    case "project": return PROJECT[is ?? ""] ? { says: PROJECT[is!]!, title: "" } : undefined;
    default: return undefined;
  }
}

/** A release that is not out after all, whose line leads to it. */
export const notOut = (name: string): string => `${name} is not out any more`;

export const cameOut = (name: string): string => `${name} came out`;
/** What of its work a release that came out has with it, and what not. */
export function outWords({ went, left }: { went: number; left: number }): string {
  const of = (n: number) => (n === 1 ? "1 work item" : `${n} work items`);
  if (went === 0) return left === 0 ? "" : `${of(left)} did not go out with it`;
  return `${of(went)} went out with it${left > 0 ? `, and ${left} did not` : ""}`;
}

/** What became of the work of a release that was taken back: what nobody had closed waits for it in the list for finished work again, unless it went out in another one since. */
export function backWords({ byId, lists, finished_list }: Pick<Shown, "byId" | "lists" | "finished_list">, { had_carried = [] }: Pick<Release, "had_carried">): string {
  const all = had_carried.flatMap((id) => byId.get(id) ?? []).filter((one) => !one.kind && one.stands === "done" && (!one.shipped || hasEnded(one)));
  const ended = all.filter(hasEnded).length;
  const back = all.length - ended;
  const list = lists.find(({ key }) => key === finished_list)?.name ?? "Done";
  const is = back === 0 ? "" : back === 1 ? `1 work item is back in ${list}` : `${back} work items are back in ${list}`;
  if (ended === 0) return is;
  return is ? `${is}, and ${ended} ${ended === 1 ? "stays" : "stay"} ended` : ended === 1 ? "1 work item stays ended" : `${ended} work items stay ended`;
}

/** Work that was put off or dropped leaves the release it was to go out in, and of one day that is one thing and not two. */
function withWhatLeft(project: Project, changed: Told[]): Told[] {
  const left = new Map<string, Set<string>>();
  const isWhy = (one: Told): one is Changed => !("says" in one) && (one.what === "put_off" || (one.what === "ended" && one.item?.stands === "dropped"));
  const why = new Set(changed.filter(isWhy).map(({ item }) => item?.id));
  const rest = changed.filter((one) => {
    if ("says" in one || one.what !== "slipped" || !one.item || !why.has(one.item.id)) return true;
    const release = project.releases.find(({ id }) => id === one.release);
    if (!release || release.published) return true;
    left.set(one.item.id, (left.get(one.item.id) ?? new Set()).add(release.id));
    return false;
  });
  // As the page has them, and not as they came.
  const names = (item: string) => project.releases.filter(({ id }) => left.get(item)!.has(id)).map(releaseName);
  return rest.map((one) => (isWhy(one) && one.item && left.has(one.item.id) ? { ...one, leaves: names(one.item.id) } : one));
}

/** The comments of one day on a requirement in one line, where the last of them is: a talk leaves room for the rest. */
function withTalks(changed: Told[]): Told[] {
  const talks = new Map<string, Changed[]>();
  for (const one of changed) if (!("says" in one) && one.what === "commented") talks.set(one.requirement!, [...(talks.get(one.requirement!) ?? []), one]);
  return changed.flatMap((one) => {
    const talk = "says" in one || one.what !== "commented" ? [] : talks.get(one.requirement!)!;
    if (talk.length < 2) return [one];
    return one === talk[0] ? [{ ...(one as Changed), count: talk.length, all_by: talk.map(({ by, by_id }) => ({ by, by_id })) }] : [];
  });
}

/** Work of one day that is alike: under one roadmap item or under none, and all of it finished, put off or dropped. The last one first. */
export interface Batch {
  /** What it is, of its day. */
  key: string;
  is: "done" | "ended" | "later" | "dropped";
  under?: Finished["under"];
  all: Finished[];
}
/** One day: what changed, and after it the work that nobody has to do any more. */
export interface Day {
  day: string;
  changed: Told[];
  work: Batch[];
}

/** What became of work, of one and of several, in the order that a day has them. */
const BECAME: Record<Batch["is"], [one: string, many: string]> = { done: ["is done", "are done"], ended: ["ended", "ended"], later: ["was put off", "were put off"], dropped: ["was dropped", "were dropped"] };
const BECOMES = Object.keys(BECAME) as Batch["is"][];

/** What a line of work says, and what of it is said under that beside who it was. */
export function batchWords({ is, under, all }: Batch): { says: string; title: string } {
  const [one, many] = BECAME[is];
  if (all.length === 1) return { says: `${numbered(all[0]!.item)} ${one}`, title: all[0]!.item.title };
  return { says: `${all.length} work items ${many}`, title: under ? `${numbered(under)} ${under.title}` : "Under no roadmap item" };
}

function batchesOf(finished: readonly Finished[]): Batch[] {
  const groups = new Map<string, Batch>();
  for (const one of finished) {
    const is = one.item.stands as Batch["is"];
    if (!BECAME[is]) continue;
    const key = [is, one.under?.id].join();
    const had = groups.get(key);
    if (had) had.all.push(one);
    else groups.set(key, { key, is, ...(one.under && { under: one.under }), all: [one] });
  }
  return [...groups.values()].sort((a, b) => BECOMES.indexOf(a.is) - BECOMES.indexOf(b.is));
}

export const linesOf = (days: readonly Day[]): number => days.reduce((sum, { changed, work }) => sum + changed.length + work.length, 0);

/**
 * What a list opens with that is long: the first of what changed, as many as `most`, and the work of the days down to the last of
 * those. Work pushes nothing of that out, and where little changed it fills the list to as many. A single line more is no reason to
 * leave it out.
 */
export function atFirst(days: Day[], most: number): Day[] {
  const news = days.reduce((sum, { changed }) => sum + changed.length, 0);
  let left = news > most + 1 ? most : news;
  let shown = 0;
  const some: Day[] = [];
  for (const { day, changed, work } of days) {
    const reaches = left > 0;
    const told = changed.slice(0, left);
    left -= told.length;
    const its = reaches ? work : work.slice(0, Math.max(0, most - shown - told.length));
    shown += told.length + its.length;
    if (told.length + its.length > 0) some.push({ day, changed: told, work: its });
  }
  return linesOf(days) > shown + 1 ? some : days;
}

/**
 * What changed from a day on, by the reader's own days, the latest first. Where the server had `more` than it sent, nothing is told
 * that is older than what it did send. The work is what `workTold` leaves of it.
 */
export function byDay(project: Project, changed: readonly Changed[], from: string, more = 0, name?: NameOf, finished: readonly Finished[] = []): Day[] {
  const days = new Map<string, Told[]>();
  // Another demand that put a mark in doubt is told once, as that.
  const isTold = (one: Changed) => one.what === "demanded" && changed.some(({ what, is, requirement, at }) => what === "in_doubt" && is === "demand" && requirement === one.requirement && at === one.at);
  const last = more > 0 ? Math.min(...changed.map(({ at }) => Date.parse(at))) : -Infinity;
  const own = ownOf(project, name).filter(({ at }) => Date.parse(at) >= last);
  // It goes on to say what that demand follows from.
  const withDemand = (one: Changed): Changed => {
    const demand = one.what === "in_doubt" && one.is === "demand" ? changed.find(({ what, requirement, at, line }) => line && what === "demanded" && requirement === one.requirement && at === one.at) : undefined;
    return demand?.line ? { ...one, line: demand.line } : one;
  };
  const all: Told[] = [...changed.filter((one) => !isTold(one)).map(withDemand), ...own].sort((a, b) => Date.parse(b.at) - Date.parse(a.at));
  for (const one of all) {
    // A release that says a day alone came out on that day everywhere.
    const published = !("says" in one) && one.what === "published" ? project.releases.find(({ id }) => id === one.release)?.published : undefined;
    const day = published?.length === 10 ? published : asDay(new Date(one.at));
    if (day < from || !changedWords(project, one)) continue;
    const had = days.get(day);
    if (had) had.push(one);
    else days.set(day, [one]);
  }
  const work = new Map<string, Finished[]>();
  for (const one of finished) {
    const day = asDay(new Date(one.at));
    if (day >= from) work.set(day, [...(work.get(day) ?? []), one]);
  }
  const every = [...new Set([...days.keys(), ...work.keys()])].sort().reverse();
  return every.map((day) => ({ day, changed: withTalks(withWhatLeft(project, days.get(day) ?? [])), work: batchesOf(work.get(day) ?? []) }));
}

/**
 * The work that is told, and how much older work is not. A day is told whole or not at all: where the server had more work than it
 * sent, the oldest day of it is left out, unless there is no other; and where it had more changes, so are the days before them.
 */
export function workTold({ changed, more = 0, finished = [], finished_more = 0 }: Pick<ProjectSinceAnswer, "changed" | "more" | "finished" | "finished_more">): { finished: readonly Finished[]; older: number } {
  const dayOf = ({ at }: { at: string }) => asDay(new Date(at));
  const since = more > 0 ? changed.map(dayOf).sort()[0] ?? "" : "";
  const oldest = finished_more > 0 ? finished.map(dayOf).sort()[0] ?? "" : "";
  const whole = finished.filter((one) => dayOf(one) >= since);
  const rest = whole.filter((one) => dayOf(one) > oldest);
  const told = rest.length > 0 ? rest : whole;
  return { finished: told, older: finished.length - told.length + finished_more };
}
