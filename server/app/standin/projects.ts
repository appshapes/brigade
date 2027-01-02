// The projects of a board that lives in memory: enough of the crate's rules for the page to be built against, and no more.

import { randomBytes } from "node:crypto";
import type {
  ActAnswer, Cause, Changed, Comment, DecisionLine, Event, Finished, Mark, Project, ProjectAct, ProjectLimits, ProjectRow, ProjectText, ReleaseName, Requirement, RequirementWhole, Still, Texts, ToSay, Wait, Work,
} from "../src/shapes.ts";
import { isAwaiting } from "../src/core/project.ts";
import { written, type Versions } from "./texts.ts";
import { checked, now, oneLine, refuse, said, block, type Author, type Whole } from "./board.ts";

export const PROJECT_LIMITS: ProjectLimits = {
  name: 48, text: 65_536, out_of_scope: 16_384, label: 32, heading: 200, title: 200, requirement_text: 16_384, comment: 16_384, links: 24, mark: 2000, release: 48, releases: 8,
};

type Kept = Omit<Requirement, "comments" | "reads" | "served_by" | "broken_by"> & {
  comments: Comment[]; history: Event[]; held?: boolean; /** It held before what is said of it now. */ hadHeld?: boolean; marks: Mark[]; demands: Said[];
};
type Said = Pick<Changed, "at" | "by" | "by_id" | "session">;
/** What says how a requirement stands, in the order of time: an answer, with the mark that one "still so" is of, or what put it in doubt. */
type Line = { mark: Mark; isOut: boolean } | { still: Still; of: string } | { cause: Cause };
interface One {
  project: Omit<Project, "requirements">;
  requirements: Kept[];
  /** What its page last read as, and the position from which on it did. */
  said: string;
  at: number;
}

type Links = Record<"serves" | "breaks", Map<string, Work[]>>;

export class Projects {
  private all = new Map<string, One>();
  private readonly items: () => Iterable<Whole>;
  /** How many decisions the board had when its pages were last read. */
  private decided = 0;
  /** How each requirement that somebody answered stood before the first line, its lines, and the versions that were taken back. */
  private lines = new Map<string, { from: Pick<Kept, "held" | "coming">; all: Line[]; gone: Set<string> }>();
  private readonly line: (place: string, version: string) => DecisionLine | undefined;
  private readonly versions: Versions;
  /** By their release. */
  private written = new Map<string, ProjectText>();
  constructor(items: () => Iterable<Whole>, line: (place: string, version: string) => DecisionLine | undefined, versions: Versions) {
    this.items = items;
    this.line = line;
    this.versions = versions;
  }

  /** `Board.besides`, of a requirement or a project. */
  besides(place: string, field: string, text: string, by: Author): void {
    const [kind, id = ""] = place.split("/");
    this.rewrites(kind === "requirements" ? this.find(id).one : this.of(id).project, place, field as "text", text, by, "none");
  }

  /** Has a text of a requirement or a project read otherwise, which its history says. */
  private rewrites(on: { title?: ProjectText; text?: ProjectText; out_of_scope?: ProjectText; history: Event[] }, place: string, field: "title" | "text" | "out_of_scope", text: string, by: Author, over: "shown" | "all" | "none"): void {
    const at = now();
    const wrote = this.versions.write(place, field, text, { at, ...said(by) }, { was: on[field]?.text ?? "", first: written(on.history[0]) ?? { at }, over });
    if (!wrote) return;
    on[field] = { text, ...this.versions.shown(place, field) };
    delete (on as Texts).written;
    Object.assign(on, this.versions.told(place, ["title", "text", "out_of_scope"]));
    const name = field === "title" ? "demand" : field === "text" ? "text" : "what is out of scope";
    on.history.push({ at, ...said(by), what: [wrote.startsWith("changed") && `${name} changed`, wrote.endsWith("settled") && `${name} settled`].filter(Boolean).join("; ") });
  }

  /** Puts one there that was made up, as the server would hand it out. */
  put({ requirements, ...project }: Project): void {
    const kept = requirements.map(({ comments, reads, served_by: _, broken_by: __, ...one }): Kept => ({
      ...one, comments: Array.from({ length: comments }, (_, nth) => ({ at: project.history[0]!.at, by: "sam@example.com", text: `Comment ${nth + 1}` })),
      history: [], marks: one.mark ? [one.mark] : [], demands: [], held: reads === "holds" || reads === "in_part" || reads === "no_longer", hadHeld: reads === "no_longer",
    }));
    this.all.set(project.id, { project, requirements: kept, said: "", at: 0 });
  }

  /** All that says somebody's name, for whoever changes one. */
  *saying(): Iterable<unknown> {
    yield* this.all.values();
    yield* this.lines.values();
  }

  /** The rows of the frame, or nothing where nobody ever made one. */
  rows(position: number): ProjectRow[] | undefined {
    if (this.all.size === 0) return undefined;
    const links = this.links();
    // What a page tells of changed since a day has decisions from all of its work, so each is another one when there is one more.
    const all = [...[...this.all.values()].flatMap(({ project, requirements }) => [project, ...requirements]), ...this.items()];
    const decided = all.reduce((sum, { comments }) => sum + comments.filter(({ decision }) => decision).length, 0);
    const isDecided = decided !== this.decided;
    this.decided = decided;
    for (const one of this.all.values()) {
      // Notes that were written again are read again by whoever has the page open, though it says only that there are some.
      const said = JSON.stringify([this.pageOf(one, links), one.project.releases.map(({ id }) => this.written.get(id)?.version)]);
      if (isDecided || said !== one.said) Object.assign(one, { said, at: position });
    }
    return [...this.all.values()].filter(({ project }) => !project.dropped).map((one) => {
      const page = this.pageOf(one, links);
      const { id, name, requirements } = page;
      const count = (...reads: Requirement["reads"][]) => requirements.filter((one) => reads.includes(one.reads)).length;
      return {
        id, name, releases: one.project.releases.map(({ id, line, name, published, dropped, had_carried }) => {
          const back = !published && !dropped && this.back.get(id);
          const out = published && !dropped && this.out.get(id);
          return { id, name, ...(line && { line }), ...(published && { published }), ...(dropped && { dropped }), ...(back && { taken_back: { ...back, ...(had_carried && { had_carried, with_it: [...this.items()].filter(({ id, history }) => had_carried.includes(id) && history.at(-1)?.at === back.at && /^reopened(; its (version is not out|epic is not done) now in Jira)?$/.test(history.at(-1)!.what)).map(({ id }) => id) }) } }),
            ...(out && { came_out: { ...out, with_it: [...this.items()].filter(({ id, history }) => out.with_it?.includes(id) && history.at(-1)?.at === out.at).map(({ id }) => id) } }) };
        }), requirements: requirements.length, holds: count("holds"), in_part: count("in_part"), does_not_hold: count("not_yet", "no_longer"), unsaid: count("unsaid"),
        ...(count("no_longer") > 0 && { no_longer: count("no_longer") }), ...(requirements.some((one) => isAwaiting(page, one)) && { awaits: requirements.filter((one) => isAwaiting(page, one)).length }),
        in_doubt: requirements.filter(({ doubt }) => doubt).length, changed: one.at,
      };
    }).sort((a, b) => (a.name < b.name ? -1 : 1));
  }

  page(id: string): Project {
    return structuredClone(this.pageOf(this.of(id)));
  }

  /** There is something to read, also where one removed them while another wrote them. */
  private hasNotes(release: string): boolean {
    const one = this.written.get(release);
    return !!one && (one.text !== "" || !!one.beside);
  }

  /** The releases that somebody took back in another tool, with when and who. */
  readonly back = new Map<string, Pick<Changed, "at" | "by" | "by_id" | "theirs">>();
  /** Those that came out in another tool, with what became of their work. */
  readonly out = new Map<string, NonNullable<ReleaseName["came_out"]>>();

  notesOf(release: string): ProjectText {
    if (![...this.all.values()].some(({ project }) => project.releases.some(({ id }) => id === release))) refuse("not_found", "no_such_release", "The board has no such release.");
    return structuredClone(this.written.get(release) ?? { text: "" });
  }

  /** Writes the notes of a release: over those that are there, or beside them where somebody else did at once. */
  notes(release: string, text: string, beside?: Author): void {
    const { version, beside: others = [], ...had } = this.notesOf(release);
    const kept = beside && version ? [...others, { version, at: now(), ...said(beside), text: had.text }] : [];
    this.written.set(release, { text, version: randomBytes(4).toString("hex"), ...(kept.length > 0 && { beside: kept }) });
  }

  /** Whether it was said to hold with a release that is still to come. */
  awaits(id: string): boolean {
    const page = this.pageOf(this.find(id).project);
    return isAwaiting(page, page.requirements.find((one) => one.id === id)!);
  }

  /** Whether a project or a requirement is there still, by its place. */
  isThere(place: string): boolean {
    const [kind, id] = place.split("/");
    const one = [...this.all.values()].find(({ project, requirements }) => (kind === "projects" ? project.id === id : requirements.some((one) => one.id === id)));
    return !!one && !one.project.dropped;
  }

  /** Each by name, the dropped ones last, with its requirements whole: a search goes through their texts. */
  wholes(): { name: string; dropped: boolean; requirements: RequirementWhole[] }[] {
    const all = [...this.all.values()].sort(({ project: a }, { project: b }) => Number(a.dropped ?? false) - Number(b.dropped ?? false) || (a.name < b.name ? -1 : 1));
    return all.map(({ project, requirements }) => ({ name: project.name, dropped: project.dropped ?? false, requirements: requirements.map(({ id }) => this.requirement(id)) }));
  }

  requirement(id: string): RequirementWhole {
    const { one, project } = this.find(id);
    const { held: _, hadHeld: __, marks: ___, demands: ____, ...kept } = one;
    const [first, last] = [one.history[0], one.history.at(-1)].map((event) => event?.at ?? project.project.history[0]!.at) as [string, string];
    return structuredClone({ ...this.rowOf(project, one), ...kept, reads: this.reads(project, one), created_at: first, updated_at: last });
  }

  /** What changed from the first moment of a day on, but for what slipped out of a release: no act here takes work out of one. */
  since(id: string, since: string): Changed[] {
    const { project, requirements } = this.of(id);
    if (!/^\d{4}-\d\d-\d\d$/.test(since)) refuse("invalid_input", "invalid_value", "Say a day, as 2026-12-24.", "since");
    const saidOf = ({ at, by = "", by_id, session }: Partial<Said> & { at: string }): Said => ({ at, by, ...(by_id && { by_id }), ...(session && { session }) });
    const last = (item: Whole) => saidOf(item.history.at(-1)!);
    const items = [...this.items()];
    const all: Changed[] = requirements.flatMap((one): Changed[] => [
      { what: "demanded", requirement: one.id, is: "new", ...saidOf(one.history.find(({ what }) => what === "created") ?? project.history[0]!) },
      ...one.demands.map((said): Changed => ({ what: "demanded", requirement: one.id, ...said })),
      ...one.marks.map((mark): Changed => ({ what: "marked", requirement: one.id, is: mark.is, ...saidOf(mark) })),
      ...(one.same ? [{ what: "marked", requirement: one.id, is: "same", ...saidOf(one.same) } as const] : []),
      ...(one.doubt?.after ?? []).map(({ cause, item, release, ...said }): Changed => ({ what: "in_doubt", requirement: one.id, is: cause, ...(item && { item }), ...(release && { release }), ...saidOf(said) })),
      // A break that put it in doubt is told once, as that.
      ...items.filter(({ id, breaks }) => breaks?.includes(one.id) && !one.doubt?.after.some(({ cause, item }) => cause === "breaks" && item?.id === id)).map((item): Changed => ({ what: "broken", requirement: one.id, item: workOf(item), ...last(item) })),
    ]);
    const decided = (place: string, comments: readonly Comment[], on: Pick<Changed, "requirement" | "item">) => {
      for (const { decision: one, text: _, ...by } of comments) {
        if (!one || one.kind === "question" || one.reads === "taken_back") continue;
        const line = this.line(place, one.version);
        all.push({ what: "decided", is: one.kind, decision: one.version, ...on, ...(line && { line }), ...saidOf(by) });
      }
    };
    decided(`projects/${id}`, project.comments, {});
    for (const one of requirements) {
      decided(`requirements/${one.id}`, one.comments, { requirement: one.id });
      for (const by of one.comments) if (!by.decision) all.push({ what: "commented", requirement: one.id, ...saidOf(by) });
    }
    const TOLD = { created: "new", renamed: "renamed", "text changed": "text", "what is out of scope changed": "out_of_scope", dropped: "dropped", "taken back": "taken_back" } as const;
    for (const by of project.history) {
      for (const one of by.what.split("; ")) if (one in TOLD) all.push({ what: "project", is: TOLD[one as keyof typeof TOLD], ...saidOf(by) });
    }
    for (const { id, published, dropped } of project.releases) {
      const back = this.back.get(id);
      if (!published && !dropped && back) all.push({ what: "not_out", release: id, ...back });
      if (published && !dropped) all.push({ what: "published", release: id, ...saidOf({ ...project.history[0]!, at: published.length === 10 ? `${published}T23:59:59Z` : published }) });
    }
    for (const item of items) {
      if (item.in_project === id) decided(`items/${item.id}`, item.comments, { item: workOf(item) });
      if (item.kind && item.project === id && item.stands !== "lists") all.push({ what: item.stands === "later" ? "put_off" : "ended", item: workOf(item), ...last(item) });
    }
    return all.filter(({ at }) => at >= `${since}T00:00:00`).sort((a, b) => (a.at < b.at ? 1 : a.at > b.at ? -1 : 0));
  }

  /** The work that was finished, dropped or put off from the first moment of a day on, as its last change but for a comment left it. */
  finished(id: string, since: string): Finished[] {
    const items = [...this.items()];
    const all = items.filter((item) => item.in_project === id && !item.kind && item.stands !== "lists").flatMap((item): Finished[] => {
      const above = items.find((one) => one.kind && one.id === item.roadmap);
      // What a roadmap item that is put off holds back is told by that one.
      if (item.stands === "later" && item.state === "open" && above?.stands === "later") return [];
      const { at, by = "", by_id, session } = item.history.findLast(({ what }) => what !== "commented")!;
      return [{ item: workOf(item), ...(above && { under: workOf(above) }), at, by, ...(by_id && { by_id }), ...(session && { session }) }];
    });
    return all.filter(({ at }) => at >= `${since}T00:00:00`).sort((a, b) => (a.at < b.at ? 1 : a.at > b.at ? -1 : 0));
  }

  /** Those of these releases that are still to come. */
  planned(ids: string[] = []): string[] {
    const all = [...this.all.values()].flatMap(({ project }) => project.releases);
    return ids.filter((id) => all.some((one) => one.id === id && !one.published && !one.dropped));
  }

  onRelease(wait: Extract<Wait, { release: string }>): Wait {
    if (![...this.all.values()].some(({ project }) => project.releases.some(({ id, dropped }) => id === wait.release && !dropped))) refuse("not_found", "no_such_release", "The board has no such release.", "waits_on");
    return { release: wait.release };
  }

  /** Which project a work item is in: the one it says, or its roadmap item's. */
  in(whole: Whole, goal: Whole | undefined): string | undefined {
    return whole.project ?? goal?.project;
  }

  private linesOf(one: Kept) {
    let lines = this.lines.get(one.id);
    if (!lines) {
      const { mark, same, doubt, hadHeld, coming } = one;
      const all: Line[] = [...(mark ? [{ mark, isOut: true }] : []), ...(mark && same ? [{ still: same, of: mark.version }] : []), ...(doubt?.after ?? []).map((cause) => ({ cause }))];
      this.lines.set(one.id, (lines = { from: { held: !!hadHeld, ...(coming && { coming }) }, all, gone: new Set() }));
    }
    return lines;
  }

  /** The lines that count: no answer that was taken back, and no mark that a counting one says was wrong. */
  private counting({ all, gone }: { all: Line[]; gone: Set<string> }): Line[] {
    const left = all.filter((line) => !gone.has(("mark" in line ? line.mark.version : "still" in line ? line.still.version : "") ?? ""));
    const wrong = new Set(left.flatMap((line) => ("mark" in line && line.mark.corrects) || []));
    return left.filter((line) => !("mark" in line) || !wrong.has(line.mark.version));
  }

  /** How one stands by its lines. */
  private stand(project: One, one: Kept): void {
    const lines = this.linesOf(one);
    for (const key of ["mark", "same", "doubt", "held", "hadHeld", "coming"] as const) delete one[key];
    Object.assign(one, lines.from);
    one.marks = [];
    for (const line of this.counting(lines)) {
      if ("cause" in line) one.doubt = { since: one.doubt?.since ?? line.cause.at, after: [...(one.doubt?.after ?? []), line.cause] };
      else if ("still" in line) {
        if (line.of !== one.mark?.version) continue;
        delete one.doubt;
        one.same = line.still;
      } else this.marked(project, one, line);
    }
    // Only what somebody said of it can be in doubt.
    if (!one.mark || one.mark.is === "dropped") delete one.doubt;
  }

  /** What there is to say of one again: what puts it in doubt, or that all the work is done and nobody has said whether it holds. */
  private asksAgain(project: One, one: Kept): Pick<ActAnswer, "to_say"> {
    const requirement = this.rowOf(project, one);
    if (one.doubt) return { to_say: [{ requirement, after: one.doubt.after }] };
    const all = requirement.served_by ?? [];
    const done = all.filter(({ stands }) => stands === "done");
    return requirement.reads === "unsaid" && done.length > 0 && all.every(({ stands }) => stands === "done" || stands === "dropped") ? { to_say: [{ requirement, done }] } : {};
  }

  private marked(project: One, one: Kept, { mark, isOut }: Extract<Line, { mark: Mark }>): void {
    const releases = mark.since && "releases" in mark.since ? mark.since.releases : [];
    const left = one.coming?.filter(({ since }) => !(since && "releases" in since && since.releases.every((id) => releases.includes(id))));
    if (left?.length) one.coming = left;
    else delete one.coming;
    one.marks.push(mark);
    // What is said of a release that is still to come is not so yet.
    if (!isOut) return void (one.coming = [...(one.coming ?? []), { ...mark, confirmed: false }]);
    const isHeld = mark.is === "holds" || mark.is === "in_part";
    // What was so before what is said of today is no answer to what is asked of that.
    if (one.mark && this.trueFrom(project, mark) < this.trueFrom(project, one.mark)) {
      if (isHeld) one.held = one.hadHeld = true;
      return;
    }
    one.hadHeld = !!one.held;
    one.held = one.hadHeld || isHeld;
    one.mark = mark;
    delete one.doubt;
    delete one.same;
  }

  private of(id: string): One {
    return this.all.get(id) ?? refuse("not_found", "no_such_project", "The board has no such project.");
  }
  private find(id: string): { one: Kept; project: One } {
    for (const project of this.all.values()) {
      const one = project.requirements.find((one) => one.id === id);
      if (one) return { one, project };
    }
    return refuse("not_found", "no_such_requirement", "The board has no such requirement.");
  }

  /** What serves each requirement and what breaks it, from one look at every work item. */
  private links(): Links {
    const links: Links = { serves: new Map(), breaks: new Map() };
    for (const item of this.items()) {
      for (const as of ["serves", "breaks"] as const) for (const id of item[as] ?? []) links[as].set(id, [...(links[as].get(id) ?? []), workOf(item)]);
    }
    return links;
  }

  private pageOf(one: One, links = this.links()): Project {
    return { ...one.project, releases: one.project.releases.filter(({ dropped }) => !dropped).map((release) => ({ ...release, ...(this.hasNotes(release.id) && { has_notes: true as const }) })), requirements: one.requirements.map((kept) => this.rowOf(one, kept, links)) };
  }

  /** What was decided there, and asked. */
  private decidedAt = (place: string, comments: readonly Comment[]): DecisionLine[] =>
    comments.flatMap(({ decision: one }) => (one && ["question", "decision"].includes(one.kind) && one.reads !== "taken_back" ? this.line(place, one.version) ?? [] : []));

  private rowOf(project: One, kept: Kept, links = this.links()): Requirement {
    const { held: _, hadHeld: __, history: ___, marks: ____, demands: _____, comments, ...one } = kept;
    // One that was put there can say what it follows from.
    const decisions = [...this.decidedAt(`requirements/${one.id}`, comments), ...(one.decisions ?? [])];
    // A question that waits, was withdrawn or was closed has come to nothing.
    const stands = ({ decision: one }: Comment) => (one?.kind === "question" ? one.reads === "answered" : one?.kind === "decision" && (one.reads === "stands" || one.reads === "apart"));
    const under = new Map([...this.items()].map((item) => [item.id, item.comments.filter(stands).length]));
    const decided_in = (links.serves.get(one.id) ?? []).flatMap(({ id }) => (under.get(id) ? [{ item: id, count: under.get(id)! }] : []));
    const reads = this.reads(project, kept);
    // The day of the last change does for the one that it was done on.
    const doneAt = ({ id, stands }: Work) => (reads === "unsaid" && stands === "done" ? { done_at: [...this.items()].find((item) => item.id === id)!.updated_at } : {});
    const [served_by, broken_by] = [(links.serves.get(one.id) ?? []).map((work): Work => ({ ...work, ...doneAt(work) })), links.breaks.get(one.id) ?? []];
    return { ...one, reads, comments: comments.length, ...(served_by.length > 0 && { served_by }), ...(broken_by.length > 0 && { broken_by }), ...(decisions.length > 0 && { decisions }), ...(decided_in.length > 0 && { decided_in }) };
  }

  private reads({ requirements }: One, { mark, replaced_by, held }: Kept): Requirement["reads"] {
    if (replaced_by?.some((id) => requirements.some((one) => one.id === id && one.mark?.is === "holds"))) return "replaced";
    if (!mark) return "unsaid";
    if (mark.is === "does_not_hold") return held ? "no_longer" : "not_yet";
    return mark.is;
  }

  /** `Board::since` of the crate: no release says here when it was said to be out, so one of a day was at the end of that. */
  private trueFrom({ project }: One, { since, at }: Mark): number {
    const said = Date.parse(at);
    const end = (day: string) => Math.min(Date.parse(day.length === 10 ? `${day}T23:59:59Z` : day), said);
    if (!since) return said;
    if ("before" in since) return 0;
    if ("date" in since) return end(since.date);
    return Math.max(...since.releases.map((id) => end(project.releases.find((one) => one.id === id)?.published ?? at)));
  }

  // What changes them

  /** Where a decision on a project or a requirement goes, whether a question there asks anybody, and what the answer says of it. */
  decidedOn(kind: "project" | "requirement", id: string, by: Author) {
    const { project, one } = kind === "project" ? { project: this.of(id), one: undefined } : this.find(id);
    const on: { comments: Comment[]; history: Event[] } = one ?? project.project;
    return {
      comments: on.comments,
      asks: () => !project.project.dropped && (!one || !["dropped", "replaced"].includes(this.reads(project, one))),
      wrote: (what: string) => void on.history.push({ at: now(), ...said(by), what }),
      answer: (): Pick<ActAnswer, "project" | "requirement"> => ({ project: project.project.id, ...(one && { requirement: this.requirement(one.id) }) }),
    };
  }

  /** Does an act on a project or a requirement, and hands back what the answer says of it. */
  act(act: Exclude<ProjectAct, { do: "in-project" | "serves" | "breaks" }>, by: Author): Pick<ActAnswer, "project" | "requirement" | "to_say" | "answered" | "said" | "gone_with"> {
    const at = now();
    const event = (on: { history: Event[] }, what: string) => on.history.push({ at, ...said(by), what });
    const text = (words: string, version = randomBytes(4).toString("hex")) => ({ text: words, version });
    const author = () => ({ by: "", ...said(by) });
    if (act.do === "add-project") {
      const name = checked(act.name, PROJECT_LIMITS.name, "project_name", oneLine);
      if ([...this.all.values()].some(({ project }) => project.name.toLowerCase() === name.toLowerCase())) refuse("invalid_input", "name_taken", "The board has a project of that name.", "project_name");
      const id = randomBytes(8).toString("hex");
      const project = { id, name, releases: [], comments: [], history: [] };
      event(project, "created");
      this.all.set(id, { project, requirements: [], said: "", at: 0 });
      return { project: id };
    }
    if (act.do === "add-requirement") {
      const project = this.of(act.project);
      const title = checked(act.title, PROJECT_LIMITS.title, "demand", oneLine);
      const taken = (label: string) => project.requirements.some((one) => [one.label, ...(one.former_labels ?? [])].includes(label));
      let nth = project.requirements.length + 1;
      while (taken(`R${nth}`)) nth++;
      const label = act.label ?? `R${nth}`;
      if (taken(label)) refuse("invalid_input", "label_taken", `Another requirement has the label ${label}.`, "label");
      const last = project.requirements.map(({ place }) => place).sort().at(-1) ?? "5";
      const one: Kept = {
        id: randomBytes(8).toString("hex"), project: act.project, label, place: `${last}m`, title: text(title), text: text(act.text ? checked(act.text, PROJECT_LIMITS.requirement_text, "requirement_text", block) : ""),
        ...(act.heading && { heading: checked(act.heading, PROJECT_LIMITS.heading, "heading", oneLine) }), comments: [], history: [], marks: [], demands: [],
      };
      event(one, "created");
      project.requirements.push(one);
      return { project: act.project, requirement: this.requirement(one.id) };
    }
    if (act.do === "rename-project" || act.do === "edit-project" || act.do === "drop-project" || act.do === "comment-project") {
      const { project } = this.of(act.id);
      if (act.do === "rename-project") {
        const name = checked(act.name, PROJECT_LIMITS.name, "project_name", oneLine);
        if (act.was !== undefined && name !== project.name && oneLine(act.was) !== project.name) changed("project_name");
        project.name = name;
      } else if (act.do === "drop-project") {
        if (act.dropped) project.dropped = true;
        else delete project.dropped;
      } else if (act.do === "comment-project") project.comments.push({ at, ...said(by), text: checked(act.text, PROJECT_LIMITS.comment, "text", block) });
      else {
        const has = (field: "text" | "out_of_scope") => project[field]?.text ?? "";
        for (const field of ["text", "out_of_scope"] as const) if (act[field]?.settles ? this.versions.isUnread(`projects/${act.id}`, field, act[field].settles) : act[field] && block(act[field].was) !== has(field)) changed(field === "text" ? "project_text" : field);
        for (const field of ["text", "out_of_scope"] as const) {
          if (act[field]) this.rewrites(project, `projects/${act.id}`, field, act[field].is && checked(act[field].is, PROJECT_LIMITS[field], field, block), by, act[field].settles ? "all" : "shown");
        }
        return { project: act.id };
      }
      event(project, { "rename-project": "renamed", "drop-project": act.do === "drop-project" && !act.dropped ? "taken back" : "dropped", "comment-project": "commented" }[act.do]);
      return { project: act.id };
    }
    const { one, project } = this.find(act.id);
    const answer = (id = one.id): Pick<ActAnswer, "project" | "requirement"> => ({ project: project.project.id, requirement: this.requirement(id) });
    const holds = ["holds", "in_part"].includes(this.reads(project, one));
    switch (act.do) {
      case "edit-requirement": {
        for (const field of ["title", "text"] as const) {
          const made = field === "title" ? oneLine : block;
          if (act[field]?.settles ? this.versions.isUnread(`requirements/${one.id}`, field, act[field].settles) : act[field] && made(act[field].was) !== one[field].text && made(act[field].is) !== one[field].text) changed(field === "title" ? "demand" : "requirement_text");
        }
        const title = act.title && checked(act.title.is, PROJECT_LIMITS.title, "demand", oneLine);
        const words = act.text && act.text.is && checked(act.text.is, PROJECT_LIMITS.requirement_text, "requirement_text", block);
        if (holds && !act.wording && !act.demand) {
          refuse("invalid_input", "wording_or_demand", `${one.label} is said to hold. Say whether only its wording is another, or what it asks for.`, "requirement");
        }
        if (act.demand && holds) {
          const next = this.act({ do: "add-requirement", project: project.project.id, title: title ?? one.title.text, text: words ?? one.text.text, ...(one.heading && { heading: one.heading }) }, by).requirement!;
          const made = this.find(next.id).one;
          Object.assign(made, { replaces: one.id, place: `${one.place}m` });
          one.replaced_by = [...(one.replaced_by ?? []), made.id];
          return answer(made.id);
        }
        for (const [field, is] of [["title", title], ["text", words]] as const) if (is !== undefined) this.rewrites(one, `requirements/${one.id}`, field, is, by, act[field]!.settles ? "all" : "shown");
        if (!act.wording) one.demands.push({ at, by: "", ...said(by) });
        return answer();
      }
      case "place-requirement": {
        const others = project.requirements.filter((other) => other !== one).sort((a, b) => (a.place < b.place ? -1 : 1));
        if (act.heading !== undefined) {
          if (oneLine(act.heading)) one.heading = checked(act.heading, PROJECT_LIMITS.heading, "heading", oneLine);
          else delete one.heading;
        }
        if (act.place) {
          const at = (id?: string) => others.findIndex((other) => other.id === id);
          let before = act.place === "top" ? 0 : others.length;
          if (typeof act.place === "object") {
            before = at(act.place.after) + 1 || at(act.place.before);
            if (before < 0) refuse("conflict", "neighbours_gone", "The requirements it was to go between are not there any more.", "place");
          }
          others.splice(before, 0, one);
          others.forEach((other, nth) => (other.place = `5${String(nth).padStart(9, "0")}${other.id}`));
        }
        event(one, "placed");
        return answer();
      }
      case "comment-requirement":
        one.comments.push({ at, ...said(by), text: checked(act.text, PROJECT_LIMITS.comment, "text", block) });
        event(one, "commented");
        return answer();
      case "mark-requirement": {
        const [does, does_not] = [act.does, act.does_not].map((words) => words && checked(words, PROJECT_LIMITS.mark, "mark", block));
        if ((act.is === "in_part") !== !!does || (act.is === "in_part") !== !!does_not) refuse("invalid_input", "mark_form", "One that holds in part says what it does and what it does not.", "mark");
        if (act.corrects && act.corrects !== one.mark?.version) refuse("not_found", "no_such_mark", "It has no such mark.", "corrects");
        if (act.since && "date" in act.since && Date.parse(act.since.date) > Date.parse(at) + 14 * 3_600_000) refuse("invalid_input", "since_ahead", "That day is still to come.", "since");
        const mark: Mark = {
          version: randomBytes(4).toString("hex"), is: act.is, ...(does && { does }), ...(does_not && { does_not }), ...(act.since && { since: act.since }), confirmed: true, ...(act.corrects && { corrects: act.corrects }), at, ...author(),
        };
        const releases = act.since && "releases" in act.since ? act.since.releases : [];
        if (releases.some((id) => !project.project.releases.some((one) => one.id === id && !one.dropped))) refuse("not_found", "no_such_release", "The board has no such release.", "since");
        if (act.since && "releases" in act.since && releases.length === 0) refuse("invalid_input", "mark_form", "Say which release.", "since");
        if (releases.length > PROJECT_LIMITS.releases) refuse("invalid_input", "too_many", `A mark names ${PROJECT_LIMITS.releases} releases at most.`, "since");
        const { lines, had } = { lines: this.linesOf(one), had: one.mark };
        if (!act.since && !act.corrects && !one.doubt && had?.is === act.is && (had.does ?? "") === (does ?? "") && (had.does_not ?? "") === (does_not ?? "")) return answer();
        const answers = one.doubt?.after;
        event(one, `marked ${act.is}`);
        // What is said of a release that is still to come is not so yet.
        const isOut = releases.every((id) => project.project.releases.some((one) => one.id === id && one.published));
        lines.all.push({ mark, isOut });
        this.stand(project, one);
        return { ...answer(), said: mark.version, ...(isOut && one.mark === mark && answers && { answered: answers }) };
      }
      case "same-requirement": {
        // Nothing asks, or somebody has answered already: the board writes nothing.
        if (!one.doubt || !one.mark) return answer();
        const { after } = one.doubt;
        const still = { version: randomBytes(4).toString("hex"), at, ...author() };
        this.linesOf(one).all.push({ still, of: one.mark.version });
        this.stand(project, one);
        event(one, "said to be still so");
        return { ...answer(), said: still.version, answered: after };
      }
      case "take-back-mark": {
        const lines = this.linesOf(one);
        const taken = lines.all.find((line) => ("mark" in line ? line.mark.version : "still" in line && line.still.version) === act.version);
        if (!taken) refuse("not_found", "no_such_mark", "Nothing of that version was said of it.", "version");
        if (!this.counting(lines).includes(taken!)) refuse("invalid_input", "mark_gone", "That answer counts for nothing already.", "version");
        const over = this.counting(lines).flatMap((line) => ("still" in line && line.of === act.version ? line.still : []));
        for (const version of [act.version, ...over.map(({ version }) => version!)]) lines.gone.add(version);
        this.stand(project, one);
        event(one, `took back ${"still" in taken! ? "that it is still so" : "a mark"}`);
        return { ...answer(), ...(over.length > 0 && { gone_with: over }), ...this.asksAgain(project, one) };
      }
    }
  }

  /** What an act on a work item leaves to be said: of what it serves, or of what it is said to break. */
  toSay(item: Whole, cause: Cause["cause"], ids: readonly string[], by: Author): ToSay[] {
    return ids.flatMap((id): ToSay[] => {
      const { one, project } = this.find(id);
      const reads = this.reads(project, one);
      if (reads === "unsaid") return cause === "ended" && item.stands === "done" ? [{ requirement: this.rowOf(project, one), done: [workOf(item)] }] : [];
      if (reads !== "holds" && reads !== "in_part") return [];
      const after: Cause = { cause, at: now(), by: "", ...said(by), item: workOf(item) };
      this.linesOf(one).all.push({ cause: after });
      this.stand(project, one);
      return [{ requirement: this.rowOf(project, one), after: [after] }];
    });
  }
}

const changed = (field: string): never => refuse("conflict", "text_changed", "Somebody changed the text while you wrote.", field);
const workOf = ({ id, number, key, title, stands, assignee, waits_on }: Whole): Work => ({ id, number, ...(key && { key }), title, stands, ...(assignee && { assignee }), ...(waits_on && { waits_on }) });
