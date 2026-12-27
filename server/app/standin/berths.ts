// A board written by hand, for whoever looks at the app: a product somebody could run, with a project in which a requirement reads
// in each of the ways there are. The tests go by the made-up boards of `made.ts`, and by nothing here.

import type { Cause, ItemWhole, Mark, Release, Requirement, State, Wait, Work } from "../src/shapes.ts";
import { Board, byNumber } from "./board.ts";
import { PEOPLE } from "./made.ts";

const [KIM, DANA, PAT, SAM, NOOR, LEE] = [0, 1, 2, 3, 4, 5];
export const MOORING = "00000000000000f1";
const OFFICE = "00000000000000f2";

interface Row {
  title: string;
  /** Its list, or what became of it. */
  is: "todo" | "doing" | "review" | "done" | "dropped" | "later";
  who?: number;
  tags?: string[];
  text?: string;
  said?: [who: number, text: string][];
}
interface Goal extends Omit<Row, "is"> {
  is?: "later" | "done";
  project: string;
  serves?: number[];
  work: Row[];
}

const GOALS: Goal[] = [
  {
    title: "Skippers change a booking themselves", project: MOORING, serves: [4], who: DANA, tags: ["booking"],
    text: "Half of the calls to the harbour office are somebody who wants one night more or one night less. They should not have to call.\n\nDone when a skipper opens the link in their confirmation, picks other nights, and pays or gets back the difference.",
    work: [
      { title: "Open a booking from the link in the confirmation", is: "done", who: SAM, tags: ["web"] },
      { title: "Say which other nights are free for this boat", is: "done", who: SAM, tags: ["server"] },
      { title: "Work out what a change costs before it is made", is: "review", who: LEE, tags: ["billing"], text: "The price list has three seasons. A change can cross from one to the next, and then each night counts by its own.", said: [[DANA, "Take the price of the day it was booked for the nights that stay."], [LEE, "It does now. The nights that are added have today's price."]] },
      { title: "Change the nights on a phone with one hand", is: "doing", who: SAM, tags: ["web", "design"] },
      { title: "Tell the harbour office of a change on the day itself", is: "todo", who: NOOR, tags: ["mail"] },
      { title: "Ask before a night is given up in high season", is: "todo", tags: ["web"] },
    ],
  },
  {
    title: "The gate opens with the code of the booking", project: MOORING, serves: [8], who: NOOR, tags: ["gate"],
    text: "Whoever comes after eight in the evening waits at a locked gate until somebody walks over with the key.",
    work: [
      { title: "Agree with the maker of the lock how a code reaches it", is: "done", who: NOOR, tags: ["gate"] },
      { title: "Send the code to the lock when the booking is paid", is: "doing", who: LEE, tags: ["gate", "server"] },
      { title: "Say on the page what to do when the code is refused", is: "todo", who: PAT, tags: ["texts"] },
      { title: "Let the code end at noon on the last day", is: "todo", who: LEE, tags: ["gate"] },
    ],
  },
  {
    title: "One provider for every card", project: MOORING, serves: [5, 6], who: LEE, tags: ["billing"],
    text: "Two contracts, two sets of fees, and a refund that takes three weeks through the older one.",
    work: [
      { title: "Take cards through the new provider", is: "done", who: LEE, tags: ["billing"] },
      { title: "Show the skipper which card was charged", is: "done", who: SAM, tags: ["web"] },
      { title: "Move the harbours that are left to the new provider", is: "done", who: LEE, tags: ["billing"] },
      { title: "Pay back through the new provider by itself", is: "dropped", who: LEE, tags: ["billing"], said: [[LEE, "The provider asks for a person to confirm each one above 200. Dropped, the office does it by hand."]] },
    ],
  },
  {
    title: "Receipts in the skipper's own language", project: MOORING, serves: [7], who: PAT, tags: ["texts"],
    work: [
      { title: "Send the receipt in the language of the booking page", is: "done", who: PAT, tags: ["mail"] },
      { title: "Have the Danish texts read by somebody who grew up with it", is: "todo", who: PAT, tags: ["texts"] },
      { title: "Write numbers and dates as each country does", is: "todo", tags: ["texts"] },
    ],
  },
  {
    title: "The office works on the pontoon with no signal", project: MOORING, serves: [12], who: NOOR, tags: ["office"],
    work: [
      { title: "Keep tonight's boats on the tablet", is: "todo", who: NOOR, tags: ["office"] },
      { title: "Tick a boat off with no connection, and send it later", is: "todo", tags: ["office", "server"] },
      { title: "Say when the list was last brought up to date", is: "todo", tags: ["web"] },
    ],
  },
  {
    title: "A harbour joins without a visit", project: OFFICE, who: DANA, tags: ["office"],
    work: [
      { title: "Draw the pontoons and their berths on a map", is: "todo", who: SAM, tags: ["web", "design"] },
      { title: "Read the price list from the harbour's own table", is: "todo", tags: ["billing"] },
      { title: "Try it with one harbour that nobody has been to", is: "todo", who: DANA },
    ],
  },
  {
    title: "One booking for two boats", project: MOORING, serves: [2], is: "later", tags: ["booking"],
    work: [{ title: "Ask ten skippers how they travel together", is: "later", who: DANA, tags: ["research"] }, { title: "Find two berths side by side", is: "later", tags: ["server"] }],
  },
  {
    title: "Find the berth in the dark", project: MOORING, serves: [9], is: "done", who: SAM, tags: ["web"],
    work: [{ title: "Show the way from the harbour mouth to the berth", is: "done", who: SAM, tags: ["web"] }, { title: "Name the lights as the chart does", is: "done", who: PAT, tags: ["texts"] }],
  },
];

const ALONE: Row[] = [
  { title: "The confirmation goes to spam at one provider", is: "doing", who: LEE, tags: ["mail"], text: "Eleven skippers wrote that they never had it. All eleven have their mail at the same provider.\n\n- the text is the same as for everybody;\n- the sender's name was changed on December 2;\n- a second try arrives.", said: [[SAM, "The new sender has no record that says it may send for us."], [LEE, "Asked for it. It takes a day to be known everywhere."]] },
  { title: "Renew the certificate of the booking page before January 14", is: "todo", who: NOOR, tags: ["server"] },
  { title: "Two berths have the same number in the south basin", is: "todo", who: PAT, tags: ["office"] },
  { title: "The calendar begins the week on Sunday", is: "review", who: SAM, tags: ["web"] },
  { title: "Say how long a boat may be before the berth is chosen", is: "todo", tags: ["web", "texts"] },
  { title: "Read the page aloud with a screen reader, start to end", is: "todo", who: KIM, tags: ["design"] },
  { title: "The price of a night is cut off on a small phone", is: "done", who: SAM, tags: ["web"] },
  { title: "Answer the three harbours that asked about winter prices", is: "done", who: DANA },
];

const HEADINGS: [string, string[]][] = [["Booking", ["R1", "R2", "R3", "R4"]], ["Paying", ["R5", "R6", "R7"]], ["Coming in", ["R8", "R9"]], ["The harbour office", ["R10", "R11", "R12"]]];
const id = (nth: number): string => `000000000000f${nth.toString(16).padStart(3, "0")}`;
const [R13, R14, R15] = ["00000000000fa130", "00000000000fa140", "00000000000fa150"] as const;

type Says = Pick<Mark, "is"> & Partial<Pick<Mark, "does" | "does_not" | "since">>;
const REQUIREMENTS: { title: string; text?: string; mark?: Says; coming?: Says; held?: true; comments?: number }[] = [
  { title: "A skipper sees which berths are free on the nights they choose", text: "Only those that their boat fits in: its length, its width and how deep it goes.", mark: { is: "holds", since: { before: true } } },
  { title: "A skipper books a berth without an account", mark: { is: "in_part", does: "With a name, a boat and a phone number, for up to seven nights.", does_not: "A booking for two boats at once, or for longer than seven nights.", since: { releases: [R13] } } },
  { title: "No berth is ever given to two boats", text: "Also when two people press the button in the same second, and when the office gives one away at the counter meanwhile.", mark: { is: "holds", since: { before: true } } },
  { title: "A skipper changes the nights of a booking themselves", text: "Until six in the evening of the day they arrive. After that the office decides.", mark: { is: "does_not_hold", since: { date: "2026-12-13" } } },
  { title: "A skipper pays by card when they book", mark: { is: "holds", since: { releases: [R13] } } },
  { title: "Whoever cancels two days before has the money back within a week", mark: { is: "holds", since: { releases: [R13] } } },
  { title: "The receipt is in the skipper's own language", text: "English, German, Dutch and Danish.", coming: { is: "holds", since: { releases: [R14] } } },
  { title: "The gate opens with the code of the booking, at any hour", coming: { is: "holds", since: { releases: [R15] } }, mark: { is: "does_not_hold", since: { date: "2026-12-13" } } },
  { title: "A skipper who comes at night finds the berth without calling" },
  { title: "The harbour master has tonight's boats on one page", mark: { is: "holds", since: { before: true } }, comments: 2 },
  { title: "The list of tonight's boats can be printed", text: "Two of the harbours pin it to the door.", mark: { is: "does_not_hold", since: { releases: [R14] } }, held: true },
  { title: "The office can tick a boat off with no signal on the pontoon" },
];

const RELEASES: Release[] = [{ id: R13, name: "1.3", published: "2026-11-10" }, { id: R14, name: "1.4", published: "2026-12-18" }, { id: R15, name: "1.5" }];

/** The board as it is on December 24, 2026. */
export function berths(ref: string): Board {
  const board = new Board(ref, "lighthouse", structuredClone(PEOPLE), [
    { key: "later", name: "Later", hidden: true }, { key: "todo", name: "Todo" }, { key: "doing", name: "Doing" }, { key: "review", name: "Review" }, { key: "done", name: "Done" },
  ]);
  let made = 0;
  const day = (nth: number, hour: number) => new Date(Date.UTC(2026, 10, 2 + nth, hour, (nth * 17) % 60)).toISOString();
  const by = (who: number) => ({ by: PEOPLE[who]!.name, by_id: PEOPLE[who]!.id });
  const add = ({ title, is, who, tags = [], text = "", said = [] }: Row, more: Partial<ItemWhole> = {}): ItemWhole => {
    const number = ++made;
    const at = day(Math.min(51, Math.floor(number * 1.1)), 8 + (number % 9));
    const key = `c0de${number.toString(16).padStart(12, "0")}`;
    const state: State = is === "done" || is === "dropped" || is === "later" ? is : "open";
    const list = more.kind ? "" : is === "dropped" || is === "later" ? "todo" : is;
    const author = by((number * 5) % PEOPLE.length);
    const comments = said.map(([who, text], nth) => ({ at: day(46 + nth, 10 + nth), ...by(who), text }));
    const whole: ItemWhole = {
      id: key, number, place: byNumber(number) + key, title, description: text, list, tags, state, stands: "lists",
      created_at: at, created_by: author.by, created_by_id: author.by_id, updated_at: comments.at(-1)?.at ?? at, comments,
      history: [{ at, ...author, what: more.kind ? "created as a roadmap item" : "created in Todo" }, ...comments.map(({ at, by, by_id }) => ({ at, by, by_id, what: "commented" }))],
      ...(who !== undefined && { assignee: PEOPLE[who]!.name, assignee_id: PEOPLE[who]!.id }), ...more,
    };
    board.held.set(key, { whole, at: 0 });
    return whole;
  };
  const goals = GOALS.map(({ work: _, project, serves, is, ...goal }) =>
    add({ ...goal, is: is ?? "todo" }, { kind: "roadmap", project, ...(serves && { serves: serves.map(id) }) }));
  board.order = goals.map((goal) => goal.id);
  const work = GOALS.flatMap(({ work }, nth) => work.map((row) => add(row, { roadmap: goals[nth]!.id })));
  for (const row of ALONE) add(row);
  const named = (title: string) => work.find((one) => one.title.startsWith(title))!;
  const waits: [string, Wait][] = [
    ["Say on the page what to do when the code", { item: named("Send the code to the lock").id }],
    ["Have the Danish texts read", { member: PEOPLE[KIM]!.name, member_id: PEOPLE[KIM]!.id, for: "the name of the reader in Aarhus" }],
  ];
  for (const [title, wait] of waits) named(title).waits_on = [wait];

  const text = (text: string) => ({ text, version: "3f2a90c1" });
  const dropped = named("Pay back through");
  const asWork = ({ id, number, title }: ItemWhole): Work => ({ id, number, title, stands: "dropped" });
  const doubt: Cause = { cause: "dropped", at: "2026-12-22T10:05:00Z", ...by(LEE), item: asWork(dropped) };
  dropped.serves = [id(6)];
  dropped.project = MOORING;
  const mark = (says: Says, nth: number): Mark => ({ version: `7b1c22d${nth.toString(16)}`, since: { before: true }, ...says, at: "2026-12-18T15:00:00Z", ...by(DANA), session: "web" });
  const requirements = REQUIREMENTS.map(({ title, text: more = "", mark: says, coming, held, comments = 0 }, nth): Requirement & { held?: true } => {
    const label = `R${nth + 1}`;
    return {
      id: id(nth + 1), project: MOORING, label, heading: HEADINGS.find(([, labels]) => labels.includes(label))![0], place: `5${String(nth).padStart(9, "0")}${id(nth + 1)}`,
      title: text(title), text: text(more), reads: "unsaid", comments, ...(says && { mark: mark(says, nth) }), ...(coming && { coming: [mark(coming, nth)] }), ...(held && { held }),
      ...(nth === 5 && { doubt: { since: doubt.at, after: [doubt] } }),
    };
  });
  const history = [{ at: "2026-11-02T08:00:00Z", ...by(DANA), what: "created" }];
  board.projects.put({
    id: MOORING, name: "Mooring", releases: RELEASES, comments: [], history, requirements,
    text: text("Mooring lets a skipper book a berth for the night in a small harbour, from the boat, and lets the harbour know who is coming.\n\nIt is for harbours of up to two hundred berths, where one or two people do everything: the gate, the money and the showers."),
    out_of_scope: text("- Berths for the whole season. The harbours have their own lists for those.\n- Selling fuel, food or tickets.\n- Telling a skipper whether the weather is fit to sail in."),
  });
  board.projects.put({
    id: OFFICE, name: "Harbour desk", releases: [], comments: [], history, requirements: [],
    text: text("What a harbour needs to begin with Mooring, and to run it without us."),
  });
  // What was decided, and a question that waits.
  const code = named("Let the code end at noon");
  const from = { ...by(SAM), session: "booking", text: "" };
  code.comments.push(
    { at: "2026-12-23T09:05:00Z", ...from, decision: {
      version: "11aa22bb", kind: "decision", question: "Where is the end of a code kept?", by_session: true, next: [],
      options: [{ text: "With the booking", chosen: true, why: "It moves when the nights do." }, { text: "In the lock", why: "Nobody can change it from the office." }],
    } },
    { at: "2026-12-24T14:10:00Z", ...from, decision: {
      version: "5c1f09ab", kind: "question", question: "When does the gate code of a boat end that stays until the evening?", of: PEOPLE[KIM]!.name, of_id: PEOPLE[KIM]!.id,
      options: [
        { text: "At noon, as for everybody", why: "One rule, and nothing to explain at the gate." }, { text: "At the hour the skipper gives", why: "The page asks for it with the booking.", recommended: true },
        { text: "At midnight", why: "The next boat may be in the berth by then." },
      ],
    } },
  );
  code.updated_at = "2026-12-24T14:10:00Z";
  board.decided(code.id);
  return board;
}
