// One team's board in this tab: what the server last said, with the acts it has not answered yet laid over it.

import type {
  Act, ActAnswer, BoardAnswer, Changes, Comment, Frame, Item, ItemWhole, Limits, List,
} from "../shapes.ts";
import { after, added, frameAfter, idOf, isKeyFor, keyFor, said, undo, withIds, type ActOn, type Seen } from "./acts.ts";
import { ask, Failed, sentence } from "./ask.ts";

/** A board as the page shows it. Another object whenever anything of it is another. */
export interface Shown extends Seen {
  team_ref: string;
  team_name: string;
  you: string;
  limits: Limits;
  /** By number, the newest last; one the server has not numbered yet has number 0 and is last. */
  items: Item[];
  /** How many acts the server has not answered. */
  unsent: number;
}

/** Something to be told: an act that was refused, or an undo that could not be. */
export interface Notice {
  kind: "refused" | "done" | "not undone";
  text: string;
  /** The act was refused because somebody else changed the text meanwhile. */
  conflict?: ActOn<"edit"> | undefined;
  code?: string | undefined;
  /** The act that was refused, for what somebody wrote in it. */
  act?: Act | undefined;
  /** Whether what was done can be put back. */
  undo?: boolean;
  id?: string | undefined;
}

interface Sent {
  act_id: string;
  act: Act;
  /** The work item it is on: for an add, one that this tab named itself. */
  id: string | undefined;
  at: string;
  since: number;
  /** The position the board had after it, once the server answered. */
  done?: number;
  /** It puts another act back. */
  undoes: boolean;
}

interface Undoable {
  sent: Sent;
  before: Seen;
}

const FRAME = ["lists", "past_lists", "finished_list", "roadmap", "people"] as const satisfies (keyof Frame)[];

/** How long an act that nobody answers is sent again. The server knows an act's id for a day at least. */
export const SENT_AGAIN_FOR = 60 * 60 * 1000;
const UNDOABLE = 50;

export class Store {
  readonly team_ref: string;
  shown: Shown | undefined;
  /** The position and the cursor up to which this tab has every change. */
  position = -1;
  cursor = "";

  private rows = new Map<string, { item: Item; at: number }>();
  private frame: Frame = { lists: [], past_lists: [], finished_list: null, roadmap: [], people: [] };
  private frameAt = new Map<keyof Frame, number>();
  private team: { team_name: string; you: string; limits: Limits } | undefined;
  private sent: Sent[] = [];
  /** New work items that came while an add of this tab's waits: one of them may be that one. */
  private aside: { item: Item; at: number }[] = [];
  /** What this tab named a work item, and the id the server gave it. */
  private named = new Map<string, string>();
  private undoable: Undoable[] = [];

  private wholes = new Map<string, { item: ItemWhole; at: number }>();
  private laid = new Map<string, { of: ItemWhole; sent: string; whole: ItemWhole }>();
  /** The work items that are open on the page, how many times each, and the position each has to be read at. */
  private open = new Map<string, number>();
  private wanted = new Map<string, number>();
  private reading = new Set<string>();
  readonly missing = new Set<string>();

  private sending = false;
  private wake: (() => void) | undefined;
  private listeners = new Set<() => void>();
  /** Hears the id that the server gave a new work item, before the page does. */
  onNamed: ((from: string, to: string) => void) | undefined;
  private told = new Set<(notice: Notice) => void>();

  constructor(team_ref: string) {
    this.team_ref = team_ref;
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

  private tell(notice: Notice): void {
    for (const listener of this.told) listener(notice);
  }

  private changed(): void {
    this.lay();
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
    this.team = { team_name: board.team_name, you: board.you, limits: board.limits };
    this.stand(board);
    this.changed();
    this.readAgain([...this.wholes.keys()], board.position);
  }

  /** The server begins its board's positions anew: nothing from before can be held against what comes. */
  forget(): void {
    this.rows.clear();
    this.frameAt.clear();
    for (const whole of this.wholes.values()) whole.at = -1;
    // What was answered is in whatever is read from now on.
    for (const sent of this.sent) if (sent.done !== undefined) sent.done = 0;
    this.wanted.clear();
    this.position = -1;
  }

  /** Takes what changed, unless this tab has it already. */
  take(changes: Changes): void {
    if (changes.position < this.position) return;
    const waits = this.sent.some(({ act, done }) => act.do === "add" && done === undefined);
    for (const item of changes.items) {
      if (waits && !this.rows.has(item.id)) this.aside.push({ item, at: changes.position });
      else this.takeRow(item, changes.position);
    }
    for (const name of FRAME) if (name in changes) this.takeFrame(name, changes, changes.position);
    if (this.team) this.team.you = changes.you;
    this.stand(changes);
    if (changes.items.length === 0 && !FRAME.some((name) => name in changes)) return;
    this.changed();
    // The names of the lists and of the people are in every history.
    const all = changes.lists || changes.people;
    this.readAgain(all ? [...this.wholes.keys()] : changes.items.map(({ id }) => id), changes.position);
  }

  private stand({ position, cursor }: { position: number; cursor: string }): void {
    this.position = position;
    this.cursor = cursor;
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
    for (const { act, id, at, done } of this.sent) {
      if (done !== undefined) continue;
      if (act.do === "add") {
        const item = added(act, id!, frame, at);
        byId.set(item.id, item);
        if (item.kind) frame = { ...frame, roadmap: [...frame.roadmap, item.id] };
        continue;
      }
      const item = id ? byId.get(this.now(id)) : undefined;
      if (item) {
        const next = after(item, withIds(act, this.now), frame);
        byId.set(item.id, next);
        if (item.kind && item.closed !== next.closed) {
          const others = frame.roadmap.filter((other) => other !== item.id);
          frame = { ...frame, roadmap: next.closed ? others : [...others, item.id] };
        }
      } else frame = frameAfter(frame, withIds(act, this.now));
    }
    const items = [...byId.values()].sort((a, b) => (a.number || Infinity) - (b.number || Infinity));
    const unsent = this.sent.filter(({ done }) => done === undefined).length;
    this.shown = { team_ref: this.team_ref, ...this.team, ...frame, byId, items, unsent };
  }

  /** The id a work item has at the server, for one that this tab named itself. */
  now = (id: string): string => this.named.get(id) ?? id;

  // One work item whole

  /** Reads a work item, and reads it again whenever it changes, until the page says it is closed. */
  opened(id: string): () => void {
    this.open.set(id, (this.open.get(id) ?? 0) + 1);
    if (!this.wholes.has(id)) this.read(id);
    return () => {
      const left = (this.open.get(id) ?? 1) - 1;
      if (left > 0) this.open.set(id, left);
      else this.open.delete(id);
    };
  }

  /** Reads a work item that somebody is about to open. */
  ahead(id: string): void {
    if (!this.wholes.has(id) && !id.startsWith("new-")) this.read(id);
  }

  whole(id: string): ItemWhole | undefined {
    const had = this.wholes.get(id);
    if (!had) return undefined;
    const over = this.sent.filter((sent) => sent.id && this.now(sent.id) === id && (sent.done ?? Infinity) > had.at);
    const key = over.map(({ act_id }) => act_id).join();
    const laid = this.laid.get(id);
    if (laid && laid.of === had.item && laid.sent === key) return laid.whole;
    let whole = had.item;
    for (const { act, at } of over) {
      whole = after(whole, act, this.frame);
      if (act.do === "comment") {
        const you = this.frame.people.find((person) => person.id === this.team?.you);
        const comment: Comment = { at, text: act.text, ...(you ? { by: you.name, by_id: you.id } : {}) };
        whole = { ...whole, comments: [...whole.comments, comment] };
      }
    }
    this.laid.set(id, { of: had.item, sent: key, whole });
    return whole;
  }

  private readAgain(ids: string[], at: number): void {
    for (const id of ids) {
      const had = this.wholes.get(id);
      const isRead = this.open.has(id) || this.reading.has(id);
      if (had ? had.at >= at : !isRead) continue;
      if (isRead) {
        this.wanted.set(id, at);
        this.read(id);
      } else this.wholes.delete(id);
    }
  }

  private async read(id: string): Promise<void> {
    if (this.reading.has(id) || id.startsWith("new-")) return;
    this.reading.add(id);
    let wait = 1000;
    let again = 20;
    for (;;) {
      try {
        const { position, item } = await ask("item", { team_ref: this.team_ref, id });
        this.wholes.set(id, { item, at: position });
        this.missing.delete(id);
        this.settle();
        this.changed();
        if (position >= (this.wanted.get(id) ?? 0)) {
          this.wanted.delete(id);
          break;
        }
        // It has changed since that was answered.
        await new Promise((over) => setTimeout(over, again));
        again = Math.min(again * 2, 15_000);
      } catch (error) {
        if (!(error instanceof Failed) || !error.retryable) {
          this.missing.add(id);
          this.changed();
          break;
        }
        if (!this.open.has(id)) break;
        await new Promise((over) => setTimeout(over, wait));
        wait = Math.min(wait * 2, 15_000);
      }
    }
    this.reading.delete(id);
  }

  // Acts

  /** Does an act: it is on the page at once, and at the server as soon as that answers. */
  act(act: Act, undoes = false): void {
    if (!this.shown) return;
    const act_id = crypto.randomUUID();
    const id = act.do === "add" ? `new-${act_id}` : idOf(act);
    const sent: Sent = { act_id, act, id, at: new Date().toISOString(), since: Date.now(), undoes };
    if (!undoes) this.undoable = [...this.undoable.slice(1 - UNDOABLE), { sent, before: this.shown }];
    this.sent.push(sent);
    const text = said(act, this.shown);
    this.changed();
    this.tell({ kind: "done", text: undoes ? `Put back: ${text}` : text, undo: !undoes && act.do !== "comment", id });
    void this.send();
  }

  /** Puts the last act back that was not refused and not put back yet. */
  undo(): void {
    const last = this.undoable.pop();
    if (!last || !this.shown) return this.tell({ kind: "not undone", text: "There is nothing to undo." });
    const { act, id } = last.sent;
    const back = undo(withIds(act, this.now), last.before, this.shown, id && this.now(id));
    if ("not" in back) return this.tell({ kind: "not undone", text: back.not, id });
    for (const one of back.acts) this.act(one, true);
  }

  /** Sends what waits, one after the other: an act can stand on the one before it. */
  private async send(): Promise<void> {
    if (this.sending) return;
    this.sending = true;
    let wait = 500;
    for (;;) {
      const next = this.sent.find(({ done }) => done === undefined);
      if (!next) break;
      try {
        let act = withIds(next.act, this.now);
        // A list that the server refused to add is left out of what was done after it.
        if (act.do === "lists") {
          const known = (words: string[]) => words.filter((word) => !isKeyFor(word));
          act = { ...act, was: known(act.was), lists: known(act.lists) };
        }
        const answer = await ask("act", { team_ref: this.team_ref, act_id: next.act_id, act }, AbortSignal.timeout(20_000));
        wait = 500;
        this.answered(next, answer);
      } catch (error) {
        const failed = error instanceof Failed ? error : undefined;
        if (!failed?.retryable) this.refused(next, sentence(error), failed);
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
      this.takeRow(answer.item, answer.position);
    }
    sent.act = asMade(sent.act, answer);
    if (sent.act.do === "lists") {
      for (const { key, name } of answer.lists ?? []) this.named.set(keyFor(name), key);
    }
    for (const name of FRAME) if (name in answer) this.takeFrame(name, answer, answer.position);
    this.unaside();
    this.settle();
    this.changed();
    if (answer.changed && answer.item) this.readAgain([answer.item.id], answer.position);
  }

  private refused(sent: Sent, why: string, failed?: Failed): void {
    if (!this.sent.includes(sent)) return;
    // What stood on a work item that never came is refused with it.
    const gone = (one: Sent) => one === sent || (sent.act.do === "add" && one.id === sent.id);
    const others = this.sent.filter((one) => one !== sent && gone(one));
    this.sent = this.sent.filter((one) => !gone(one));
    this.undoable = this.undoable.filter((one) => !gone(one.sent));
    this.unaside();
    this.changed();
    // An undo wrote nothing that anybody has to choose about: what somebody else has changed since is theirs.
    const isConflict = failed?.reason === "text_changed" && sent.act.do === "edit" && !sent.undoes;
    const conflict = isConflict ? (withIds(sent.act, this.now) as ActOn<"edit">) : undefined;
    const text = sent.undoes ? `This could not be put back. ${why}` : why;
    const act = sent.undoes ? undefined : withIds(sent.act, this.now);
    this.tell({ kind: sent.undoes ? "not undone" : "refused", text, conflict, act, code: failed?.code, id: sent.id && this.now(sent.id) });
    for (const { act } of others) {
      if (act.do === "comment" || act.do === "edit") this.tell({ kind: "refused", text: "Its work item was not added.", act });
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
    this.unaside();
    this.changed();
    this.hurry();
  }

  /** Whether something of this tab's is on its way for a work item. */
  isSending(id: string): boolean {
    return this.sent.some((sent) => sent.done === undefined && sent.id !== undefined && this.now(sent.id) === id);
  }

  /** Lets go of the acts that everything on the page has by now. */
  private settle(): void {
    this.sent = this.sent.filter(({ id, done }) => {
      if (done === undefined) return true;
      if (!id) return false;
      const at = this.now(id);
      const whole = this.wholes.get(at);
      // One that is being read for the first time may be answered as it was before the act.
      return whole ? whole.at < done : this.reading.has(at);
    });
  }
}

/** The act with its words as the board has them: an undo is held against what the server made of them, not what was typed. */
function asMade(act: Act, { item, lists }: ActAnswer): Act {
  if (act.do === "edit" && act.title && item) return { ...act, title: { ...act.title, is: item.title } };
  if (act.do === "rename-list") return { ...act, name: lists?.find(({ key }) => key === act.list)?.name ?? act.name };
  if (act.do === "lists" && lists) return { ...act, lists: lists.map(({ key }) => key) };
  return act;
}

export type { List };
