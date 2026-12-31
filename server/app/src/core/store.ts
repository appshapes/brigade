// One team's board in this tab: what the server last said, with the acts it has not answered yet laid over it.

import type { ActAnswer, BoardAnswer, Cause, Changes, Comment, Frame, Item, ItemWhole, Limits, List, Project, ProjectLimits, ProjectSinceAnswer, ProjectText, RequirementWhole, Saying, Sessions, ToSay, WrittenAnswer } from "../shapes.ts";
import { actOf, added, after, answeredBy, answersOf, frameAfter, idOf, isDeciding, isKeyFor, isSaidOf, keyFor, markIn, markOf, placeFor, placeOf, placeOfNew, said, saidOf, SINCE, TEXTS, undo, wired, withIds, type Act, type ActOn, type Seen } from "./acts.ts";
import { decidedOn } from "./decisions.ts";
import { ask, Failed, outlives, sentence } from "./ask.ts";
import type { KeptAct } from "./kept.ts";
import { called, signed } from "./called.ts";
import { bareId, onProject, ofRequirement } from "./named.ts";
import { causeWords, dayOf, isCause, labelOf, listed, pageOf, projectAfter, requirementOf } from "./project.ts";
import { settledBy } from "./texts.ts";
import { Reader, type Read } from "./reader.ts";
import type { Day } from "./timeline.ts";
import { trialEnded } from "./trials.ts";
import { actsOf, Choice, doneTo, manyItems, sentences, staysOff, type Deed } from "./several.ts";
import { columns, hasEnded, standsOf, type View } from "./view.ts";

/** A board as the page shows it. Another object whenever anything of it is another. */
export interface Shown extends Seen {
  team_ref: string;
  team_name: string;
  you: string;
  /** Which version of Brigade the server is, by its last answer. */
  version: string;
  limits: Limits;
  /** By number, the newest last; one the server has not numbered yet has number 0 and is last. */
  items: Item[];
  /** The projects that were read whole. */
  pages: ReadonlyMap<string, Project>;
  /** What each session on the roster says of its work. */
  sayings: Saying[];
  /** The people who can read the board no more: they stay named on it, and nothing new is put to them. */
  gone: string[];
  /** How many acts the server has not answered. */
  unsent: number;
  /** The work items that acts of this tab's, or their answer, have just changed. None when somebody else's change came. */
  mine?: ReadonlySet<string>;
}

/** Something to be told: an act that was refused, or an undo that could not be. */
export interface Notice {
  kind: "refused" | "done" | "not undone" | "to say";
  text: string;
  /** The act was refused because somebody else changed the text meanwhile. */
  conflict?: ActOn<"edit"> | undefined;
  code?: string | undefined;
  reason?: string | undefined;
  /** The act that was refused, for what somebody wrote in it. */
  act?: Act | undefined;
  /** What puts back what was done, and nothing that was done after it: it is for `undo`. */
  undo?: string | undefined;
  id?: string | undefined;
  /** The page it was done on, for one that was refused: somebody can be on another by then. */
  page?: string | undefined;
  /** Where its writer had it before it was sent, when what it is on has several such places. */
  draft?: string | undefined;
  /** It was put back: what it is on can be anywhere, and not on the page. */
  back?: boolean;
  /** Whether the board's own order is what helps. */
  order?: boolean;
  /** What the act leaves for somebody to say of requirements, by what this tab calls them. */
  to_say?: { id: string; asks: ToSay }[];
  /** It is of several work items at once. Of a refusal: how many it was, and what was not done to them. */
  several?: string;
  /** It takes the place of what was told with the same undo, if that is there still: fewer were done, or none. */
  corrects?: boolean;
}

/** How an act is done that is more than said and done. */
export interface How {
  /** The act that it puts back, and whether that was a text, which is kept for the next page. */
  undoes?: string;
  isOfText?: boolean;
  /** The edit that it puts back, of a text that keeps itself. */
  undoesEdit?: string | undefined;
  /** The edit it is a part of. An edit can be written more than once, and is told of, and put back, as one. */
  edit?: string;
  /** What it was chosen together with, as files are: each is an act of its own as it arrives, and all are told of, and put back, as one. */
  batch?: string;
  /** The page it was done on. */
  page?: string | undefined;
  /** Where its texts were written, when what it is on has several places for them: they go back there when it is refused. */
  draft?: string | undefined;
  /** What the page shows of the board: a place is told of among that. */
  view?: View;
  /** What is told with it. */
  also?: string | undefined;
  /** What it is told of as, when it is the last part of more. */
  as?: Act;
  /** What is told of it stays until something else is, or it is put away. */
  stays?: true;
  /** It is one of several that are told of together, by whoever does them. */
  together?: boolean;
  /** The roadmap item that somebody moved: the order alone does not say which of two changed places. */
  moved?: string;
  /** The project whose part of the roadmap alone the page showed then. */
  project?: string | undefined;
  /** It is part of a deed on several work items, or of its undo, which is told of as one. */
  isOfSeveral?: true;
  /** Hears what became of it: nothing when it was done, else why not. True says that a refusal needs no telling any more. */
  heard?(refusal?: Notice): boolean;
}

const NOTHING_SAID = "The board had it so already, so there is no answer to take back.";

interface Sent {
  act_id: string;
  act: Act;
  /** What it is on: for an add, one that this tab named itself. */
  id: string | undefined;
  /** The project whose page it changes. */
  page: string | undefined;
  at: string;
  since: number;
  /** When it was sent first, by a page that is gone. */
  first?: number;
  /** The place its work item has on the page until the server says which it is. */
  place: string | undefined;
  /** The position the board had after it, once the server answered. */
  done?: number;
  /** Its work item as the server had it when it was sent: what the page showed can have had an act that was then refused. */
  was?: Item | undefined;
  how: How;
  /** It is on its way in a request that arrives even when the page is gone. */
  handed?: boolean;
  /** What had its requirement in doubt on the page, when it is an answer to that. */
  saw?: Cause[] | undefined;
}

interface Undoable {
  sent: Sent;
  before: Seen;
  /** What the same edit wrote after it. */
  more: Sent[];
  told?: boolean;
}

/** One deed on several work items, which is put back as one. */
interface Several {
  several: string;
  all: Sent[];
  before: Seen;
  /** It was put back, and what the server refused of it, by what each is on. */
  isBack?: true;
  refused: string[];
}

/** An edit that was left, and that waits for the answer to the one before it. */
interface Waiting {
  edit: string;
  act: ActOn<"edit">;
  /** Has it not come any more. */
  drop(): void;
}

/** What was done with what the server keeps for the person, and is no act on the board. */
interface Own {
  edit: string;
  /** What is told once it is put back. */
  back: string;
  drop(): void;
}

/** What would be on the page twice, if what is read while it waits for its answer has it already. */
const isTwice = ({ act, done }: Sent): boolean =>
  done === undefined && (isDeciding(act) || ["add-requirement", "comment", "comment-project", "comment-requirement"].includes(act.do) || (act.do === "edit" && !!act.demand));

/**
 * The projects of which a work item that changed tells something that it did not: how it stands, what it is under, what it is to go
 * out in, what it breaks. One that nobody has to do any more is told with its title and by whom, so whatever changes on it counts.
 */
function toldOf(had: Item | undefined, item: Item): string[] {
  const of = (one: Item | undefined) => JSON.stringify([one?.stands, one?.in_project, one?.roadmap, one?.releases, one?.breaks, one?.stands !== "lists" && one?.updated_at]);
  return of(had) === of(item) ? [] : [had?.in_project, item.in_project].flatMap((id) => id ?? []);
}

const FRAME = ["lists", "past_lists", "finished_list", "roadmap", "people", "projects", "asked", "replies"] as const satisfies (keyof Frame)[];

/** How long an act that nobody answers is sent again, and how old it can be when the next page does. The server knows an act's id for a day at least. */
export const SENT_AGAIN_FOR = 60 * 60 * 1000;
export const RESUMED_FOR = 20 * 60 * 60 * 1000;
const UNDOABLE = 50;
/** What nothing puts back. */
const FINAL: ReadonlySet<Act["do"]> = new Set(["comment", "comment-project", "comment-requirement", "add-project", "add-requirement", "take-back-mark", "take-back-decision"]);

export class Store {
  readonly team_ref: string;
  shown: Shown | undefined;
  /** The position and the cursor up to which this tab has every change. */
  position = -1;
  cursor = "";
  sessions: Sessions = { name: "", say: [] };
  /** Who is gone, which is told with what the sessions say. */
  private gone: string[] = [];

  private rows = new Map<string, { item: Item; at: number }>();
  private frame: Frame = { lists: [], past_lists: [], finished_list: null, roadmap: [], people: [] };
  private frameAt = new Map<keyof Frame, number>();
  private team: { team_name: string; you: string; version: string; limits: Limits } | undefined;
  private sent: Sent[] = [];
  /** New work items that came while an add of this tab's waits: one of them may be that one. */
  private aside: { item: Item; at: number }[] = [];
  /** What this tab named a work item, a list or a place, and what the server calls it. */
  private named = new Map<string, string>();
  /** The other way round, for the requirements it made. */
  private firstNamed = new Map<string, string>();
  private undoable: (Undoable | Several | Waiting | Own)[] = [];
  /** How many work items this tab has added. */
  private made = 0;

  private readonly items: Reader<ItemWhole>;
  private readonly projects: Reader<Project>;
  private readonly requirements: Reader<RequirementWhole>;
  /** What changed for a project since a day: each by both, with a space between them. */
  private readonly since: Reader<ProjectSinceAnswer>;
  /** What was written on work items, by when a day begins and ends. */
  private readonly days: Reader<WrittenAnswer>;
  /** The notes of releases, by the release. */
  private readonly notes: Reader<ProjectText>;
  /** What was read of each before an act that `isTwice`. */
  private before = new Map<string, Read<unknown>>();
  /** The most characters of a project's texts, once one was read. */
  projectLimits: ProjectLimits | undefined;
  private laid = new Map<string, { of: ItemWhole; sent: string; whole: ItemWhole }>();
  private laidOn = new Map<string, { of: Project; sent: string; project: Project }>();
  private named_ = new WeakMap<Project, { names: string; project: Project }>();
  private laidIn = new Map<string, { of: RequirementWhole; sent: string; whole: RequirementWhole }>();
  /** The server does not answer: what is sent now may not arrive. */
  lost = false;
  private sending = false;
  private wake: (() => void) | undefined;
  private listeners = new Set<() => void>();
  /** Hears the id that the server gave a new work item, before the page does. */
  onNamed: ((from: string, to: string) => void) | undefined;
  private told = new Set<(notice: Notice) => void>();

  constructor(team_ref: string) {
    this.team_ref = team_ref;
    const read = () => {
      this.settle();
      this.changed();
    };
    this.items = new Reader(async (id) => {
      const { position, item } = await ask("item", { team_ref, id });
      return { one: item, at: position };
    }, read);
    this.projects = new Reader(async (id) => {
      const { position, project, limits } = await ask("project", { team_ref, id });
      this.projectLimits = limits;
      // The comments and the history that are open are read again with their project.
      this.requirements.changed(this.requirements.all().filter((one) => onProject(one)?.project === id), position);
      this.notes.changed(project.releases.map((release) => release.id), position);
      return { one: project, at: position };
    }, read);
    this.requirements = new Reader(async (id) => {
      const { position, requirement } = await ask("requirement", { team_ref, id: bareId(id) });
      return { one: requirement, at: position };
    }, read);
    this.notes = new Reader(async (id) => {
      const { position, release } = await ask("release", { team_ref, id });
      return { one: release.notes, at: position };
    }, read);
    this.since = new Reader(async (asked) => {
      const [id, since] = asked.split(" ") as [string, string];
      const answer = await ask("project-since", { team_ref, id, since });
      return { one: answer, at: answer.position };
    }, read);
    this.days = new Reader(async (asked) => {
      const [from, until] = asked.split(" ") as [string, string];
      try {
        const answer = await ask("written", { team_ref, from, until });
        return { one: answer, at: answer.position };
      } catch (error) {
        if (error instanceof Failed && error.reason === "not_on") {
          // What it had is out of date by the time the page is on again.
          this.days.drop();
          trialEnded(team_ref, "timeline");
        }
        throw error;
      }
    }, read);
  }

  // Who listens

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  onNotice(listener: (notice: Notice) => void): () => void {
    this.told.add(listener);
    return () => this.told.delete(listener);
  }

  /** Tells of something that is no act: why it was not done, or what came of it. `stays`: until somebody puts it away. */
  say(text: string, order: boolean, stays = false): void {
    this.tell({ kind: "done", text, order, ...(stays && { several: "" }) });
  }

  private tell(notice: Notice): void {
    for (const listener of this.told) listener(notice);
  }

  /** `mine` are the work items of the acts of this tab's that this is of, or of their answer. */
  private changed(...mine: (string | undefined)[]): void {
    this.lay();
    if (this.shown) this.shown.mine = new Set(mine.flatMap((id) => (id === undefined ? [] : this.now(id))));
    for (const listener of this.listeners) listener();
  }

  // What the server says

  /** Takes a whole board, in place of what this tab had. */
  load(board: BoardAnswer): void {
    // What an act answered after the board was read stays: it is the newer.
    const newer = (at: number) => at > board.position;
    this.rows = new Map([
      ...board.items.map((item): [string, { item: Item; at: number }] => [item.id, { item, at: board.position }]),
      ...[...this.rows].filter(([, { at }]) => newer(at)),
    ]);
    this.aside = [];
    for (const name of FRAME) this.takeFrame(name, board, board.position);
    this.team = { team_name: board.team_name, you: board.you, version: board.version, limits: board.limits };
    this.sessions = board.sessions;
    // A server that was put back to one from before it says nothing of them, and the page that is open is not its own yet.
    this.gone = board.gone ?? [];
    this.stand(board);
    this.changed();
    this.items.changed(this.items.all(), board.position);
    this.days.changed(this.days.all(), board.position);
    this.readProjects(board.position);
  }

  /** The server begins its board's positions anew: nothing from before can be held against what comes. */
  forget(): void {
    this.rows.clear();
    this.frameAt.clear();
    this.items.forget();
    this.projects.forget();
    this.requirements.forget();
    this.since.forget();
    this.days.forget();
    this.notes.forget();
    // What was answered is in whatever is read from now on.
    for (const sent of this.sent) if (sent.done !== undefined) sent.done = 0;
    this.position = -1;
  }

  /** Takes what changed, unless this tab has it already. */
  take(changes: Changes): void {
    if (changes.position < this.position) return;
    const waits = this.sent.some(({ act, done }) => act.do === "add" && done === undefined);
    const told = new Set(changes.items.flatMap((item) => toldOf(this.rows.get(item.id)?.item, item)));
    for (const item of changes.items) {
      if (waits && !this.rows.has(item.id)) this.aside.push({ item, at: changes.position });
      else this.takeRow(item, changes.position);
    }
    for (const name of FRAME) if (name in changes) this.takeFrame(name, changes, changes.position);
    const version = this.team?.version;
    if (this.team) [this.team.you, this.team.version] = [changes.you, changes.version];
    this.stand(changes);
    // Another server has the same app and the same board, and its version is all that is new.
    if (version !== this.team?.version) this.changed();
    const beside = () => JSON.stringify([this.sessions.say, this.gone]);
    const had = beside();
    this.sessions = changes.sessions ?? this.sessions;
    this.gone = changes.gone ?? this.gone;
    if (beside() !== had) this.changed();
    if (changes.items.length === 0 && !FRAME.some((name) => name in changes)) return;
    this.changed();
    // The names of the lists and of the people are in every history.
    const all = changes.lists || changes.people;
    this.items.changed(all ? this.items.all() : changes.items.map(({ id }) => id), changes.position);
    this.days.changed(this.days.all(), changes.position);
    if (changes.projects) this.readProjects(changes.position);
    // Work in a list that is hidden is not told.
    this.tellAgain(changes.lists ? undefined : told, changes.position);
  }

  /** Has what changed for these projects, or for every one, read again where a page shows it. */
  private tellAgain(projects: ReadonlySet<string> | undefined, position: number): void {
    this.since.changed(this.since.all().filter((asked) => !projects || projects.has(asked.split(" ")[0]!)), position);
  }

  /** A row says when its project's page last changed. One that has no row is dropped, or was never there. */
  private readProjects(position: number): void {
    for (const id of this.projects.all()) {
      this.projects.changed([id], this.frame.projects?.find((row) => row.id === id)?.changed ?? position);
    }
    for (const asked of this.since.all()) {
      this.since.changed([asked], this.frame.projects?.find((row) => asked.startsWith(`${row.id} `))?.changed ?? position);
    }
  }

  private stand({ position, cursor }: { position: number; cursor: string }): void {
    this.position = position;
    this.cursor = cursor;
    this.settle();
  }

  private takeRow(item: Item, at: number): void {
    const had = this.rows.get(item.id);
    if (!had || at >= had.at) this.rows.set(item.id, { item, at });
  }

  private takeFrame(name: keyof Frame, from: Partial<Frame>, at: number): void {
    if (at < (this.frameAt.get(name) ?? -1)) return;
    this.frameAt.set(name, at);
    this.frame = { ...this.frame, [name]: from[name] };
  }

  // What the page shows

  private lay(): void {
    if (!this.team) return;
    let frame = this.frame;
    const byId = new Map<string, Item>();
    for (const [id, { item }] of this.rows) byId.set(id, item);
    // Where each list ends, for as long as one act after the other goes there.
    const ends = new Map<string, string>();
    for (const sent of this.sent) {
      const { act, id, at, done } = sent;
      if (done !== undefined) continue;
      if (act.do !== "move" || act.place !== "bottom") ends.clear();
      if (act.do === "add") {
        const item = added(act, id!, { ...frame, byId }, at, sent.place!);
        byId.set(item.id, item);
        if (item.kind) frame = { ...frame, roadmap: [...frame.roadmap, item.id] };
        continue;
      }
      const item = id ? byId.get(this.now(id)) : undefined;
      if (item) {
        const now = withIds(act, this.now);
        const next = after(item, now, { ...frame, byId, you: this.team?.you }, this.now(saidOf(sent.act_id)), at);
        // Made anew each time: the places beside it are others once the server has answered for those.
        if (now.do === "move") sent.place = placeFor(now, { byId }, sent.act_id, ends) ?? sent.place;
        if (sent.place !== undefined) next.place = this.now(sent.place);
        if (at > next.updated_at) next.updated_at = at;
        delete next.as_it_came;
        byId.set(item.id, next);
        if (item.kind && hasEnded(item) !== hasEnded(next)) {
          const others = frame.roadmap.filter((other) => other !== item.id);
          frame = { ...frame, roadmap: hasEnded(next) ? others : [...others, item.id] };
        }
      } else frame = frameAfter(frame, withIds(act, this.now));
      // Nobody is asked a question that was answered or withdrawn here.
      if (frame.asked && (act.do === "answer-decision" || act.do === "withdraw-decision")) {
        const [place, version] = [placeOf(this.now(act.id)), this.now(act.version)];
        frame = { ...frame, asked: frame.asked.filter((one) => one.in !== place || one.version !== version) };
      }
    }
    // How a roadmap item stands is how the work under it does. The answer to an act has its own item alone, and the others come
    // with what changed.
    const goals = new Set(this.sent.filter(({ act }) => isOfAll(act)).map(({ id }) => this.now(id!)));
    for (const item of goals.size > 0 ? byId.values() : []) {
      if (item.kind || !item.roadmap || !goals.has(item.roadmap)) continue;
      const stands = standsOf({ ...frame, byId }, item);
      if (stands !== item.stands) byId.set(item.id, { ...item, stands });
    }
    const items = [...byId.values()].sort((a, b) => (a.number || Infinity) - (b.number || Infinity));
    const unsent = this.sent.filter(({ done }) => done === undefined).length;
    const pages = new Map<string, Project>();
    for (const [id] of this.projects.entries()) {
      const { one, at } = this.steady(this.projects, id)!;
      pages.set(id, this.pageLaid(id, this.withDropped(id, one), at, byId));
    }
    this.shown = { team_ref: this.team_ref, ...this.team, ...frame, byId, items, pages, sayings: this.sessions.say, gone: this.gone, unsent };
  }

  /** What was read of one, as it was before anything that would then be there twice. */
  private steady<One>(reader: Reader<One>, id: string): Read<One> | undefined {
    const had = reader.get(id);
    const before = this.before.get(id) as Read<One> | undefined;
    const isOf = ({ page, id: on }: Sent) => (reader === (this.projects as unknown) ? page === id : on !== undefined && this.now(on) === id);
    if (had && before && this.sent.some((sent) => isTwice(sent) && isOf(sent))) return before;
    if (had) this.before.set(id, had);
    else this.before.delete(id);
    return had;
  }

  /** A project's page has no release that was dropped, and what was said for one still names it: the board's rows know them. */
  private withDropped(id: string, of: Project): Project {
    const rows = this.frame.projects?.find((row) => row.id === id)?.releases ?? [];
    const gone = rows.filter((row) => row.dropped && !of.releases.some((one) => one.id === row.id));
    if (gone.length === 0) return of;
    const names = JSON.stringify(gone);
    const had = this.named_.get(of);
    if (had?.names === names) return had.project;
    const project = { ...of, releases: [...of.releases, ...gone] };
    this.named_.set(of, { names, project });
    return project;
  }

  private pageLaid(id: string, of: Project, at: number, byId: Seen["byId"]): Project {
    const over = this.sent.filter(({ page, done = Infinity }) => page === id && done > at);
    if (over.length === 0) return of;
    const key = over.map((sent) => `${sent.act_id} ${this.madeBy(sent)}`).join();
    const had = this.laidOn.get(id);
    if (had?.of === of && had.sent === key) return had.project;
    let project = of;
    const you = this.frame.people.find((person) => person.id === this.team?.you);
    // An answer that is taken back before the page has it from the server is as if it had never been given.
    const versionOf = ({ act_id }: Sent) => this.now(saidOf(act_id));
    const gone = new Set(over.flatMap(({ act }) => (act.do === "take-back-mark" ? this.now(act.version) : [])));
    const made = over.map(versionOf).filter((version) => gone.has(version));
    for (const sent of over) {
      if (gone.has(versionOf(sent)) || (sent.act.do === "take-back-mark" && made.includes(this.now(sent.act.version)))) continue;
      const now = withIds(sent.act, this.now);
      project = projectAfter(project, now, { people: this.frame.people, at: sent.at, by: you?.name ?? "", by_id: you?.id, version: isDeciding(now) ? this.now(saidOf(sent.act_id)) : saidOf(sent.act_id), id: this.madeBy(sent), item: "id" in now ? byId.get(now.id) : undefined });
    }
    this.laidOn.set(id, { of, sent: key, project });
    return project;
  }

  /** The requirement that an act makes: one that is added, or one in another's place. */
  private madeBy({ act, act_id, id, page }: Sent): string | undefined {
    if (act.do === "edit") return act.demand && page ? this.now(ofRequirement(page, `new-${act_id}`)) : undefined;
    return id && this.now(id);
  }
  /** What the page knows a requirement by: the name this tab gave it, though the server has given it an id since. */
  keyOf = (id: string): string => this.firstNamed.get(id) ?? id;

  /** The id a work item has at the server, for one that this tab named itself; and so for a place it made. */
  now = (id: string): string => this.named.get(id) ?? this.named.get(markIn(id) ?? id) ?? id;

  /** The work items that somebody chose on the board, to do one thing to all of them. */
  readonly choice = new Choice(this.now);

  // One work item whole

  /** Reads a work item or a project, and reads it again whenever it changes, until the page says it is closed. */
  opened(id: string): () => void {
    const { project } = onProject(id) ?? {};
    return project ? this.projects.opened(project) : this.items.opened(id);
  }

  /** Looks whether files of a work item that is open have arrived: the board does not change when they do. */
  looksForFiles = (id: string): void => this.items.again(id);

  /** Reads one that somebody is about to open. */
  ahead(id: string): void {
    const { project } = onProject(id) ?? {};
    if (project) this.projects.ahead(project);
    else this.items.ahead(id);
  }

  /** Whether the board says that it has no such thing. */
  isMissing(id: string): boolean {
    const { project, requirement } = onProject(id) ?? {};
    if (!project) return this.items.missing.has(id);
    return this.projects.missing.has(project) || (!!requirement && !!this.shown?.pages.has(project) && !requirementOf(this.shown.pages, id));
  }

  /** Whether the board has such a thing, as far as this tab has read it. */
  isThere(asked: string): boolean {
    const id = this.now(asked);
    const { project, requirement } = onProject(id) ?? {};
    if (!project) return !!this.shown?.byId.has(id);
    return requirement ? !!requirementOf(this.shown?.pages, id) : !!this.shown?.pages.has(project);
  }

  /** Whether it is a requirement that is said to be true: an edit then has to say whether it still asks for the same. */
  isHeld(id: string): boolean {
    const reads = requirementOf(this.shown?.pages, this.now(id))?.one.reads;
    return reads === "holds" || reads === "in_part";
  }

  /** A text of a work item, a project or a requirement as the page has it; nothing while it is not read. */
  textOf(asked: string, field: (typeof TEXTS)[number]): string | undefined {
    const id = this.now(asked);
    const { project: on, requirement } = onProject(id) ?? {};
    if (!on) {
      if (field === "title") return this.shown?.byId.get(id)?.title;
      const whole = this.whole(id);
      return whole && (whole.description ?? "");
    }
    const project = this.shown?.pages.get(on);
    if (!requirement) return project && (field === "title" ? project.name : ((field === "description" ? project.text : project.out_of_scope)?.text ?? ""));
    const one = requirementOf(this.shown?.pages, id)?.one;
    return one && (field === "title" ? one.title : one.text).text;
  }

  /** Reads what changed for a project since a day of UTC, as `opened` does. */
  openedSince(project: string, day: string): () => void {
    return this.since.opened(`${project} ${day}`);
  }
  changedSince = (project: string, day: string): ProjectSinceAnswer | undefined => this.since.get(`${project} ${day}`)?.one;

  /** Reads what was written on work items on a day, as `opened` does. */
  openedDay({ from, until }: Day): () => void {
    return this.days.opened(`${from.toISOString()} ${until.toISOString()}`);
  }
  writtenOn = ({ from, until }: Day): WrittenAnswer | undefined => this.days.get(`${from.toISOString()} ${until.toISOString()}`)?.one;

  /** Reads the notes of a release, as `opened` does. */
  openedNotes(release: string): () => void {
    return this.notes.opened(release);
  }
  notesOf = (release: string): ProjectText | undefined => this.notes.get(release)?.one;

  /** Reads a requirement with what was said of it, as `opened` does. */
  openedWhole(id: string): () => void {
    return bareId(id).startsWith("new-") ? () => {} : this.requirements.opened(id);
  }

  wholeRequirement(id: string): RequirementWhole | undefined {
    const had = this.steady(this.requirements, id);
    if (!had) return undefined;
    const over = this.sent.filter(({ act, id: on, done = Infinity }) => (act.do === "comment-requirement" || isDeciding(act)) && this.now(on!) === id && done > had.at);
    const key = over.map(({ act_id }) => act_id).join();
    const laid = this.laidIn.get(id);
    if (laid && laid.of === had.one && laid.sent === key) return laid.whole;
    const you = this.frame.people.find((person) => person.id === this.team?.you);
    let { comments } = had.one;
    for (const sent of over) {
      const { act, at } = sent;
      if (act.do === "comment-requirement") comments = [...comments, { at, text: act.text, ...(you ? { by: you.name, by_id: you.id } : {}) }];
      else comments = this.decided(comments, sent);
    }
    const whole = { ...had.one, comments };
    this.laidIn.set(id, { of: had.one, sent: key, whole });
    return whole;
  }

  /** The comments with what an act wrote of a decision; as they are, for any other act. */
  private decided(comments: Comment[], { act, act_id, at }: Sent): Comment[] {
    const now = withIds(act, this.now);
    if (!isDeciding(now)) return comments;
    const you = this.frame.people.find((person) => person.id === this.team?.you);
    return decidedOn(comments, now, { at, you, people: this.frame.people, place: placeOf(now.id), version: this.now(saidOf(act_id)) });
  }

  whole(id: string): ItemWhole | undefined {
    const had = this.steady(this.items, id);
    if (!had) return undefined;
    const over = this.sent.filter((sent) => sent.id && this.now(sent.id) === id && (sent.done ?? Infinity) > had.at);
    const key = over.map(({ act_id }) => act_id).join();
    const laid = this.laid.get(id);
    if (laid && laid.of === had.one && laid.sent === key) return laid.whole;
    let whole = had.one;
    for (const sent of over) {
      const { at } = sent;
      const act = isDeciding(sent.act) ? withIds(sent.act, this.now) : sent.act;
      const { list, state } = whole;
      whole = after(whole, act, { ...this.frame, byId: this.shown?.byId ?? new Map(), you: this.team?.you }, this.now(saidOf(sent.act_id)), at);
      if (whole.list !== list || whole.state !== state) whole = { ...whole, in_progress_since: at };
      if (isDeciding(act)) whole = { ...whole, comments: this.decided(whole.comments, sent) };
      if (act.do === "comment") {
        const you = this.frame.people.find((person) => person.id === this.team?.you);
        const comment: Comment = { at, text: act.text, ...(you ? { by: you.name, by_id: you.id } : {}) };
        const whom = this.frame.people.find((person) => person.id === act.for);
        if (whom) Object.assign(comment, { for: whom.name, for_id: whom.id });
        whole = { ...whole, comments: [...answeredBy(whole.comments, act.answers), comment] };
      }
    }
    this.laid.set(id, { of: had.one, sent: key, whole });
    return whole;
  }

  /** Whether it is what the server answered, with nothing laid over it that is on its way. */
  isAsRead = (whole: ItemWhole): boolean => this.items.get(whole.id)?.one === whole;

  // Acts

  /** Does an act: it is on the page at once, and at the server as soon as that answers. */
  /** Hands back what the act is on, which for something new is the name that this tab gave it. */
  act(act: Act, how: How = {}): string | undefined {
    if (!this.shown) return undefined;
    if (act.do === "comment") {
      // What they had before them when they wrote it, which can be long before the server hears of it.
      const answers = answersOf(this.whole(this.now(act.id))?.comments ?? [], this.team?.you);
      if (answers.length > 0) act = { ...act, answers };
    }
    if (act.do === "answer-decision" || act.do === "withdraw-decision") this.back.delete(this.now(act.version));
    const sent = this.toSend(act, how);
    const { id } = sent;
    const before = this.shown;
    sent.saw = this.doubtsOf(act, before);
    const { edit, batch } = how;
    const undoes = how.undoes !== undefined;
    const name = edit ?? batch;
    const first = name === undefined ? undefined : this.editOf(name);
    if (first && "sent" in first) {
      first.more.push(sent);
      // It is told of again, and what was told of last is what is put back first.
      if (batch !== undefined) this.undoable = [...this.undoable.filter((one) => one !== first), first];
    }
    else if (first) this.undoable = this.undoable.map((one) => (one === first ? { sent, before, more: [], told: true } : one));
    else if (!undoes) this.undoable = [...this.undoable.slice(1 - UNDOABLE), { sent, before, more: [] }];
    this.sent.push(sent);
    this.changed(id);
    if (edit === undefined && !how.together) {
      const { view } = how;
      const among = view && act.do === "move" ? columns(this.shown, view).find(({ list }) => list.key === act.list)?.items : undefined;
      const whole = batch !== undefined && first && "sent" in first ? asOne([first.sent, ...first.more].map(({ act }) => act)) : (how.as ?? act);
      const is = said(withIds(whole, this.now), before, this.shown, { among, moved: how.moved && this.now(how.moved), project: how.project });
      const text = how.also ? sentences([is, how.also]) : is;
      // Nobody had said how it ended, and nothing says so again.
      const isFinal = FINAL.has(act.do) || (act.do === "edit" && !!settledBy(act)) || (act.do === "state" && before.byId.get(this.now(act.id))?.state === "ended");
      const notice: Notice = { kind: "done", text: undoes && act.do !== "files" && act.do !== "take-back-mark" && act.do !== "take-back-decision" && act.do !== "withdraw-decision" ? `Put back: ${text}` : text, undo: undoes || isFinal ? undefined : (batch ?? sent.act_id), id: id ?? how.moved, act, back: undoes, ...(how.stays && { several: "" }) };
      if (batch !== undefined) this.ofBatch = { batch, notice };
      this.tell(notice);
    }
    void this.send();
    return id;
  }

  private toSend(act: Act, how: How): Sent {
    const act_id = crypto.randomUUID();
    const id = act.do === "add" ? `new-${act_id}` : act.do === "add-requirement" ? ofRequirement(bareId(act.project), `new-${act_id}`) : idOf(act);
    const place = act.do === "add" ? placeOfNew(++this.made, act_id) : undefined;
    return { act_id, act, id, at: new Date().toISOString(), since: Date.now(), place, how, page: pageOf(act) };
  }

  /**
   * Does one thing to several work items, each by an act of its own. All of them are on the page at once, are told of in one message
   * and are put back by one undo. `page`: where it was done.
   */
  actOnAll(deed: Deed, ids: string[], page?: string): void {
    const before = this.shown;
    if (!before) return;
    const { acts, out } = actsOf(deed, ids.flatMap((id) => before.byId.get(this.now(id)) ?? []), before);
    if (acts.length === 0) return this.tell({ kind: "done", several: "", text: sentences(["Nothing was changed", ...out]) });
    this.choice.letGo();
    const is = doneTo(deed, before);
    this.doTogether(acts, before, {
      page,
      done: (count, all) => sentences([`${manyItems(count)} ${is}`, ...(all ? staysOff(deed, all, this.shown!) : []), ...out]),
      not: (count) => `${count === acts.length ? manyItems(count) : `${count} of ${acts.length}`} ${count === 1 ? "was" : "were"} not ${is}`,
      refused: (ids) => this.choice.again(ids),
    });
  }

  /** Gives one answer to several requirements, as `actOnAll` does one thing to several work items. `done` says it of so many of them. */
  answerAll(acts: (ActOn<"mark-requirement"> | ActOn<"same-requirement">)[], done: (count: number) => string, page?: string): void {
    const before = this.shown;
    if (!before || acts.length === 0) return;
    const named = (ids: string[]) => listed(ids.map((id) => { const one = requirementOf(before.pages, id)?.one; return one ? labelOf(one) : "a requirement"; }));
    const not = (count: number, ids: string[]) => `${count <= 3 ? named(ids) : count === acts.length ? `${count} requirements` : `${count} of ${acts.length}`} ${count === 1 ? "was" : "were"} not answered`;
    this.doTogether(acts, before, { page, done, not });
  }

  /** `done` says what was done to so many, with their ids when it is all of them; `not` that so many were refused, which `refused` hears of. */
  private doTogether(acts: Act[], before: Shown, { page, done, not, refused: hears }: { page: string | undefined; done(count: number, all?: string[]): string; not(count: number, ids: string[]): string; refused?(ids: string[]): void }): void {
    const several = crypto.randomUUID();
    const heard = heardAsOne(acts.length, (refused) => {
      deedOf.refused = refused.flatMap(({ id }) => id ?? []);
      // Who took it back before it was refused has what they want.
      if (deedOf.isBack) return;
      const left = acts.length - refused.length;
      if (left > 0) this.tell({ kind: "done", several: "", corrects: true, text: done(left), undo: several });
      else this.undoable = this.undoable.filter((one) => nameOf(one) !== several);
      const { code, reason } = refused[0]!;
      const isNone = left === 0 && { corrects: true, undo: several };
      this.tell({ kind: "refused", several: not(refused.length, deedOf.refused), text: reasonsOf(refused), page, code, reason, ...isNone });
      hears?.(deedOf.refused);
    });
    const all = acts.map((act) => this.toSend(act, { page, isOfSeveral: true, heard }));
    for (const sent of all) sent.saw = this.doubtsOf(sent.act, before);
    const deedOf: Several = { several, all, before, refused: [] };
    this.undoable = [...this.undoable.slice(1 - UNDOABLE), deedOf];
    this.sent.push(...all);
    this.changed(...all.map(({ id }) => id));
    this.tell({ kind: "done", several: "", text: done(acts.length, all.map(({ id }) => id!)), undo: several });
    void this.send();
  }

  /** What a page that moves nothing by itself names of the doubts, by requirement: one that came since is not on it yet. */
  named_doubts: ReadonlyMap<string, Cause[]> | undefined;

  /** What has a requirement in doubt on the page, when the act is an answer to that. */
  private doubtsOf(act: Act, { pages }: Seen): Cause[] | undefined {
    return act.do === "same-requirement" || act.do === "mark-requirement" ? (this.named_doubts?.get(act.id) ?? requirementOf(pages, act.id)?.one.doubt?.after ?? []) : undefined;
  }

  /** Puts back what a deed on several did, of each that nobody has had to do with since. */
  private undoAll(deed: Several): void {
    const { all, before } = deed;
    deed.isBack = true;
    const byId = new Map(before.byId);
    for (const { id, was } of all) {
      const had = was ?? byId.get(id!) ?? byId.get(this.now(id!));
      if (had) byId.set(this.now(id!), had);
    }
    const back: Sent[] = [];
    const not = new Map<string, number>();
    let [count, but] = [0, 0];
    let heard: How["heard"];
    // The last one first, as somebody would who put them back one by one.
    for (const { act, act_id, id, done } of all.toReversed()) {
      const version = this.now(saidOf(act_id));
      // The board had it so already, and there is no answer of theirs.
      const isNothing = done !== undefined && version === saidOf(act_id) && (act.do === "mark-requirement" || act.do === "same-requirement");
      const made = isNothing ? { not: NOTHING_SAID } : undo(withIds(act, this.now), { ...before, byId }, this.shown!, this.now(id!), version);
      if ("not" in made) not.set(made.not, (not.get(made.not) ?? 0) + 1);
      else {
        count++;
        if (made.but) but++;
        back.push(...made.acts.map((one) => this.toSend(one, { undoes: act_id, isOfSeveral: true, heard: (refusal) => heard!(refusal) })));
      }
    }
    const text = [
      sentences([count > 0 ? `${count} put back` : "Nothing was put back", ...(but > 0 ? [`${but} of them ${but === 1 ? "is" : "are"} no longer to go out in the releases to come, because what is put off goes out in none`] : [])]),
      ...[...not].map(([why, some]) => {
        const [stays, were] = some === 1 ? ["stays as it is", "was"] : ["stay as they are", "were"];
        return why === SINCE ? `${some} ${were} changed since, and ${stays}.` : `${some} ${stays}. ${why}`;
      }),
    ].join(" ");
    if (back.length === 0) return this.tell({ kind: "not undone", text });
    heard = heardAsOne(back.length, (all) => {
      // What was never done needs no putting back.
      const refused = all.filter(({ id }) => id === undefined || !deed.refused.includes(id));
      if (refused.length === 0) return;
      const ids = new Set(refused.map(({ id }) => id)).size;
      const { code, reason } = refused[0]!;
      this.tell({ kind: "not undone", several: "", text: `${ids} of ${count} could not be put back. ${reasonsOf(refused)}`, code, reason });
    });
    this.sent.push(...back);
    this.changed(...back.map(({ id }) => id));
    this.tell({ kind: "done", several: "", text, back: true });
    void this.send();
  }

  /**
   * What somebody wrote and the server has not answered, with what stands on such a text: what puts it back, which is kept until it
   * is answered itself, and an answer that such a one says was wrong.
   */
  private kept(): Sent[] {
    const kept = new Set(this.sent.filter((one) => one.done === undefined && !one.how.edit && putsBack(one) === undefined && isOfWords(one.act)));
    const byId = new Map(this.sent.map((one) => [one.act_id, one]));
    for (const { act } of [...kept]) {
      const wrong = act.do === "mark-requirement" && act.corrects ? byId.get(actOf(act.corrects) ?? "") : undefined;
      if (wrong && wrong.done === undefined) kept.add(wrong);
    }
    for (const one of this.sent) {
      const back = putsBack(one);
      if (back === undefined || one.done !== undefined) continue;
      const of = byId.get(back);
      if (one.how.isOfText || (of && (kept.has(of) || (of.done !== undefined && isOfWords(of.act))))) kept.add(one);
      // A text that keeps itself is no draft any more once it is put back. Its write goes to the next page with what puts it back.
      const write = this.writeUndoneBy(one);
      if (write) kept.add(write);
    }
    return this.sent.filter((one) => kept.has(one));
  }

  /** The write that is still on its way, of the edit that an undo puts back. An edit can have others, which were answered. */
  private writeUndoneBy = ({ how: { undoesEdit } }: Sent): Sent | undefined =>
    undoesEdit === undefined ? undefined : this.sent.find((one) => one.done === undefined && one.how.edit === undoesEdit);

  /** The same, for the page after this one, which sends it again. */
  waiting(): KeptAct[] {
    return this.kept().map((one) => {
      const undoes = this.writeUndoneBy(one)?.act_id ?? putsBack(one);
      return { team_ref: this.team_ref, act_id: one.act_id, act: withIds(one.act, this.now), at: one.first ?? one.since, ...(undoes !== undefined && { undoes }), ...(one.how.draft !== undefined && { draft: one.how.draft }) };
    });
  }

  /** Sends what a page that is gone had sent and heard nothing of. The server knows an act by its id, and does it once. */
  resume(acts: KeptAct[]): void {
    for (const { act_id, act, at, undoes, draft } of acts) {
      if (this.sent.some((one) => one.act_id === act_id)) continue;
      const id = act.do === "add" ? `new-${act_id}` : act.do === "add-requirement" ? ofRequirement(bareId(act.project), `new-${act_id}`) : idOf(act);
      const place = act.do === "add" ? placeOfNew(++this.made, act_id) : undefined;
      this.sent.push({ act_id, act, id, at: new Date().toISOString(), since: Date.now(), first: at, place, how: undoes === undefined ? { draft } : { undoes, isOfText: true }, page: pageOf(act) });
    }
    this.changed();
    void this.send();
  }

  private editOf = (edit: string): Undoable | Waiting | Own | undefined => this.undoable.find((one): one is Undoable | Waiting | Own => !("several" in one) && nameOf(one) === edit);

  /** Tells of an edit that is over and that nothing was written of yet. It can be put back like any other. */
  waitsWith(edit: string, act: ActOn<"edit">, drop: () => void): void {
    if (this.editOf(edit) || !this.shown) return;
    this.undoable = [...this.undoable.slice(1 - UNDOABLE), { edit, act, drop }];
    this.tell({ kind: "done", text: said(act, this.shown, this.shown), undo: edit, id: act.id });
  }
  /** Tells of something that was done and is no act, with what puts it back. */
  did(text: string, back: string, drop: () => void): void {
    const edit = crypto.randomUUID();
    this.undoable = [...this.undoable.slice(1 - UNDOABLE), { edit, back, drop }];
    this.tell({ kind: "done", text, undo: edit });
  }
  waitsNoMore(edit: string): void {
    this.undoable = this.undoable.filter((one) => !("drop" in one) || one.edit !== edit);
  }

  /** Tells once more of what was chosen together: what followed from it was told of over it. */
  saysAgain(batch: string): void {
    const one = this.editOf(batch);
    if (!one || this.ofBatch?.batch !== batch) return;
    this.undoable = [...this.undoable.filter((other) => other !== one), one];
    this.tell(this.ofBatch.notice);
  }
  private ofBatch: { batch: string; notice: Notice } | undefined;

  /** Tells of an edit that is over, once, when it has written anything. */
  edited(edit: string): void {
    const last = this.editOf(edit);
    if (!last || !("sent" in last) || last.told || !this.shown) return;
    last.told = true;
    this.tell({ kind: "done", text: said(withIds(last.sent.act, this.now), this.shown, this.shown), undo: edit, id: last.sent.id });
  }

  /** Hears of an edit that was put back, as one act: what was written after it goes on from what is there now. */
  onUndone?: (act: ActOn<"edit">, edit: string | undefined) => void;

  /** Puts an act back, the last one that was not refused and not put back yet when none is named. */
  undo(name?: string): void {
    const last = name === undefined ? this.undoable.at(-1) : this.undoable.find((one) => nameOf(one) === name);
    if (!last || !this.shown) return this.tell({ kind: "not undone", text: "There is nothing to undo." });
    this.undoable = this.undoable.filter((one) => one !== last);
    if ("several" in last) return this.undoAll(last);
    if (!("sent" in last)) {
      last.drop();
      if ("back" in last) return this.tell({ kind: "done", text: last.back });
      const { act } = last;
      return this.tell({ kind: "done", text: `Put back: ${said(withIds(act, this.now), this.shown, this.shown)}`, id: act.id, back: true });
    }
    this.asksAgain(last.sent.act);
    const { id, was } = last.sent;
    const act = asOne([last.sent, ...last.more].map(({ act }) => act));
    let before = last.before;
    if (before.pages) {
      // One that this tab had only just added was on its project's page under the name it had here.
      const renamed = (project: Project): Project => ({ ...project, requirements: project.requirements.map((one) => ({ ...one, id: bareId(this.now(ofRequirement(project.id, one.id))) })) });
      before = { ...before, pages: new Map([...before.pages].map(([id, project]) => [id, renamed(project)])) };
    }
    if (id && !onProject(id)) {
      // One that this tab had only just added was on the page under the name it had here.
      const had = was ?? before.byId.get(id) ?? before.byId.get(this.now(id));
      if (had) before = { ...before, byId: new Map(before.byId).set(this.now(id), had) };
    }
    if (this.now(saidOf(last.sent.act_id)) === saidOf(last.sent.act_id) && last.sent.done !== undefined && (act.do === "mark-requirement" || act.do === "same-requirement")) {
      return this.tell({ kind: "not undone", text: NOTHING_SAID, id });
    }
    const back = undo(withIds(act, this.now), before, this.shown, id && this.now(id), this.now(saidOf(last.sent.act_id)));
    if ("not" in back) return this.tell({ kind: "not undone", text: back.not, id });
    const { edit, moved, project } = last.sent.how;
    for (const one of back.acts) {
      const isLast = one === back.acts.at(-1);
      // That it is open again says more than which releases it is in again.
      const how: How = { undoes: last.sent.act_id, isOfText: isOfWords(last.sent.act), undoesEdit: edit, also: back.but, ...((one.do === "releases" ? back.acts.length > 1 : one.do === "files" && !isLast) && { together: true }), ...(one.do === "files" && { as: asOne(back.acts) }), ...(moved && { moved, project }) };
      this.act(one, how);
    }
    if (act.do === "edit") this.onUndone?.(withIds(act, this.now) as ActOn<"edit">, edit);
  }

  /** Sends what waits, one after the other: an act can stand on the one before it. */
  private async send(): Promise<void> {
    if (this.sending) return;
    this.sending = true;
    let wait = 500;
    for (;;) {
      const next = this.sent.find(({ done }) => done === undefined);
      if (!next) break;
      if (next.id) next.was ??= this.rows.get(this.now(next.id))?.item;
      try {
        let act = withIds(next.act, this.now);
        if (act.do === "take-back-mark" && isSaidOf(act.version)) {
          this.refused(next, NOTHING_SAID);
          continue;
        }
        // What was wrong never came to the board, so there is nothing to say of it.
        if (act.do === "mark-requirement" && act.corrects && isSaidOf(act.corrects)) {
          const { corrects: _, ...rest } = act;
          act = rest;
        }
        // A list that the server refused to add is left out of what was done after it.
        if (act.do === "lists") {
          const known = (words: string[]) => words.filter((word) => !isKeyFor(word));
          act = { ...act, was: known(act.was), lists: known(act.lists), ...(act.drop && { drop: known(act.drop) }) };
        }
        const body = { team_ref: this.team_ref, act_id: next.act_id, act: wired(act) };
        const short = outlives(body);
        // Whether one that is sent again arrives is not known, nor one that is sent to a server that does not answer.
        next.handed = short && next.handed === undefined && !this.lost && navigator.onLine !== false;
        const answer = await ask("act", body, AbortSignal.timeout(20_000), short);
        wait = 500;
        this.answered(next, answer);
      } catch (error) {
        const failed = error instanceof Failed ? error : undefined;
        next.handed = false;
        // It is read once its person is back, and who is signed in is no longer what it was.
        if (failed?.code === "unauthenticated") this.refused(next, "You were signed out here when it was sent.", failed);
        else if (!failed?.retryable) this.refused(next, sentence(error), failed);
        else if (Date.now() - next.since > SENT_AGAIN_FOR) {
          const text = "The server did not answer for an hour, so this change is taken back. Look whether it was made before you make it again.";
          this.refused(next, text);
        } else {
          await new Promise<void>((over) => {
            this.wake = over;
            setTimeout(over, failed.wait ?? wait);
          });
          wait = Math.min(wait * 2, 15_000);
        }
      }
    }
    this.sending = false;
  }

  /** Whether an act waits here that would be gone with the page. */
  get waits(): boolean {
    return this.sent.some(({ done, handed }) => done === undefined && !handed);
  }

  /** Whether one of those is neither a text nor kept for the next page: a card that was moved. */
  get isMoving(): boolean {
    const kept = new Set(this.kept());
    return this.sent.some((one) => one.done === undefined && !one.handed && !kept.has(one) && (one.how.undoes !== undefined || !one.how.edit));
  }

  /** Sends again at once: the network is back. */
  hurry(): void {
    this.wake?.();
  }

  private answered(sent: Sent, answer: ActAnswer): void {
    sent.done = answer.position;
    if (answer.item) {
      if (sent.act.do === "add") {
        this.named.set(sent.id!, answer.item.id);
        this.onNamed?.(sent.id!, answer.item.id);
      }
      this.named.set(markOf(sent.act_id), answer.item.place);
      const told = toldOf(this.rows.get(answer.item.id)?.item, answer.item);
      this.takeRow(answer.item, answer.position);
      this.tellAgain(new Set(told), answer.position);
    }
    const made = sent.act.do === "add-requirement" || (sent.act.do === "edit" && sent.act.demand) ? this.madeBy(sent) : undefined;
    if (made && answer.requirement && answer.requirement.id !== bareId(sent.id!)) {
      const id = ofRequirement(sent.page!, answer.requirement.id);
      this.named.set(made, id);
      this.firstNamed.set(id, made);
      this.onNamed?.(made, id);
    }
    const version = answer.said ?? answer.decision;
    if (version) this.named.set(saidOf(sent.act_id), version);
    if (sent.page) this.projects.changed([sent.page], answer.position);
    sent.act = asMade(sent.act, answer);
    if (sent.act.do === "lists") {
      for (const { key, name } of answer.lists ?? []) this.named.set(keyFor(name), key);
    }
    for (const name of FRAME) if (name in answer) this.takeFrame(name, answer, answer.position);
    this.unaside();
    this.settle();
    this.changed(sent.id);
    if (answer.changed && answer.item) this.items.changed([answer.item.id], answer.position);
    sent.how.heard?.();
    this.ask(answer, sent.how);
    this.alsoAnswered(sent, answer);
    this.alsoGone(sent, answer);
  }

  /** An answer settles every doubt that the server knew. One that the page had not shown is told of: they may not have meant it for that. */
  private alsoAnswered({ id, saw }: Sent, { answered = [] }: ActAnswer): void {
    const found = saw && id ? requirementOf(this.shown?.pages, this.now(id)) : undefined;
    const project = found && this.shown?.pages.get(found.project);
    if (!saw || !project) return;
    const unseen = answered.filter((one) => !saw.some((had) => isCause(had, one)));
    if (unseen.length === 0) return;
    this.say(`Your answer on ${labelOf(found.one)} counts for this too, which the page had not shown yet: ${listed(unseen.map((one) => causeWords(project, one)))}.`, false);
  }

  /** With a mark goes what others said over it, and whoever takes it back hears whose that was. */
  private alsoGone({ id }: Sent, { gone_with = [] }: ActAnswer): void {
    const found = id ? requirementOf(this.shown?.pages, this.now(id)) : undefined;
    if (!found || gone_with.length === 0) return;
    this.say(`With the answer on ${labelOf(found.one)} goes what was said over it: ${listed(gone_with.map(({ by, by_id, at }) => `that it is still so, by ${by ? signed(this.shown ?? { people: [] }, by, by_id, called(this.shown ?? { people: [] }, by)) : "somebody"} on ${dayOf(at)}`))}.`, false);
  }

  private ask({ to_say = [], item }: ActAnswer, { isOfSeveral }: How): void {
    const asks = to_say.flatMap((asks) => {
      const { id } = asks.requirement;
      const has = (project: Project) => project.requirements.some((one) => one.id === id);
      const project = [...(this.shown?.pages.values() ?? [])].find(has)?.id ?? item?.in_project;
      return project ? [{ id: ofRequirement(project, id), asks }] : [];
    });
    if (asks.length > 0) this.tell({ kind: "to say", text: "", to_say: asks, ...(isOfSeveral && { several: "" }) });
  }

  private refused(sent: Sent, why: string, failed?: Failed): void {
    if (!this.sent.includes(sent)) return;
    this.asksAgain(sent.act);
    // What came after it and is put back goes to where the work item was before it.
    const had = sent.id && this.rows.get(this.now(sent.id));
    if (had) this.named.set(markOf(sent.act_id), had.item.place);
    // What stood on a work item that never came is refused with it.
    const isNew = sent.act.do === "add" || sent.act.do === "add-requirement";
    const isBack = (one: Sent) => (one.act.do === "take-back-mark" || one.act.do === "take-back-decision" || (one.act.do === "withdraw-decision" && one.how.undoes !== undefined)) && one.act.version === saidOf(sent.act_id);
    const gone = (one: Sent) => one === sent || (isNew && one.id === sent.id) || isBack(one);
    const others = this.sent.filter((one) => one !== sent && gone(one));
    this.sent = this.sent.filter((one) => !gone(one));
    this.undoable = this.undoable.flatMap((one) => {
      if (!("sent" in one) || !gone(one.sent)) return one;
      // Of what was chosen together the others are put back all the same.
      const [next, ...more] = one.sent.how.batch === undefined ? [] : one.more.filter((one) => !gone(one));
      return next ? { ...one, sent: next, more } : [];
    });
    for (const one of this.undoable) {
      if ("sent" in one) one.more = one.more.filter((one) => !gone(one));
      else if ("several" in one) one.all = one.all.filter((one) => !gone(one));
    }
    this.unaside();
    this.changed(sent.id);
    // An undo wrote nothing that anybody has to choose about: what somebody else has changed since is theirs.
    const undoes = sent.how.undoes !== undefined;
    const isLate = failed?.reason === "text_changed" && sent.act.do === "edit" && !undoes;
    // Whoever settles a text reads all of them once more: one against the one on the board is not what they chose from.
    const isConflict = isLate && !settledBy(sent.act as ActOn<"edit">);
    if (isLate && !isConflict) why = "Somebody wrote another one meanwhile, or settled them first. Look at them again.";
    const conflict = isConflict ? (withIds(sent.act, this.now) as ActOn<"edit">) : undefined;
    const text = undoes && !sent.how.isOfSeveral ? `This could not be put back. ${why}` : why;
    const act = undoes ? undefined : withIds(sent.act, this.now);
    const notice: Notice = { kind: undoes ? "not undone" : "refused", text, conflict, act, page: sent.how.page, draft: sent.how.draft, code: failed?.code, reason: failed?.reason, id: sent.id && this.now(sent.id) };
    if (!sent.how.heard?.(notice)) this.tell(notice);
    for (const one of others) {
      const { act, how, id } = one;
      // With its id, what puts back an answer that was refused is known as one that has nothing to put back.
      if (how.isOfSeveral) how.heard?.({ kind: "refused", text: "It was not added.", ...(isBack(one) && { id: id && this.now(id) }) });
      // The text of an edit that keeps itself is its draft's until it is on the board, and is told of with that.
      const isText = act.do === "comment" || act.do === "comment-requirement" || act.do === "add-decision" || (act.do === "mark-requirement" && !!act.does) || (act.do === "edit" && !how.heard);
      if (isText) this.tell({ kind: "refused", text: `Its ${sent.act.do === "add" ? "work item" : "requirement"} was not added.`, act });
    }
  }

  private unaside(): void {
    if (this.sent.some(({ act, done }) => act.do === "add" && done === undefined)) return;
    for (const { item, at } of this.aside) this.takeRow(item, at);
    this.aside = [];
  }

  /** Lets go of every act: the person signs out, and nothing of theirs stays on the page. */
  drop(): void {
    this.sent = [];
    this.undoable = [];
    this.choice.letGo();
    this.unaside();
    this.changed();
    this.hurry();
  }

  /** The questions whose answer or withdrawal this person undid, or the server refused: that they ask again is no news to them. */
  private back = new Set<string>();
  isBack = (question: string): boolean => this.back.has(question);
  private asksAgain(act: Act): void {
    if (act.do === "answer-decision" || act.do === "withdraw-decision") this.back.add(this.now(act.version));
  }

  /** Whether something of this tab's is on its way for a work item, or one kind of act. */
  isSending(id: string, what?: Act["do"]): boolean {
    return this.sent.some((sent) => sent.done === undefined && (!what || sent.act.do === what) && sent.id !== undefined && this.now(sent.id) === id);
  }

  /** Lets go of the acts that everything on the page has by now. */
  private settle(): void {
    this.sent = this.sent.filter(({ act, id, page, done }) => {
      if (done === undefined) return true;
      // The work under a roadmap item stands otherwise too, and that comes with what changed and not with the answer.
      if (id && isOfAll(act) && this.rows.get(this.now(id))?.item.kind && this.position < done) return true;
      // One that is being read for the first time may be answered as it was before the act.
      const isBehind = <One>(reader: Reader<One>, id: string) => (this.steady(reader, id)?.at ?? (reader.isReading(id) ? -1 : Infinity)) < done;
      if (page && isBehind(this.projects, page)) return true;
      if (id && onProject(id)?.requirement && isBehind(this.requirements, this.now(id))) return true;
      return !!id && !onProject(id) && isBehind(this.items, this.now(id));
    });
  }
}

/** Whether somebody typed what is in it, and would have to again. A title and a description that keep themselves are drafts until they are answered. */
const isOfWords = (act: Act): boolean =>
  ["add", "edit", "add-project", "add-requirement", "comment", "comment-project", "comment-requirement", "add-decision", "withdraw-decision"].includes(act.do) || (act.do === "mark-requirement" && !!(act.does || act.does_not)) ||
  (act.do === "answer-decision" && !!(act.answer || act.options?.some(({ why }) => why)));

/** The act that this one puts back: by an undo, or by taking back an answer that has no version yet. */
const putsBack = ({ act, how }: Sent): string | undefined => how.undoes ?? (act.do === "take-back-mark" || act.do === "take-back-decision" ? actOf(act.version) : undefined);

/** Whether an act on a roadmap item says how the work under it stands too. */
const isOfAll = ({ do: is }: Act): boolean => is === "state" || is === "move";

/** The name by which something is put back. */
const nameOf = (one: Undoable | Several | Waiting | Own): string => ("several" in one ? one.several : "sent" in one ? (one.sent.how.edit ?? one.sent.how.batch ?? one.sent.act_id) : one.edit);

/** Has several acts heard of as one: once each is answered, `over` hears of those that were refused, if any were. */
function heardAsOne(count: number, over: (refused: Notice[]) => void): NonNullable<How["heard"]> {
  const refused: Notice[] = [];
  let left = count;
  return (refusal) => {
    if (refusal) refused.push(refusal);
    if (--left === 0 && refused.length > 0) over(refused);
    return true;
  };
}
const distinct = (all: string[]): string[] => [...new Set(all)];
const reasonsOf = (refused: Notice[]): string => distinct(refused.map(({ text }) => text)).join(" ");

/** What the acts of one edit did, as one act: from what was there before the first to what the last one wrote. Files that were chosen together are added as one. */
function asOne(acts: Act[]): Act {
  const [first, last] = [acts[0]!, acts.at(-1)!];
  if (first.do === "files") {
    const all = acts.flatMap((act) => (act.do === "files" ? act : []));
    return { do: "files", id: first.id, add: all.flatMap(({ add = [] }) => add), remove: all.flatMap(({ remove = [] }) => remove), back: all.flatMap(({ back = [] }) => back) };
  }
  if (first === last || first.do !== "edit" || last.do !== "edit") return first;
  const text = (field: (typeof TEXTS)[number]) => {
    const [from, to] = [first[field], last[field]];
    return from && to ? { [field]: { was: from.was, is: to.is } } : {};
  };
  return Object.assign({ ...first }, ...TEXTS.map(text));
}

/** The act with its words as the board has them: an undo is held against what the server made of them, not what was typed. */
function asMade(act: Act, { item, lists, requirement, projects }: ActAnswer): Act {
  const renamed = act.do === "edit" && act.title && !requirement ? projects?.find(({ id }) => id === onProject(act.id)?.project) : undefined;
  if (act.do === "edit" && act.title && renamed) return { ...act, title: { ...act.title, is: renamed.name } };
  if (act.do === "edit" && act.title && requirement) return { ...act, title: { ...act.title, is: requirement.title.text } };
  if (act.do === "edit" && act.title && item) return { ...act, title: { ...act.title, is: item.title } };
  if (act.do === "move" && item) return { ...act, place: { back: item.place } };
  if (act.do === "waits" && item) return { ...act, on: item.waits_on ?? [] };
  if (act.do === "rename-list") return { ...act, name: lists?.find(({ key }) => key === act.list)?.name ?? act.name };
  if (act.do === "lists" && lists) return { ...act, lists: lists.map(({ key }) => key) };
  return act;
}

export type { List };
