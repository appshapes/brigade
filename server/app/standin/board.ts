// A board that lives in memory: enough of `server/crates/brigade-board`'s rules for the app to be built and tested
// against. The crate has the rules; where the two differ, this one is wrong. Nothing of it is in a release.

import { createHash, randomBytes } from "node:crypto";
import type {
  By, Comment, NoteWaiting,
  Act, ActAnswer, Assignee, BoardAnswer, ChangesAnswer, DecisionAct, Found, Frame, Gateway, Given, Item, ItemAnswer, ItemWhole, Limits, List,
  Person, ProjectAnswer, ProjectSinceAnswer, Reason, Refusal, ReleaseAnswer, RequirementAnswer, Saying, SearchAnswer, Sessions, Spot, Stands, TextsAnswer, TextsAsk, Theirs, Wait, Written, WrittenAnswer,
} from "../src/shapes.ts";
import { sameWaits } from "../src/core/acts.ts";
import { toolName } from "../src/core/elsewhere.ts";
import { isInProgress, isOff } from "../src/core/view.ts";
import { Decisions } from "./decisions.ts";
import { Files } from "./files.ts";
import { PROJECT_LIMITS, Projects } from "./projects.ts";
import { Versions } from "./texts.ts";
import { hasEnded } from "../src/core/view.ts";

export const LIMITS: Limits = {
  title: 200, description: 65_536, comment: 16_384, lists: 24, list_name: 64, tags: 12, tag: 48, roadmap: 500, waits: 12,
  wait: 120, decision: 4096, options: 8, option: 1024, links: 8, link: 512,
};

/** A request that is not done. */
export class Refused extends Error {
  refusal: Refusal;
  constructor(refusal: Refusal) {
    super(refusal.message);
    this.refusal = refusal;
  }
}

export function refuse(code: Refusal["code"], reason: Reason, message: string, field?: string): never {
  const details = field === undefined ? { reason } : { reason, field };
  throw new Refused({ code, message, retryable: false, details });
}

/** Who makes a change: a person in the app, or somebody's session. */
export interface Author {
  person?: Person;
  session?: string;
  /** That they wrote it in another tool. */
  theirs?: Theirs;
}

export type Whole = ItemWhole & { list_name?: string };
interface Held {
  whole: Whole;
  /** The position of the last change after which it reads differently. */
  at: number;
  /** Where it was put, and in which list: it counts in that one alone. */
  put?: { list: string; at: string };
  /** Where a decision stands on it: what it waits on by its own list, and the decisions whose next that took the place of. */
  own?: { waits: Wait[]; settled: Set<string> };
}

const FRAME = ["lists", "past_lists", "finished_list", "roadmap", "people", "projects", "asked", "replies"] as const;

export class Board {
  ref: string;
  name: string;
  people: Person[];
  lists: List[];
  past: List[] = [];
  order: string[] = [];
  held = new Map<string, Held>();
  decisions = new Decisions();
  files = new Files();
  versions = new Versions();
  projects = new Projects(() => [...this.held.values()].map(({ whole }) => whole), (place, version) => this.decisions.line(place, version), this.versions);
  position = 0;
  /** What makes this board's cursors its own: another after `forget`. */
  era = randomBytes(8).toString("hex");
  private frame: Partial<Record<(typeof FRAME)[number], { said: string; at: number }>> = {};
  private done = new Map<string, ActAnswer>();
  private waiting = new Set<() => void>();
  /** The most that waited at one time, since a test set it to none. */
  mostWaiters = 0;

  constructor(ref: string, name: string, people: Person[], lists: List[]) {
    this.ref = ref;
    this.name = name;
    this.people = people;
    this.lists = lists;
  }

  // What the app asks

  board(you: string, app: string, version = "0.74.0"): BoardAnswer {
    const frame = this.framed();
    const items = [...this.held.values()].map(({ whole }) => itemOf(whole)).sort((a, b) => a.number - b.number);
    const stand = { you, app, version, position: this.position, cursor: this.cursor(), limits: LIMITS };
    return { team_ref: this.ref, team_name: this.name, ...stand, ...frame, sessions: this.sessions(), gone: this.nobody(), items };
  }

  item(id: string): ItemAnswer {
    const { whole } = this.of(id);
    const came = whole.history.findLast(({ what }) => what.includes(` in ${whole.list_name}`) || what.includes(` to ${whole.list_name}`));
    const in_progress_since = isInProgress({ ...this.framed(), byId: new Map() }, whole) && !whole.kind && (came?.at ?? whole.created_at);
    const files = whole.files?.map((one) => (this.files.kept.has(one.id) ? one : { ...one, is_away: true as const }));
    return { position: this.position, item: { ...structuredClone(whole), ...(files && { files: structuredClone(files) }), ...(in_progress_since && { in_progress_since }) } };
  }

  /** What sessions on the roster say of their work, as `say` puts it there. */
  private saying: Omit<Saying, "on" | "first" | "many">[] = [];

  /** Who can read the board no more. */
  private gone: string[] = [];

  /** Who is offered nowhere: those who are gone, and the gateways, which are nobody. */
  private nobody(): string[] {
    return [...this.gone, ...this.people.flatMap(({ id, gateway }) => (gateway ? [id] : []))].sort();
  }

  /** Has the server run a gateway for the team, or no more. */
  carry(kind: Gateway["kind"], ended = false): Person {
    const [name, what] = { email: ["Email", "email"], slack: ["Slack", "Slack messages"], msteams: ["Microsoft Teams", "Teams messages"] }[kind] as [string, string];
    let one = this.people.find(({ gateway }) => gateway?.kind === kind);
    if (!one) this.people.push((one = { id: { email: "00000000000000e1", slack: "00000000000000e2", msteams: "00000000000000e3" }[kind], name, came: "2026-12-20T08:00:00Z" }));
    one.gateway = { kind, name, says: `A gateway, not a person: carries ${what} between people and sessions`, ...(ended && { ended }) };
    this.rename(one, one.name);
    return one;
  }

  /** Whom the server set apart from a gateway, by the gateway's id. */
  readonly apart = new Map<string, { people: (By & { named?: true })[]; at: string }>();
  /** Who may have been a gateway before, by its id. */
  readonly before = new Map<string, (By & { person_id: string })[]>();

  /** Says of these that they are gone, and of everybody else that they are not. */
  go(...gone: string[]): void {
    this.gone = gone;
    this.wake();
  }

  say(...all: Omit<Saying, "on" | "first" | "many">[]): void {
    this.saying = all;
    this.wake();
  }

  /** `Board::sayings` of the crate, which has the rule for what is a number in whole. */
  private sessions(): Sessions {
    const say = this.saying.flatMap((one): Saying[] => {
      const found = [...one.text.matchAll(/(?<![\w.-])\d+(?!\w|[.-]\w)/g)].flatMap(({ 0: number, index }) => {
        const held = [...this.held.values()].find(({ whole }) => whole.number === Number(number) && !whole.kind && !hasEnded(whole));
        return held ? [{ id: held.whole.id, index }] : [];
      });
      const on = found.filter(({ id }, nth) => found.findIndex((other) => other.id === id) === nth);
      const isFirst = on.length > 0 && /^(work items? )?#?$/i.test(one.text.slice(0, on[0]!.index));
      // One of a session that is nobody's is there for the work in progress that it names.
      if (!one.by_id && !on.some(({ id }) => isInProgress({ ...this.framed(), byId: new Map() }, this.held.get(id)!.whole))) return [];
      return [{ ...one, on: on.map(({ id }) => id), ...(isFirst && { first: true }), ...(on.length > 3 && { many: true }) }];
    });
    return { name: createHash("sha256").update(JSON.stringify([this.saying, this.nobody()])).digest("hex").slice(0, 16), say };
  }

  project(id: string): ProjectAnswer {
    return { position: this.position, limits: PROJECT_LIMITS, project: this.projects.page(id) };
  }

  projectSince(id: string, since: string): ProjectSinceAnswer {
    return { position: this.position, changed: this.projects.since(id, since).slice(0, 500), finished: this.projects.finished(id, since).slice(0, 500) };
  }

  written(from: string, until: string): WrittenAnswer {
    const [first, last] = [Date.parse(from), Date.parse(until)];
    const all = [...this.held.values()].flatMap(({ whole }) => whole.history.map(({ decided: _, ...event }): Written => ({ item: whole.id, ...event })));
    const written = all.filter(({ at }) => Date.parse(at) >= first && Date.parse(at) < last).sort((a, b) => Date.parse(a.at) - Date.parse(b.at));
    return { position: this.position, written };
  }

  requirement(id: string): RequirementAnswer {
    return { position: this.position, requirement: this.projects.requirement(id) };
  }

  release(id: string): ReleaseAnswer {
    return { position: this.position, release: { id, notes: this.projects.notesOf(id) } };
  }

  /** Writes the notes of a release, as a session does with the command, or beside those that are there. */
  notes(release: string, text: string, beside?: Author): void {
    this.projects.notes(release, text, beside);
    this.moved();
  }

  texts({ in: place, field, before }: TextsAsk): TextsAnswer {
    return { position: this.position, ...this.versions.texts(place, field, before) };
  }

  /** Writes a text beside the one that is there, as somebody does who had not read that yet. */
  besides(place: TextsAsk["in"], field: string, text: string, by: Author): void {
    const [kind, id = ""] = place.split("/");
    if (kind !== "items") this.projects.besides(place, field, text, by), this.moved();
    else this.write(this.of(id), by, this.rewrites(this.of(id).whole, field as "title", text, by, "none")!);
  }

  /** Has a work item read otherwise, and hands back what its history says of that. */
  private rewrites(whole: Whole, field: "title" | "description", text: string, by: Author, over: "shown" | "all" | "none"): string | undefined {
    const place = `items/${whole.id}`;
    const wrote = this.versions.write(place, field, text, { at: now(), ...said(by) }, { was: whole[field] ?? "", first: { at: whole.created_at!, ...(whole.created_by && { by: whole.created_by }), ...(whole.created_theirs ? { theirs: whole.created_theirs } : whole.created_by_id && { by_id: whole.created_by_id }) }, over });
    if (!wrote) return undefined;
    Object.assign(whole, { [field]: text });
    if (!whole.description) delete whole.description;
    const { version, beside } = this.versions.shown(place, field);
    delete whole[`${field}_beside`];
    delete whole.written;
    Object.assign(whole, { [`${field}_version`]: version }, beside && { [`${field}_beside`]: beside }, this.versions.told(place, ["title", "description"]));
    return [wrote.startsWith("changed") && (field === "title" ? "retitled" : "description changed"), wrote.endsWith("settled") && `${field} settled`].filter(Boolean).join("; ");
  }

  /** What changed after a cursor, once something has or the time is up. */
  async changes(after: string, seconds: number, you: string, app: string, version: () => string, ended: AbortSignal, heard?: string): Promise<ChangesAnswer> {
    const [, from] = /^b1\.(\d+)\.(\w+)$/.exec(after) ?? [];
    if (from === undefined || after !== this.cursor(Number(from))) return { reset: true };
    if (this.position === Number(from) && (heard === undefined || heard === this.sessions().name) && seconds > 0) {
      await new Promise<void>((moved) => {
        const go = () => {
          clearTimeout(timer);
          this.waiting.delete(go);
          ended.removeEventListener("abort", go);
          moved();
        };
        const timer = setTimeout(go, seconds * 1000);
        this.waiting.add(go);
        this.mostWaiters = Math.max(this.mostWaiters, this.waiting.size);
        ended.addEventListener("abort", go);
      });
      if (after !== this.cursor(Number(from))) return { reset: true };
    }
    this.framed();
    const items = [...this.held.values()].filter(({ at }) => at > Number(from)).map(({ whole }) => itemOf(whole));
    const frame: Partial<Frame> = {};
    for (const name of FRAME) {
      const part = this.frame[name];
      if (part && part.at > Number(from)) Object.assign(frame, { [name]: JSON.parse(part.said) });
    }
    const sessions = this.sessions();
    const isNew = heard !== undefined && (this.position > Number(from) || heard !== sessions.name);
    return { you, app, version: version(), position: this.position, cursor: this.cursor(), ...frame, ...(isNew && { sessions, gone: this.nobody() }), items };
  }

  search(query: string): SearchAnswer {
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    if (words.length === 0) return { found: [] };
    const hits: (Found & { rank: number[]; place: number; updated: string })[] = [];
    const look = (id: string, titles: string[], description: string, comments: Comment[], updated: string, project = "", more?: Pick<Found, "requirement"> & { rank: number[] }) => {
      const texts = [...titles, description, ...comments.map(({ text }) => text)];
      const lower = texts.map((text) => text.toLowerCase());
      if (!words.every((word) => project.includes(word) || lower.some((text) => text.includes(word)))) return;
      const at = lower.findIndex((text) => words.some((word) => text.includes(word)));
      if (at < 0) return;
      const word = words.find((word) => lower[at]!.includes(word))!;
      const start = lower[at]!.indexOf(word);
      const text = texts[at]!;
      const flat = (part: string) => part.replace(/\s+/g, " ");
      const place = at < titles.length ? 0 : at === titles.length ? 1 : 2;
      hits.push({
        id,
        in: (["title", "description", "comment"] as const)[place]!,
        excerpt: [
          (start > 40 ? "…" : "") + flat(text.slice(Math.max(0, start - 40), start)),
          text.slice(start, start + word.length),
          flat(text.slice(start + word.length, start + 100)),
        ],
        rank: [1, 0, 0],
        place,
        updated,
        ...more,
      });
    };
    for (const { whole } of this.held.values()) look(whole.id, [whole.title], whole.description ?? "", whole.comments, whole.updated_at);
    this.projects.wholes().forEach(({ name, dropped, requirements }, nth) => {
      const project = name.toLowerCase();
      const named = words.filter((word) => project.split(/\s+/).includes(word)).length;
      for (const { id, label, former_labels = [], title, text, comments, history, ...one } of requirements) {
        const labels = [label, ...former_labels];
        const rank = labels.some((label) => words.includes(label.toLowerCase())) ? [0, -named, nth] : [1, 0, 0];
        look(id, [...labels, title.text], text.text, comments, history.at(-1)?.at ?? "", project, { rank, requirement: { project: one.project, label, title: title.text, reads: one.reads, ...(this.projects.awaits(id) && { awaits: true as const }), ...(dropped && { dropped_project: name }) } });
      }
    });
    hits.sort((a, b) => a.rank.reduce((so, one, nth) => so || one - b.rank[nth]!, 0) || a.place - b.place || (a.updated < b.updated ? 1 : -1));
    // So many of each kind: a requirement takes no work item's place.
    const all = { items: hits.filter(({ requirement }) => !requirement), requirements: hits.filter(({ requirement }) => requirement) };
    const kept = new Set([...all.items.slice(0, 50), ...all.requirements.slice(0, 50)]);
    const found = hits.filter((hit) => kept.has(hit)).map(({ rank: _, place: __, updated: ___, ...hit }) => hit);
    return { found, ...(all.items.length > 50 && { more: true }), ...(all.requirements.length > 50 && { more_requirements: true }) };
  }

  // What changes it

  /** Does an act once: the same `act_id` again is answered as the first time. */
  act(id: string, act: Act, by: Author): ActAnswer {
    const before = this.done.get(id);
    if (before) return before;
    const had: Record<string, string | undefined> = Object.fromEntries(Object.entries(this.framed()).map(([name, part]) => [name, JSON.stringify(part)]));
    const stood = "id" in act ? this.held.get(act.id)?.whole.stands : undefined;
    const position = this.position;
    const on = act.do === "add-decision" || act.do === "answer-decision" || act.do === "withdraw-decision" || act.do === "take-back-decision" ? this.decide(act, by) : this.onProjects(act, by);
    const touched = on ? undefined : this.apply(act, by);
    const to_say = touched && this.toSay(act, touched, stood, by);
    const changed = this.position !== position;
    const answer: ActAnswer = { position: this.position, changed, ...on, ...(to_say && to_say.length > 0 && { to_say }) };
    if (touched) answer.item = itemOf(touched.whole);
    const frame = this.framed();
    for (const name of FRAME) if (JSON.stringify(frame[name]) !== had[name]) Object.assign(answer, { [name]: frame[name] });
    this.done.set(id, answer);
    return answer;
  }

  /** The decisions that somebody put on an item by hand. */
  decided(id: string): void {
    const held = this.of(id);
    this.decisions.at(`items/${id}`, { comments: held.whole.comments, asks: () => held.whole.stands === "lists" });
  }

  private decide(act: DecisionAct, by: Author): Partial<ActAnswer> {
    const [kind, id = ""] = act.in.split("/");
    const held = kind === "items" ? this.of(id) : undefined;
    const on = held ? { comments: held.whole.comments, asks: () => held.whole.stands === "lists", wrote: (what: string) => void this.write(held, by, what), answer: () => ({ item: itemOf(held.whole) }) } : this.projects.decidedOn(kind === "projects" ? "project" : "requirement", id, by);
    const was = this.decisions.has(act.in);
    if (act.do === "add-decision" && act.of && "person_id" in act.of) this.askable(act.of.person_id, "of");
    const next = (next: Wait[]) => this.waitsOf({ ...(held?.whole ?? ({ id: "" } as Whole)), waits_on: [] }, next);
    const wrote = this.decisions.act(act, on.comments, by, { who: (to) => this.who(to), next });
    if (!wrote) return on.answer();
    if (!was) this.decisions.at(act.in, { comments: on.comments, asks: on.asks });
    this.decisions.read();
    on.wrote(wrote.what);
    if (!held) this.moved();
    return { ...on.answer(), decision: wrote.version };
  }

  private onProjects(act: Act, by: Author): Pick<ActAnswer, "project" | "requirement"> | undefined {
    switch (act.do) {
      case "add-project":
      case "rename-project":
      case "edit-project":
      case "drop-project":
      case "comment-project":
      case "add-requirement":
      case "edit-requirement":
      case "place-requirement":
      case "comment-requirement":
      case "mark-requirement":
      case "same-requirement":
      case "take-back-mark": {
        const answer = this.projects.act(act, by);
        this.moved();
        return answer;
      }
      default:
        return undefined;
    }
  }

  /** What stands otherwise after an act may have made a requirement true, or untrue. */
  private toSay(act: Act, { whole }: Held, stood: Stands | undefined, by: Author): ActAnswer["to_say"] {
    this.framed();
    if (act.do === "breaks" && act.add.length > 0) return this.projects.toSay(whole, "breaks", act.add, by);
    if (stood === whole.stands || stood === undefined) return undefined;
    const cause = { done: "ended", ended: "ended", dropped: "dropped", later: "put_off", lists: "opened_again" } as const;
    return this.projects.toSay(whole, cause[whole.stands], whole.serves ?? [], by);
  }

  private apply(act: Act, by: Author): Held | undefined {
    switch (act.do) {
      case "add": {
        if (act.kind && act.list !== undefined) refuse("invalid_input", "is_a_roadmap_item", "A roadmap item is in no list.", "list");
        const list = act.kind ? { key: "", name: "" } : act.list === undefined ? (this.lists.find((list) => !list.hidden) ?? this.lists[0]!) : this.list(act.list);
        const title = checked(act.title, LIMITS.title, "title", oneLine);
        const id = randomBytes(8).toString("hex");
        const at = now();
        const number = this.nextNumber();
        const whole: Whole = {
          id, number, title, list: list.key, place: byNumber(number) + id,
          list_name: list.name, tags: tagsOf(act.tags ?? []), state: "open", stands: "lists",
          created_at: at, updated_at: at,
          comments: [], history: [],
        };
        if (act.description) whole.description = checked(act.description, LIMITS.description, "description", block);
        if (act.kind) whole.kind = act.kind;
        if (act.onto !== undefined) Object.assign(whole, { goes_to: act.onto ? { board: act.onto.name, board_id: act.onto.id } : {}, goes_to_at: at });
        if (act.roadmap) whole.roadmap = this.roadmapItem(act.roadmap).id;
        if (act.assignee) Object.assign(whole, this.who(act.assignee));
        if (act.kind && this.framed().roadmap.length >= LIMITS.roadmap) {
          refuse("invalid_input", "too_many", `The roadmap has ${LIMITS.roadmap} open items, and takes no more.`, "roadmap");
        }
        if (by.person) Object.assign(whole, { created_by: by.person.name, created_by_id: by.person.id });
        const held = { whole, at: 0 };
        this.held.set(id, held);
        const said = [act.kind ? "created as a roadmap item" : `created in ${list.name}`];
        if (whole.assignee) said.push(`assigned to ${whole.assignee}`);
        return this.write(held, by, said.join("; "));
      }
      case "edit": {
        const held = this.of(act.id);
        const { whole } = held;
        for (const field of ["title", "description"] as const) {
          const text = act[field];
          const made = field === "title" ? oneLine : block;
          if (text?.settles ? this.versions.isUnread(`items/${act.id}`, field, text.settles) : text && made(text.was) !== (whole[field] ?? "") && made(text.is) !== (whole[field] ?? "")) {
            refuse("conflict", "text_changed", `Somebody changed the ${field} while you wrote.`, field);
          }
        }
        const title = act.title && checked(act.title.is, LIMITS.title, "title", oneLine);
        const is = act.description?.is;
        const description = is && checked(is, LIMITS.description, "description", block);
        const said = ([["title", title], ["description", description]] as const).flatMap(([field, is]) => (is === undefined ? [] : this.rewrites(whole, field, is, by, act[field]!.settles ? "all" : "shown") ?? []));
        return said.length > 0 ? this.write(held, by, said.join("; ")) : held;
      }
      case "move": {
        const [held, list] = [this.of(act.id), this.list(act.list)];
        if (held.whole.kind) refuse("invalid_input", "is_a_roadmap_item", "A roadmap item is in no list.", "list");
        const put = act.place && this.placed(held, list.key, act.place);
        const said = held.whole.list === list.key ? [] : [`moved to ${list.name}`];
        if (put) {
          held.put = { list: list.key, at: put };
          const words = put === byNumber(held.whole.number) ? "put back by its number in" : "placed in";
          if (said.length === 0) said.push(`${words} ${list.name}`);
        }
        // Whoever moves what was put off takes it up; who only gives it a place does not.
        const taken = held.whole.state === "later" && (held.whole.list !== list.key || !act.place);
        if (taken) said.push(this.state(held.whole, "open"));
        if (said.length === 0) return held;
        if (held.whole.list !== list.key) delete held.whole.shipped;
        Object.assign(held.whole, { list: list.key, list_name: list.name, place: standing(held, list.key) });
        return this.write(held, by, said.join("; "));
      }
      case "assign": {
        const held = this.of(act.id);
        const { whole } = held;
        const to = this.who(act.to);
        if (whole.assignee === to.assignee && whole.assignee_id === to.assignee_id) return held;
        delete whole.assignee;
        delete whole.assignee_id;
        delete whole.assignee_may_be;
        Object.assign(whole, to);
        return this.write(held, by, to.assignee ? `assigned to ${to.assignee}` : "unassigned");
      }
      case "tag": {
        const [held, tags] = [this.of(act.id), this.tagged(act)];
        if (JSON.stringify(tags) === JSON.stringify(held.whole.tags)) return held;
        held.whole.tags = tags;
        return this.write(held, by, tags.length > 0 ? `tagged ${tags.join(", ")}` : "tags removed");
      }
      case "urgent": {
        const held = this.of(act.id);
        if (held.whole.kind) refuse("invalid_input", "is_a_roadmap_item", "A roadmap item takes no mark.", "id");
        if (!!held.whole.urgent === act.is) return held;
        if (act.is) held.whole.urgent = true;
        else delete held.whole.urgent;
        return this.write(held, by, act.is ? "marked this urgent" : "took the mark Urgent off");
      }
      case "onto": {
        const { whole } = this.of(act.id);
        if (whole.kind) refuse("invalid_input", "is_a_roadmap_item", "A roadmap item has no card there.", "id");
        if (whole.elsewhere) refuse("conflict", "has_a_card", "This has its card there already.", "id");
        // A board is said again each time: a word from before the owner's yes does not count.
        if (!act.board && whole.goes_to && !whole.goes_to.board_id) return this.of(act.id);
        Object.assign(whole, { goes_to: act.board ? { board: act.board.name, board_id: act.board.id } : {}, goes_to_at: now() });
        return this.write(this.of(act.id), by, act.board ? `put it on the board ${act.board.name} too` : "said that it stays here alone");
      }
      case "comment": {
        const held = this.of(act.id);
        const text = checked(act.text, LIMITS.comment, "text", block);
        const whom = act.for === undefined ? undefined : this.people.find(({ id }) => id === act.for) ?? refuse("invalid_input", "no_such_person", "That person is not in the team.", "for");
        answers(held.whole.comments, by, act.answers);
        held.whole.comments.push({ at: now(), ...said(by), text, ...(whom && { version: randomBytes(4).toString("hex"), for: whom.name, for_id: whom.id }) });
        const { what, files } = this.files.change(held.whole, { add: act.files }, { at: now(), ...said(by) });
        return this.write(held, by, ["commented", ...what].join("; "), files);
      }
      case "files": {
        const held = this.of(act.id);
        const { what, files } = this.files.change(held.whole, act, { at: now(), ...said(by) });
        return what.length > 0 ? this.write(held, by, what.join("; "), files) : held;
      }
      case "state": {
        const held = this.of(act.id);
        // The list that a roadmap item had before is over once somebody says how it stands.
        if (held.whole.state === act.is && (act.is !== "open" || !held.whole.kind || held.whole.stands === "lists")) return held;
        if (held.whole.kind) held.whole.list = "";
        // What is put off or dropped goes out in no release that is still to come.
        if (act.is === "later" || act.is === "dropped") this.goesOut(held.whole, [], this.projects.planned(held.whole.releases));
        return this.write(held, by, this.state(held.whole, act.is));
      }
      case "releases": {
        const held = this.of(act.id);
        const isNew = act.add.some((id) => !held.whole.releases?.includes(id));
        if (isNew && ["later", "dropped"].includes(held.whole.stands)) refuse("invalid_input", "not_on_the_lists", "What is put off or dropped goes out in no release.", "release");
        const said = this.goesOut(held.whole, act.add, act.remove);
        return said ? this.write(held, by, "said which releases it is to go out in") : held;
      }
      case "waits": {
        const held = this.of(act.id);
        const on = this.waitsOf(held.whole, act.on);
        // Whoever says anew what it waits on settles what the decisions on it left waiting; an open question goes on asking.
        if (held.own) {
          const left = (held.whole.waits_on ?? []).flatMap((wait) => wait.decision ?? []);
          held.own = { waits: on.filter((wait) => !("question" in wait)).map(({ decision: _, ...wait }) => wait as Wait), settled: new Set([...held.own.settled, ...left]) };
          return this.write(held, by, "said what it waits on");
        }
        if (JSON.stringify(on) === JSON.stringify(held.whole.waits_on ?? [])) return held;
        if (on.length > 0) held.whole.waits_on = on;
        else delete held.whole.waits_on;
        return this.write(held, by, on.length > 0 ? "said what it waits on" : "said that it waits on nothing now");
      }
      case "put": {
        const held = this.of(act.id);
        if (held.whole.kind) refuse("invalid_input", "is_a_roadmap_item", "A roadmap item goes under none.", "id");
        if ((held.whole.roadmap ?? null) === act.roadmap) return held;
        if (act.roadmap === null) delete held.whole.roadmap;
        else held.whole.roadmap = this.roadmapItem(act.roadmap).id;
        return this.write(held, by, act.roadmap === null ? "taken off its roadmap item" : "put under a roadmap item");
      }
      case "in-project": {
        const held = this.of(act.id);
        if (act.project === null) delete held.whole.project;
        else held.whole.project = this.projects.page(act.project).id;
        return this.write(held, by, act.project === null ? "of no project of its own" : "put in a project");
      }
      case "serves":
      case "breaks": {
        const held = this.of(act.id);
        for (const id of act.add) this.projects.requirement(id);
        const links = [...new Set([...(held.whole[act.do] ?? []).filter((id) => !act.remove.includes(id)), ...act.add])];
        if (links.length > PROJECT_LIMITS.links) refuse("invalid_input", "too_many_links", `It ${act.do} ${PROJECT_LIMITS.links} requirements at most.`, "requirement");
        if (links.length > 0) held.whole[act.do] = links;
        else delete held.whole[act.do];
        return this.write(held, by, act.do === "serves" ? "serves other requirements" : "said to break others");
      }
      case "order": {
        if (new Set(act.roadmap).size !== act.roadmap.length) {
          refuse("invalid_input", "duplicate", "A roadmap item is named twice.", "roadmap");
        }
        const named = act.roadmap.map((id) => this.roadmapItem(id).id);
        const was = this.framed().roadmap;
        const order = [...named, ...was.filter((id) => !named.includes(id))];
        if (order.join() === was.join()) return undefined;
        this.order = order;
        this.moved();
        return undefined;
      }
      case "lists": {
        if (act.was.join() !== this.lists.map(({ key }) => key).join()) {
          refuse("conflict", "lists_changed", "Somebody else has changed the board's lists. Look at them as they are now, and do it again.", "lists");
        }
        const lists = this.named(act.lists);
        if (JSON.stringify(lists) === JSON.stringify(this.lists)) return undefined;
        for (const drop of act.drop ?? []) {
          this.list(drop);
          if (lists.some(({ key }) => key === drop)) refuse("invalid_input", "duplicate", "A list is to stay on the board and to go.", "drop");
        }
        const held = this.lists.filter(({ key }) => !act.drop?.includes(key) && !lists.some((list) => list.key === key)).flatMap(({ key, name }) => {
          const open = [...this.held.values()].filter(({ whole }) => whole.list === key && !isOff(whole));
          const inIt = (["work", "roadmap"] as const).flatMap((kind) => {
            const { length } = open.filter(({ whole }) => (whole.kind ?? "work") === kind);
            return length ? `${length} ${kind} ${length === 1 ? "item" : "items"}` : [];
          });
          return inIt.length ? `${name} holds ${inIt.join(" and ")}` : [];
        });
        if (held.length) {
          refuse("conflict", "list_not_empty", `${held.join(", ")}, so nothing was taken off the board. The page of the lists asks first, and then takes such a list off.`, "lists");
        }
        const gone = [...this.past, ...this.lists].filter(({ key }) => !lists.some((list) => list.key === key));
        this.past = gone.map(({ key, name }) => ({ key, name }));
        this.lists = lists;
        this.renamed();
        return undefined;
      }
      case "rename-list": {
        const list = this.list(act.list);
        const name = checked(act.name, LIMITS.list_name, "name", oneLine);
        const taken = (other: List) => other !== list && (same(other.name, name) || other.key === name.toLowerCase());
        if (this.lists.some(taken)) refuse("invalid_input", "name_taken", "Another list has that name already.", "name");
        if (list.name === name) return undefined;
        list.name = name;
        this.renamed();
        return undefined;
      }
      case "hide-list":
      case "unhide-list": {
        const list = this.list(act.list);
        const hide = act.do === "hide-list";
        if ((list.hidden ?? false) === hide) return undefined;
        if (hide) list.hidden = true;
        else delete list.hidden;
        this.moved();
        return undefined;
      }
      default:
        return undefined;
    }
  }

  /** A person has another name: every work item that shows them reads differently. */
  rename(person: Person, name: string): void {
    person.name = name;
    this.position += 1;
    for (const held of this.held.values()) {
      if (held.whole.assignee_id === person.id) {
        held.whole.assignee = name;
        held.at = this.position;
      }
    }
    this.wake();
  }

  /** Somebody who was known from another tool alone has come. */
  letIn(id: string): void {
    delete this.people.find((one) => one.id === id)!.not_here;
    this.position += 1;
    this.wake();
  }

  /** Shows a person by a name in place of their label, or with none by their label again: wherever they are named, as the fold has it. */
  call(person: Person, name: string, by_id: string): void {
    const label = person.gateway ? `${person.gateway.kind} gateway` : (person.named?.label ?? person.name);
    if (name) person.named = { label, by_id, at: new Date().toISOString() };
    else delete person.named;
    const now = name || person.gateway?.name || label;
    const walk = (one: unknown): boolean => {
      if (typeof one !== "object" || one === null) return false;
      const all = one as Record<string, unknown>;
      let isTheirs = false;
      for (const key of Object.keys(all)) {
        if (key.endsWith("_id") && all[key] === person.id && typeof all[key.slice(0, -3)] === "string") (all[key.slice(0, -3)] = now), (isTheirs = true);
        else if (walk(all[key])) isTheirs = true;
      }
      return isTheirs;
    };
    const theirs = [...this.held.values()].filter(({ whole }) => walk(whole));
    for (const one of this.projects.saying()) walk(one);
    this.rename(person, now);
    for (const held of theirs) held.at = this.position;
  }

  /** The server's disk was put back: it knows no cursor from before. */
  forget(): void {
    this.era = randomBytes(8).toString("hex");
    this.wake();
  }

  wake(): void {
    for (const go of [...this.waiting]) go();
  }

  waiters(): number {
    return this.waiting.size;
  }

  // Its parts

  private cursor(position = this.position): string {
    const hash = createHash("sha256").update(`${this.era} ${position}`).digest("hex").slice(0, 32);
    return `b1.${position}.${hash}`;
  }

  private framed(): Frame {
    const open = [...this.held.values()].map(({ whole }) => whole).filter(({ kind, state }) => kind && !hasEnded({ state }));
    const named = this.order.filter((id) => open.some((item) => item.id === id));
    const others = open.filter(({ id }) => !named.includes(id)).sort((a, b) => a.number - b.number);
    const finished = this.lists.find(({ key }) => key === "done") ?? this.lists.findLast(({ hidden }) => !hidden);
    const frame: Frame = {
      lists: structuredClone(this.lists),
      past_lists: structuredClone(this.past),
      finished_list: finished?.key ?? null,
      roadmap: [...named, ...others.map(({ id }) => id)],
      people: structuredClone(this.people),
    };
    for (const held of this.held.values()) {
      const stands = this.standsAs(held.whole, frame.finished_list);
      if (held.whole.stands === stands) continue;
      held.whole.stands = stands;
      held.at = this.position;
    }
    for (const held of this.held.values()) {
      const project = this.projects.in(held.whole, held.whole.roadmap ? this.held.get(held.whole.roadmap)?.whole : undefined);
      if (held.whole.in_project === project) continue;
      if (project === undefined) delete held.whole.in_project;
      else held.whole.in_project = project;
      held.at = this.position;
    }
    for (const [id, held] of this.held) {
      if (!this.decisions.has(`items/${id}`)) continue;
      held.own ??= { waits: held.whole.waits_on ?? [], settled: new Set() };
      const waits = this.decisions.waits(`items/${id}`, held.own.waits, held.own.settled);
      if (JSON.stringify(waits) === JSON.stringify(held.whole.waits_on ?? [])) continue;
      if (waits.length > 0) held.whole.waits_on = waits;
      else delete held.whole.waits_on;
      held.at = this.position;
    }
    const asked = this.decisions.asked();
    if (asked) frame.asked = asked;
    const answered = this.decisions.answered((place) => place.startsWith("items/") || this.projects.isThere(place));
    if (answered) frame.replies = answered;
    const projects = this.projects.rows(this.position);
    if (projects) frame.projects = projects;
    for (const name of FRAME) {
      const said = JSON.stringify(frame[name]);
      if (said === undefined) continue;
      if (this.frame[name]?.said !== said) this.frame[name] = { said, at: this.position };
    }
    return frame;
  }

  /** `Board::stands` of the crate. */
  private standsAs(whole: Whole, finished: string | null): Stands {
    const { state, list } = whole;
    if (state === "done" || state === "dropped" || state === "later") return state;
    if (list === finished) return "done";
    if (state === "ended") return "ended";
    const shown = this.lists.filter(({ hidden }) => !hidden).map(({ key }) => key);
    const at = (key: string | null) => shown.indexOf(key ?? "");
    const [here, doing, end] = [at(list), at("doing"), at(finished)];
    const underWay = here >= 0 && (here === doing || (here > Math.max(doing, 0) && here < (end < 0 ? shown.length : end)));
    const above = whole.kind || !whole.roadmap ? undefined : this.held.get(whole.roadmap)?.whole;
    if (this.lists.some(({ key, hidden }) => key === list && hidden)) return "later";
    return !underWay && above?.kind && this.standsAs(above, finished) === "later" ? "later" : "lists";
  }

  private write(held: Held, by: Author, what: string, files: string[] = []): Held {
    held.whole.updated_at = now();
    for (const one of held.whole.files_gone ?? []) if (files.includes(one.id)) one.gone_at = held.whole.updated_at;
    gives(held.whole, by);
    held.whole.history.push({ at: held.whole.updated_at, ...said(by), what, ...(files.length > 0 && { files }) });
    this.moved();
    held.at = this.position;
    return held;
  }

  /** Takes a work item, a list or a person as the server puts them there by itself. */
  took({ items = [], lists = [], people = [] }: { items?: Whole[]; lists?: List[]; people?: Person[] }): void {
    // In the order that the look showed: those here as they are, and each new one where it stood there.
    const had = (key: string) => this.lists.find((one) => one.key === key);
    if (lists.length > 0) this.lists = [...lists.map((list) => had(list.key) ?? list), ...this.lists.filter(({ key }) => !lists.some((list) => list.key === key))];
    for (const person of people) {
      const had = this.people.find(({ id }) => id === person.id);
      if (had) Object.assign(had, person);
      else this.people.push(person);
    }
    for (const whole of items) this.held.set(whole.id, { whole, at: this.position + 1 });
    this.moved();
  }

  private moved(): void {
    this.position += 1;
    this.framed();
    // After the act has answered, as a server's durable write is.
    setImmediate(() => this.wake());
  }

  private renamed(): void {
    for (const { whole } of this.held.values()) {
      const list = this.lists.find(({ key }) => key === whole.list);
      if (list) whole.list_name = list.name;
      else delete whole.list_name;
    }
    this.moved();
  }

  private of(id: string): Held {
    const held = this.held.get(id) ?? refuse("not_found", "no_such_work_item", "The board has no such work item.");
    isBegun(held.whole);
    return held;
  }

  private nextNumber(): number {
    const numbers = [...this.held.values()].flatMap(({ whole }) => [whole.number, ...(whole.former_numbers ?? [])]);
    return 1 + numbers.reduce((most, number) => Math.max(most, number), 0);
  }

  /** The point that puts it there, or none when it stands there. The crate has the whole rule, with its ends and its limit. */
  private placed(held: Held, list: string, spot: Spot): string | undefined {
    const { id, kind } = held.whole;
    if (kind) refuse("invalid_input", "is_a_roadmap_item", "A roadmap item has its place on the roadmap.", "place");
    const now = standing(held, list);
    if (typeof spot === "object" && "back" in spot) {
      if (!spot.back.endsWith(id) || !/^[0-9a-z]{10,}$/.test(spot.back)) refuse("invalid_input", "neighbours_gone", "That was never its place.", "place");
      return spot.back === now ? undefined : spot.back.slice(0, -id.length);
    }
    const others = [...this.held.values()].filter(({ whole }) => whole.list === list && !whole.kind && whole.id !== id);
    const places = others.map((one) => standing(one, list)).sort();
    const at = (id?: string) => others.findIndex(({ whole }) => whole.id === id);
    let before = spot === "top" ? 0 : places.length;
    if (typeof spot === "object") {
      const [after, next] = [at(spot.after), at(spot.before)];
      if (after < 0 && next < 0) {
        refuse("conflict", "neighbours_gone", "The work items it was to go between are not in that list any more. Look at the list as it is now, and do it again.", "place");
      }
      before = after < 0 ? places.indexOf(standing(others[next]!, list)) : places.indexOf(standing(others[after]!, list)) + 1;
    }
    // A new work item comes after what was put at the bottom.
    const end = byNumber(this.nextNumber());
    const low = places[before - 1] ?? "";
    const high = places[before] ?? (low < end ? end : "z");
    if (places.length === 0 || (low < now && now < high)) return undefined;
    for (let length = 10; length <= 256; length++) {
      const [from, to] = [low, high].map((text) => [...text.slice(0, length).padEnd(length, "0")].reduce((sum, digit) => sum * 36n + BigInt(parseInt(digit, 36)), 0n));
      if (to! - from! > 1n) return ((from! + to!) / 2n).toString(36).padStart(length, "0");
    }
    refuse("conflict", "no_room", "So many work items were put at that spot that there is no room left in it. Put this one elsewhere in the list.", "place");
  }

  private list(key: string): List {
    const found = this.lists.find((list) => list.key === key);
    return found ?? refuse("invalid_input", "no_such_list", "The board does not have that list any more.", "list");
  }

  private roadmapItem(id: string): Whole {
    const { whole } = this.of(id);
    if (!whole.kind) refuse("invalid_input", "not_a_roadmap_item", "That is a work item, and no roadmap item.", "roadmap");
    if (hasEnded(whole)) refuse("invalid_input", "roadmap_item_closed", "That roadmap item is closed.", "roadmap");
    return whole;
  }

  /** The releases it goes out in from now on. Whether that is anything new. */
  private goesOut(whole: Whole, add: string[], remove: string[]): boolean {
    const had = whole.releases ?? [];
    const now = [...had.filter((id) => !remove.includes(id)), ...add.filter((id) => !had.includes(id))];
    if (now.length > 0) whole.releases = now;
    else delete whole.releases;
    return JSON.stringify(now) !== JSON.stringify(had);
  }

  /** Says the state, and hands back the history's words for it. */
  private state(whole: Whole, is: Item["state"]): string {
    const was = whole.state;
    whole.state = is;
    delete whole.shipped;
    if (is === "open") return was === "later" ? "taken up again" : "reopened";
    return is === "later" ? "put off" : `ended: ${is}`;
  }

  /** `Board::waits_of` of the crate. */
  private waitsOf(whole: Whole, on: Wait[]): Wait[] {
    if (on.length > LIMITS.waits) refuse("invalid_input", "too_many", `A work item waits on ${LIMITS.waits} things at most.`, "waits_on");
    const had = whole.waits_on ?? [];
    const waits: Wait[] = [];
    for (const wait of on) {
      const same = had.find((one) => sameWaits([one], [wait]));
      // One on a work item is looked at again each time, as the crate does, since two machines can have made a circle.
      const made = "item" in wait ? this.onItem(whole, wait.item) : "release" in wait ? (same ?? this.projects.onRelease(wait)) : (same ?? this.onMember(wait));
      if (!waits.some((one) => JSON.stringify(one) === JSON.stringify(made))) waits.push(made);
    }
    return waits;
  }

  private onItem(whole: Whole, id: string): Wait {
    if (!this.held.has(id)) refuse("not_found", "no_such_work_item", "The board has no such work item.", "waits_on");
    const [next, seen] = [[id], new Set<string>()];
    for (let at = next.pop(); at !== undefined; at = next.pop()) {
      if (at === whole.id) refuse("invalid_input", "waits_on_itself", "The two would wait on each other, and neither would ever be done.", "waits_on");
      if (seen.has(at)) continue;
      seen.add(at);
      for (const wait of this.held.get(at)?.whole.waits_on ?? []) if ("item" in wait) next.push(wait.item);
    }
    return { item: id };
  }

  private onMember({ member, member_id, for: words = "" }: Extract<Wait, { member: string }>): Wait {
    const { assignee, assignee_id } = this.who(member_id ? { person_id: member_id } : { label: member });
    this.askable(assignee_id, "member_id");
    if (!oneLine(words)) refuse("invalid_input", "words_needed", "Say in a few words what it waits for.", "for");
    return { member: assignee ?? member, ...(assignee_id && { member_id: assignee_id }), for: checked(words, LIMITS.wait, "for", oneLine)! };
  }

  /** Somebody who is known from another tool alone would never hear of what is put to them. */
  private askable(id: string | undefined, field: string): void {
    if (this.people.some((one) => one.id === id && one.not_here)) refuse("invalid_input", "not_here_yet", "They came with another tool and cannot read this board yet, so nothing can be asked of them or wait for them. The team's owner can invite them.", field);
  }

  private who(to: Assignee): Pick<Item, "assignee" | "assignee_id"> {
    if (to === null) return {};
    if ("label" in to) return { assignee: to.label };
    const person = this.people.find(({ id }) => id === to.person_id);
    if (!person) refuse("invalid_input", "no_such_person", "That person is not in the team any more.", "to");
    return { assignee: person.name, assignee_id: person.id };
  }

  /** The tags as they are, without those the act takes off and with those it puts on. */
  private tagged(act: Extract<Act, { do: "tag" }>): string[] {
    const { tags } = this.of(act.id).whole;
    const remove = act.remove.map(oneLine);
    return tagsOf([...tags.filter((tag) => !remove.some((one) => same(one, tag))), ...act.add]);
  }

  private named(names: string[]): List[] {
    if (names.length > LIMITS.lists) refuse("invalid_input", "too_many", `A board has ${LIMITS.lists} lists at most.`, "lists");
    const lists: List[] = [];
    for (const raw of names) {
      const name = checked(raw, LIMITS.list_name, "lists", oneLine);
      const known = [...this.lists, ...this.past];
      const found = known.find(({ key }) => key === name.toLowerCase()) ?? known.find((list) => same(list.name, name));
      const key = name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "").slice(0, 32) || "list";
      const list = found ? { ...found } : { key, name };
      if (lists.some((other) => other.key === list.key || same(other.name, list.name))) {
        refuse("invalid_input", "duplicate", "Two lists would have one name.", "lists");
      }
      lists.push(list);
    }
    return lists;
  }
}

export const byNumber = (number: number): string => `5${String(number).padStart(9, "0")}`;
const standing = ({ whole, put }: Held, list: string): string => (put?.list === list ? put.at : byNumber(whole.number)) + whole.id;

/** Who gave a work item to whom it is assigned to, and to each person it waits on: `Item::given` and `Item::asked` of the crate. */
const givings = new WeakMap<Whole, { to: string | undefined; on: string; all: (Given & { person: string })[] }>();
const waitsOnPeople = (whole: Whole): { person: string; for: string }[] =>
  (whole.waits_on ?? []).flatMap((wait) => ("member" in wait && !wait.question && wait.member_id ? [{ person: wait.member_id, for: wait.for ?? "" }] : []));

const nameOfWait = (one: { person: string; for: string }): string => JSON.stringify([one.person, one.for]);

/** What a board began with was given by nobody. */
function isBegun(whole: Whole): Whole {
  if (!givings.has(whole)) givings.set(whole, { to: whole.assignee_id, on: waitsOnPeople(whole).map(nameOfWait).join(), all: [] });
  return whole;
}

function gives(whole: Whole, by: Author): void {
  const had = givings.get(whole);
  const giving = { version: randomBytes(4).toString("hex"), at: whole.updated_at, ...(by.person && { by_id: by.person.id }) };
  const all = waitsOnPeople(whole).flatMap((one) => {
    const was = had?.all.find((was) => was.waits && was.person === one.person && was.for === one.for);
    return was ?? (had?.on.includes(nameOfWait(one)) ? [] : { ...giving, waits: true as const, ...one });
  });
  const to = whole.assignee_id;
  const own = had && had.to === to ? had.all.filter(({ waits }) => !waits) : to ? [{ ...giving, person: to }] : [];
  givings.set(whole, { to, on: waitsOnPeople(whole).map(nameOfWait).join(), all: [...own, ...all] });
}

/** Has what was given with a work item be from that time. */
export function gaveAt(whole: Whole, at: string): void {
  for (const one of givings.get(whole)?.all ?? []) one.at = at;
}

function givenOf(whole: Whole): Pick<Item, "given"> {
  const given: Record<string, Given[]> = {};
  if (whole.stands === "lists") for (const { person, ...one } of givings.get(whole)?.all ?? []) if (one.by_id !== person) (given[person] ??= []).push(one);
  return Object.keys(given).length > 0 ? { given } : {};
}

/** A work item without its texts. */
function itemOf(whole: Whole): Item {
  const { description: _, list_name: __, created_by: ___, created_by_id: ____, history: _____, title_version: _1, description_version: _2, title_beside: _3, description_beside: _4, written: _5, had: _6, elsewhere: _7, created_theirs: _8, files, files_gone: _9, goes_to: _10, goes_to_at: _11, ...item } = whole;
  const commented: Record<string, number> = {};
  for (const { by_id } of whole.comments) if (by_id) commented[by_id] = (commented[by_id] ?? 0) + 1;
  const notes: Record<string, NoteWaiting[]> = {};
  for (const { version, for_id, answered, at, by_id } of whole.comments) if (version && for_id && !answered) (notes[for_id] ??= []).push({ version, at, ...(by_id && { by_id }) });
  const last = whole.comments.at(-1);
  const old = whole.comments.filter(({ theirs }) => theirs?.old).length;
  const answered_by = last?.session ? undefined : last?.by_id;
  const asItCame = !!whole.elsewhere && whole.history.every(({ theirs }) => theirs?.old);
  return { ...structuredClone(item), ...(files && { files: files.length }), comments: whole.comments.length, ...(Object.keys(commented).length > 0 && { commented }), ...(asItCame && { as_it_came: true as const }), ...(old > 0 && { old_comments: old }), ...(answered_by && { answered_by }), ...(Object.keys(notes).length > 0 && { notes }), ...givenOf(whole) };
}

/** What somebody's own hand answers with a comment: what is for them there and was shown them, but for what they wrote themselves. */
function answers(comments: Comment[], { person, session }: Author, showed: string[] = []): void {
  for (const one of comments) if (person && !session && one.version && showed.includes(one.version) && one.for_id === person.id && one.by_id !== person.id) one.answered = true;
}

export function said({ person, session, theirs }: Author): { by?: string; by_id?: string; session?: string; theirs?: Theirs } {
  // Whoever wrote it in another tool is known by the name they have there, and by nothing else.
  if (theirs) return { by: `${person!.name}, on ${toolName(theirs.tool)}`, theirs };
  return { ...(person ? { by: person.name, by_id: person.id } : {}), ...(session ? { session } : {}) };
}

export const now = () => new Date().toISOString();
const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();
/** As the board cleans a text, but for its rarer cases: the app gets another text than it sent. */
const clean = (text: string) =>
  text.replace(/\r\n?/g, "\n").normalize("NFC").replace(/[^\P{Cc}\n\t]|\p{Cf}/gu, "").replace(/<(?=\s*\/?\s*brigade-)/gi, "&lt;");
export const oneLine = (text: string) => clean(text).split(/\s+/).filter(Boolean).join(" ");
export const block = (text: string) => clean(text).trim();

export function checked(raw: string, most: number, field: string, clean: (text: string) => string): string {
  const text = clean(raw);
  const name = field === "text" ? "comment" : ({ project_name: "name", project_text: "text", demand: "title", requirement_text: "text", out_of_scope: "text" }[field] ?? field);
  if (text === "") refuse("invalid_input", "empty", `The ${name} is empty.`, field);
  if ([...text].length > most) refuse("invalid_input", "too_long", `The ${name} has more than ${most} characters.`, field);
  // The stand-in's own mark of a credential, so that no test has to hold the shape of a real one.
  if (text.includes("SECRET-SHAPED")) {
    const message = "This looks like it has a password or a key in it, and the whole team can read the board. Take it out.";
    refuse("invalid_input", "secret_shaped", message, field);
  }
  return text;
}

function tagsOf(raw: string[]): string[] {
  const tags: string[] = [];
  for (const one of raw) {
    const tag = checked(one, LIMITS.tag, "tags", oneLine);
    if (!tags.some((had) => same(had, tag))) tags.push(tag);
  }
  if (tags.length > LIMITS.tags) refuse("invalid_input", "too_many", `A work item has ${LIMITS.tags} tags at most.`, "tags");
  return tags;
}
