// One team's board in this tab: what the server last said, with the acts it has not answered yet laid over it.

import type {
  Act, ActAnswer, BoardAnswer, Changes, Comment, Frame, Item, ItemWhole, Limits, List,
} from "../shapes.ts";
import { after, added, frameAfter, idOf, isKeyFor, keyFor, markIn, markOf, placeFor, placeOfNew, said, undo, withIds, type ActOn, type Seen } from "./acts.ts";
import { ask, Failed, outlives, sentence } from "./ask.ts";
import { columns, hasEnded, isByItsList, standsOf, type View } from "./view.ts";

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
  /** The work item that an act of this tab's, or its answer, has just changed. None when somebody else's change came. */
  mine?: string;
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
  /** What puts back what was done, and nothing that was done after it: it is for `undo`. */
  undo?: string | undefined;
  id?: string | undefined;
  /** The page it was done on, for one that was refused: somebody can be on another by then. */
  page?: string | undefined;
  /** It was put back: what it is on can be anywhere, and not on the page. */
  back?: boolean;
  /** Whether the board's own order is what helps. */
  order?: boolean;
}

/** How an act is done that is more than said and done. */
export interface How {
  /** It puts another act back. */
  undoes?: boolean;
  /** The edit it is a part of. An edit can be written more than once, and is told of, and put back, as one. */
  edit?: string;
  /** The page it was done on. */
  page?: string | undefined;
  /** What the page shows of the board: a place is told of among that. */
  view?: View;
  /** The roadmap item that somebody moved: the order alone does not say which of two changed places. */
  moved?: string;
  /** Hears what became of it: nothing when it was done, else why not. True says that a refusal needs no telling any more. */
  heard?(refusal?: Notice): boolean;
}

interface Sent {
  act_id: string;
  act: Act;
  /** The work item it is on: for an add, one that this tab named itself. */
  id: string | undefined;
  at: string;
  since: number;
  /** The place its work item has on the page until the server says which it is. */
  place: string | undefined;
  /** The position the board had after it, once the server answered. */
  done?: number;
  /** Its work item as the server had it when it was sent: what the page showed can have had an act that was then refused. */
  was?: Item | undefined;
  how: How;
  /** It is on its way in a request that arrives even when the page is gone. */
  handed?: boolean;
}

interface Undoable {
  sent: Sent;
  before: Seen;
  /** What the same edit wrote after it. */
  more: Sent[];
  told?: boolean;
}

/** An edit that was left, and that waits for the answer to the one before it. */
interface Waiting {
  edit: string;
  act: ActOn<"edit">;
  /** Has it not come any more. */
  drop(): void;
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
  /** What this tab named a work item, a list or a place, and what the server calls it. */
  private named = new Map<string, string>();
  private undoable: (Undoable | Waiting)[] = [];
  /** How many work items this tab has added. */
  private made = 0;

  private wholes = new Map<string, { item: ItemWhole; at: number }>();
  private laid = new Map<string, { of: ItemWhole; sent: string; whole: ItemWhole }>();
  /** The work items that are open on the page, how many times each, and the position each has to be read at. */
  private open = new Map<string, number>();
  private wanted = new Map<string, number>();
  private reading = new Set<string>();
  readonly missing = new Set<string>();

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

  /** Tells why something was not done that is no act. */
  say(text: string, order: boolean): void {
    this.tell({ kind: "done", text, order });
  }

  private tell(notice: Notice): void {
    for (const listener of this.told) listener(notice);
  }

  /** `mine` is the work item of the act of this tab's that this is of, or of its answer. */
  private changed(mine?: string): void {
    this.lay();
    if (this.shown && mine !== undefined) this.shown.mine = this.now(mine);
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
    this.readAgain([...new Set([...this.wholes.keys(), ...this.open.keys()])], board.position);
  }

  /** The server begins its board's positions anew: nothing from before can be held against what comes. */
  forget(): void {
    this.rows.clear();
    this.frameAt.clear();
    for (const whole of this.wholes.values()) whole.at = -1;
    // What was answered is in whatever is read from now on.
    for (const sent of this.sent) if (sent.done !== undefined) sent.done = 0;
    this.wanted.clear();
    this.missing.clear();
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
    for (const sent of this.sent) {
      const { act, id, at, done } = sent;
      if (done !== undefined) continue;
      if (act.do === "add") {
        const item = added(act, id!, { ...frame, byId }, at, sent.place!);
        byId.set(item.id, item);
        if (item.kind) frame = { ...frame, roadmap: [...frame.roadmap, item.id] };
        continue;
      }
      const item = id ? byId.get(this.now(id)) : undefined;
      if (item) {
        const now = withIds(act, this.now);
        const next = after(item, now, { ...frame, byId, you: this.team?.you });
        // Made anew each time: the places beside it are others once the server has answered for those.
        if (now.do === "move") sent.place = placeFor(now, { byId }, sent.act_id) ?? sent.place;
        if (sent.place !== undefined) next.place = this.now(sent.place);
        if (at > next.updated_at) next.updated_at = at;
        byId.set(item.id, next);
        if (item.kind && hasEnded(item) !== hasEnded(next)) {
          const others = frame.roadmap.filter((other) => other !== item.id);
          frame = { ...frame, roadmap: hasEnded(next) ? others : [...others, item.id] };
        }
      } else frame = frameAfter(frame, withIds(act, this.now));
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
    this.shown = { team_ref: this.team_ref, ...this.team, ...frame, byId, items, unsent };
  }

  /** The id a work item has at the server, for one that this tab named itself; and so for a place it made. */
  now = (id: string): string => this.named.get(id) ?? this.named.get(markIn(id) ?? id) ?? id;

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
      whole = after(whole, act, { ...this.frame, byId: this.shown?.byId ?? new Map(), you: this.team?.you });
      if (act.do === "comment") {
        const you = this.frame.people.find((person) => person.id === this.team?.you);
        const comment: Comment = { at, text: act.text, ...(you ? { by: you.name, by_id: you.id } : {}) };
        whole = { ...whole, comments: [...whole.comments, comment] };
      }
    }
    this.laid.set(id, { of: had.item, sent: key, whole });
    return whole;
  }

  /** Whether it is what the server answered, with nothing laid over it that is on its way. */
  isAsRead = (whole: ItemWhole): boolean => this.wholes.get(whole.id)?.item === whole;

  private readAgain(ids: string[], at: number): void {
    for (const id of ids) {
      const had = this.wholes.get(id);
      const isRead = this.open.has(id) || this.reading.has(id);
      if (!isRead) this.missing.delete(id);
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
        // Only what the board says it does not have is missing. Whatever else went wrong, a sign-in that ran out too, may be over
        // the next time.
        if (error instanceof Failed && error.code === "not_found") {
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
  act(act: Act, how: How = {}): string | undefined {
    if (!this.shown) return undefined;
    const act_id = crypto.randomUUID();
    const id = act.do === "add" ? `new-${act_id}` : idOf(act);
    const place = act.do === "add" ? placeOfNew(++this.made, act_id) : undefined;
    const sent: Sent = { act_id, act, id, at: new Date().toISOString(), since: Date.now(), place, how };
    const before = this.shown;
    const { undoes = false, edit } = how;
    const first = edit === undefined ? undefined : this.editOf(edit);
    if (first && "sent" in first) first.more.push(sent);
    else if (first) this.undoable = this.undoable.map((one) => (one === first ? { sent, before, more: [], told: true } : one));
    else if (!undoes) this.undoable = [...this.undoable.slice(1 - UNDOABLE), { sent, before, more: [] }];
    this.sent.push(sent);
    this.changed(id);
    if (edit === undefined) {
      const { view } = how;
      const among = view && act.do === "move" ? columns(this.shown, view).find(({ list }) => list.key === act.list)?.items : undefined;
      const text = said(withIds(act, this.now), before, this.shown, { among, moved: how.moved && this.now(how.moved) });
      // Nobody had said how it ended, and nothing says so again.
      const isFinal = act.do === "comment" || (act.do === "state" && before.byId.get(this.now(act.id))?.state === "ended");
      this.tell({ kind: "done", text: undoes ? `Put back: ${text}` : text, undo: undoes || isFinal ? undefined : sent.act_id, id: id ?? how.moved, act, back: undoes });
    }
    void this.send();
    return id;
  }

  private editOf = (edit: string): Undoable | Waiting | undefined => this.undoable.find((one) => nameOf(one) === edit);

  /** Tells of an edit that is over and that nothing was written of yet. It can be put back like any other. */
  waitsWith(edit: string, act: ActOn<"edit">, drop: () => void): void {
    if (this.editOf(edit) || !this.shown) return;
    this.undoable = [...this.undoable.slice(1 - UNDOABLE), { edit, act, drop }];
    this.tell({ kind: "done", text: said(act, this.shown, this.shown), undo: edit, id: act.id });
  }
  waitsNoMore(edit: string): void {
    this.undoable = this.undoable.filter((one) => "sent" in one || one.edit !== edit);
  }

  /** Tells of an edit that is over, once, when it has written anything. */
  edited(edit: string): void {
    const last = this.editOf(edit);
    if (!last || !("sent" in last) || last.told || !this.shown) return;
    last.told = true;
    this.tell({ kind: "done", text: said(withIds(last.sent.act, this.now), this.shown, this.shown), undo: edit, id: last.sent.id });
  }

  /** Hears of an edit that was put back, as one act: what was written after it goes on from what is there now. */
  onUndone?: (act: ActOn<"edit">, edit: string) => void;

  /** Puts an act back, the last one that was not refused and not put back yet when none is named. */
  undo(name?: string): void {
    const last = name === undefined ? this.undoable.at(-1) : this.undoable.find((one) => nameOf(one) === name);
    if (!last || !this.shown) return this.tell({ kind: "not undone", text: "There is nothing to undo." });
    this.undoable = this.undoable.filter((one) => one !== last);
    if (!("sent" in last)) {
      last.drop();
      const { act } = last;
      return this.tell({ kind: "done", text: `Put back: ${said(withIds(act, this.now), this.shown, this.shown)}`, id: act.id, back: true });
    }
    const { id, was } = last.sent;
    const act = asOne([last.sent, ...last.more].map(({ act }) => act));
    let before = last.before;
    if (id) {
      // One that this tab had only just added was on the page under the name it had here.
      const had = was ?? before.byId.get(id) ?? before.byId.get(this.now(id));
      if (had) before = { ...before, byId: new Map(before.byId).set(this.now(id), had) };
    }
    const back = undo(withIds(act, this.now), before, this.shown, id && this.now(id));
    if ("not" in back) return this.tell({ kind: "not undone", text: back.not, id });
    const { edit, moved } = last.sent.how;
    for (const one of back.acts) this.act(one, { undoes: true, ...(moved && { moved }) });
    if (edit !== undefined && act.do === "edit") this.onUndone?.(withIds(act, this.now) as ActOn<"edit">, edit);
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
        // A list that the server refused to add is left out of what was done after it.
        if (act.do === "lists") {
          const known = (words: string[]) => words.filter((word) => !isKeyFor(word));
          act = { ...act, was: known(act.was), lists: known(act.lists) };
        }
        const body = { team_ref: this.team_ref, act_id: next.act_id, act };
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
      this.takeRow(answer.item, answer.position);
    }
    sent.act = asMade(sent.act, answer);
    if (sent.act.do === "lists") {
      for (const { key, name } of answer.lists ?? []) this.named.set(keyFor(name), key);
    }
    for (const name of FRAME) if (name in answer) this.takeFrame(name, answer, answer.position);
    this.unaside();
    this.settle();
    this.changed(sent.id);
    if (answer.changed && answer.item) this.readAgain([answer.item.id], answer.position);
    // A server from before part 5 of 579 takes a roadmap item out of its old list by a move alone.
    if (!answer.changed && answer.item && sent.act.do === "state" && isByItsList(answer.item)) {
      this.say(`${answer.item.number} ${answer.item.title} is as it was: it stands in a list from before. Move it with brigade work-item move.`, false);
    }
    sent.how.heard?.();
  }

  private refused(sent: Sent, why: string, failed?: Failed): void {
    if (!this.sent.includes(sent)) return;
    // What came after it and is put back goes to where the work item was before it.
    const had = sent.id && this.rows.get(this.now(sent.id));
    if (had) this.named.set(markOf(sent.act_id), had.item.place);
    // What stood on a work item that never came is refused with it.
    const gone = (one: Sent) => one === sent || (sent.act.do === "add" && one.id === sent.id);
    const others = this.sent.filter((one) => one !== sent && gone(one));
    this.sent = this.sent.filter((one) => !gone(one));
    this.undoable = this.undoable.filter((one) => !("sent" in one) || !gone(one.sent));
    for (const one of this.undoable) if ("sent" in one) one.more = one.more.filter((one) => !gone(one));
    this.unaside();
    this.changed(sent.id);
    // An undo wrote nothing that anybody has to choose about: what somebody else has changed since is theirs.
    const { undoes = false } = sent.how;
    const isConflict = failed?.reason === "text_changed" && sent.act.do === "edit" && !undoes;
    const conflict = isConflict ? (withIds(sent.act, this.now) as ActOn<"edit">) : undefined;
    const text = undoes ? `This could not be put back. ${why}` : why;
    const act = undoes ? undefined : withIds(sent.act, this.now);
    const notice: Notice = { kind: undoes ? "not undone" : "refused", text, conflict, act, page: sent.how.page, code: failed?.code, id: sent.id && this.now(sent.id) };
    if (!sent.how.heard?.(notice)) this.tell(notice);
    for (const { act, how } of others) {
      // The text of an edit that keeps itself is its draft's until it is on the board, and is told of with that.
      if (act.do === "comment" || (act.do === "edit" && !how.heard)) this.tell({ kind: "refused", text: "Its work item was not added.", act });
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

  /** Whether something of this tab's is on its way for a work item, or one kind of act. */
  isSending(id: string, what?: Act["do"]): boolean {
    return this.sent.some((sent) => sent.done === undefined && (!what || sent.act.do === what) && sent.id !== undefined && this.now(sent.id) === id);
  }

  /** Lets go of the acts that everything on the page has by now. */
  private settle(): void {
    this.sent = this.sent.filter(({ act, id, done }) => {
      if (done === undefined) return true;
      if (!id) return false;
      const at = this.now(id);
      // The work under a roadmap item stands otherwise too, and that comes with what changed and not with the answer.
      if (isOfAll(act) && this.rows.get(at)?.item.kind && this.position < done) return true;
      const whole = this.wholes.get(at);
      // One that is being read for the first time may be answered as it was before the act.
      return whole ? whole.at < done : this.reading.has(at);
    });
  }
}

/** Whether an act on a roadmap item says how the work under it stands too. */
const isOfAll = ({ do: is }: Act): boolean => is === "state" || is === "move";

/** The name by which something is put back. */
const nameOf = (one: Undoable | Waiting): string => ("sent" in one ? (one.sent.how.edit ?? one.sent.act_id) : one.edit);

/** What the acts of one edit did, as one act: from what was there before the first to what the last one wrote. */
function asOne(acts: Act[]): Act {
  const [first, last] = [acts[0]!, acts.at(-1)!];
  if (first === last || first.do !== "edit" || last.do !== "edit") return first;
  const text = (field: "title" | "description") => {
    const [from, to] = [first[field], last[field]];
    return from && to ? { [field]: { was: from.was, is: to.is } } : {};
  };
  return { ...first, ...text("title"), ...text("description") };
}

/** The act with its words as the board has them: an undo is held against what the server made of them, not what was typed. */
function asMade(act: Act, { item, lists }: ActAnswer): Act {
  if (act.do === "edit" && act.title && item) return { ...act, title: { ...act.title, is: item.title } };
  if (act.do === "move" && item) return { ...act, place: { back: item.place } };
  if (act.do === "waits" && item) return { ...act, on: item.waits_on ?? [] };
  if (act.do === "rename-list") return { ...act, name: lists?.find(({ key }) => key === act.list)?.name ?? act.name };
  if (act.do === "lists" && lists) return { ...act, lists: lists.map(({ key }) => key) };
  return act;
}

export type { List };
