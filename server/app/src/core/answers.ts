// What of every project waits for an answer, by what caused the question, as lines of a page they look at: a line that is answered
// stays where it is, and what comes meanwhile is told of and moves nothing.

import type { Cause, Mark, Project, Requirement, Work } from "../shapes.ts";
import type { Act } from "./acts.ts";
import { numbered } from "./elsewhere.ts";
import { ofRequirement } from "./named.ts";
import { causeWords, confirming, isAwaiting, isAskedAsDone, isCause, labelOf, listed, out, releaseName, releasesOf, SAID, sinceWords, toConfirm } from "./project.ts";

/**
 * What is asked: whether a mark that came into doubt is still so, whether what was said for a release is so now that it is out,
 * or whether one holds of which nobody ever said it, now that work for it is done.
 */
type Kind = "doubt" | "confirm" | "done";

export interface Question {
  /** The requirement, by the id that names its project too. */
  id: string;
  project: string;
  kind: Kind;
  /** What caused it. Those with the same one stand together. */
  group: string;
  /** Everything that it is asked for: with one of several doubts it is the same question. */
  groups: string[];
  /** When that happened: a time, or a day. */
  at: string;
  cause?: Cause;
  work?: Work;
  mark?: Mark;
  /** All that has it in doubt. An answer is given to each of these, so its line names each. */
  causes: Cause[];
}

export interface Line extends Question {
  key: string;
  isOver: boolean;
  /** When the last answers on it were given before it was asked here: another one since is the answer. */
  had: { mark: string | undefined; same: string | undefined };
}

export interface Group {
  key: string;
  first: Line;
  lines: Line[];
}

const moment = (at: string): number => out({ published: at });

function groupOf(one: Requirement, { cause, item, release }: Cause): string {
  if (cause === "released" || cause === "release_dropped") return `${cause} ${release}`;
  return item && cause !== "demand" ? [cause, item.id, cause === "slipped" ? release : ""].join(" ") : `${cause} ${one.id}`;
}
const groupOfMark = ({ since }: Mark): string => `confirm ${since && "releases" in since ? [...since.releases].sort().join() : ""}`;

/** What is asked of a requirement: of several things the one that was caused last. */
export function questionsOn(project: Project, one: Requirement): Question[] {
  const on = { id: ofRequirement(project.id, one.id), project: project.id, causes: one.doubt?.after ?? [] };
  const all: Question[] = toConfirm(project, one).map((mark) => {
    const at = releasesOf(project, mark.since).map(({ published = "" }) => published).reduce((last, at) => (moment(at) > moment(last) ? at : last));
    return { ...on, kind: "confirm", group: groupOfMark(mark), groups: [groupOfMark(mark)], at, mark };
  });
  if (one.doubt && one.doubt.after.length > 0) {
    const { after } = one.doubt;
    const cause = after.reduce((last, next) => (moment(next.at) >= moment(last.at) ? next : last));
    all.push({ ...on, kind: "doubt", group: groupOf(one, cause), groups: after.map((cause) => groupOf(one, cause)), at: cause.at, cause });
  }
  if (isAskedAsDone(project, one)) {
    const done = one.served_by!.filter(({ stands }) => stands === "done");
    const work = done.reduce((last, next) => ((next.done_at ?? "") >= (last.done_at ?? "") ? next : last));
    all.push({ ...on, kind: "done", group: `done ${work.id}`, groups: done.map(({ id }) => `done ${id}`), at: work.done_at ?? "", work });
  }
  return all.sort((a, b) => (moment(b.at) || 0) - (moment(a.at) || 0));
}

/** Each requirement that waits for an answer, once, under what caused that last: the newest cause first, and under it in the order of the projects' pages. */
export function toAnswer(projects: readonly Project[]): Asked[] {
  const all = projects.flatMap((project) =>
    [...project.requirements].sort((a, b) => (a.place < b.place ? -1 : a.place > b.place ? 1 : 0)).flatMap((one) => {
      const questions = questionsOn(project, one);
      const [last] = questions;
      return last ? [{ ...last, questions, had: { mark: one.mark?.at, same: one.same?.at } }] : [];
    }));
  const at = new Map<string, number>();
  for (const one of all) at.set(one.group, Math.max(at.get(one.group) ?? 0, moment(one.at) || 0));
  const order = [...new Set(all.map(({ group }) => group))].sort((a, b) => at.get(b)! - at.get(a)!);
  return order.flatMap((group) => all.filter((one) => one.group === group));
}

/** What is asked last of a requirement, with all that is asked of it. */
type Asked = Question & Pick<Line, "had"> & { questions: Question[] };
const isSame = (line: Line, one: Question): boolean => line.id === one.id && line.kind === one.kind && (line.kind !== "confirm" || line.group === one.group);
const lineOf = ({ questions: _, ...one }: Asked, line?: Line): Line => ({ key: crypto.randomUUID(), isOver: false, ...line, ...one });

/** The lines as they stand now, with nothing of what is over. One that waits as before stays the one it was, with the focus on it. */
export const linesOf = (all: readonly Asked[], lines: readonly Line[] = []): Line[] =>
  all.map((one) => lineOf(one, lines.find((line) => !line.isOver && isSame(line, one))));

/**
 * The lines of before, each where it stood, and how many wait now that are not among them, or for more than their line names. One
 * waits as long as what it asks is not answered, whatever else is asked since. One that was answered waits again when the answer is
 * taken back or refused, and not when something else puts it in doubt: that is news.
 */
export function follow(lines: Line[], all: readonly Asked[]): { lines: Line[]; news: number } {
  const byId = new Map(all.map((one) => [one.id, one]));
  let known = 0;
  const next = lines.map((line): Line => {
    const one = byId.get(line.id);
    const now = one?.questions.find((question) => isSame(line, question));
    const isOver = !now || (line.isOver && !now.groups.includes(line.group));
    if (!isOver && isSame(line, one!) && one!.causes.every((cause) => line.causes.some((had) => isCause(cause, had)))) known++;
    return isOver === line.isOver ? line : { ...line, isOver };
  });
  return { lines: next.every((line, at) => line === lines[at]) ? lines : next, news: all.length - known };
}

/** What else has it in doubt than its heading says. */
export const othersOf = (project: Project, one: Requirement, line: Line): string[] =>
  line.causes.filter((cause) => groupOf(one, cause) !== line.group).map((cause) => causeWords(project, cause));

export function grouped(lines: readonly Line[]): Group[] {
  const all = new Map<string, Group>();
  for (const line of lines) {
    const group = all.get(line.group);
    if (group) group.lines.push(line);
    else all.set(line.group, { key: line.group, first: line, lines: [line] });
  }
  return [...all.values()];
}

/** Whether the cause is the project's own, so that the heading names the project and the rows need not. */
export const isOfProject = ({ kind, cause }: Question): boolean => kind === "confirm" || ["released", "release_dropped", "demand"].includes(cause?.cause ?? "");

/** What caused the question, as a heading: "Lantern’s server 0.13.0 came out", "212 “Count the pages” was done". */
export function headOf(project: Project, { first, lines }: Group): string {
  const { kind, cause, work, mark } = first;
  if (kind === "confirm") return `${project.name}’s ${listed(releasesOf(project, mark!.since).map(releaseName))} came out`;
  if (kind === "done") return `${numbered(work!)} “${work!.title}” was done`;
  if (cause!.cause === "demand") {
    const one = project.requirements.find(({ id }) => ofRequirement(project.id, id) === first.id);
    return `What ${project.name}’s ${one ? labelOf(one) : "requirement"} asks for was changed`;
  }
  const words = causeWords(project, cause!);
  if (isOfProject(first)) return `${project.name}’s ${words}`;
  const said = lines.length > 1 ? words.replace(/ it$/, " them") : words;
  return said[0]!.toUpperCase() + said.slice(1);
}

/** What is asked of all under one heading. */
export function asksOf({ first: { kind, cause, mark }, lines: { length } }: Group): string {
  const [these, still, so] = length === 1 ? ["this", "Is it still so?", "Is it so?"] : [`these ${length}`, "Are they still so?", "Are they so?"];
  const These = these[0]!.toUpperCase() + these.slice(1);
  if (kind === "confirm") return `${These} ${length === 1 ? "was" : "were"} expected with ${mark!.since && "releases" in mark!.since && mark!.since.releases.length > 1 ? "them" : "it"}. ${so}`;
  if (kind === "done") return `Nobody has said whether ${these} ${length === 1 ? "holds. Does it?" : "hold. Do they?"}`;
  switch (cause!.cause) {
    case "released": return `It carried work for ${these}. ${still}`;
    case "ended":
    case "dropped": return `It served ${these}. ${still}`;
    case "put_off":
    case "opened_again":
    case "slipped": return `It serves ${these}. ${still}`;
    default: return length === 1 ? still : `Are ${these} still so?`;
  }
}

/** The answer "yes" to a line, as the board has it now: nothing when it is asked no more. */
export function yesTo(project: Project, one: Requirement, line: Line): Act | undefined {
  const now = questionsOn(project, one).find((now) => now.id === line.id && now.kind === line.kind && now.groups.includes(line.group));
  if (line.kind === "doubt") return one.doubt && { do: "same-requirement", id: line.id };
  if (!now) return undefined;
  return line.kind === "confirm" ? confirming(line.id, now.mark!) : { do: "mark-requirement", id: line.id, is: "holds" };
}

const ended = (words: string): string => (/[.!?…]$/.test(words.trim()) ? words.trim() : `${words.trim()}.`);
const partsOf = ({ does = "", does_not = "" }: Mark): string => ` Does: ${ended(does)} Does not: ${ended(does_not)}`;

/** What is said of it today, or for what is asked about: "Holds since server 0.11.0", "In part. Does: … Does not: …". */
export function saysOf(project: Project, one: Requirement, line: Line): string {
  const ahead = !line.isOver && line.kind === "confirm" ? questionsOn(project, one).find(({ group }) => group === line.group)?.mark : undefined;
  if (ahead) {
    const words = `Said ${SAID.find(([is]) => is === ahead.is)![1]} with ${listed(releasesOf(project, ahead.since).map(releaseName))}`;
    return ahead.is === "in_part" ? `${words}.${partsOf(ahead)}` : words;
  }
  const { mark, reads } = one;
  if (!mark) return isAwaiting(project, one) ? "Awaits a release" : reads === "replaced" ? "Replaced" : "Not said";
  if (reads === "in_part") return `In part.${partsOf(mark)}`;
  if (reads === "replaced") return "Replaced by another";
  return `${{ holds: "Holds", not_yet: "Does not hold", no_longer: "Holds no longer", dropped: "Dropped", unsaid: "Not said" }[reads]} ${sinceWords(project, mark)}`;
}

/** Who answered it since it was asked here, and when; `isSame` when they said that it is still so. */
export function answerTo(one: Requirement, { had }: Line): { by: string; by_id: string | undefined; at: string; isSame: boolean } | undefined {
  const { mark, same } = one;
  if (same && same.at !== had.same) return { by: same.by, by_id: same.by_id, at: same.at, isSame: true };
  return mark && mark.at !== had.mark ? { by: mark.by, by_id: mark.by_id, at: mark.at, isSame: false } : undefined;
}
