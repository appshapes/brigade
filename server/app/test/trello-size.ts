// A Trello board of a given size is brought by the built server, first its open cards and then the archived ones, and what that takes is
// said (work item 777): how long, how many questions to Trello, what memory and what room on the disk, and what a person sees. Nothing
// here fails for a time, since a time is the machine's too, and that is why no suite runs this file; it is here and not in scripts/ because it
// drives the app with what the tests of the app drive it with. Everything on the board is made up by a fixed seed.
//
//   make -C ../.. server-build; BRIGADE_SERVER=../target/release/brigade-server node test/trello-size.ts
//
//   OPEN=75, ARCHIVED=1000, HIGHEST=2700, COMMENTS=3   how many cards stand and were archived, their highest number, and comments for each card
//   ANSWERS=200                         how long the stand-in for Trello takes for one answer, in milliseconds
//   PICTURES=<directory>                where pictures of the pages go
//   KILLS=1                             ends the server once in the middle of each, as a crash does, and starts it again
//   ROUNDS=3                            lets go of the board and brings it again, each time with as many more archived cards
//   BUSY=20, EACH_MINUTE=40             for how many minutes cards change there after that, and how many each minute
//   QUIET=17                            for how many minutes nothing happens then: a reading is kept in memory for fifteen

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { dialog, KINDS, newContext } from "./browser.ts";
import { example, Real } from "./real.ts";

const given = (name: string, usual: number): number => Number(process.env[name] ?? usual);
const [OPEN, ARCHIVED, HIGHEST, COMMENTS, ANSWERS] = [given("OPEN", 75), given("ARCHIVED", 1000), given("HIGHEST", 2700), given("COMMENTS", 3), given("ANSWERS", 200)];
const [ROUNDS, BUSY, EACH_MINUTE, QUIET] = [given("ROUNDS", 1), given("BUSY", 0), given("EACH_MINUTE", 40), given("QUIET", 0)];
/** Longer than the archived cards of a board take that has as many as can come. */
const LONG = 60 * 60_000;

// What is there.

/** Numbers by chance that are the same each time (mulberry32). */
let seed = 777;
const chance = (): number => {
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 2 ** 32;
};
const below = (n: number): number => Math.floor(chance() * n);
const of = <T>(all: readonly T[]): T => all[below(all.length)]!;
const WORDS = "the a quay ferry ticket sail map harbour crew deck late early price sign lamp rope tide clock gate queue paper phone screen button order seat bike dog storm wind light north island bridge engine report list name date change show hide print send read move open close first last new old small large when after before without between only again".split(" ");
const words = (n: number): string => {
  const all = Array.from({ length: n }, () => of(WORDS)).join(" ");
  return all.charAt(0).toUpperCase() + all.slice(1);
};
const text = (length: number): string => {
  let all = "";
  while (all.length < length) all += `${words(6 + below(14))}${chance() < 0.2 ? ".\n\n" : ". "}`;
  return all.trim();
};

let made = 0;
/** An id as Trello makes one: the second first, and then what nothing else has. */
const id = (at: number): string => `${Math.floor(at / 1000).toString(16).padStart(8, "0")}${(++made).toString(16).padStart(16, "0")}`;
const iso = (at: number): string => new Date(at).toISOString();
const DAY = 86_400_000;
const NOW = Date.now();
const BEGAN = NOW - 1200 * DAY;

const ACCOUNT = { id: id(BEGAN), fullName: "Brigade (sync)", username: "brigadesync" };
const NAMES = ["Kim Ortiz", "Dana Whitfield", "Jonas Beck", "Mira Sund", "Sam Okafor", "Ines Vale", "Rui Marsh"];
const people = NAMES.map((fullName) => ({ id: id(BEGAN), fullName, username: fullName.toLowerCase().replace(" ", "") }));
const lists = ["Ideas", "Next up", "In progress", "In review", "Waits", "To test", "Released", "Done"].map((name, nth) => ({ id: id(BEGAN + nth * 1000), name, closed: false, pos: (nth + 1) * 1000 }));
const labels = ["App", "Web", "Bug", "Harbour", "Print", "Prices", "Crew", "Later", "Small", "Large", "Help", "Texts"].map((name, nth) => ({
  id: id(BEGAN), name, color: ["blue", "green", "red", "yellow", "purple", "orange"][nth % 6],
}));

const board = {
  id: id(BEGAN), name: "Ferry app", desc: "", closed: false, idOrganization: id(BEGAN), organization: { displayName: "Strait Ferries" },
  prefs: { permissionLevel: "private" }, shortUrl: "https://trello.com/b/MadeUp", idMemberCreator: people[0]!.id, dateLastActivity: iso(NOW - DAY),
  lists, labels, members: [ACCOUNT, ...people], pluginData: [],
  memberships: [ACCOUNT, ...people].map((one, nth) => ({ id: id(BEGAN), idMember: one.id, memberType: nth === 1 ? "admin" : "normal", unconfirmed: false, deactivated: false })),
};

type Card = Record<string, unknown> & { id: string; idShort: number; name: string; closed: boolean; dueComplete: boolean };
type Entry = Record<string, unknown> & { id: string; type: string; date: string; data: { card?: { id: string }; [what: string]: unknown } };
const cards: Card[] = [];
const history: Entry[] = [];

const entry = (type: string, at: number, by: (typeof people)[number], data: Entry["data"]): number =>
  history.push({ id: id(at), type, date: iso(at), idMemberCreator: by.id, memberCreator: by, data: { board: { id: board.id, name: board.name }, ...data } });

/** The numbers of the cards, the highest among them: the others were deleted, or are other things that Trello counted. */
function numbers(): number[] {
  const all = new Set([HIGHEST]);
  while (all.size < OPEN + ARCHIVED) all.add(1 + below(HIGHEST));
  return [...all].sort((a, b) => a - b);
}

function fill(): void {
  const all = numbers();
  // The newest are open, but for some that nobody ever took.
  const open = new Set(all.slice(-Math.ceil(OPEN * 0.8)));
  while (open.size < OPEN) open.add(of(all));
  for (const number of all) add(number, open.has(number));
  entry("addMemberToBoard", NOW - DAY, people[0]!, { idMemberAdded: ACCOUNT.id, memberType: "normal" });
}

function add(number: number, isOpen: boolean): void {
  const at = BEGAN + (Math.min(number, HIGHEST) / HIGHEST) * (NOW - BEGAN - 3 * DAY);
  const ended = Math.min(NOW - DAY, at + chance() * 60 * DAY);
  const by = of(people);
  const name = words(4 + below(9));
  const list = of(isOpen ? lists.slice(0, 7) : chance() < 0.7 ? lists.slice(6) : lists);
  const card = { id: id(at), name, idShort: number };
  entry("createCard", at, by, { card, list: { id: list.id, name: list.name } });
  // A few are talked about at length.
  const notes = chance() < 0.01 ? 30 + below(30) : Math.round(chance() * 2 * COMMENTS);
  for (let nth = 1; nth <= notes; nth++) entry("commentCard", at + ((ended - at) * nth) / (notes + 1), of(people), { card, list: { id: list.id }, idCard: card.id, text: text(30 + below(400)) });
  cards.push({
    ...card, desc: chance() < 0.03 ? text(5000 + below(10_000)) : chance() < 0.6 ? text(80 + below(900)) : "", closed: !isOpen, idBoard: board.id, idList: list.id,
    idLabels: labels.filter(() => chance() < 0.1).map(({ id }) => id), idMembers: people.filter(() => chance() < 0.15).map(({ id }) => id),
    pos: 65_536 * (cards.length + 1), due: null, start: null, dueComplete: isOpen ? chance() < 5 / OPEN : chance() < 0.58, dateLastActivity: iso(ended),
    shortUrl: `https://trello.com/c/MadeUp${number}`, badges: { attachments: chance() < 0.15 ? 1 + below(3) : 0, comments: notes }, cardRole: null, isTemplate: false,
    mirrorSourceId: null, cover: {}, customFieldItems: [], stickers: [],
    checklists: chance() < 0.03 ? [{ id: id(at), idCard: card.id, name: "To do", pos: 1, checkItems: Array.from({ length: 4 }, (_, nth) => ({ id: id(at), name: words(4), state: nth < 2 ? "complete" : "incomplete", pos: nth })) }] : [],
  });
}

/** Some cards that are open there get a comment, and some of them another name. */
function goesOn(): void {
  const open = cards.filter(({ closed }) => !closed);
  for (let nth = 0; nth < EACH_MINUTE; nth++) {
    const [card, at, by] = [of(open), Date.now(), of(people)];
    entry("commentCard", at, by, { card, list: { id: card.idList }, idCard: card.id, text: text(30 + below(400)) });
    if (chance() < 0.3) {
      const was = card.name;
      card.name = words(4 + below(9));
      entry("updateCard", at, by, { card, list: { id: card.idList }, old: { name: was } });
    }
    card.dateLastActivity = board.dateLastActivity = iso(at);
  }
}

// The stand-in for Trello.

/** When it was asked, and what. */
const asked: { at: number; path: string }[] = [];
let tooMuch = 0;
/** The most questions within ten seconds, which is how Trello counts: a hundred for a token, and three hundred for a key. Of those for a member it
 * answers a hundred in fifteen minutes. */
const busiest = (since = 0, stretch = 10_000, path = ""): number => {
  const times = asked.filter((one) => one.at >= since && one.path.startsWith(path)).map(({ at }) => at);
  let [from, most] = [0, 0];
  times.forEach((at, nth) => {
    while (times[from]! <= at - stretch) from++;
    most = Math.max(most, nth - from + 1);
  });
  return most;
};

function answers(url: URL): unknown {
  const { pathname, searchParams: query } = url;
  const page = <T extends { id: string }>(all: T[]): T[] => {
    const before = query.get("before");
    return all.filter(({ id }) => before === null || id < before).sort((a, b) => (a.id < b.id ? 1 : -1)).slice(0, Math.min(1000, Number(query.get("limit") ?? 50)));
  };
  const actions = (kinds: string | null, all: Entry[]) => all.filter(({ type }) => kinds?.split(",").includes(type));
  const at = `/1/boards/${board.id}`;
  if (pathname === "/1/members/me") return query.has("boards") ? { ...ACCOUNT, boards: [board], organizations: [] } : ACCOUNT;
  if (pathname === at) return board;
  if (pathname === `${at}/memberships`) return board.memberships;
  if (pathname === `${at}/actions`) return page(actions(query.get("filter"), history).filter(({ date }) => date > (query.get("since") ?? "")));
  if (pathname === `${at}/cards/visible`) return page(cards.filter(({ closed }) => !closed));
  // Of all of them no more is asked than that they are there, and where.
  if (pathname === `${at}/cards/all`) return page(cards).map((card) => Object.fromEntries(query.get("fields")!.split(",").map((name) => [name, card[name]])));
  const card = cards.find(({ id }) => pathname === `/1/cards/${id}`);
  return card && { ...card, actions: actions(query.get("actions"), history.filter(({ data }) => data.card?.id === card.id)) };
}

async function trello(): Promise<{ config: object; close: () => Promise<void> }> {
  const server = createServer((question, answer) => {
    const url = new URL(question.url!, "http://trello");
    asked.push({ at: Date.now(), path: url.pathname });
    const isTooMuch = asked.filter(({ at }) => at > Date.now() - 10_000).length > 100;
    if (isTooMuch) tooMuch++;
    const said = isTooMuch ? undefined : answers(url);
    setTimeout(() => answer.writeHead(isTooMuch ? 429 : said ? 200 : 404, { "Content-Type": "application/json" }).end(JSON.stringify(said ?? "no")), ANSWERS);
  });
  await new Promise<void>((then) => server.listen(0, "127.0.0.1", then));
  const scratch = await mkdtemp(join(tmpdir(), "brigade-trello-"));
  const file = join(scratch, "word");
  await writeFile(file, "aWordForTests");
  return {
    config: { mail_address: "brigade@ferry.example", api_key_file: file, token_file: file, stand_in: `http://127.0.0.1:${(server.address() as AddressInfo).port}` },
    close: async () => {
      server.closeAllConnections();
      await new Promise((over) => server.close(over));
      await rm(scratch, { recursive: true, force: true });
    },
  };
}

// The rehearsal.

const say = (what: string, is: unknown): void => console.log(`${what.padEnd(46)} ${is}`);
const seconds = (ms: number): string => `${(ms / 1000).toFixed(1)} s`;
const kilobytes = (path: string): number => Number(execFileSync("du", ["-sk", path], { encoding: "utf8" }).split("\t")[0]);

/** The memory that the server has, watched from now on. */
function memory(real: Real): { most: () => number; now: () => number; end: () => void } {
  const now = () => {
    try {
      return Number(execFileSync("ps", ["-o", "rss=", "-p", `${real.pid}`], { encoding: "utf8" })) / 1024;
    } catch {
      return 0;
    }
  };
  let most = now();
  const timer = setInterval(() => (most = Math.max(most, now())), 250);
  return { most: () => most, now, end: () => clearInterval(timer) };
}

/** What the server has asked for and not given back, where the system tells (macOS): the rest of its memory is only kept for the next time. */
function used(real: Real): string {
  try {
    const all = execFileSync("vmmap", ["--summary", `${real.pid}`], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] });
    return all.split("\n").filter((line) => /MallocZone/.test(line)).map((line) => line.trim().split(/\s+/)[6]).join(" and ");
  } catch {
    return "not told";
  }
}

fill();
const at = await trello();
// A board is there from the first change of it on.
const real = await Real.start((await example()).files.slice(0, 1), undefined, { trello: at.config }, "feed");
const browser = await KINDS.chromium.launch({ args: await real.trusted() });
const watched = memory(real);
const isKilled = process.env.KILLS === "1";
const pictures = process.env.PICTURES;
if (pictures) await mkdir(pictures, { recursive: true });
try {
  const context = await newContext(browser, { viewport: { width: 1280, height: 900 } }, true);
  context.setDefaultTimeout(60_000);
  const page = await context.newPage();
  const faults: string[] = [];
  page.on("pageerror", (error) => faults.push(`${error.stack}`));
  const picture = async (name: string) => void (pictures && (await page.screenshot({ path: join(pictures, `${name}.png`) })));
  const to = (path: string) => page.goto(`${real.address}/app/${real.team}/${path}`);
  const part = (name: string) => page.getByRole("region", { name });
  const comes = async (isSo: () => Promise<boolean>, what: string) => {
    const end = Date.now() + LONG;
    while (!(await isSo())) assert.ok(Date.now() < end, what), await page.waitForTimeout(50);
  };
  /** Ends the server once `isSo`, and starts it again. */
  const crash = async (isSo: () => Promise<boolean>, what: string) => {
    if (!isKilled) return;
    await comes(isSo, what);
    await real.ends();
    say(`${what}: started again in`, seconds(await real.runs()));
  };
  /** All of the board as a machine that has nothing of it fetches it, one page after the other. */
  const everything = async () => {
    const all: { path: string; content: string }[] = [];
    for (let after: unknown = null; ; ) {
      const { changes, cursor, more } = (await real.member("changes", { after })) as { changes: typeof all; cursor: string; more: boolean };
      all.push(...changes);
      if (!more) return all;
      after = cursor;
    }
  };
  const count = async (says: RegExp) => Number((await page.locator("body").innerText()).match(says)?.[1]?.replace(",", "") ?? 0);

  say("cards, open and archived", `${cards.filter(({ closed }) => !closed).length} and ${cards.filter(({ closed }) => closed).length}`);
  say("comments", history.filter(({ type }) => type === "commentCard").length);
  say("marked complete, open and archived", `${cards.filter(({ closed, dueComplete }) => !closed && dueComplete).length} and ${cards.filter(({ closed, dueComplete }) => closed && dueComplete).length}`);
  say("memory before", `${watched.now().toFixed(0)} MB`);
  const disk = kilobytes(real.data);

  await page.goto(await real.own());
  real.who = "Dana";
  await page.getByRole("button", { name: "Yes, it is mine" }).click();
  await page.getByRole("button", { name: "Sign in with Google" }).click();
  await page.locator(".side").getByRole("link", { name: "People" }).click();
  await page.getByRole("group", { name: "Trello is on for" }).getByRole("button", { name: "Everybody" }).click();
  await page.locator(".side").getByRole("link", { name: "Lists" }).click();
  await page.getByRole("button", { name: "Bring it from Trello" }).click();
  const see = dialog(page).getByRole("button", { name: "See how it looks here: Ferry app" });
  await see.waitFor();

  let from = Date.now();
  await see.click();
  const look = page.locator(".look");
  await look.getByRole("heading", { name: "Bring Ferry app here?" }).waitFor();
  say("the look is there after", seconds(Date.now() - from));
  await picture("1-look");

  from = Date.now();
  await look.getByRole("button", { name: "Bring it here" }).click();
  await crash(async () => (await count(/([\d,]+) of [\d,]+ cards are here/)) > 0 || (await page.getByText("is here, with").count()) > 0, "a crash in the first bring");
  await page.getByText(/Ferry app is here, with/).waitFor({ timeout: LONG });
  say("the open cards are here after", seconds(Date.now() - from));
  say("questions to Trello until then", `${asked.length}, at most ${busiest()} in ten seconds`);
  await to("trello");
  await page.getByRole("heading", { name: "Ferry app is in step" }).waitFor();
  await picture("2-in-step");
  say("on the disk then", `${kilobytes(real.data) - disk} KB more`);

  const line = page.locator(".page.trello .archived");
  await line.getByRole("button", { name: "Bring them too…" }).click();
  await picture("3-asks");
  const before = asked.length;
  from = Date.now();
  await dialog(page).getByRole("button", { name: /^Bring [\d,]+ cards$/ }).click();
  const isHere = page.getByText(/archived cards of Ferry app are here\./);
  const some = async (more: number) => (await isHere.count()) > 0 || (await count(/([\d,]+) of [\d,]+ are here\./)) > more;
  await comes(() => some(0), "the first of them are here");
  say("the first archived ones are here after", seconds(Date.now() - from));
  await crash(() => some(ARCHIVED * 0.4), "a crash in the second press");
  await picture("4-on-their-way");
  // Somebody works meanwhile: how long the server takes to give the whole board.
  const own: number[] = [];
  const held: string[] = [];
  const end = Date.now() + LONG;
  while ((await isHere.count()) === 0) {
    assert.ok(Date.now() < end, "the archived cards are here");
    const since = performance.now();
    await everything();
    own.push(performance.now() - since);
    if (own.length % 15 === 1) held.push(watched.now().toFixed(0));
    await page.waitForTimeout(2000);
  }
  say("the archived cards are here after", seconds(Date.now() - from));
  say("a whole reading of the board meanwhile", own.length > 0 ? `at most ${Math.max(...own).toFixed(0)} ms` : "none, they were here at once");
  say("questions to Trello for them", `${asked.length - before}, at most ${busiest(from)} in ten seconds`);
  say("questions for a member", `at most ${busiest(0, 900_000, "/1/members")} in fifteen minutes`);
  say("answers that said it was too much", tooMuch);
  await picture("5-here");
  say("on the disk then", `${kilobytes(real.data) - disk} KB more`);
  say("memory meanwhile, in even steps", `${held.join(", ")} MB`);
  say("memory at its peak, and now", `${watched.most().toFixed(0)} MB, ${watched.now().toFixed(0)} MB`);

  const says = (when: string) => say(`memory ${when}`, `${watched.now().toFixed(0)} MB, in use ${used(real)}`);
  says("after the first press");
  for (let round = 2; round <= ROUNDS; round++) {
    await to("trello");
    await page.getByRole("button", { name: "Let go of it…" }).click();
    await dialog(page).getByRole("button", { name: "Let go of it", exact: true }).click();
    await dialog(page).waitFor({ state: "detached" });
    const highest = Math.max(...cards.map(({ idShort }) => idShort));
    for (let nth = 1; nth <= ARCHIVED; nth++) add(highest + nth, false);
    await to("lists");
    await page.getByRole("button", { name: "Bring it from Trello" }).click();
    await see.click();
    await look.getByRole("button", { name: "Bring it here" }).click();
    await page.getByText(/Ferry app is here, with/).waitFor({ timeout: LONG });
    await to("trello");
    says(`after bring ${round}`);
    await line.getByRole("button", { name: "Bring them too…" }).click();
    await dialog(page).getByRole("button", { name: /^Bring [\d,]+ cards$/ }).click();
    await isHere.waitFor({ timeout: LONG });
    says(`after press ${round}`);
  }
  for (let minute = 1; minute <= BUSY; minute++) {
    goesOn();
    await page.waitForTimeout(60_000);
    if (minute % 5 === 0) says(`after ${minute} busy minutes`);
  }
  for (let minute = 1; minute <= QUIET; minute++) {
    await page.waitForTimeout(60_000);
    if (minute === 10 || minute === QUIET) says(`after ${minute} quiet minutes`);
  }

  // What a person sees afterwards.
  const opens = async (path: string, what: string) => {
    const since = Date.now();
    await to(path);
    await page.locator(what).first().waitFor();
    return `${Date.now() - since} ms`;
  };
  say("Home opens in", await opens("", "main h1, main h2"));
  // After busy minutes what changed since stands there instead.
  if (BUSY === 0) await part("What changed").getByText("archived cards too").waitFor();
  say("what is news on Home", JSON.stringify((await part("What changed").innerText()).split("\n").filter(Boolean)));
  await picture("6-home");
  say("the board opens in", await opens("board", ".board [data-id]"));
  say("the lists", (await page.locator(".column h2").allInnerTexts()).map((head) => head.replace(/\s+/g, " ")).join(", "));
  await picture("7-board");
  say("the ended work opens in", await opens("board?state=ended", ".board [data-id]"));
  say("it is in these lists", (await page.locator(".column h2").allInnerTexts()).map((head) => head.replace(/\s+/g, " ")).join(", "));
  await picture("8-ended");
  const old = cards.filter(({ closed }) => closed).sort((a, b) => a.idShort - b.idShort)[3]!;
  const since = Date.now();
  await to(`search?words=${old.idShort}`);
  await page.locator("#main [data-id]", { hasText: old.name }).first().waitFor();
  say(`a search for the number ${old.idShort} finds it in`, `${Date.now() - since} ms`);
  await picture("9-search");

  says("before it ends");
  await real.ends("SIGTERM");
  say("the server starts on all of it in", seconds(await real.runs()));
  says("after a start");
  await to("board");
  await page.locator(".board [data-id]").first().waitFor();
  says("once somebody looks");
  const changes = await everything();
  // The last number that each was given: the first new round one is given once to a card, which has its own again at once.
  const numbers = new Map<string, number>();
  for (const { item, set } of changes.sort((a, b) => (a.path < b.path ? -1 : 1)).map(({ content }) => JSON.parse(content))) if (typeof set?.number === "number") numbers.set(item, set.number);
  const their = [...numbers.values()];
  say("changes on the board", changes.length);
  say("work items, and different numbers", `${their.length}, ${new Set(their).size}`);
  say("cards whose number is their own here", `${cards.filter(({ idShort }) => their.includes(idShort)).length} of ${cards.length}`);

  await to("board");
  await page.getByRole("button", { name: "New work item" }).first().click();
  await dialog(page).getByLabel("Title").fill("Water the plants");
  await dialog(page).getByRole("button", { name: "Add the work item" }).click();
  const fresh = page.locator(".board [data-id]", { hasText: "Water the plants" });
  await comes(async () => /\d/.test(await fresh.innerText()), "new work has its number");
  say("new work here is", (await fresh.innerText()).replace(/\s+/g, " "));
  await picture("10-new");
  say("faults on the page", faults.length === 0 ? "none" : faults.join("\n"));
  say("the server's log", real.said.trim() || "nothing");
} finally {
  watched.end();
  await browser.close();
  await real.close();
  await at.close();
}
