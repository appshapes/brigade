// What a project's page says of its requirements and its releases, worked out of the rows and of nothing else.

import type { Cause, Item, Mark, NewText, Person, Project, ProjectText, Release, Reads, ReleaseName, Requirement, Since, Stands, Work } from "../shapes.ts";
import { placeOf, type Act, type ActOn } from "./acts.ts";
import { decidedOn } from "./decisions.ts";
import { numbered } from "./elsewhere.ts";
import { bareId, onProject } from "./named.ts";
import type { Shown } from "./store.ts";
import { countsOf, isInProgress, NO_COUNTS, type Counts } from "./view.ts";

/** What a project is called on its own page: that has a new name before the server has answered, and one that is dropped is in no list. */
export const nameOfProject = (shown: Pick<Shown, "projects" | "pages">, id: string): string | undefined =>
  shown.pages.get(id)?.name ?? shown.projects?.find((one) => one.id === id)?.name;

/** A day of the calendar is the same day everywhere, and a time is on the reader's own. */
export function dayOf(at: string, month_as: "long" | "short" = "long"): string {
  const [year, month, day] = /^\d{4}-\d\d-\d\d$/.test(at) ? at.split("-").map(Number) as [number, number, number] : [];
  const date = year === undefined ? new Date(at) : new Date(year, month! - 1, day);
  const isThisYear = date.getFullYear() === new Date().getFullYear();
  return date.toLocaleDateString(undefined, { day: "numeric", month: month_as, ...(isThisYear ? {} : { year: "numeric" }) });
}

export const releaseName = ({ line, name }: Pick<ReleaseName, "line" | "name">): string => (line ? `${line} ${name}` : name);

/** Several names as a sentence has them. */
export const listed = (names: readonly string[], or = false): string =>
  names.length < 2 ? names.join() : `${names.slice(0, -1).join(", ")} ${or ? "or" : "and"} ${names.at(-1)}`;

export const releasesOf = (project: Project, since: Since | undefined): Release[] => (since && "releases" in since ? since.releases.flatMap((id) => project.releases.find((one) => one.id === id) ?? []) : []);

/** Whether every release that one mark names is named by the other, which then answers it. */
const isAnsweredBy = (since: Since | undefined, by: Since | undefined): boolean =>
  !!since && "releases" in since && !!by && "releases" in by && since.releases.every((id) => by.releases.includes(id));

/** From when a mark is true: "since clients 0.0.9", or a day, or before anybody kept it. One that says none is true from when it was said. */
export function sinceWords(project: Project, { since, at }: Mark): string {
  if (!since) return `since ${dayOf(at)}`;
  if ("date" in since) return `since ${dayOf(since.date)}`;
  if ("before" in since) return "since before this was kept";
  const releases = releasesOf(project, since);
  return releases.length === 0 ? "since a release the board no longer has" : `since ${listed(releases.map(releaseName))}`;
}

/** What a requirement is called in a sentence: one that has no label yet, or none at all, by what it asks for. */
export const labelOf = ({ label, title }: Pick<Requirement, "label" | "title">): string => label || `“${title.text}”`;

const inPlace = (requirements: readonly Requirement[]): Requirement[] => [...requirements].sort((a, b) => (a.place < b.place ? -1 : a.place > b.place ? 1 : 0));

/** The requirements under their headings, each in its place. A heading stands where its first requirement does. */
export function underHeadings(requirements: readonly Requirement[]): { heading: string; requirements: Requirement[] }[] {
  const all = new Map<string, Requirement[]>();
  for (const one of inPlace(requirements)) {
    const under = all.get(one.heading ?? "");
    if (under) under.push(one);
    else all.set(one.heading ?? "", [one]);
  }
  return [...all].map(([heading, requirements]) => ({ heading, requirements }));
}

/**
 * What was said for releases that are all out, and that nobody has confirmed since: somebody has to say whether it is so. What
 * was said for one that was dropped too is not asked, because no answer can name that; nor is what was said of a requirement
 * that is not asked for any more, or that another one took the place of.
 */
export const toConfirm = (project: Project, { reads, coming = [] }: Requirement): Mark[] =>
  coming.filter(({ since }) => {
    if (reads === "dropped" || reads === "replaced") return false;
    const releases = releasesOf(project, since);
    return releases.length > 0 && releases.length === (since as { releases: string[] }).releases.length && releases.every(({ published, dropped }) => published && !dropped);
  });

interface Together {
  releases: Release[];
  asked: { id: string; label: string; mark: Mark }[];
}

/** What was said for releases that are out now, by the releases that it was said for. */
export function toConfirmTogether(project: Project): Together[] {
  const all = new Map<string, Together>();
  for (const one of project.requirements) {
    for (const mark of toConfirm(project, one)) {
      const releases = releasesOf(project, mark.since);
      const key = releases.map(({ id }) => id).sort().join();
      if (!all.has(key)) all.set(key, { releases, asked: [] });
      all.get(key)!.asked.push({ id: one.id, label: labelOf(one), mark });
    }
  }
  return [...all.values()];
}

export const SAID: [Mark["is"], says: string][] = [["holds", "to hold"], ["in_part", "to hold in part"], ["does_not_hold", "not to hold"], ["dropped", "to be dropped"]];
const NAMED = 6;

/** "R5 and R7 were said to hold with 1.4, and R9 to hold in part". */
export function saidWith(names: readonly string[], asked: readonly { label: string; mark: Mark }[]): string {
  const parts = SAID.flatMap(([is, says]) => {
    const labels = asked.filter(({ mark }) => mark.is === is).map(({ label }) => label);
    if (labels.length === 0) return [];
    const some = labels.length > NAMED ? [...labels.slice(0, NAMED - 1), `${labels.length - NAMED + 1} more`] : labels;
    return [{ who: listed(some), says, count: labels.length }];
  });
  return parts.map(({ who, says, count }, nth) => (nth === 0 ? `${who} ${count === 1 ? "was" : "were"} said ${says} with ${listed(names)}` : `${nth === parts.length - 1 ? "and " : ""}${who} ${says}`)).join(", ");
}

/** What was said for a release and not confirmed, whether that is still to come or is out and asks for the answer. */
export const promised = (project: Project, { coming = [] }: Requirement): Mark[] =>
  coming.filter(({ since }) => releasesOf(project, since).some(({ dropped }) => !dropped));

/** How a requirement stands on the page: as it reads, or that it awaits a release. */
export type Standing = Reads | "awaits";

/**
 * Whether it was said to hold, in part too, with a release that is still to come, and nobody has said how it is today. The server
 * counts them for a project's row. Once the release is out it is asked about, and one that names a dropped release awaits nothing.
 */
export function isAwaiting(project: Project, one: Requirement): boolean {
  if (one.reads !== "unsaid" || toConfirm(project, one).length > 0) return false;
  return (one.coming ?? []).some(({ is, since }) => {
    const releases = releasesOf(project, since);
    if (is !== "holds" && is !== "in_part") return false;
    return releases.length > 0 && releases.length === (since as { releases: string[] }).releases.length && releases.every(({ dropped }) => !dropped) && releases.some(({ published }) => !published);
  });
}

export const standingOf = (project: Project, one: Requirement): Standing => (isAwaiting(project, one) ? "awaits" : one.reads);

/** Whether nobody has said if it holds, today or with a release to come, and work that serves it is done. */
export const isDone = (project: Project, one: Requirement): boolean =>
  one.reads === "unsaid" && !!one.served_by?.some(({ stands }) => stands === "done") && !isAwaiting(project, one);

/** Whether it is asked for that on the pages of projects. What was said for a release that is out by now is asked about there by itself, and one answer is enough. */
export const isAskedAsDone = (project: Project, one: Requirement): boolean => isDone(project, one) && toConfirm(project, one).length === 0;

/** Whether somebody has to say which of several texts of it stands. */
const isInTwo = ({ title, text }: Requirement): boolean => !!title.beside?.length || !!text.beside?.length;

export const isToAnswer = (project: Project, one: Requirement): boolean => one.doubt !== undefined || isInTwo(one) || isDone(project, one) || toConfirm(project, one).length > 0;

/** The act that confirms what was said for a release, now that it is out. */
export const confirming = (id: string, { is, does, does_not, since }: Mark): ActOn<"mark-requirement"> =>
  ({ do: "mark-requirement", id, is, ...(is === "in_part" && { does: does ?? "", does_not: does_not ?? "" }), ...(since && { since }) });

/** What put a mark in doubt, as the end of "In doubt since …, after …". */
export function causeWords(project: Project, { cause, item, release }: Cause): string {
  const what = item ? `${numbered(item)} “${item.title}”` : "a work item";
  const found = project.releases.find(({ id }) => id === release);
  const name = found ? releaseName(found) : "a release";
  switch (cause) {
    case "demand": return "what it asks for was changed";
    case "ended": return `${what} ${item?.stands === "done" ? "was done" : "ended"}`;
    case "put_off": return `${what} was put off`;
    case "dropped": return `${what} was dropped`;
    case "release_dropped": return `${name} was dropped`;
    case "opened_again": return `${what} was opened again`;
    case "slipped": return `${what} left ${found ? name : "its release"}`;
    case "breaks": return `${what} was said to break it`;
    case "released": return `${name} came out`;
    case "unlinked": return `${what} no longer serves it`;
    default: return "something that it rests on changed";
  }
}

/** Whether two are the same cause of a doubt. */
export const isCause = (one: Cause, other: Cause): boolean => one.cause === other.cause && one.at === other.at && one.item?.id === other.item?.id;

/** A release that says a day alone came out at the end of it, as the board orders them. */
export const out = ({ published = "" }: Pick<Release, "published">): number => Date.parse(published.length === 10 ? `${published}T23:59:59Z` : published);

/**
 * Whether the board would go by a mark that is said now, and no more by the one it goes by: of several, the one that is true from
 * the latest moment on says how a requirement reads. A release that says a day alone came out in it at a time that is not said here.
 * Where that decides, it is no, and the answer says.
 */
function isLast(project: Project, now: Pick<Mark, "since" | "at">, had: Mark): boolean {
  const { since } = now;
  if (!since || isAnsweredBy(had.since, since)) return true;
  if ("before" in since) return !!had.since && "before" in had.since;
  const of = releasesOf(project, had.since);
  const upTo = !had.since ? Infinity : "before" in had.since ? 0 : "date" in had.since ? out({ published: had.since.date }) : of.length > 0 ? Math.max(...of.map(out)) : Infinity;
  const last = Math.min(upTo, Date.parse(had.at));
  if ("date" in since) return since.date >= now.at.slice(0, 10) || out({ published: since.date }) >= last;
  return Math.max(...releasesOf(project, since).map(({ published = "" }) => Date.parse(published))) >= last;
}

/**
 * Which of two came out first. Of one line on one day, where one says that day alone, nobody wrote down which was first, and their
 * names say it: by the end of the day it would have come after one that says its hour.
 */
export function byRelease(one: ReleaseName, other: ReleaseName): number {
  const [its = "", others = ""] = [one.published, other.published];
  const isOfOneDay = its.slice(0, 10) === others.slice(0, 10) && (its.length === 10 || others.length === 10);
  return isOfOneDay && (one.line ?? "") === (other.line ?? "") ? one.name.localeCompare(other.name, "en", { numeric: true }) : out(one) - out(other);
}

/**
 * What came out last, of each line of releases the project has, and what comes next. A project whose newest release is on no line, after it had
 * lines, has come down to one when no line has a release to come: its lines have ended, and what they had last is not what it has now.
 */
export function released(project: { releases: readonly ReleaseName[] }): { last: ReleaseName[]; next: ReleaseName[] } {
  const last = new Map<string, ReleaseName>();
  const next = new Map<string, ReleaseName>();
  for (const one of project.releases) {
    const line = one.line ?? "";
    if (one.dropped) continue;
    if (!one.published) {
      if (!next.has(line)) next.set(line, one);
    } else if (!last.has(line) || byRelease(last.get(line)!, one) <= 0) last.set(line, one);
  }
  const whole = last.get("");
  const ended = whole && ![...next.keys()].some((line) => line) && [...last.values()].every((one) => out(one) <= out(whole));
  return { last: ended ? [whole] : [...last.values()], next: [...next.values()] };
}

/** What comes next, as a line of the page has it: how many are to come, where they have no order that says which is the next. */
export function nextOf(releases: readonly ReleaseName[]): ReleaseName[] | number {
  const all = releases.filter(({ published, dropped }) => !published && !dropped);
  return all.length > 1 && all.some(({ epic }) => epic) ? all.length : released({ releases }).next;
}

/** A release that is not out, with how much work is in it and how that stands. Its roadmap items are none of that work, here as on its own page. */
export interface Coming {
  release: Release;
  work: number;
  counts: Counts;
  isInProgress: boolean;
}

/** How many releases to come stand there before somebody asks for the others, and how many where there are more than those. */
const COMING = { all: 6, first: 5 };

/**
 * What of a project is to come out: all of it, and what of that is shown first. Of many that is what only waits to come out, and then what
 * somebody works on. `rest` is what the line for the others says.
 */
export function comingOf(shown: Pick<Shown, "byId" | "lists" | "finished_list">, { releases }: Pick<Project, "releases">): { all: Coming[]; first: Coming[]; rest: string } {
  const all = releases.filter(({ published, dropped }) => !published && !dropped).map((release): Coming => {
    const goals = new Set(release.roadmap?.map(({ id }) => id));
    const work = (release.planned ?? []).filter(({ id }) => !goals.has(id)).map((one) => shown.byId.get(one.id) ?? { stands: one.stands in NO_COUNTS ? (one.stands as Stands) : "lists" as const, list: "" });
    return { release, work: work.length, counts: countsOf(work), isInProgress: work.some((one) => isInProgress(shown, one)) };
  });
  if (all.length <= COMING.all) return { all, first: all, rest: "" };
  const isReady = ({ counts }: Coming) => counts.done > 0 && counts.lists === 0;
  const chosen = [...all.filter(isReady), ...all.filter((one) => one.isInProgress && !isReady(one))];
  const first = (chosen.length > 0 ? chosen : all).slice(0, COMING.first);
  const isIdle = chosen.length > 0 && all.every((one) => first.includes(one) || !one.isInProgress);
  return { all, first, rest: isIdle ? `${all.length - first.length} more, with no work in progress` : `Show all ${all.length}` };
}

/**
 * What came out before a release on its line, the last of those. The first that is on no line after the project had some comes after
 * what each of its lines had last.
 */
export function beforeIt({ releases }: Pick<Project, "releases">, one: Release): Release[] {
  const all = releases.filter((other) => other !== one && other.published && !other.dropped && (!one.published || byRelease(other, one) < 0));
  const own = released({ releases: all.filter(({ line }) => (line ?? "") === (one.line ?? "")) }).last;
  const last = own.length > 0 || one.line ? own : released({ releases: all }).last;
  return last as Release[];
}

// What this tab did, before the server's answer is there

/** A requirement by what this tab calls it, with the others of its project in their order. */
export function requirementOf(pages: ReadonlyMap<string, Project> | undefined, id: string): { one: Requirement; all: Requirement[]; project: string } | undefined {
  const { project = "", requirement } = onProject(id) ?? {};
  const all = inPlace(pages?.get(project)?.requirements ?? []);
  const one = all.find((one) => one.id === requirement);
  return one && { one, all, project };
}

/** The project whose page an act changes. */
export function pageOf(act: Act): string | undefined {
  if (act.do === "add-requirement") return bareId(act.project);
  if (act.do === "serves" || act.do === "breaks") return onProject([...act.add, ...act.remove][0] ?? "")?.project;
  return "id" in act ? onProject(act.id)?.project : undefined;
}

/** A text as an edit leaves it. What stands beside it stays there, unless the edit settles it. */
const written = (text: ProjectText | undefined, { is, settles }: NewText): ProjectText => ({ ...(text?.version && { version: text.version }), text: is, ...(text?.beside && !settles && { beside: text.beside }) });
const workOf = ({ id, number, title, stands, assignee, waits_on }: Item): Work => ({ id, number, title, stands, ...(assignee && { assignee }), ...(waits_on && { waits_on }) });

/** A place right after one and before another, as a text between the two of theirs. */
const between = (after: Requirement | undefined): string => (after ? `${after.place}!` : "");

function answered({ doubt: _, same: __, ...one }: Requirement): Requirement {
  return one;
}

/** Who did an act and when, what this tab calls a requirement that it made, and the work item that the act is on. */
interface Around {
  at: string;
  by: string;
  by_id: string | undefined;
  id: string | undefined;
  item: Item | undefined;
  /** What stands for the version of an answer until the server gives it one. */
  version?: string;
  /** The board's people, for whom a question asks. */
  people?: readonly Person[];
}

/** The answers that somebody here takes back, until the server says how the requirement stands without them: that is its to know. */
export const goingOf = (one: Requirement): string[] => (one as Requirement & { going?: string[] }).going ?? [];

/** A project as an act leaves it. */
export function projectAfter(project: Project, act: Act, { at, by, by_id, id, item, version = "", people = [] }: Around): Project {
  const each = (change: (one: Requirement) => Requirement): Project => ({ ...project, requirements: project.requirements.map(change) });
  const on = "id" in act ? onProject(act.id)?.requirement : undefined;
  switch (act.do) {
    case "edit":
      // What asks for something else is another requirement, which takes the place of this one once it holds.
      if (act.demand && id !== undefined) {
        const old = project.requirements.find((one) => one.id === on);
        const next = onProject(id)?.requirement ?? "";
        if (!old) return project;
        const made: Requirement = {
          id: next, project: old.project, label: "", place: between(old), title: { text: act.title?.is ?? old.title.text }, text: { text: act.description?.is ?? old.text.text },
          reads: "unsaid", comments: 0, replaces: old.id, ...(old.heading && { heading: old.heading }),
        };
        const { requirements } = each((one) => (one === old ? { ...one, replaced_by: [...(one.replaced_by ?? []), next] } : one));
        return { ...project, requirements: [...requirements, made] };
      }
      if (on) {
        return each((one) => (one.id !== on ? one : { ...one, ...(act.title && { title: written(one.title, act.title) }), ...(act.description && { text: written(one.text, act.description) }) }));
      }
      return {
        ...project, ...(act.title && { name: act.title.is }), ...(act.description && { text: written(project.text, act.description) }),
        ...(act.out_of_scope && { out_of_scope: written(project.out_of_scope, act.out_of_scope) }),
      };
    case "drop-project": {
      const { dropped: _, ...rest } = project;
      return act.dropped ? { ...rest, dropped: true } : rest;
    }
    case "add-requirement": {
      const made: Requirement = {
        id: onProject(id ?? "")?.requirement ?? "", project: project.id, label: act.label ?? "", place: between(inPlace(project.requirements).at(-1)), title: { text: act.title }, text: { text: act.text ?? "" },
        reads: "unsaid", comments: 0, ...(act.heading && { heading: act.heading }),
      };
      return { ...project, requirements: [...project.requirements, made] };
    }
    case "place-requirement": {
      const others = inPlace(project.requirements).filter((one) => one.id !== on);
      const where = (id: string | undefined) => (id === undefined ? -1 : others.findIndex((one) => one.id === bareId(id)));
      let place: string | undefined;
      if (act.place === "top") place = "";
      else if (act.place === "bottom") place = between(others.at(-1));
      else if (act.place) {
        const before = where(act.place.after) + 1 || where(act.place.before);
        if (before >= 0) place = between(others[before - 1]);
      }
      return each((one) => {
        if (one.id !== on) return one;
        const { heading: had, ...rest } = one;
        const heading = act.heading ?? had;
        return { ...rest, ...(heading && { heading }), ...(place !== undefined && { place }) };
      });
    }
    case "mark-requirement": {
      const { is, does, does_not, since } = act;
      const mark: Mark = { version, is, ...(does && { does }), ...(does_not && { does_not }), ...(since && { since }), at, by, ...(by_id && { by_id }) };
      const isHeld = is === "holds" || is === "in_part";
      const left = (coming: Mark[] = []) => coming.filter((had) => !isAnsweredBy(had.since, since));
      return each((one) => {
        if (one.id !== on) return one;
        const { reads, doubt } = one;
        // One that is being taken back has said nothing: the same said again is another answer.
        const had = one.mark && goingOf(one).includes(one.mark.version) ? undefined : one.mark;
        // Said already, with nothing to answer: the board keeps who said it first.
        if (!since && !act.corrects && !doubt && had?.is === is && (had.does ?? "") === (does ?? "") && (had.does_not ?? "") === (does_not ?? "")) return one;
        const next = { ...one, ...(one.coming && { coming: left(one.coming) }) };
        // It held before what is said of a later time, and so it does no longer.
        if (had && !act.corrects && !isLast(project, mark, had)) return { ...next, reads: isHeld && reads === "not_yet" ? "no_longer" : reads };
        // What was wrong when it was said has not held.
        const hasHeld = reads === "no_longer" || (!act.corrects && (reads === "holds" || reads === "in_part"));
        return { ...answered(next), mark, reads: reads === "replaced" ? reads : is === "does_not_hold" ? (hasHeld ? "no_longer" : "not_yet") : is };
      });
    }
    case "comment-project":
      return { ...project, comments: [...project.comments, { at, by, text: act.text, ...(by_id && { by_id }) }] };
    case "same-requirement":
      return each((one) => (one.id === on ? { ...answered(one), same: { ...(version && { version }), at, by, ...(by_id && { by_id }) } } : one));
    case "take-back-mark":
      return each((one) => (one.id === on ? Object.assign({ ...one }, { going: [...goingOf(one), act.version] }) : one));
    case "comment-requirement":
      return each((one) => (one.id === on ? { ...one, comments: one.comments + 1 } : one));
    case "add-decision":
    case "answer-decision":
    case "withdraw-decision":
    case "take-back-decision":
      if (!on) return { ...project, comments: decidedOn(project.comments, act, { at, you: by_id ? { id: by_id, name: by } : undefined, people, place: placeOf(act.id), version }) };
      return each((one) => (one.id === on ? { ...one, comments: one.comments + 1 } : one));
    case "serves":
    case "breaks": {
      const field = act.do === "serves" ? "served_by" : "broken_by";
      const [add, remove] = [act.add, act.remove].map((ids) => new Set(ids.map(bareId))) as [Set<string>, Set<string>];
      if (!item) return project;
      return each((one) => {
        if (!add.has(one.id) && !remove.has(one.id)) return one;
        const others = (one[field] ?? []).filter((work) => work.id !== item.id);
        return { ...one, [field]: add.has(one.id) ? [...others, workOf(item)] : others };
      });
    }
    default:
      return project;
  }
}
