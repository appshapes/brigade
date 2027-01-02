// A made-up workspace at Trello for the tests (work item 764): three boards or more, of which some come, one can be made there later, and each
// stands by itself once it is here. It answers the requests of one team in the place of the server's one board.

import type { BoardFollowed, BoardLeftThere, BoardThere, BoardTold, FollowedAnswer, Item, LookAnswer, LookAnswers, Person, ReadThere, Requests, Time, UnreadThere } from "../src/shapes.ts";
import { refuse, type Board } from "./board.ts";
import { lookOf, peopleOf, wholeOf } from "./look.ts";

/** A board there. */
export interface There {
  id: string;
  name: string;
  /** How many cards it is said to have, where that is more than it is shown with. */
  size?: number;
  only_reads?: true;
  readers?: ReadThere["readers"];
  public?: true;
  /** It cannot be read at the moment. */
  isOut?: boolean;
}
/** What the server is asked about whoever asks. */
export interface Of {
  you: (board: Board) => Person;
  owns: (board: Board) => void;
  app: () => string;
  version: () => string;
}
type Answers = { [Name in keyof Requests]?: (asks: Requests[Name]["asks"], board: Board) => Requests[Name]["answers"] };

const WORKSPACE = { id: "6b3444be92b17fd207000001", name: "Strait Ferries", link: "https://trello.com/w/straitferries", members: 38 };
const ROOM = 10_000;
const MOST_LOOKED_AT = 12_000;
const idAt = (made: string, nth: number): string => `${Math.floor(Date.parse(made) / 1000).toString(16)}${nth.toString(16).padStart(16, "0")}`;
const NAMES = ["Ferry app", "Quays and signs", "Crew rota", "Shop", "Winter timetable", "Harbour office", "Website", "Customer letters", "Engine room", "Tickets", "Training", "Budget"];
const TITLES = [["Paint the bike lane before the season", "Lights on the ramp for the 6:10", "New sign for the north quay, readable from the road", "Bench with a roof at the south quay"], ["Somebody for the late boat on January 16", "Radio course for whoever is new", "Two more people for the 7:40 on Fridays", "Ada and Per change January 9 and 10"]];

export class WholeThere {
  there: There[];
  /** The boards that Brigade cannot see: it was taken off them, or somebody made them private. */
  readonly unseen = new Set<string>();
  followed: BoardFollowed[] = [];
  others: BoardLeftThere[] = [];
  told: BoardTold[] = [];
  came: FollowedAnswer["came"] = [];
  isAdmin = false;
  /** Whether an owner brought the whole workspace. */
  isWhole = false;
  /** How long after one another the boards come; a board comes whole at once. */
  every = 50;
  /** So many of them come, and no more while a test looks. */
  stopsAt = Infinity;
  /** What the last press said. */
  asked: { name: string; asks: unknown }[] = [];
  letGo = 0;
  /** The colours of the tags there, as the look showed them. */
  private colours: FollowedAnswer["colours"];
  private items = new Map<string, Item[]>();
  private looks = new Map<string, LookAnswer>();

  constructor(boards = 3) {
    this.there = NAMES.slice(0, boards).map((name, nth) => ({ id: idAt(`2026-03-${10 + nth}T08:00:00Z`, nth + 1), name, readers: nth === 0 ? { board: 5 } : nth === 2 ? { board: 3 } : { workspace: WORKSPACE.members } }));
  }

  /** A board that is made there now, which waits for an owner. */
  makes(name: string, since: Time = new Date().toISOString(), made: Time = since): There {
    const one: There = { id: idAt(made, this.there.length + 1), name, readers: { workspace: WORKSPACE.members } };
    this.there.push(one);
    if (this.isWhole) this.others.push({ id: one.id, name, link: `https://trello.com/b/${one.id}`, since });
    return one;
  }

  /** A board that is here, to be changed by a test. */
  on(name: string): BoardFollowed {
    return this.followed.find((one) => one.name === name)!;
  }

  private cardsOf(all: readonly Item[], nth: number): Item[] {
    if (nth === 0) return [...all];
    const titles = TITLES[nth - 1] ?? [`The first thing on ${this.there[nth]!.name}`, "Ask who sees to it"];
    return titles.map((title, at) => ({ ...all[at * 6 % all.length]!, title, id: `${(nth * 100 + at).toString(16).padStart(4, "0")}${all[at]!.id.slice(4)}`, tags: [], comments: at }));
  }

  /** How they would look, which is the example's board with the others beside it. */
  private look(board: Board, ids: readonly string[], answers: LookAnswers, of: Of): LookAnswer {
    const look = lookOf("empty", board, of.you(board).id, of.app(), of.version(), answers);
    const { beside } = look;
    const all = look.board.items;
    const [example] = beside.boards;
    const own = beside.lists;
    const these = this.there.filter(({ id }) => ids.includes(id));
    let read = 0;
    const unread: UnreadThere[] = [];
    const seen = these.filter((one) => {
      const nth = this.there.indexOf(one);
      const size = one.size ?? this.cardsOf(all, nth).length;
      const why = one.isOut ? "unreadable" : size > MOST_LOOKED_AT ? "too_large" : read >= MOST_LOOKED_AT ? "no_room" : undefined;
      if (why) return unread.push({ id: one.id, name: one.name, why }), false;
      read += size;
      return true;
    });
    let room = ROOM;
    beside.room = ROOM;
    beside.boards = seen.map((one): BoardThere => {
      const cards = one.size ?? this.cardsOf(all, this.there.indexOf(one)).length;
      const comes = answers.boards ? answers.boards.includes(one.id) : cards <= room;
      if (comes) room -= cards;
      return { ...example!, id: one.id, name: one.name, comes, cards, ...(one.public && { public: true }) };
    });
    const come = beside.boards.filter(({ comes }) => comes);
    beside.lists = seen.filter(({ id }) => come.some((one) => one.id === id)).flatMap((one) => {
      const nth = this.there.indexOf(one);
      if (nth === 0) return own.map((list) => ({ ...list, board: one.id }));
      return [["To do", "next-up"], ["Doing", "in-progress"]].map(([name, to], at) => {
        const id = `${one.id.slice(0, 8)}${(0xabc00000 + at).toString(16)}00000000`;
        const said = answers.lists?.[id];
        return { board: one.id, id, name: name!, cards: 2, to: said && said !== "new" && "to" in said ? said.to : to!, ...(said === undefined && { by: "meaning" as const }) };
      });
    });
    this.items.clear();
    for (const [at, one] of seen.entries()) {
      const nth = this.there.indexOf(one);
      const items = this.cardsOf(all, nth).map((item, number) => ({ ...item, number: nth * 100 + number + 1, number_there: number + 1, board_there: one.name, ...(nth > 0 && { list: beside.lists.filter(({ board }) => board === one.id)[number % 2]?.to ?? item.list }) }));
      if (beside.boards[at]!.comes) this.items.set(one.id, items);
    }
    look.board.items = [...this.items.values()].flat();
    if (come.length > 1) beside.numbers_anew = true;
    look.readings = seen.map(({ id }) => `read ${id}`);
    const only_reads = seen.filter((one) => one.only_reads).map(({ id }) => id);
    return { ...look, ...(unread.length > 0 && { unread }), ...(only_reads.length > 0 && { only_reads }) };
  }

  /** What is true of the board while it is here. */
  private stands(one: BoardFollowed): BoardFollowed {
    const there = this.there.find(({ id }) => id === one.id);
    const now = Date.now();
    const { only_reads: _, ...others } = one;
    return { ...(one.is === "here" && !one.paused && !one.cut && { read: new Date(now - 20_000).toISOString() }), ...others, ...(there?.only_reads && { only_reads: true }) };
  }

  /** Has the boards come, one after the other. */
  private comes(board: Board, look: LookAnswer): void {
    const next = this.followed.find((one) => one.is === "arriving" && !one.held);
    if (!next || this.followed.filter(({ is }) => is === "here").length >= this.stopsAt) return;
    const items = this.items.get(next.id) ?? [];
    board.took({ lists: look.board.lists, people: peopleOf(look), items: items.map((item) => wholeOf(item, { id: next.id, name: next.name, tool: "trello" }, look.beside.people)) });
    Object.assign(next, { is: "here", cards: items.length });
    delete next.of;
    const at = new Date().toISOString();
    this.told = [{ id: next.id, tool: "trello", name: next.name, is: "came", by: next.by, at, items: items.length, ...(this.isWhole && { with: { workspace: WORKSPACE.name, since: next.since } }) }, ...this.told.filter(({ id }) => id !== next.id)];
    setTimeout(() => this.comes(board, look), this.every).unref();
  }
  /** Goes on where it stopped. */
  goesOn(board: Board): void {
    this.stopsAt = Infinity;
    for (const look of this.looks.values()) this.comes(board, look);
  }

  answers(of: Of): Answers {
    const isOn = (id: string): BoardFollowed => this.followed.find((one) => one.id === id) ?? refuse("conflict", "not_followed", "This team does not follow that board any more. Bring it again.");
    const act = (board: Board) => ({ by: of.you(board).id, since: new Date().toISOString() });
    /** Of the owner's: whoever is none is refused, and a test can ask what was pressed. */
    const owned = <Name extends keyof Requests>(name: Name, does: (asks: Requests[Name]["asks"], board: Board) => Requests[Name]["answers"]) => ({
      [name]: (asks: Requests[Name]["asks"], board: Board) => {
        of.owns(board);
        this.asked.push({ name, asks });
        return does(asks, board);
      },
    });
    const left = (): There[] => this.there.filter(({ id }) => !this.followed.some((one) => one.id === id));
    return {
      ...owned("from-trello", () => ({
        mail_address: "brigade@ferry.example", is_alone: true, seen_seconds: 4,
        boards: this.there.map(({ id, name }) => ({ id, name, workspace: WORKSPACE.name, of: WORKSPACE.id, by: "Kim Ortiz", at: "2026-12-30T10:00:01Z" })),
        workspaces: [{ ...WORKSPACE, by: "Kim Ortiz", at: new Date(Date.now() - 20_000).toISOString(), ...(this.isAdmin && { is_admin: true as const }) }],
        here: this.there.filter((one) => !left().includes(one)).map(({ id, readers = "workspace", only_reads }) => ({ id, readers, ...(only_reads && { only_reads }) })),
      })),
      ...owned("look", (asks, board) => {
        const ids = "workspace" in asks ? left().map(({ id }) => id) : "boards" in asks ? asks.boards : asks.readings.map((one) => one.replace("read ", ""));
        if (ids.length === 0 || !ids.every((id) => this.there.some((one) => one.id === id))) return refuse("conflict", "not_seen", "Brigade does not see that board any more. Look for it again. If it does not show up, add Brigade to it on Trello once more.");
        const { members, ...others } = WORKSPACE;
        return { ...this.look(board, ids, asks.answers ?? {}, of), ...("workspace" in asks && { workspace: { ...others, members, ...(this.isAdmin && { is_admin: true as const }) } }) };
      }),
      ...owned("bring", ({ readings, answers = {}, workspace, seen = [] }, board) => {
        const ids = readings.map((one) => one.replace("read ", ""));
        const look = this.look(board, ids, answers, of);
        this.looks.set(ids.join(), look);
        this.colours = look.beside.colours;
        const come = look.beside.boards.filter(({ comes }) => comes);
        const by = act(board);
        if (workspace) {
          this.isWhole = true;
          this.others = left().filter(({ id }) => seen.includes(id) && !come.some((one) => one.id === id)).map(({ id, name }) => ({ id, name, link: `https://trello.com/b/${id}`, since: by.since, left: by }));
        }
        this.others = this.others.filter(({ id }) => !come.some((one) => one.id === id));
        this.followed.push(...come.map(({ id, name }) => ({ id, name, link: `https://trello.com/b/${id}`, ...by, is: "arriving" as const, cards: 0, of: this.items.get(id)?.length ?? 0, ...(come.length > 1 && { anew: true as const }) })));
        this.followed.sort((a, b) => (a.id < b.id ? -1 : 1));
        setTimeout(() => this.comes(board, look), this.every).unref();
        return { boards: come.map(({ id }) => id) };
      }),
      followed: (_, board) => {
        const isOwner = (() => {
          try {
            return of.owns(board), true;
          } catch {
            return false;
          }
        })();
        const { followed, others, told, came = [] } = this;
        return structuredClone({
          workspace: followed.length > 0 ? WORKSPACE.name : "", now: new Date().toISOString(), boards: followed.map((one) => this.stands(one)), let_go: this.letGo, told,
          ...(came.length > 0 && { came }),
          ...(followed.length > 0 && { link: WORKSPACE.link, ...(this.colours && { colours: this.colours }) }),
          ...(this.isWhole && followed.length > 0 && { is_whole: true as const, ...(isOwner && { mail_address: "brigade@ferry.example" }), ...(this.isAdmin && { is_admin: true as const }), ...(isOwner && others.length > 0 && { others }) }),
        });
      },
      ...owned("leave-there", ({ boards }, board) => {
        for (const one of this.others) if (boards.includes(one.id) && !one.left) one.left = act(board);
        return { left: true };
      }),
      ...owned("pause", ({ board: id, is_paused }, board) => {
        const one = isOn(id);
        if (is_paused) one.paused = act(board);
        else delete one.paused;
        return { paused: is_paused };
      }),
      ...owned("write-back", ({ board: id, is_on }, board) => {
        const one = isOn(id);
        if (is_on && this.there.some((there) => there.id === id && there.only_reads)) return refuse("conflict", "board_only_reads", "Brigade may only look at this board on Trello. An admin of the board there can let it change things.");
        if (is_on) one.writes = act(board);
        else delete one.writes, delete one.new_work;
        return { writes: is_on };
      }),
      ...owned("new-work", ({ board: id, is_on }, board) => {
        const one = isOn(id);
        for (const other of this.followed) if (is_on || other === one) delete other.new_work;
        if (is_on) one.new_work = act(board);
        return { new_work: !!is_on };
      }),
      ...owned("files-come", ({ board: id, says }, board) => {
        const { files } = isOn(id);
        if (files && says !== "seen") Object.assign(files, { is: says === "no" ? "no" : "yes", ...act(board) });
        return { board: id };
      }),
      ...owned("take-back", ({ board: id }) => {
        if (this.unseen.has(id)) refuse("conflict", "not_there", "Brigade is not on that board on Trello. Add it there first.");
        delete isOn(id).cut;
        return { is: "here" };
      }),
      ...owned("let-go", ({ board: id }, board) => {
        const one = isOn(id);
        const by = act(board);
        this.followed = this.followed.filter((other) => other !== one);
        this.letGo += one.cards;
        this.told = [{ id, tool: "trello", name: one.name, is: "let_go", by: by.by, at: by.since, items: one.cards }, ...this.told.filter((told) => told.id !== id)];
        if (this.isWhole) this.others.push({ id, name: one.name, link: one.link, since: by.since, left: by, ...(one.cards > 0 && { stayed: one.cards }) });
        return { let_go: true };
      }),
    };
  }
}
