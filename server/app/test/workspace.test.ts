// The boards of a workspace at Trello together (work item 764): how they stand is said in one sentence and a line for each, one that is made
// there later waits for an owner's press, and the pages where whoever owns the team says what becomes of each.

import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Page } from "playwright-core";
import { happened, toldInOne } from "../src/core/followed.ts";
import type { Shown } from "../src/core/store.ts";
import { rowsOf } from "../src/core/look.ts";
import { boardThere, boardsThere, filtersOf, seenIn, tally } from "../src/core/view.ts";
import { allStand, boardsWait, dotOf, namesOf, readersSaid } from "../src/core/workspace.ts";
import type { BoardFollowed, BoardThere, BoardTold, FollowedAnswer, Item, UnreadThere } from "../src/shapes.ts";
import { TEAMS } from "../standin/server.ts";
import { WholeThere } from "../standin/whole.ts";
import { BROWSERS, dialog, KINDS, pick, Session, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";
import { inEachZone } from "./when.ts";

const NOW = Date.parse("2027-01-01T12:00:00Z");
const before_ = (minutes: number): string => new Date(NOW - minutes * 60_000).toISOString();
const board = (nth: number, its: Partial<BoardFollowed> = {}): BoardFollowed => ({
  id: `6b3444be00000000000000${nth.toString().padStart(2, "0")}`, name: ["Ferry app", "Quays and signs", "Crew rota"][nth]!, link: `https://trello.com/b/${nth}`, by: "kim", since: before_(600),
  is: "here", cards: [22, 4, 1][nth]!, read: before_(0.5), ...its,
});
const answer = (boards: BoardFollowed[], its: Partial<FollowedAnswer> = {}): FollowedAnswer => ({ workspace: "Strait Ferries", now: before_(0), boards, let_go: 0, is_whole: true, ...its });
const stand = (its: FollowedAnswer, isYours = true) => allStand(its, NOW, (id) => (id === "kim" ? "You" : "Dana"), isYours);

test("how several boards stand is one sentence, by what somebody has to see to first", () => {
  const title = (...boards: Partial<BoardFollowed>[]) => stand(answer(boards.map((one, nth) => board(nth, one)))).title;
  const alone = (...boards: Partial<BoardFollowed>[]) => { const { is_whole: _, ...its } = answer(boards.map((one, nth) => board(nth, one))); return stand(its).title; };
  const paused = { paused: { by: "kim", since: before_(20) } };
  const cut = (is: string) => ({ cut: { is, since: before_(30) } }) as Partial<BoardFollowed>;
  assert.equal(title({}, {}, {}), "Strait Ferries is in step");
  assert.deepEqual([alone({}, {}), alone({}, {}, {})], ["Both boards are in step", "All 3 boards are in step"]);
  assert.equal(title({}, paused, {}), "Quays and signs is paused");
  assert.equal(title(paused, paused, paused), "Strait Ferries is paused");
  assert.equal(title({}, paused, cut("taken_off")), "Crew rota is not in step");
  assert.equal(title({}, cut("moved_away"), cut("taken_off")), "2 boards are not in step");
  // One that is closed there is no fault.
  assert.equal(title({}, {}, cut("closed")), "Strait Ferries is in step");
  assert.equal(title({}, { is: "arriving", cards: 0 }, { is: "arriving", cards: 0 }), "Strait Ferries is on its way");
  // One that comes to others which are here long is one of its own.
  assert.equal(title({}, {}, { is: "arriving", cards: 0, since: before_(1) }), "Crew rota is on its way");
  assert.equal(title({}, {}, { writes: { by: "kim", since: before_(60), bar: "board_only_reads" } }), "Changes to Crew rota wait");
});

inEachZone(test, "a line of a board says what is so of it, and what whoever looks can do", () => {
  const rows = (its: FollowedAnswer, isYours = true) => stand(its, isYours).rows.map(({ name, says, is, act }) => [name, says, is, act ?? ""].join(" | "));
  const made = (minutes: number, nth: number) => `${Math.floor((NOW - minutes * 60_000) / 1000).toString(16)}00000000000000${nth.toString().padStart(2, "0")}`;
  const others = [
    { id: made(40, 7), name: "Winter timetable", link: "", since: before_(39) },
    { id: made(60_000, 8), name: "Harbour office", link: "", since: before_(39) },
    { id: made(60_000, 9), name: "Budget", link: "", since: before_(5000), left: { by: "kim", since: "2025-12-28T09:00:00Z" } },
    { id: made(60_000, 10), name: "Shop", link: "", since: before_(5000), left: { by: "dana", since: "2025-12-28T09:00:00Z" }, stayed: 4 },
  ];
  const said = rows(answer([board(0, { writes: { by: "kim", since: before_(60) } }), board(1), board(2, { cut: { is: "taken_off", since: before_(30) } } as Partial<BoardFollowed>)], { others }));
  assert.match(said[0]!, /^Winter timetable \| New there since .+\. It waits for your yes, and no card of it is here yet\. \| waits \| says$/);
  assert.match(said[1]!, /^Harbour office \| Open to Brigade since .+\. It waits for your yes/);
  assert.match(said[2]!, /^Crew rota \| Brigade cannot see it any more since .+ Somebody took Brigade off, or made the board private\. \| stopped \| back$/);
  assert.deepEqual(said.slice(3, 5), ["Ferry app | 22 cards. Changes made here go there too. | here | ", "Quays and signs | 4 cards. Changes made here stay here. | here | "]);
  assert.match(said[5]!, /^Budget \| Left on Trello by you on December 28, 2025\. Nothing of it is here\. \| left \| look$/);
  assert.match(said[6]!, /^Shop \| Dana let go of it on December 28, 2025\. Its 4 work items stay here\. \| left \| look$/);
  const again = rows(answer([board(0), board(1, { cut: { is: "added_again", since: before_(30) } } as Partial<BoardFollowed>)]))[0]!;
  assert.match(again, /^Quays and signs \| Brigade could not see it for a while, and can again\. .+ before you bring it back\. \| stopped \| back$/, "nobody need have taken it off");
  const longAgo = rows(answer([board(0), board(1, { cut: { is: "taken_off", since: "2025-12-21T12:00:00Z" } } as Partial<BoardFollowed>)]))[0]!;
  assert.match(longAgo, /^Quays and signs \| Brigade cannot see it any more since December 21, 2025\. /);
  // One that waits goes on by its own line where the page's first sentence is about another.
  const waits = [board(0), board(1, { paused: { by: "kim", since: before_(20) } }), board(2, { cut: { is: "taken_off", since: before_(30) } } as Partial<BoardFollowed>)];
  assert.match(rows(answer(waits))[1]!, /^Quays and signs \| 4 cards\. You paused it .+ \| waits \| go on$/);
  assert.match(rows(answer(waits.slice(0, 2)))[0]!, /^Quays and signs .+ \| waits \| $/, "there the page has one button for it");
  // Whoever is no owner can press nothing.
  assert.ok(rows(answer([board(0), board(1, { cut: { is: "moved_away", since: before_(30) } } as Partial<BoardFollowed>)]), false).every((one) => one.endsWith(" | ")));
  assert.deepEqual(rows(answer([board(0), board(1), board(2)])).map((one) => one.split(" | ")[1]), ["22 cards", "4 cards", "1 card"], "no word of changes where they go nowhere");
});

test("which boards come is asked only where there is a choice, and of one that was not read it is said why", () => {
  const there = (id: string, cards: number, comes = true) => ({ id, name: id.toUpperCase(), cards, comes }) as unknown as BoardThere;
  const unread = (id: string, why: UnreadThere["why"]): UnreadThere => ({ id, name: id.toUpperCase(), why });
  const rows = (boards: BoardThere[], left: UnreadThere[] = []) => rowsOf({ boards, room: 10_000 }, boards, left, {});
  const all = rows([there("a", 22), there("b", 4)]);
  assert.deepEqual([all.title, all.isToChoose, all.note, all.sum], ["2 boards", false, undefined, undefined]);
  assert.equal(rows([there("a", 22)]).title, "1 board");
  const full = rows([there("a", 7000), there("b", 3100, false)]);
  assert.deepEqual([full.title, full.note, full.sum], ["10,100 cards there, 10,000 here at most", "Choose which come. A board comes whole or not at all.", "7,000 cards come."]);
  assert.equal(rows([there("a", 7000), there("b", 3100)]).note, "Take out boards until it fits. A board comes whole or not at all.");
  // One too large by itself and one that did not answer leave the others no choice.
  const some = rows([there("a", 22)], [unread("b", "too_large"), unread("c", "unreadable")]);
  assert.deepEqual([some.isToChoose, some.isUnread, some.rows.map(({ says, canBeRead }) => [says, canBeRead])],
    [false, false, [[undefined, undefined], ["More than 10,000 cards, so it cannot come.", undefined], ["It could not be read from Trello.", "now"]]]);
  const many = rows([there("a", 22)], [unread("b", "too_many")]);
  assert.deepEqual([many.title, many.isToChoose, many.isUnread, many.rows[1]!.canBeRead], ["2 boards there, more than a team can follow", true, true, "with room"]);
});

test("a later board on its way stands first until it is here, and each that is not here yet has its sign", () => {
  const coming = { is: "arriving", cards: 0, of: 2, since: before_(1) } as const;
  const rows = (...boards: BoardFollowed[]) => stand(answer(boards)).rows.map(({ name, is }) => `${name} ${is}`);
  const off = { cut: { is: "taken_off", since: before_(30) } } as Partial<BoardFollowed>;
  assert.deepEqual(rows(board(0), board(1, off), board(2, coming)), ["Crew rota waits", "Quays and signs stopped", "Ferry app here"]);
  // Of those that come together with others the ones that stopped are seen first.
  const all = { is: "arriving", cards: 0 } as const;
  assert.deepEqual(rows(board(0), board(1, all), board(2, all)), ["Quays and signs waits", "Crew rota waits", "Ferry app here"]);
});

test("the way to the page has the colour of what stands at its top", () => {
  const dot = (...boards: Partial<BoardFollowed>[]) => dotOf(answer(boards.map((one, nth) => board(nth, one))));
  const writes = { writes: { by: "kim", since: before_(60), bar: "board_only_reads" } } as const;
  const cut = (is: string) => ({ cut: { is, since: before_(30) } }) as Partial<BoardFollowed>;
  assert.equal(dot({}, {}), undefined);
  assert.deepEqual(dot({}, writes), { says: "changes wait", isStopped: false });
  assert.deepEqual(dot(writes, cut("taken_off")), { says: "stopped", isStopped: true }, "red where both are so");
  assert.deepEqual(dot({ read: before_(30) }, writes), { says: "behind", isStopped: false });
  assert.equal(dot({}, cut("closed")), undefined, "the others are in step");
  const { is_whole: _, ...one } = answer([board(0, cut("closed"))]);
  assert.deepEqual(dotOf(one), { says: "stopped", isStopped: true });
  assert.deepEqual(dotOf({ ...one, boards: [board(0, writes)] }), { says: "changes wait", isStopped: false }, "and with one board alone");
});

test("boards that wait for an owner are one line on Home", () => {
  const made = Math.floor(NOW / 1000).toString(16);
  const all = ["Winter timetable", "Shop", "Budget", "Tickets"].map((name, nth) => ({ id: `${made}000000000000000${nth}`, name, link: "", since: before_(0) }));
  assert.equal(boardsWait({}), undefined);
  assert.equal(boardsWait({ others: [{ ...all[0]!, left: { by: "kim", since: before_(0) } }] }), undefined, "one that was left there waits no more");
  assert.deepEqual(boardsWait({ others: all.slice(0, 1) }), { ids: [all[0]!.id], title: "Winter timetable is a new board on Trello", says: "It waits for your yes. No card of it is here yet." });
  assert.equal(boardsWait({ others: [{ ...all[0]!, id: "6b3444be0000000000000001" }] })!.title, "Winter timetable is open to Brigade now on Trello");
  const says = (n: number) => boardsWait({ others: all.slice(0, n) })!;
  assert.deepEqual([says(2).title, says(2).says], ["2 boards on Trello wait for your yes", "No card of them is here yet."]);
  assert.equal(says(4).title, "4 boards on Trello wait for your yes");
});

test("what came by one press is told of in one line", () => {
  const came = (id: string, its: Partial<BoardTold> = {}): BoardTold => ({ id, tool: "trello", name: id, is: "came", by: "kim", at: before_(5), items: 10, with: { workspace: "Strait Ferries", since: before_(9) }, ...its });
  const { with: _, ...own } = came("Shop");
  const lines = toldInOne([came("Ferry app", { at: before_(3) }), came("Crew rota"), came("Quays", { items: 11 }), own, came("Later", { with: { workspace: "Strait Ferries", since: before_(1) } })]);
  assert.deepEqual(lines.map((one) => [one.name, happened(one)]), [["Strait Ferries", "brought it here · 3 boards, 31 work items"], ["Shop", "brought it here · 10 work items"], ["Later", "brought it here · 10 work items"]]);
  assert.equal(lines[0]!.at, before_(3), "the last of them says when");
  // One of them that somebody let go of is told of by itself.
  assert.deepEqual(toldInOne([came("Ferry app"), came("Crew rota", { is: "let_go" }), came("Quays")]).map(({ name }) => name), ["Strait Ferries", "Crew rota"]);
  // The archived cards of one that came with the others are told of in a line of their own.
  const both = toldInOne([came("Ferry app", { is: "archived", items: 3 }), came("Ferry app"), came("Quays")]);
  assert.deepEqual(both.map((one) => [one.name, happened(one)]), [["Ferry app", "brought its archived cards too · 3 work items"], ["Strait Ferries", "brought it here · 2 boards, 20 work items"]]);
  assert.equal(new Set(both.map(({ id }) => id)).size, 2);
});

test("who reads what goes to a board is said, and boards are named by their name or their number", () => {
  assert.deepEqual([readersSaid({ workspace: 38 }, "Strait Ferries"), readersSaid("workspace", ""), readersSaid({ board: 1 }, "S"), readersSaid("anybody", "S"), readersSaid(undefined, "S")],
    ["Everybody in Strait Ferries, 38 people", "Everybody in its workspace", "1 person can read it there", "Anybody on the web can read it there", ""]);
  assert.deepEqual([namesOf([{ name: "Shop" }]), namesOf([{ name: "Shop" }, { name: "Budget" }])], ["Shop", "2 boards"]);
});

test("the board can be filtered by the Trello board once work of two is here, and those that are only here are one of its values", () => {
  const item = (id: string, board_there?: string): Item => ({ id, number: 1, title: id, list: "todo", place: id, tags: [], comments: 0, state: "open", stands: "lists", created_at: "", updated_at: "", ...(board_there && { board_there }) }) as unknown as Item;
  const shown = (...items: Item[]) => ({ items, byId: new Map(), lists: [{ key: "todo", name: "Todo" }], past_lists: [], people: [], roadmap: [] }) as unknown as Shown;
  const two = shown(item("a", "Shop"), item("b", "Crew rota"), item("c", "Crew rota"), item("d"));
  assert.deepEqual(boardsThere(two), ["Crew rota", "Shop"]);
  assert.ok(filtersOf(two, {}).includes("board"));
  const one = shown(item("a", "Shop"), item("d"));
  assert.ok(!filtersOf(one, {}).includes("board"));
  assert.ok(filtersOf(one, { board: ["Shop"] }).includes("board"), "one that is on can be changed and taken off");
  assert.deepEqual(seenIn(two, { board: ["Shop", "none"] }).map(({ id }) => id), ["a", "d"]);
  assert.deepEqual([...tally(two, {}, "board")], [["Shop", 1], ["Crew rota", 2], ["none", 1]]);
  // Spaces of Jira are told apart the same way, also beside the work of a board that was let go of, and each is called what it is.
  const ferry = { ...item("e", "Ferry app"), key: "FERRY-41" };
  const quay = { ...item("f", "Quay app"), key: "QUAY-41" };
  assert.ok(!filtersOf(shown(ferry, item("d")), {}).includes("board"));
  const spaces = shown(ferry, quay, item("d"));
  assert.deepEqual([boardsThere(spaces), seenIn(spaces, { board: ["Quay app"] }).map(({ id }) => id), seenIn(spaces, { board: ["none"] }).map(({ id }) => id)], [["Ferry app", "Quay app"], ["f"], ["d"]]);
  assert.deepEqual([two, spaces, shown(item("a", "Shop"), ferry)].map((one) => boardThere(one).one), ["Trello board", "Jira space", "Board or space"]);
});

for (const name of BROWSERS) describe(`a workspace at Trello, in ${name}`, () => {
  let browser: Browser;
  before(async () => void (browser = await KINDS[name].launch()));
  after(() => browser.close());

  /** The team's owner, on an empty board, with a workspace of so many boards at Trello. */
  async function start(boards = 3): Promise<{ on: Session; whole: WholeThere }> {
    const on = await Session.start({ browser });
    const whole = new WholeThere(boards);
    on.server.switches.trials.set(`${TEAMS.ours} trello`, "everybody");
    Object.assign(on.server.switches, { look: "empty", owns: true, whole });
    on.board().held.clear();
    return { on, whole };
  }
  const its = (page: Page) => page.locator(".look");
  const followed = (page: Page) => page.locator(".followed");
  const line = (page: Page, board: string) => followed(page).getByRole("region", { name: "Boards" }).getByRole("listitem").filter({ hasText: board });
  /** All of them are brought, as the look shows it, and the page Trello is open. */
  async function brought(on: Session, whole: WholeThere): Promise<Page> {
    const page = await on.open("trello?workspace=6b3444be92b17fd207000001");
    await its(page).getByRole("button", { name: /^Bring / }).last().click();
    await until(() => whole.followed.length > 0 && whole.followed.every(({ is }) => is === "here"), "the boards are here");
    return on.open("trello");
  }

  test("all boards of a workspace are looked at as one, and come with one press", async () => {
    const { on, whole } = await start();
    try {
      const page = await on.open("home");
      await page.getByRole("button", { name: "Bring it from Trello" }).click();
      await dialog(page).getByText("the whole workspace").waitFor();
      await dialog(page).getByRole("button", { name: "See how it looks here: Strait Ferries" }).click();
      await page.getByText("This is how Strait Ferries will look here").waitFor();
      await page.getByText("30 cards").waitFor();
      const cards = page.locator(".board[data-look] .card .number");
      await cards.filter({ hasText: "Quays and signs" }).first().waitFor();
      await page.getByRole("button", { name: "Crew rota", exact: true }).click();
      await page.getByText("4 cards", { exact: true }).first().waitFor();
      assert.equal(await cards.filter({ hasText: "Crew rota" }).count(), 0, "one alone needs no name");
      await its(page).getByText("It waits for your yes.").waitFor();
      whole.stopsAt = 1;
      await its(page).getByRole("button", { name: /^Bring / }).last().click();
      await page.getByText(/Strait Ferries is on its way from Trello\. 1 of 3 boards is here\./).waitFor();
      whole.goesOn(on.board());
      await page.getByText(/Strait Ferries is here: 3 boards with 30 cards\./).waitFor();
      assert.deepEqual(whole.asked.filter(({ name }) => name === "bring").map(({ asks }) => (asks as { workspace?: string }).workspace), ["6b3444be92b17fd207000001"], "it was asked once, and for the workspace");
      await page.locator("#main .card .number").filter({ hasText: "Crew rota" }).first().waitFor();
      await page.goto(`${on.server.address}/app/${TEAMS.ours}/board?board=Crew+rota`);
      await page.getByText("4 work items").waitFor();
      assert.equal(await page.locator("#main .card .number").filter({ hasText: "Crew rota" }).count(), 0, "a filter for one leaves one in sight");
    } finally {
      await on.end();
    }
  });

  test("a board that is made there later waits, is told of on Home, and comes with one press or stays there", async () => {
    const { on, whole } = await start();
    try {
      await brought(on, whole);
      const made = whole.makes("Winter timetable");
      const page = await on.open("home");
      const waits = page.getByRole("link", { name: /Winter timetable is a new board on Trello/ });
      await waits.click();
      await page.waitForURL(/\/trello$/);
      await line(page, "Winter timetable").getByText(/^New there since .+ It waits for your yes, and no card of it is here yet\.$/).waitFor();
      assert.ok(!on.board().people.some(({ name }) => name === made.name));
      await line(page, "Winter timetable").getByRole("button", { name: "Leave it there: Winter timetable" }).click();
      await line(page, "Winter timetable").getByText(/^Left on Trello by you/).waitFor();
      await on.open("home");
      await page.getByRole("heading", { level: 1 }).first().waitFor();
      assert.equal(await waits.count(), 0);
      // It can still be brought, and the others are as they were.
      await on.open("trello");
      await line(page, "Winter timetable").getByRole("button", { name: /^See how it looks here/ }).click();
      await its(page).getByRole("button", { name: "Bring it here" }).click();
      await until(() => whole.on("Winter timetable")?.is === "here", "it is here");
      assert.equal(whole.followed.length, 4);
    } finally {
      await on.end();
    }
  });

  test("where there is no room for all of them their owner says which come, and one that could not be read is looked at again", async () => {
    const { on, whole } = await start();
    try {
      whole.there[0]!.size = 7200;
      whole.there[1]!.size = 3100;
      whole.there[2]!.isOut = true;
      const page = await on.open("trello?workspace=6b3444be92b17fd207000001");
      const bring = its(page).getByRole("button", { name: /^Bring / }).last();
      await its(page).getByText("It could not be read from Trello.").waitFor();
      const one = (name: RegExp) => its(page).getByRole("checkbox", { name });
      assert.deepEqual([await one(/^Ferry app/).isChecked(), await one(/^Quays and signs/).isChecked()], [true, false]);
      await one(/^Quays and signs/).locator("xpath=ancestor::label").click();
      await its(page).getByText("10,300 cards are ticked, and 10,000 can come.").waitFor();
      assert.equal(await bring.getAttribute("aria-disabled"), "true");
      await one(/^Ferry app/).locator("xpath=ancestor::label").click();
      await its(page).getByText("3,100 cards come.").waitFor();
      whole.there[2]!.isOut = false;
      await its(page).getByRole("button", { name: "Look again" }).click();
      await one(/^Crew rota/).waitFor();
      await pick(one(/^Crew rota/));
      assert.equal(await one(/^Ferry app/).isChecked(), false, "what was said of the others stands");
      await bring.click();
      await until(() => whole.followed.length === 2, "two come");
      // What was in front of them and did not come was left there, and waits for nobody.
      assert.deepEqual(whole.others.map(({ name, left }) => [name, left !== undefined]), [["Ferry app", true]]);
    } finally {
      await on.end();
    }
  });

  test("a board that waits while the others go on is had go on by its own line", async () => {
    const { on, whole } = await start();
    try {
      await brought(on, whole);
      const by = { by: whole.on("Ferry app").by, since: new Date().toISOString() };
      Object.assign(whole.on("Crew rota"), { paused: by });
      Object.assign(whole.on("Ferry app"), { cut: { is: "taken_off", since: by.since } });
      const page = await on.open("trello");
      await followed(page).getByRole("heading", { name: "Ferry app is not in step" }).waitFor();
      await line(page, "Crew rota").getByRole("button", { name: "Go on: Crew rota" }).click();
      await until(() => whole.on("Crew rota").paused === undefined, "it goes on");
      await line(page, "Crew rota").getByText(/^4 cards/).waitFor();
      assert.ok(whole.on("Ferry app").cut, "the other is as it was");
      // Why Brigade cannot see a board of a workspace nobody knows, so no word says that somebody took it off.
      whole.unseen.add(whole.on("Ferry app").id);
      await line(page, "Ferry app").getByRole("button", { name: "Bring it back: Ferry app" }).click();
      await dialog(page).getByText("Brigade cannot see that board on Trello.").waitFor();
      await dialog(page).getByText("Or, where somebody made the board private, let the whole workspace see it again.").waitFor();
      await dialog(page).getByRole("button", { name: "Close" }).click();
      await page.goto(page.url().replace(/trello.*/, "board"));
      await page.locator(".state-bar").getByText(/^Brigade cannot see Ferry app on Trello any more since /).waitFor();
    } finally {
      await on.end();
    }
  });

  test("each board has a yes of its own for what goes there, and one that Brigade may only read has none", async () => {
    const { on, whole } = await start();
    try {
      whole.there[2]!.only_reads = true;
      const page = await brought(on, whole);
      await followed(page).getByRole("button", { name: "Let them go to Trello…" }).click();
      const asks = dialog(page);
      await asks.getByText("Brigade may only read it").waitFor();
      assert.equal(await asks.getByRole("checkbox").count(), 2);
      assert.equal(await asks.getByRole("checkbox", { checked: true }).count(), 0, "none is ticked before an owner ticks it");
      await pick(asks.getByRole("checkbox", { name: /^Ferry app/ }));
      // Somebody adds it there while the window is open.
      delete whole.there[2]!.only_reads;
      await asks.getByRole("checkbox", { name: /^Crew rota/ }).waitFor();
      await asks.getByRole("button", { name: "Let them go to Ferry app" }).click();
      await followed(page).getByRole("heading", { name: "Changes made here go to Ferry app" }).waitFor();
      assert.deepEqual(whole.asked.filter(({ name }) => name === "write-back").map(({ asks }) => (asks as { board: string }).board), [whole.there[0]!.id]);
      await line(page, "Quays and signs").getByText("4 cards. Changes made here stay here.").waitFor();
    } finally {
      await on.end();
    }
  });

  test("one board is let go of, and the others go on", async () => {
    const { on, whole } = await start();
    try {
      const page = await brought(on, whole);
      await followed(page).getByRole("button", { name: "Let go of Trello…" }).click();
      assert.equal(await dialog(page).getByRole("checkbox", { checked: true }).count(), 0);
      await pick(dialog(page).getByRole("checkbox", { name: /^Crew rota/ }));
      await dialog(page).getByRole("button", { name: "Let go of Crew rota" }).click();
      await line(page, "Crew rota").getByText(/^You let go of it .+ Its 4 work items stay here\.$/).waitFor();
      await followed(page).getByRole("heading", { name: "Strait Ferries is in step" }).waitFor();
      assert.deepEqual(whole.followed.map(({ name }) => name), ["Ferry app", "Quays and signs"]);
    } finally {
      await on.end();
    }
  });

  withEachLetters(test, "the name of its board takes a card's line up to the person, and leaves room for the box once that is there", async () => {
    const { on, whole } = await start();
    try {
      whole.there[1]!.name = "Quays and signs of the whole northern harbour";
      const page = await on.open("trello?workspace=6b3444be92b17fd207000001");
      const card = page.locator("li", { has: page.locator(".card", { hasText: "Paint the bike lane" }) }).first();
      /** How far the name ends before the person, and before the box. */
      const room = () => card.evaluate((li) => {
        const [name, who, pick] = [".cut", ".who", ".pick"].map((one) => li.querySelector(one)?.getBoundingClientRect());
        return { who: Math.round(who!.left - name!.right), box: pick ? Math.round(pick.left - name!.right) : undefined };
      });
      await card.waitFor();
      assert.deepEqual(await room(), { who: 8, box: undefined }, "nothing can be chosen in the look");
      await brought(on, whole);
      await on.open("board");
      await card.waitFor();
      await page.mouse.move(0, 0);
      assert.equal((await room()).who, 8);
      await card.hover();
      const { box } = await room();
      assert.ok(box !== undefined && box >= 0, `the box is ${box} behind the name`);
    } finally {
      await on.end();
    }
  });

  withEachLetters(test, "on a phone nothing runs over the edge, and what can be pressed in a window stays in sight", async () => {
    const { on, whole } = await start(12);
    try {
      whole.there[1]!.name = "Quays and signs of the whole northern harbour";
      whole.there[3]!.only_reads = true;
      await brought(on, whole);
      whole.makes("Ticket office");
      const page = await on.another({ viewport: { width: 375, height: 700 } });
      const wide = () => page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
      await on.open("trello", TEAMS.ours, page);
      await followed(page).getByRole("button", { name: /^Show all/ }).click();
      await line(page, "Ticket office").waitFor();
      assert.ok((await wide()) <= 0, "the page is as wide as the phone");
      for (const opens of ["Let them go to Trello…", "Let go of Trello…"]) {
        await followed(page).getByRole("button", { name: opens }).click();
        await dialog(page).getByRole("checkbox").first().waitFor();
        for (const button of await dialog(page).locator(".acts button").all()) {
          const box = (await button.boundingBox())!;
          assert.ok(box.x >= 0 && box.x + box.width <= 375 && box.y + box.height <= 700, `${opens}: ${await button.innerText()}`);
        }
        await dialog(page).locator(".acts button").first().click();
      }
    } finally {
      await on.end();
    }
  });
});
