// A server that stands in for Brigade's while the app is built: it answers every request of `src/shapes.ts` from boards
// in memory, and does on request what a real one does seldom. Nothing of it is in a release.
//
//   node standin/server.ts [--port 8790] [--sessions 4000]
//
// `--sessions` has made-up sessions change the boards every so many milliseconds; 0 has none. The tests start it themselves.

import { createHash } from "node:crypto";
import { createServer, type IncomingMessage, type Server, type ServerResponse } from "node:http";
import type { AddressInfo } from "node:net";
import { parseArgs } from "node:util";
import { gzipSync } from "node:zlib";
import type { Act, ActAnswer, BoardAtTrello, BoardFollowed, BoardTold, CameIn, CopiesHere, DoorRequests, FilesCome, FollowedAnswer, FromJiraAnswer, FromTrelloAnswer, HangsThere, Held, Invitation, LinkAnswer, LookAnswer, LookAnswers, MayWriteAnswer, MeAnswer, Once, OwnerSince, OwnerTold, OwnerWaits, PeopleAnswer, Person, Refusal, Requests, SendsTo, ShownLists, StayThere, Switch, TeamPicture, Trials, TrialsAnswer, TypeThere } from "../src/shapes.ts";
import { build, type Built } from "../build.ts";
import { Board, checked, oneLine, Refused, refuse } from "./board.ts";
import { berths } from "./berths.ts";
import { lookOf, peopleOf, wholeOf, type Followed, type LookName, type SpaceName } from "./look.ts";
import { WholeThere } from "./whole.ts";
import { CAP, LARGE, OURS, dice, made, session } from "./made.ts";

export const TEAMS = {
  ours: "7c1d1c1e-0b7f-4d0e-9a34-3f0a2f7f5a10",
  large: "0d9e2f70-55a1-4a7c-8f0e-6f2c1b9d3a44",
  cap: "a4b8c3d2-9e1f-4b6a-8c7d-5e2f1a0b9c88",
  looks: "3e6f1b20-4c7d-4a5e-9b18-2d0c7f6a8e31",
};

const POLICY =
  "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self' data:; font-src 'self'; base-uri 'none'; " +
  "form-action 'none'; frame-ancestors 'none'";

/** What the next requests meet, and what the tests ask after. */
interface Switches {
  /** The boards that the switch of Trello says changes go to, in the place of the one that is followed. */
  sends?: SendsTo[];
  /** A yes for each of these is refused its end. */
  sendsOn?: Set<string>;
  /** Refuses the next act. */
  refuse?: Refusal | undefined;
  /** Refuses every request of a name, for as long as it is here. */
  failing: Map<string, Refusal>;
  /** Does the next act, and loses its answer on the way. */
  lose: boolean;
  /** Answers nothing at all. */
  down: boolean;
  /** Holds every answer to an act for so many milliseconds. */
  slow: number;
  /** What the answer to an act that comes now waits for. */
  held?: Promise<void> | undefined;
  /** Holds what changed for so many milliseconds, so that the answer to an act is there before it, as the server's own is. */
  late: number;
  signedOut: boolean;
  /** Who is signed in, when it is not the one who was. */
  account?: MeAnswer["account"] | undefined;
  /** What the server says its build of the app is, when it is not the one it serves. */
  app?: string | undefined;
  /** Which version of Brigade the server says it is. */
  version: string;
  /** What the pages before the board are answered: whom somebody signs in with, what a link is, and what a provider sent back. */
  door: { providers: DoorRequests["providers"]["answers"]["providers"]; links: Map<string, LinkAnswer | Refusal>; said?: object | undefined };
  /** The teams that let the person go. */
  letGo: Set<string>;
  /** The teams' own pictures, in base64. */
  pictures: Map<string, string>;
  /** For whom each feature in trial is on, by the team and the feature: everybody, or these people. */
  trials: Map<string, "everybody" | string[]>;
  /** Which made-up board of another tool there is to look at. With none, nobody hears of that feature, as on a server with no account there. */
  look?: LookName;
  /** A made-up workspace there, which answers in the place of that board. */
  whole?: WholeThere;
  /** What Trello has for a team, beside the board of `look`. */
  trello: Partial<FromTrelloAnswer>;
  /** What new work can become in the space at Jira. */
  typesThere?: TypeThere[];
  /** What is told of the space at Jira that a team waits for. With none, nobody hears of that feature, as on a server with no account there. */
  jira?: (Omit<Partial<FromJiraAnswer>, "key"> & { key?: string | undefined; /** Why nothing can be changed there. */ may_write?: MayWriteAnswer["bar"] }) | undefined;
  /** How that space would look here, and what was asked for of it, one after the other. */
  spaceLook?: SpaceName;
  /** What hangs on its work items, in place of what hangs there in the example. */
  hangs?: HangsThere["files"];
  /** What becomes of the work items here that somebody copied from that space before; and what was ticked each time they were looked at again. */
  copies?: CopiesHere;
  copiesAsked: string[][];
  spaceAsks: (Requests["look"]["asks"] | Requests["bring"]["asks"])[];
  /** The most bytes of a file that the server takes. With none it keeps no files, and nobody hears of that feature. */
  fileBytes?: number;
  /** How often a look is answered with how far the reading is. */
  reading: number;
  /** How many cards of a board come at once, and how long after one another: the server is stopped with none. */
  brings: { cards: number; every: number; /** So many are here and no more while a test looks: a moment between two of them is not one that a test can count on. */ stopsAt?: number | undefined; /** Why it does not go on. */ held?: Held | undefined; /** How long it is at work on letting go. */ leaves?: number };
  /** How a board stands that is here, beside that it was read a moment ago. */
  stands: Partial<BoardFollowed>;
  /** The boards that are here beside it. */
  others?: BoardFollowed[];
  /** The colours of its labels there. */
  colours?: Record<string, string>;
  /** The name for a list that the page said last it has. */
  had?: string | undefined;
  /** What came from there since. */
  came: CameIn[];
  /** What is to be done there before it can be brought back. */
  /** Whether the next word of who somebody there is is refused. */
  refusesWho?: boolean;
  unready?: "not_there" | "elsewhere" | "not_shown" | undefined;
  /** Why nothing can be written there. */
  noWrite?: keyof typeof NO_WRITE | undefined;
  /** Whether the server has nothing more of what it read. */
  forgets?: boolean;
  /** What becomes of the lists here just before the next press, which is refused for it. */
  listsChange?: (() => void) | undefined;
  /** Where the lists go, as the last press said it. */
  shown?: ShownLists | undefined;
  /** What stays there of the files, beside what the example has. */
  stay?: StayThere[];
  /** What a press on "Bring it here" said with it. */
  answers?: LookAnswers | undefined;
  /** Whoever looks made each team. */
  owns?: boolean;
  /** Who was made an owner beside whoever made a team, and since when, by the team and the person. */
  owners: Map<string, OwnerSince>;
  /** Whoever made a team and owns it no more, by the same. */
  ownersPast: Set<string>;
  /** The computer that owns each team too, and is nobody's yet. */
  ownerWaits?: OwnerWaits | undefined;
  /** What whoever looks is told of the owners, by the team. */
  ownersTold: Map<string, OwnerTold[]>;
  sessions: number;
  /** Whoever reads is here for the first time, and has put nothing away. */
  isFirst?: boolean;
  /** The teams are moving in, and so many computers of their members have arrived and wait for the owner. */
  moving?: number;
}

export interface StandIn {
  address: string;
  boards: Map<string, Board>;
  switches: Switches;
  /** How many requests came by name, since the start. */
  asked: Map<string, number>;
  /** What came and is not answered yet, by the end of its address. */
  open(): string[];
  /** Knows no more by which link a browser came: ten minutes are over. */
  forgets(): void;
  close(): Promise<void>;
}

export interface Options {
  port?: number;
  sessions?: number;
  cap?: boolean;
  /** Has the board that is written by hand too, and first. */
  looks?: boolean;
  built?: Built;
}

export async function standIn(options: Options = {}): Promise<StandIn> {
  const built = options.built ?? (await build());
  const boards = new Map(
    [
      ...(options.looks ? [berths(TEAMS.looks)] : []),
      made(TEAMS.ours, "harbour", OURS, 7),
      made(TEAMS.large, "lantern", LARGE, 11),
      ...(options.cap ? [made(TEAMS.cap, "breakwater", CAP, 13)] : []),
    ].map((board) => [board.ref, board]),
  );
  const invitations = new Map<string, Invitation[]>();
  const removed = new Set<string>();
  const switches: Switches = { failing: new Map(), lose: false, down: false, slow: 0, late: 0, signedOut: false, letGo: new Set(), pictures: new Map(), trials: new Map(), owners: new Map(), ownersPast: new Set(), ownersTold: new Map(), trello: {}, spaceAsks: [], copiesAsked: [], reading: 0, brings: { cards: 8, every: 100 }, stands: {}, came: [], version: "0.74.0", sessions: options.sessions ?? 0,
    door: { providers: [{ name: "google", title: "Google" }, { name: "microsoft", title: "Microsoft", work_only: true }], links: new Map() },
  };
  const asked = new Map<string, number>();
  const you = (board: Board): Person => board.people[0]!;
  // Two are somebody else's teams, while there is somebody else in them, and the others are the reader's own.
  const maker = (board: Board): Person => (!switches.owns && [TEAMS.ours, TEAMS.looks].includes(board.ref) && board.people[1]) || you(board);

  const isOwners = (board: Board, id: string): boolean => switches.owners.has(`${board.ref} ${id}`) || (id === maker(board).id && !switches.ownersPast.has(`${board.ref} ${id}`));

  const offered = () => TRIALS.filter(({ name }) => (name === "trello" ? switches.look : name === "jira" ? switches.jira : name === "files" ? switches.fileBytes : true));

  /** The switches as the team's owner is told of them: whoever was removed is off every list. */
  const switchesOf = (board: Board): TrialsAnswer => {
    if (!isOwners(board, you(board).id)) throw new Refused({ code: "unauthorized", message: "Only an owner of the team can do that.", retryable: false, details: { reason: "not_owner" } });
    return {
      team_ref: board.ref,
      trials: offered().map((trial) => {
        const on = switches.trials.get(`${board.ref} ${trial.name}`);
        const left = Array.isArray(on) ? on.filter((id) => !removed.has(`${board.ref} ${id}`)) : [];
        const { writes, files } = switches.stands;
        const goes = trial.name === "files" && writes && files?.is !== "no" && (on !== "everybody" || files?.goes?.since) && isFollowed(board).boards.some(({ is }) => is === "here");
        const there = thereOf(board);
        const sends = trial.name === there.tool && writes && (switches.sends ?? isFollowed(board).boards.filter(({ is }) => is === "here")).length > 0;

        return { ...trial, ...(sends && { sends_to: switches.sends ?? [{ id: there.id, name: there.name, ...(switches.stands.went && { went: switches.stands.went }) }] }), ...(goes && { goes_to: [{ id: THERE.id, name: THERE.name }] }), ...(on === "everybody" ? { is: on } : left.length ? { is: "some", people: left } : { is: "off" }) };
      }),
    };
  };
  /** What is on for whoever reads. */
  const onFor = (board: Board): { trials?: Trials } => {
    const on = offered().flatMap(({ name }) => {
      const on = switches.trials.get(`${board.ref} ${name}`);
      return on === "everybody" ? [[name, on]] : on?.includes(you(board).id) ? [[name, "some"]] : [];
    });
    return on.length ? { trials: Object.fromEntries(on) as Trials } : {};
  };

  /** Refuses whoever is not the owner of a team that has Trello on. */
  const ownersTrello = (board: Board): void => {
    if (!isOwners(board, you(board).id)) throw new Refused({ code: "unauthorized", message: "Only an owner of the team can do that.", retryable: false, details: { reason: "not_owner" } });
    if (!switches.look || !onFor(board).trials?.trello) refuse("not_found", "not_on", "This page is not on for you.");
  };

  const ownersJira = (board: Board): void => {
    if (!isOwners(board, you(board).id)) throw new Refused({ code: "unauthorized", message: "Only an owner of the team can do that.", retryable: false, details: { reason: "not_owner" } });
    if (!switches.jira || !onFor(board).trials?.jira) refuse("not_found", "not_on", "This page is not on for you.");
  };
  /** Each reading goes with what was said of what ends work, as the server has it: a look by a reading never says it again. */
  const readings = new Map<string, string[] | undefined>();
  const lookAtSpace = (asks: Requests["look"]["asks"], board: Board): Requests["look"]["answers"] => {
    ownersJira(board);
    switches.spaceAsks.push(asks);
    const [by] = "readings" in asks ? asks.readings : [];
    if (by !== undefined && !readings.has(by)) return refuse("conflict", "read_again", "Brigade does not have what it read of that space any more. Look at it again.");
    if ("boards" in asks && asks.boards[0] !== switches.jira!.space?.id) return refuse("conflict", "not_seen", "Brigade does not see that space any more. Look for it again.");
    if (by === undefined && switches.reading > 0) return { still_reading: { cards: 1000 * switches.reading-- } };
    const look = lookOf(switches.spaceLook ?? "epics", board, you(board).id, switches.app ?? built.app, switches.version, asks.answers);
    // The example is the first space; the one that was found beside it has the same work.
    const space = isFollowed(board).boards.length > 0 ? switches.jira!.space : undefined;
    if (space) for (const one of look.beside.boards) Object.assign(one, { id: space.id, name: space.name });
    if (space && look.beside.there!.key) look.beside.there!.key = look.beside.there!.key.replace(/^[A-Z]+/, space.key);
    const dropped = by !== undefined ? readings.get(by) : "boards" in asks ? asks.dropped : undefined;
    const its = by ?? `reading ${readings.size}`;
    look.readings = [its];
    readings.set(its, dropped);
    if (dropped) for (const end of look.beside.there!.ends) end.is_dropped = dropped.includes(end.id);
    look.beside.there!.administers = !!switches.jira!.administers;
    if (switches.hangs) look.beside.hangs = { files: switches.hangs };
    if (switches.copies) {
      const { differ, ...copies } = switches.copies;
      for (const one of look.beside.boards) if (one.comes) one.known = (one.known ?? 0) + copies.open;
      look.beside.copies = { ...copies, differ: differ.map((one) => ({ ...one, same: asks.answers?.same?.[one.id] === one.here[0]!.title })) };
    }
    return look;
  };

  const followed = new Map<string, FollowedAnswer>();
  /** What the team follows, or what it would: a board of Trello, or the space of Jira that somebody found. */
  const thereOf = (board: Board): Followed => {
    const [one] = isFollowed(board).boards;
    return one?.tool === "jira" ? { id: one.id, name: one.name, tool: "jira" } : { id: THERE.id, name: THERE.name, tool: "trello" };
  };
  /** Refuses whoever is not the owner of a team that has the tool on which it follows, and an act that names the other one. */
  const ownersOf = (board: Board, { tool }: { tool?: "jira" }): void => {
    (tool === "jira" ? ownersJira : ownersTrello)(board);
    if (isFollowed(board).boards.length > 0 && thereOf(board).tool !== (tool ?? "trello")) refuse("not_found", "not_on", "This page is not on for you.");
  };
  /** One of the boards beside the first, which an act names by its id. */
  const besideIt = (id: string | undefined): BoardFollowed | undefined => switches.others?.find((one) => one.id === id);
  /** How the first stands now, or the one beside it. */
  const stand = (beside: BoardFollowed | undefined, is: typeof switches.stands) => {
    if (beside) switches.others = switches.others!.map((one) => (one === beside ? (is as BoardFollowed) : one));
    else switches.stands = is;
  };
  const isFollowed = (board: Board) => followed.get(board.ref) ?? { workspace: "", now: "", boards: [], let_go: 0 };
  /** What the team is told of a board there from now on, by whoever looks. */
  const tells = (board: Board, was: "arriving" | "leaving", items: number): BoardTold[] => {
    const { told: [had] = [] } = isFollowed(board);
    const is = was === "leaving" ? "let_go" : had?.is === "let_go" ? "came_again" : "came";
    return [{ ...thereOf(board), is, by: you(board).id, at: new Date().toISOString(), items }];
  };
  /** Puts a board's cards on the team's, some at a time, as the server goes on by itself. */
  const comes = (board: Board, look: LookAnswer): void => {
    const there = thereOf(board);
    const one = isFollowed(board).boards.find(({ id }) => id === there.id);
    if (one?.is !== "arriving") return;
    const { every, held, stopsAt = Infinity } = switches.brings;
    const cards = held ? 0 : Math.min(switches.brings.cards, stopsAt - one.cards);
    const left = look.board.items.filter(({ id }) => !board.held.has(id));
    one.of = look.board.items.length;
    if (one.cards === 0) board.took({ lists: look.board.lists, people: peopleOf(look) });
    if (cards > 0) board.took({ items: left.slice(0, cards).map((item) => wholeOf(item, there, look.beside.people)) });
    one.cards = look.board.items.filter(({ id }) => board.held.has(id)).length;
    if (one.cards === one.of) return (isFollowed(board).told = tells(board, "arriving", one.cards)), delete one.of, void (one.is = "here");
    setTimeout(comes, every, board, look).unref();
  };

  /** The example's board as `THERE`: what is looked at, brought and followed has one id, as at the server. */
  const looked = (board: Board, answers?: LookAnswers): LookAnswer => {
    const look = lookOf(switches.look!, board, you(board).id, switches.app ?? built.app, switches.version, answers);
    return JSON.parse(JSON.stringify(look).replaceAll(look.beside.boards[0]!.id, THERE.id)) as LookAnswer;
  };

  /** Who is signed in. */
  const account = (): MeAnswer["account"] => switches.account ?? { id: "a1", provider: "google", name: "Kim Ortiz", address: "kim@example.com" };

  const answers: {
    [Name in keyof Requests]: (
      asks: Requests[Name]["asks"],
      board: Board,
      ended: AbortSignal,
    ) => Requests[Name]["answers"] | Promise<Requests[Name]["answers"]>;
  } = {
    me: ({ pictures, team_ref }) => ({
      ...(switches.fileBytes && { file_bytes: switches.fileBytes }),
      // The server keeps nothing of somebody whom every team let go but that they were there.
      account: [...boards.keys()].every((ref) => switches.letGo.has(ref)) ? ({ id: account().id } as MeAnswer["account"]) : account(),
      ...(switches.letGo.size > 0 && { left: [...boards.values()].flatMap(({ ref, name }) => (switches.letGo.has(ref) ? { team_ref: ref, team_name: name } : [])) }),
      teams: [...boards.values()].filter(({ ref }) => !switches.letGo.has(ref)).map((board) => ({
        team_ref: board.ref, team_name: board.name, person_id: you(board).id, name: you(board).name,
        owner: isOwners(board, you(board).id), ...(switches.ownersTold.get(board.ref)?.length && { owners_told: switches.ownersTold.get(board.ref)! }), stars: starsOf(board), put_away: awayOf(board), notes_away: notesAwayOf(board), ...onFor(board),
        ...(switches.pictures.has(board.ref) && { picture: pictured(switches.pictures.get(board.ref)!, (hash) => !!pictures && !pictures.includes(hash) && (team_ref ?? board.ref) === board.ref) }),
      })),
    }),
    board: (_, board) => board.board(you(board).id, switches.app ?? built.app, switches.version),
    item: ({ id }, board) => board.item(id),
    changes: async ({ after, sessions, wait_seconds }, board, ended) => {
      const changes = await board.changes(after, Math.min(30, wait_seconds), you(board).id, switches.app ?? built.app, () => switches.version, ended, sessions);
      if (switches.late > 0) await new Promise((over) => setTimeout(over, switches.late));
      return changes;
    },
    search: ({ query }, board) => board.search(query),
    project: ({ id }, board) => board.project(id),
    "project-since": ({ id, since }, board) => board.projectSince(id, since),
    written: ({ from, until }, board) => (onFor(board).trials?.timeline ? board.written(from, until) : refuse("not_found", "not_on", "This page is not on for you.")),
    look: (asks, board) => {
      if (asks.tool === "jira") return lookAtSpace(asks, board);
      ownersTrello(board);
      if ("readings" in asks && switches.forgets) return (switches.forgets = false), refuse("conflict", "read_again", "Brigade does not have what it read of that board any more. Look at it again.");
      if ("workspace" in asks || ("boards" in asks && !asks.boards.includes(THERE.id))) return refuse("conflict", "not_seen", "Brigade does not see that board any more. Look for it again. If it does not show up, add Brigade to it on Trello once more.");
      if ("boards" in asks && switches.reading > 0) return { still_reading: { cards: 1000 * switches.reading-- } };
      const look = looked(board, asks.answers);
      look.beside.hangs?.files?.stay?.push(...(switches.stay ?? []));
      return look;
    },
    "from-trello": ({ another, had }, board) => {
      ownersTrello(board);
      switches.had = had;
      return { mail_address: "brigade@ferry.example", is_alone: true, boards: [THERE], seen_seconds: 4, ...switches.trello, ...(another && { word: switches.trello?.word ?? "ferry-4M7X" }) };
    },
    "from-jira": ({ key = switches.jira?.key, another, space: back }, board) => {
      ownersJira(board);
      switches.jira ??= {};
      if (another) switches.jira = { code: "ferry-4M7X" }, key = undefined;
      // One that is here is asked for by its id, and the answer names no key.
      else if (back) key = undefined;
      else if (key !== switches.jira.key) switches.jira.key = key?.trim().match(/^[a-z][a-z0-9_]+(?=-|$)/i)?.[0].toUpperCase();
      const { space, administers, code = "ferry-7Q2K", key: now, may_write: _, ...others } = switches.jira;
      const site = "strait-ferries.example";
      const has = [...isFollowed(board).boards.map((one) => ({ ...one, ...switches.stands })), ...(isFollowed(board).boards.length > 0 ? (switches.others ?? []) : [])];
      // As at the server, nothing but the site stands beside either of the two.
      const here = back || another ? undefined : has.find(({ space: its }) => now && its?.key?.replace(/-\d+$/, "") === now);
      if (here) return { site, here: { id: here.id, name: here.name } };
      if (!back && has.length >= 10) return { site, most: 10 };
      const there = { site, account: { name: "Brigade", address: "brigade-4k2m9x7qpd@serviceaccount.example" } };
      return space ? { ...there, space, ...(administers && { administers }) } : { ...there, code, ...(back ? { for_seconds: 0, seen_seconds: 4 } : now && { key: now, for_seconds: 0, seen_seconds: 4 }), ...others };
    },
    bring: (asks, board) => {
      const { answers, shown } = asks;
      if (asks.tool === "jira") {
        ownersJira(board);
        switches.spaceAsks.push(asks);
        const { id, name, key } = switches.jira!.space!;
        if (isFollowed(board).boards.length > 0) {
          if (isFollowed(board).boards[0]!.id !== id) (switches.others ??= []).push({ tool: "jira", id, name, link: `https://strait-ferries.example/browse/${key}`, by: you(board).id, since: new Date().toISOString(), is: "here", cards: 4, space: { key: `${key}-13`, for_some: 0, hidden: 0 }, read: new Date().toISOString() });
          return { boards: [id] };
        }
        const look = lookOf(switches.spaceLook ?? "epics", board, you(board).id, switches.app ?? built.app, switches.version, answers);
        const { numbers_from, there } = look.beside;
        const one: BoardFollowed = { tool: "jira", id, name, link: `https://${there!.site}/browse/${key}`, by: you(board).id, since: new Date().toISOString(), is: "arriving", cards: 0 };
        followed.set(board.ref, { ...isFollowed(board), workspace: there!.site, now: "", boards: [one], ...(numbers_from && { numbers_from: [numbers_from] }) });
        comes(board, look);
        return { boards: [id] };
      }
      ownersTrello(board);
      switches.shown = shown;
      switches.answers = answers;
      if (switches.forgets) return (switches.forgets = false), refuse("conflict", "read_again", "Brigade does not have what it read of that board any more. Look at it again.");
      if (switches.listsChange) return switches.listsChange(), (switches.listsChange = undefined), refuse("conflict", "lists_changed", "The lists here have changed since you looked, so nothing has come yet. Look at it again.");
      if (switches.trello.boards?.length === 0) return refuse("conflict", "another_workspace", "This team follows Strait Ferries already, and it can follow one workspace. Let go of its boards first.");
      // A second press changes nothing of one that is on its way or here.
      if (isFollowed(board).boards.length > 0) return { boards: [THERE.id] };
      const look = looked(board, answers);
      const one = { id: THERE.id, name: THERE.name, link: "https://trello.com/b/MadeUp", by: you(board).id, since: new Date().toISOString(), is: "arriving", cards: 0 };
      followed.set(board.ref, { ...isFollowed(board), workspace: THERE.workspace!, now: "", boards: [one], let_go: 0, ...(look.beside.numbers_from && { numbers_from: [look.beside.numbers_from] }) });
      comes(board, look);
      return { boards: [THERE.id] };
    },
    followed: (_, board) => {
      const { brings: { held }, came, colours } = switches;
      const { boards, ...others } = structuredClone(isFollowed(board));
      const now = Date.now();
      const stands = { read: new Date(now - 20_000).toISOString(), ...switches.stands };
      return {
        ...others, now: new Date(now).toISOString(), ...(boards[0]?.tool === "jira" && { most: 10 }), ...(boards.length > 0 && came.length > 0 && { came }), ...(boards.length > 0 && colours && { colours }),
        boards: boards.map((one) => (one.is === "here" ? { ...one, cards: one.cards + (stands.archived?.here ?? 0), ...stands } : held && one.is === "arriving" ? { ...one, held } : one)).concat(boards.length > 0 ? (switches.others ?? []) : []),
      };
    },
    pause: ({ is_paused, ...asks }, board) => {
      ownersOf(board, asks);
      const beside = besideIt(asks.board);
      if (beside) {
        if (is_paused) beside.paused = { by: you(board).id, since: new Date().toISOString() };
        else delete beside.paused;
        return { paused: is_paused };
      }
      const { paused: _, ...others } = switches.stands;
      switches.stands = is_paused ? { ...others, paused: { by: you(board).id, since: new Date().toISOString() } } : others;
      return { paused: is_paused };
    },
    "files-come": ({ says, tool }, board) => {
      if (tool === "jira") ownersJira(board);
      else ownersTrello(board);
      const { files } = switches.stands;
      if (!files) return refuse("conflict", "not_followed", "No board of that name comes here.");
      const now = Date.now();
      if (says === "seen") {
        if (files.is === "unsaid") Object.assign(files, { is: "seen", begins: new Date(now + 24 * 60 * 60_000).toISOString() });
      } else {
        const { begins: _, goes, stays, ...others } = files;
        const act = { by: you(board).id, since: new Date(now).toISOString() };
        const of = goes ?? stays ?? {};
        switches.stands.files = {
          ...(says === "go" ? { ...others, ...(files.begins && { begins: files.begins }) } : { ...others, is: says === "both" ? "yes" : says, ...act }),
          ...(switches.stands.writes && (says === "no" ? { stays: of } : { goes: says === "both" || says === "go" ? { ...of, ...act } : of })),
        };
      }
      return { board: thereOf(board).id };
    },
    "may-write": (asks, board) => {
      ownersOf(board, asks);
      const { account = { name: "Brigade", address: "brigade-4k2m9x7qpd@serviceaccount.example" }, may_write: bar } = switches.jira ?? {};
      return { account, seen_seconds: 4, ...(bar && { bar }) };
    },
    "write-back": ({ is_on, with_files, done_to, dropped_to, ...asks }, board) => {
      // That it ends an owner says also while the tool is off.
      if (is_on) ownersOf(board, asks);
      else switchesOf(board);
      if (!is_on && switches.sendsOn?.has(asks.board)) refuse("conflict", "not_followed", "This team does not follow that board any more. Bring it again.");
      if (!is_on && switches.sends) {
        switches.sends = switches.sends.filter((one) => one.id !== asks.board);
        if (switches.sends.length > 0) return { writes: false };
      }
      if (asks.tool === "jira") {
        const beside = besideIt(asks.board);
        const { writes: had, ...others } = beside ?? switches.stands;
        const ends = others.space?.ends ?? [];
        // What stays as it was can be gone there. Once nobody knows either, the one for dropped work is empty until it is named.
        const was = had && (had.done_to ? [had.done_to, had.dropped_to] : [undefined, ""]);
        if (is_on && ([[done_to, false], [dropped_to, true]] as const).some(([id, is]) => (id !== undefined || !is) && !(id !== undefined && id === was?.[Number(is)]) && !ends.some((end) => end.id === id && end.is_dropped === is))) throw new Refused({ code: "invalid_input", message: "That is no status that ends work in this space.", retryable: false });
        // Another status alone keeps whose word it is, and since when.
        const { new_work: _, ...without } = others;
        stand(beside, is_on ? { ...others, writes: { by: you(board).id, since: new Date().toISOString(), again_hours: 1, new_as: { id: "10001", name: "Task" }, ...had, done_to: done_to!, dropped_to: dropped_to ?? null } } : without);
        return { writes: is_on };
      }
      if (is_on && switches.noWrite) refuse("conflict", switches.noWrite, NO_WRITE[switches.noWrite]);
      const { writes: _, new_work: __, files, ...others } = switches.stands;
      const act = { by: you(board).id, since: new Date().toISOString() };
      const { goes, stays: ___, ...its } = files ?? {};
      const with_ = files && { files: { ...its, ...(is_on && files.is !== "no" && { goes: { ...goes, ...(with_files && act) } }) } as FilesCome };
      switches.stands = { ...others, ...with_, ...(is_on && { writes: act }) };
      return { writes: is_on };
    },
    "new-work-there": (asks, board) => {
      ownersOf(board, asks);
      return { types: switches.typesThere ?? TYPES_THERE };
    },
    "new-work": ({ is_on: says, new_as, ...asks }, board) => {
      ownersOf(board, asks);
      const beside = besideIt(asks.board);
      const { new_work: had, ...others } = beside ?? switches.stands;
      const is_on = says ?? had !== undefined;
      if (is_on && !others.writes) refuse("conflict", "not_written", "Nothing that is changed here goes to that board. Turn that on first.");
      if (new_as !== undefined) {
        const { id, name } = (switches.typesThere ?? TYPES_THERE).find(({ id, wants }) => id === new_as && wants.length === 0) ?? noType();
        others.writes = { ...others.writes!, new_as: { id, name } };
      }
      // A work item has one card, so the one that had new work gives it up.
      if (is_on) for (const one of [switches.stands, ...(switches.others ?? [])]) delete one.new_work;
      stand(beside, is_on ? { ...others, new_work: had ?? { by: you(board).id, since: new Date().toISOString() } } : others);
      return { new_work: is_on };
    },
    "who-is": ({ member, person_id, ...asks }, board) => {
      ownersOf(board, asks);
      const { tool } = thereOf(board);
      const on = tool === "jira" ? "on Jira" : "on Trello";
      const of = (one: Person) => one.elsewhere?.some(({ id }) => id === member);
      const was = board.people.find(of) ?? refuse("conflict", "not_known", "Brigade does not know that person from there any more. Open the page again.");
      const goes = [...board.held.values()].map(({ whole }) => whole).filter(({ assignee_id, elsewhere }) => elsewhere && assignee_id === was.id);
      if (person_id === undefined) return { goes: goes.length };
      if (switches.refusesWho) return (switches.refusesWho = false), refuse("conflict", "too_many_people", "This team has as many people as it can.");
      const there = was.elsewhere!.find(({ id }) => id === member)!;
      const name = there.shown ?? there.name ?? "Somebody";
      const to = board.people.find(({ id }) => id === person_id) ?? { id: `c0me${member.slice(-12)}`, name, not_here: true as const };
      // Whoever was nobody of the team is one with the other from then on.
      const people = [...(was.not_here ? [] : [{ ...was, elsewhere: was.elsewhere!.filter((one) => one !== there) }]), { ...to, elsewhere: [...(to.elsewhere ?? []), there] }];
      if (was.not_here) board.people = board.people.filter((one) => one !== was);
      const says = `an owner of the team said that ${name} ${on} is ${to.not_here ? "not in the team" : to.name}; assigned to ${to.name}${to.not_here ? ` ${on}` : ""}`;
      const event = { at: new Date().toISOString(), what: says, theirs: { tool, old: true as const } };
      board.took({ people, items: goes.map((whole) => ({ ...whole, assignee: to.name, assignee_id: to.id, history: [...whole.history, event] })) });
      return { person_id: to.id };
    },
    "take-back": ({ board: id, ...asks }, board) => {
      ownersOf(board, asks);
      const { unready } = switches;
      if (asks.tool === "jira" && switches.jira!.space?.id !== id) refuse("conflict", "not_seen", "Brigade does not see that space any more. Look for it again.");
      if (unready) refuse("conflict", unready, UNREADY[unready]);
      const { cut: _cut, ...others } = switches.stands;
      switches.stands = others;
      return { is: "here" };
    },
    "bring-archived": ({ cards, ...asks }, board) => {
      ownersOf(board, asks);
      const { here, there, can_come } = switches.stands.archived ?? { here: 0, there: 0, can_come: 0 };
      if (cards !== can_come || cards === 0) refuse("conflict", "other_number", "Another number of archived cards can come by now. Nothing has come yet.");
      switches.stands = { ...switches.stands, archived: { here, there, can_come, comes: { cards: 0, of: cards } } };
      return { board: thereOf(board).id };
    },
    "follow-copies": ({ same, ...asks }, board) => {
      ownersOf(board, asks);
      if (switches.reading > 0) return { still_reading: { cards: 1000 * switches.reading-- } };
      switches.copiesAsked.push(Object.keys(same));
      const { space } = switches.stands;
      const { differ = [], several = [], clear = 0 } = space?.copies ?? {};
      const rest = differ.filter(({ id }) => !(id in same));
      const { copies: _, ...its } = space!;
      switches.stands = { ...switches.stands, space: { ...its, ...(rest.length + several.length > 0 && { copies: { differ: rest, several } }) } };
      return { follow: clear + differ.length - rest.length };
    },
    "leave-there": (_, board) => (ownersTrello(board), { left: true }),
    "let-go": (asks, board) => {
      ownersOf(board, asks);
      const { boards } = isFollowed(board);
      const { leaves = 0 } = switches.brings;
      if (leaves > 0) {
        for (const one of boards) one.is = "leaving";
        switches.brings.leaves = 0;
        setTimeout(() => answers["let-go"](asks, board, new AbortController().signal), leaves).unref();
        return { let_go: true };
      }
      if (boards.length === 0) return { let_go: true };
      if (besideIt(asks.board)) return (switches.others = switches.others!.filter(({ id }) => id !== asks.board)), { let_go: true };
      const items = boards.reduce((sum, { cards }) => sum + cards, 0);
      followed.set(board.ref, { workspace: "", now: "", boards: [], ...(thereOf(board).tool === "jira" ? { let_go: 0, let_go_jira: items } : { let_go: items }), told: tells(board, "leaving", items) });
      return { let_go: true };
    },
    requirement: ({ id }, board) => board.requirement(id),
    release: ({ id }, board) => board.release(id),
    texts: (asks, board) => board.texts(asks),
    act: ({ act_id, act }, board) => {
      const refusal = switches.refuse;
      if (refusal) {
        switches.refuse = undefined;
        throw new Refused(refusal);
      }
      return board.act(act_id, act, { person: you(board) });
    },
    file: (asks, board) => {
      if (!switches.fileBytes || !onFor(board).trials?.files) refuse("not_found", "not_on", "This page is not on for you.");
      return board.files.take(asks, switches.fileBytes!);
    },
    star: ({ star, place = 0, gone }, board) => {
      const others = starsOf(board).filter((other) => other !== star);
      const stars = gone ? others : others.toSpliced(place, 0, star);
      if (stars.length > 50) refuse("conflict", "too_many_stars", "You have starred as much as the side bar holds. Take a star away first.");
      starred.set(`${board.ref} ${you(board).id}`, stars);
      return { team_ref: board.ref, stars };
    },
    "note-away": ({ note, back }, board) => {
      const others = notesAwayOf(board).filter((other) => other !== note);
      const notes_away = back ? others : [...others, note];
      notesAway.set(`${board.ref} ${you(board).id}`, notes_away);
      return { team_ref: board.ref, notes_away };
    },
    picture: ({ team_ref, ...asks }, board) => {
      if (!isOwners(board, you(board).id)) throw new Refused({ code: "unauthorized", message: "Only an owner of the team can do that.", retryable: false, details: { reason: "not_owner" } });
      if ("gone" in asks) return switches.pictures.delete(team_ref), { team_ref };
      switches.pictures.set(team_ref, asks.picture);
      return { team_ref, picture: pictured(asks.picture, () => false) };
    },
    trials: (_, board) => switchesOf(board),
    trial: (asks, board) => {
      switchesOf(board);
      const of = `${board.ref} ${asks.name}`;
      if (asks.is === "some" && !asks.people.every((id) => people(board).people.some((one) => one.person_id === id && !one.removed))) {
        refuse("invalid_input", "invalid_value", "Somebody you chose is not in the team any more. Nothing was changed.");
      }
      if (asks.is === "everybody" || (asks.is === "some" && asks.people.length)) switches.trials.set(of, asks.is === "some" ? asks.people : asks.is);
      else switches.trials.delete(of);
      // What is added goes to the boards that the press named, and to no other by a word from before.
      const { writes, files } = switches.stands;
      if (asks.name === "files" && writes && files?.goes) files.goes = asks.is === "everybody" && asks.goes_to?.includes(THERE.id) ? { ...files.goes, by: you(board).id, since: new Date().toISOString() } : {};
      return switchesOf(board);
    },
    "put-away": ({ what }, board) => {
      const put_away = [...new Set([...awayOf(board), what])].sort();
      away.set(`${board.ref} ${you(board).id}`, put_away);
      return { team_ref: board.ref, put_away };
    },
    people: (_, board) => people(board),
    invite: (asks, board) => {
      const name = "name" in asks ? asks.name.trim() : person(board, asks.person_id).name;
      if (!name) refuse("invalid_input", "empty", "Say who it is for.", "name");
      const list = invitations.get(board.ref) ?? [];
      invitations.set(board.ref, list);
      const id = Math.floor(Math.random() * 2 ** 32).toString(16).padStart(8, "0");
      const ends_at = new Date(Date.now() + 7 * 86_400_000).toISOString();
      const made: Invitation = { invitation_id: id, name, by: { person_id: you(board).id, name: you(board).name }, ends_at };
      if ("person_id" in asks) made.person_id = asks.person_id;
      list.push(made);
      const { by: _, ...said } = made;
      const reads = (one: Person): string[] => [one.name, labelOf(one)].flatMap((name) => [name, name.split("@")[0]!]).map((name) => name.toLowerCase());
      const waits = "name" in asks && board.people.some((one) => reads(one).includes(name.toLowerCase()));
      return { team_ref: board.ref, ...said, link: `${address}/app/join#made-up-${id}`, ...(waits ? { waits } : {}) };
    },
    withdraw: ({ invitation_id }, board) => {
      const list = invitations.get(board.ref) ?? [];
      const at = list.findIndex((one) => one.invitation_id === invitation_id);
      if (at < 0) refuse("invalid_input", "duplicate", "Somebody has opened that invitation, or it ended.", "invitation_id");
      const [{ name }] = list.splice(at, 1) as [Invitation];
      return { team_ref: board.ref, invitation_id, name };
    },
    remove: ({ person_id }, board) => {
      owners(board);
      const { name } = person(board, person_id);
      const changed = !removed.has(`${board.ref} ${person_id}`);
      removed.add(`${board.ref} ${person_id}`);
      // Whoever has a computer in the team reads the board there.
      board.go(...board.people.filter((one) => removed.has(`${board.ref} ${one.id}`) && !labelOf(one).includes("@")).map(({ id }) => id));
      return { team_ref: board.ref, person_id, name, changed, installations: [] };
    },
    owner: ({ team_ref, owner, ...whom }, board) => {
      owners(board);
      const left = board.people.filter(({ id }) => isOwners(board, id) && !("person_id" in whom && whom.person_id === id)).length + (switches.ownerWaits && "person_id" in whom ? 1 : 0);
      if (!owner && left === 0) refuse("conflict", "last_owner", "A team keeps at least one owner. Make somebody else one first.");
      if ("principal_ref" in whom) {
        const { human_label: name } = switches.ownerWaits ?? refuse("invalid_input", "invalid_value", "That is no owner.");
        delete switches.ownerWaits;
        return { team_ref, ...whom, name, owner, changed: true };
      }
      const { id, name } = person(board, whom.person_id);
      const changed = isOwners(board, id) !== owner;
      if (owner && changed) switches.owners.set(`${board.ref} ${id}`, { at: new Date().toISOString(), by: { person_id: you(board).id, name: you(board).name } });
      if (!owner) (switches.owners.delete(`${board.ref} ${id}`), switches.ownersPast.add(`${board.ref} ${id}`));
      return { team_ref, person_id: id, name, owner, changed };
    },
    "owners-seen": ({ team_ref, nth }) => {
      const owners_told = (switches.ownersTold.get(team_ref) ?? []).filter((one) => one.nth > nth);
      switches.ownersTold.set(team_ref, owners_told);
      return { team_ref, owners_told };
    },
    "name-person": (asks, board) => describes({ name: "", ...asks }, board),
    "describe-person": (asks, board) => describes(asks, board),
    "join-persons": ({ person_id, into }, board) => {
      owners(board);
      return join(board, person_id, into);
    },
    "part-installation": (asks, board) => {
      owners(board);
      if ("person_id" in asks) {
        const one = person(board, asks.person_id);
        delete one.waits;
        for (const { line, person_id, into } of waiting(board)) if (into && person_id === one.id) settled.add(`${board.ref} ${line}`);
        return { team_ref: board.ref, person_id: one.id };
      }
      const { principal_ref } = asks;
      const line = waiting(board).find((line) => line.principal_ref === principal_ref);
      if (line) settled.add(`${board.ref} ${line.line}`);
      return { team_ref: board.ref, principal_ref, person_id: "00000000000000f1" };
    },
    "confirm-list": ({ lines, all, move_done }, board) => {
      owners(board);
      if (move_done) switches.moving = 0;
      const confirmed = waiting(board).filter((line) => lines?.includes(line.line) || (all && !line.apart));
      for (const { line, person_id, into, principal_ref } of confirmed) {
        settled.add(`${board.ref} ${line}`);
        if (into) join(board, person_id, into);
        // The computer that owned the team is theirs now, and they are an owner.
        if (principal_ref && principal_ref === switches.ownerWaits?.principal_ref) (switches.owners.set(`${board.ref} ${person_id}`, switches.ownerWaits.since ?? { at: new Date().toISOString() }), delete switches.ownerWaits);
      }
      return { ...people(board), confirmed };
    },
    fault: () => ({ reference: "7F3K-Q2M4" }),
    "sign-out": () => {
      switches.signedOut = true;
      for (const board of boards.values()) board.wake();
      return { signed_out: true };
    },
  };

  const join = (board: Board, person_id: string, into: string): { team_ref: string; person_id: string } => {
    const [one, other] = [person(board, person_id), person(board, into)];
    const were = board.before.get(into)?.filter((was) => was.person_id !== person_id);
    if (other.gateway && were?.length === board.before.get(into)?.length) refuse("conflict", "is_a_gateway", "That is a gateway, and nobody can be joined with it.");
    if (were?.length) board.before.set(into, were);
    else board.before.delete(into);
    board.people = board.people.filter((who) => who !== one);
    other.former_ids = [...(other.former_ids ?? []), one.id, ...(one.former_ids ?? [])];
    one.name = other.name;
    for (const { whole } of board.held.values()) if (whole.assignee_id === one.id) whole.assignee_id = other.id;
    board.rename(other, other.name);
    return { team_ref: board.ref, person_id: other.id };
  };
  const starred = new Map<string, string[]>();
  const away = new Map<string, Once[]>();
  // Whoever reads was here before, unless a test says that it is their first time.
  const awayOf = (board: Board): Once[] => away.get(`${board.ref} ${you(board).id}`) ?? (switches.isFirst ? [] : ["keys", "menu", "stars", "welcome"]);
  const notesAway = new Map<string, string[]>();
  const notesAwayOf = (board: Board): string[] => notesAway.get(`${board.ref} ${you(board).id}`) ?? [];
  const starsOf = (board: Board): string[] => starred.get(`${board.ref} ${you(board).id}`) ?? [];
  const settled = new Set<string>();
  const person = (board: Board, id: string): Person =>
    board.people.find((one) => one.id === id) ?? refuse("invalid_input", "no_such_person", "That person is not in the team.");
  const owners = (board: Board): void => {
    if (!isOwners(board, you(board).id)) {
      throw new Refused({ code: "unauthorized", message: "Only an owner of the team can do that.", retryable: false, details: { reason: "not_owner" } });
    }
  };
  /** What the window of a name asks: of a name that is none, or a line that is none, nothing changes. */
  const describes = ({ person_id, name, says }: { person_id: string; name?: string; says?: string }, board: Board) => {
    const one = person(board, person_id);
    if (one !== you(board)) owners(board);
    const same = (other: string | undefined): boolean => other?.toLowerCase() === name?.toLowerCase();
    if (name && board.people.some((other) => other !== one && (same(other.name) || same(other.named?.label)))) {
      refuse("conflict", "name_taken", "Somebody else in the team has that name, or had it.", "name");
    }
    if (says) checked(says, 80, "says", oneLine);
    const isNamed = name !== undefined && (one.named ? one.name : "") !== name;
    if (isNamed) board.call(one, name, you(board).id);
    const isSaid = says !== undefined && (one.says ?? "") !== says;
    if (isSaid) {
      if (says) one.says = says;
      else delete one.says;
      board.rename(one, one.name);
    }
    return { team_ref: board.ref, person_id, name: one.name, says: one.says ?? one.gateway?.says ?? "", changed: isNamed || isSaid };
  };
  const waiting = (board: Board): NonNullable<PeopleAnswer["waiting"]> =>
    [
      { line: "b7710c4e", person_id: "fedcba9876543210", human_label: "sam@example.com", before: "2026-02-03T08:00:00Z", apart: false },
      { line: "3fa29c01", person_id: "00000000000000c2", human_label: "pat", principal_ref: "e2c9a6a4-1f0b-4a53-9f6e-0d3b8c7a5e22", joined_at: "2026-03-02T12:00:00Z", apart: true },
      ...["77e0d1aa", "77e0d1ab"].slice(0, switches.moving ?? 0).map((line) => ({ line, person_id: "00000000000000c1", human_label: "kim", principal_ref: `7d0c1c39-6b0e-4f1e-9a43-55d0${line}`, joined_at: "2026-03-02T12:00:00Z", apart: false })),
      { line: "90ab12cd", person_id: "00000000000000f7", human_label: "pat", into: "00000000000000c2", apart: true },
      { line: "90ab12ce", person_id: "00000000000000f7", human_label: "pat", into: "00000000000000f8", apart: true },
    ].filter(({ line, person_id, into }) => !settled.has(`${board.ref} ${line}`) && [person_id, into].every((id) => !id || board.people.some((one) => one.id === id)));
  const labelOf = (one: Person): string => one.named?.label ?? one.name;
  // Whoever was given a name is somebody, and no gateway's past while they have it.
  const beforeOf = (board: Board, id: string) => {
    const before = board.before.get(id)?.filter(({ person_id }) => !board.people.find((one) => one.id === person_id)?.named);
    return before?.length ? { before } : {};
  };
  const apartOf = (board: Board, id: string) => {
    const apart = board.apart.get(id);
    const people = apart?.people.flatMap(({ person_id, named }) => {
      const one = board.people.find((person) => person.id === person_id);
      return one ? [{ person_id: one.id, name: one.name, ...(named && one.named && { named }) }] : [];
    });
    return people?.length ? { apart: { people, at: apart!.at } } : {};
  };
  const people = (board: Board): PeopleAnswer => {
    const mine = isOwners(board, you(board).id);
    const all = board.people.map((one) => ({
      person_id: one.id,
      name: one.name,
      ...(one.named?.by_id && one.named.at && { named: { by_id: one.named.by_id, at: one.named.at } }),
      ...(isOwners(board, one.id) && { owner: true as const, ...(mine && { owner_since: switches.owners.get(`${board.ref} ${one.id}`) ?? { at: "2026-03-01T08:00:00Z", made: true as const } }) }),
      ...(mine && {
        labels: labelOf(one).includes("@") ? [labelOf(one)] : [],
        installations: labelOf(one).includes("@")
          ? [{ principal_ref: `5b0f7c52-6f0e-4d43-8f1c-${one.id.slice(4)}`, human_label: labelOf(one), active: true, confirmed: true }]
          : [],
        ...(labelOf(one).includes("@") || one.gateway || removed.has(`${board.ref} ${one.id}`)
          ? {}
          : { accounts: [{ provider: "google" as const, name: one.name, address: "somebody@example.com", since: "2026-03-01T08:00:00Z", ...(one.waits && { invited_by: { person_id: you(board).id, name: you(board).name } }) }] }),
        ...(removed.has(`${board.ref} ${one.id}`) ? { removed: true as const } : {}),
        ...(one.gateway && { gateway: { ...one.gateway, ...apartOf(board, one.id), ...beforeOf(board, one.id) } }),
      }),
    }));
    const open = invitations.get(board.ref) ?? [];
    return {
      team_ref: board.ref,
      people: all,
      ...(open.length > 0 ? { invitations: open } : {}),
      ...(mine ? { move_done: !switches.moving, waiting: waiting(board), ...(switches.ownerWaits && { owner_waits: switches.ownerWaits }) } : {}),
    };
  };

  /** What nobody has to be signed in for. The one link that a browser came with is known to its next page, as by the server's cookie. */
  let came: string | undefined;
  const linked = ({ link, again }: { link?: string; again?: boolean }): LinkAnswer => {
    const secret = link ?? (again ? came : undefined);
    if (again && secret === undefined) return refuse("conflict", "begin_again", "This page has waited too long.");
    const of = secret === undefined ? undefined : switches.door.links.get(secret);
    if (!of) return refuse("conflict", "link_ended", "This link lets nobody in.");
    if ("code" in of) throw new Refused(of);
    return of;
  };
  const doors: { [Name in keyof DoorRequests]: (asks: DoorRequests[Name]["asks"]) => DoorRequests[Name]["answers"] } = {
    providers: () => ({ providers: switches.door.providers }),
    link: linked,
    "refuse-link": (what) => {
      linked(what);
      switches.door.links.delete(what.link!);
      return { refused: true };
    },
    "sign-in": ({ provider, link, again }) => {
      if (again) linked({ again });
      came = link ?? came;
      return { url: `${address}/provider/${provider}` };
    },
  };

  async function asks(name: string, request: IncomingMessage, response: ServerResponse): Promise<void> {
    const { held } = switches;
    asked.set(name, (asked.get(name) ?? 0) + 1);
    if (switches.down) return void request.socket.destroy();
    const ended = new AbortController();
    response.on("close", () => ended.abort());
    let answered: unknown;
    let status = 200;
    try {
      if (request.method !== "POST" || request.headers["brigade-app"] !== "1" || request.headers.origin !== address) {
        throw new Refused({ code: "invalid_input", message: "That is no request of the app's.", retryable: false });
      }
      const body = JSON.parse(await text(request));
      const failed = switches.failing.get(name);
      if (name in doors) {
        if (failed) throw new Refused(failed);
        const result = doors[name as keyof DoorRequests](body as never);
        return void response.writeHead(200, { "content-type": "application/json", "cache-control": "no-store" }).end(JSON.stringify({ ok: true, protocol_version: "1", result }));
      }
      const board = boards.get(body.team_ref);
      const isOfTeam = !["me", "sign-out", "fault"].includes(name);
      const signedIn = () => {
        // A page that is another account's is refused as one that is signed out.
        const of = request.headers["brigade-account"];
        if (switches.signedOut || (name !== "me" && of !== undefined && of !== account().id)) {
          throw new Refused({ code: "unauthenticated", message: "Sign in to go on.", retryable: false });
        }
        // The server does not say whether there is such a team.
        if (isOfTeam && (!board || switches.letGo.has(board.ref))) throw new Refused({ code: "unauthorized", message: "You are not in this team.", retryable: false });
      };
      signedIn();
      const failing = switches.failing.get(name);
      if (failing) throw new Refused(failing);
      if (!(name in answers)) throw new Refused({ code: "not_found", message: "There is no such request.", retryable: false });
      const ofWhole = switches.whole?.answers({ you, owns: ownersTrello, app: () => switches.app ?? built.app, version: () => switches.version });
      const result = await (ofWhole?.[name as keyof Requests] ?? answers[name as keyof Requests])(body as never, board as Board, ended.signal);
      if (name !== "sign-out") signedIn();
      answered = { ok: true, protocol_version: "1", result };
    } catch (error) {
      if (!(error instanceof Refused)) console.error(error);
      const internal: Refusal = { code: "internal", message: "The stand-in failed.", retryable: false };
      answered = { ok: false, protocol_version: "1", error: error instanceof Refused ? error.refusal : internal };
      status = 400;
    }
    if (name === "act") {
      if (switches.lose) {
        switches.lose = false;
        return void request.socket.destroy();
      }
      await held;
      if (switches.slow > 0) await new Promise((over) => setTimeout(over, switches.slow));
    }
    const bytes = gzipSync(JSON.stringify(answered), { level: 1 });
    response.writeHead(status, { "content-type": "application/json", "content-encoding": "gzip", "cache-control": "no-store" });
    response.end(bytes);
  }

  function page(path: string, response: ServerResponse): void {
    const name = path.slice("/app/".length);
    const door = name.startsWith("signed-in/") ? (switches.door.said ?? {}) : ["join", "sign-in"].includes(name) ? {} : undefined;
    const said = (page: Uint8Array) => new TextDecoder().decode(page).replaceAll("{{said}}", JSON.stringify(door).replaceAll("&", "&amp;").replaceAll('"', "&quot;")).replaceAll("{{why}}", "");
    const file = door ? new TextEncoder().encode(said(built.files.get("door.html")!)) : built.files.get(name);
    if (!file && /\.\w+$/.test(name)) return void response.writeHead(404).end();
    const kind = name.endsWith(".js") ? "text/javascript" : name.endsWith(".css") ? "text/css" : name.endsWith(".png") ? "image/png" : name.endsWith(".svg") ? "image/svg+xml" : name.endsWith(".woff2") ? "font/woff2" : "text/html";
    response.writeHead(200, {
      "content-type": /^text/.test(kind) ? `${kind}; charset=utf-8` : kind,
      "content-security-policy": POLICY,
      "referrer-policy": "same-origin",
      "x-content-type-options": "nosniff",
      "cache-control": file && !door && name !== "index.html" ? "max-age=31536000, immutable" : "no-store",
    });
    response.end(file ?? built.files.get("index.html"));
  }

  /** A file that some work item has. */
  function given(id: string, asks: URLSearchParams, response: ServerResponse): void {
    const board = boards.get(asks.get("team_ref") ?? "");
    const on = [...(board?.held.values() ?? [])].flatMap(({ whole }) => whole.files ?? []).find((one) => one.id === id);
    const kept = board?.files.kept.get(id);
    if (switches.signedOut || !on || !kept) return void response.writeHead(404, { "content-type": "text/plain; charset=utf-8" }).end("There is no such file.\n");
    const { kind } = kept.facts;
    response.writeHead(200, {
      "content-type": kind === "text/plain" ? "text/plain; charset=utf-8" : (kind ?? "application/octet-stream"), "x-content-type-options": "nosniff", "cache-control": "no-store",
      "content-disposition": `${kind ? "inline" : "attachment"}; filename*=UTF-8''${encodeURIComponent(on.name)}`,
    });
    response.end((asks.get("small") && kept.small) || kept.bytes);
  }

  const open = new Set<string>();
  let nth = 0;
  const server: Server = createServer((request, response) => {
    const { pathname } = new URL(request.url ?? "/", "http://localhost");
    const called = `${pathname.split("/").slice(-2).join("/")} (${++nth})`;
    open.add(called);
    response.on("close", () => open.delete(called));
    if (pathname.startsWith("/app/file/")) given(pathname.slice("/app/file/".length), new URL(request.url!, address).searchParams, response);
    else if (pathname.startsWith("/app/api/")) void asks(pathname.slice("/app/api/".length), request, response);
    else if (pathname.startsWith("/app/")) page(pathname, response);
    // A provider's page, which says nothing: whoever is there is not here.
    else if (pathname.startsWith("/provider/")) response.writeHead(200, { "content-type": "text/html" }).end("<!doctype html><title>The provider</title><h1>The provider</h1>");
    else response.writeHead(302, { location: "/app/" }).end();
  });
  server.keepAliveTimeout = 60_000;
  await new Promise<void>((up) => server.listen(options.port ?? 0, "127.0.0.1", up));
  const address = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;

  const roll = dice(3);
  let timer: NodeJS.Timeout;
  const work = () => {
    if (switches.sessions > 0) for (const board of boards.values()) if (board.ref !== TEAMS.looks) session(board, roll);
    timer = setTimeout(work, switches.sessions || 500);
  };
  timer = setTimeout(work, switches.sessions || 500);
  return {
    address, boards, switches, asked, open: () => [...open],
    forgets: () => void (came = undefined),
    close: () => {
      clearTimeout(timer);
      server.closeAllConnections();
      return new Promise((closed) => server.close(() => closed()));
    },
  };
}

/** The board at Trello that `look` shows. */
const UNREADY = {
  not_there: "Brigade is not on that board on Trello. Add it there first.",
  elsewhere: "That board is in another workspace on Trello. Move it back there first.",
  not_shown: "Brigade was added to that board again, and this server cannot tell for which team.",
};
/** What somebody can make in the example's space. */
const TYPES_THERE: TypeThere[] = [{ id: "10001", name: "Task", wants: [] }, { id: "10002", name: "Story", wants: [] }, { id: "10003", name: "Bug", wants: ["Severity"] }];
const noType = (): never => {
  throw new Refused({ code: "invalid_input", message: "That is no type of work that new work can become.", retryable: false });
};
const NO_WRITE = {
  key_only_reads: "This server's key may only read at Trello. Whoever runs this server can give it one that writes.",
  board_only_reads: "Brigade may only look at this board on Trello. An admin of the board there can let it change things.",
  another_team_writes: "Another team on this server writes to that board already, and only one can. This one goes on reading it.",
};
export const THERE: BoardAtTrello = { id: "6b3444be92b17fd20739d7ca", name: "Ferry app", workspace: "Strait Ferries", by: "Kim Ortiz", at: "2026-12-30T10:00:01Z" };

/** The features in trial, as the server's own list has them. */
export const TRIALS: Pick<Switch, "name" | "title" | "says" | "whole">[] = [
  { name: "timeline", title: "Timeline", says: "A page with the board’s work along the hours of a day. It shows only what everybody can read on the board." },
  { name: "trello", title: "Trello", says: "A board of yours on Trello comes here with its cards, comments and people. You see how it will look before anything changes. Begin on Home while the board is empty, or on the page Lists. After that, what changes there changes here too. Nothing goes back to Trello until you allow it for a board.", whole: true },
  { name: "jira", title: "Jira", says: "A space of yours in Jira comes here with its work items, comments and people. You see how it will look before anything changes. Begin on Home while the board is empty, or on the page Lists. After that, what changes there changes here too. Nothing goes back to Jira until you allow it for a space.", whole: true },
  { name: "files", title: "Files", says: "Pictures and other files stand on a work item. Everybody in the team can open and add them. A session whose Brigade plugin is older than 0.77.0 sees none and does not say so: have the team update first.", whole: true },
];

/** A team's picture as the server gives it. */
function pictured(picture: string, isWanted: (hash: string) => boolean): TeamPicture {
  const hash = createHash("sha256").update(Buffer.from(picture, "base64")).digest("hex");
  return { hash, ...(isWanted(hash) && { url: `data:image/${picture.startsWith("iVBOR") ? "png" : "jpeg"};base64,${picture}` }) };
}

/** What somebody's session does to a board. */
export function elsewhere(board: Board, act: Act, name = "sam@example.com"): ActAnswer {
  const person = board.people.find((one) => one.name === name)!;
  return board.act(`elsewhere ${Math.random()}`, act, { person, session: "worker" });
}

async function text(request: IncomingMessage): Promise<string> {
  const parts: Buffer[] = [];
  for await (const part of request) parts.push(part as Buffer);
  return Buffer.concat(parts).toString("utf8") || "{}";
}

if (import.meta.main) {
  const { values } = parseArgs({ options: { port: { type: "string" }, sessions: { type: "string" }, cap: { type: "boolean" } } });
  const { address } = await standIn({
    port: Number(values.port ?? 8790), sessions: Number(values.sessions ?? 4000), cap: values.cap ?? false, looks: true,
  });
  console.log(`${address}/app/`);
}
