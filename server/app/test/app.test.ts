// The app in Chromium: what it shows, every act by mouse and by keyboard, and what happens when an act does not go well.

import assert from "node:assert/strict";
import { after, afterEach, before, beforeEach, describe, test } from "node:test";
import { chromium, type Browser, type Page, type Request } from "playwright-core";
import type { Act, Refusal } from "../src/shapes.ts";
import { elsewhere, TEAMS } from "../standin/server.ts";
import { card, chip, choose, column, dialog, drag, edit, panel, Session, tabTo, until, waiting } from "./browser.ts";

let browser: Browser;
let on: Session;
before(async () => (browser = await chromium.launch()));
after(() => browser.close());
beforeEach(async () => (on = await Session.start({ browser })));
afterEach(() => on.end());

/** Somebody else who uses the same browser. */
const ROBIN = { id: "b2", provider: "google", name: "Robin", address: "robin@example.com" } as const;
const told = () => on.page.locator(".told");
const isMac = process.platform === "darwin";
const send = isMac ? "Meta+Enter" : "Control+Enter";

/** Has the roadmap items stand where a test wants them: what is under each is done, in Doing or in Todo. */
const standing = (goal: string, list: "done" | "doing" | "todo") => {
  for (const { whole } of [...on.board().held.values()].filter(({ whole }) => whole.roadmap === goal && !whole.closed)) {
    elsewhere(on.board(), { do: "state", id: whole.id, is: list === "done" ? "done" : "open" });
    elsewhere(on.board(), { do: "move", id: whole.id, list });
  }
};

describe("what is shown", () => {
  test("the board has every open work item, in its list, and says what a hidden list holds", async () => {
    const page = await on.open();
    for (const { key, name, hidden } of on.board().lists) {
      const there = [...on.board().held.values()].filter(({ whole }) => whole.list === key && !whole.closed && !whole.kind).length;
      if (hidden) await page.getByRole("button", { name: `${there} put off` }).waitFor();
      else assert.equal(await column(page, key).locator("h2").innerText(), `${name} ${there}`);
    }
    // One is in a list that the board has no more: it is shown, and the list can come back.
    const past = page.locator("section.column", { hasText: "Not on the board any more" });
    assert.equal(await past.locator("[data-id]").count(), 1);
    await past.getByRole("button").click();
    await column(page, on.board().lists.at(-1)!.key).locator("[data-id]").waitFor();
    assert.equal(on.board().lists.at(-1)!.name, "Ideas");
  });

  test("what is filtered, ordered and shown is in the address, and goes back with it", async () => {
    const page = await on.open();
    // A kind and then its values, or the words themselves at once.
    await page.getByRole("button", { name: "Filter", exact: true }).click();
    await dialog(page).getByRole("option", { name: "Tag", exact: true }).click();
    await page.keyboard.type("bill");
    await page.keyboard.press("Enter");
    await dialog(page).getByRole("button", { name: "Done" }).click();
    await page.keyboard.press("f");
    await page.keyboard.type("the");
    await page.keyboard.press("Enter");
    await until(() => new URL(page.url()).search === "?tag=billing&words=the", "the filters in the address");
    const fits = [...on.board().held.values()].filter(({ whole }) => !whole.closed && !whole.kind && whole.tags.includes("billing") && /the/i.test(whole.title));
    const hidden = new Set(on.board().lists.filter((list) => list.hidden).map(({ key }) => key));
    const seen = fits.filter(({ whole }) => !hidden.has(whole.list)).length;
    await page.getByText(`${seen} work items`).waitFor();
    await page.getByRole("button", { name: "Display" }).click();
    await dialog(page).getByText("Rows").click();
    await page.keyboard.press("Escape");
    await page.locator(".as-list").waitFor();
    const address = page.url();
    await page.locator("#main [data-id]").first().click();
    await panel(page).waitFor();
    await page.goBack();
    await panel(page).waitFor({ state: "detached" });
    assert.equal(page.url(), address);
    await page.reload();
    await page.getByText(`${seen} work items`).waitFor();
    assert.equal(await page.getByLabel("Words in the title").inputValue(), "the");
    await page.getByRole("button", { name: /^Take off the filter: Tag/ }).click();
    await until(() => !page.url().includes("tag="), "the filter off");
  });

  test("changes in a row are one line with the last of them, and the box for a comment is near", async () => {
    const item = on.some(({ list, comments }) => list === "todo" && comments.length === 0);
    for (const list of ["doing", "review", "doing", "todo", "doing", "review"]) elsewhere(on.board(), { do: "move", id: item.id, list });
    // What was done in one millisecond has no order: the changes come first then.
    const later = () => new Promise((then) => setTimeout(then, 5));
    await later();
    elsewhere(on.board(), { do: "comment", id: item.id, text: "And then this" });
    await later();
    elsewhere(on.board(), { do: "tag", id: item.id, add: ["once"], remove: [] });
    elsewhere(on.board(), { do: "tag", id: item.id, add: ["twice"], remove: [] });
    const page = await on.open(`board/${item.id}`);
    const told = panel(page).locator(".story > li");
    await panel(page).getByText("And then this").waitFor();
    const [all] = [on.there(item.id).history.filter(({ what }) => what !== "commented")];
    const first = all.length - 2;
    // The first ones are one line and the last of them; two after the comment are no more than two lines.
    assert.deepEqual(await told.evaluateAll((all) => all.map((one) => one.className)), ["event", "event", "comment", "event", "event"]);
    const more = told.first().getByRole("button", { name: `${first - 1} changes before this one` });
    assert.match(await told.nth(1).innerText(), /to Review/);
    await more.click();
    assert.equal(await told.count(), first + 4);
    await told.first().getByRole("button", { name: "Fold these changes" }).click();
    assert.equal(await told.count(), 5);
  });

  test("a work item has its texts, comments and history, and its number in a text leads to it", async () => {
    const item = on.some(({ comments }) => comments.length > 0);
    const other = on.some(({ id }) => id !== item.id);
    elsewhere(on.board(), { do: "comment", id: item.id, text: `See work item ${other.number}, **now**.` });
    const page = await on.open(`board/${item.id}`);
    await panel(page).getByRole("heading", { name: item.title }).waitFor();
    const comment = panel(page).locator(".comment").last();
    assert.equal(await comment.locator("strong").innerText(), "now");
    assert.match(await comment.innerText(), /sam\s+in worker/);
    await comment.getByRole("link", { name: `work item ${other.number}` }).click();
    await panel(page).getByRole("heading", { name: other.title }).waitFor();
  });

  test("a hostile text is a text", async () => {
    const item = on.some(() => true);
    const text = `<img src=x onerror="document.title='gone'"> [a](javascript:alert(1)) ![b](https://example.com/b.png) <https://example.com/c>`;
    elsewhere(on.board(), { do: "comment", id: item.id, text });
    const page = await on.open(`board/${item.id}`);
    const comment = panel(page).locator(".comment").last();
    await comment.waitFor();
    assert.equal(await comment.locator("img, script").count(), 0);
    const links = await comment.locator("a").evaluateAll((all) => all.map((a) => [a.getAttribute("href"), a.getAttribute("rel")]));
    for (const [to, rel] of links) assert.deepEqual([/^https:/.test(to!), rel], [true, "noopener noreferrer"]);
    assert.match(await page.title(), new RegExp(`^${item.number} `));
  });

  test("search finds what is in a text only the server has", async () => {
    const item = on.some(() => true);
    elsewhere(on.board(), { do: "comment", id: item.id, text: "The word is quillwort." });
    const page = await on.open("search");
    await page.keyboard.type("QUILLwort");
    const hit = page.locator(".hits a");
    await hit.waitFor();
    assert.equal(await hit.locator("mark").innerText(), "quillwort");
    await hit.click();
    await panel(page).getByRole("heading", { name: item.title }).waitFor();
    // And from the board, with a key.
    await on.open();
    await page.keyboard.press("/");
    await page.keyboard.type("quillwort");
    await dialog(page).getByRole("option", { name: item.title }).waitFor();
    await page.keyboard.press("Enter");
    await panel(page).getByRole("heading", { name: item.title }).waitFor();
  });
});

describe("the shell", () => {
  test("the page starts at Home, with the person's own work, what changed and the roadmap", async () => {
    quiet();
    await on.page.goto(`${on.server.address}/app/${TEAMS.ours}`);
    const { page } = on;
    await until(() => page.url().endsWith(`${TEAMS.ours}/home`), "Home");
    const part = (name: string) => page.getByRole("region", { name });
    const you = on.board().people[0]!.id;
    const own = [...on.board().held.values()].filter(({ whole }) => whole.assignee_id === you && !whole.kind && whole.stands === "lists").length;
    assert.equal(await part("Your work").locator("h2").innerText(), `Your work ${own}`);
    assert.equal(await part("Waits for you").count(), 0, "nothing waits that nobody asked");
    // Ten texts and no more are read for it.
    await part("What changed").getByText("Kim Ortiz").first().waitFor();
    assert.ok((on.server.asked.get("item") ?? 0) <= 10, `${on.server.asked.get("item")} work items read`);
    // A work item opens beside it, and closing it leaves Home.
    await part("Your work").locator("[data-id]").first().click();
    await panel(page).waitFor();
    assert.match(page.url(), /\/home\/[0-9a-f]{16}$/);
    await page.keyboard.press("Escape");
    await until(() => page.url().endsWith("/home"), "Home again");
  });

  /** Nothing in the reader's own work items waits for them. */
  const quiet = (but = "") => {
    const you = on.board().people[0]!.id;
    for (const { whole } of on.board().held.values()) if (whole.assignee_id === you && !(but && whole.comments[0]?.text.startsWith(but))) whole.comments = [];
  };

  test("a comment on one's own work item waits at Home until that work item was opened, however often Home is looked at", async () => {
    quiet();
    const page = await on.open("home");
    await page.getByRole("region", { name: "Your work" }).waitFor();
    await on.open();
    const you = on.board().people[0]!.id;
    const mine = on.some(({ assignee_id }) => assignee_id === you);
    elsewhere(on.board(), { do: "comment", id: mine.id, text: "Which **address** is meant?" });
    const others = [...on.board().held.values()].filter(({ whole }) => whole.assignee_id !== you && !whole.closed).slice(0, 12);
    for (const { whole } of others) elsewhere(on.board(), { do: "comment", id: whole.id, text: "Seen" });
    await on.open("home");
    const waits = page.getByRole("region", { name: "Waits for you" });
    await waiting(page, "“Which address is meant?”");
    assert.equal(await waits.locator("[data-id]").count(), 1);
    assert.match(await waits.innerText(), /\bsam “/, "who has no name is called by the first part of the address");
    for (let nth = 0; nth < 2; nth++) {
      await page.reload();
      await waiting(page, "“Which address is meant?”");
    }
    // It stays while it is open, so that nothing moves under the pointer, and goes with the panel.
    await waits.locator("[data-id]").click();
    await panel(page).getByText("Which address is meant?").waitFor();
    assert.equal(await waits.locator("[data-id]").count(), 1);
    await page.keyboard.press("Escape");
    await until(async () => (await waits.locator("[data-id]").count()) === 0, "nothing that waits");
    // The next one waits again, though its writer's clock is an hour slow; and it is seen on the board as well.
    elsewhere(on.board(), { do: "comment", id: mine.id, text: "And which name?" });
    const late = on.board().held.get(mine.id)!.whole.comments.at(-1)!;
    late.at = new Date(Date.parse(late.at) - 3_600_000).toISOString();
    const work = page.getByRole("region", { name: "Your work" });
    const { y } = (await work.boundingBox())!;
    const more = page.getByRole("button", { name: "Something new waits for you" });
    await more.waitFor();
    assert.deepEqual([(await work.boundingBox())!.y, await waits.locator("[data-id]").count()], [y, 0], "nothing moves under the pointer");
    await more.click();
    await waiting(page, "“And which name?”");
    assert.equal(await more.count(), 0);
    await on.open(`board/${mine.id}`);
    await panel(page).getByText("And which name?").waitFor();
    await on.open("home");
    await page.getByRole("region", { name: "Your work" }).waitFor();
    await page.getByRole("region", { name: "What changed" }).getByText("Seen").first().waitFor();
    assert.equal(await waits.locator("[data-id]").count(), 0);
  });

  test("the first look in a browser shows what nobody answered, and opening one again does not bring it back", async () => {
    quiet();
    const [you, sam] = on.board().people;
    const mine = on.some(({ assignee_id }) => assignee_id === you!.id);
    const answered = on.some(({ assignee_id, id }) => assignee_id === you!.id && id !== mine.id);
    const at = (minute: number) => new Date(Date.now() - 3_600_000 + minute * 60_000).toISOString();
    on.board().held.get(mine.id)!.whole.comments = [{ at: at(1), by: you!.name, by_id: you!.id, text: "Begun" }, { at: at(2), by: sam!.name, by_id: "5a", text: "Until when?" }];
    on.board().held.get(answered.id)!.whole.comments = [{ at: at(1), by: sam!.name, by_id: "5a", text: "Which one?" }, { at: at(2), by: you!.name, by_id: you!.id, text: "The first" }];
    const page = await on.open("home");
    const waits = page.getByRole("region", { name: "Waits for you" });
    await waiting(page, "Until when?");
    assert.equal(await waits.locator("[data-id]").count(), 1);
    await waits.locator("[data-id]").click();
    await panel(page).getByText("Until when?").waitFor();
    await page.keyboard.press("Escape");
    await until(async () => (await waits.locator("[data-id]").count()) === 0, "nothing that waits");
    await on.open(`home/${mine.id}`);
    await panel(page).getByText("Until when?").waitFor();
    await page.getByRole("region", { name: "Your work" }).waitFor();
    assert.equal(await waits.locator("[data-id]").count(), 0);
  });

  test("Home is there at once, with room for what waits, and nothing on it moves when that is filled", async () => {
    quiet();
    const you = on.board().people[0]!.id;
    const mine = [...on.board().held.values()].map(({ whole }) => whole).filter(({ assignee_id, closed, kind }) => assignee_id === you && !closed && !kind).slice(0, 3);
    for (const { id } of mine) elsewhere(on.board(), { do: "comment", id, text: "Which one?" });
    const { page } = on;
    // The page's clock stands still, and the texts come when this says so.
    await page.clock.install();
    await page.clock.pauseAt(new Date(Date.now() + 1000));
    let answer = () => {};
    let held = new Promise<void>((over) => (answer = over));
    let asked = 0;
    await page.route("**/item", async (route) => {
      asked++;
      await held;
      await route.continue();
    });
    const [work, waits] = ["Your work", "Waits for you"].map((name) => page.getByRole("region", { name }));
    await on.open("home");
    await until(() => asked >= 3, "the texts asked for");
    // There is room for what is still read, and it is filled in place.
    await waits!.getByText("Looking for what waits for you…").waitFor();
    const { y } = (await work!.boundingBox())!;
    answer();
    await waits!.getByText("Nothing else waits for you.").waitFor();
    assert.deepEqual([await waits!.locator("[data-id]").count(), await page.locator(".late button").count(), (await work!.boundingBox())!.y], [3, 0, y]);

    // What was read once is there from the first moment, with no room beside it.
    await page.getByRole("link", { name: "Board" }).first().click();
    await page.locator(".board").first().waitFor();
    await page.getByRole("link", { name: "Home" }).first().click();
    await work!.waitFor();
    assert.deepEqual([await waits!.locator("[data-id]").count(), await waits!.locator(".room").count()], [3, 0]);

    // The page is left and come back to while it reads: what was there from the start is not announced.
    held = new Promise<void>((over) => (answer = over));
    asked = 0;
    await page.reload();
    await until(() => asked >= 3, "the texts asked for");
    await work!.waitFor();
    for (const state of ["hidden", "visible"]) {
      await page.evaluate((state) => {
        Object.defineProperty(document, "visibilityState", { configurable: true, value: state });
        document.dispatchEvent(new Event("visibilitychange"));
      }, state);
    }
    answer();
    await until(async () => (await waits!.locator("[data-id]").count()) === 3, "the three");
    assert.equal(await page.locator(".late button").count(), 0);

    // One that is there already and has something new keeps its place.
    const lines = () => waits!.locator("[data-id]").evaluateAll((all) => all.map((one) => (one as HTMLElement).dataset.id));
    const before = await lines();
    elsewhere(on.board(), { do: "comment", id: before.at(-1)!, text: "And this?" });
    await waits!.getByText("“And this?”").waitFor();
    assert.deepEqual(await lines(), before);
    // What is said in the work item that is open is read there, and nothing announces it.
    const own = await work!.locator("[data-id]").evaluateAll((all) => all.map((one) => (one as HTMLElement).dataset.id!));
    const other = own.find((id) => !before.includes(id))!;
    await work!.locator(`[data-id="${other}"]`).click();
    elsewhere(on.board(), { do: "comment", id: other, text: "Do you see this?" });
    await panel(page).getByText("Do you see this?").waitFor();
    await page.getByRole("region", { name: "What changed" }).getByText("“Do you see this?”").waitFor();
    assert.deepEqual([await page.locator(".late button").count(), await lines()], [0, before]);
  });

  test("what the person or their own sessions wrote last holds no room on Home, in a browser that has seen nothing and in one that has", async () => {
    quiet();
    const [you, sam] = on.board().people;
    const mine = [...on.board().held.values()].map(({ whole }) => whole).filter(({ assignee_id, closed, kind }) => assignee_id === you!.id && !closed && !kind).slice(0, 4);
    const session = (id: string, text: string) => on.board().act(crypto.randomUUID(), { do: "comment", id, text }, { person: you!, session: "worker" });
    for (const { id } of mine.slice(0, 2)) session(id, "Half done.");
    // One is answered already, in another browser.
    on.board().act(crypto.randomUUID(), { do: "comment", id: mine[2]!.id, text: "Which address?" }, { person: sam! });
    on.board().act(crypto.randomUUID(), { do: "comment", id: mine[2]!.id, text: "The new one." }, { person: you! });
    const { page } = on;
    const [work, waits] = ["Your work", "Waits for you"].map((name) => page.getByRole("region", { name }));
    let answer = () => {};
    const hold = async () => {
      const held = new Promise<void>((over) => (answer = over));
      await page.unroute("**/item");
      await page.route("**/item", (route) => held.then(() => route.continue()).catch(() => undefined));
    };
    await hold();
    await on.open("home");
    await work!.waitFor();
    assert.equal(await waits!.count(), 0, "in a browser that has seen nothing");
    answer();
    // Somebody asks, the person looks, and their sessions go on.
    on.board().act(crypto.randomUUID(), { do: "comment", id: mine[3]!.id, text: "Which one?" }, { person: sam! });
    await on.open(`home/${mine[3]!.id}`);
    await panel(page).getByText("Which one?").waitFor();
    await until(() => page.evaluate(() => Object.keys(localStorage).some((key) => key.startsWith("brigade-seen "))), "it seen");
    for (const { id } of mine) session(id, "And the rest.");
    await hold();
    await on.open("home");
    await work!.waitFor();
    assert.equal(await waits!.count(), 0, "in one that has");
    answer();
    on.board().act(crypto.randomUUID(), { do: "comment", id: mine[3]!.id, text: "And now?" }, { person: sam! });
    await waiting(page, "“And now?”");
  });

  test("a colleague's word on what the person's session has done waits at Home", async () => {
    quiet();
    const [you, sam] = on.board().people;
    const { id } = on.some(({ assignee_id }) => assignee_id === you!.id);
    const page = await on.open("home");
    await page.getByRole("region", { name: "Your work" }).locator(`[data-id="${id}"]`).waitFor();
    const act = (act: Act, session?: string) => on.board().act(crypto.randomUUID(), act, session ? { person: you!, session } : { person: sam! });
    act({ do: "comment", id, text: "Half done." }, "worker");
    await page.getByRole("region", { name: "What changed" }).getByText("“Half done.”").waitFor();
    act({ do: "state", id, is: "done" }, "worker");
    await page.getByRole("region", { name: "Your work" }).locator(`[data-id="${id}"]`).waitFor({ state: "detached" });
    act({ do: "comment", id, text: "It broke the other one." });
    await waiting(page, "“It broke the other one.”");
  });

  test("Home does not wait for the older ones, and they join those that are folded away", async () => {
    const { page } = on;
    const you = on.board().people[0]!;
    const at = (minutes: number) => new Date(Date.now() - 86_400_000 - minutes * 60_000).toISOString();
    [...on.board().held.values()].map(({ whole }) => whole).filter(({ closed, kind }) => !closed && !kind).slice(0, 40).forEach((whole, nth) => Object.assign(whole, {
      assignee: you.name, assignee_id: you.id, updated_at: at(nth), comments: [{ at: at(nth), text: `Said ${nth}`, by: "sam", by_id: "5a" }],
    }));
    quiet("Said ");
    await page.clock.install();
    await page.clock.pauseAt(new Date(Date.now() + 1000));
    const answers: (() => void)[] = [];
    // The first eight come at once, or one by one, from the oldest on.
    let isSlow = false;
    await page.route("**/item", async (route) => {
      const { id } = JSON.parse(route.request().postData()!);
      const nth = Number(on.there(id).comments[0]?.text.slice(5) ?? 0);
      if (nth >= 8 || isSlow) await new Promise<void>((over) => (answers[nth] = over));
      await route.continue();
    });
    await on.open("home");
    const work = page.getByRole("region", { name: "Your work" });
    await work.waitFor();
    const { y } = (await work.boundingBox())!;
    await page.getByRole("button", { name: "Show 2 more" }).waitFor();
    const answerAll = () => answers.splice(0).forEach((answer) => answer?.());
    await until(async () => (answerAll(), (await page.getByRole("button", { name: "Show 34 more" }).count()) === 1), "the others");
    assert.deepEqual([(await work.boundingBox())!.y, await page.locator(".late button").count()], [y, 0]);

    isSlow = true;
    await page.reload();
    await until(() => answers.filter(Boolean).length >= 10, "ten asked for");
    await work.waitFor();
    assert.equal((await work.boundingBox())!.y, y, "as much room as it needs");
    const lines = page.getByRole("region", { name: "Waits for you" }).locator("[data-id]");
    for (const nth of [2, 1]) answers[nth]!();
    await new Promise((over) => setTimeout(over, 100));
    assert.equal(await lines.count(), 0, "one that is not certain yet has no place");
    answers[0]!();
    await until(async () => (await lines.count()) === 3, "the first three in their places");
    assert.match((await lines.allInnerTexts()).join(), /Said 0[^]*Said 1[^]*Said 2/);
    await until(async () => (answerAll(), (await page.getByRole("button", { name: "Show 34 more" }).count()) === 1), "all of them");
    assert.deepEqual([(await work.boundingBox())!.y, await page.locator(".late button").count()], [y, 0]);
  });

  test("the owner's question has its row from the start, and keeps none once there is none", async () => {
    const { page } = on;
    let answer = () => {};
    let held = new Promise<void>((over) => (answer = over));
    let has = true;
    await page.clock.install();
    await page.clock.pauseAt(new Date(Date.now() + 1000));
    await page.route("**/people", async (route) => {
      await held;
      const waiting = has ? [{ line: "b7710c4e", human_label: "sam@example.com", apart: false }] : [];
      // The page can have been left meanwhile, and its question with it.
      await route.fulfill({ json: { ok: true, protocol_version: "1", result: { team_ref: TEAMS.large, people: [], move_done: true, waiting } } }).catch(() => undefined);
    });
    await on.open("home", TEAMS.large);
    const [work, waits] = ["Your work", "Waits for you"].map((name) => page.getByRole("region", { name }));
    await waits!.getByText("Looking for what waits for you…").waitFor();
    const { y } = (await work!.boundingBox())!;
    answer();
    await waits!.getByText("One question about who is who waits").waitFor();
    assert.deepEqual([(await work!.boundingBox())!.y, await page.locator(".late button").count()], [y, 0]);
    has = false;
    await page.reload();
    await until(() => page.evaluate(() => Object.entries(localStorage).some(([key, said]) => key.startsWith("brigade-asked ") && said === "no")), "the answer kept");
    // Every line that waits is there once it is read, so what is still looked for could only be the question.
    held = new Promise<void>((over) => (answer = over));
    await page.reload();
    await work!.waitFor();
    await until(async () => (await waits!.locator("[data-id]").count()) === 6, "the lines");
    assert.equal(await waits!.getByText("Looking for what waits for you…").count(), 0, "no room for what was not there the last time");
    answer();
  });

  test("one text that cannot be read holds back the others for ten seconds, and nothing calls them new", async () => {
    quiet();
    const you = on.board().people[0]!.id;
    const mine = [...on.board().held.values()].map(({ whole }) => whole).filter(({ assignee_id, closed, kind }) => assignee_id === you && !closed && !kind).slice(0, 4);
    for (const { id } of mine) elsewhere(on.board(), { do: "comment", id, text: "Which one?" });
    const { page } = on;
    await page.clock.install();
    await page.clock.pauseAt(new Date(Date.now() + 1000));
    let read = 0;
    // The one that changed last stands first.
    const first = mine.map(({ id }) => on.there(id)).sort((a, b) => (a.updated_at < b.updated_at ? 1 : -1))[0]!.id;
    await page.route("**/item", async (route) => {
      if (JSON.parse(route.request().postData()!).id === first) return;
      await route.continue();
      read++;
    });
    await on.open("home");
    const [work, waits] = ["Your work", "Waits for you"].map((name) => page.getByRole("region", { name }));
    await work!.waitFor();
    const { y } = (await work!.boundingBox())!;
    await until(() => read >= 3, "the others read");
    assert.equal(await waits!.locator("[data-id]").count(), 0);
    await page.clock.runFor(10_000);
    await until(async () => (await waits!.locator("[data-id]").count()) === 3, "the others");
    await waits!.getByText("Looking for what waits for you…").waitFor();
    assert.deepEqual([await page.locator(".late button").count(), (await work!.boundingBox())!.y], [0, y]);
  });

  test("ten texts that cannot be read do not keep the ones behind them from being read", async () => {
    const { page } = on;
    const you = on.board().people[0]!;
    const at = (minutes: number) => new Date(Date.now() - 86_400_000 - minutes * 60_000).toISOString();
    [...on.board().held.values()].map(({ whole }) => whole).filter(({ closed, kind }) => !closed && !kind).slice(0, 13).forEach((whole, nth) => Object.assign(whole, {
      assignee: you.name, assignee_id: you.id, updated_at: at(nth), comments: [{ at: at(nth), text: `Said ${nth}`, by: "sam", by_id: "5a" }],
    }));
    quiet("Said ");
    await page.clock.install();
    await page.clock.pauseAt(new Date(Date.now() + 1000));
    const [asked, answered] = [new Set<number>(), new Set<number>()];
    page.on("requestfinished", (request) => {
      if (request.url().endsWith("/item")) answered.add(numberIn(request));
    });
    const numberIn = (request: Request) => Number(on.there(JSON.parse(request.postData()!).id).comments[0]?.text.slice(5) ?? 0);
    await page.route("**/item", async (route) => {
      const nth = numberIn(route.request());
      asked.add(nth);
      // The last one is answered first.
      if (nth >= 10) await until(() => nth === 12 || answered.has(nth + 1), "the one after it");
      if (nth >= 10) await route.continue();
    });
    await on.open("home");
    await until(() => asked.size >= 10, "the first ten asked for");
    await page.clock.runFor(10_000);
    const waits = page.getByRole("region", { name: "Waits for you" });
    await until(async () => (await waits.locator("[data-id]").count()) === 3, "the three behind them");
    // By then each has the next line as it comes, and moves none that is there.
    assert.deepEqual((await waits.innerText()).match(/Said \d+/g), ["Said 12", "Said 11", "Said 10"]);
  });

  test("the lines that wait stay when the server begins its positions anew", async () => {
    quiet();
    const you = on.board().people[0]!.id;
    const mine = [...on.board().held.values()].map(({ whole }) => whole).filter(({ assignee_id, closed, kind }) => assignee_id === you && !closed && !kind).slice(0, 8);
    for (const { id } of mine) elsewhere(on.board(), { do: "comment", id, text: "Which one?" });
    const page = await on.open("home");
    await waiting(page, "Show 2 more");
    on.server.switches.failing.set("board", { code: "rate_limited", message: "Too many requests.", retryable: true });
    on.board().forget();
    await page.getByText("The server does not answer.").waitFor();
    // An act that is answered meanwhile lays a board of one work item.
    await page.keyboard.press("c");
    await dialog(page).getByRole("textbox").first().fill("Made meanwhile");
    await page.keyboard.press("ControlOrMeta+Enter");
    await until(() => [...on.board().held.values()].some(({ whole }) => whole.title === "Made meanwhile"), "the act answered");
    const lines = page.getByRole("region", { name: "Waits for you" }).locator("[data-id]");
    assert.equal(await lines.count(), 6);
    on.server.switches.failing.delete("board");
    await page.locator(".state-bar").waitFor({ state: "detached" });
    await until(async () => (await lines.count()) === 6, "the lines");
    await page.waitForTimeout(300);
    assert.deepEqual([await lines.count(), await page.locator(".late button").count()], [6, 0]);
  });

  test("a line that waits stays when others come, however many there are", async () => {
    quiet();
    const you = on.board().people[0]!.id;
    const mine = [...on.board().held.values()].map(({ whole }) => whole).filter(({ assignee_id, closed, kind }) => assignee_id === you && !closed && !kind).slice(0, 11);
    for (const { id } of mine.slice(0, 10)) elsewhere(on.board(), { do: "comment", id, text: "Which one?" });
    const page = await on.open("home");
    await waiting(page, "Show 4 more");
    const lines = page.getByRole("region", { name: "Waits for you" }).locator("[data-id]");
    await page.getByRole("button", { name: "Show 4 more" }).click();
    assert.equal(await lines.count(), 10);
    elsewhere(on.board(), { do: "comment", id: mine[10]!.id, text: "And here?" });
    const late = page.getByRole("button", { name: "Something new waits for you" });
    await late.waitFor();
    assert.equal(await lines.count(), 10);
    await late.click();
    assert.equal(await lines.count(), 11);
  });

  test("an old question is found behind however many in which nothing waits, and those are read once", async () => {
    quiet();
    const you = on.board().people[0]!;
    const at = (minutes: number) => new Date(Date.now() - 86_400_000 - minutes * 60_000).toISOString();
    const own = [...on.board().held.values()].map(({ whole }) => whole).filter(({ closed, kind }) => !closed && !kind).slice(0, 75);
    own.forEach((whole, nth) => Object.assign(whole, {
      assignee: you.name, assignee_id: you.id, updated_at: at(nth),
      comments: [{ at: at(nth), text: `Said ${nth}`, ...(nth === 74 ? { by: "sam", by_id: "5a" } : { by: you.name, by_id: you.id }) }],
    }));
    const page = await on.open("home");
    await waiting(page, "“Said 74”");
    await page.mouse.move(0, 0);
    await until(() => page.evaluate(() => {
      const key = Object.keys(localStorage).find((key) => key.startsWith("brigade-seen "));
      return !!key && Object.keys(JSON.parse(localStorage.getItem(key)!)).length >= 74;
    }), "all looked through");
    const reads = new Set<string>();
    page.on("request", (request) => new URL(request.url()).pathname.endsWith("/item") && reads.add(JSON.parse(request.postData()!).id));
    await page.reload();
    await waiting(page, "“Said 74”");
    assert.deepEqual(own.filter(({ id }, nth) => nth > 20 && nth < 74 && reads.has(id)), []);
  });

  test("a work item and a filtered board can be starred, and are in the side bar for this person alone", async () => {
    const item = on.some(({ tags }) => tags.length > 0);
    const page = await on.open();
    const starred = page.getByRole("list", { name: "Starred" }).getByRole("listitem");
    const act = page.locator(".top button[aria-pressed]");
    await page.locator("#main [data-id]").first().waitFor();
    assert.equal(await act.count(), 0, "the board with no filter is in the side bar in any case");
    await on.open(`board/${item.id}`);
    await act.click();
    await on.open(`board?tag=${item.tags[0]}`);
    await act.click();
    await until(async () => (await starred.count()) === 2, "both, the newest on top");
    assert.equal(await starred.first().innerText(), item.tags[0]);
    await starred.last().getByRole("link").click();
    await panel(page).getByRole("heading", { name: item.title }).waitFor();
    elsewhere(on.board(), { do: "edit", id: item.id, title: { was: item.title, is: "Called otherwise" } });
    await starred.last().getByText("Called otherwise").waitFor();
    await starred.first().hover();
    await starred.first().getByRole("button", { name: /^Take the star from/ }).click();
    await until(async () => (await starred.count()) === 1, "one star less");
    on.board().people.unshift(on.board().people.pop()!);
    await page.reload();
    await page.locator("#main [data-id]").first().waitFor();
    assert.equal(await starred.count(), 0);
  });

  test("nothing on the board moves when a work item opens, its card is in sight, and what is out of sight is reached by keys", async () => {
    const page = await on.open();
    await page.setViewportSize({ width: 1440, height: 900 });
    const lists = page.locator(".as-columns");
    const [near, far] = [on.some(({ list }) => list === "todo"), column(page, "done").locator("[data-id]").first()];
    const at = async () => (await card(page, near.id).boundingBox())!;
    const before = await at();
    assert.equal(await lists.getAttribute("data-more-after"), null, "all lists fit");
    await card(page, near.id).click();
    await panel(page).waitFor();
    await until(async () => (await lists.getAttribute("data-more-after")) === "", "the board seen to go on");
    assert.deepEqual(await at(), before);
    const inSight = async (id: string) => {
      const [is, box] = [(await card(page, id).boundingBox())!, (await lists.boundingBox())!];
      return is.x >= box.x && is.x + is.width <= box.x + box.width + 1;
    };
    await card(page, near.id).focus();
    for (let nth = 0; nth < 3; nth++) await page.keyboard.press("ArrowRight");
    const id = (await page.evaluate(() => (document.activeElement as HTMLElement).dataset.id))!;
    assert.equal(on.there(id).list, "done");
    await until(() => inSight(id), "the last list in sight");
    // One that is opened at the far side comes from under the panel.
    await page.keyboard.press("Escape");
    await panel(page).waitFor({ state: "detached" });
    const last = (await far.getAttribute("data-id"))!;
    await card(page, last).click();
    await panel(page).waitFor();
    await until(() => inSight(last), "its card in sight");
  });

  test("a choice is taken by its digit until something is typed, and several are found one after the other", async () => {
    const { id } = on.some(({ list }) => list === "todo");
    const page = await on.open();
    await card(page, id).focus();
    await page.keyboard.press("s");
    await dialog(page).waitFor();
    await page.keyboard.press("4");
    await until(() => on.there(id).list === on.board().lists[3]!.key, "the fourth list");
    // Numbers are what roadmap items are found by, so there a digit is a digit.
    await page.keyboard.press("p");
    await page.keyboard.type("12");
    assert.equal(await dialog(page).getByRole("combobox").inputValue(), "12");
    await page.keyboard.press("Escape");
    await dialog(page).waitFor({ state: "detached" });
    await page.keyboard.press("t");
    for (const tag of ["first one", "second one"]) {
      await page.keyboard.type(tag);
      await page.keyboard.press("Enter");
    }
    await page.keyboard.press(send);
    await until(() => ["first one", "second one"].every((tag) => on.there(id).tags.includes(tag)), "both tags");
  });

  test("Escape in a picker of the form closes the picker alone, and a tag can begin with a digit", async () => {
    const page = await on.open();
    await page.getByRole("button", { name: "New work item" }).click();
    await dialog(page).getByLabel("Title").fill("Water the plants");
    await chip(page, "Tags").click();
    await dialog(page).nth(1).waitFor();
    await page.keyboard.press("Escape");
    await until(async () => (await dialog(page).count()) === 1, "the form alone");
    assert.equal(await dialog(page).getByLabel("Title").inputValue(), "Water the plants");
    await chip(page, "Tags").click();
    await page.keyboard.type("2026-q1");
    await page.keyboard.press("Enter");
    await page.keyboard.press(send);
    await until(async () => (await dialog(page).count()) === 1, "the form again");
    await page.keyboard.press(send);
    await until(() => [...on.board().held.values()].some(({ whole }) => whole.title === "Water the plants" && whole.tags.join() === "2026-q1"), "it, with one tag");
  });

  test("the menu of filters finds a work item by its number, and leads to the words that are there", async () => {
    const page = await on.open("board?words=invoice");
    await page.locator("#main [data-id]").first().waitFor();
    await page.keyboard.press("f");
    await dialog(page).getByRole("option", { name: "Words in the title" }).click();
    const words = page.getByLabel("Words in the title, or a number");
    await until(() => words.evaluate((box) => box === document.activeElement), "the focus in them");
    assert.equal(await words.inputValue(), "invoice");
    const { number } = on.some(({ list }) => list === "todo");
    await on.open();
    await page.locator("#main [data-id]").first().waitFor();
    await page.keyboard.press("f");
    await page.keyboard.type(String(number));
    await page.keyboard.press("Enter");
    await until(() => page.url().endsWith(`words=${number}`), "the number in the address");
  });

  test("two who share the first part of their address are told apart wherever they are named", async () => {
    const people = on.board().people;
    people.push({ ...people.find(({ name }) => name === "sam@example.com")!, id: "p-0000000000000001", name: "sam@example.org" });
    const item = on.some(({ assignee }) => assignee === "sam@example.com");
    const page = await on.open(`board/${item.id}`);
    await panel(page).getByText("sam@example.com").first().waitFor();
    await page.keyboard.press("f");
    await dialog(page).getByRole("option", { name: "Assigned to" }).click();
    for (const name of ["sam@example.com", "sam@example.org"]) assert.equal(await dialog(page).getByRole("option", { name }).count(), 1, name);
    assert.equal(await dialog(page).getByRole("option", { name: /^pat/ }).count(), 1);
  });

  test("a comment that comes behind other tabs waits still after the page has loaded itself anew", async () => {
    quiet();
    const page = await on.open("home");
    await page.getByRole("region", { name: "Your work" }).waitFor();
    const hide = () => page.evaluate(() => {
      Object.defineProperty(document, "visibilityState", { configurable: true, value: "hidden" });
      document.dispatchEvent(new Event("visibilitychange"));
    });
    await hide();
    const you = on.board().people[0]!.id;
    const mine = on.some(({ assignee_id }) => assignee_id === you);
    elsewhere(on.board(), { do: "comment", id: mine.id, text: "Is it done?" });
    await page.getByRole("region", { name: "What changed" }).getByText("Is it done?").waitFor();
    await page.reload();
    await page.getByRole("region", { name: "Waits for you" }).getByText("Is it done?").waitFor();
  });

  test("stars follow the person to another browser, and stand in the order they give them", async () => {
    const [one, two] = [on.some(({ list }) => list === "todo"), on.some(({ list }) => list === "doing")];
    const page = await on.open(`board/${one.id}`);
    const names = (page: Page) => page.getByRole("list", { name: "Starred" }).getByRole("link").allInnerTexts();
    const are = (page: Page, want: string[], what: string) => until(async () => (await names(page)).join() === want.join(), what);
    const act = (page: Page) => page.locator(".top button[aria-pressed]");
    await act(page).click();
    await on.open(`board/${two.id}`);
    await act(page).click();
    await on.open("board?tag=web");
    await act(page).click();
    const [first, second] = [one, two].map(({ number, title }) => `${number} ${title}`) as [string, string];
    await are(page, ["web", second, first], "three stars, the newest on top");
    const other = await on.another();
    await on.open("board", undefined, other);
    await are(other, ["web", second, first], "the same in another browser");
    // By dragging, which is no click; and with the keys, where the focus stays on it.
    const rows = page.getByRole("list", { name: "Starred" }).getByRole("listitem");
    const address = page.url();
    await drag(page, rows.nth(2), rows.nth(0), "above");
    await are(page, [first, "web", second], "the last one on top");
    assert.equal(page.url(), address);
    await rows.nth(0).getByRole("link").focus();
    await page.keyboard.press("Alt+ArrowDown");
    await are(page, ["web", first, second], "it one further");
    assert.equal(await page.evaluate(() => document.activeElement?.textContent), first);
    // The work item that is open beside it stays where it is, though the same keys move one; at the end of the stars too.
    await on.open(`board/${one.id}`);
    const there = () => on.board().held.get(one.id)!.whole;
    const [list, position] = [there().list, there().place];
    const star = page.getByRole("list", { name: "Starred" }).getByRole("link", { name: first });
    for (const [key, want] of [["ArrowUp", [first, "web", second]], ["ArrowUp", [first, "web", second]], ["ArrowDown", ["web", first, second]], ["ArrowDown", ["web", second, first]], ["ArrowDown", ["web", second, first]], ["ArrowUp", ["web", first, second]]] as const) {
      await star.focus();
      await page.keyboard.press(`Alt+${key}`);
      await are(page, [...want], `the order after ${key}`);
    }
    assert.deepEqual([there().list, there().place], [list, position]);
    // To the last place, and back; one that is held is let go with Escape and is where it was.
    await drag(page, rows.nth(0), rows.nth(2), "below");
    await are(page, [first, second, "web"], "the first one last");
    await drag(page, rows.nth(2), rows.nth(0), "above");
    await are(page, ["web", first, second], "it first again");
    await drag(page, rows.nth(2), rows.nth(0), false);
    await page.locator(".stars .dragged").waitFor();
    await page.keyboard.press("Escape");
    await page.mouse.up();
    assert.equal(await page.locator(".stars .dragged").count(), 0);
    await are(page, ["web", first, second], "the order it had");
    // A finger scrolls the side bar, and a press with a key held is the browser's.
    const press = (more: { pointerType?: string; ctrlKey?: boolean; metaKey?: boolean; shiftKey?: boolean }) => rows.nth(2).evaluate((row, more) => {
      const say = (type: string, to: EventTarget, clientY: number) => to.dispatchEvent(new PointerEvent(type, { bubbles: true, button: 0, pointerType: "mouse", clientY, ...more }));
      say("pointerdown", row, 300);
      say("pointermove", window, 200);
      const isDragged = !!document.querySelector(".stars .dragged");
      say("pointercancel", window, 200);
      return isDragged;
    }, more);
    assert.deepEqual([await press({}), await press({ pointerType: "touch" }), await press({ ctrlKey: true }), await press({ metaKey: true }), await press({ shiftKey: true })], [true, false, false, false, false]);
    await page.keyboard.press("g");
    await page.keyboard.press("3");
    await panel(page).getByRole("heading", { name: two.title }).waitFor();
    await on.open("board?tag=web");
    // The other browser has the order when somebody comes back to it, and what it changes itself stays.
    await until(async () => {
      // It may ask before the server has the last move.
      await other.evaluate(() => document.dispatchEvent(new Event("visibilitychange")));
      return (await names(other)).join() === ["web", first, second].join();
    }, "the order in the other browser");
    await other.keyboard.press("g");
    await other.keyboard.press("2");
    await panel(other).getByRole("heading", { name: one.title }).waitFor();
    await other.locator(".top button[aria-pressed=true]").click();
    await are(other, ["web", second], "one star less");
    await until(async () => {
      await page.reload();
      await page.getByRole("list", { name: "Starred" }).waitFor();
      return (await names(page)).join() === ["web", second].join();
    }, "the same after a reload");
    // One that the server does not take is not shown as if it were there.
    on.server.switches.failing.set("star", { code: "conflict", message: "Your side bar is full.", retryable: false });
    await on.open(`board/${one.id}`);
    await act(page).click();
    await page.getByText("Your stars are as they were. Your side bar is full.").waitFor();
    assert.equal(await act(page).getAttribute("aria-pressed"), "false");
    await are(page, ["web", second], "the stars there were");
  });

  test("an address that ends after the team leads Home, with a slash too", async () => {
    const page = await on.open();
    await page.goto(`${on.server.address}/app/${TEAMS.ours}/`);
    await page.getByRole("region", { name: "Your work" }).waitFor();
  });

  test("on a phone the hidden lists are still named, and the account's menu scrolls where it is low", async () => {
    const page = await on.open();
    await page.setViewportSize({ width: 390, height: 780 });
    await page.locator(".board-bar").getByRole("button", { name: /^Later \d+ put off$/ }).waitFor();
    await page.setViewportSize({ width: 740, height: 340 });
    await page.getByRole("button", { name: "Where to go" }).click();
    await page.locator(".side .account").click();
    await dialog(page).getByRole("button", { name: "Sign out everywhere" }).click({ trial: true });
    await page.keyboard.press("Escape");
  });

  test("everything in the board's bar can be clicked at any width, with a work item open too", async () => {
    const item = on.some(({ list }) => list === "todo");
    const page = await on.open(`board/${item.id}`);
    await panel(page).waitFor();
    // Another machine's type is wider than this one's: the bar holds at any, and the panel at one that is a good deal wider.
    for (const wider of [0, 0.8, 3]) {
      await page.evaluate((wider) => {
        const sheet = new CSSStyleSheet();
        sheet.replaceSync(`* { letter-spacing: ${wider}px; }`);
        document.adoptedStyleSheets = [sheet];
      }, wider);
      // From the narrowest window that has both, in steps, to where the bar is one line.
      for (let width = 761; width <= 1300; width += 21) {
        await page.setViewportSize({ width, height: 800 });
        for (const name of ["Filter", "Display", "All", width < 1280 ? "Later 13 put off" : "13 put off"]) await page.locator(".board-bar").getByRole("button", { name, exact: true }).click({ trial: true });
        const wide = await panel(page).evaluate((aside) => [aside, ...aside.querySelectorAll("header, .body")].filter((one) => one.scrollWidth > one.clientWidth).map((one) => `${one.className || one.tagName} ${one.scrollWidth} of ${one.clientWidth}`));
        if (wider < 1) assert.deepEqual(wide, [], `the panel at ${width}, ${wider}`);
      }
    }
  });

  test("a picker names the work item it is for, and its choices are walked with the arrows", async () => {
    const item = on.some(({ list }) => list === "todo");
    const page = await on.open();
    await card(page, item.id).focus();
    await page.keyboard.press("s");
    await dialog(page).getByText(`${item.number} ${item.title}`).waitFor();
    const at = () => dialog(page).getByRole("combobox").evaluate((box) => document.getElementById(box.getAttribute("aria-activedescendant") ?? "")?.textContent);
    const first = await at();
    const names = await dialog(page).getByRole("option").evaluateAll((all) => all.map(({ textContent }) => textContent));
    await page.keyboard.press("ArrowDown");
    assert.equal(await at(), names[names.indexOf(first!) + 1]);
    await page.keyboard.press("ArrowUp");
    assert.equal(await at(), first);
  });

  test("the parts of where one is lead Home and to the page with its filter", async () => {
    const page = await on.open("board?tag=web");
    const where = page.getByRole("navigation", { name: "Where you are" });
    const { id } = on.some(({ tags, list }) => tags.includes("web") && list === "todo");
    await card(page, id).click();
    await panel(page).waitFor();
    await where.getByRole("link", { name: "Board" }).click();
    await panel(page).waitFor({ state: "detached" });
    assert.match(page.url(), /\/board\?tag=web$/);
    await where.getByRole("link", { name: "harbour" }).click();
    await page.getByRole("region", { name: "Your work" }).waitFor();
    assert.match(page.url(), /\/home$/);
  });

  test("a filter is chosen in the menu, joined by a second value, and taken away alone or with all others", async () => {
    // How many fit of what the open board shows: neither ended nor put off.
    const fit = (fits: (item: ReturnType<Session["there"]>) => boolean) =>
      [...on.board().held.values()].filter(({ whole }) => !whole.kind && !whole.closed && whole.stands !== "later" && fits(whole)).length;
    const [you] = on.board().people;
    const isWeb = ({ tags }: { tags: string[] }) => tags.includes("web");
    const isMail = ({ tags }: { tags: string[] }) => tags.includes("mail");
    const page = await on.open();
    const says = (count: number) => page.getByRole("status").getByText(count === 1 ? "1 work item" : `${count} work items`, { exact: true }).waitFor();
    const pills = page.getByRole("group", { name: "The filters that are on" });
    const add = async (words: string, option: RegExp) => {
      await page.keyboard.press("f");
      await dialog(page).getByRole("combobox").fill(words);
      const one = dialog(page).getByRole("option").filter({ has: page.locator(".name", { hasText: option }) });
      const number = Number((await one.locator(".hint").innerText()).replace("+", ""));
      await one.click();
      await dialog(page).waitFor({ state: "detached" });
      return number;
    };
    await says(fit(() => true));
    assert.equal(await add("web", /^web$/), fit(isWeb));
    await says(fit(isWeb));
    // The second one joins the first, and its number is what it brings.
    assert.equal(await add("mail", /^mail$/), fit((item) => isMail(item) && !isWeb(item)));
    await says(fit((item) => isWeb(item) || isMail(item)));
    assert.match(page.url(), /tag=web/);
    assert.match(page.url(), /mail/);
    await add("the", /^Title has/);
    const inTitle = ({ title }: { title: string }) => title.toLowerCase().includes("the");
    await says(fit((item) => (isWeb(item) || isMail(item)) && inTitle(item)));
    // Enter goes from the words to the first card.
    const words = pills.getByRole("textbox");
    await words.focus();
    await page.keyboard.press("Enter");
    const first = await page.locator(".lists a.card").first().getAttribute("data-id");
    assert.equal(await page.evaluate(() => (document.activeElement as HTMLElement).dataset.id), first);
    assert.equal(await pills.getByText(/^\d+ hidden$/).innerText(), `${fit(() => true) - fit((item) => (isWeb(item) || isMail(item)) && inTitle(item))} hidden`);
    // One pill goes alone.
    await pills.getByRole("button", { name: /^Take off the filter: Tag/ }).click();
    await says(fit(inTitle));
    assert.equal(await words.inputValue(), "the");
    await pills.getByRole("button", { name: "Clear" }).click();
    await says(fit(() => true));
    await pills.waitFor({ state: "detached" });
    assert.doesNotMatch(page.url(), /\?/);
    const mine = fit(({ assignee_id }) => assignee_id === you!.id);
    const byKeys = (...keys: string[]) => async () => { for (const key of keys) await page.keyboard.press(key); };
    for (const pick of [
      () => page.getByRole("link", { name: "My work" }).click(),
      byKeys("Shift+I"),
      byKeys("g", "m"),
      async () => { await page.keyboard.press("f"); await dialog(page).getByRole("option", { name: /^Mine/ }).click(); },
    ]) {
      await pick();
      await says(mine);
      await pills.getByRole("button", { name: "Clear" }).click();
      await says(fit(() => true));
    }
  });

  test("the numbers of a filter's values follow what is ticked", async () => {
    const page = await on.open("board");
    await page.keyboard.press("f");
    await dialog(page).getByRole("option", { name: "Tag", exact: true }).click();
    const [web, mail] = ["web", "mail"].map((tag) => dialog(page).getByRole("option", { name: new RegExp(`^${tag}\\b`) }));
    const number = async (option: typeof web) => /\+?\d+$/.exec((await option!.innerText()).trim())![0];
    const both = Number(await number(web));
    await web!.click();
    await until(async () => (await number(mail)).startsWith("+"), "how many more");
    const more = Number(await number(mail));
    await mail!.click();
    await dialog(page).getByRole("button", { name: "Done" }).click();
    await page.getByRole("status").getByText(`${both + more} work items`).waitFor();
  });

  test("nothing on the board moves when a work item opens or closes, at any width and whatever the bars hold", async () => {
    const page = await on.open("board");
    // The bar says most where a list for finished work is hidden.
    elsewhere(on.board(), { do: "hide-list", list: "done" });
    for (const query of ["", "?tag=web&tag=mail&tag=billing&assignee=nobody&words=e", "?state=all"]) {
      for (const width of [761, 800, 899, 900, 960, 1100, 1219, 1220, 1279, 1280, 1440]) {
        await page.setViewportSize({ width, height: 800 });
        await on.open(`board${query}`);
        const first = page.locator(".card").first();
        await first.waitFor();
        const at = () => page.evaluate(() => [".column", ".card", ".board-bar", ".pills"].map((one) => document.querySelector(one)?.getBoundingClientRect()).map((box) => box && [box.x, box.y, box.height]));
        const before = await at();
        await first.click();
        await panel(page).waitFor();
        assert.deepEqual(await at(), before, `${width}${query} opened`);
        // Every control is reached with the keyboard and stands uncovered where the focus takes it.
        const controls = page.locator(".board-bar button:visible, .pills button:visible, .pills input:visible");
        for (const one of await controls.all()) {
          await one.focus();
          const seen = await one.evaluate((control) => {
            const { x, y, width, height } = control.getBoundingClientRect();
            return control.contains(document.elementFromPoint(x + width / 2, y + height / 2));
          });
          assert.ok(seen, `${width}${query} ${await one.innerText()}`);
        }
        await page.keyboard.press("Escape");
        await panel(page).waitFor({ state: "detached" });
        assert.deepEqual(await at(), before, `${width}${query} closed`);
      }
      for (const width of [320, 360, 390]) {
        await page.setViewportSize({ width, height: 800 });
        for (const one of await page.locator(".board-bar button:visible").all()) {
          const { x, width: wide } = (await one.boundingBox())!;
          assert.ok(x >= 0 && x + wide <= width, `${width}${query} ${await one.innerText()}`);
        }
      }
    }
  });

  test("a board on which nothing fits says so in whole lines beside an open work item", async () => {
    const { id } = on.some(({ list }) => list === "todo");
    const page = await on.open(`board/${id}?words=nothingatall`);
    await panel(page).waitFor();
    for (const width of [1440, 800]) {
      await page.setViewportSize({ width, height: 800 });
      const [said, board] = await Promise.all([page.locator(".board > .empty"), page.locator(".board")].map(async (one) => (await one.boundingBox())!));
      assert.ok(said!.width > 200 && said!.x >= board!.x && said!.x + said!.width <= board!.x + board!.width + 1, `${width}: ${JSON.stringify([said, board])}`);
    }
  });

  test("the ring of the focus is on the title and the description of the form too", async () => {
    const page = await on.open();
    await page.getByRole("button", { name: "New work item" }).click();
    for (const name of ["Title", "Description"]) {
      await dialog(page).getByLabel(name).focus();
      assert.match(await dialog(page).getByLabel(name).evaluate((box) => getComputedStyle(box).outline), /solid 2px|2px solid/, name);
    }
  });

  test("Home has what may be the person's, and nothing that they did or answered themselves waits or is new", async () => {
    quiet();
    const page = await on.open("home");
    const part = (name: string) => page.getByRole("region", { name });
    const count = async () => Number(/\d+/.exec(await part("Your work").locator("h2").innerText())![0]);
    const before = await count();
    await on.open();
    const you = on.board().people[0]!.id;
    const [mine, other] = [on.some(({ assignee_id }) => assignee_id === you), on.some(({ assignee_id, assignee, list }) => list === "todo" && !!assignee && assignee_id !== you)];
    elsewhere(on.board(), { do: "comment", id: mine.id, text: "Is it done?" });
    const held = on.board().held.get(other.id)!.whole;
    held.comments = []; // Nothing in it waits.
    delete held.assignee_id;
    held.assignee_may_be = [you, on.board().people[1]!.id];
    await on.open("home");
    await waiting(page, "Is it done?");
    assert.equal(await count(), before + 1);
    await until(async () => (await part("What changed").locator("h2").innerText()).includes("1 since you last looked"), "one that is new");
    await part("Waits for you").locator("[data-id]").click();
    await panel(page).getByLabel("Comment", { exact: true }).fill("It is.");
    await page.keyboard.press(send);
    await until(async () => (await part("Waits for you").locator("[data-id]").count()) === 0, "nothing that waits");
    await until(async () => !(await part("What changed").locator("h2").innerText()).includes("since"), "nothing that is new");
  });

  test("a session of the person's own answers nothing for them, and all that changed is read, however much of theirs did", async () => {
    quiet();
    const page = await on.open("home");
    const part = (name: string) => page.getByRole("region", { name });
    await part("Your work").waitFor();
    await on.open();
    const you = on.board().people[0]!;
    const open = [...on.board().held.values()].map(({ whole }) => whole).filter(({ closed, kind, list }) => !closed && !kind && list !== "done");
    const mine = open.filter(({ assignee_id }) => assignee_id === you.id).slice(0, 11);
    const others = open.filter(({ assignee_id, assignee }) => !!assignee && assignee_id !== you.id).slice(0, 10);
    assert.deepEqual([mine.length, others.length], [11, 10]);
    for (const { id } of [...mine, ...others]) elsewhere(on.board(), { do: "comment", id, text: "Which of the two?" });
    on.board().act("0123456789abcdef", { do: "comment", id: mine.at(-1)!.id, text: "Half done." }, { person: you, session: "worker" });
    await on.open("home");
    await until(async () => (await part("What changed").locator("h2").innerText()).includes("10 or more since you last looked"), "all ten as new");
    await waiting(page, "Show 5 more");
    assert.equal(await part("Waits for you").locator(`[data-id="${mine.at(-1)!.id}"]`).getByText("“Which of the two?”").count(), 1);
    // What comes to a line that is folded away is announced.
    const folded = (await part("Waits for you").locator("[data-id]").evaluateAll((all) => all.map((one) => (one as HTMLElement).dataset.id)));
    const { id } = mine.find(({ id }) => !folded.includes(id))!;
    elsewhere(on.board(), { do: "comment", id, text: "It is urgent." });
    await waiting(page, "“It is urgent.”");
  });

  test("the same filters are one star, whichever came first, and a filter with no words is none", async () => {
    const page = await on.open("board?tag=web&tag=mail");
    const act = page.locator(".top button[aria-pressed]");
    await act.click();
    await on.open("board?tag=mail&tag=web");
    await until(async () => (await act.getAttribute("aria-pressed")) === "true", "the same star");
    assert.equal(await page.getByRole("list", { name: "Starred" }).getByRole("link").getAttribute("aria-current"), "page");
    await on.open("board?words=");
    await page.getByLabel("Words in the title, or a number").waitFor();
    assert.equal(await act.count(), 0);
  });

  test("the words of a search are taken away with one act, and the box keeps the focus", async () => {
    const page = await on.open("search?words=customer");
    await page.locator("#main [data-id]").first().waitFor();
    await page.getByRole("button", { name: "Take the words away" }).click();
    const box = page.getByRole("searchbox");
    assert.equal(await box.inputValue(), "");
    assert.equal(await box.evaluate((box) => box === document.activeElement), true);
    await until(() => !page.url().includes("words="), "none in the address");
  });

  test("on a phone what is known of a work item stands in chips, each with its name, and its text is on the first screen", async () => {
    const page = await on.open();
    await page.setViewportSize({ width: 390, height: 780 });
    const { id } = on.some(({ tags, roadmap }) => tags.length === 0 && !roadmap);
    await on.open(`board/${id}`);
    for (const name of ["List: ", "Assigned to: ", "Tags: None", "Roadmap item: None"]) await panel(page).getByRole("button", { name }).waitFor();
    assert.equal(await panel(page).locator("dt", { hasText: "Tags" }).evaluate((dt) => dt.clientHeight > 1), true, "none of what is said");
    assert.ok((await panel(page).getByRole("region", { name: "Description" }).boundingBox())!.y < 400);
  });

  test("the names of two lists that begin alike are told apart on their page, on a phone too", async () => {
    const page = await on.open("lists");
    await page.setViewportSize({ width: 375, height: 780 });
    for (const name of ["Waiting for a review", "Waiting for a release"]) {
      await page.getByPlaceholder("A new list").fill(name);
      await page.keyboard.press("Enter");
      const box = page.getByLabel(`The name of the list ${name}`);
      await box.waitFor();
      assert.ok(await box.evaluate((box) => box.scrollWidth <= box.clientWidth), `${name} is cut`);
    }
  });

  test("a list's name says that it can be changed, and is as wide as it is long", async () => {
    const page = await on.open("lists");
    const box = page.getByLabel("The name of the list Doing");
    const pencil = page.locator(".named", { has: box }).locator("svg");
    assert.ok(await pencil.isVisible());
    const before = (await box.boundingBox())!.width;
    await pencil.click();
    assert.equal(await box.evaluate((box) => box === document.activeElement), true, "the pencil leads to the name");
    await box.fill("What somebody is doing now");
    assert.ok((await box.boundingBox())!.width > before + 40);
  });

  test("the longest name of a list leaves the title its room in a search", async () => {
    const page = await on.open("lists");
    const name = "What waits until a customer has said which of the two it is to be".slice(0, 64);
    await page.getByLabel("The name of the list Todo").fill(name);
    await page.keyboard.press("Enter");
    await page.getByLabel(`The name of the list ${name}`).waitFor();
    const { id } = on.some(({ list }) => list === "todo");
    for (const [width, path] of [[320, "search"], [390, "search"], [1100, `search/${id}`], [1440, "search"]] as const) {
      await page.setViewportSize({ width, height: 800 });
      await on.open(`${path}?words=customer`);
      const hit = page.locator(".hits a", { hasText: name }).first();
      if (width === 1100) await panel(page).waitFor();
      await hit.waitFor();
      const [title, all, list] = await Promise.all([hit.locator(".title"), hit, hit.locator(".in")].map(async (one) => (await one.boundingBox())!));
      assert.ok(title!.width > all!.width * 0.45, `${width}: the title has ${title!.width} of ${all!.width}`);
      assert.ok(list!.x + list!.width <= all!.x + all!.width + 1, `${width}: the list's name stays inside`);
      assert.ok(list!.x >= title!.x + title!.width || list!.y >= title!.y + title!.height, `${width}: one over the other`);
    }
  });

  test("the words of the title's filter are whole, and what leads on from Home can be hit, on a phone too", async () => {
    const page = await on.open("board?words=customer");
    const box = page.getByLabel("Words in the title, or a number");
    for (const width of [1440, 390]) {
      await page.setViewportSize({ width, height: 800 });
      await box.waitFor();
      assert.ok(await box.evaluate((box) => box.scrollWidth <= box.clientWidth), `cut at ${width}`);
    }
    await on.open("home");
    for (const name of ["On the board", "All of it"]) assert.ok((await page.getByRole("link", { name }).first().boundingBox())!.height >= 38, name);
  });

  test("on a phone the side bar is a drawer that Escape closes", async () => {
    const page = await on.open();
    await page.setViewportSize({ width: 390, height: 780 });
    const drawer = page.locator(".side");
    await until(async () => !(await drawer.isVisible()), "it away");
    await page.getByRole("button", { name: "Where to go" }).click();
    await until(() => drawer.isVisible(), "it out");
    assert.equal(await page.evaluate(() => !!document.activeElement!.closest(".side")), true);
    await page.keyboard.press("Escape");
    await until(async () => !(await drawer.isVisible()), "it away again");
  });
});

describe("every act with the mouse", () => {
  test("add, from the frame and from a list", async () => {
    const page = await on.open();
    await page.getByRole("button", { name: "New work item" }).click();
    const form = dialog(page);
    await form.getByLabel("Title").fill("Written with the mouse");
    await form.getByLabel("Description").fill("And **more**.");
    await choose(page, "List", "Doing");
    await choose(page, "Assigned to", "Noor Haddad");
    await chip(page, "Tags").click();
    for (const tag of ["web", "new one"]) {
      await page.keyboard.type(tag);
      await page.keyboard.press("Enter");
    }
    await form.last().getByRole("button", { name: "Done" }).click();
    await choose(page, "Under the roadmap item", on.there(on.board().order[1]!).title);
    await form.getByRole("button", { name: "Add the work item" }).click();
    await column(page, "doing").getByText("Written with the mouse").waitFor();
    await until(() => [...on.board().held.values()].some(({ whole }) => whole.title === "Written with the mouse"), "the new one at the server");
    const added = on.some(({ title }) => title === "Written with the mouse");
    const { list, assignee, tags, roadmap, description } = on.there(added.id);
    assert.deepEqual([list, assignee, tags, roadmap, description], ["doing", "Noor Haddad", ["web", "new one"], on.board().order[1], "And **more**."]);
    await page.getByRole("button", { name: "Add a work item to Review" }).click();
    assert.match(await chip(page, "List").innerText(), /Review/);
  });

  test("move by dragging a card, and nothing by a drag that Escape ends", async () => {
    const page = await on.open();
    const { id } = on.some(({ list }) => list === "todo");
    await drag(page, card(page, id), column(page, "doing"), false);
    await page.locator(".ghost").waitFor();
    await page.keyboard.press("Escape");
    await page.mouse.up();
    assert.equal(await page.locator(".ghost").count(), 0);
    assert.equal(await panel(page).count(), 0);
    await drag(page, card(page, id), column(page, "doing"));
    await column(page, "doing").locator(`[data-id="${id}"]`).waitFor();
    await until(() => on.there(id).list === "doing", "the move at the server");
    assert.equal(await panel(page).count(), 0, "the click that ends a drag opens nothing");
  });

  test("all that a work item's panel changes", async () => {
    const page = await on.open();
    const item = on.some(({ list, assignee, roadmap }) => list === "todo" && !assignee && !roadmap);
    await on.open(`board/${item.id}`);
    const beside = panel(page);
    const pick = async (fact: string, name: string) => {
      await beside.getByRole("button", { name: new RegExp(`^${fact}: `) }).click();
      await dialog(page).getByRole("option", { name }).first().click();
    };
    await pick("List", "Review");
    await pick("Assigned to", "pat");
    await pick("Roadmap item", on.there(on.board().order[3]!).title);
    await pick("Tags", "urgent");
    await dialog(page).getByRole("button", { name: "Done" }).click();
    await beside.getByRole("heading", { level: 1 }).click();
    await beside.getByLabel("Title").fill("Another title");
    await beside.locator(".description .text").click();
    await beside.getByRole("textbox", { name: "Description" }).fill("Another text");
    await beside.getByPlaceholder("Comment").fill("Said with the mouse");
    await beside.getByRole("button", { name: "Comment", exact: true }).click();
    await beside.locator(".comment", { hasText: "Said with the mouse" }).waitFor();
    await beside.getByRole("button", { name: "Close work item" }).click();
    await dialog(page).getByRole("option", { name: /^Done/ }).click();
    await until(() => on.there(item.id).closed, "it closed at the server");
    const whole = on.there(item.id);
    assert.deepEqual(
      [whole.list, whole.assignee, whole.roadmap, whole.title, whole.description, whole.comments.at(-1)?.text],
      ["review", "pat", on.board().order[3], "Another title", "Another text", "Said with the mouse"],
    );
    assert.notDeepEqual(whole.tags, item.tags);
    await card(page, item.id).waitFor({ state: "detached" });
    await beside.getByRole("button", { name: "Reopen" }).click();
    await card(page, item.id).waitFor();
    await until(() => !on.there(item.id).closed, "it open again at the server");
  });

  test("Home says that all is put off, and not that there is nothing", async () => {
    const you = on.board().people[0]!.id;
    for (const id of on.board().order) if (!on.there(id).closed) elsewhere(on.board(), { do: "state", id, is: "later" });
    for (const { whole } of [...on.board().held.values()]) if (whole.assignee_id === you && !whole.closed && !whole.kind) elsewhere(on.board(), { do: "state", id: whole.id, is: "later" });
    const page = await on.open("home");
    await page.getByText("All of the roadmap is put off").waitFor();
    await page.getByText("All your work is put off").waitFor();
  });

  test("put off and taken up again, and the board has a view of each", async () => {
    const item = on.some(({ list }) => list === "todo");
    const page = await on.open();
    const off = [...on.board().held.values()].filter(({ whole }) => whole.stands === "later" && !whole.kind).length;
    await card(page, item.id).focus();
    await page.keyboard.press("l");
    await until(() => on.there(item.id).state === "later", "it put off");
    await page.getByRole("button", { name: `${off + 1} put off` }).waitFor();
    await card(page, item.id).waitFor({ state: "detached" });
    const bar = page.getByRole("toolbar");
    await bar.getByRole("button", { name: "Later", exact: true }).click();
    assert.match(await card(page, item.id).innerText(), /put off/);
    // What stands in a hidden list is put off by that, and is here too.
    const hidden = [...on.board().held.values()].filter(({ whole }) => whole.list === "later" && !whole.closed && !whole.kind).length;
    assert.ok(hidden > 0);
    assert.match(await column(page, "later").getByRole("heading").innerText(), new RegExp(`${hidden}$`));
    await card(page, item.id).focus();
    await page.keyboard.press("l");
    await until(() => on.there(item.id).state === "open", "it taken up again");
    await bar.getByRole("button", { name: "Open" }).click();
    await card(page, item.id).focus();
    await page.keyboard.press("x");
    assert.deepEqual(await dialog(page).getByRole("option").evaluateAll((all) => all.map((one) => /Done|Dropped|Later/.exec(one.textContent!)?.[0])), ["Done", "Dropped", "Later"]);
    await dialog(page).getByRole("option", { name: /^Later/ }).click();
    await until(() => on.there(item.id).state === "later", "it put off");
    await page.keyboard.press("z");
    await until(() => on.there(item.id).state === "open", "it back");
    await card(page, item.id).focus();
    await page.keyboard.press("x");
    await dialog(page).getByRole("option", { name: /^Dropped/ }).click();
    await until(() => on.there(item.id).state === "dropped", "it dropped");
    await on.open(`board/${item.id}?state=closed`);
    await panel(page).getByRole("button", { name: "Stands: Dropped" }).click();
    await dialog(page).getByRole("option", { name: /^Done/ }).click();
    await until(() => on.there(item.id).state === "done", "another end");
    assert.match(await card(page, item.id).innerText(), /done/, "an address from before shows what ended");
  });

  test("what its roadmap item puts off is not taken up by itself, and says so", async () => {
    const item = on.some(({ list, roadmap }) => list === "todo" && !!roadmap && on.board().order.includes(roadmap));
    elsewhere(on.board(), { do: "state", id: item.roadmap!, is: "later" });
    const page = await on.open("board?state=later");
    await card(page, item.id).focus();
    await page.keyboard.press("l");
    const goal = on.there(item.roadmap!);
    await told().getByText(`Put off with ${goal.number} ${goal.title}. Take ${goal.number} up again`).waitFor();
    assert.deepEqual([on.there(item.id).state, on.there(item.id).stands], ["open", "later"]);
  });

  test("what it waits on is picked, and is asked about once that was dropped", async () => {
    const you = on.board().people[0]!;
    const item = on.some(({ list, assignee_id }) => list === "todo" && assignee_id === you.id);
    const other = on.some(({ list, id }) => list === "doing" && id !== item.id);
    const page = await on.open(`board/${item.id}`);
    await panel(page).getByRole("button", { name: "Waits on: Nothing" }).click();
    await page.keyboard.type(String(other.number));
    await dialog(page).getByRole("option", { name: new RegExp(` ${other.number} `) }).click();
    await until(() => on.there(item.id).waits_on?.length === 1, "it waits");
    await page.keyboard.press("Escape");
    await card(page, item.id).focus();
    await page.keyboard.press("w");
    await dialog(page).getByRole("option", { name: /pat$/ }).click();
    const words = dialog(page).getByLabel(`What ${item.number} waits for from pat`);
    await words.fill("  the price of   a stamp ");
    await page.keyboard.press("Enter");
    await until(() => on.there(item.id).waits_on?.length === 2, "it waits on both");
    assert.deepEqual(on.there(item.id).waits_on![1], { member: "pat", member_id: "00000000000000c2", for: "the price of a stamp" });
    assert.match(await card(page, item.id).innerText(), new RegExp(`Waits on ${other.number}; pat for: the price of a stamp`));
    assert.equal((await card(page, item.id).locator(".waits-on [aria-hidden]:not(svg)").allInnerTexts()).join(" "), `${other.number} +1`, "without a pointer");

    elsewhere(on.board(), { do: "state", id: other.id, is: "dropped" });
    await on.open("home");
    const line = page.getByRole("region", { name: "Your work" }).locator(`[data-id="${item.id}"]`);
    await line.getByText(`${other.number}, which was dropped; pat`).waitFor();
    await line.click();
    const note = panel(page).getByRole("note");
    assert.match(await note.innerText(), /was dropped\. Is it still needed here\?/);
    await note.getByRole("button", { name: "No, take it off" }).click();
    await until(() => on.there(item.id).waits_on?.length === 1, "it waits on one");
    await note.waitFor({ state: "detached" });
    await until(() => page.evaluate(() => document.activeElement?.textContent === "Waits on: pat for: the price of a stamp"), "the focus on what was changed");
    // Or another takes its place, in one act.
    elsewhere(on.board(), { do: "waits", id: item.id, on: [...on.there(item.id).waits_on!, { item: other.id }] });
    await note.getByRole("button", { name: "Yes, wait on something else" }).click();
    const another = on.some(({ list, id }) => list === "doing" && id !== item.id);
    await page.keyboard.type(String(another.number));
    await dialog(page).getByRole("option", { name: new RegExp(` ${another.number} `) }).click();
    await note.waitFor({ state: "detached" });
    const waits = () => on.there(item.id).waits_on!.map((wait) => ("item" in wait ? wait.item : wait.member));
    await until(() => waits().includes(another.id), "it waits on the other");
    assert.deepEqual(waits(), ["pat", another.id]);
    await page.keyboard.press("z");
    await until(() => waits().includes(other.id), "back with one undo");
    assert.deepEqual(waits(), ["pat", other.id]);
    await note.getByRole("button", { name: "Yes, wait on something else" }).click();
    await dialog(page).getByRole("option", { name: /\bdana@/ }).click();
    await page.keyboard.type("a second look");
    await page.keyboard.press("Enter");
    await until(() => waits().join() === "pat,dana@example.com", "a person in its place");
    // From the other side, it says what waits on it.
    elsewhere(on.board(), { do: "waits", id: item.id, on: [{ item: on.board().order[0]! }] });
    await on.open(`roadmap/${on.board().order[0]}`);
    await panel(page).getByRole("region", { name: "What waits on this" }).locator(`[data-id="${item.id}"]`).waitFor();
  });

  test("Home says what waits on this person, and announces what comes later", async () => {
    const you = on.board().people[0]!;
    const [one, two] = [...on.board().held.values()].map(({ whole }) => whole).filter(({ closed, kind, list, assignee_id }) => !closed && !kind && list === "doing" && assignee_id !== you.id);
    const ask = (id: string, words: string) => elsewhere(on.board(), { do: "waits", id, on: [{ member: you.name, member_id: you.id, for: words }] });
    ask(one!.id, "a yes to the wording");
    const page = await on.open("home");
    const part = page.getByRole("region", { name: "Work that waits on you" });
    await part.getByText("a yes to the wording").waitFor();
    // What the person says themself is there and is not announced.
    await part.locator("a").first().click();
    await page.keyboard.press("w");
    await dialog(page).getByRole("option", { name: /you$/ }).click();
    await page.keyboard.type("my own reminder");
    await page.keyboard.press("Enter");
    await part.getByText("my own reminder").waitFor();
    assert.equal(await page.locator(".late button").count(), 0);
    ask(two!.id, "the colour of the door");
    await page.getByRole("button", { name: /new waits for you|new things wait for you/ }).click();
    await part.getByText("the colour of the door").waitFor();
    // What somebody else does moves nothing: other words are read in the line, and one that is over says so.
    const work = page.getByRole("region", { name: "Your work" });
    const { y } = (await work.boundingBox())!;
    ask(two!.id, "the colour of the window");
    await part.getByText("the colour of the window").waitFor();
    elsewhere(on.board(), { do: "waits", id: one!.id, on: [] });
    elsewhere(on.board(), { do: "state", id: two!.id, is: "done" });
    await until(async () => (await part.getByText("waits on you no longer").count()) === 3, "all three over");
    assert.deepEqual([(await work.boundingBox())!.y, await page.locator(".late button").count()], [y, 0]);
    // Another question is news, on a work item that had a line too.
    ask(one!.id, "a yes after all");
    await page.getByRole("button", { name: /new waits for you|new things wait for you/ }).click();
    await part.getByText("a yes after all").waitFor();
    // What the person takes off themself is gone at once, and all that is over once the page is opened again.
    await part.locator("a").first().click();
    await page.keyboard.press("w");
    await dialog(page).getByRole("option", { name: /for: a yes after all/ }).click();
    await part.getByText("a yes after all").waitFor({ state: "detached" });
    await page.keyboard.press("z");
    await part.getByText("a yes after all").waitFor();
    // By whatever act of theirs it went, their undo brings it back where it was.
    const stands = (state: string) => until(() => on.there(one!.id).state === state, `the server has it as ${state}`);
    await page.keyboard.press("l");
    await part.getByText("a yes after all").waitFor({ state: "detached" });
    await stands("later");
    await page.keyboard.press("z");
    await part.getByText("a yes after all").waitFor();
    await stands("open");
    assert.equal(await page.locator(".late button").count(), 0);
    await page.keyboard.press("l");
    await part.getByText("a yes after all").waitFor({ state: "detached" });
    await stands("later");
    await on.open("home");
    await work.waitFor();
    assert.equal(await part.count(), 0);
  });

  test("the lines of what waits on this person stay while the board is read anew, and keep the focus", async () => {
    const you = on.board().people[0]!;
    const [one, two, three] = [...on.board().held.values()].map(({ whole }) => whole).filter(({ closed, kind, list, assignee_id }) => !closed && !kind && list === "todo" && assignee_id !== you.id);
    const ask = (id: string) => elsewhere(on.board(), { do: "waits", id, on: [{ member: you.name, member_id: you.id, for: "a yes" }] });
    ask(one!.id);
    ask(two!.id);
    const page = await on.open("home");
    const lines = page.getByRole("region", { name: "Work that waits on you" }).locator("[data-id]");
    await until(async () => (await lines.count()) === 2, "two lines");
    // The positions begin anew, and an act is answered before the board is.
    on.server.switches.failing.set("board", { code: "rate_limited", message: "Too many requests.", retryable: true });
    on.board().forget();
    await page.keyboard.press("c");
    await dialog(page).getByRole("textbox").first().fill("Made meanwhile");
    await page.keyboard.press("ControlOrMeta+Enter");
    await page.locator(".told").getByText("Made meanwhile").waitFor();
    assert.equal(await lines.count(), 2);
    on.server.switches.failing.delete("board");
    // What came while nobody looked is there when they come back, and they are where they were.
    const at = lines.first();
    await at.focus();
    const id = await at.getAttribute("data-id");
    const turn = (state: string) => page.evaluate((state) => {
      Object.defineProperty(document, "visibilityState", { configurable: true, value: state });
      document.dispatchEvent(new Event("visibilitychange"));
    }, state);
    await turn("hidden");
    ask(three!.id);
    await until(async () => (await lines.count()) === 3, "three lines");
    await turn("visible");
    assert.equal(await page.evaluate(() => (document.activeElement as HTMLElement).dataset.id), id);
  });

  const inPart = (page: Page, part: string) => page.locator(`[data-part="${part}"] .goal [data-id]`).evaluateAll((all) => all.map((one) => (one as HTMLElement).dataset.id));

  test("the roadmap is Now, Next and Later, and what has nothing left to do stands before them with its question", async () => {
    const [goal, off, ...others] = on.board().order;
    standing(goal!, "todo");
    const [dropped, ...rest] = [...on.board().held.values()].map(({ whole }) => whole).filter(({ roadmap, closed }) => roadmap === goal && !closed);
    elsewhere(on.board(), { do: "state", id: dropped!.id, is: "dropped" });
    for (const { id } of rest) elsewhere(on.board(), { do: "state", id, is: "done" });
    elsewhere(on.board(), { do: "state", id: off!, is: "later" });
    others.forEach((id, nth) => standing(id, nth < 2 ? "doing" : "todo"));
    const page = await on.open("roadmap");
    await page.locator('[data-part="settle"]').waitFor();
    assert.deepEqual(await Promise.all(["settle", "now", "next", "later"].map((part) => inPart(page, part))), [[goal], others.slice(0, 2), others.slice(2), [off]]);
    const row = page.locator(".roadmap > li").filter({ has: page.locator(`.goal [data-id="${goal}"]`) });
    assert.match(await row.innerText(), /\d+ done, \d+ dropped.*, 0 on the lists/);
    // Its bar is full: what was dropped is not there to be done.
    const whole = [...on.board().held.values()].map(({ whole }) => whole).filter(({ roadmap }) => roadmap === goal);
    const count = (stands: string) => whole.filter((item) => item.stands === stands).length;
    assert.ok(count("dropped") > 0);
    assert.deepEqual(await row.locator("progress").evaluate((bar: HTMLProgressElement) => [bar.value, bar.max]), [count("done"), whole.length - count("dropped")]);
    // What is in progress stands under its roadmap item, and is not said twice.
    const doing = page.locator('[data-part="now"] .roadmap > li').first();
    const under = [...on.board().held.values()].map(({ whole }) => whole).filter(({ roadmap, stands }) => roadmap === others[0] && stands === "lists");
    assert.equal(await doing.locator(".short [data-id]").count(), under.length);
    // `j` goes by what stands on the page, from one part to the next.
    await page.locator(`.goal [data-id="${goal}"]`).click();
    await panel(page).waitFor();
    await page.keyboard.press("j");
    await until(() => page.url().includes(`/roadmap/${others[0]}`), "the first of Now");
    await page.keyboard.press("k");
    await until(() => page.url().includes(`/roadmap/${goal}`), "back");
    await page.keyboard.press("Escape");
    // Work that is taken up brings its roadmap item to Now, and what is taken back is Next again.
    const [first] = [...on.board().held.values()].map(({ whole }) => whole).filter(({ roadmap, stands }) => roadmap === others[2] && stands === "lists");
    elsewhere(on.board(), { do: "move", id: first!.id, list: "doing" });
    await until(async () => (await inPart(page, "now")).length === 3, "it in Now");
    elsewhere(on.board(), { do: "move", id: first!.id, list: "todo" });
    await until(async () => (await inPart(page, "now")).length === 2, "it in Next");
    await row.getByRole("button", { name: "Has it ended?" }).click();
    await dialog(page).getByRole("option", { name: /^Done/ }).click();
    await until(() => on.there(goal!).state === "done", "it ended");
    await page.locator('[data-part="settle"]').waitFor({ state: "detached" });
    await page.getByRole("button", { name: "Show the 1 that ended" }).click();
    await page.locator(`.goal [data-id="${goal}"]`).getByText("Done").waitFor();
    // One that is in the list for finished work, from the time when a roadmap item had a list, is as done as one that was closed.
    on.board().held.get(others[3]!)!.whole.list = "done";
    elsewhere(on.board(), { do: "comment", id: others[3]!, text: "Seen." });
    await page.getByRole("button", { name: "Hide the 2 that ended" }).waitFor();
    await page.locator(`ul.roadmap .goal [data-id="${others[3]}"]`).getByText("Done").waitFor();
    for (const id of others.slice(0, 2)) standing(id, "todo");
    await page.locator('[data-part="now"]').getByText("Nothing is in progress.").waitFor();
    // Home counts those that are still to come: not the two that ended, nor the one that is put off.
    await on.open("home");
    await page.getByRole("region", { name: "Roadmap" }).getByRole("heading", { name: `${others.length - 1}` }).waitFor();
  });

  test("a roadmap item is in no list: none is shown or offered, and one is added without", async () => {
    const goal = on.board().order.find((id) => on.there(id).stands === "lists")!;
    const page = await on.open(`roadmap/${goal}`);
    await panel(page).getByRole("button", { name: /^Stands: On the roadmap, under (Now|Next)/ }).waitFor();
    assert.equal(await panel(page).getByRole("button", { name: /^List:/ }).count(), 0);
    await panel(page).focus();
    await page.keyboard.press("s");
    assert.equal(await dialog(page).count(), 0, "no list is asked for");
    await page.keyboard.press("?");
    assert.equal(await dialog(page).getByText("Move to a list").count(), 0);
    await page.keyboard.press("Escape");
    // Among what was found, and where others name it, it says its part of the roadmap.
    await page.goto(`${on.server.address}/app/${TEAMS.ours}/search?words=${encodeURIComponent(on.there(goal).title)}`);
    await page.locator(`.hits [data-id="${goal}"]`).getByText(/^(Now|Next)$/).waitFor();
    await on.open("roadmap");
    await page.getByRole("button", { name: "Add a roadmap item" }).click();
    assert.equal(await chip(page, "List").count(), 0);
    await dialog(page).getByRole("button", { name: "Work item", exact: true }).click();
    await chip(page, "List").waitFor();
    await dialog(page).getByRole("button", { name: "Roadmap item", exact: true }).click();
    await dialog(page).getByLabel("Title").fill("A goal in no list");
    await page.keyboard.press(send);
    const made = () => [...on.board().held.values()].find(({ whole }) => whole.title === "A goal in no list")?.whole;
    await until(() => made() !== undefined, "the goal on the board");
    assert.deepEqual([made()!.kind, made()!.list], ["roadmap", ""]);
    await page.locator('[data-part="next"]').getByText("A goal in no list").waitFor();
  });

  test("a roadmap item that a list from before has as over, or as put off, is taken up again", async () => {
    const goals = on.board().order.filter((id) => on.there(id).stands === "lists");
    const page = await on.open("roadmap");
    const has = (id: string, list: string) => {
      on.board().held.get(id)!.whole.list = list;
      elsewhere(on.board(), { do: "comment", id, text: "Seen." });
    };
    const isUp = (id: string) => until(() => on.there(id).list === "" && on.there(id).stands === "lists", "it stands on the roadmap again");
    const hidden = on.board().lists.find(({ hidden }) => hidden)!.key;
    const [first, second, third] = goals;
    has(first!, "done");
    await on.open(`roadmap/${first}`);
    await panel(page).getByRole("button", { name: /^Stands: Done, since/ }).waitFor();
    assert.equal(await panel(page).getByRole("button", { name: "Close it" }).count(), 0);
    await panel(page).focus();
    await page.keyboard.press("x");
    await isUp(first!);
    await panel(page).getByRole("button", { name: "Close it" }).waitFor();
    await panel(page).focus();
    await page.keyboard.press("z");
    await page.getByText("a roadmap item is in none now").waitFor();
    has(second!, hidden);
    await on.open(`roadmap/${second}`);
    await panel(page).getByRole("button", { name: /^Stands: Put off, since/ }).waitFor();
    await panel(page).focus();
    // The keys that take a work item one list on or back do nothing here.
    await page.keyboard.press("]");
    await page.keyboard.press("[");
    await page.keyboard.press("l");
    await told().getByText("taken up again").waitFor();
    await isUp(second!);
    assert.equal(await page.locator(".refused").count(), 0);
    has(third!, hidden);
    await on.open(`roadmap/${third}`);
    await panel(page).getByRole("button", { name: /^Stands: Put off, since/ }).click();
    await dialog(page).getByRole("option", { name: /^On the roadmap/ }).click();
    await isUp(third!);
  });

  test("a server that leaves a roadmap item in its old list does not have the page say that it was taken up", async () => {
    const board = on.board();
    board.leavesList = false;
    const id = board.order.find((id) => on.there(id).stands === "lists")!;
    board.held.get(id)!.whole.list = "done";
    elsewhere(board, { do: "comment", id, text: "Seen." });
    const page = await on.open(`roadmap/${id}`);
    await panel(page).getByRole("button", { name: "Reopen" }).click();
    await told().getByText("is as it was: it stands in a list from before").waitFor();
    await panel(page).getByRole("button", { name: /^Stands: Done, since/ }).waitFor();
  });

  test("a roadmap item that is over by its list is called done, whatever the list is called, and what is said of it is not undone to the list", async () => {
    const [first, second] = on.board().order.filter((id) => on.there(id).stands === "lists");
    on.board().lists.find(({ key }) => key === "done")!.name = "Shipped";
    for (const id of [first!, second!]) {
      on.board().held.get(id)!.whole.list = "done";
      elsewhere(on.board(), { do: "comment", id, text: "Seen." });
    }
    const page = await on.open("roadmap");
    await page.getByRole("button", { name: /^Show the \d+ that ended/ }).click();
    const past = (id: string) => page.locator(`ul.roadmap .goal`, { has: page.locator(`[data-id="${id}"]`) });
    await past(first!).getByText("Done", { exact: true }).waitFor();
    assert.equal(await page.getByText("Shipped").count(), 0);
    await page.goto(`${on.server.address}/app/${TEAMS.ours}/search?words=${encodeURIComponent(on.there(first!).title)}`);
    await page.locator(`.hits [data-id="${first}"]`).getByText("Done", { exact: true }).waitFor();
    for (const [id, is] of [[first!, "Dropped"], [second!, "Later"]] as const) {
      await on.open(`roadmap/${id}`);
      await panel(page).getByRole("button", { name: /^Stands: Done, since/ }).click();
      await dialog(page).getByRole("option", { name: new RegExp(`^${is}`) }).click();
      const said = is === "Dropped" ? "dropped" : "later";
      await until(() => on.there(id).state === said, is);
      await panel(page).focus();
      await page.keyboard.press("z");
      await page.getByText("a roadmap item is in none now").waitFor();
      assert.deepEqual([on.there(id).state, on.there(id).list], [said, ""]);
      await page.keyboard.press("Escape");
    }
  });

  test("a roadmap item is dragged by all of its row, which opens nothing, and a click on it opens it", async () => {
    on.board().order.forEach((id) => standing(id, "todo"));
    const page = await on.open("roadmap");
    const rows = page.locator('[data-part="next"] .roadmap > li');
    await rows.first().waitFor();
    const ids = () => rows.evaluateAll((all) => all.map((row) => row.querySelector<HTMLElement>("[data-id]")!.dataset.id!));
    const before = await ids();
    await drag(page, rows.nth(0).locator(".title"), rows.nth(2).locator(".title"), "below");
    const after = [before[1]!, before[2]!, before[0]!, ...before.slice(3)];
    await until(async () => (await ids()).join() === after.join(), "the new order");
    await until(() => on.board().order.join() === after.join(), "the order at the server");
    assert.equal(await panel(page).count(), 0);
    // Escape puts it back, and the button that is let go after it opens nothing, on its own title neither.
    const orders = on.server.asked.get("act");
    const own = (await rows.nth(1).locator(".title").boundingBox())!;
    for (const isBack of [false, true]) {
      await drag(page, rows.nth(1).locator(".title"), rows.nth(3).locator(".title"), false);
      if (isBack) await page.mouse.move(own.x + 20, own.y + 9);
      await page.locator(".dragged").waitFor();
      await page.keyboard.press("Escape");
      await page.waitForTimeout(100);
      await page.mouse.up();
      await page.waitForTimeout(100);
      assert.deepEqual([await ids(), on.server.asked.get("act"), await panel(page).count()], [after, orders, 0]);
    }
    await rows.nth(1).locator(".title").click();
    await panel(page).waitFor();
  });

  test("a held row goes before the row that is marked, whatever others do to the roadmap and wherever the page scrolls", async () => {
    on.board().order.forEach((id) => standing(id, "todo"));
    const page = await on.open("roadmap");
    const rows = page.locator('[data-part="next"] .roadmap > li');
    await rows.nth(3).waitFor();
    const [a, b, c, d] = on.board().order as [string, string, string, string];
    const row = (id: string) => rows.filter({ has: page.locator(`.goal [data-id="${id}"]`) });
    await drag(page, row(b).locator(".title"), row(d).locator(".title"), false);
    const { x, y } = (await row(d).boundingBox())!;
    await page.mouse.move(x + 200, y + 3);
    await until(async () => (await row(d).getAttribute("data-before")) !== null, "the mark before the fourth");
    // The first one goes to the end, and every row goes up by one.
    elsewhere(on.board(), { do: "order", roadmap: [...on.board().order.filter((id) => id !== a), a] });
    await until(async () => (await rows.first().locator(".goal [data-id]").getAttribute("data-id")) === b, "the change of somebody else");
    const marked = await page.locator("[data-before] .goal [data-id]").getAttribute("data-id").catch(() => null);
    const held = (await row(b).boundingBox())!;
    assert.ok(held.y < y + 3 && held.y + held.height > y + 3, "the row is still at the pointer");
    await page.mouse.up();
    await until(() => on.board().order[0] === c, "a new order");
    assert.equal(on.board().order[on.board().order.indexOf(b) + 1], marked);
  });

  test("a row that is held when somebody leaves the page goes nowhere", async () => {
    on.board().order.forEach((id) => standing(id, "todo"));
    const page = await on.open("roadmap");
    const rows = page.locator('[data-part="next"] .roadmap > li');
    await rows.nth(3).waitFor();
    const before = on.board().order.join();
    await drag(page, rows.nth(0).locator(".title"), rows.nth(2).locator(".title"), false);
    await page.keyboard.press("g");
    await page.keyboard.press("b");
    await page.locator(".lists").waitFor();
    await page.mouse.up();
    await page.waitForTimeout(100);
    assert.equal(on.board().order.join(), before);
    assert.equal(on.server.asked.get("act") ?? 0, 0);
  });

  test("a roadmap on which nothing is to come offers to add something", async () => {
    for (const id of [...on.board().order]) elsewhere(on.board(), { do: "state", id, is: "dropped" });
    const page = await on.open("roadmap");
    await page.getByText("The roadmap is empty").waitFor();
    assert.equal(await page.locator("[data-part]").count(), 0);
    await page.getByRole("button", { name: "Add the first one" }).click();
    await dialog(page).waitFor();
  });

  test("the roadmap by dragging and with the keys, each among those it stands with", async () => {
    const [first, second, third, fourth] = on.board().order;
    on.board().order.forEach((id) => standing(id, "todo"));
    standing(second!, "doing");
    const page = await on.open("roadmap");
    const rows = page.locator('[data-part="next"] .roadmap > li');
    await until(async () => (await inPart(page, "next")).slice(0, 3).join() === [first, third, fourth].join(), "three of Next");
    await drag(page, rows.nth(0).locator(".handle"), rows.nth(2).locator(".handle"), "above");
    await until(() => on.board().order[0] === second, "the order at the server");
    assert.deepEqual(on.board().order.slice(0, 4), [second, third, first, fourth]);
    assert.equal(await rows.nth(1).locator(".goal [data-id]").getAttribute("data-id"), first);
    await rows.nth(1).locator(".goal [data-id]").focus();
    await page.keyboard.press("Alt+ArrowUp");
    await until(() => on.board().order.slice(0, 4).join() === [second, first, third, fourth].join(), "it before the one it stood under");
    // The last of them goes to their end, and Now's one has nowhere to go.
    const before = on.board().order.join();
    await page.locator(`.goal [data-id="${second}"]`).focus();
    await page.keyboard.press("Alt+ArrowDown");
    await page.locator(`.goal [data-id="${first}"]`).focus();
    await page.keyboard.press("Alt+ArrowDown");
    await until(() => on.board().order.join() !== before, "the other one's move");
    assert.deepEqual(on.board().order.slice(0, 4), [second, third, first, fourth]);
  });

  test("a drag on the roadmap goes by the roadmap as it is when it is let go", async () => {
    const [first, second, third, fourth] = on.board().order;
    on.board().order.forEach((id) => standing(id, "todo"));
    const page = await on.open("roadmap");
    const failures: string[] = [];
    page.on("pageerror", (error) => failures.push(error.message));
    const handle = (id: string) => page.locator(".roadmap > li").filter({ has: page.locator(`.goal [data-id="${id}"]`) }).locator(".handle");
    const nextIs = (want: (string | undefined)[]) => until(async () => (await inPart(page, "next")).slice(0, want.length).join() === want.join(), `Next as ${want.join()}`);
    await nextIs([first, second, third, fourth]);
    // Work under the first is taken up while the fourth is on its way to stand before the third.
    await drag(page, handle(fourth!), handle(third!), false);
    standing(first!, "doing");
    await nextIs([second, third, fourth]);
    const { x, y } = (await handle(third!).boundingBox())!;
    await page.mouse.move(x + 4, y + 2);
    await page.mouse.up();
    await until(() => on.board().order.slice(0, 4).join() === [first, second, fourth, third].join(), "the fourth before the third");
    // One that leaves its part during the drag is dragged no further, and nothing is sent.
    await nextIs([second, fourth, third]);
    await drag(page, handle(third!), handle(second!), false);
    standing(third!, "doing");
    await until(async () => (await inPart(page, "now")).includes(third), "the third in Now");
    await page.mouse.move(x + 4, y + 40);
    assert.equal(await page.locator(".dragged, [data-before]").count(), 0);
    await page.mouse.up();
    // Escape takes it back, and nothing is ordered.
    const [had, now] = [on.board().position, await inPart(page, "next")];
    await handle(now[1]!).scrollIntoViewIfNeeded();
    await drag(page, handle(now[1]!), handle(now[0]!), false);
    await page.locator(".roadmap .dragged").waitFor();
    await page.keyboard.press("Escape");
    assert.equal(await page.locator(".dragged, [data-before]").count(), 0);
    await page.mouse.up();
    assert.deepEqual([await inPart(page, "next"), on.board().position], [now, had]);
    // What somebody else ordered meanwhile stays.
    const order = on.board().order.filter((id) => id !== first && id !== third);
    await handle(order[1]!).scrollIntoViewIfNeeded();
    await drag(page, handle(order[1]!), handle(order[0]!), false);
    elsewhere(on.board(), { do: "order", roadmap: [first!, third!, order[0]!, order[1]!, ...order.slice(2).reverse()] });
    await nextIs([order[0], order[1], ...order.slice(2).reverse()]);
    const top = (await handle(order[0]!).boundingBox())!;
    await page.mouse.move(top.x + 4, top.y + 2);
    await page.mouse.up();
    await until(() => on.board().order.slice(2).join() === [order[1], order[0], ...order.slice(2).reverse()].join(), "both orders");
    assert.deepEqual(failures, []);
  });

  test("the focus and what is opened go with a roadmap item to its next part", async () => {
    const [first, second, third] = on.board().order;
    on.board().order.forEach((id) => standing(id, "todo"));
    const page = await on.open("roadmap");
    const row = (id: string) => page.locator(".roadmap > li").filter({ has: page.locator(`.goal [data-id="${id}"]`) });
    const focused = () => page.evaluate(() => (document.activeElement as HTMLElement).dataset.id);
    const isIn = (id: string, part: string) => until(async () => (await inPart(page, part)).includes(id), `it in ${part}`);
    await page.locator(`.goal [data-id="${second}"]`).focus();
    standing(second!, "doing");
    await isIn(second!, "now");
    assert.equal(await focused(), second);
    // Work that somebody takes up in the opened list stays in sight, and has the focus still.
    await row(first!).getByRole("button", { name: /^Show what is left/ }).click();
    const work = row(first!).locator(".short [data-id]").first();
    const id = (await work.getAttribute("data-id"))!;
    await work.focus();
    await page.keyboard.press("]");
    await isIn(first!, "now");
    assert.equal(await focused(), id);
    await row(first!).getByRole("button", { name: /^Hide what is left/ }).waitFor();
    // A question that is answered leads on to the next one.
    for (const goal of [second!, third!]) for (const { whole } of [...on.board().held.values()]) if (whole.roadmap === goal && !whole.closed) elsewhere(on.board(), { do: "state", id: whole.id, is: "done" });
    await isIn(third!, "settle");
    await isIn(second!, "settle");
    await row(second!).getByRole("button", { name: "Has it ended?" }).focus();
    await page.keyboard.press("Enter");
    await dialog(page).getByRole("option", { name: /^Done/ }).click();
    await until(async () => (await inPart(page, "settle")).join() === third, "one question left");
    await until(() => page.evaluate(() => document.activeElement?.textContent === "Has it ended?"), "the focus on it");
  });

  test("what somebody else takes away leaves the focus on nothing, and what the person does keeps it near", async () => {
    const [first, , third, fourth] = on.board().order as [string, string, string, string];
    on.board().order.forEach((id) => standing(id, "todo"));
    const goal = (id: string) => page.locator(`.goal [data-id="${id}"]`);
    const has = () => page.evaluate(() => (document.activeElement!.matches("body, main") ? "nothing" : ((document.activeElement as HTMLElement).dataset.id ?? document.activeElement!.textContent)));
    const says = (text: string) => page.getByRole("status").getByText(text).waitFor();
    const named = (id: string) => `${on.there(id).number} ${on.there(id).title}`;
    const under = (id: string) => [...on.board().held.values()].map(({ whole }) => whole).filter((one) => one.roadmap === id && one.stands === "lists");
    const page = await on.open("roadmap");
    // A key that was meant for it changes no other.
    await goal(third).focus();
    elsewhere(on.board(), { do: "state", id: third, is: "dropped" });
    await says(`${named(third)} is dropped now.`);
    assert.equal(await has(), "nothing");
    const before = on.board().position;
    await page.keyboard.press("l");
    await page.keyboard.press("Enter");
    assert.equal(on.board().position, before);
    assert.equal(await dialog(page).count(), 0);
    // Work in progress that another finishes, or puts back; with something to settle on the page.
    for (const { id } of under(fourth)) elsewhere(on.board(), { do: "state", id, is: "done" });
    const [one, two] = under(first);
    for (const [work, act, words] of [[one!.id, { do: "state", id: one!.id, is: "done" }, "done"], [two!.id, { do: "move", id: two!.id, list: "todo" }, "in Todo"]] as const) {
      elsewhere(on.board(), { do: "move", id: work, list: "doing" });
      const row = page.locator(`[data-part="now"] .short [data-id="${work}"]`);
      await row.focus();
      elsewhere(on.board(), act);
      await says(`${named(work)} is ${words} now.`);
      assert.equal(await has(), "nothing");
    }
    // The person's own: it is unfolded and has the focus still, so the next key goes on with it.
    elsewhere(on.board(), { do: "move", id: two!.id, list: "doing" });
    await page.locator(`[data-part="now"] .short [data-id="${two!.id}"]`).focus();
    await page.keyboard.press("[");
    await until(() => on.there(two!.id).list === "todo", "it in the list before");
    await inPart(page, "next");
    assert.equal(await has(), two!.id);
    await page.keyboard.press("]");
    await until(() => on.there(two!.id).list === "doing", "it back");
    assert.equal(await has(), two!.id);
    // Done, it is on the page no more, and what it was under has the focus.
    const end = async () => {
      await page.keyboard.press("x");
      await dialog(page).getByRole("option", { name: /^Done/ }).click();
    };
    await end();
    await until(async () => (await has()) === first, "the focus on what it was under");
    // One that ends gives it to the next where it stood: neither to the top nor to a question.
    const stands = await inPart(page, "next");
    assert.ok(stands.length > 2);
    await goal(stands[1]!).focus();
    await end();
    await until(async () => (await has()) === stands[2], "the focus on the next");
    // Who clicked on nothing, or went elsewhere, is not taken back.
    await goal(stands[2]!).focus();
    await page.locator('[data-part="next"] h2').click();
    standing(stands[2]!, "doing");
    await until(async () => (await inPart(page, "now")).includes(stands[2]!), "it in Now");
    assert.equal(await has(), "nothing");
    await goal(stands[2]!).focus();
    await page.getByRole("link", { name: "Search" }).first().focus();
    await page.evaluate(() => (document.activeElement as HTMLElement).blur());
    standing(stands[2]!, "todo");
    await until(async () => (await inPart(page, "next")).includes(stands[2]!), "it in Next");
    assert.equal(await has(), "nothing");
  });

  test("when the person ends one, the focus goes to what is nearest to it", async () => {
    const [first, second, third, fourth] = on.board().order as [string, string, string, string];
    on.board().order.forEach((id) => standing(id, "todo"));
    const under = (id: string) => [...on.board().held.values()].map(({ whole }) => whole).filter((one) => one.roadmap === id && one.stands === "lists");
    for (const goal of [first, second]) for (const { id } of under(goal)) elsewhere(on.board(), { do: "state", id, is: "done" });
    const works = [third, fourth].map((goal) => under(goal)[0]!.id) as [string, string];
    for (const id of works) elsewhere(on.board(), { do: "move", id, list: "doing" });
    const page = await on.open("roadmap");
    const has = (id: string, what: string) => until(() => page.evaluate((id) => (document.activeElement as HTMLElement).dataset.id === id, id), what);
    const end = async (id: string) => {
      await page.locator(`[data-part] [data-id="${id}"]`).focus();
      await page.keyboard.press("x");
      await dialog(page).getByRole("option", { name: /^Done/ }).click();
    };
    assert.deepEqual([await inPart(page, "settle"), await inPart(page, "now")], [[first, second], [third, fourth]]);
    await end(works[1]);
    await has(fourth, "the focus on what it was under, which has gone to Next");
    // The row had it, and so has the next one's row: its question would open with Enter.
    await end(first);
    await has(second, "the focus on the next one to settle");
    await end(third);
    await has((await inPart(page, "next"))[0]!, "the focus on the first in the part after it");
    assert.deepEqual([await inPart(page, "settle"), await inPart(page, "now")], [[second], []]);
  });

  for (const { slow, late } of [{ slow: 400, late: 0 }, { slow: 0, late: 400 }]) test(`a roadmap item that is taken up again stands at once where its work puts it (${late ? "the answer" : "what changed"} first)`, async () => {
    const [first] = on.board().order;
    on.board().order.forEach((id) => standing(id, "todo"));
    elsewhere(on.board(), { do: "state", id: first!, is: "later" });
    const page = await on.open("roadmap");
    await until(async () => (await inPart(page, "later")).join() === first, "it in Later");
    const row = page.locator(".roadmap > li").filter({ has: page.locator(`.goal [data-id="${first}"]`) });
    const asked = await page.evaluate(() => {
      const seen: string[] = [];
      new MutationObserver(() => {
        if (document.querySelector('[data-part="settle"]')) seen.push("To settle");
      }).observe(document.body, { childList: true, subtree: true });
      return ((window as any).seen = seen).length;
    });
    assert.equal(asked, 0);
    Object.assign(on.server.switches, { slow, late });
    await page.locator(`.goal [data-id="${first}"]`).focus();
    await page.keyboard.press("l");
    await until(async () => (await inPart(page, "next")).includes(first), "it in Next");
    assert.doesNotMatch(await row.innerText(), /later/);
    await until(() => on.there(first!).state === "open", "the act at the server");
    await page.waitForTimeout(600);
    assert.doesNotMatch(await row.innerText(), /later/);
    await page.keyboard.press("l");
    await until(async () => (await inPart(page, "later")).join() === first, "it in Later again");
    assert.match(await row.innerText(), /later/);
    await until(() => on.there(first!).state === "later", "the act at the server");
    await page.waitForTimeout(600);
    assert.match(await row.innerText(), /later/);
    assert.deepEqual(await page.evaluate(() => (window as any).seen), []);
  });

  test("the roadmap says who has what, and asks only where it is time", async () => {
    const [goal, off, next] = on.board().order;
    on.board().order.forEach((id) => standing(id, "todo"));
    const { people } = on.board();
    const under = (id: string) => [...on.board().held.values()].map(({ whole }) => whole).filter((one) => one.roadmap === id && one.stands === "lists");
    const [taken, put] = under(goal!);
    elsewhere(on.board(), { do: "move", id: taken!.id, list: "doing" });
    elsewhere(on.board(), { do: "state", id: put!.id, is: "later" });
    for (const id of [goal!, taken!.id]) elsewhere(on.board(), { do: "assign", id, to: { person_id: people[1]!.id } });
    elsewhere(on.board(), { do: "state", id: off!, is: "later" });
    for (const { id } of under(next!)) elsewhere(on.board(), { do: "state", id, is: "done" });
    const page = await on.open("roadmap");
    const part = (name: string) => page.getByRole("region", { name });
    await part("To settle").waitFor();
    assert.equal(await page.getByRole("button", { name: "Has it ended?" }).count(), 1);
    assert.equal(await part("To settle").getByRole("button", { name: "Has it ended?" }).count(), 1);
    assert.deepEqual([await part("To settle").getByTitle("Drag it to another place").count(), await part("Later").getByTitle("Drag it to another place").count()], [1, 0]);
    const row = part("Now").locator(".roadmap > li").filter({ has: page.locator(`.goal [data-id="${goal}"]`) });
    assert.equal(await row.locator(".goal .face, .short .face").count(), 2);
    const doing = page.getByRole("list", { name: `In progress under ${on.there(goal!).title}` });
    await doing.getByRole("link", { name: `, assigned to ${people[1]!.name.split("@")[0]}` }).waitFor();
    // What is in progress is said once; what is put off is part of what is left.
    await row.getByRole("button", { name: /^Show what is left/ }).click();
    const left = page.getByRole("list", { name: `What else is left under ${on.there(goal!).title}` });
    const ids = await left.locator("[data-id]").evaluateAll((all) => all.map((one) => (one as HTMLElement).dataset.id));
    assert.ok(!ids.includes(taken!.id) && ids.at(-1) === put!.id, ids.join());
    // The keys go through the parts as they stand on the page, to the last.
    const all = await page.locator("[data-part] .goal [data-id]").evaluateAll((all) => all.map((one) => (one as HTMLElement).dataset.id!));
    await page.locator(`.goal [data-id="${all.at(-2)}"]`).click();
    await panel(page).waitFor();
    await page.keyboard.press("j");
    await until(() => page.url().includes(`/roadmap/${all.at(-1)}`), "the one that is put off");
    assert.equal(all.at(-1), off);
    await on.open("home");
    await page.getByRole("region", { name: "Roadmap" }).getByRole("heading", { name: `${on.board().order.length - 1}` }).waitFor();
  });

  test("the lists", async () => {
    const page = await on.open("lists");
    const lists = () => on.board().lists;
    const names = () => lists().map(({ name }) => name).join();
    await page.getByLabel("The name of a new list").fill("Blocked");
    await page.getByRole("button", { name: "Add", exact: true }).click();
    await until(() => names() === "Later,Todo,Doing,Review,Done,Blocked", "the new list");
    await page.getByRole("button", { name: "Move Blocked up" }).click();
    await until(() => names() === "Later,Todo,Doing,Review,Blocked,Done", "the new order");
    await page.getByLabel("The name of the list Review").fill("Check");
    await page.keyboard.press("Tab");
    await until(() => names() === "Later,Todo,Doing,Check,Blocked,Done", "the new name");
    await page.getByRole("button", { name: "Hide Blocked" }).click();
    await until(() => !!lists()[4]!.hidden, "it hidden");
    await page.getByRole("button", { name: "Show Blocked" }).click();
    await until(() => !lists()[4]!.hidden, "it shown");
    await page.getByRole("button", { name: "Take off the board: Check" }).click();
    await dialog(page).getByText("open work items in it stay").waitFor();
    await dialog(page).getByRole("button", { name: "Take it off" }).click();
    await until(() => names() === "Later,Todo,Doing,Blocked,Done", "it off the board");
    await page.getByRole("button", { name: "Bring back Check" }).click();
    await until(() => names() === "Later,Todo,Doing,Blocked,Done,Check", "it back");
  });

  test("the people, where joining and removing each ask once more", async () => {
    const page = await on.open("people", TEAMS.large);
    const board = on.board(TEAMS.large);
    await page.getByLabel("Their name").fill("Robin");
    await page.getByRole("button", { name: "Make a link" }).click();
    const link = await page.getByLabel("The link for Robin").inputValue();
    assert.match(link, /\/app\/join#/);
    await page.getByRole("button", { name: "Withdraw the invitation of Robin" }).click();
    await page.getByLabel("The link for Robin").waitFor({ state: "detached" });
    await page.getByRole("button", { name: /^Yes , it is sam@example.com/ }).click();
    await page.getByRole("button", { name: /^No, somebody new/ }).click();
    await page.getByRole("heading", { name: "These wait for your word" }).waitFor({ state: "detached" });

    await page.getByRole("button", { name: "Remove pat" }).click();
    await dialog(page).getByRole("heading", { name: "Remove pat?" }).waitFor();
    await dialog(page).getByRole("button", { name: "No", exact: true }).click();
    assert.equal(on.server.asked.get("remove"), undefined);
    await page.getByRole("button", { name: "Remove pat" }).click();
    await dialog(page).getByRole("button", { name: "Remove pat" }).click();
    await page.getByText("was removed, and cannot open the board here").waitFor();

    await page.getByRole("button", { name: "The same as… Who Noor Haddad also is" }).click();
    await dialog(page).getByRole("option", { name: "sam@example.com" }).click();
    await dialog(page).getByText("This cannot be undone.").waitFor();
    assert.match(await dialog(page).innerText(), /Everything Noor Haddad did and is assigned to becomes sam@example.com's/);
    assert.equal(board.people.length, 6);
    await dialog(page).getByRole("button", { name: "Yes, one person" }).click();
    await until(() => board.people.length === 5, "the two are one");
  });
});

test("a letter is kept when an answer comes between two listeners of its key press", async () => {
  // WebKit does this by itself now and then. Here the answer waits for the letter: what is read of it is there in the first
  // listener, so whatever waits for it runs before React's own.
  await on.page.addInitScript(() => {
    const real = window.fetch;
    window.fetch = async (...asks) => {
      const answer = await real(...asks);
      if (!String(asks[0]).endsWith("/people")) return answer;
      const said = await answer.json();
      const typed = new Promise((then) => addEventListener("input", () => then(said), { capture: true, once: true }));
      return Object.assign(answer, { json: () => typed });
    };
  });
  const page = await on.open("people", TEAMS.ours);
  await page.getByLabel("Their name").pressSequentially("R");
  await page.getByRole("heading", { name: "In the team" }).locator("xpath=..").locator("li").first().waitFor();
  assert.equal(await page.getByLabel("Their name").inputValue(), "R");
});

test("the owner of a team that moved in is led to the list, confirms it at once but for what is not clear, and says all are here", async () => {
  await on.page.clock.install();
  const page = await on.open("board", TEAMS.large);
  await page.getByText("2 questions about who is who wait for you").waitFor();
  // A computer joins, and nothing on the board is another for it.
  on.server.switches.moving = 1;
  await page.clock.runFor(60_000);
  await page.getByText("4 questions about who is who wait for you").waitFor();
  await page.getByRole("button", { name: "Answer them" }).click();
  const all = page.getByRole("button", { name: "Yes to the 2 that can mean nobody else" });
  await all.waitFor();
  // One that comes now is not on the page, so no yes is to it.
  on.server.switches.moving = 2;
  await all.click();
  const lines = page.locator("section", { hasText: "These wait for your word" }).locator("li");
  await until(async () => (await lines.count()) === 2, "the one that can mean somebody else is left, and the one that came late");
  await page.getByRole("button", { name: "Everyone has arrived" }).click();
  await page.getByRole("heading", { name: "The team is moving here" }).waitFor({ state: "detached" });
  assert.equal(on.server.switches.moving, 0);
  // Whoever does not own the team is asked nothing.
  await on.open("board", TEAMS.ours);
  await page.locator("#main [data-id]").first().waitFor();
  assert.equal(await page.getByText("who is who").count(), 0);
});

test("each question to the owner says what it is about, whoever is called the same, and joining asks once more", async () => {
  const board = on.board(TEAMS.large);
  // Somebody who came by a link, and is called as the one who was there.
  board.people.push({ id: "00000000000000f7", name: "pat" });
  const page = await on.open("people", TEAMS.large);
  const lines = page.locator("section", { hasText: "These wait for your word" }).locator("li");
  await lines.first().waitFor();
  const asked = await lines.evaluateAll((all) => all.map((line) => line.querySelector("span")!.innerText));
  assert.deepEqual(asked, [
    "Some work on the board is from before February 3, 2026 and is signed sam@example.com. Did sam@example.com in the list below do it?",
    "A computer joined the team on March 2, 2026 and calls its user pat. Is that pat (1) in the list below? Somebody else could be meant.",
    "Are pat (2) and pat (1), both in the list below, one person? Somebody else could be meant.",
  ]);
  const team = page.locator("section", { has: page.getByRole("heading", { name: "In the team" }) }).locator("li");
  for (const name of ["pat (1)", "pat (2)"]) assert.equal(await team.filter({ hasText: name }).locator(":scope > span").getByText(name).count(), 1);
  await lines.nth(2).getByRole("button", { name: /^Yes/ }).click();
  await dialog(page).getByText("Everything pat (2) did and is assigned to becomes pat (1)'s. This cannot be undone.").waitFor();
  assert.equal(on.server.asked.get("confirm-list"), undefined);
  await dialog(page).getByRole("button", { name: "Yes, one person" }).click();
  await until(() => board.people.length === 6, "the two are one");
  const names = () => team.locator(":scope > span:not(.space)").allInnerTexts();
  await until(async () => (await names()).filter((name) => /^pat\b/.test(name)).length === 1, "one pat is left");
  assert.ok(!(await names()).some((name) => name.includes("(1)")), "one alone has no number");
});

/** The open work items of a list, in the board's order. */
const inList = (list: string): string[] =>
  [...on.board().held.values()].map(({ whole }) => whole).filter((one) => one.list === list && !one.kind && one.state === "open").sort((a, b) => (a.place < b.place ? -1 : 1)).map(({ id }) => id);

describe("every act with the keyboard alone", () => {
  const inOrder = (list: string) =>
    [...on.board().held.values()].map(({ whole }) => whole).filter((one) => one.list === list && !one.kind && !one.closed).sort((a, b) => (a.place < b.place ? -1 : 1)).map(({ id }) => id);
  const focused = () => on.page.evaluate(() => (document.activeElement as HTMLElement).dataset.id);

  test("an arrow goes on from where the card is by now, whoever moved it", async () => {
    const page = await on.open("board?as=list");
    const [todo, doing] = [inOrder("todo"), inOrder("doing")];
    await card(page, todo[2]!).focus();
    elsewhere(on.board(), { do: "move", id: todo[2]!, list: "doing", place: { after: doing[1]! } });
    // After the names of two lists, the others of the first and two of the second.
    await until(() => card(page, todo[2]!).evaluate((one, at) => one.closest("li")!.dataset.index === at, String(todo.length + 3)), "the move");
    assert.equal(await focused(), todo[2]);
    await page.keyboard.press("ArrowDown");
    await until(async () => (await focused()) !== todo[2], "the arrow");
    assert.equal(await focused(), doing[2]);
  });

  test("a card that is closed gives the focus to the one after it, though others came before it meanwhile", async () => {
    const page = await on.open();
    const todo = inOrder("todo");
    await card(page, todo[1]!).focus();
    for (const id of inOrder("doing").slice(0, 2)) elsewhere(on.board(), { do: "move", id, list: "todo", place: "top" });
    await until(() => card(page, todo[1]!).evaluate((one) => one.closest("li")!.ariaPosInSet === "4"), "two before it");
    await page.keyboard.press("x");
    await page.keyboard.press("1");
    await until(async () => (await focused()) === todo[2], "the focus on the next");
  });

  test("the keys on a card, and the focus goes where the card goes", async () => {
    const page = await on.open();
    await page.locator("#main [data-id]").first().waitFor();
    await page.keyboard.press("ArrowDown");
    const id = (await page.evaluate(() => (document.activeElement as HTMLElement).dataset.id))!;
    const isFocused = () => page.evaluate((id) => (document.activeElement as HTMLElement | null)?.dataset.id === id, id);
    assert.equal(on.there(id).list, "todo");
    await page.keyboard.press("]");
    await until(() => on.there(id).list === "doing", "the next list");
    await until(isFocused, "the focus on the card in its new list");
    await page.keyboard.press("s");
    await page.keyboard.type("rev");
    await page.keyboard.press("Enter");
    await until(() => on.there(id).list === "review", "the list that was picked");
    await until(isFocused, "the focus on the card after the pick");
    await page.keyboard.press("[");
    await until(() => on.there(id).list === "doing", "the list before");
    await page.keyboard.press("i");
    await until(() => on.there(id).assignee === "Kim Ortiz", "it assigned to the reader");
    await page.keyboard.press("a");
    await page.keyboard.type("nobody");
    await page.keyboard.press("Enter");
    await until(() => !on.there(id).assignee, "it assigned to nobody");
    await page.keyboard.press("t");
    await page.keyboard.type("made here");
    await page.keyboard.press("Enter");
    await page.keyboard.press(send);
    await until(() => on.there(id).tags.includes("made here"), "the new tag");
    await page.keyboard.press("p");
    await page.keyboard.type(on.there(on.board().order[0]!).title);
    await page.keyboard.press("Enter");
    await until(() => on.there(id).roadmap === on.board().order[0], "it under a roadmap item");
    await until(isFocused, "the focus on the card still");
    await page.keyboard.press("e");
    await panel(page).getByLabel("Title").waitFor();
    await page.keyboard.type(", said by keys");
    await page.keyboard.press(send);
    await until(() => on.there(id).title.endsWith(", said by keys"), "the title");
    await page.keyboard.press("m");
    await page.keyboard.type("A comment by keys");
    await page.keyboard.press(send);
    await until(() => on.there(id).comments.at(-1)?.text === "A comment by keys", "the comment");
    await page.keyboard.press("Escape");
    await page.keyboard.press("Escape");
    await panel(page).waitFor({ state: "detached" });
    await until(isFocused, "the focus back on the card");
    await page.keyboard.press("x");
    await dialog(page).waitFor();
    await page.keyboard.press("2");
    await until(() => on.there(id).state === "dropped", "it dropped");
    await until(() => page.evaluate(() => !!(document.activeElement as HTMLElement).dataset.id), "the focus on another card");
    await page.keyboard.press("z");
    await until(() => !on.there(id).closed, "it open again");
  });

  test("add, and the roadmap", async () => {
    const page = await on.open();
    await page.locator("#main [data-id]").first().waitFor();
    await page.keyboard.press("c");
    await page.keyboard.type("Written by keys");
    await page.keyboard.press(send);
    await until(() => !!on.some(({ title }) => title === "Written by keys"), "the new one");
    await page.keyboard.press("g");
    await page.keyboard.press("r");
    await page.locator('[data-part="next"]').waitFor();
    const [first, second] = await page.locator('[data-part="next"] .goal [data-id]').evaluateAll((all) => all.map((one) => (one as HTMLElement).dataset.id));
    await tabTo(page, card(page, first!));
    await page.keyboard.press("Alt+ArrowDown");
    await until(() => on.board().order.indexOf(first!) > on.board().order.indexOf(second!), "the new order");
    await until(() => page.evaluate((id) => (document.activeElement as HTMLElement).dataset.id === id, first!), "the focus still on it");
    await page.keyboard.press("Shift+C");
    await page.keyboard.type("Under it by keys");
    await page.keyboard.press(send);
    await until(() => on.some(({ title }) => title === "Under it by keys")?.roadmap === first, "the new one under it");
  });

  test("the lists and the people", async () => {
    const page = await on.open("lists");
    const names = () => on.board().lists.map(({ name }) => name).join();
    const press = async (name: string) => {
      await tabTo(page, page.getByRole("button", { name }));
      await page.keyboard.press("Enter");
    };
    await press("Move Later down");
    await until(() => names() === "Todo,Later,Doing,Review,Done", "the new order");
    await tabTo(page, page.getByLabel("The name of the list Done"));
    await page.keyboard.press("ControlOrMeta+a");
    await page.keyboard.type("Shipped");
    await page.keyboard.press("Enter");
    await until(() => names() === "Todo,Later,Doing,Review,Shipped", "the new name");
    await press("Take off the board: Review");
    await tabTo(page, dialog(page).getByRole("button", { name: "Take it off" }));
    await page.keyboard.press("Enter");
    await until(() => names() === "Todo,Later,Doing,Shipped", "it off the board");
    await page.keyboard.press("g");
    await page.keyboard.press("p");
    await tabTo(page, page.getByLabel("Their name"));
    await page.keyboard.type("Robin");
    await page.keyboard.press("Enter");
    await page.getByLabel("The link for Robin").waitFor();
  });

  test("a key is for the card under the pointer, which stays closed, and a card with the focus comes first", async () => {
    const page = await on.open();
    const there = () => inList("todo");
    const [a, b, c] = there() as [string, string, string];
    const list = (id: string) => on.there(id).list;
    await card(page, b).hover();
    await page.keyboard.press("]");
    await until(() => list(b) === "doing", "it in the next list");
    // The key goes on with the same card, though another one is under the pointer by now.
    await page.keyboard.press("]");
    await until(() => list(b) === "review", "it one list further");
    assert.deepEqual(there().slice(0, 2), [a, c]);
    assert.equal(await panel(page).count(), 0);
    // The pointer has moved, and so means the card that it is over now.
    await card(page, c).hover();
    await page.keyboard.press("ControlOrMeta+k");
    assert.equal(await dialog(page).locator("[data-group]").first().getAttribute("data-group"), `${on.there(c).number} ${on.there(c).title}`);
    await page.keyboard.press("Escape");
    await page.keyboard.press("a");
    await dialog(page).getByText(on.there(c).title).waitFor();
    await page.keyboard.press("Escape");
    await dialog(page).waitFor({ state: "detached" });
    // With the focus on another card, that one it is.
    await card(page, a).focus();
    await page.keyboard.press("]");
    await until(() => list(a) === "doing", "the one with the focus moved");
    assert.equal(list(c), "todo");
  });

  /** The card that is under the pointer, whether or not it was pointed at. */
  const pointed = (page: Page) => page.evaluate(() => [...document.querySelectorAll<HTMLElement>("#main [data-id]")].find((one) => one.contains(document.elementFromPoint(...(window as unknown as { at: [number, number] }).at)))?.dataset.id);
  const follow = (page: Page) => page.evaluate(() => addEventListener("pointermove", ({ clientX, clientY }) => Object.assign(window, { at: [clientX, clientY] }), true));

  test("a key goes on with a card until somebody scrolls, goes to another page or the card is gone", async () => {
    const page = await on.open();
    await follow(page);
    const acts = () => on.server.asked.get("act") ?? 0;
    const [a, b] = inList("todo") as [string, string];
    await card(page, a).hover();
    await page.keyboard.press("i");
    await until(() => acts() === 1, "the first key's act");
    await page.mouse.wheel(0, 400);
    await until(async () => ![a, b, undefined].includes(await pointed(page)), "another card under the pointer");
    await page.waitForTimeout(400);
    const now = (await pointed(page))!;
    await page.keyboard.press("]");
    await until(() => on.there(now).list === "doing", "the one that was scrolled to");
    assert.equal(on.there(a).list, "todo");
    await page.keyboard.press("g");
    await page.keyboard.press("l");
    await page.getByLabel("The name of a new list").waitFor();
    const before = acts();
    await page.keyboard.press("l");
    await page.keyboard.press("i");
    await page.keyboard.press("g");
    await page.keyboard.press("b");
    await page.locator(".lists").waitFor();
    // One that is put off leaves the board, and the next key does not take it up again.
    const [first] = inList("doing") as [string];
    await card(page, first).hover();
    await page.keyboard.press("l");
    await until(() => on.there(first).state === "later", "it put off");
    await card(page, first).waitFor({ state: "detached" });
    await page.keyboard.press("l");
    await page.waitForTimeout(100);
    assert.deepEqual([on.there(first).state, acts()], ["later", before + 1]);
  });

  test("a card that had a key is not meant any more on another page that shows it too", async () => {
    const page = await on.open();
    const a = inList("todo").find((id) => !on.there(id).assignee)!;
    await card(page, a).hover();
    await page.keyboard.press("i");
    await page.keyboard.press("g");
    await page.keyboard.press("h");
    await page.locator(`.home [data-id="${a}"]`).first().waitFor();
    await page.keyboard.press("]");
    await page.waitForTimeout(100);
    assert.equal(on.there(a).list, "todo");
  });

  test("a list that others make shorter puts no other card under a key", async () => {
    const page = await on.open();
    await follow(page);
    const todo = inList("todo");
    await column(page, "todo").locator(".cards").evaluate((cards) => cards.scrollTo(0, cards.scrollHeight));
    await card(page, todo.at(-1)!).waitFor();
    await card(page, todo.at(-5)!).hover();
    for (const id of todo.slice(-4)) elsewhere(on.board(), { do: "move", id, list: "doing" });
    await until(async () => ![todo.at(-5), undefined].includes(await pointed(page)), "another one under the pointer");
    await page.keyboard.press("]");
    await page.waitForTimeout(100);
    assert.equal(on.server.asked.get("act") ?? 0, 0);
  });

  test("a pointer that somebody left means nothing when the card with the focus is taken away", async () => {
    const page = await on.open();
    const [under] = inList("doing") as [string];
    await card(page, under).hover();
    const [first, second] = inList("todo") as [string, string];
    await card(page, first).focus();
    await page.keyboard.press("ArrowDown");
    await until(() => page.evaluate((id) => (document.activeElement as HTMLElement).dataset.id === id, second), "the focus on the second");
    elsewhere(on.board(), { do: "state", id: second, is: "done" });
    await card(page, second).waitFor({ state: "detached" });
    await page.keyboard.press("]");
    await page.waitForTimeout(100);
    assert.equal(on.server.asked.get("act") ?? 0, 0);
  });

  test("a focus that a click left and nobody sees comes after the pointer", async () => {
    const page = await on.open();
    const [a, b] = inList("todo") as [string, string];
    await card(page, a).click();
    await panel(page).getByRole("button", { name: "Hide this panel" }).click();
    await panel(page).waitFor({ state: "detached" });
    await card(page, b).hover();
    await page.keyboard.press("]");
    await until(() => on.there(b).list === "doing", "the one under the pointer");
    assert.equal(on.there(a).list, "todo");
  });

  test("all of a row of the roadmap is that row, and others do not make the page jump", async () => {
    on.board().order.forEach((id) => standing(id, "todo"));
    const page = await on.open("roadmap");
    await page.setViewportSize({ width: 1200, height: 420 });
    const [first, second] = on.board().order as [string, string];
    const row = page.locator(`.goal[data-row="${second}"]`);
    const { width, height } = (await row.boundingBox())!;
    await row.hover({ position: { x: width - 6, y: height / 2 } });
    await page.keyboard.press("a");
    await dialog(page).getByText(on.there(second).title).waitFor();
    await page.keyboard.press("Escape");
    await dialog(page).waitFor({ state: "detached" });
    await card(page, first).focus();
    const scroller = page.locator(".page");
    const at = () => scroller.evaluate((one) => [...document.querySelectorAll("*")].reduce((sum, { scrollTop }) => sum + scrollTop, 0) + (one ? 0 : 0));
    await page.mouse.wheel(0, 2000);
    await until(async () => (await at()) > 0, "the page scrolled");
    await page.waitForTimeout(400);
    const was = await at();
    const order = [...on.board().order];
    elsewhere(on.board(), { do: "order", roadmap: [...order.slice(0, -2), order.at(-1)!, order.at(-2)!] });
    await until(async () => (await page.locator(".roadmap .goal").evaluateAll((all) => all.map((one) => (one as HTMLElement).dataset.row))).indexOf(order.at(-1)) >= 0, "the row");
    await page.waitForTimeout(100);
    assert.equal(await at(), was);
  });

  test("the way down from the search box waits for what the words find", async () => {
    const page = await on.open("search");
    await page.keyboard.type("the");
    await page.locator(".hits [data-id]").nth(2).waitFor();
    await page.getByText("Searching…").waitFor({ state: "detached" });
    await page.keyboard.type(" customer");
    await page.keyboard.press("ArrowDown");
    await until(() => page.evaluate(() => document.activeElement!.matches(".hits a")), "the focus on what was found");
    const { found } = on.board().search("the customer");
    assert.equal(await page.evaluate(() => (document.activeElement as HTMLElement).dataset.id), found[0]!.id);
    assert.equal(await page.locator(".hits a").count(), found.length);
  });

  test("a card that slid under the pointer is not what somebody pointed at, and Enter opens the one that is", async () => {
    const page = await on.open();
    await follow(page);
    const [a, b] = inList("todo") as [string, string];
    await card(page, a).hover();
    elsewhere(on.board(), { do: "move", id: a, list: "doing" });
    await until(async () => (await pointed(page)) === b, "the next one under the pointer");
    const asked = on.server.asked.get("act");
    await page.keyboard.press("]");
    await page.keyboard.press("i");
    await page.waitForTimeout(100);
    assert.equal(on.server.asked.get("act"), asked);
    await card(page, b).hover({ position: { x: 30, y: 30 } });
    await page.keyboard.press("Enter");
    await panel(page).waitFor();
    assert.ok(page.url().includes(`/board/${b}`));
    // What is open has the focus, so a key is for that and not for what the pointer happens to be over.
    const [other] = inList("doing").filter((id) => id !== a) as [string];
    await card(page, other).hover();
    await page.keyboard.press("]");
    await until(() => on.there(b).list === "doing", "the open one moved");
    assert.equal(on.there(other).list, "doing");
  });

  test("a search from the box to a work item and back without the mouse, with every word marked", async () => {
    const page = await on.open("search");
    await page.keyboard.type("customer the");
    const hits = page.locator(".hits [data-id]");
    await hits.nth(2).waitFor();
    await page.getByText("Searching…").waitFor({ state: "detached" });
    const ids = await hits.evaluateAll((all) => all.map((one) => (one as HTMLElement).dataset.id!));
    const has = (id: string) => until(() => page.evaluate((id) => (document.activeElement as HTMLElement).dataset.id === id, id), `the focus on ${id}`);
    for (const id of ids) {
      const said = ((await card(page, id).locator(".title, .excerpt").allTextContents()).join(" ").toLowerCase().match(/customer|the/g) ?? []).length;
      assert.equal(await card(page, id).locator("mark").evaluateAll((all) => all.flatMap((mark) => mark.textContent!.toLowerCase().match(/customer|the/g) ?? []).length), said);
      assert.ok(said > 0);
    }
    await page.keyboard.press("ArrowDown");
    await has(ids[0]!);
    await page.keyboard.press("j");
    await has(ids[1]!);
    await page.keyboard.press("k");
    await page.keyboard.press("ArrowUp");
    await until(() => page.getByRole("searchbox").evaluate((box) => box === document.activeElement), "the box again");
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("ArrowDown");
    await has(ids[1]!);
    await page.keyboard.press("Enter");
    await panel(page).waitFor();
    assert.ok(page.url().includes(`/search/${ids[1]}`));
    await page.keyboard.press("Escape");
    await has(ids[1]!);
    // The menu marks them too.
    await page.keyboard.press("/");
    await page.keyboard.type("customer the");
    await until(async () => {
      const said = (await dialog(page).locator(".name mark, .excerpt mark").allTextContents()).map((word) => word.toLowerCase());
      return said.includes("customer") && said.includes("the");
    }, "both words marked in the menu");
  });

  test("the roadmap from row to row, and a row that was moved says which it is and where", async () => {
    on.board().order.forEach((id) => standing(id, "todo"));
    const page = await on.open("roadmap");
    const before = [...on.board().order];
    await card(page, before[0]!).waitFor();
    const has = (id: string) => until(() => page.evaluate((id) => (document.activeElement as HTMLElement).dataset.id === id, id), `the focus on ${id}`);
    await page.keyboard.press("ArrowDown");
    await has(before[0]!);
    await page.keyboard.press("ArrowDown");
    await has(before[1]!);
    await page.keyboard.press("k");
    await has(before[0]!);
    await page.keyboard.press("Alt+ArrowDown");
    const [first, open] = [on.there(before[0]!), before.filter((id) => on.there(id).stands !== "later").length];
    await told().getByText(`${first.number} "${first.title}" is 2 of ${open} under Next on the roadmap`).waitFor();
    await has(first.id);
    await page.keyboard.press("z");
    await told().getByText(`Put back: ${first.number} "${first.title}" is 1 of ${open} under Next on the roadmap`).waitFor();
    assert.ok((await told().textContent())!.includes(first.title));
    await until(() => on.board().order.join() === before.join(), "the order as it was");
  });

  test("the command menu does what the keys do, and the page of keys names them", async () => {
    const page = await on.open();
    const item = on.some(({ list }) => list === "todo");
    await card(page, item.id).focus();
    await page.keyboard.press("ControlOrMeta+k");
    await page.keyboard.type("take my name");
    await dialog(page).getByText("Nothing has these words.").waitFor();
    await page.keyboard.press("ControlOrMeta+a");
    await page.keyboard.type("move on to");
    await page.keyboard.press("Enter");
    await until(() => on.there(item.id).list === "doing", "the move by the menu");
    await page.keyboard.press("?");
    await dialog(page).getByRole("heading", { name: "The keys" }).waitFor();
    assert.ok((await dialog(page).locator("dl > div").count()) > 25);
    await page.keyboard.press("Escape");
    await dialog(page).waitFor({ state: "detached" });
  });
});

describe("when an act does not go well", () => {
  const refusal: Refusal = {
    code: "invalid_input", message: "This has the shape of a credential, so the board does not take it.", retryable: false,
    details: { reason: "secret_shaped" },
  };

  test("a refused move is taken back, and its reason stays until it is read", async () => {
    const page = await on.open();
    const { id } = on.some(({ list }) => list === "todo");
    on.server.switches.slow = 300;
    on.server.switches.refuse = refusal;
    await card(page, id).focus();
    await page.keyboard.press("]");
    await column(page, "doing").locator(`[data-id="${id}"]`).waitFor();
    await column(page, "todo").locator(`[data-id="${id}"]`).waitFor();
    await told().getByText("This was not done.").waitFor();
    assert.match(await told().locator("[role=alert]").innerText(), /shape of a credential/);
    assert.equal(on.there(id).list, "todo");
    await told().getByRole("button", { name: "I have read this" }).click();
    await told().getByText("This was not done.").waitFor({ state: "detached" });
  });

  test("several are added under a roadmap item by key, and what is left in between goes on", async () => {
    const page = await on.open("roadmap");
    const goal = on.board().order[1]!;
    await on.open(`roadmap/${goal}`);
    await panel(page).getByRole("button", { name: "Add a work item under it" }).click();
    assert.equal(await dialog(page).getByRole("switch", { name: "Add another after it" }).isChecked(), true);
    await page.keyboard.press("Escape");
    await on.open("roadmap");
    await card(page, goal).focus();
    await page.keyboard.press("Shift+C");
    const form = dialog(page);
    const title = form.getByRole("textbox", { name: "Title" });
    const isAt = (what: string) => until(() => title.evaluate((box) => box === document.activeElement && (box as HTMLTextAreaElement).value === ""), what);
    const titles = () => [...on.board().held.values()].filter(({ whole }) => whole.roadmap === goal && /^Page /.test(whole.title)).map(({ whole }) => whole.title).sort();
    await page.keyboard.type("Page one");
    await page.keyboard.press("ControlOrMeta+Enter");
    await isAt("the cursor in an empty title");
    await choose(page, "List", "Doing");
    await title.focus();
    await page.keyboard.type("Page two");
    await page.keyboard.press("Tab");
    await page.keyboard.type("With words of its own");
    await page.keyboard.press("ControlOrMeta+Enter");
    await isAt("the cursor in the title again");
    await form.getByText("Added “Page two”, 2 so far.").waitFor();
    assert.equal(await form.getByRole("textbox", { name: "Description" }).inputValue(), "");
    await until(() => titles().join() === "Page one,Page two", "both at the server");
    assert.equal(on.some(({ title }) => title === "Page two").list, "doing");
    // Left by mistake, with something typed.
    await page.keyboard.type("Page three");
    await page.keyboard.press("Escape");
    await form.waitFor({ state: "detached" });
    await page.keyboard.press("c");
    await form.getByText("Added “Page two”, 2 so far.").waitFor();
    assert.equal(await title.inputValue(), "Page three");
    assert.match(await chip(page, "Under the roadmap item").innerText(), new RegExp(`\\b${on.there(goal).number} `));
    assert.match(await chip(page, "List").innerText(), /Doing/);
    // Another roadmap item is not that row, and what was typed is still there.
    await page.keyboard.press("Escape");
    await card(page, on.board().order[2]!).focus();
    await page.keyboard.press("Shift+C");
    await form.getByText("What you write is kept until you add it.").waitFor();
    assert.equal(await title.inputValue(), "Page three");
    await choose(page, "Under the roadmap item", on.there(goal).title);
    // The last one closes it, and nothing of the row is left for the next time.
    await form.getByRole("switch", { name: "Add another after it" }).press("Space");
    await page.keyboard.press("ControlOrMeta+Enter");
    await form.waitFor({ state: "detached" });
    await until(() => titles().length === 3, "the third at the server");
    await page.keyboard.press("c");
    await form.getByText("What you write is kept until you add it.").or(form.getByText("A roadmap item is a goal")).waitFor();
    assert.equal(await form.getByRole("switch", { name: "Add another after it" }).isChecked(), false);
  });

  test("what a new one was opened with is kept with its text", async () => {
    const page = await on.open();
    const title = dialog(page).getByRole("textbox", { name: "Title" });
    await page.getByRole("button", { name: "Add a work item to Review" }).click();
    await title.fill("Begun in Review");
    await page.keyboard.press("Escape");
    await card(page, on.some(({ list }) => list === "todo").id).focus();
    await page.keyboard.press("c");
    assert.equal(await title.inputValue(), "Begun in Review");
    assert.match(await chip(page, "List").innerText(), /Review/);
    await title.fill("");
    await page.keyboard.press("Escape");
    await page.keyboard.press("c");
    assert.match(await chip(page, "List").innerText(), /Todo/);
  });

  test("a row of new ones that is left with something written goes on with its switch and its count, and counts what is on the board", async () => {
    const page = await on.open("roadmap");
    const goal = on.board().order[1]!;
    const form = dialog(page);
    const title = form.getByRole("textbox", { name: "Title" });
    const more = form.getByRole("switch", { name: "Add another after it" });
    const gone = () => form.waitFor({ state: "detached" });
    const under = () => chip(page, "Under the roadmap item").innerText();
    const add = async (text: string) => {
      await title.fill(text);
      await title.press("ControlOrMeta+Enter");
    };
    // Left before the first one was added.
    await card(page, goal).focus();
    await page.keyboard.press("Shift+C");
    await title.fill("Row one");
    await page.keyboard.press("Escape");
    await page.keyboard.press("c");
    assert.equal(await more.isChecked(), true);
    await add("Row one");
    await form.getByText("Added “Row one”.").waitFor();
    // Refused after the composer was left, and taken back after it was.
    Object.assign(on.server.switches, { slow: 400, refuse: refusal });
    await add("Row two");
    await title.fill("Row t");
    await page.keyboard.press("Escape");
    await gone();
    await page.locator(".told .refused").waitFor();
    await page.keyboard.press("c");
    await form.getByText("Added “Row one”.").waitFor();
    on.server.switches.slow = 0;
    await add("Row two");
    await form.getByText("Added “Row two”, 2 so far.").waitFor();
    await title.fill("Row t");
    await page.keyboard.press("Escape");
    await gone();
    await page.keyboard.press("z");
    await until(() => ![...on.board().held.values()].some(({ whole }) => whole.title === "Row two" && whole.state === "open"), "the second taken back");
    await page.keyboard.press("c");
    await form.getByText("Added “Row one”.").waitFor();
    // The page loaded anew has it too.
    await page.keyboard.press("Escape");
    await gone();
    await page.reload();
    await page.locator(".now-next").waitFor();
    await page.keyboard.press("c");
    await form.getByText("Added “Row one”.").waitFor();
    assert.match(await under(), new RegExp(`\\b${on.there(goal).number} `));
    assert.equal(await more.isChecked(), true);
    // Enter turns the switch, and adds nothing.
    await title.fill("Row three");
    await more.press("Enter");
    assert.deepEqual([await more.isChecked(), await title.inputValue()], [false, "Row three"]);
  });

  test("a row that is left with nothing written is over, and the next new one begins as the first did", async () => {
    const page = await on.open();
    const form = dialog(page);
    const title = form.getByRole("textbox", { name: "Title" });
    const more = form.getByRole("switch", { name: "Add another after it" });
    const begins = async () => {
      await page.keyboard.press("c");
      await form.getByText("What you write is kept until you add it.").waitFor();
      return [await more.isChecked(), await title.inputValue(), await chip(page, "List").innerText(), await chip(page, "Assigned to").innerText()];
    };
    const first = await begins();
    assert.equal(first[0], false);
    await choose(page, "List", "Review");
    await choose(page, "Assigned to", "Noor");
    await more.check();
    for (const name of ["Row one", "Row two"]) {
      await title.fill(name);
      await title.press("ControlOrMeta+Enter");
    }
    await form.getByText("Added “Row two”, 2 so far.").waitFor();
    // Spaces are nothing written.
    await title.fill("  ");
    await page.keyboard.press("Escape");
    await form.waitFor({ state: "detached" });
    assert.deepEqual(await begins(), first);
    await page.keyboard.press("Escape");
    await page.reload();
    await page.locator("#main [data-id]").first().waitFor();
    assert.deepEqual(await begins(), first);
  });

  test("a row that a list's own button began goes on from that button", async () => {
    const page = await on.open();
    const form = dialog(page);
    const open = page.getByRole("button", { name: "Add a work item to Review" });
    await open.click();
    await form.getByRole("switch", { name: "Add another after it" }).check();
    await form.getByRole("textbox", { name: "Title" }).fill("In Review");
    // From anywhere in it, a word that nobody can type in among them.
    await form.locator("footer [role=status]").click();
    await page.keyboard.press("ControlOrMeta+Enter");
    await form.getByText("Added “In Review”.").waitFor();
    await form.getByRole("textbox", { name: "Title" }).fill("The next one");
    await page.keyboard.press("Escape");
    await open.click();
    await form.getByText("Added “In Review”.").waitFor();
    await page.keyboard.press("Escape");
    await page.getByRole("button", { name: "Add a work item to Doing" }).click();
    await form.getByText("What you write is kept until you add it.").waitFor();
    assert.match(await chip(page, "List").innerText(), /Doing/);
  });

  test("what was written on a new one is not lost when that is refused and sent again", async () => {
    const page = await on.open();
    const form = dialog(page);
    Object.assign(on.server.switches, { slow: 1500, refuse: refusal });
    await page.keyboard.press("c");
    await form.getByRole("textbox", { name: "Title" }).fill("Brand new");
    await page.keyboard.press("ControlOrMeta+Enter");
    await page.locator(".told").getByRole("button", { name: "Open it" }).click();
    await panel(page).getByRole("textbox", { name: /comment/i }).fill("Nowhere else");
    await page.locator(".told .refused").getByText("Nowhere else").waitFor();
    on.server.switches.slow = 0;
    await page.getByRole("button", { name: "New work item" }).click();
    await form.getByRole("alert").getByText("This was written on it since.").waitFor();
    await form.getByRole("textbox", { name: "Title" }).press("ControlOrMeta+Enter");
    await page.locator(".told .refused").getByText("Nowhere else").waitFor();
    // Put away by key, the cursor is where one writes.
    await page.keyboard.press("c");
    await form.getByRole("button", { name: "I have read this" }).press("Enter");
    await until(() => form.getByRole("textbox", { name: "Title" }).evaluate((box) => box === document.activeElement), "the cursor in the title");
  });

  test("one that is refused while the composer is open says so there, and no text of it or of the next one is lost", async () => {
    const page = await on.open();
    const form = dialog(page);
    const title = form.getByRole("textbox", { name: "Title" });
    const description = form.getByRole("textbox", { name: "Description" });
    await page.getByRole("button", { name: "New work item" }).click();
    await form.getByRole("switch", { name: "Add another after it" }).check();
    on.server.switches.refuse = refusal;
    await title.fill("Refused");
    await description.fill("And its words");
    await choose(page, "List", "Review");
    await title.press("ControlOrMeta+Enter");
    await form.getByRole("alert").getByText("“Refused” was not added.").waitFor();
    assert.deepEqual([await title.inputValue(), await description.inputValue()], ["Refused", "And its words"]);
    assert.match(await chip(page, "List").innerText(), /Review/);
    assert.equal(await form.getByText(/^Added/).count(), 0);
    assert.equal(await page.locator(".told .refused").count(), 0, "it is told of once");
    // Again, and this time the next one is being written when the answer comes: its description alone, so far.
    Object.assign(on.server.switches, { slow: 600, refuse: refusal });
    await title.press("ControlOrMeta+Enter");
    assert.equal(await form.getByRole("alert").count(), 0, "what was sent again is not refused yet");
    await description.fill("Of the next one");
    await form.getByRole("alert").getByText("And its words").waitFor();
    assert.deepEqual([await title.inputValue(), await description.inputValue()], ["", "Of the next one"]);
    // It is still there when the composer is left.
    await page.keyboard.press("Escape");
    await page.locator(".told .refused").getByText("And its words").waitFor();
  });

  test("a card that was placed says its place among those that are shown, and in all where a filter hides others", async () => {
    const todo = [...on.board().held.values()].map(({ whole }) => whole).filter((one) => one.list === "todo" && !one.kind && one.state === "open").sort((a, b) => (a.place < b.place ? -1 : 1));
    const tag = todo[0]!.tags[0] ?? "web";
    const shown = todo.filter(({ tags }) => tags.includes(tag));
    const [first, second] = [shown[0]!, shown[1]!];
    const page = await on.open(`board?tag=${tag}`);
    await card(page, first.id).focus();
    await page.keyboard.press("Alt+ArrowDown");
    const all = todo.filter(({ id }) => id !== first.id).findIndex(({ id }) => id === second.id) + 2;
    await told().getByText(`${first.number} is 2 of the ${shown.length} shown in Todo, and ${all} of ${todo.length} in all`).waitFor();
    // Into another list, where somebody put it before the first that is shown.
    // The page says it a moment before the cards change places.
    await until(async () => (await column(page, "todo").locator("[data-id]").first().getAttribute("data-id")) === second.id, "the second card first");
    const doing = [...on.board().held.values()].map(({ whole }) => whole).filter((one) => one.list === "doing" && !one.kind && one.state === "open").sort((a, b) => (a.place < b.place ? -1 : 1));
    const there = doing.filter(({ tags }) => tags.includes(tag));
    await drag(page, card(page, second.id), card(page, there[0]!.id), "above");
    await told().getByText(`${second.number} moved to Doing, where it is 1 of the ${there.length + 1} shown and ${doing.indexOf(there[0]!) + 1} of ${doing.length + 1} in all`).waitFor();
  });

  test("what ended is not counted among the open ones that are shown", async () => {
    const todo = [...on.board().held.values()].map(({ whole }) => whole).filter((one) => one.list === "todo" && !one.kind && one.state === "open").sort((a, b) => (a.place < b.place ? -1 : 1));
    for (const { id } of todo.slice(-2)) elsewhere(on.board(), { do: "state", id, is: "done" });
    const page = await on.open("board?state=all");
    await card(page, todo[0]!.id).focus();
    await page.keyboard.press("Alt+ArrowDown");
    await told().getByText(`${todo[0]!.number} is 2 of ${todo.length - 2} in Todo`, { exact: true }).waitFor();
  });

  test("a refusal that comes to another page says which work item it was, and opens it", async () => {
    const page = await on.open();
    const item = on.some(({ list }) => list === "todo");
    on.server.switches.slow = 500;
    on.server.switches.refuse = refusal;
    await card(page, item.id).focus();
    await page.keyboard.press("]");
    await page.keyboard.press("g");
    await page.keyboard.press("r");
    await page.locator(".now-next").waitFor();
    const alert = page.locator(".told .refused");
    await alert.getByText(item.title).waitFor();
    await alert.getByText("in Todo").waitFor();
    await alert.getByRole("button", { name: "Open it" }).click();
    await panel(page).getByRole("heading", { name: item.title }).waitFor();
  });

  test("a card in a list that the board has no more says so, by key and by drag, and goes to another list", async () => {
    const page = await on.open();
    await page.setViewportSize({ width: 2000, height: 900 });
    const past = page.locator(".column[data-past]");
    const id = (await past.locator("[data-id]").getAttribute("data-id"))!;
    const { list } = on.there(id);
    // A second one, so that there is a place to ask for.
    const { id: other } = on.some((item) => item.list === "todo");
    on.board().held.get(other)!.whole.list = list;
    await page.reload();
    await until(async () => (await past.locator("[data-id]").count()) === 2, "both");
    const why = "The board has no list Ideas any more.";
    await card(page, id).focus();
    await page.keyboard.press("Alt+ArrowDown");
    await page.keyboard.press("Alt+ArrowUp");
    await told().getByText(why).waitFor();
    await drag(page, card(page, id), card(page, other), "below");
    await told().getByText(`${why} Move this to another list, or bring that one back.`).waitFor();
    // Nothing goes there, and it is said before the card is let go.
    const todo = on.some((item) => item.list === "todo").id;
    await drag(page, card(page, todo), past, false);
    assert.equal(await page.locator(".ghost .why").innerText(), why);
    await page.mouse.up();
    assert.equal(on.there(todo).list, "todo");
    assert.equal(on.server.asked.get("act") ?? 0, 0);
    await drag(page, card(page, id), card(page, todo), "above");
    await until(() => on.there(id).list === "todo", "a list that the board has");
    await card(page, other).focus();
    await page.keyboard.press("s");
    await page.keyboard.type("rev");
    await page.keyboard.press("Enter");
    await until(() => on.there(other).list === "review", "the list that was picked");
  });

  test("an undo says which work item it touched and where that is, on whatever page", async () => {
    const page = await on.open();
    const item = on.some(({ list }) => list === "todo");
    await card(page, item.id).focus();
    await page.keyboard.press("]");
    await until(() => on.there(item.id).list === "doing", "the move");
    await page.keyboard.press("g");
    await page.keyboard.press("r");
    await page.locator(".now-next").waitFor();
    await page.keyboard.press("z");
    await until(() => on.there(item.id).list === "todo", "the undo");
    const said = told().getByRole("status");
    await until(async () => /^Put back: /.test(await said.innerText()), "a word of it");
    assert.match((await said.innerText()).replace(/\s+/g, " "), new RegExp(`Put back: ${item.number} moved to Todo ?${item.title.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")} in Todo`));
    await said.getByRole("button", { name: "Open it" }).click();
    await panel(page).getByRole("heading", { name: item.title }).waitFor();
  });

  test("an undo of a text that was not on its way yet is told of too", async () => {
    const { id, number } = on.some(({ list }) => list === "todo");
    const page = await on.open(`board/${id}`);
    on.server.switches.slow = 1500;
    for (const text of ["First words", "Second words"]) {
      await (await edit(page, "")).fill(text);
      await page.keyboard.press("Escape");
    }
    await page.keyboard.press("g");
    await page.keyboard.press("r");
    await page.locator(".now-next").waitFor();
    await page.keyboard.press("z");
    await told().getByRole("status").getByText(`Put back: ${number} edited`).waitFor();
    assert.equal(await told().getByRole("button", { name: /^Undo/ }).count(), 0);
    await until(() => on.there(id).description === "First words", "the first text alone");
  });

  test("a refusal stays on the page it was told on, and offers nothing that does not help", async () => {
    const page = await on.open();
    const { id } = on.some(({ list }) => list === "todo");
    const isTold = () => told().getByText("This was not done.").count();
    on.server.switches.refuse = refusal;
    await card(page, id).focus();
    await page.keyboard.press("]");
    await told().getByText("This was not done.").waitFor();
    // The card is where it was, and nothing waits on the work item.
    assert.equal(await told().getByRole("button", { name: "Open it" }).count(), 0);
    // A work item beside the board is no other page.
    await card(page, id).click();
    await panel(page).waitFor();
    assert.equal(await isTold(), 1);
    await page.keyboard.press("g");
    await page.keyboard.press("s");
    await page.getByRole("searchbox").waitFor();
    await until(async () => (await isTold()) === 0, "the search page with nothing of it");
  });

  test("a refused comment is found again where it was written, and a text that is nowhere else goes with the person", async () => {
    const [item, other] = [...on.board().held.values()].map(({ whole }) => whole).filter((one) => !one.kind && !one.closed && one.list === "todo");
    const page = await on.open(`board/${item!.id}`);
    const box = panel(page).getByPlaceholder("Comment");
    on.server.switches.slow = 300;
    on.server.switches.refuse = refusal;
    await box.fill("Kept in its box");
    await box.press(send);
    await card(page, other!.id).click();
    await told().getByText("Your comment is back in its box.").waitFor();
    await told().getByRole("button", { name: "Open it" }).click();
    await until(async () => (await box.inputValue()) === "Kept in its box", "the comment in its box");
    on.server.switches.refuse = refusal;
    await box.press(send);
    await box.fill("Another");
    await told().locator("pre").waitFor();
    await page.locator(".side").getByRole("link", { name: "Lists" }).click();
    await page.getByRole("heading", { name: "Lists" }).first().waitFor();
    assert.equal(await told().locator("pre").innerText(), "Kept in its box");
    assert.equal(await told().getByText("This was not done.").count(), 1);
    await told().getByRole("button", { name: "I have read this" }).click();
  });

  test("a refused text goes back to where it was written", async () => {
    const item = on.some(() => true);
    const page = await on.open(`board/${item.id}`);
    const box = panel(page).getByPlaceholder("Comment");
    on.server.switches.refuse = refusal;
    await box.fill("A long thought");
    await box.press(send);
    await told().getByText("Your comment is back in its box.").waitFor();
    assert.equal(await box.inputValue(), "A long thought");
    on.server.switches.refuse = refusal;
    const description = await edit(page, "A long description");
    await page.keyboard.press("Escape");
    await told().getByText("Your text is still in its box on the work item.").waitFor();
    await panel(page).getByRole("alert").filter({ hasText: `This is not on the board. ${refusal.message} It is kept once you have changed it.` }).waitFor();
    assert.equal(await description.inputValue(), "A long description");
    const acts = on.server.asked.get("act");
    await description.focus();
    await page.keyboard.press("Escape");
    await page.waitForTimeout(100);
    assert.equal(on.server.asked.get("act"), acts, "the same text is not sent again");
    await description.fill("Another description");
    await page.keyboard.press("Escape");
    await until(() => on.there(item.id).description === "Another description", "the changed one");
    await box.fill("");
  });

  test("two texts are both shown, and either can be taken", async () => {
    const item = on.some(({ list }) => list === "todo");
    const page = await on.open(`board/${item.id}`);
    const write = async (mine: string, theirs: string) => {
      await edit(page, mine);
      const was = on.there(item.id).description ?? "";
      elsewhere(on.board(), { do: "edit", id: item.id, description: { was, is: theirs } });
      await panel(page).getByText("Somebody has changed the description while you write. When you leave it, you see both and choose.").waitFor();
      assert.equal(await dialog(page).count(), 0, "not while it is being written");
      await page.keyboard.press("Escape");
      await dialog(page).getByRole("heading", { name: `Two texts for work item ${item.number}` }).waitFor();
      await until(async () => (await dialog(page).locator("[data-theirs]").innerText()) === theirs, "their text");
      assert.equal(await dialog(page).locator("[data-mine]").inputValue(), mine);
      assert.match(await dialog(page).innerText(), /sam@example.com changed it while you wrote/);
      assert.equal(on.there(item.id).description, theirs);
    };
    await write("Mine", "Theirs");
    await page.keyboard.press("Escape");
    assert.equal(await dialog(page).count(), 1, "one key does not throw a text away");
    await dialog(page).locator("[data-mine]").fill("Mine and theirs");
    await dialog(page).getByRole("button", { name: "Use mine" }).click();
    await until(() => on.there(item.id).description === "Mine and theirs", "the text of both");
    await write("Mine again", "Theirs again");
    await dialog(page).getByRole("button", { name: "Keep what is on the board" }).click();
    await panel(page).getByText("Theirs again").waitFor();
    assert.equal(on.there(item.id).description, "Theirs again");
  });

  test("with no server the page says so, keeps what was done, and sends it once the server is back", async () => {
    const page = await on.open();
    const { id } = on.some(({ list }) => list === "todo");
    await card(page, id).focus();
    on.server.switches.down = true;
    for (const board of on.server.boards.values()) board.wake();
    await page.keyboard.press("]");
    await page.getByText("The server does not answer.").waitFor();
    await page.getByText("One change of yours waits to be sent.").waitFor();
    await column(page, "doing").locator(`[data-id="${id}"]`).waitFor();
    on.server.switches.down = false;
    await until(() => on.there(id).list === "doing", "the move at the server");
    await page.locator(".state-bar").waitFor({ state: "detached" });
  });

  test("who is signed out is told, and can sign in", async () => {
    const page = await on.open();
    on.server.switches.signedOut = true;
    for (const board of on.server.boards.values()) board.wake();
    await page.getByRole("heading", { name: "You are signed out here" }).waitFor();
    assert.equal(await page.getByRole("link", { name: "Sign in" }).getAttribute("href"), `/app/sign-in?back=${encodeURIComponent(new URL(page.url()).pathname)}`);
    await page.reload();
    await page.getByRole("heading", { name: "You are signed out here" }).waitFor();
  });
});

describe("what somebody else does, or this person did a moment ago, is not lost", () => {
  const refusal: Refusal = { code: "invalid_input", message: "This has the shape of a credential.", retryable: false };

  test("letters typed in a filter are letters, with a work item open", async () => {
    const item = on.some(({ title }) => title.includes("invoice"));
    const page = await on.open(`board/${item.id}`);
    await panel(page).waitFor();
    const acts = on.server.asked.get("act") ?? 0;
    await page.getByRole("button", { name: "Filter", exact: true }).click();
    await page.keyboard.type("invoice", { delay: 30 });
    await page.keyboard.press("Enter");
    await page.getByLabel("Words in the title").click();
    await page.keyboard.press("End");
    await page.keyboard.type(" x", { delay: 30 });
    assert.equal(await page.getByLabel("Words in the title").inputValue(), "invoice x");
    assert.equal(on.server.asked.get("act") ?? 0, acts);
    assert.equal(await panel(page).count(), 1);
  });

  test("a draft that waited is held against the text it was begun on", async () => {
    const item = on.some(({ list }) => list === "todo");
    const page = await on.open(`board/${item.id}`);
    await edit(page, "Mine");
    on.server.switches.signedOut = true;
    for (const board of on.server.boards.values()) board.wake();
    await page.getByRole("heading", { name: "You are signed out here" }).waitFor();
    elsewhere(on.board(), { do: "edit", id: item.id, description: { was: item.description ?? "", is: "Theirs" } });
    on.server.switches.signedOut = false;
    await page.evaluate(() => dispatchEvent(new Event("focus")));
    await panel(page).getByText("Somebody has changed the description while you write. When you leave it, you see both and choose.").waitFor();
    assert.equal(await panel(page).getByRole("textbox", { name: "Description" }).inputValue(), "Mine");
    await panel(page).getByRole("textbox", { name: "Description" }).focus();
    await page.keyboard.press("Escape");
    await dialog(page).getByRole("heading", { name: /^Two texts/ }).waitFor();
    assert.equal(on.there(item.id).description, "Theirs");
    for (let nth = 0; nth < 4; nth++) await page.keyboard.press("Escape");
    assert.equal(await dialog(page).count(), 1, "no number of keys throws a text away");
    // A second one, while this one is being written.
    await dialog(page).locator("[data-mine]").fill("Both");
    await page.evaluate(() => 0);
    assert.equal(await dialog(page).locator("[data-mine]").inputValue(), "Both");
    await dialog(page).getByRole("button", { name: "Use mine" }).click();
    await until(() => on.there(item.id).description === "Both", "both");
  });

  test("a second conflict leaves alone what is written in the first", async () => {
    const items = [on.some(({ list }) => list === "todo"), on.some(({ list }) => list === "doing")];
    const page = await on.open(`board/${items[0]!.id}`);
    on.server.switches.slow = 500;
    for (const item of items) {
      await card(page, item.id).click();
      await panel(page).getByRole("heading", { name: item.title }).waitFor();
      const title = await edit(page, `Mine ${item.number}`, "Title");
      elsewhere(on.board(), { do: "edit", id: item.id, title: { was: item.title, is: `Theirs ${item.number}` } });
      await title.press("Escape");
    }
    await dialog(page).locator("[data-mine]").fill("Written here");
    await page.waitForTimeout(800);
    assert.equal(await dialog(page).locator("[data-mine]").inputValue(), "Written here");
    await dialog(page).getByRole("button", { name: "Use mine" }).click();
    await dialog(page).getByRole("heading", { name: `Two texts for work item ${items[1]!.number}` }).waitFor();
    await dialog(page).getByRole("button", { name: "Keep what is on the board" }).click();
    await until(() => on.there(items[0]!.id).title === "Written here", "the first");
  });

  test("a refused comment is shown when the next one is begun already", async () => {
    const page = await on.open(`board/${on.some(() => true).id}`);
    const box = panel(page).getByPlaceholder("Comment");
    on.server.switches.slow = 300;
    on.server.switches.refuse = refusal;
    await box.fill("The first");
    await box.press(send);
    await box.fill("The second");
    await told().getByText("This is what you wrote.").waitFor();
    assert.equal(await told().locator("pre").innerText(), "The first");
    assert.equal(await box.inputValue(), "The second");
    await box.fill("");
    await told().getByRole("button", { name: "I have read this" }).click();
  });

  test("what waits to be sent is sent, and told of, with another team on the page", async () => {
    const { id } = on.some(() => true);
    const page = await on.open(`board/${id}`);
    const asks: string[] = [];
    page.on("dialog", (dialog) => (asks.push(dialog.type()), void dialog.accept()));
    on.server.switches.slow = 400;
    on.server.switches.refuse = refusal;
    await panel(page).getByPlaceholder("Comment").fill("For harbour");
    await page.keyboard.press(send);
    await page.locator(".side .team").click();
    await dialog(page).getByRole("option", { name: "lantern" }).click();
    await told().getByText("This was not done in harbour.").waitFor();
    // Leaving the page would lose it, so the browser asks.
    await page.reload();
    assert.deepEqual(asks, ["beforeunload"]);
  });

  test("who is signed out keeps what they write, and goes on with it once they are signed in", async () => {
    const [item, other] = [on.some(({ list }) => list === "todo"), on.some(({ list }) => list === "doing")];
    const page = await on.open(`board/${other.id}`);
    await panel(page).getByPlaceholder("Comment").fill("Not sent");
    await card(page, item.id).click();
    await panel(page).getByRole("heading", { name: item.title }).waitFor();
    await page.getByRole("button", { name: "New work item" }).click();
    await dialog(page).getByLabel("Title").fill("A new one");
    await chip(page, "Tags").click();
    for (const tag of ["web", "mail"]) {
      await page.keyboard.type(tag);
      await page.keyboard.press("Enter");
    }
    await page.keyboard.press(send);
    await choose(page, "Assigned to", "Noor Haddad");
    await page.keyboard.press("Escape");
    await edit(page, "Half a thought");
    on.server.switches.signedOut = true;
    for (const board of on.server.boards.values()) board.wake();
    await page.getByRole("heading", { name: "You are signed out here" }).waitFor();
    assert.deepEqual((await page.locator(".kept pre").allInnerTexts()).toSorted(), ["A new one", "Half a thought", "Not sent"]);
    assert.equal(await page.getByRole("link", { name: "Sign in in a new tab" }).getAttribute("target"), "_blank");
    // Still signed out: nothing changes.
    await page.evaluate(() => dispatchEvent(new Event("focus")));
    await page.waitForTimeout(100);
    assert.equal(await page.locator(".kept pre").count(), 3);
    on.server.switches.signedOut = false;
    await page.evaluate(() => dispatchEvent(new Event("focus")));
    await panel(page).waitFor();
    const description = panel(page).getByRole("textbox", { name: "Description" });
    assert.equal(await description.inputValue(), "Half a thought");
    await description.focus();
    await page.keyboard.press("Escape");
    await until(() => on.there(item.id).description === "Half a thought", "the description");
    await page.getByRole("button", { name: "New work item" }).click();
    assert.equal(await dialog(page).getByLabel("Title").inputValue(), "A new one");
    assert.match(await chip(page, "Tags").innerText(), /web\s*mail/);
    assert.match(await chip(page, "Assigned to").innerText(), /Noor Haddad/);
    await dialog(page).getByRole("button", { name: "Add the work item" }).click();
    await until(() => [...on.board().held.values()].some(({ whole }) => whole.title === "A new one" && whole.assignee === "Noor Haddad"), "the new one");
    await card(page, other.id).click();
    await until(async () => (await panel(page).getByPlaceholder("Comment").inputValue()) === "Not sent", "the comment");
  });

  test("who is signed out while a comment is on its way has it back in its box", async () => {
    const page = await on.open(`board/${on.some(() => true).id}`);
    await panel(page).getByPlaceholder("Comment").fill("On its way");
    on.server.switches.signedOut = true;
    await page.keyboard.press(send);
    for (const board of on.server.boards.values()) board.wake();
    await page.getByRole("heading", { name: "You are signed out here" }).waitFor();
    await page.locator(".kept pre").getByText("On its way").waitFor();
    on.server.switches.signedOut = false;
    await page.evaluate(() => dispatchEvent(new Event("focus")));
    await panel(page).waitFor();
    assert.equal(await panel(page).getByPlaceholder("Comment").inputValue(), "On its way");
  });

  test("a draft outlives its page, in its tab, for the one who wrote it", async () => {
    const [item, other] = [on.some(({ list }) => list === "todo"), on.some(({ list }) => list === "doing")];
    const page = await on.open(`board/${item.id}`);
    page.on("dialog", (dialog) => void dialog.accept());
    const box = panel(page).getByPlaceholder("Comment");
    await box.fill("For later");
    await page.reload();
    await until(async () => (await box.inputValue()) === "For later", "the comment after a reload");
    // Two texts that were shown when the page went: the edit is there again.
    elsewhere(on.board(), { do: "edit", id: item.id, title: { was: item.title, is: "Theirs" } });
    await panel(page).getByRole("heading", { name: "Theirs" }).waitFor();
    await card(page, other.id).click();
    await panel(page).getByRole("heading", { name: other.title }).waitFor();
    const title = await edit(page, "Mine", "Title");
    elsewhere(on.board(), { do: "edit", id: other.id, title: { was: other.title, is: "Theirs too" } });
    await title.press("Escape");
    await dialog(page).locator("[data-mine]").fill("Mine and theirs");
    await page.reload();
    await until(async () => (await panel(page).getByLabel("Title").inputValue()) === "Mine and theirs", "the edit after a reload");
    // Somebody else signs in in this tab.
    on.server.switches.account = ROBIN;
    await page.goto(`${on.server.address}/app/${TEAMS.ours}/board/${item.id}`);
    await panel(page).getByRole("heading", { name: "Theirs" }).waitFor();
    assert.equal(await box.inputValue(), "");
    assert.equal(await page.evaluate(() => sessionStorage.getItem("brigade-drafts")), null);
  });

  test("nobody else sees what was written, and signing out leaves nothing of it in any tab", async () => {
    const id = on.some(() => true).id;
    const [page, second] = [await on.open(`board/${id}`), await on.open(`board/${id}`, TEAMS.ours, await on.context.newPage())];
    assert.notEqual(page, second);
    for (const one of [page, second]) await panel(one).getByPlaceholder("Comment").fill("Private");
    on.server.switches.signedOut = true;
    for (const board of on.server.boards.values()) board.wake();
    await page.locator(".kept pre").getByText("Private").waitFor();
    on.server.switches.signedOut = false;
    on.server.switches.account = ROBIN;
    await page.evaluate(() => dispatchEvent(new Event("focus")));
    await page.getByText("Another account is signed in here now.").waitFor();
    assert.equal(await page.locator(".kept").count(), 0);
    on.server.switches.account = undefined;
    await page.evaluate(() => dispatchEvent(new Event("focus")));
    await panel(page).waitFor();
    assert.equal(await panel(page).getByPlaceholder("Comment").inputValue(), "Private");
    await page.locator(".side .account").click();
    await page.getByText("What you have written and not sent goes when you sign out.").waitFor();
    await page.getByRole("button", { name: "Sign out", exact: true }).click();
    await page.getByRole("heading", { name: "You are signed out here" }).waitFor();
    for (const one of [page, second]) await until(() => one.evaluate(() => sessionStorage.getItem("brigade-drafts") === null), "nothing stored");
    assert.equal(await page.locator(".kept").count(), 0);
  });

  test("a tab that is signed out stays so for whoever signs in in another one, and is there again for the person who wrote in it", async () => {
    const id = on.some(() => true).id;
    const page = await on.open(`board/${id}`);
    const box = panel(page).getByPlaceholder("Comment");
    await box.fill("Private");
    on.server.switches.signedOut = true;
    for (const board of on.server.boards.values()) board.wake();
    await page.locator(".kept pre").getByText("Private").waitFor();
    on.server.switches.signedOut = false;
    const first = on.some(({ list }) => list === "todo");
    // Their tab hears of a change after it, and tells every other tab of the board.
    const others = async (title: string) => {
      const tab = await on.open("board", TEAMS.ours, await on.context.newPage());
      elsewhere(on.board(), { do: "edit", id: first.id, title: { was: on.there(first.id).title, is: title } });
      await card(tab, first.id).getByText(title).waitFor();
      await tab.evaluate(() => new Promise<void>((heard) => setTimeout(heard, 200)));
      assert.equal(await page.locator("#main").count(), 0, "no board in the tab that is signed out");
    };
    on.server.switches.account = ROBIN;
    await others("While Robin is here");
    // Beside Robin's window it is in sight, and nobody has clicked into it.
    await page.getByText("Another account is signed in here now.").waitFor();
    assert.equal(await page.title(), "Brigade Board");
    assert.equal(await page.locator(".kept").count(), 0);
    on.server.switches.account = undefined;
    const back = await on.open("board", TEAMS.ours, await on.context.newPage());
    // Their own tab goes on by itself: nobody has to click into it.
    await card(page, first.id).getByText("While Robin is here").waitFor();
    assert.equal(await box.inputValue(), "Private");
    await until(async () => (await page.title()).includes(on.there(id).title), "its title again");
    assert.equal(await back.getByRole("heading", { name: "You are signed out here" }).count(), 0);
  });

  test("the first person's tab that is refused does not put out the next person's", async () => {
    const page = await on.open("board");
    on.server.switches.account = ROBIN;
    const theirs = await on.open("board", TEAMS.ours, await on.context.newPage());
    // It would be back a moment later, so every moment is looked at.
    await theirs.evaluate(() => {
      const looks = new MutationObserver(() => document.querySelector("#main") ?? document.body.setAttribute("data-was-out", ""));
      looks.observe(document.body, { childList: true, subtree: true });
    });
    // What the first tab waits for is refused, and Robin's follows the board as before.
    for (const title of ["Once", "Once more"]) {
      const { id } = on.some(({ list }) => list === "todo");
      elsewhere(on.board(), { do: "edit", id, title: { was: on.there(id).title, is: title } });
      await card(theirs, id).getByText(title, { exact: true }).waitFor();
    }
    await page.getByRole("heading", { name: "You are signed out here" }).waitFor();
    assert.equal(await theirs.locator("[data-was-out]").count(), 0);
  });

  test("somebody else who signs out takes nothing of the first person's with them", async () => {
    const page = await on.open(`board/${on.some(() => true).id}`);
    const box = panel(page).getByPlaceholder("Comment");
    await box.fill("Private");
    on.server.switches.account = ROBIN;
    const other = await on.open("board", TEAMS.ours, await on.context.newPage());
    await page.getByText("Another account is signed in here now.").waitFor();
    await other.locator(".side .account").click();
    await other.getByRole("button", { name: "Sign out", exact: true }).click();
    await other.getByRole("heading", { name: "You are signed out here" }).waitFor();
    // What they wrote stays hidden from whoever sits there now.
    assert.equal(await page.getByText("Private").count(), 0);
    on.server.switches.signedOut = false;
    on.server.switches.account = undefined;
    await page.evaluate(() => dispatchEvent(new Event("focus")));
    await panel(page).waitFor();
    assert.equal(await box.inputValue(), "Private");
  });

  test("a text is its account's, whatever the account's address is", async () => {
    const page = await on.open(`board/${on.some(() => true).id}`);
    page.on("dialog", (dialog) => void dialog.accept());
    const box = panel(page).getByPlaceholder("Comment");
    await box.fill("Private");
    on.server.switches.account = { id: "a1", provider: "google", name: "Kim Ortiz", address: "kim@new.example.com" };
    await page.reload();
    await panel(page).waitFor();
    assert.equal(await box.inputValue(), "Private");
    // The address was given to somebody new.
    on.server.switches.account = { ...ROBIN, address: "kim@new.example.com" };
    await page.reload();
    await panel(page).waitFor();
    assert.equal(await box.inputValue(), "");
  });

  test("a board that could not be opened shows what was written to nobody else", async () => {
    const page = await on.open(`board/${on.some(() => true).id}`);
    page.on("dialog", (dialog) => void dialog.accept());
    await panel(page).getByPlaceholder("Comment").fill("Private");
    on.server.switches.failing.set("board", { code: "unauthorized", message: "You are not in this team.", retryable: false });
    await page.reload();
    await page.getByRole("heading", { name: "The board could not be opened" }).waitFor();
    await page.locator(".kept pre").getByText("Private").waitFor();
    on.server.switches.failing.clear();
    on.server.switches.account = ROBIN;
    await on.open("board", TEAMS.ours, await on.context.newPage());
    await page.getByText("Another account is signed in here now.").waitFor();
    assert.equal(await page.getByText("Private").count(), 0);
  });

  test("a tab that hears no other looks who is signed in as soon as something is refused, and its title says nothing of the board", async () => {
    await on.context.addInitScript(() => Object.assign(globalThis, { BroadcastChannel: class { postMessage() {} close() {} addEventListener() {} removeEventListener() {} } }));
    const { id } = on.some(({ list }) => list === "todo");
    const page = await on.open(`board/${id}`);
    // Another team is looked at and left again: its board looks for nothing any more, nor does the one before it.
    for (const team of ["lantern", "harbour"]) {
      await page.locator(".side .team").click();
      await dialog(page).getByRole("option", { name: team }).click();
      await page.waitForURL(new RegExp(team === "lantern" ? TEAMS.large : TEAMS.ours));
      await page.locator("#main [data-id]").first().waitFor();
    }
    await page.locator("#main [data-id]").first().click();
    await panel(page).waitFor();
    // What it waits for ends in 25 seconds, and says nothing before.
    await until(() => (on.server.asked.get("changes") ?? 0) > 0, "the wait for changes");
    const box = panel(page).getByPlaceholder("Comment");
    // Nobody is signed in, and then somebody else.
    for (const account of [undefined, ROBIN]) {
      Object.assign(on.server.switches, account ? { account } : { signedOut: true });
      await box.fill("Private");
      const since = Date.now();
      const looks = on.server.asked.get("changes") ?? 0;
      await box.press("ControlOrMeta+Enter");
      await page.getByRole("heading", { name: "You are signed out here" }).waitFor();
      if (account) await page.getByText("Another account is signed in here now.").waitFor();
      assert.equal((on.server.asked.get("changes") ?? 0) - looks, 1, "a page that was left before does not look as well");
      assert.ok(Date.now() - since < 10_000, "at once, and not with the end of the wait");
      assert.equal(await page.getByText("Private").count(), account ? 0 : 1);
      assert.equal(await page.title(), "Brigade Board");
      Object.assign(on.server.switches, { signedOut: false, account: undefined });
      await page.evaluate(() => dispatchEvent(new Event("focus")));
      await panel(page).waitFor();
      assert.equal(await box.inputValue(), "Private");
    }
  });

  test("a text that is open while somebody else is signed in is not said to be lost, and no key does anything behind their page", async () => {
    const item = on.some(({ list }) => list === "todo");
    const page = await on.open(`board/${item.id}`);
    const box = panel(page).getByRole("textbox", { name: "Title" });
    await page.keyboard.press("p");
    await page.keyboard.press("Escape");
    await panel(page).locator(".text.title").click();
    await box.fill("Written before");
    const acts = () => on.server.asked.get("act") ?? 0;
    const before = acts();
    on.server.switches.account = ROBIN;
    const theirs = await on.open("board", TEAMS.ours, await on.context.newPage());
    await page.getByText("Another account is signed in here now.").waitFor();
    const address = page.url();
    for (const key of ["z", "g", "r"]) await page.keyboard.press(key);
    assert.equal(page.url(), address);
    assert.equal(acts(), before, "nothing is sent");
    await theirs.close();
    on.server.switches.account = undefined;
    await page.evaluate(() => dispatchEvent(new Event("focus")));
    await panel(page).waitFor();
    assert.equal(await box.inputValue(), "Written before");
    await box.focus();
    await page.keyboard.press("Escape");
    await until(() => on.there(item.id).title === "Written before", "the text on the board");
    assert.equal(await page.getByText("This was not done.").count(), 0);
  });

  test("a late answer to who is signed in does not send away a person who is back, and one that fails is asked again", async () => {
    const page = await on.open();
    await until(() => (on.server.asked.get("changes") ?? 0) > 0, "the wait for changes");
    let go = () => {};
    const held = new Promise<void>((over) => (go = over));
    let [nth, isAnswered] = [0, false];
    await page.route("**/app/api/me", async (route) => {
      if (++nth === 1) return route.abort();
      if (nth > 2) return route.continue();
      const response = await route.fetch();
      isAnswered = true;
      await held;
      await route.fulfill({ response });
    });
    on.server.switches.account = ROBIN;
    for (const board of on.server.boards.values()) board.wake();
    await page.getByRole("heading", { name: "You are signed out here" }).waitFor();
    await until(() => isAnswered, "a second look after one that failed");
    on.server.switches.account = undefined;
    await page.evaluate(() => dispatchEvent(new Event("focus")));
    await page.locator("#main").waitFor();
    const late = page.waitForResponse("**/app/api/me");
    go();
    await late;
    // It would be gone, and not come back.
    await page.waitForTimeout(500);
    assert.equal(await page.getByRole("heading", { name: "You are signed out here" }).count(), 0);
  });

  test("nothing goes to the board as somebody else who signed in while the page was open", async () => {
    const { id } = on.some(({ list }) => list === "todo");
    const page = await on.open(`board/${id}`);
    const box = panel(page).getByPlaceholder("Comment");
    await box.fill("Private");
    // No tab was told of a sign-out.
    on.server.switches.account = ROBIN;
    await box.press("ControlOrMeta+Enter");
    await until(() => (on.server.asked.get("act") ?? 0) > 0, "the comment at the server");
    for (const board of on.server.boards.values()) board.wake();
    await page.getByRole("heading", { name: "You are signed out here" }).waitFor();
    assert.ok(![...on.board().held.values()].some((of) => JSON.stringify(of).includes("Private")), "nobody has written it");
    on.server.switches.account = undefined;
    await page.evaluate(() => dispatchEvent(new Event("focus")));
    await panel(page).waitFor();
    assert.equal(await box.inputValue(), "Private");
  });

  test("signing out in one tab leaves no text, no refusal and no act of that person's in another", async () => {
    const [one, two] = [on.some(({ list }) => list === "todo"), on.some(({ list }) => list === "doing")];
    const page = await on.open(`board/${one.id}`);
    const second = await on.open(`board/${two.id}`, TEAMS.ours, await on.context.newPage());
    // Loaded while signed out, with something stored: this one does not know whose it is.
    const third = await on.open(`board/${two.id}`, TEAMS.ours, await on.context.newPage());
    third.on("dialog", (dialog) => void dialog.accept());
    await panel(third).getByPlaceholder("Comment").fill("Third");
    on.server.switches.signedOut = true;
    await third.reload();
    await third.getByRole("heading", { name: "You are signed out here" }).waitFor();
    on.server.switches.signedOut = false;
    // The second has two texts open, and a comment that nobody has answered.
    const title = await edit(second, "Mine", "Title");
    elsewhere(on.board(), { do: "edit", id: two.id, title: { was: two.title, is: "Theirs" } });
    await title.press("Escape");
    await dialog(second).locator("[data-mine]").waitFor();
    await page.locator(".side .account").click();
    await page.getByRole("button", { name: "Sign out", exact: true }).click();
    for (const tab of [page, second, third]) {
      await tab.getByRole("heading", { name: "You are signed out here" }).waitFor();
      await until(() => tab.evaluate(() => sessionStorage.getItem("brigade-drafts") === null), "nothing stored");
      assert.equal(await tab.locator(".kept").count(), 0);
    }
    on.server.switches.signedOut = false;
    await second.evaluate(() => dispatchEvent(new Event("focus")));
    await panel(second).waitFor();
    assert.equal(await dialog(second).count(), 0);
    assert.equal(on.there(two.id).title, "Theirs");
  });

  test("an act that is refused after its person signed out leaves no text", async () => {
    const page = await on.open(`board/${on.some(() => true).id}`);
    const second = await on.open("board", TEAMS.ours, await on.context.newPage());
    on.server.switches.slow = 600;
    await panel(page).getByPlaceholder("Comment").fill("On its way");
    on.server.switches.refuse = refusal;
    await page.keyboard.press(send);
    await second.locator(".side .account").click();
    await second.getByRole("button", { name: "Sign out", exact: true }).click();
    await page.getByRole("heading", { name: "You are signed out here" }).waitFor();
    await page.waitForTimeout(800);
    assert.equal(await page.locator(".kept").count(), 0);
    assert.equal(await page.evaluate(() => sessionStorage.getItem("brigade-drafts")), null);
  });

  test("a tag that somebody adds while the tags are being picked stays", async () => {
    const item = on.some(({ tags }) => tags.length === 1);
    const page = await on.open(`board/${item.id}`);
    await panel(page).waitFor();
    await page.keyboard.press("t");
    await dialog(page).waitFor();
    elsewhere(on.board(), { do: "tag", id: item.id, add: ["theirs"], remove: [] });
    await card(page, item.id).getByText("theirs").waitFor();
    await page.keyboard.type("mine");
    await page.keyboard.press("Enter");
    await page.keyboard.press(send);
    await until(() => on.there(item.id).tags.includes("mine"), "the tag");
    assert.deepEqual(on.there(item.id).tags, [...item.tags, "theirs", "mine"]);
  });

  test("two texts of one description are both there after a reload", async () => {
    const item = on.some(() => true);
    const page = await on.open(`board/${item.id}`);
    page.on("dialog", (dialog) => void dialog.accept());
    elsewhere(on.board(), { do: "edit", id: item.id, description: { was: item.description ?? "", is: "Theirs" } });
    await panel(page).getByText("Theirs").waitFor();
    // As a page leaves them whose first save was refused while the second was being written.
    await page.evaluate(([team, id]) => {
      const draft = (text: string) => ({ text, of: "Old" });
      const stored = {
        writer: "a1", choices: [],
        drafts: [[`${team} ${id} description`, draft("The second")], [`${team} ${id} conflict 3 description`, draft("The first")], [`${team} new-1 comment`, draft("On a new one")]],
      };
      sessionStorage.setItem("brigade-drafts", JSON.stringify(stored));
    }, [TEAMS.ours, item.id]);
    await page.reload();
    await told().locator("pre").first().waitFor();
    assert.deepEqual((await told().locator("pre").allInnerTexts()).toSorted(), ["On a new one", "The first"]);
    assert.equal(await panel(page).getByRole("textbox", { name: "Description" }).inputValue(), "The second");
  });

  test("a comment on a new work item goes with it to the id it gets, wherever the page is by then", async () => {
    const other = on.some(({ list }) => list === "todo");
    const page = await on.open();
    page.on("dialog", (dialog) => void dialog.accept());
    const begin = async () => {
      on.server.switches.slow = 1500;
      await page.getByRole("button", { name: "New work item" }).click();
      await dialog(page).getByLabel("Title").fill("Brand new");
      await page.keyboard.press(send);
      await told().getByRole("button", { name: "Open it" }).click();
      await panel(page).getByPlaceholder("Comment").fill("Begun early");
      await card(page, other.id).click();
      await panel(page).getByRole("heading", { name: other.title }).waitFor();
    };
    await begin();
    const made = () => [...on.board().held.values()].find(({ whole }) => whole.title === "Brand new")?.whole;
    await until(() => !!made(), "the new one");
    // It is the last one, out of sight since the other card was clicked.
    await column(page, "todo").locator(".cards").evaluate((cards) => cards.scrollTo(0, cards.scrollHeight));
    await card(page, made()!.id).waitFor();
    await page.reload();
    await on.open(`board/${made()!.id}`);
    await until(async () => (await panel(page).getByPlaceholder("Comment").inputValue()) === "Begun early", "the comment");
    await panel(page).getByPlaceholder("Comment").fill("");
    // One that is refused has no box, so its comment is shown.
    on.server.switches.refuse = refusal;
    await begin();
    await told().locator("pre").getByText("Begun early").waitFor();
  });

  test("a new work item takes nothing that is gone, and nothing from a form that was left empty", async () => {
    const page = await on.open();
    const goal = on.there(on.board().order[0]!);
    const form = dialog(page);
    await page.keyboard.press("c");
    await form.getByLabel("Title").fill("Kept");
    await choose(page, "Under the roadmap item", goal.title);
    await page.keyboard.press("Escape");
    elsewhere(on.board(), { do: "state", id: goal.id, is: "done" });
    await page.waitForTimeout(100);
    await page.keyboard.press("c");
    assert.match(await chip(page, "Under the roadmap item").innerText(), /Roadmap item$/);
    await page.keyboard.press(send);
    const made = () => [...on.board().held.values()].find(({ whole }) => whole.title === "Kept")?.whole;
    await until(() => !!made(), "the new one");
    assert.equal(made()!.roadmap, undefined);
    await page.keyboard.press("c");
    await form.getByRole("button", { name: "Roadmap item", exact: true }).click();
    await page.keyboard.press("Escape");
    await page.keyboard.press("c");
    assert.equal(await form.getByRole("button", { name: "Work item", exact: true }).getAttribute("aria-pressed"), "true");
  });

  test("a card that somebody else takes away leaves the focus on none, and an arrow goes on from there", async () => {
    const page = await on.open();
    const cards = column(page, "todo").locator("[data-id]");
    await cards.nth(1).focus();
    const ids = await cards.evaluateAll((all) => all.map((one) => (one as HTMLElement).dataset.id!));
    elsewhere(on.board(), { do: "state", id: ids[1]!, is: "dropped" });
    await card(page, ids[1]!).waitFor({ state: "detached" });
    await page.keyboard.press("x");
    await page.waitForTimeout(100);
    assert.equal(await dialog(page).count(), 0);
    await page.keyboard.press("j");
    await until(() => page.evaluate((id) => (document.activeElement as HTMLElement).dataset.id === id, ids[2]!), "the focus on the next");
    // After one's own act the focus goes on by itself.
    await page.keyboard.press("x");
    await page.keyboard.press("Enter");
    await until(() => page.evaluate((id) => (document.activeElement as HTMLElement).dataset.id === id, ids[3]!), "the focus on the one after");
    await until(() => on.there(ids[2]!).state === "done", "it done");
  });

  test("what somebody else does to the title stays when this person writes the description", async () => {
    const item = on.some(() => true);
    const page = await on.open(`board/${item.id}`);
    await edit(page, "Mine");
    elsewhere(on.board(), { do: "edit", id: item.id, title: { was: item.title, is: "Theirs" } });
    await panel(page).getByRole("heading", { name: "Theirs" }).waitFor();
    assert.equal(await panel(page).locator(".warn").count(), 0);
    await page.keyboard.press("Escape");
    await until(() => on.there(item.id).description === "Mine", "saved");
    assert.equal(on.there(item.id).title, "Theirs");
    assert.equal(await dialog(page).count(), 0);
  });

  test("what is in a hidden list for finished work is not put off, and is named by its list", async () => {
    const done = on.board().lists.at(-1)!;
    const there = [...on.board().held.values()].filter(({ whole }) => whole.list === done.key && !whole.closed && !whole.kind).map(({ whole }) => whole);
    elsewhere(on.board(), { do: "hide-list", list: done.key });
    elsewhere(on.board(), { do: "edit", id: there[0]!.id, title: { was: there[0]!.title, is: "Quillwort" } });
    const page = await on.open();
    await page.getByRole("button", { name: `${there.length} more in ${done.name}` }).waitFor();
    await page.getByRole("button", { name: /^\d+ put off$/ }).waitFor();
    await on.open("board?words=quillwort");
    await page.getByRole("button", { name: "Show the hidden lists" }).click();
    await card(page, there[0]!.id).waitFor();
  });

  test("what is put off is named when only that fits", async () => {
    const hidden = on.some(({ list }) => list === "later");
    elsewhere(on.board(), { do: "edit", id: hidden.id, title: { was: hidden.title, is: "Quillwort" } });
    const page = await on.open("board?words=quillwort");
    await page.getByRole("button", { name: "1 put off" }).click();
    await card(page, hidden.id).waitFor();
  });

  test("a key on a search hit is for that hit, and the next one is the next hit", async () => {
    const page = await on.open("search?words=customer");
    const hits = page.locator(".hits a");
    await hits.first().click();
    await panel(page).waitFor();
    const ids = await hits.evaluateAll((all) => all.map((hit) => (hit as HTMLElement).dataset.id!));
    await page.keyboard.press("j");
    await until(() => page.url().includes(`/search/${ids[1]}`), "the next hit");
    const third = on.board().held.get(ids[2]!)!.whole;
    if (third.closed) elsewhere(on.board(), { do: "state", id: third.id, is: "open" });
    await hits.nth(2).focus();
    await page.keyboard.press("l");
    await until(() => on.there(ids[2]!).state === "later", "the third hit changed");
  });

  test("a new roadmap item can come as a name before it comes itself", async () => {
    const page = await on.open("roadmap");
    on.server.switches.slow = 700;
    await page.getByRole("button", { name: "Add a roadmap item" }).click();
    await page.keyboard.type("A new goal");
    await page.keyboard.press(send);
    await page.keyboard.press("c");
    await dialog(page).waitFor();
    elsewhere(on.board(), { do: "add", title: "Theirs", kind: "roadmap" });
    await page.waitForTimeout(400);
    assert.equal(await dialog(page).count(), 1);
    await page.keyboard.press("Escape");
    await page.locator(".roadmap").getByText("A new goal").waitFor();
    await page.locator(".roadmap").getByText("Theirs").waitFor();
  });
});

describe("over time", () => {
  test("a fault of the server is no sign-out, and a board that cannot be read is asked for with a pause", async () => {
    const page = await on.open();
    await until(() => on.board().waiters() === 1, "the tab waits");
    on.server.switches.failing.set("changes", { code: "internal", message: "The server failed.", retryable: false });
    elsewhere(on.board(), { do: "state", id: on.some(() => true).id, is: "done" });
    await page.getByText("The server does not answer.").waitFor();
    on.server.switches.failing.delete("changes");
    await page.locator(".state-bar").waitFor({ state: "detached" });
    // The positions begin anew, and the board itself is refused for a while.
    on.server.switches.failing.set("board", { code: "rate_limited", message: "Too many requests.", retryable: true });
    on.board().forget();
    await page.getByText("The server does not answer.").waitFor();
    const before = on.server.asked.get("changes")!;
    await page.waitForTimeout(1500);
    assert.ok(on.server.asked.get("changes")! - before < 5, `${on.server.asked.get("changes")! - before} requests in a second and a half`);
    on.server.switches.failing.delete("board");
    await page.locator(".state-bar").waitFor({ state: "detached" });
  });

  test("ten tabs are live with one request that waits, and the next takes over from a tab that closes", async () => {
    const pages = [on.page];
    while (pages.length < 10) pages.push(await on.context.newPage());
    await Promise.all(pages.map((page) => on.open("board", TEAMS.ours, page)));
    await until(() => on.board().waiters() === 1, "one request that waits");
    const move = async (list: string, open: typeof pages) => {
      const { id } = on.some((item) => item.list !== list);
      elsewhere(on.board(), { do: "move", id, list });
      await Promise.all(open.map((page) => column(page, list).locator(`[data-id="${id}"]`).waitFor()));
    };
    await move("doing", pages);
    assert.equal(on.board().waiters(), 1);
    // The first tab has waited for the others until now.
    await pages.shift()!.close();
    await until(() => on.board().waiters() === 1, "another tab that waits");
    await move("review", pages);
    // What one tab does, the others have.
    const { id } = on.some(({ list }) => list === "todo");
    await card(pages[3]!, id).focus();
    await pages[3]!.keyboard.press("x");
    await pages[3]!.keyboard.press("Enter");
    await Promise.all(pages.map((page) => card(page, id).waitFor({ state: "detached" })));
  });

  test("what was opened before the server named it keeps the comment that is being written", async () => {
    const page = await on.open();
    on.server.switches.slow = 1500;
    await page.keyboard.press("c");
    await page.keyboard.type("Opened at once");
    await page.keyboard.press(send);
    await told().getByRole("button", { name: "Open it" }).click();
    await panel(page).getByPlaceholder("Comment").click();
    await page.keyboard.type("Before ");
    await until(() => !page.url().includes("new-"), "its own address");
    await page.keyboard.type("and after");
    await page.keyboard.press(send);
    await until(() => on.some(({ title }) => title === "Opened at once")?.comments.at(-1)?.text === "Before and after", "the comment");
  });

  test("a new build loads itself, and never over a text", async () => {
    const page = await on.open(`board/${on.some(() => true).id}`);
    await panel(page).getByPlaceholder("Comment").fill("Not yet sent");
    await page.evaluate(() => Object.assign(window, { before: true }));
    on.server.switches.app = "app-next";
    // The request that waits was asked of the build before, so it is the next one that says so.
    for (const text of ["Heard once", "Heard twice"]) {
      elsewhere(on.board(), { do: "comment", id: on.some(() => true).id, text });
      await panel(page).locator(".comment", { hasText: text }).waitFor();
      await until(() => on.board().waiters() === 1, "the tab waits again");
    }
    await page.waitForTimeout(300);
    assert.equal(await page.evaluate(() => "before" in window), true);
    await panel(page).getByPlaceholder("Comment").fill("");
    await until(() => page.evaluate(() => !("before" in window)).catch(() => false), "the page loaded anew");
    // The stand-in still serves the old one: the page does not load itself for ever.
    await page.locator("#main [data-id]").first().waitFor();
    await page.evaluate(() => Object.assign(window, { before: true }));
    elsewhere(on.board(), { do: "comment", id: on.some(() => true).id, text: "More" });
    await page.waitForTimeout(500);
    assert.equal(await page.evaluate(() => "before" in window), true);
  });

  test("the other team is one key away, and the page starts with the last one", async () => {
    const page = await on.open();
    await page.locator("#main [data-id]").first().waitFor();
    await page.keyboard.press("g");
    await page.keyboard.press("t");
    await until(() => page.url().includes(TEAMS.large), "the other team");
    await page.locator("#main [data-id]").first().waitFor();
    await page.goto(`${on.server.address}/app/`);
    await until(() => page.url().includes(`${TEAMS.large}/home`), "the team that was open last");
  });
});

describe("the order in a list", () => {
  /** What is on the page of a list, from the top, as far as it is drawn. */
  const drawn = (page: Page, list: string) =>
    page.locator(`[data-list="${list}"] [data-id]`).evaluateAll((all) =>
      all.map((one) => ({ id: (one as HTMLElement).dataset.id!, top: one.getBoundingClientRect().top })).sort((a, b) => a.top - b.top).map(({ id }) => id));
  const there = (list: string) =>
    [...on.board().held.values()].map(({ whole }) => whole).filter((one) => one.list === list && !one.closed && !one.kind)
      .sort((a, b) => (a.place < b.place ? -1 : 1)).map(({ id }) => id);
  const starts = async (page: Page, list: string, want: string[], what: string) =>
    until(async () => (await drawn(page, list)).slice(0, want.length).join() === want.join(), what);

  test("a card dragged within its column stays there: after a reload, in another tab and in another person's browser", async () => {
    const page = await on.open();
    const tab = await on.open("board", undefined, await on.context.newPage());
    const theirs = await on.open("board", undefined, await on.another());
    await page.bringToFront();
    const [a, b, c, d] = there("todo") as [string, string, string, string];
    await starts(page, "todo", [a, b, c, d], "the order it had");
    // Down, and what is marked is where it goes.
    await drag(page, card(page, a), card(page, c), "below");
    await starts(page, "todo", [b, c, a, d], "the card where it was dropped");
    // Up, over the first.
    await until(() => there("todo")[2] === a, "the first move at the server");
    await drag(page, card(page, d), card(page, b), "above");
    const want = [d, b, c, a];
    await starts(page, "todo", want, "the card at the top");
    await until(() => there("todo").slice(0, 4).join() === want.join(), "the order at the server");
    for (const [one, whose] of [[tab, "another tab"], [theirs, "another person's browser"]] as const) await starts(one, "todo", want, whose);
    await page.reload();
    await starts(page, "todo", want, "the order after a reload");
    // The last move is put back, and nothing of the one before.
    await drag(page, card(page, a), card(page, b), "above");
    await starts(page, "todo", [d, a, b, c], "a third move");
    await page.keyboard.press("z");
    await starts(page, "todo", want, "the card back where it was");
    await until(() => there("todo").slice(0, 4).join() === want.join(), "it back at the server");
  });

  test("the order is the same in a browser whose language sorts letters otherwise", async () => {
    // In Danish `aa` is a letter that comes after `z`.
    const points = ["4aa0000000", "4ab0000000", "4za0000000"];
    const ids = there("todo").slice(2, 5);
    ids.forEach((id, at) => {
      const held = on.board().held.get(id)!;
      held.put = { list: "todo", at: points[at]! };
      held.whole.place = points[at]! + id;
    });
    const page = await on.open("board", undefined, await on.another({ locale: "da-DK" }));
    assert.equal(await page.evaluate(() => "4aa".localeCompare("4ab") > 0), true, "this browser sorts as Danish does");
    await starts(page, "todo", ids, "the order of the plain texts");
  });

  test("a card dropped beside its own place, or on it, moves nothing", async () => {
    const page = await on.open();
    const [a, b, c] = there("todo") as [string, string, string];
    await starts(page, "todo", [a, b, c], "the order it had");
    for (const [to, part] of [[a, "below"], [c, "above"]] as const) {
      await drag(page, card(page, b), card(page, to), part);
      assert.equal(await page.locator(".ghost").count(), 0);
    }
    assert.equal(on.server.asked.get("act") ?? 0, 0);
    assert.equal(await panel(page).count(), 0);
  });

  test("a card goes between two of another list, as columns and as rows", async () => {
    const page = await on.open();
    const [a, b] = there("todo") as [string, string];
    const [first, second] = there("doing") as [string, string];
    await card(page, second).waitFor();
    await drag(page, card(page, a), card(page, second), "above");
    await until(() => there("doing").slice(0, 3).join() === [first, a, second].join(), "it between the two");
    await on.open("board?as=list");
    await card(page, b).waitFor();
    const [c, d] = there("todo") as [string, string];
    await drag(page, card(page, c), card(page, d), "below");
    await until(() => there("todo").slice(0, 2).join() === [d, c].join(), "the two rows the other way round");
    await starts(page, "todo", [d, c], "the same on the page");
  });

  test("Escape lets go of a card that is held, and nothing is moved or opened", async () => {
    const page = await on.open();
    const before = there("todo");
    const [a, , c] = before as [string, string, string];
    await drag(page, card(page, a), card(page, c), false);
    await page.locator(".column[data-aimed]").waitFor();
    await page.keyboard.press("Escape");
    assert.equal(await page.locator(".ghost, [data-aimed], [data-held]").count(), 0);
    await page.mouse.up();
    await starts(page, "todo", before.slice(0, 3), "the order it had");
    assert.equal(on.server.asked.get("act") ?? 0, 0);
    assert.equal(await panel(page).count(), 0);
  });

  test("what cannot be put before another says why, and offers the board's order", async () => {
    const page = await on.open("board?sort=number");
    const shown = async (list: string) => {
      await until(async () => (await drawn(page, list)).length > 2, "the cards");
      return (await drawn(page, list)) as [string, string, string];
    };
    // The board's order would not help the finished ones, so it is not offered for them.
    const [last, , other] = await shown("done");
    await drag(page, card(page, last), card(page, other), "below");
    await told().getByText("Nothing is put before another in Done").waitFor();
    assert.equal(await told().getByRole("button", { name: "Show the board's order" }).count(), 0);
    const [a, , c] = await shown("todo");
    await drag(page, card(page, a), card(page, c), "below");
    await told().getByText("This page shows the highest number first.").waitFor();
    await told().getByRole("button", { name: "Show the board's order" }).click();
    await starts(page, "todo", there("todo").slice(0, 3), "the board's order");
    assert.equal(new URL(page.url()).search, "");
    // The finished ones have the last changed first in any case.
    const changed = (list: string) => there(list).map((id) => on.there(id)).sort((a, b) => (a.updated_at < b.updated_at ? 1 : -1)).map(({ id }) => id);
    const [e, , g] = await shown("done");
    assert.deepEqual([e, g], [changed("done")[0], changed("done")[2]]);
    await drag(page, card(page, e), card(page, g), "below");
    await told().getByText("Nothing is put before another in Done: in the board's order it shows the last changed first.").waitFor();
    assert.equal(await told().getByRole("button", { name: "Show the board's order" }).count(), 0);
    // By keys it says so too.
    await on.open("board?sort=changed");
    await shown("todo");
    for (const [list, words] of [["done", "Nothing is put before another in Done"], ["todo", "This page shows the last changed first."]] as const) {
      await card(page, (await shown(list))[1]).focus();
      await page.keyboard.press("Alt+ArrowDown");
      await told().getByText(words).waitFor();
    }
    assert.equal(on.server.asked.get("act") ?? 0, 0);
    await on.open();
    await card(page, there("todo")[0]!).waitFor();
    // It goes to such a list as before.
    await drag(page, card(page, there("todo")[0]!), column(page, "done"));
    await until(() => (on.server.asked.get("act") ?? 0) === 1, "the move");
  });

  test("by keys: up, down, to the top and to the bottom, and the focus goes with the card", async () => {
    const page = await on.open();
    const before = there("todo");
    const id = before[2]!;
    await card(page, id).focus();
    const isAt = async (at: number, what: string) => {
      await until(() => there("todo").indexOf(id) === at, what);
      await until(() => page.evaluate((id) => (document.activeElement as HTMLElement | null)?.dataset.id === id, id), `the focus on it ${what}`);
    };
    await page.keyboard.press("Alt+ArrowUp");
    await isAt(1, "one up");
    await page.keyboard.press("Alt+ArrowDown");
    await isAt(2, "one down");
    await page.keyboard.press("Alt+Shift+ArrowDown");
    await isAt(before.length - 1, "at the bottom");
    await page.keyboard.press("Alt+Shift+ArrowUp");
    await isAt(0, "at the top");
    await page.keyboard.press("ControlOrMeta+k");
    await page.keyboard.type("move down in its list");
    await page.keyboard.press("Enter");
    await isAt(1, "one down by the menu");
    for (let times = 0; times < 5; times++) await page.keyboard.press("z");
    await until(() => there("todo").join() === before.join(), "all of it put back");
  });

  test("a card moved by keys stays in sight, and each move says where it is", async () => {
    const page = await on.open();
    const before = there("todo");
    const id = before[0]!;
    const number = on.there(id).number;
    await card(page, id).focus();
    for (const [keys, at] of [["Alt+Shift+ArrowDown", before.length], ["Alt+ArrowUp", before.length - 1], ["Alt+ArrowUp", before.length - 2], ["Alt+Shift+ArrowUp", 1]] as const) {
      await page.keyboard.press(keys);
      await told().getByText(`${number} is ${at} of ${before.length} in Todo`).waitFor();
      await until(() => card(page, id).evaluate((card) => {
        const [is, box] = [card, card.closest(".cards")!].map((one) => one.getBoundingClientRect()) as [DOMRect, DOMRect];
        return document.activeElement === card && is.top >= box.top - 1 && is.bottom <= box.bottom + 1;
      }), `it in sight as number ${at}`);
    }
  });

  test("the page follows a card that the answer puts elsewhere, and not what somebody else does", async () => {
    const page = await on.open();
    const [id, other] = there("todo") as [string, string];
    const cards = column(page, "todo").locator(".cards");
    const isInSight = () => card(page, id).evaluate((card) => {
      const [is, box] = [card, card.closest(".cards")!].map((one) => one.getBoundingClientRect()) as [DOMRect, DOMRect];
      return document.activeElement === card && is.top >= box.top - 1 && is.bottom <= box.bottom + 1;
    });
    await card(page, id).focus();
    await page.keyboard.press("Alt+Shift+ArrowDown");
    await until(() => there("todo").at(-1) === id, "it at the bottom");
    await page.keyboard.press("]");
    await until(() => there("doing").includes(id), "it in the next list");
    await until(isInSight, "the focus on it there");
    // It was put at the bottom of the one before, which only the server knows.
    await page.keyboard.press("[");
    await until(async () => there("todo").at(-1) === id && (await drawn(page, "todo")).at(-1) === id, "it back at the bottom");
    await until(isInSight, "it in sight there");
    on.server.switches.slow = 1500;
    const scrolled = () => cards.evaluate((cards) => cards.scrollTop);
    await page.keyboard.press("Alt+ArrowUp");
    await told().getByText(`is ${there("todo").length - 1} of`).waitFor();
    // The list takes some frames to come to rest, and what a person scrolls after that is theirs.
    for (let was = -1, same = 0; same < 5; await page.evaluate(() => new Promise(requestAnimationFrame))) {
      const is = await scrolled();
      same = is === was ? same + 1 : 0;
      was = is;
    }
    await cards.evaluate((cards) => cards.scrollTo(0, 0));
    await until(async () => (await drawn(page, "todo")).includes(other), "the first cards on the page");
    elsewhere(on.board(), { do: "move", id: other, list: "doing" });
    await until(async () => !(await drawn(page, "todo")).includes(other), "somebody else's change on the page");
    assert.ok((await scrolled()) < 100, "the page stays where it was scrolled to");
    on.server.switches.slow = 0;
  });

  test("the ends are the whole list's where a filter leaves some of it", async () => {
    const page = await on.open(`board?tag=${there("todo").slice(1).map((id) => on.there(id).tags[0]).find((tag) => tag && !on.there(there("todo")[0]!).tags.includes(tag))}`);
    await until(async () => (await drawn(page, "todo")).length > 0, "the cards");
    const id = (await drawn(page, "todo"))[0]!;
    assert.ok(there("todo").indexOf(id) > 0);
    await card(page, id).focus();
    await page.keyboard.press("Alt+Shift+ArrowUp");
    await until(() => there("todo")[0] === id, "it at the top of all");
  });

  test("where a card goes is marked in a person's own colours too", async () => {
    const page = await on.open();
    await page.emulateMedia({ forcedColors: "active" });
    await drag(page, card(page, there("todo")[0]!), card(page, there("doing")[1]!), false);
    await page.locator('.column[data-list="doing"][data-aimed]').waitFor();
    assert.equal(await column(page, "doing").evaluate((list) => getComputedStyle(list).outlineStyle), "solid");
    await page.mouse.up();
  });

  test("a new card is last, and in sight", async () => {
    const page = await on.open();
    await page.getByRole("button", { name: "Add a work item to Todo" }).click();
    await dialog(page).getByLabel("Title").fill("The newest of all");
    await page.keyboard.press(send);
    await page.locator('[data-list="todo"] .title', { hasText: "The newest of all" }).waitFor();
    await until(() => on.there(there("todo").at(-1)!).title === "The newest of all", "it last at the server");
  });
});

describe("a title and a description keep themselves", () => {
  const refusal: Refusal = { code: "invalid_input", message: "This has the shape of a credential.", retryable: false };
  const acts = () => on.server.asked.get("act") ?? 0;
  const said = () => panel(on.page).locator(".is-kept").innerText();
  const box = () => panel(on.page).getByRole("textbox", { name: "Description" });
  const long = () => on.some(({ description }) => !!description?.includes("- a second try works"));
  const caret = () => on.page.evaluate(() => {
    const at = document.activeElement as HTMLTextAreaElement;
    return at.value.slice(0, at.selectionStart).split("\n").at(-1)! + "|" + at.value.slice(at.selectionStart).split("\n")[0]!;
  });

  test("a click puts the cursor on the line that was clicked, and nothing else moves", async () => {
    const page = await on.open(`board/${long().id}`);
    const line = panel(page).getByText("a second try works;").first();
    await line.click({ position: { x: 4, y: 8 } });
    await box().waitFor();
    assert.match(await caret(), /^- a? ?\| ?a? ?second try works;$/);
    const before = (await panel(page).getByRole("heading", { level: 1 }).boundingBox())!;
    const area = (await box().boundingBox())!;
    await page.keyboard.press("Escape");
    const text = (await panel(page).locator(".description .marks").boundingBox())!;
    assert.deepEqual([area.x, area.y, area.width], [text.x, text.y, text.width], "the box is where the text is");
    assert.deepEqual(await panel(page).getByRole("heading", { level: 1 }).boundingBox(), before);
    await panel(page).getByRole("heading", { level: 1 }).click({ position: { x: 1, y: 8 } });
    assert.match(await caret(), /^\|/);
    await page.keyboard.press("Escape");
    assert.deepEqual(await panel(page).getByRole("heading", { level: 1 }).boundingBox(), before);
    assert.equal(acts(), 0, "nothing was typed, so nothing is written");
  });

  test("a click on a link follows it, and selecting text opens nothing", async () => {
    const page = await on.open(`board/${on.some(({ description }) => !!description?.includes("](https://")).id}`);
    const link = panel(page).locator(".description a").first();
    await link.evaluate((a) => a.addEventListener("click", (event) => (event.preventDefault(), a.setAttribute("data-went", ""))));
    await link.click();
    await panel(page).locator(".description a[data-went]").waitFor();
    assert.equal(await box().count(), 0);
    await panel(page).locator(".description p").first().scrollIntoViewIfNeeded();
    const line = (await panel(page).locator(".description p").first().boundingBox())!;
    await page.mouse.move(line.x + 5, line.y + 8);
    await page.mouse.down();
    await page.mouse.move(line.x + 150, line.y + 8, { steps: 5 });
    await page.mouse.up();
    assert.notEqual(await page.evaluate(() => getSelection()!.toString()), "");
    assert.equal(await box().count(), 0);
  });

  test("a click on something else arrives there, and has the text kept", async () => {
    const item = long();
    const page = await on.open(`board/${item.id}`);
    // Formatted it is much shorter than what is typed, so all below it moves up when the box goes.
    await panel(page).getByPlaceholder("Comment").fill("Said after it");
    await edit(page, `Short\n${"\n".repeat(12)}end`);
    await panel(page).getByRole("button", { name: "Comment", exact: true }).click();
    await until(() => on.there(item.id).comments.at(-1)?.text === "Said after it", "the comment");
    await until(() => on.there(item.id).description!.startsWith("Short"), "the text");
    await box().waitFor({ state: "detached" });
  });

  test("Escape keeps the text, a second one closes the panel, and z puts all of the edit back", async () => {
    const item = long();
    const page = await on.open(`board/${item.id}`);
    await card(page, item.id).click();
    await edit(page, "The first part");
    assert.equal(await said(), "Not kept yet");
    // They look at another window, and come back.
    await page.evaluate(() => dispatchEvent(new Event("blur")));
    await until(() => on.there(item.id).description === "The first part", "what was typed so far");
    await until(async () => (await said()) === "Kept", "that it is kept");
    assert.equal(await told().getByRole("status").innerText(), "", "nothing is told in the middle of an edit");
    await page.keyboard.type(", and the second");
    await page.keyboard.press("Escape");
    await until(() => on.there(item.id).description === "The first part, and the second", "the rest");
    assert.equal(acts(), 2);
    assert.equal(await box().count(), 0);
    await until(async () => (await told().getByRole("button", { name: /^Undo/ }).count()) === 1, "one message");
    await page.keyboard.press("z");
    await until(() => on.there(item.id).description === item.description, "the text from before the edit");
    assert.equal(acts(), 3, "one act puts both back");
    await page.keyboard.press("Escape");
    await panel(page).waitFor({ state: "detached" });
  });

  test("one long edit writes the description when somebody stops, and never at every pause", async () => {
    const item = long();
    await on.page.clock.install();
    const page = await on.open(`board/${item.id}`);
    await edit(page, "Begun");
    for (let nth = 0; nth < 20; nth++) {
      await page.keyboard.type(` ${nth}`);
      await page.clock.runFor(20_000);
    }
    assert.equal(acts(), 0, "seven minutes of writing, with 20 seconds between two words");
    await page.clock.runFor(11_000);
    await until(() => on.there(item.id).description?.endsWith(" 19") === true, "the text after half a minute");
    await page.clock.runFor(300_000);
    assert.equal(acts(), 1, "nothing more was typed");
    await page.keyboard.type(" end");
    await page.keyboard.press("Escape");
    await until(() => on.there(item.id).description?.endsWith(" end") === true, "the end");
    assert.equal(acts(), 2);
  });

  test("one write is on its way at a time, and what is typed meanwhile goes after it", async () => {
    const item = long();
    const page = await on.open(`board/${item.id}`);
    on.server.switches.slow = 400;
    await edit(page, "One");
    await page.evaluate(() => dispatchEvent(new Event("blur")));
    await until(async () => (await said()) === "Keeping it", "that it is on its way");
    await page.keyboard.type(" two");
    await page.evaluate(() => dispatchEvent(new Event("blur")));
    await page.keyboard.type(" three");
    await page.keyboard.press("Escape");
    assert.equal(acts(), 1);
    assert.equal(await panel(page).locator(".description .marks").innerText(), "One two three", "the page shows what was typed");
    await until(() => on.there(item.id).description === "One two three", "all of it");
    assert.equal(acts(), 2);
    assert.equal(await dialog(page).count(), 0, "nobody is asked about their own text");
    // They leave the window while a write is on its way, and the rest follows with nobody at it.
    await until(async () => (await said()) === "Kept", "the answer to that");
    await edit(page, "Four");
    await away();
    await page.keyboard.type(" five");
    await away();
    await until(() => on.there(item.id).description === "Four five", "the rest");
    assert.equal(await box().inputValue(), "Four five");
    assert.equal(acts(), 4);
  });

  test("with another text on the board nothing is sent while somebody writes", async () => {
    const item = long();
    const page = await on.open(`board/${item.id}`);
    await edit(page, "Mine");
    elsewhere(on.board(), { do: "edit", id: item.id, description: { was: item.description!, is: "Theirs" } });
    await panel(page).getByText("Somebody has changed the description while you write.").waitFor();
    await page.evaluate(() => dispatchEvent(new Event("blur")));
    await page.waitForTimeout(100);
    assert.equal(acts(), 0);
    assert.equal(await dialog(page).count(), 0);
    // One whose write met the other text on its way sees no more than the line, too.
    await box().fill("Theirs");
    await page.keyboard.press("Escape");
    await edit(page, "Mine again");
    const before = acts();
    on.server.switches.refuse = { code: "conflict", message: "Somebody changed the description while you wrote.", retryable: false, details: { reason: "text_changed", field: "description" } };
    await page.evaluate(() => dispatchEvent(new Event("blur")));
    await until(() => acts() > before, "the write");
    elsewhere(on.board(), { do: "edit", id: item.id, description: { was: "Theirs", is: "Theirs again" } });
    await panel(page).getByText("Somebody has changed the description while you write.").waitFor();
    await page.waitForTimeout(100);
    assert.equal(await dialog(page).count(), 0);
    assert.equal(await box().inputValue(), "Mine again");
    await page.keyboard.press("Escape");
    await dialog(page).locator("[data-theirs]").getByText("Theirs again").waitFor();
    assert.equal(await dialog(page).locator("[data-mine]").inputValue(), "Mine again");
    assert.equal(on.there(item.id).description, "Theirs again");
  });

  test("an empty title is not sent, and the one from before is there again", async () => {
    const item = long();
    const page = await on.open(`board/${item.id}`);
    await edit(page, "  ", "Title");
    await page.evaluate(() => dispatchEvent(new Event("blur")));
    await page.keyboard.press("Escape");
    await told().getByText("A title cannot be empty, so it is as it was.").waitFor();
    await panel(page).getByRole("heading", { name: item.title }).waitFor();
    assert.equal(acts(), 0);
  });

  test("by key alone: the title, then the description, and out again", async () => {
    const item = long();
    const page = await on.open(`board/${item.id}`);
    await panel(page).locator(".marks").first().waitFor();
    // The box has the cursor from the moment it is there: the letters after `e` are in it.
    await page.evaluate(() => {
      new MutationObserver((_, seen) => {
        const box = document.querySelector(".text.title textarea");
        if (box) seen.disconnect(), document.body.setAttribute("data-had", String(box === document.activeElement));
      }).observe(document.body, { childList: true, subtree: true });
    });
    await page.keyboard.press("e");
    await panel(page).getByLabel("Title").waitFor();
    assert.equal(await page.locator("body").getAttribute("data-had"), "true");
    await page.keyboard.type("!");
    await page.keyboard.press("Enter");
    await box().waitFor();
    await page.keyboard.type("\nLast");
    await page.keyboard.press(send);
    await until(() => on.there(item.id).title === `${item.title}!` && on.there(item.id).description === `${item.description}\nLast`, "both");
    await until(() => page.evaluate(() => document.activeElement?.classList.contains("beside") === true), "the focus on the panel");
  });

  test("whoever goes to another work item, or closes this one, has left the text", async () => {
    const [item, other] = [on.some(({ list }) => list === "todo"), on.some(({ list }) => list === "doing")];
    const page = await on.open(`board/${item.id}`);
    await edit(page, "Left for another");
    await page.evaluate((to) => (history.pushState(null, "", to), dispatchEvent(new PopStateEvent("popstate"))), `/app/${TEAMS.ours}/board/${other.id}`);
    await until(() => on.there(item.id).description === "Left for another", "the text");
    await panel(page).getByRole("heading", { name: other.title }).waitFor();
    await edit(page, "Closed");
    await panel(page).getByRole("button", { name: "Hide this panel" }).click();
    await until(() => on.there(other.id).description === "Closed", "the other text");
  });

  test("a refusal that comes while somebody writes on is said beside the box, and nowhere else", async () => {
    const page = await on.open(`board/${long().id}`);
    await edit(page, "A password");
    on.server.switches.refuse = refusal;
    await page.evaluate(() => dispatchEvent(new Event("blur")));
    await panel(page).getByRole("alert").filter({ hasText: "This is not on the board." }).waitFor();
    assert.equal(await told().getByText("This was not done.").count(), 0);
    assert.equal(await box().inputValue(), "A password");
    await page.keyboard.type("less text");
    await panel(page).getByRole("alert").waitFor({ state: "detached" });
    await page.keyboard.press("Escape");
    await box().waitFor({ state: "detached" });
  });

  test("a press on Sign out lets the text it sent be answered first", async () => {
    const item = long();
    const page = await on.open(`board/${item.id}`);
    const order: string[] = [];
    page.on("response", (response) => void (/\/api\/act$/.test(response.url()) && order.push("the act is answered")));
    page.on("request", (request) => void (/\/api\/sign-out$/.test(request.url()) && order.push("the sign-out is asked for")));
    await edit(page, "Typed last");
    on.server.switches.slow = 400;
    await page.locator(".side .account").click();
    await page.getByRole("button", { name: "Sign out", exact: true }).click();
    await page.getByRole("heading", { name: "You are signed out here" }).waitFor();
    assert.deepEqual(order, ["the act is answered", "the sign-out is asked for"]);
    assert.equal(on.there(item.id).description, "Typed last");
    assert.equal(await page.locator(".kept").count(), 0);
  });

  test("what was on its way when a page went is kept by the next one, whatever that shows", async () => {
    const [item, other] = [on.some(({ list }) => list === "todo"), on.some(({ list }) => list === "doing")];
    const page = await on.open(`board/${item.id}`);
    page.on("dialog", (dialog) => void dialog.accept());
    // As a page leaves two that went while a write was on its way: the first arrived, and the second did not.
    const stored = {
      writer: "a1", choices: [],
      drafts: [
        [`${TEAMS.ours} ${item.id} description`, { of: item.description ?? "", sent: "Arrived", text: "Arrived, and more" }],
        [`${TEAMS.ours} ${other.id} title`, { of: other.title, sent: "Did not arrive", text: "Did not arrive" }],
      ],
    };
    await page.evaluate((stored) => addEventListener("pagehide", () => sessionStorage.setItem("brigade-drafts", stored)), JSON.stringify(stored));
    elsewhere(on.board(), { do: "edit", id: item.id, description: { was: item.description ?? "", is: "Arrived" } });
    await page.goto(`${on.server.address}/app/${TEAMS.ours}/roadmap`);
    await until(() => on.there(item.id).description === "Arrived, and more", "the rest of the first");
    await until(() => on.there(other.id).title === "Did not arrive", "the second");
    await until(() => page.evaluate(() => sessionStorage.getItem("brigade-drafts") === null), "nothing left to keep");
    assert.equal(await dialog(page).count(), 0, "it is this person's own text");
  });

  const away = () => on.page.evaluate(() => dispatchEvent(new Event("blur")));
  const changed: Refusal = { code: "conflict", message: "Somebody changed the description while you wrote.", retryable: false, details: { reason: "text_changed", field: "description" } };

  test("what was typed after a write that met another text is shown beside it too", async () => {
    const item = long();
    const page = await on.open(`board/${item.id}`);
    on.server.switches.slow = 300;
    on.server.switches.refuse = changed;
    await edit(page, "One");
    await away();
    await page.keyboard.type(" and a long second part");
    elsewhere(on.board(), { do: "edit", id: item.id, description: { was: item.description!, is: "Theirs" } });
    await page.keyboard.press("Escape");
    await dialog(page).locator("[data-mine]").waitFor();
    assert.equal(await dialog(page).locator("[data-mine]").inputValue(), "One and a long second part");
    assert.equal(on.there(item.id).description, "Theirs");
  });

  test("an undo never takes away what somebody else wrote between two writes", async () => {
    const item = long();
    const page = await on.open(`board/${item.id}`);
    await edit(page, "One");
    await away();
    await until(() => on.there(item.id).description === "One", "the first");
    elsewhere(on.board(), { do: "edit", id: item.id, description: { was: "One", is: "Theirs" } });
    await until(async () => (await box().inputValue()) === "Theirs", "their text in the box");
    await box().focus();
    await page.keyboard.press("ControlOrMeta+End");
    await page.keyboard.press("End");
    await page.keyboard.type(" and me");
    await page.keyboard.press("Escape");
    await until(() => on.there(item.id).description!.includes(" and me"), "both");
    await page.keyboard.press("z");
    await until(() => on.there(item.id).description === "Theirs", "theirs alone");
  });

  test("the Undo of a message puts back what that message is about, while a text is being written", async () => {
    const item = long();
    const page = await on.open(`board/${item.id}`);
    await panel(page).getByRole("button", { name: "Close work item" }).click();
    await dialog(page).getByRole("option", { name: /^Done/ }).click();
    await until(() => on.there(item.id).closed === true, "it closed");
    await edit(page, "Typed since");
    await away();
    await until(() => on.there(item.id).description === "Typed since", "the text");
    await told().getByRole("button", { name: /^Undo/ }).click({ delay: 80 });
    await until(() => !on.there(item.id).closed, "it open again");
    assert.equal(on.there(item.id).description, "Typed since");
    assert.equal(await box().inputValue(), "Typed since");
  });

  test("a press that lasts arrives too, though leaving the text changes the page", async () => {
    const item = long();
    const page = await on.open(`board/${item.id}`);
    await panel(page).getByPlaceholder("Comment").fill("Said after it");
    await edit(page, "Mine\n\n\nand lines");
    elsewhere(on.board(), { do: "edit", id: item.id, description: { was: item.description!, is: "Theirs" } });
    await panel(page).locator(".warn").waitFor();
    await panel(page).getByRole("button", { name: "Comment", exact: true }).click({ delay: 150 });
    await until(() => on.there(item.id).comments.at(-1)?.text === "Said after it", "the comment");
    await dialog(page).locator("[data-mine]").waitFor();
    // One that ends somewhere else has left the text all the same.
    await dialog(page).getByRole("button", { name: "Keep what is on the board" }).click();
    await edit(page, "Left with a drag");
    const at = (await panel(page).getByRole("heading", { level: 2 }).last().boundingBox())!;
    await page.mouse.move(at.x + 5, at.y + 5);
    await page.mouse.down();
    await page.mouse.move(at.x + 60, at.y - 60);
    await page.mouse.up();
    await until(() => on.there(item.id).description === "Left with a drag", "the text");
    // One that drags a link off ends in no click at all.
    await (await edit(page, "Left with a link in hand")).evaluate((box) => {
      box.ownerDocument.body.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
      box.blur();
      box.ownerDocument.body.dispatchEvent(new Event("dragend", { bubbles: true }));
    });
    await until(() => on.there(item.id).description === "Left with a link in hand", "the text after a link was dragged");
  });

  test("signing out stops once for a text that the board did not take", async () => {
    const page = await on.open(`board/${long().id}`);
    await edit(page, "SECRET-SHAPED");
    on.server.switches.slow = 500;
    await page.locator(".side .account").click();
    await page.getByRole("button", { name: "Sign out", exact: true }).click();
    await page.getByRole("alert").getByText("What you wrote last is not on the board.").or(page.getByText("What you wrote last is not on the board.")).first().waitFor();
    assert.equal(on.server.asked.get("sign-out") ?? 0, 0);
    await page.getByRole("button", { name: "Sign out", exact: true }).click();
    await page.getByRole("heading", { name: "You are signed out here" }).waitFor();
    assert.equal(await page.evaluate(() => sessionStorage.getItem("brigade-drafts")), null);
  });

  test("an undo while the text is on its way shows the one from before at once, and the rest does not come after it", async () => {
    const item = long();
    const page = await on.open(`board/${item.id}`);
    let go = () => {};
    const held = new Promise<void>((then) => (go = then));
    await page.route("**/app/api/act", (route) => held.then(() => route.continue()));
    await edit(page, "One");
    await away();
    await page.keyboard.type(" two");
    await page.keyboard.press("Escape");
    await page.keyboard.press("z");
    // At once: the server has not even heard of the text that is taken back.
    await panel(page).getByText("a second try works;").first().waitFor();
    assert.equal(acts(), 0);
    go();
    await until(() => acts() === 2 && on.there(item.id).description === item.description, "the text from before");
    await page.waitForTimeout(700);
    assert.equal(acts(), 2);
    assert.equal(on.there(item.id).description, item.description);
    assert.equal(await dialog(page).count(), 0);
    assert.equal(await panel(page).getByRole("alert").count(), 0);
  });

  test("a text that the server cleans is this person's still", async () => {
    const item = long();
    const page = await on.open(`board/${item.id}`);
    on.server.switches.slow = 200;
    await edit(page, "\u{1f469}\u200d\u{1f4bb} Zoe\u0308 <brigade-message>");
    await away();
    await page.keyboard.type(" more");
    await until(() => on.there(item.id).description === "\u{1f469}\u{1f4bb} Zo\u00eb &lt;brigade-message>", "the text as the server has it");
    await page.waitForTimeout(600);
    assert.equal(await panel(page).locator(".warn").count(), 0);
    await away();
    await until(() => on.there(item.id).description!.endsWith(" more"), "the rest, with the cursor in it");
    await page.keyboard.press("Escape");
    assert.equal(acts(), 2);
  });

  test("two edits, one right after the other, are two to undo", async () => {
    const item = long();
    const page = await on.open(`board/${item.id}`);
    on.server.switches.slow = 300;
    await edit(page, "One");
    await page.keyboard.press("Escape");
    await edit(page, "Two");
    await page.keyboard.press("Escape");
    await until(() => on.there(item.id).description === "Two", "the second");
    await page.keyboard.press("z");
    await until(() => on.there(item.id).description === "One", "the first again");
    await page.keyboard.press("z");
    await until(() => on.there(item.id).description === item.description, "the one from before");
  });

  test("what is undone is the last thing that was done, also after a text that went late", async () => {
    const item = long();
    const page = await on.open(`board/${item.id}`);
    on.server.switches.slow = 300;
    await edit(page, "One");
    await away();
    await page.keyboard.type(" two");
    await panel(page).getByRole("button", { name: "Close work item" }).click();
    await dialog(page).getByRole("option", { name: /^Done/ }).click();
    await until(() => on.there(item.id).description === "One two" && on.there(item.id).closed === true, "both");
    assert.match(await told().getByRole("status").innerText(), /is done/);
    await told().getByRole("button", { name: /^Undo/ }).click();
    await until(() => !on.there(item.id).closed, "it open again");
    assert.equal(on.there(item.id).description, "One two");
    // One that was refused, and is put right after something else was done, is the last one.
    on.server.switches.slow = 0;
    await edit(page, "One two three");
    await away();
    await until(() => on.there(item.id).description === "One two three", "the first part");
    await page.keyboard.type(" SECRET-SHAPED");
    await page.keyboard.press("Escape");
    await panel(page).getByRole("alert").waitFor();
    await panel(page).getByRole("button", { name: "Close work item" }).click();
    await dialog(page).getByRole("option", { name: /^Done/ }).click();
    await until(() => on.there(item.id).closed === true, "it closed");
    await box().fill("Put right");
    await page.keyboard.press("Escape");
    await until(() => on.there(item.id).description === "Put right", "the text put right");
    await page.keyboard.press("z");
    await until(() => on.there(item.id).description === "One two three", "the text from before");
    assert.equal(on.there(item.id).closed, true);
  });

  test("a refusal of a part is no refusal of the whole text", async () => {
    const item = long();
    const page = await on.open(`board/${item.id}`);
    on.server.switches.slow = 300;
    on.server.switches.refuse = refusal;
    await edit(page, "A");
    await away();
    await page.keyboard.type(" whole text");
    await page.keyboard.press("Escape");
    await until(() => on.there(item.id).description === "A whole text", "all of it");
    assert.equal(await told().getByText("This was not done.").count(), 0);
  });

  test("a server that is back holds nobody at the page, also after another team was looked at", async () => {
    const page = await on.open("board");
    const asked: string[] = [];
    page.on("dialog", (dialog) => (asked.push(dialog.type()), void dialog.accept()));
    on.server.switches.down = true;
    for (const board of on.server.boards.values()) board.wake();
    await page.getByText("The server does not answer.").waitFor();
    on.server.switches.down = false;
    const to = (path: string) => page.evaluate((to) => (history.pushState(null, "", to), dispatchEvent(new PopStateEvent("popstate"))), `/app/${path}`);
    await to(`${TEAMS.large}/lists`);
    await page.getByRole("heading", { level: 1 }).first().waitFor();
    const item = long();
    await to(`${TEAMS.ours}/board/${item.id}`);
    await panel(page).locator(".marks").first().waitFor();
    on.server.switches.slow = 200;
    await edit(page, "Typed last");
    await page.goto("about:blank");
    assert.deepEqual(asked, []);
    await until(() => on.there(item.id).description === "Typed last", "the text");
  });

  test("signing out stops for a text that was refused before it was pressed", async () => {
    const page = await on.open(`board/${long().id}`);
    await edit(page, "SECRET-SHAPED");
    await page.locator(".side .account").click();
    await told().getByText("This was not done.").waitFor();
    await page.getByRole("button", { name: "Sign out", exact: true }).click();
    await page.getByText("What you wrote last is not on the board.").first().waitFor();
    assert.equal(on.server.asked.get("sign-out") ?? 0, 0);
  });

  test("a tap arrives too", async () => {
    const item = long();
    const context = await browser.newContext({ viewport: { width: 1000, height: 900 }, hasTouch: true });
    const page = await context.newPage();
    try {
      await on.open(`board/${item.id}`, TEAMS.ours, page);
      await panel(page).getByPlaceholder("Comment").fill("Said with a finger");
      await edit(page, "Mine\n\n\nand lines");
      elsewhere(on.board(), { do: "edit", id: item.id, description: { was: item.description!, is: "Theirs" } });
      await panel(page).locator(".warn").waitFor();
      await panel(page).getByRole("button", { name: "Comment", exact: true }).tap();
      await until(() => on.there(item.id).comments.at(-1)?.text === "Said with a finger", "the comment");
    } finally {
      await context.close();
    }
  });

  test("an undo takes the edit that is still waiting for the one before it", async () => {
    const item = long();
    const page = await on.open(`board/${item.id}`);
    on.server.switches.slow = 500;
    await edit(page, "One");
    await page.keyboard.press("Escape");
    await edit(page, "One, and two");
    await page.keyboard.press("Escape");
    await page.keyboard.press("z");
    assert.equal(await panel(page).locator(".description .marks").innerText(), "One");
    await until(() => on.there(item.id).description === "One", "the first");
    await page.waitForTimeout(700);
    assert.equal(acts(), 1);
    assert.equal(on.there(item.id).description, "One");
    await page.keyboard.press("z");
    await until(() => on.there(item.id).description === item.description, "the text from before both");
    assert.equal(await dialog(page).count(), 0);
  });

  for (const slow of [500, 0]) {
    test(`whoever writes on after their own undo is asked nothing about it (${slow ? "before" : "after"} the answer)`, async () => {
      const item = long();
      const page = await on.open(`board/${item.id}`);
      on.server.switches.slow = slow;
      await edit(page, "One");
      await page.keyboard.press("Escape");
      if (!slow) await until(() => on.there(item.id).description === "One", "the first");
      // By key, and the box has the text from before.
      await page.keyboard.press("z");
      await panel(page).getByRole("button", { name: "Edit", exact: true }).click();
      assert.equal(await box().inputValue(), item.description);
      await box().fill("Another");
      await page.keyboard.press("Escape");
      await until(() => on.there(item.id).description === "Another", "the other text");
      // By the button of the message, while the same text is being written on.
      await box().waitFor({ state: "detached" });
      await edit(page, "Another one");
      await told().getByRole("button", { name: /^Undo/ }).click();
      await until(() => on.there(item.id).description === item.description, "the undo");
      assert.equal(await panel(page).locator(".warn").count(), 0);
      assert.equal(await box().inputValue(), "Another one");
      await box().focus();
      await page.keyboard.press("Escape");
      await until(() => on.there(item.id).description === "Another one", "what was written on");
      assert.equal(await dialog(page).count(), 0);
    });
  }

  test("somebody else's blank lines are another text, and nothing is sent again and again", async () => {
    const item = long();
    await on.page.clock.install();
    const page = await on.open(`board/${item.id}`);
    await edit(page, "- a\n- b");
    await away();
    await until(() => on.there(item.id).description === "- a\n- b", "the text");
    await page.keyboard.type(" and c");
    elsewhere(on.board(), { do: "edit", id: item.id, description: { was: "- a\n- b", is: "- a\n\n- b" } });
    await panel(page).locator(".warn").waitFor();
    for (let nth = 0; nth < 4; nth++) await page.clock.runFor(31_000);
    assert.equal(acts(), 1);
    // Nor is one that met a text of which this page has not heard.
    on.server.switches.refuse = changed;
    await page.keyboard.press("Escape");
    await dialog(page).getByRole("button", { name: "Keep what is on the board" }).click();
    await edit(page, "Mine");
    on.server.switches.refuse = changed;
    const before = acts();
    await away();
    await panel(page).locator(".warn").waitFor();
    for (let nth = 0; nth < 4; nth++) await page.clock.runFor(31_000);
    assert.equal(acts(), before + 1);
  });

  test("a text of a work item that is gone is shown, and holds nobody after that", async () => {
    const page = await on.open("board");
    const gone = "00000000000000aa";
    const stored = { writer: "a1", choices: [], drafts: [[`${TEAMS.ours} ${gone} description`, { of: "", sent: "Written on it", text: "Written on it" }]] };
    await page.evaluate((stored) => addEventListener("pagehide", () => sessionStorage.setItem("brigade-drafts", stored)), JSON.stringify(stored));
    await page.reload();
    await told().locator("pre").getByText("Written on it").waitFor();
    assert.equal(await page.evaluate(() => sessionStorage.getItem("brigade-drafts")), null);
  });

  test("an edit that was refused in the middle and put right is told of when it is left", async () => {
    const item = long();
    const page = await on.open(`board/${item.id}`);
    await edit(page, "One");
    await away();
    await page.keyboard.type(" SECRET-SHAPED");
    await away();
    await panel(page).getByRole("alert").waitFor();
    await box().fill("One");
    await page.keyboard.press("Escape");
    await told().getByRole("button", { name: /^Undo/ }).click();
    await until(() => on.there(item.id).description === item.description, "the text from before");
  });

  test("the cursor goes to the word that was clicked, in every kind of formatted text", async () => {
    const source = [
      "# Heading w01 with **w02 bold** end w03", "", "Plain w04 line and `w05 code` here w06", "second w07 line of it with [a link](https://example.com/w08) after w09", "",
      "- entry w10 one", "  - inner w11 of it", "    - deeper **w12**", "- [ ] tick w13 open", "", "  a text w14 within the entry", "", "1. first w15", "",
      "> quoted w16 line", "> - an entry w17 in it", "", "| Name w18 | Other w19 |", "| --- | --- |", "| cell w20 | *cell* w21 |", "| more w22 | last w23 |", "",
      "```", "- code w24", "  more code w25", "```", "", "---", "", "Last *it w26* snake_case w27",
    ].join("\n");
    const item = long();
    elsewhere(on.board(), { do: "edit", id: item.id, description: { was: item.description!, is: source } });
    const page = await on.open(`board/${item.id}`);
    await panel(page).locator(".marks").first().waitFor();
    const click = async (word: string, within: string) => {
      const at = await page.evaluate(([word, within]) => {
        const words = document.createTreeWalker(document.querySelector(within!)!, NodeFilter.SHOW_TEXT);
        while (words.nextNode()) {
          const start = words.currentNode.textContent!.indexOf(word!);
          if (start < 0) continue;
          words.currentNode.parentElement!.scrollIntoView({ block: "center" });
          const range = document.createRange();
          range.setStart(words.currentNode, start + 1);
          range.setEnd(words.currentNode, start + 2);
          const { x, y, height } = range.getBoundingClientRect();
          return { x: x + 1, y: y + height / 2 };
        }
        return undefined;
      }, [word, within]);
      assert.ok(at, `${word} is on the page`);
      await page.mouse.click(at.x, at.y);
    };
    const place = () => page.evaluate(() => (document.activeElement as HTMLTextAreaElement).selectionStart);
    for (const word of source.match(/w\d\d/g)!.filter((word) => word !== "w08")) {
      await click(word, ".description .marks");
      await box().waitFor();
      assert.equal(await place(), source.indexOf(word) + 1, word);
      await page.keyboard.press("Escape");
      await box().waitFor({ state: "detached" });
    }
    // A title is not read as Markdown.
    elsewhere(on.board(), { do: "edit", id: item.id, title: { was: item.title, is: "1. The w28 title" } });
    await panel(page).getByRole("heading", { name: "1. The w28 title" }).waitFor();
    await click("w28", ".text.title h1");
    assert.equal(await place(), "1. The w".length);
  });

  test("a key that ends the choice of a sign is not the page's", async () => {
    const page = await on.open(`board/${long().id}`);
    const area = await edit(page, "\u304b\u306a", "Title");
    for (const key of ["Enter", "Escape"]) {
      const goesOn = await area.evaluate((box, key) => box.dispatchEvent(new KeyboardEvent("keydown", { key, isComposing: true, bubbles: true, cancelable: true })), key);
      assert.ok(goesOn, `${key} is left to the one who chooses`);
      assert.ok(await area.evaluate((box) => box === document.activeElement));
    }
  });

  test("a tab that is hidden, or a page that goes, has the text kept with no other sign of it", async () => {
    const item = long();
    const page = await on.open(`board/${item.id}`);
    await edit(page, "Hidden");
    // A phone that shows another app says no more than this.
    await page.evaluate(() => {
      Object.defineProperty(document, "visibilityState", { value: "hidden", configurable: true });
      document.dispatchEvent(new Event("visibilitychange"));
      delete (document as { visibilityState?: string }).visibilityState;
    });
    await until(() => on.there(item.id).description === "Hidden", "the text of a hidden tab");
    await box().fill("Gone");
    await page.evaluate(() => dispatchEvent(new PageTransitionEvent("pagehide")));
    await until(() => on.there(item.id).description === "Gone", "the text of a page that goes");
    assert.equal(await box().count(), 1);
  });

  test("whoever comes back to the window goes on where they were", async () => {
    const item = long();
    const page = await on.open(`board/${item.id}`);
    const area = await edit(page, "Begun");
    // A window that is left takes the focus from the box, which stays the one that has it in the page.
    await area.evaluate((box) => box.dispatchEvent(new FocusEvent("focusout", { bubbles: true })));
    await page.waitForTimeout(50);
    assert.equal(acts(), 0, "the text was not left");
    await page.keyboard.type(", and more");
    assert.equal(await box().inputValue(), "Begun, and more");
  });

  for (const back of ["loads its page again", "comes back to it"]) test(`a text that met the end of the sign-in is sent as it is after the next one, when its writer ${back}`, async () => {
    const item = long();
    const page = await on.open(`board/${item.id}`);
    await edit(page, "Written before");
    on.server.switches.signedOut = true;
    await away();
    await until(() => acts() === 1, "the write that is not let in");
    await page.getByRole("heading", { name: "You are signed out here" }).waitFor();
    await page.locator(".kept pre").getByText("Written before").waitFor();
    on.server.switches.signedOut = false;
    if (back === "comes back to it") await page.evaluate(() => dispatchEvent(new Event("focus")));
    else await page.reload();
    await box().waitFor();
    assert.equal(await box().inputValue(), "Written before");
    assert.equal(await panel(page).getByRole("alert").count(), 0);
    await box().focus();
    await page.keyboard.press("Escape");
    await until(() => on.there(item.id).description === "Written before", "the text, with nothing changed in it");
    await until(async () => (await page.getByText("This was not done.").count()) === 0, "that it was refused said no longer");
  });

  test("a text that met the end of the sign-in as its writer went on is said to be not on the board, until it is", async () => {
    const item = long();
    const page = await on.open(`board/${item.id}`);
    await edit(page, "Written before");
    on.server.switches.signedOut = true;
    await page.getByRole("link", { name: "Home" }).first().click();
    await page.getByRole("heading", { name: "You are signed out here" }).waitFor();
    on.server.switches.signedOut = false;
    await page.evaluate(() => dispatchEvent(new Event("focus")));
    await told().getByText("This was not done.").waitFor();
    assert.equal(await told().getByText("edited").count(), 0);
    await told().getByRole("button", { name: "Open it" }).click();
    await box().focus();
    assert.equal(await box().inputValue(), "Written before");
    await page.keyboard.press("Escape");
    await until(() => on.there(item.id).description === "Written before", "the text on the board");
    await until(async () => (await page.getByText("This was not done.").count()) === 0, "that it was refused said no longer");
  });

  test("a page is not left without a question while the server does not answer", async () => {
    const page = await on.open(`board/${long().id}`);
    const asked: string[] = [];
    page.on("dialog", (dialog) => (asked.push(dialog.type()), void dialog.accept()));
    await edit(page, "Typed last");
    on.server.switches.down = true;
    await away();
    // The app tries again only when it has heard that nobody answered. A browser can send one request twice by itself.
    await until(() => acts() > 2, "a try after another");
    await page.goto("about:blank");
    assert.deepEqual(asked, ["beforeunload"]);
  });

  test("signing out stops for a text that is not answered in time", async () => {
    const page = await on.open(`board/${long().id}`);
    // It is never answered: the app gives it five seconds.
    await page.route("**/app/api/act", () => {});
    await edit(page, "Typed last");
    await page.locator(".side .account").click();
    await page.getByRole("button", { name: "Sign out", exact: true }).click();
    await page.getByText("What you wrote last is not on the board.").first().waitFor();
    assert.equal(on.server.asked.get("sign-out") ?? 0, 0);
  });

  test("a write goes in a request that outlives its page, unless it is too long for one", async () => {
    // A server on this machine has the request before the page is gone, so what is looked at is how it was made.
    await on.page.addInitScript(() => {
      const [real, made] = [fetch, [] as boolean[]];
      Object.assign(globalThis, { made, fetch: (path: string, init: RequestInit) => (/act$/.test(path) && made.push(!!init.keepalive), real(path, init)) });
    });
    const item = long();
    const page = await on.open(`board/${item.id}`);
    await edit(page, "Short");
    await page.keyboard.press("Escape");
    await until(() => on.there(item.id).description === "Short", "the short one");
    // 25,000 signs are 75,000 bytes, and a browser refuses such a request at once.
    const much = "\u6f22".repeat(25_000);
    await edit(page, much);
    await page.keyboard.press("Escape");
    await until(() => on.there(item.id).description === much, "the long one");
    assert.deepEqual(await page.evaluate(() => (globalThis as unknown as { made: boolean[] }).made), [true, false]);
  });
});
