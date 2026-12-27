// Boards that are made up, the same each time: one the size of ours, one of 5,000 work items, one at the board's cap.

import type { Item, ItemWhole, Mark, Person, Requirement } from "../src/shapes.ts";
import { Board, byNumber } from "./board.ts";
import { hasEnded } from "../src/core/view.ts";

/** Numbers that look random and are the same each time. */
export function dice(seed: number): (sides: number) => number {
  let state = seed;
  return (sides) => {
    state = (state + 0x6d2b79f5) | 0;
    let mixed = Math.imul(state ^ (state >>> 15), 1 | state);
    mixed = (mixed + Math.imul(mixed ^ (mixed >>> 7), 61 | mixed)) ^ mixed;
    return Math.floor((((mixed ^ (mixed >>> 14)) >>> 0) / 4294967296) * sides);
  };
}

export const PEOPLE: Person[] = [
  { id: "00000000000000c1", name: "Kim Ortiz" },
  { id: "0123456789abcdef", name: "dana@example.com" },
  { id: "00000000000000c2", name: "pat" },
  { id: "fedcba9876543210", name: "sam@example.com" },
  { id: "00000000000000c4", name: "Noor Haddad" },
  { id: "00000000000000c5", name: "lee@example.com" },
];

const DO = ["Show", "Keep", "Send", "Let", "Hold", "Say", "Count", "Move", "Store", "Read", "Repair", "Export", "Import", "Name"];
const WHAT = [
  "the invoice", "the sign-up form", "a customer's address", "the monthly report", "the search index", "a refund",
  "the welcome mail", "the price list", "an expired link", "the audit log", "the phone number", "a shared calendar",
  "the export", "the team's settings",
];
const HOW = [
  "in the customer's own language", "before the page is drawn", "when the network is gone", "without a second request",
  "once and not twice", "for a team of one", "on a phone's width", "with a reason that can be read",
  "after thirty days", "from the command line", "beside the old one", "until somebody says otherwise",
];
export const TAGS = ["web", "mail", "billing", "server", "texts", "design", "research", "urgent"];

const PARAGRAPHS = [
  "The page asks for it twice today, and the second answer can be older than the first.",
  "Three customers wrote about this in one week. Each of them had found a way around it, and each way was another one.",
  "What we know:\n\n- it happens on a slow connection only;\n- a second try works;\n- nothing in the log says why.",
  "Done when:\n\n1. the form says which field is wrong;\n2. a screen reader reads it;\n3. a test holds both.",
  "## What stays as it is\n\nThe address of the page, and the **old form** for those who saved it.",
  "The command is `report --month 2026-11`, and its answer is a file:\n\n```\nid,amount,paid\n17,120.00,yes\n18,75.50,no\n```",
  "See [the page about it](https://example.com/invoices) for how the numbers are made.",
];

export interface Size {
  open: number;
  closed: number;
  roadmap: number;
  /** How many paragraphs a description has at most. */
  long: number;
}

export function made(ref: string, name: string, size: Size, seed: number): Board {
  const roll = dice(seed);
  const pick = <T>(all: readonly T[]) => all[roll(all.length)]!;
  const board = new Board(ref, name, structuredClone(PEOPLE), [
    { key: "later", name: "Later", hidden: true },
    { key: "todo", name: "Todo" },
    { key: "doing", name: "Doing" },
    { key: "review", name: "Review" },
    { key: "done", name: "Done" },
  ]);
  board.past = [{ key: "ideas", name: "Ideas" }];
  const start = Date.parse("2026-02-01T08:00:00Z");
  const all = size.open + size.closed + size.roadmap;
  const step = (Date.parse("2026-12-20T08:00:00Z") - start) / all;
  const roadmap: string[] = [];
  for (let at = 0; at < all; at++) {
    const isRoadmap = at < size.roadmap;
    const closed = !isRoadmap && at < size.roadmap + size.closed;
    const created = new Date(start + at * step).toISOString();
    const updated = new Date(start + at * step + roll(Math.max(1, Math.floor(step * (all - at))))).toISOString();
    const by = pick(PEOPLE);
    const list = closed ? "done" : isRoadmap ? pick(["todo", "doing"]) : pick(["later", "todo", "todo", "doing", "review", "done", "done", "done"]);
    const past = !closed && !isRoadmap && roll(40) === 0;
    const words = `${pick(DO)} ${pick(WHAT)} ${pick(HOW)}`;
    const id = `b0a2${(at + 1).toString(16).padStart(12, "0")}`;
    const whole: ItemWhole = {
      id,
      number: at + 1,
      place: byNumber(at + 1) + id,
      title: isRoadmap ? `${pick(WHAT).replace(/^(the|an?) /, (_, a: string) => `${a[0]!.toUpperCase()}${a.slice(1)} `)} works ${pick(HOW)}` : words,
      description: Array.from({ length: 1 + roll(size.long) }, () => pick(PARAGRAPHS)).join("\n\n"),
      list: past ? "ideas" : list,
      ...(past ? {} : { list_name: board.lists.find(({ key }) => key === list)!.name }),
      tags: [...new Set(Array.from({ length: roll(3) }, () => pick(TAGS)))],
      state: !closed ? "open" : at % 7 === 0 ? "dropped" : at % 11 === 0 ? "ended" : "done",
      stands: "lists",
      created_at: created,
      created_by: by.name,
      created_by_id: by.id,
      updated_at: updated,
      comments: [],
      history: [{ at: created, by: by.name, by_id: by.id, session: "lead", what: "created in Todo" }],
    };
    if (isRoadmap) {
      Object.assign(whole, { kind: "roadmap", list: "" } satisfies Partial<Item>);
      roadmap.push(whole.id);
    } else if (roll(3) > 0) whole.roadmap = pick(roadmap);
    if (roll(4) > 0) {
      const to = pick(PEOPLE);
      Object.assign(whole, { assignee: to.name, assignee_id: to.id } satisfies Partial<Item>);
    }
    for (let nth = roll(4); nth > 0; nth--) {
      const who = pick(PEOPLE);
      whole.comments.push({ at: updated, by: who.name, by_id: who.id, session: "worker", text: pick(PARAGRAPHS) });
      whole.history.push({ at: updated, by: who.name, by_id: who.id, session: "worker", what: "commented" });
    }
    board.held.set(whole.id, { whole, at: 0 });
  }
  board.order = roadmap;
  return board;
}

export const OURS: Size = { open: 140, closed: 193, roadmap: 14, long: 12 };
export const LARGE: Size = { open: 1800, closed: 3150, roadmap: 50, long: 4 };
export const CAP: Size = { open: 5000, closed: 14_800, roadmap: 200, long: 2 };

/** Has somebody's session change something, as sessions do. */
export function session(board: Board, roll: (sides: number) => number): void {
  const items = [...board.held.values()].map(({ whole }) => whole).filter(({ state, kind }) => !hasEnded({ state }) && !kind);
  const { id, title } = items[roll(items.length)]!;
  const by = { person: board.people[1 + roll(3)]!, session: "worker" };
  const list = board.lists[1 + roll(board.lists.length - 1)]!.key;
  const acts = [
    { do: "move", id, list },
    { do: "comment", id, text: PARAGRAPHS[roll(PARAGRAPHS.length)]! },
    { do: "assign", id, to: { person_id: by.person.id } },
    { do: "tag", id, remove: [], add: [TAGS[roll(TAGS.length)]!] },
    { do: "edit", id, title: { was: title, is: `${title.replace(/ \(\d+\)$/, "")} (${roll(100)})` } },
  ] as const;
  board.act(`session ${board.position} ${roll(1e9)}`, structuredClone(acts[roll(acts.length)]!) as never, by);
}

export const LANTERN = "00000000000000d1";
export const HARBOUR = "00000000000000d2";
/** The requirement at a place, from 1. */
export const requirement = (nth: number): string => `00000000000000e${nth.toString(36)}`.slice(-16);

/** Gives a board two projects, the first with requirements that read as each of the ways there are. */
export function withProjects(board: Board, count = 12): Board {
  const by = { by: "dana@example.com", by_id: "0123456789abcdef", session: "web" };
  const at = "2026-12-13T09:00:00Z";
  const text = (text: string) => ({ text, version: "3f2a90c1" });
  const goals = board.order.slice(0, 6).map((id) => board.held.get(id)!.whole);
  const marks: (Pick<Mark, "is" | "does" | "does_not"> | undefined)[] = [{ is: "holds" }, { is: "in_part", does: "Titles.", does_not: "Texts and comments." }, { is: "does_not_hold" }, undefined];
  const headings = ["Notes", "Sharing", "On a phone"];
  const requirements = Array.from({ length: count }, (_, nth): Requirement => {
    const mark = marks[nth % marks.length];
    return {
      id: requirement(nth + 1), project: LANTERN, label: `R${nth + 1}`, heading: headings[Math.floor((nth * headings.length) / count)]!, place: `5${String(nth).padStart(9, "0")}${requirement(nth + 1)}`,
      title: text(`${DO[nth % DO.length]} ${WHAT[nth % WHAT.length]} ${HOW[nth % HOW.length]}`), text: text(nth % 3 === 0 ? PARAGRAPHS[nth % 2]! : ""),
      reads: !mark ? "unsaid" : mark.is === "does_not_hold" ? "not_yet" : mark.is, comments: nth === 0 ? 2 : 0,
      ...(mark && { mark: { version: "7b1c22d0", ...mark, since: { date: "2026-12-13" }, at, ...by } }),
      ...(nth === 4 && { doubt: { since: "2026-12-20T10:00:00Z", after: [{ cause: "demand", at: "2026-12-20T10:00:00Z", by: "sam@example.com" }] } }),
    };
  });
  const history = [{ at: "2026-11-01T08:00:00Z", ...by, what: "created" }];
  board.projects.put({
    id: LANTERN, name: "Lantern", text: text("Lantern keeps a team's notes on every machine they work on.\n\nIt is for teams that write things down, and for whoever comes to them later."),
    out_of_scope: text("- Sending mail.\n- Keeping files."), requirements, releases: [], comments: [], history,
  });
  board.projects.put({ id: HARBOUR, name: "Harbour", requirements: [], releases: [], comments: [], history });
  goals.forEach((goal, nth) => {
    goal.project = nth < 4 ? LANTERN : HARBOUR;
    if (nth < 3) goal.serves = [requirement(nth + 2), requirement(nth + 3)];
  });
  return board;
}
