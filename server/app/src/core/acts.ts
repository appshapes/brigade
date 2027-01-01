// What an act does to what is on the screen before the server has answered, what puts it back, and how it is said.

import type { Act as Sent, Assignee, BoardFile, Comment, Decision, DecisionAct, Frame, Item, ItemWhole, List, NewText, Project, State, Wait } from "../shapes.ts";
import { numbered } from "./elsewhere.ts";
import type { Added } from "./files.ts";
import { bareId, onProject } from "./named.ts";
import { listed, releaseName, requirementOf } from "./project.ts";
import { nameOfText, settledBy } from "./texts.ts";
import { above, besideOf, hasEnded, isByItsList, isLost, isOff, PART_NAMES, releaseOf, roadmapOf, standsOf, waitsOf, type Part } from "./view.ts";

/**
 * An act as this tab has it: whatever has a title or a text is edited in one way, and `named.ts` has what a project and a
 * requirement are called. `wired` is what is sent.
 */
export type Act = Exclude<Sent, { do: "edit" | "comment" | "files" | "rename-project" | "edit-project" | "edit-requirement" | DecisionAct["do"] }> | Edit | Deciding | Filing | (Extract<Sent, { do: "comment" }> & { files?: Added[] });
/** So many the server takes in one act. */
const FILES_AT_ONCE = 20;
/** What is done with files: each of them whole, because the page has them before the server says so. */
export interface Filing {
  do: "files";
  id: string;
  add?: Added[];
  remove?: BoardFile[];
  back?: BoardFile[];
}
/** What is done to a decision, on what this tab calls the thing it stands on. */
export type Deciding = DecisionAct extends infer One ? (One extends DecisionAct ? Omit<One, "in"> & { id: string } : never) : never;
export interface Edit {
  do: "edit";
  id: string;
  /** Of a project its name. */
  title?: NewText;
  description?: NewText;
  /** Of a project alone. */
  out_of_scope?: NewText;
  /** Of a requirement that holds: whether it asks for the same in other words, or for something else. */
  wording?: true;
  demand?: true;
}
export const TEXTS = ["title", "description", "out_of_scope"] as const satisfies (keyof Edit)[];

const DECIDING: ReadonlySet<string> = new Set(["add-decision", "answer-decision", "withdraw-decision", "take-back-decision"] satisfies DecisionAct["do"][]);
export const isDeciding = (act: Act): act is Deciding => DECIDING.has(act.do);
/** Whether an act on a decision says what was decided. */
export const isDecided = (act: Deciding): boolean =>
  (act.do === "add-decision" || act.do === "answer-decision") && (!!act.answer || !!act.options?.some(({ chosen }) => chosen));

/** What a decision stands on, as the server names it. */
export function placeOf(id: string): string {
  const { project, requirement } = onProject(id) ?? {};
  return requirement ? `requirements/${requirement}` : project ? `projects/${project}` : `items/${id}`;
}

export function wired(act: Act): Sent {
  if (isDeciding(act)) {
    const { id, ...rest } = act;
    return { ...rest, in: placeOf(id) } as DecisionAct;
  }
  const named = (files: Added[]) => files.map(({ id, name }) => ({ id, name }));
  if (act.do === "files") {
    const { do: is, id, add, remove, back } = act;
    return { do: is, id, ...(add && { add: named(add) }), ...(remove && { remove: remove.map(({ id }) => id) }), ...(back && { back: back.map(({ id }) => id) }) };
  }
  if (act.do === "comment" && act.files) return { ...act, files: named(act.files) };
  if (act.do === "edit") {
    const { title, description: text, out_of_scope, wording, demand } = act;
    const { project, requirement } = onProject(act.id) ?? {};
    const id = bareId(act.id);
    if (requirement) return { do: "edit-requirement", id, ...(title && { title }), ...(text && { text }), ...(wording && { wording }), ...(demand && { demand }) };
    if (project && title) return { do: "rename-project", id, name: title.is, was: title.was };
    if (project) return { do: "edit-project", id, ...(text && { text }), ...(out_of_scope && { out_of_scope }) };
    return { do: "edit", id, ...(title && { title }), ...(text && { description: text }) };
  }
  const bare = { ...act } as { id?: string; project?: string | null; add?: string[]; remove?: string[]; place?: unknown };
  if (bare.id) bare.id = bareId(bare.id);
  if (bare.project) bare.project = bareId(bare.project);
  if (act.do === "serves" || act.do === "breaks") Object.assign(bare, { add: act.add.map(bareId), remove: act.remove.map(bareId) });
  if (act.do === "place-requirement" && typeof act.place === "object") {
    bare.place = Object.fromEntries(Object.entries(act.place).map(([word, id]) => [word, bareId(id)]));
  }
  return bare as Sent;
}

/** The parts of a board that an act can change. */
export interface Seen extends Frame {
  byId: ReadonlyMap<string, Item>;
  you?: string | undefined;
  /** The projects that were read whole, by the server's id. */
  pages?: ReadonlyMap<string, Project>;
}

export type ActOn<Do extends Act["do"]> = Extract<Act, { do: Do }>;

/** The work item an act is on; none for one on the lists or the roadmap's order, and for a new one. */
export function idOf(act: Act): string | undefined {
  return "id" in act ? act.id : undefined;
}

/** The key of a list that the server has not given one yet. No name has a line break in it, so it is never taken for one. */
export const keyFor = (name: string): string => `\n${name.toLowerCase()}`;
export const isKeyFor = (word: string): boolean => word.startsWith("\n");

/** What an act said of a requirement, until the server has given it a version. */
export const saidOf = (act_id: string): string => `said ${act_id}`;
export const isSaidOf = (version: string): boolean => version.startsWith("said ");
/** The act that said it, of what has no version yet. */
export const actOf = (version: string): string | undefined => (isSaidOf(version) ? version.slice(5) : undefined);

/** The same act on the ids and the keys at the server, for a work item or a list that was added here a moment ago. */
export function withIds(act: Act, now: (id: string) => string): Act {
  const named = { ...act } as { id?: string; list?: string; lists?: string[]; was?: string[]; roadmap?: string | string[] | null };
  if (act.do === "lists") Object.assign(named, { was: act.was.map(now) }, act.drop && { drop: act.drop.map(now) });
  if (named.list) named.list = now(named.list);
  if (named.lists) named.lists = named.lists.map(now);
  if (named.id) named.id = now(named.id);
  if (typeof named.roadmap === "string") named.roadmap = now(named.roadmap);
  if (Array.isArray(named.roadmap)) named.roadmap = named.roadmap.map(now);
  if (act.do === "take-back-mark" || act.do === "withdraw-decision" || act.do === "take-back-decision") return { ...act, id: now(act.id), version: now(act.version) };
  if (act.do === "add-decision" || act.do === "answer-decision") {
    const next = act.next?.map((wait) => ("item" in wait ? { item: now(wait.item) } : wait));
    const named = act.do === "answer-decision" && { version: now(act.version), ...(act.over && { over: act.over.map(now) }) };
    return { ...act, id: now(act.id), ...named, ...(next && { next }) };
  }
  if (act.do === "mark-requirement" && act.corrects) return { ...act, id: now(act.id), corrects: now(act.corrects) };
  if (act.do === "waits") return { ...act, id: now(act.id), on: act.on.map((wait) => ("item" in wait ? { item: now(wait.item) } : wait)) };
  if (act.do === "serves" || act.do === "breaks") return { ...act, id: now(act.id), add: act.add.map(now), remove: act.remove.map(now) };
  if ((act.do === "move" || act.do === "place-requirement") && typeof act.place === "object") {
    const place = Object.fromEntries(Object.entries(act.place).map(([word, id]) => [word, now(id)]));
    return { ...named, place } as Act;
  }
  return named as Act;
}

const hasTag = (tags: string[], tag: string): boolean => tags.some((one) => one.toLowerCase() === tag.toLowerCase());

/** The tags of a work item after an act. The board does the same. */
export function tagged(tags: string[], act: ActOn<"tag">): string[] {
  const kept = tags.filter((tag) => !hasTag(act.remove, tag));
  return [...kept, ...act.add.filter((tag) => !hasTag(kept, tag))];
}

export const keysOf = (lists: List[]): string[] => lists.map(({ key }) => key);

export const oneLine = (text: string): string => text.split(/\s+/).filter(Boolean).join(" ");

/** Whom an assignee is on the board. */
function assigned(to: Assignee, { people }: Pick<Frame, "people">): Pick<Item, "assignee" | "assignee_id"> {
  if (to === null) return {};
  if ("label" in to) return { assignee: to.label };
  return { assignee: people.find(({ id }) => id === to.person_id)?.name ?? "", assignee_id: to.person_id };
}

/** Whom a question asks, as the board names them. */
export function askedBy(of: Assignee | undefined, seen: Pick<Frame, "people">): Pick<Decision, "of" | "of_id"> {
  const { assignee, assignee_id } = assigned(of ?? null, seen);
  return { ...(assignee && { of: assignee }), ...(assignee_id && { of_id: assignee_id }) };
}

/** The releases still to come that an item is to go out in: what is put off or dropped leaves them. */
function plannedOf(seen: Pick<Frame, "projects">, { releases = [] }: Pick<Item, "releases">): string[] {
  return releases.filter((id) => {
    const release = releaseOf(seen, id);
    return !!release && !release.published && !release.dropped;
  });
}

/** An item in these releases, and in none where there are none. */
function goingOut<Of extends Item | ItemWhole>({ releases: _, ...item }: Of, releases: string[]): Of {
  return { ...item, ...(releases.length > 0 && { releases }) } as Of;
}

/** What a release carried is back on the board with whatever is said of it next. */
function stated<Of extends Item | ItemWhole>({ shipped: _, ...item }: Of, state: State, seen: Seen): Of {
  const is = { ...item, state } as Of;
  const stands = standsOf(seen, is);
  // What carried it did so before it was opened again.
  const was = stands !== "done" && item.in_releases && Object.fromEntries(Object.entries(item.in_releases).map(([id, how]) => [id, how === "carried" ? "earlier" : how]));
  return { ...is, stands, ...(was && { in_releases: was }) };
}

/** An item that goes out in no release still to come once it is put off or dropped. */
function leaves<Of extends Item | ItemWhole>(item: Of, is: State, seen: Seen): Of {
  const planned = is === "later" || is === "dropped" ? plannedOf(seen, item) : [];
  return planned.length === 0 ? item : goingOut(item, item.releases!.filter((id) => !planned.includes(id)));
}

const commentedBy = (item: Item, you: string | undefined, answers: string[] = []): Item =>
  ({ ...item, comments: item.comments + 1, ...(you && { commented: { ...item.commented, [you]: (item.commented?.[you] ?? 0) + 1 }, answered_by: you, ...(item.notes?.[you] && { notes: { ...item.notes, [you]: item.notes[you].filter(({ version }) => !answers.includes(version)) } }) }) });

/** What a comment by the person's own hand answers of these: what is for them there and waits, unless they wrote that themselves. */
export const answersOf = (comments: Comment[], you: string | undefined): string[] =>
  comments.flatMap(({ version, for_id, by_id, answered }) => (you && version && for_id === you && by_id !== you && !answered ? [version] : []));
/** The comments once one more has answered those. */
export const answeredBy = (comments: Comment[], answers: string[] = []): Comment[] =>
  comments.map((one) => (one.version && answers.includes(one.version) ? { ...one, answered: true } : one));

/** What an item waits on after an act on a decision, whose version stands for it until the server gives it one. */
function waitsAfter(waits: Wait[], act: Deciding, version: string, seen: Seen | undefined): Wait[] {
  const isOver = (wait: Wait): boolean => {
    if (act.do === "add-decision") return false;
    if ("question" in wait && wait.question) return act.do !== "take-back-decision" && wait.question === act.version;
    if (!wait.decision) return false;
    return act.do === "take-back-decision" ? wait.decision === act.version : act.do === "answer-decision" && !!act.over?.includes(wait.decision);
  };
  const left = waits.filter((wait) => !isOver(wait));
  // Work that is open waits on whoever a question on it asks.
  const { of, of_id } = seen && act.do === "add-decision" && !isDecided(act) ? askedBy(act.of, seen) : {};
  if (of) return [...left, { member: of, ...(of_id && { member_id: of_id }), question: version }];
  const next = (isDecided(act) && "next" in act && act.next) || [];
  return [...left, ...next.filter((wait) => !left.some((one) => sameWaits([one], [wait]))).map((wait) => ({ ...wait, decision: version }))];
}

/** An item with files more, fewer or back. A row has their number alone. */
function filed<Of extends Item | ItemWhole>(item: Of, { add = [], remove = [], back = [] }: Pick<Filing, "add" | "remove" | "back">, seen: Seen, at: string): Of {
  if (!Array.isArray(item.comments)) return { ...item, files: Math.max(0, ((item as Item).files ?? 0) + add.length + back.length - remove.length) };
  const { files = [], files_gone = [] } = item as ItemWhole;
  const by = seen.people.find(({ id }) => id === seen.you);
  const isOf = (all: { id: string }[]) => ({ id }: { id: string }) => all.some((one) => one.id === id);
  const more = add.filter((one) => !isOf(files)(one)).map((one): BoardFile => ({ ...one, at, is_coming: true, ...(by && { by: by.name, by_id: by.id }) }));
  const again = back.map(({ gone_at: _, ...one }): BoardFile => one);
  const all = [...files.filter((one) => !isOf([...remove, ...again])(one)), ...again].sort((a, b) => (a.at < b.at ? -1 : a.at > b.at ? 1 : 0));
  const gone = [...remove.map((one) => ({ ...(files.find((had) => had.id === one.id) ?? one), gone_at: at })), ...files_gone.filter((one) => !isOf([...remove, ...back, ...add])(one))];
  return { ...item, files: [...all, ...more], files_gone: gone };
}

/**
 * A work item as an act leaves it: always one of its own, which the store gives its place and its time. `version` stands for that of
 * what the act writes of a decision.
 */
export function after<Of extends Item | ItemWhole>(item: Of, act: Act, seen: Seen, version = "", at = ""): Of {
  switch (act.do) {
    case "add-decision":
    case "answer-decision":
    case "withdraw-decision":
    case "take-back-decision": {
      const { waits_on = [], ...rest } = item;
      const on = waitsAfter(waits_on, act, version, item.state === "open" ? seen : undefined);
      const next = { ...rest, ...(on.length > 0 && { waits_on: on }) } as Of;
      return typeof next.comments === "number" ? (commentedBy(next as Item, seen.you) as Of) : next;
    }
    case "edit": {
      const next = { ...item };
      if (act.title) next.title = act.title.is;
      if (act.description && Array.isArray(next.comments)) (next as ItemWhole).description = act.description.is;
      const settled = settledBy(act);
      if (settled && settled !== "out_of_scope") delete (next as ItemWhole)[`${settled}_beside`];
      return next;
    }
    case "move": {
      // Whoever moves what was put off takes it up. Who only gives it a place does not.
      const taken = item.state === "later" && (act.list !== item.list || act.place === undefined);
      if (act.list === item.list && !taken) return { ...item };
      return stated({ ...item, list: act.list }, taken ? "open" : item.state, seen);
    }
    case "assign": {
      const { assignee: _, assignee_id: __, assignee_may_be: ___, ...rest } = item;
      const next = { ...rest, ...assigned(act.to, seen) } as Of;
      // Whoever had it from somebody else has it from this person now.
      if ("given" in next && next.given) next.given = Object.fromEntries(Object.entries(next.given).map(([id, all]) => [id, all.filter(({ waits }) => waits)]));
      return next;
    }
    case "tag":
      return { ...item, tags: tagged(item.tags, act) };
    case "urgent": {
      const { urgent: _, ...rest } = item;
      return (act.is ? { ...rest, urgent: true } : rest) as Of;
    }
    case "comment": {
      const next = act.files ? filed(item, { add: act.files }, seen, at) : item;
      if (typeof next.comments !== "number") return next;
      return commentedBy(next as Item, seen.you, act.answers) as Of;
    }
    case "files":
      return filed(item, act, seen, at);
    case "state":
      if (act.is === item.state && !(act.is === "open" && isByItsList(item))) return { ...item };
      // Whoever says how a roadmap item stands takes it out of the list from before.
      return stated(leaves(item.kind ? { ...item, list: "" } : item, act.is, seen), act.is, seen);
    case "onto":
      if (!Array.isArray(item.comments)) return { ...item };
      return { ...item, goes_to: act.board ? { board: act.board.name, board_id: act.board.id } : {}, goes_to_at: undefined } as Of;
    case "releases": {
      const others = (item.releases ?? []).filter((id) => !act.add.includes(id) && !act.remove.includes(id));
      return goingOut({ ...item }, [...others, ...act.add]);
    }
    case "waits": {
      const { waits_on: _, ...rest } = item;
      return (act.on.length === 0 ? rest : { ...rest, waits_on: act.on }) as Of;
    }
    case "put": {
      const { roadmap: _, ...rest } = item;
      const put = stated((act.roadmap === null ? rest : { ...rest, roadmap: act.roadmap }) as Of, item.state, seen);
      return item.shipped ? { ...put, shipped: true } : put;
    }
    case "in-project": {
      const { project: _, in_project: __, ...rest } = item;
      const goal = item.roadmap ? seen.byId.get(item.roadmap) : undefined;
      const project = act.project === null ? undefined : bareId(act.project);
      const is = project ?? goal?.in_project;
      return { ...rest, ...(project && { project }), ...(is && { in_project: is }) } as Of;
    }
    case "serves":
    case "breaks": {
      const others = (item[act.do] ?? []).filter((id) => ![...act.add, ...act.remove].some((one) => bareId(one) === id));
      return { ...item, [act.do]: [...others, ...act.add.map(bareId)] };
    }
    default:
      return item;
  }
}

/** What the texts end in that an act gives its work item for a place: no other act's end so. */
export const markOf = (act_id: string): string => `!${act_id}`;
/** The mark a place ends in, when the server did not give it. */
export const markIn = (place: string): string | undefined => (place.includes("!") ? place.slice(place.lastIndexOf("!")) : undefined);

/** The place of a new work item until the server gave it a number: after every place there is, in the order they were made. */
export const placeOfNew = (count: number, act_id: string): string => `~${String(count).padStart(9, "0")}${markOf(act_id)}`;

/**
 * A place for a work item that an act moves, until the server says which it has: a text between those of its neighbours
 * there or, for an act that says no place in another list, where its number has it. None for one that changes no place.
 *
 * What the server gives has digits and letters alone. The two signs here come before them, so there is always room.
 */
export function placeFor({ id, list, place }: ActOn<"move">, { byId }: Pick<Seen, "byId">, act_id: string, ends = new Map<string, string>()): string | undefined {
  if (place === undefined) {
    const item = byId.get(id);
    if (!item || item.list === list) return undefined;
    return (item.number ? `5${String(item.number).padStart(9, "0")}` : item.place) + markOf(act_id);
  }
  if (typeof place === "object" && "back" in place) return place.back;
  if (place === "bottom") {
    // `ends` has the last place of each list that others were just moved to the end of: hundreds go there in one change.
    let last = ends.get(list) ?? "";
    if (!last) for (const item of byId.values()) if (item.list === list && !item.kind && item.id !== id && item.place > last) last = item.place;
    const at = last + markOf(act_id);
    ends.set(list, at);
    return at;
  }
  const others = [...byId.values()].filter((item) => item.list === list && !item.kind && item.id !== id).map((item) => item.place).sort();
  const at = (id: string | undefined) => others.indexOf((id !== undefined && byId.get(id)?.place) || "");
  let before = place === "top" ? 0 : others.length;
  if (typeof place === "object") {
    before = at(place.after) + 1 || at(place.before);
    if (before < 0) return undefined;
  }
  const [low = "", high] = [others[before - 1], others[before]];
  for (let deep = ""; ; deep += " ") {
    const text = `${low}${deep}${markOf(act_id)}`;
    if (high === undefined || text < high) return text;
  }
}

/** A new work item before the server gave it a number. */
export function added(act: ActOn<"add">, id: string, seen: Seen, at: string, place: string): Item {
  // A roadmap item is in no list.
  const list = act.kind ? "" : act.list ?? seen.lists.find(({ hidden }) => !hidden)?.key ?? seen.lists[0]?.key ?? "";
  const item: Item = {
    id, number: 0, title: act.title, list, place, tags: act.tags ?? [], state: "open", stands: "lists",
    created_at: at, updated_at: at, comments: 0,
    ...(act.kind ? { kind: act.kind } : {}),
    ...(act.roadmap ? { roadmap: act.roadmap } : {}),
    ...assigned(act.assignee ?? null, seen),
  };
  return stated(item, "open", seen);
}

const bare = ({ key, name }: List): List => ({ key, name });

/** The lists, the roadmap's order and what hangs on them as an act leaves them. */
export function frameAfter(frame: Frame, act: Act): Frame {
  switch (act.do) {
    case "order":
      return { ...frame, roadmap: [...act.roadmap, ...frame.roadmap.filter((id) => !act.roadmap.includes(id))] };
    case "lists": {
      const known = [...frame.lists, ...frame.past_lists];
      const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();
      const lists = act.lists.flatMap((word) => {
        const list = known.find(({ key }) => key === word.toLowerCase()) ?? known.find(({ name }) => same(name, word));
        // One that the server refused to add is nowhere.
        return list ?? (isKeyFor(word) ? [] : { key: keyFor(word), name: word });
      });
      const past = known.filter(({ key }) => !lists.some((list) => list.key === key)).map(bare);
      return finishing({ ...frame, lists, past_lists: past });
    }
    case "rename-list": {
      const lists = frame.lists.map((list) => (list.key === act.list ? { ...list, name: act.name } : list));
      return { ...frame, lists };
    }
    case "hide-list":
    case "unhide-list": {
      const hide = act.do === "hide-list";
      const lists = frame.lists.map((list): List => {
        if (list.key !== act.list) return list;
        return hide ? { ...list, hidden: true } : bare(list);
      });
      return finishing({ ...frame, lists });
    }
    default:
      return frame;
  }
}

/** Until the server says which list is for finished work, the one it was stays, if it is there. */
function finishing(frame: Frame): Frame {
  const { finished_list, lists } = frame;
  return lists.some(({ key }) => key === finished_list) ? frame : { ...frame, finished_list: null };
}

/** The acts that put an act back, and what stays as it is all the same; or why nothing can. */
export type Undo = { acts: Act[]; but?: string } | { not: string };
/** Why nothing is put back of what somebody else had to do with since. */
export const SINCE = "Somebody has changed that since, so nothing was put back.";

/**
 * What puts `act` back, given the board before it and the board now.
 *
 * `version` is that of what it said of a requirement, or wrote of a decision.
 * It puts back what the act itself changed. What somebody else has changed since is theirs, and stays.
 */
export function undo(act: Act, before: Seen, now: Seen, id: string | undefined, version = ""): Undo {
  const [was, is] = [id ? before.byId.get(id) : undefined, id ? now.byId.get(id) : undefined];
  const since = { not: SINCE };
  switch (act.do) {
    case "add":
      return id && is && !hasEnded(is) ? { acts: [{ do: "state", id, is: "dropped" }] } : { not: "It has ended already." };
    case "comment":
    case "comment-project":
    case "comment-requirement":
      return { not: "A comment cannot be taken back." };
    case "edit": {
      if (settledBy(act)) return { not: "A text that was settled stays so. The other one can still be read in the history." };
      if (act.demand) return { not: "What it asked for before is kept as the requirement that this one replaced." };
      // What it asked for is what it asks for again, whatever was said of it meanwhile.
      const back: ActOn<"edit"> = { do: "edit", id: act.id, ...(onProject(act.id)?.requirement && { wording: true }) };
      for (const text of TEXTS) if (act[text]) back[text] = { was: act[text].is, is: act[text].was };
      return { acts: [back] };
    }
    case "files": {
      const { id, add = [], remove = [], back = [] } = act;
      const go = [...add, ...back].map((one): BoardFile => ({ at: "", ...one }));
      const acts = Array.from({ length: Math.ceil(go.length / FILES_AT_ONCE) }, (_, nth): Act => ({ do: "files", id, remove: go.slice(nth * FILES_AT_ONCE, (nth + 1) * FILES_AT_ONCE) }));
      return { acts: remove.length > 0 ? [...acts, { do: "files", id, back: remove }] : acts };
    }
    case "add-project":
    case "add-requirement":
      return { not: "It stays on the board, where others may have read it." };
    case "mark-requirement":
    case "same-requirement":
      return { acts: [{ do: "take-back-mark", id: act.id, version }] };
    case "take-back-mark":
      return { not: "Say again how true it is." };
    case "add-decision":
      if (!isDecided(act)) return { acts: [{ do: "withdraw-decision", id: act.id, version, why: "The question was undone." }] };
      return { acts: [{ do: "take-back-decision", id: act.id, version }] };
    case "answer-decision":
    case "withdraw-decision":
      return { acts: [{ do: "take-back-decision", id: act.id, version }] };
    case "take-back-decision":
      return { not: "Say again what was decided." };
    case "drop-project":
      return { acts: [{ ...act, dropped: !act.dropped }] };
    case "place-requirement": {
      const [had, has] = [before, now].map((seen) => requirementOf(seen.pages, act.id));
      if (!had || !has || (act.heading !== undefined && (has.one.heading ?? "") !== act.heading)) return since;
      // It was put beside another one, or at an end: elsewhere by now is where somebody else put it.
      const here = has.all.indexOf(has.one);
      const isBeside = (nth: number, id: string | undefined) => id === undefined || has.all[nth]?.id === bareId(id);
      if (act.place === "top" ? here > 0 : act.place === "bottom" ? here < has.all.length - 1 : act.place && !(isBeside(here - 1, act.place.after) && isBeside(here + 1, act.place.before))) return since;
      const { place, ...rest } = act;
      const at = had.all.indexOf(had.one);
      const [after, next] = [had.all[at - 1], had.all[at + 1]].map((one) => one && `requirement:${had.project}:${one.id}`);
      const back = after || next ? { place: { ...(after && { after }), ...(next && { before: next }) } } : {};
      return { acts: [{ ...rest, ...(place && back), ...(act.heading !== undefined && { heading: had.one.heading ?? "" }) }] };
    }
    case "in-project":
      if (!was || (is?.project ?? null) !== (act.project === null ? null : bareId(act.project))) return since;
      return { acts: [{ do: "in-project", id: act.id, project: was.project ?? null }] };
    case "serves":
    case "breaks": {
      if (!was) return since;
      const had = was[act.do] ?? [];
      const [add, remove] = [act.remove.filter((id) => had.includes(bareId(id))), act.add.filter((id) => !had.includes(bareId(id)))];
      if (add.length + remove.length === 0) return { not: "It changed nothing, so there is nothing to put back." };
      return { acts: [{ do: act.do, id: act.id, add, remove }] };
    }
    case "move": {
      if (!was || is?.list !== act.list) return since;
      // One that the server answered has the place it was given.
      if (typeof act.place === "object" && "back" in act.place && is.place !== act.place.back) return since;
      if (!now.lists.some(({ key }) => key === was.list)) {
        const name = before.past_lists.find(({ key }) => key === was.list)?.name ?? was.list;
        return { not: `It came from the list ${name}, which the board does not have any more. Bring that list back first.` };
      }
      const back: Act = { do: "move", id: act.id, list: was.list, place: { back: was.place } };
      // This move took up what was put off: to another list, or to its own with no place said, which left it where it was.
      const took = was.state === "later" && (was.list !== act.list || is.place === was.place) && is.state === "open";
      // Somebody has put it off since, and going back to another list would take it up.
      const isOff = is.state === "later" && was.list !== act.list;
      return { acts: took || isOff ? [back, { do: "state", id: act.id, is: "later" }] : [back] };
    }
    case "assign": {
      const to = assigned(act.to, now);
      if (!was || !is || is.assignee_id !== to.assignee_id || (!to.assignee_id && is.assignee !== to.assignee)) return since;
      return { acts: [{ do: "assign", id: act.id, to: assigneeOf(was) }] };
    }
    case "tag":
      if (!was) return since;
      const add = was.tags.filter((tag) => hasTag(act.remove, tag));
      // A tag that was there already was not added, so it stays, unless it was there in other letters and taken off.
      const remove = act.add.filter((tag) => !hasTag(was.tags, tag) || hasTag(act.remove, tag));
      if (add.length + remove.length === 0) return { not: "It changed nothing, so there is nothing to put back." };
      return { acts: [{ do: "tag", id: act.id, add, remove }] };
    case "urgent":
      if (!was || !is || !!is.urgent !== act.is) return since;
      if (!!was.urgent === act.is) return { not: "It changed nothing, so there is nothing to put back." };
      return { acts: [{ do: "urgent", id: act.id, is: !act.is }] };
    case "state": {
      if (!was || is?.state !== act.is) return since;
      if (isByItsList(was) && is.list === "") return { not: "It stood in a list from before, and a roadmap item is in none now. Say how it stands instead." };
      if (was.state === act.is) return { not: "It changed nothing, so there is nothing to put back." };
      if (was.state === "ended") return { not: "It had ended, and nobody had said how. Close it to say so." };
      const back: Act[] = [{ do: "state", id: act.id, is: was.state }];
      // It went out of these with it. One that came out meanwhile did so without it.
      const planned = act.is === "later" || act.is === "dropped" ? plannedOf(now, was) : [];
      if (planned.length === 0) return { acts: back };
      // Its list or its roadmap item puts it off, and the server adds nothing that is put off to a release.
      if (standsOf(now, { ...is, state: was.state }) === "later") return { acts: back, but: `It is no longer to go out in ${listed(planned.map((one) => releaseWords(now, one)))}, because what is put off goes out in no release` };
      return { acts: [...back, { do: "releases", id: act.id, add: planned, remove: [] }] };
    }
    case "waits":
      if (!was || !is || !sameWaits(is.waits_on, act.on)) return since;
      if (was.waits_on?.some((wait) => "release" in wait && isLost(now, wait) && !is.waits_on?.some((one) => sameWaits([one], [wait])))) return { not: "That release was dropped, so nothing can wait on it again." };
      return { acts: [{ do: "waits", id: act.id, on: was.waits_on ?? [] }] };
    case "onto":
      // Once it is there it is read there, so nothing puts it there but whoever says so.
      return act.board ? { acts: [{ do: "onto", id: act.id, board: null }] } : { not: "Say at the work item’s line Trello that it goes there." };
    case "releases":
      if (act.remove.length > 0 && (is?.stands === "later" || is?.stands === "dropped")) return { not: "What is put off or dropped goes out in no release." };
      return { acts: [{ ...act, add: act.remove, remove: act.add }] };
    case "put": {
      if (!was || (is?.roadmap ?? null) !== act.roadmap) return since;
      const above = was.roadmap ? now.byId.get(was.roadmap) : undefined;
      if (above && hasEnded(above)) {
        return { not: `It was under ${numbered(above)} "${above.title}", which is closed. Reopen that roadmap item first.` };
      }
      return { acts: [{ do: "put", id: act.id, roadmap: above ? above.id : null }] };
    }
    case "order":
      if (act.roadmap.some((id, at) => now.roadmap[at] !== id)) return since;
      return { acts: [{ do: "order", roadmap: before.roadmap.filter((id) => now.roadmap.includes(id)) }] };
    case "lists": {
      const stands = act.lists.length === now.lists.length && act.lists.every((word, at) => {
        const { key, name } = now.lists[at]!;
        return key === word || name.toLowerCase() === word.toLowerCase();
      });
      if (!stands) return since;
      // One that was hidden and dropped comes back shown, so it is hidden again.
      const again = before.lists.filter(({ key, hidden }) => hidden && !now.lists.some((list) => list.key === key));
      // A list that came back with work in it goes again with that. Work that came to one since, or was opened again in it, is for the server to refuse.
      const held = [...now.byId.values()].filter((item) => !isOff(item));
      const stood = ({ id, list }: Item) => {
        const had = before.byId.get(id);
        return had?.list === list && !isOff(had);
      };
      const drop = keysOf(now.lists).filter((key) => {
        const here = held.filter(({ list }) => list === key);
        return !before.lists.some((list) => list.key === key) && here.length > 0 && here.every(stood);
      });
      return {
        acts: [{ do: "lists", was: keysOf(now.lists), lists: keysOf(before.lists), ...(drop.length > 0 && { drop }) }, ...again.map(({ key }): Act => ({ do: "hide-list", list: key }))],
      };
    }
    case "rename-list": {
      const [had, has] = [before, now].map(({ lists }) => lists.find(({ key }) => key === act.list)?.name);
      return had && has === act.name ? { acts: [{ do: "rename-list", list: act.list, name: had }] } : since;
    }
    case "hide-list":
      return { acts: [{ do: "unhide-list", list: act.list }] };
    case "unhide-list":
      return { acts: [{ do: "hide-list", list: act.list }] };
  }
}

/** What is still to be said of a work item that somebody took up or moved, where its roadmap item is put off. */
function withGoal(was: Item | undefined, id: string, seen: Seen): string {
  const item = seen.byId.get(id);
  const goal = item?.stands === "later" && !seen.lists.some(({ key, hidden }) => hidden && key === item.list) ? above(seen, item) : undefined;
  return goal ? `, ${was?.stands === "later" ? "but stays" : "and is now"} put off with ${numbered(goal)} "${goal.title}"` : "";
}

/** What a member is called whom something waits on: by the name of now. */
export const nameOf = ({ member, member_id }: Extract<Wait, { member: string }>, { people }: Pick<Frame, "people">): string =>
  people.find(({ id }) => id === member_id)?.name ?? member;

/** What a release is called where any project's can stand. */
export const releaseWords = (seen: Pick<Frame, "projects">, id: string): string => {
  const found = releaseOf(seen, id);
  return found ? `${releaseName(found)} of ${found.project}` : "a release the board does not have";
};

const waitKey = (wait: Wait): string => ("item" in wait ? wait.item : "release" in wait ? wait.release : JSON.stringify([wait.member_id ?? wait.member, wait.for, wait.question]));
/** An item with one wait less, by what that is on: a change of the board that came meanwhile has others in its place. */
export const without = (item: Item, wait: Wait | undefined): Item =>
  wait ? { ...item, waits_on: (item.waits_on ?? []).filter((one) => waitKey(one) !== waitKey(wait)) } : item;
export const sameWaits = (a: Wait[] = [], b: Wait[] = []): boolean => a.map(waitKey).join() === b.map(waitKey).join();

export function assigneeOf({ assignee, assignee_id }: Item): Assignee {
  if (assignee_id) return { person_id: assignee_id };
  return assignee ? { label: assignee } : null;
}

/** Where a work item is in its list, in the board's order: one that ended among those that did. */
function rankOf({ id, list, place, state, shipped }: Item, { byId }: Seen): string {
  const ended = isOff({ state, ...(shipped && { shipped }) });
  const others = [...byId.values()].filter((item) => item.list === list && !item.kind && isOff(item) === ended && item.id !== id);
  return `${1 + others.filter((item) => item.place < place).length} of ${others.length + 1}`;
}

/**
 * What was done, in a few words, given the board before it and after it. `among` is what its list shows on the page where it
 * was done: a filter can leave a few of many, and a place among those is what somebody sees. `moved` is the roadmap item that
 * another order is for.
 */
export function said(act: Act, seen: Seen, then: Seen & { items: Item[] }, { among = [], moved, project }: { among?: Item[] | undefined; moved?: string | undefined; project?: string | undefined } = {}): string {
  const item = "id" in act ? seen.byId.get(act.id) : undefined;
  const on = "id" in act ? onProject(act.id) : undefined;
  const name = on ? nameOn(then, act) : item?.number ? numbered(item) : "The new work item";
  const list = (key: string) => [...seen.lists, ...then.lists, ...seen.past_lists].find((list) => list.key === key)?.name ?? key;
  switch (act.do) {
    case "add":
      return act.kind ? `Added the roadmap item "${act.title}"` : `Added "${act.title}"`;
    case "edit":
      if (act.out_of_scope?.settles) return `What ${name} is not to do is settled`;
      if (settledBy(act)) return `The ${nameOfText(act.id, settledBy(act)!)} of ${name} is settled`;
      return act.demand ? `${name} asks for something else, and has another in its place` : `${name} edited`;
    case "move": {
      const is = then.byId.get(act.id);
      // What ended has a place among what did, and is not counted with the others.
      const beside = among.filter((one) => is && isOff(one) === isOff(is));
      const at = beside.findIndex(({ id }) => id === act.id);
      const whole = is && rankOf(is, then);
      const isAll = at < 0 || whole === `${at + 1} of ${beside.length}`;
      if (item?.list === act.list && whole) {
        return isAll ? `${name} is ${whole} in ${list(act.list)}` : `${name} is ${at + 1} of the ${beside.length} shown in ${list(act.list)}, and ${whole} in all`;
      }
      // Where it was put is said when somebody put it there, and not when it only went to a list.
      const where = !act.place || at < 0 ? "" : isAll ? `, where it is ${whole}` : `, where it is ${at + 1} of the ${beside.length} shown and ${whole} in all`;
      return `${name} moved to ${list(act.list)}${where}${withGoal(item, act.id, then)}`;
    }
    case "assign":
      return act.to === null ? `${name} is nobody's now` : `${name} assigned to ${assigned(act.to, seen).assignee}`;
    case "tag":
      if (act.add.length === 0) return `${act.remove.join(", ")} taken off ${name}`;
      return `${name} tagged ${act.add.join(", ")}${act.remove.length > 0 ? `, and ${act.remove.join(", ")} taken off` : ""}`;
    case "urgent":
      return act.is ? `${name} marked as urgent` : `${name} is no longer urgent`;
    case "onto":
      return act.board ? `${name} goes to ${act.board.name} too` : `${name} stays only here`;
    case "comment":
      return `Commented on ${name}${act.for === undefined ? "" : act.for === seen.you ? ", for yourself" : `, for ${assigned({ person_id: act.for }, seen).assignee}`}`;
    case "files": {
      const { add = [], remove = [], back = [] } = act;
      const words = (all: { name: string }[]) => (all.length === 1 ? all[0]!.name : `${all.length} files`);
      const was = (all: unknown[]) => (all.length === 1 ? "was" : "were");
      if (remove.length > 0) return `${words(remove)} ${was(remove)} removed`;
      return back.length > 0 ? `${words(back)} ${was(back).replace("was", "is").replace("were", "are")} back on ${name}` : `${words(add)} ${was(add)} added to ${name}`;
    }
    case "state":
      if (act.is === "open") {
        const is = then.byId.get(act.id);
        const still = is?.stands === "done" ? `, and stands as done in ${list(is.list)}` : withGoal(item, act.id, then);
        return `${name} ${item?.state === "later" || (item && isByItsList(item) && item.stands === "later") ? "taken up again" : "open again"}${still}`;
      }
      return `${name} ${{ later: "put off", done: "is done", dropped: "dropped" }[act.is]}`;
    case "waits": {
      // What is over for now is written still, and is no news.
      const is = then.byId.get(act.id);
      const on = [...new Set((is ? waitsOf(then, is) : []).map((wait) => ("item" in wait ? then.byId.get(wait.item)?.key ?? String(then.byId.get(wait.item)?.number || "a new one") : "release" in wait ? releaseWords(then, wait.release) : nameOf(wait, then))))];
      return on.length > 0 ? `${name} waits on ${on.join(", ")}` : `${name} waits on nothing now`;
    }
    case "put": {
      const above = act.roadmap ? seen.byId.get(act.roadmap) : undefined;
      return above ? `${name} put under ${numbered(above)} "${above.title}"` : `${name} is under no roadmap item now`;
    }
    case "order": {
      for (const [part, items] of Object.entries(roadmapOf(then).parts)) {
        const at = items.findIndex(({ id }) => id === moved);
        if (at < 0) continue;
        // Among those the page shows, which can be one project's alone.
        const beside = besideOf(then, moved!, project);
        const of = project && then.projects?.find(({ id }) => id === project)?.name;
        return `${items[at]!.key ?? (items[at]!.number || "The new one,")} "${items[at]!.title}" is ${beside.indexOf(moved!) + 1} of ${beside.length} under ${PART_NAMES[part as Part]} on the roadmap${of ? ` of ${of}` : ""}`;
      }
      return "The roadmap has another order";
    }
    case "lists":
      return `The lists are now ${act.lists.map(list).join(", ")}; they were ${act.was.map(list).join(", ")}`;
    case "rename-list":
      return `The list ${list(act.list)} is called ${act.name} now`;
    case "hide-list":
      return `${list(act.list)} is hidden`;
    case "unhide-list":
      return `${list(act.list)} is shown`;
    case "add-project":
      return `Added the project "${act.name}"`;
    case "drop-project":
      return act.dropped ? `${name} is dropped` : `${name} is a project again`;
    case "add-requirement":
      return `Added the requirement "${act.title}"`;
    case "comment-project":
    case "comment-requirement":
      return `Commented on ${name}`;
    case "mark-requirement":
      if (act.since && "releases" in act.since) {
        return `${name} ${{ holds: "holds", in_part: "holds in part", does_not_hold: "does not hold", dropped: "is dropped" }[act.is]} since ${listed(act.since.releases.map((id) => releaseWords(then, id)))}`;
      }
      return `${name} ${{ holds: "holds", in_part: "holds in part", does_not_hold: "does not hold", dropped: "is dropped" }[act.is]}`;
    case "same-requirement":
      return `${name} is as it was said`;
    case "take-back-mark":
      return `The answer on ${name === "The requirement" ? "the requirement" : name} is taken back`;
    case "add-decision":
      return isDecided(act) ? `Wrote down a decision on ${name}` : `Asked a question on ${name}`;
    case "answer-decision":
      return `Answered the question on ${name}`;
    case "withdraw-decision":
      return `Withdrew the question on ${name}`;
    case "take-back-decision":
      return `What was written on ${name} is taken back`;
    case "place-requirement":
      if (act.heading !== undefined) return `${name} stands ${act.heading ? `under "${act.heading}"` : "under no heading"}`;
      if (typeof act.place !== "object") return `${name} stands ${act.place === "top" ? "first" : "last"} now`;
      return `${name} stands ${act.place.before ? "before" : "after"} ${requirementOf(then.pages, act.place.before ?? act.place.after!)?.one.label || "another one"} now`;
    case "releases":
      // One that takes the place of another is what there is to say.
      return `${name} goes out in ${listed((act.add.length > 0 ? act.add : act.remove).map((id) => releaseWords(then, id)))}${act.add.length > 0 ? "" : " no more"}`;
    case "in-project":
      return `${name} is of ${act.project === null ? "no project of its own" : (then.projects?.find(({ id }) => id === bareId(act.project!))?.name ?? "another project")}`;
    case "serves":
    case "breaks": {
      const labels = (ids: string[]) => ids.map((id) => requirementOf(then.pages, id)?.one.label || "a requirement").join(", ");
      const [does, no] = act.do === "serves" ? ["serves", "no longer serves"] : ["is said to break", "is not said to break"];
      return act.add.length > 0 ? `${name} ${does} ${labels(act.add)}` : `${name} ${no} ${labels(act.remove)}`;
    }
  }
}

/** What a project or a requirement is called. */
function nameOn({ pages }: Seen, act: Act): string {
  const id = "id" in act ? act.id : "";
  const { project, requirement } = onProject(id) ?? {};
  return requirement ? requirementOf(pages, id)?.one.label || "The requirement" : (pages?.get(project ?? "")?.name ?? "The project");
}
