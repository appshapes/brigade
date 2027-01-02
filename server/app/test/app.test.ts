// What is shown, and the shell: the side bar, the pages, the menus and the panel.

import assert from "node:assert/strict";
import { describe, test } from "node:test";
import type { Page, Request } from "playwright-core";
import type { Act } from "../src/shapes.ts";
import { elsewhere, TEAMS } from "../standin/server.ts";
import { card, chip, column, dialog, drag, looked, panel, Session, stopsTheClock, until, waiting } from "./browser.ts";
import { on, send } from "./chromium.ts";
import { withEachLetters } from "./letters.ts";
import { hasEnded } from "../src/core/view.ts";
import { inEachZone } from "./when.ts";

describe("what is shown", () => {
  test("the board has every open work item, in its list, and says what a hidden list holds", async () => {
    const page = await on.open();
    for (const { key, name, hidden } of on.board().lists) {
      const there = [...on.board().held.values()].filter(({ whole }) => whole.list === key && !hasEnded(whole) && !whole.kind).length;
      if (hidden) await page.getByRole("button", { name: `${there} put off` }).waitFor();
      else assert.equal(await column(page, key).locator("h2").textContent(), `${name} ${there}`);
    }
    // One is in a list that the board has no more: it is shown, and the list can come back.
    const past = page.locator("section.column", { hasText: "Not on the board any more" });
    assert.equal(await past.locator("[data-id]").count(), 1);
    await past.getByRole("button").click();
    await until(() => on.board().lists.at(-1)!.name === "Ideas", "the list on the board again");
    await column(page, on.board().lists.at(-1)!.key).locator("[data-id]").waitFor();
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
    const fits = [...on.board().held.values()].filter(({ whole }) => !hasEnded(whole) && !whole.kind && whole.tags.includes("billing") && /the/i.test(whole.title));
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
    assert.match(await comment.innerText(), /sam\s+in (the coding session )?worker/);
    // The first that a session did says what that is, and the others are short.
    assert.equal((await panel(page).locator(".story").innerText()).split("in the coding session ").length, 2);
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

  test("search finds a work item by its whole key from another tool, before what only names it", async () => {
    const item = on.some(() => true);
    const other = on.some(({ id }) => id !== item.id);
    on.board().held.get(item.id)!.whole.key = "FERRY-941";
    elsewhere(on.board(), { do: "comment", id: other.id, text: "As FERRY-941 has it." });
    const page = await on.open("search?words=ferry-941");
    await page.locator(`.hits [data-id="${other.id}"]`).waitFor();
    const hits = page.locator(".hits [data-id]");
    assert.equal(await hits.first().getAttribute("data-id"), item.id);
    assert.equal(await hits.first().locator(".number").textContent(), "FERRY-941");
  });

  test("search finds what is in a text only the server has", async () => {
    const item = on.some(() => true);
    elsewhere(on.board(), { do: "comment", id: item.id, text: "The word is quillwort." });
    const page = await on.open("search");
    await page.keyboard.type("QUILLwort");
    const hit = page.locator(".hits a");
    // Whoever types slowly sees what the first letters find before.
    await hit.locator("mark").getByText("quillwort", { exact: true }).waitFor();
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
    assert.equal(await part("Comments and answers").count(), 0, "nothing waits that nobody asked");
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

  withEachLetters(test, "a comment on one's own work item waits at Home until that work item was opened, however often Home is looked at", async () => {
    quiet();
    const page = await on.open("home");
    await page.getByRole("region", { name: "Your work" }).waitFor();
    await on.open();
    const you = on.board().people[0]!.id;
    const mine = on.some(({ assignee_id }) => assignee_id === you);
    elsewhere(on.board(), { do: "comment", id: mine.id, text: "Which **address** is meant?" });
    const others = [...on.board().held.values()].filter(({ whole }) => whole.assignee_id !== you && !hasEnded(whole)).slice(0, 12);
    for (const { whole } of others) elsewhere(on.board(), { do: "comment", id: whole.id, text: "Seen" });
    await on.open("home");
    const waits = page.getByRole("region", { name: "Comments and answers" });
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
    const more = page.getByRole("button", { name: "Something new for you" });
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
    const waits = page.getByRole("region", { name: "Comments and answers" });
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

  withEachLetters(test, "Home is there at once, with room for what waits, and nothing on it moves when that is filled", async () => {
    quiet();
    const you = on.board().people[0]!.id;
    const mine = [...on.board().held.values()].map(({ whole }) => whole).filter(({ assignee_id, state, kind }) => assignee_id === you && !hasEnded({ state }) && !kind).slice(0, 3);
    for (const { id } of mine) elsewhere(on.board(), { do: "comment", id, text: "Which one?" });
    const { page } = on;
    // The page's clock stands still, and the texts come when this says so.
    await stopsTheClock(page);
    let answer = () => {};
    let held = new Promise<void>((over) => (answer = over));
    let asked = 0;
    await page.route("**/item", async (route) => {
      asked++;
      await held;
      await route.continue();
    });
    const [work, waits] = ["Your work", "Comments and answers"].map((name) => page.getByRole("region", { name }));
    await on.open("home");
    await until(() => asked >= 3, "the texts asked for");
    // There is room for what is still read, and it is filled in place.
    await waits!.getByText("Looking for comments and answers…").waitFor();
    const { y } = (await work!.boundingBox())!;
    answer();
    await waits!.getByText("Nothing else to read.").waitFor();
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
    const mine = [...on.board().held.values()].map(({ whole }) => whole).filter(({ assignee_id, state, kind }) => assignee_id === you!.id && !hasEnded({ state }) && !kind).slice(0, 4);
    const session = (id: string, text: string) => on.board().act(crypto.randomUUID(), { do: "comment", id, text }, { person: you!, session: "worker" });
    for (const { id } of mine.slice(0, 2)) session(id, "Half done.");
    // One is answered already, in another browser.
    on.board().act(crypto.randomUUID(), { do: "comment", id: mine[2]!.id, text: "Which address?" }, { person: sam! });
    on.board().act(crypto.randomUUID(), { do: "comment", id: mine[2]!.id, text: "The new one." }, { person: you! });
    const { page } = on;
    const [work, waits] = ["Your work", "Comments and answers"].map((name) => page.getByRole("region", { name }));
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

  withEachLetters(test, "Home does not wait for the older ones, and they join those that are folded away", async () => {
    const { page } = on;
    const you = on.board().people[0]!;
    const at = (minutes: number) => new Date(Date.now() - 86_400_000 - minutes * 60_000).toISOString();
    [...on.board().held.values()].map(({ whole }) => whole).filter(({ state, kind }) => !hasEnded({ state }) && !kind).slice(0, 40).forEach((whole, nth) => Object.assign(whole, {
      assignee: you.name, assignee_id: you.id, updated_at: at(nth), comments: [{ at: at(nth), text: `Said ${nth}`, by: "sam", by_id: "5a" }],
    }));
    quiet("Said ");
    await stopsTheClock(page);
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
    const lines = page.getByRole("region", { name: "Comments and answers" }).locator("[data-id]");
    for (const nth of [2, 1]) answers[nth]!();
    await new Promise((over) => setTimeout(over, 100));
    assert.equal(await lines.count(), 0, "one that is not certain yet has no place");
    answers[0]!();
    await until(async () => (await lines.count()) === 3, "the first three in their places");
    assert.match((await lines.allInnerTexts()).join(), /Said 0[^]*Said 1[^]*Said 2/);
    await until(async () => (answerAll(), (await page.getByRole("button", { name: "Show 34 more" }).count()) === 1), "all of them");
    assert.deepEqual([(await work.boundingBox())!.y, await page.locator(".late button").count()], [y, 0]);
  });

  withEachLetters(test, "the owner's question has its row from the start, and keeps none once there is none", async () => {
    const { page } = on;
    let answer = () => {};
    let held = new Promise<void>((over) => (answer = over));
    let has = true;
    await stopsTheClock(page);
    await page.route("**/people", async (route) => {
      await held;
      const waiting = has ? [{ line: "b7710c4e", human_label: "sam@example.com", apart: false }] : [];
      // The page can have been left meanwhile, and its question with it.
      await route.fulfill({ json: { ok: true, protocol_version: "1", result: { team_ref: TEAMS.large, people: [], move_done: true, waiting } } }).catch(() => undefined);
    });
    await on.open("home", TEAMS.large);
    const [work, waits, owners] = ["Your work", "Comments and answers", "Waiting on you"].map((name) => page.getByRole("region", { name }));
    await owners!.getByText("Looking for questions about who is who…").waitFor();
    const { y } = (await work!.boundingBox())!;
    answer();
    await owners!.getByText("One question about who is who", { exact: true }).waitFor();
    assert.equal(await owners!.locator("h2").innerText(), "Waiting on you 1");
    assert.deepEqual([(await work!.boundingBox())!.y, await page.locator(".late button").count()], [y, 0]);
    has = false;
    await page.reload();
    await until(() => page.evaluate(() => Object.entries(localStorage).some(([key, said]) => key.startsWith("brigade-asked ") && said === "no")), "the answer kept");
    // The question is still asked for. With no row for it the page looks for nothing more once all the work is read, and a work item with no
    // line can be the last of it.
    held = new Promise<void>((over) => (answer = over));
    await page.reload();
    await work!.waitFor();
    await until(async () => (await waits!.locator("[data-id]").count()) === 6, "the lines");
    await until(async () => (await waits!.getByText("Looking for comments and answers…").count()) === 0, "nothing more to look for");
    assert.equal(await owners!.count(), 0, "no room for what was not there the last time");
    // So one that comes after all moves nothing, and stands there once they ask for it.
    const top = (await work!.boundingBox())!.y;
    has = true;
    answer();
    const news = page.getByRole("button", { name: "Something new for you" });
    await news.waitFor();
    assert.deepEqual([(await work!.boundingBox())!.y, await owners!.count()], [top, 0]);
    await news.click();
    await owners!.getByText("One question about who is who", { exact: true }).waitFor();
  });

  withEachLetters(test, "the place of the owner's question is as high as the question, however narrow the page is", async () => {
    const { page } = on;
    let answer = () => {};
    let held = Promise.resolve();
    let has = true;
    await page.route("**/people", async (route) => {
      await held;
      const waiting = has ? ["b7710c4e", "b7710c4f"].map((line) => ({ line, human_label: "sam@example.com", apart: false })) : [];
      await route.fulfill({ json: { ok: true, protocol_version: "1", result: { team_ref: TEAMS.large, people: [], move_done: true, waiting } } }).catch(() => undefined);
    });
    const [work, owners] = ["Your work", "Waiting on you"].map((name) => page.getByRole("region", { name }));
    const item = on.board(TEAMS.large).held.keys().next().value!;
    await on.open("home", TEAMS.large);
    for (const [width, beside] of [[1280, ""], [1280, `/${item}`], [900, ""], [390, ""], [320, ""]] as const)
      for (has of [true, false]) {
        await page.setViewportSize({ width, height: 800 });
        await page.evaluate(() => Object.keys(localStorage).forEach((key) => key.startsWith("brigade-asked ") && localStorage.removeItem(key)));
        held = new Promise<void>((over) => (answer = over));
        await on.open(`home${beside}`, TEAMS.large);
        await owners!.getByText("Looking for questions about who is who…").waitFor();
        await work!.waitFor();
        const height = (await owners!.boundingBox())!.height;
        answer();
        await owners!.getByText(has ? "2 questions about who is who" : /^(Nothing waits on you|No questions about who is who)\.$/, { exact: true }).waitFor();
        assert.equal((await owners!.boundingBox())!.height, height, `${width}${beside && ", with a work item beside it"}, ${has ? "asked" : "not asked"}`);
      }
    // The words break at another width with every machine's letters: at none is the place another one than the question.
    const heights = async () => {
      const all: string[] = [];
      for (let width = 300; width <= 440; width += 4) {
        await page.setViewportSize({ width, height: 800 });
        all.push(`${width}: ${(await owners!.boundingBox())!.height}`);
      }
      return all;
    };
    for (has of [true, false]) {
      await page.evaluate(() => Object.keys(localStorage).forEach((key) => key.startsWith("brigade-asked ") && localStorage.removeItem(key)));
      held = new Promise<void>((over) => (answer = over));
      await on.open("home", TEAMS.large);
      await owners!.getByText("Looking for questions about who is who…").waitFor();
      await work!.waitFor();
      const place = await heights();
      answer();
      await owners!.getByText(has ? "2 questions about who is who" : /^(Nothing waits on you|No questions about who is who)\.$/, { exact: true }).waitFor();
      assert.deepEqual(await heights(), place, has ? "asked" : "not asked");
    }
  });

  withEachLetters(test, "one text that cannot be read holds back the others for ten seconds, and nothing calls them new", async () => {
    quiet();
    const you = on.board().people[0]!.id;
    const mine = [...on.board().held.values()].map(({ whole }) => whole).filter(({ assignee_id, state, kind }) => assignee_id === you && !hasEnded({ state }) && !kind).slice(0, 4);
    // The one that changed last stands first, and no two of them in one millisecond.
    const now = Date.now();
    for (const [nth, { id }] of mine.entries()) {
      elsewhere(on.board(), { do: "comment", id, text: "Which one?" });
      on.board().held.get(id)!.whole.updated_at = new Date(now - nth * 1000).toISOString();
    }
    const first = mine[0]!.id;
    const { page } = on;
    await stopsTheClock(page);
    let read = 0;
    await page.route("**/item", async (route) => {
      if (JSON.parse(route.request().postData()!).id === first) return;
      await route.continue();
      read++;
    });
    await on.open("home");
    const [work, waits] = ["Your work", "Comments and answers"].map((name) => page.getByRole("region", { name }));
    await work!.waitFor();
    const { y } = (await work!.boundingBox())!;
    await until(() => read >= 3, "the others read");
    assert.equal(await waits!.locator("[data-id]").count(), 0);
    await page.clock.runFor(10_000);
    await until(async () => (await waits!.locator("[data-id]").count()) === 3, "the others");
    await waits!.getByText("Looking for comments and answers…").waitFor();
    assert.deepEqual([await page.locator(".late button").count(), (await work!.boundingBox())!.y], [0, y]);
  });

  test("ten texts that cannot be read do not keep the ones behind them from being read", async () => {
    const { page } = on;
    const you = on.board().people[0]!;
    const at = (minutes: number) => new Date(Date.now() - 86_400_000 - minutes * 60_000).toISOString();
    [...on.board().held.values()].map(({ whole }) => whole).filter(({ state, kind }) => !hasEnded({ state }) && !kind).slice(0, 13).forEach((whole, nth) => Object.assign(whole, {
      assignee: you.name, assignee_id: you.id, updated_at: at(nth), comments: [{ at: at(nth), text: `Said ${nth}`, by: "sam", by_id: "5a" }],
    }));
    quiet("Said ");
    await stopsTheClock(page);
    const asked = new Set<number>();
    const numberIn = (request: Request) => Number(on.there(JSON.parse(request.postData()!).id).comments[0]?.text.slice(5) ?? 0);
    await page.route("**/item", async (route) => {
      const nth = numberIn(route.request());
      asked.add(nth);
      // The last one is answered first, and each of the others once the page shows the one after it: two that come together are in the order of their time.
      if (nth >= 10) await until(async () => nth === 12 || (await page.getByText(`Said ${nth + 1}`).count()) > 0, "the one after it");
      if (nth >= 10) await route.continue();
    });
    await on.open("home");
    await until(() => asked.size >= 10, "the first ten asked for");
    await page.clock.runFor(10_000);
    const waits = page.getByRole("region", { name: "Comments and answers" });
    await until(async () => (await waits.locator("[data-id]").count()) === 3, "the three behind them");
    // By then each has the next line as it comes, and moves none that is there.
    assert.deepEqual((await waits.innerText()).match(/Said \d+/g), ["Said 12", "Said 11", "Said 10"]);
  });

  test("the lines that wait stay when the server begins its positions anew", async () => {
    quiet();
    const you = on.board().people[0]!.id;
    const mine = [...on.board().held.values()].map(({ whole }) => whole).filter(({ assignee_id, state, kind }) => assignee_id === you && !hasEnded({ state }) && !kind).slice(0, 8);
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
    const lines = page.getByRole("region", { name: "Comments and answers" }).locator("[data-id]");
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
    const mine = [...on.board().held.values()].map(({ whole }) => whole).filter(({ assignee_id, state, kind }) => assignee_id === you && !hasEnded({ state }) && !kind).slice(0, 11);
    for (const { id } of mine.slice(0, 10)) elsewhere(on.board(), { do: "comment", id, text: "Which one?" });
    const page = await on.open("home");
    await waiting(page, "Show 4 more");
    const lines = page.getByRole("region", { name: "Comments and answers" }).locator("[data-id]");
    await page.getByRole("button", { name: "Show 4 more" }).click();
    assert.equal(await lines.count(), 10);
    elsewhere(on.board(), { do: "comment", id: mine[10]!.id, text: "And here?" });
    const late = page.getByRole("button", { name: "Something new for you" });
    await late.waitFor();
    assert.equal(await lines.count(), 10);
    await late.click();
    assert.equal(await lines.count(), 11);
  });

  test("an old question is found behind however many in which nothing waits, and those are read once", async () => {
    quiet();
    const you = on.board().people[0]!;
    const at = (minutes: number) => new Date(Date.now() - 86_400_000 - minutes * 60_000).toISOString();
    const own = [...on.board().held.values()].map(({ whole }) => whole).filter(({ state, kind }) => !hasEnded({ state }) && !kind).slice(0, 75);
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

  withEachLetters(test, "nothing on the board moves when a work item opens, its card is in sight, and what is out of sight is reached by keys", async () => {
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
    await page.getByRole("region", { name: "Comments and answers" }).getByText("Is it done?").waitFor();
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

  test("a star is moved and taken away by keys with a word of it, and what another tab does with one is heard", async () => {
    const [one, two, three] = [on.some(({ list }) => list === "todo"), on.some(({ list }) => list === "doing"), on.some(({ list }) => list === "done")];
    const page = await on.open(`board/${one.id}`);
    const starred = (page: Page) => page.getByRole("list", { name: "Starred" }).getByRole("listitem");
    for (const [nth, { id }] of [one, two, three].entries()) {
      await on.open(`board/${id}`);
      await page.locator(".top button[aria-pressed]").click();
      await until(async () => (await starred(page).count()) === nth + 1, "the star");
    }
    const other = await on.context.newPage();
    await on.open("board", undefined, other);
    await until(async () => (await starred(other).count()) === 3, "the same in the other tab");
    await starred(page).first().getByRole("link").focus();
    await page.keyboard.press("Alt+ArrowDown");
    await page.getByRole("status").getByText(`${three.number} ${three.title} is 2 of 3 among your stars`).waitFor();
    await until(async () => (await starred(other).nth(1).innerText()).includes(three.title), "it in the other tab");
    // The focus goes on to the next one, from the last to the one before, and stays in the side bar when there is none.
    const focused = () => page.evaluate(() => document.activeElement?.closest("nav")?.getAttribute("aria-label") + " " + (document.activeElement?.closest<HTMLElement>("[data-star]")?.dataset.star ?? ""));
    for (const [nth, next] of [[1, `board/${one.id}`], [1, `board/${two.id}`], [0, ""]] as const) {
      await starred(page).nth(nth).getByRole("button").focus();
      await page.keyboard.press("Enter");
      await until(async () => (await focused()) === `The board ${next}`, `the focus on ${next || "a link"}`);
    }
    await until(async () => (await starred(other).count()) === 0, "none in the other tab");
  });

  test("a star that is held while another tab takes it away goes nowhere", async () => {
    const page = await on.open();
    for (const { id } of [on.some(({ list }) => list === "todo"), on.some(({ list }) => list === "doing"), on.some(({ list }) => list === "done")]) {
      await on.open(`board/${id}`);
      await page.locator(".top button[aria-pressed]").click();
    }
    const rows = page.getByRole("list", { name: "Starred" }).getByRole("listitem");
    await until(async () => (await rows.count()) === 3 && on.server.asked.get("star") === 3, "three stars");
    const other = await on.context.newPage();
    await on.open("board", undefined, other);
    await drag(page, rows.nth(0), rows.nth(2), false);
    await page.locator(".stars .dragged").waitFor();
    await other.getByRole("list", { name: "Starred" }).getByRole("listitem").first().getByRole("button").click();
    await until(async () => (await rows.count()) === 2, "one less");
    await page.mouse.up();
    await page.waitForTimeout(100);
    assert.deepEqual([await rows.count(), on.server.asked.get("star")], [2, 4]);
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

  withEachLetters(test, "everything in the board's bar can be clicked at any width, with a work item open too", async () => {
    const item = on.some(({ list }) => list === "todo");
    const page = await on.open(`board/${item.id}`);
    await panel(page).waitFor();
    for (const isAway of [false, true]) {
      if (isAway !== (await page.evaluate(() => "sideAway" in document.documentElement.dataset))) await page.keyboard.press("b");
      // In steps to where the bar is one line. With the side bar the two are there from 989 on, and below that the work item stands alone.
      for (const width of [989, ...Array.from({ length: 26 }, (_, nth) => 761 + 21 * nth)]) {
        await page.setViewportSize({ width, height: 800 });
        const both = isAway || width > 988;
        assert.equal(await page.locator(".board-bar").isVisible(), both, `the bar at ${width}, the side bar ${isAway ? "away" : "there"}`);
        if (both) for (const name of ["Filter", "Display", "All", width < 1280 ? "Later 13 put off" : "13 put off"]) await page.locator(".board-bar").getByRole("button", { name, exact: true }).click({ trial: true });
        const wide = await panel(page).evaluate((aside) => [aside, ...aside.querySelectorAll("header, .body")].filter((one) => one.scrollWidth > one.clientWidth).map((one) => `${one.className || one.tagName} ${one.scrollWidth} of ${one.clientWidth}`));
        assert.deepEqual(wide, [], `the panel at ${width}, the side bar ${isAway ? "away" : "there"}`);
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
      [...on.board().held.values()].filter(({ whole }) => !whole.kind && !hasEnded(whole) && whole.stands !== "later" && fits(whole)).length;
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

  withEachLetters(test, "nothing on the board moves when a work item opens or closes, at any width and whatever the bars hold", async () => {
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

  withEachLetters(test, "a board on which nothing fits says so in whole lines beside an open work item", async () => {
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
    await looked(page);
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
    await part("Comments and answers").locator("[data-id]").click();
    await panel(page).getByLabel("Comment", { exact: true }).fill("It is.");
    await page.keyboard.press(send);
    await until(async () => (await part("Comments and answers").locator("[data-id]").count()) === 0, "nothing that waits");
    await until(async () => !(await part("What changed").locator("h2").innerText()).includes("since"), "nothing that is new");
  });

  test("a session of the person's own answers nothing for them, and all that changed is read, however much of theirs did", async () => {
    quiet();
    const page = await on.open("home");
    const part = (name: string) => page.getByRole("region", { name });
    await part("Your work").waitFor();
    await looked(page);
    await on.open();
    const you = on.board().people[0]!;
    const open = [...on.board().held.values()].map(({ whole }) => whole).filter(({ state, kind, list }) => !hasEnded({ state }) && !kind && list !== "done");
    const mine = open.filter(({ assignee_id }) => assignee_id === you.id).slice(0, 11);
    const others = open.filter(({ assignee_id, assignee }) => !!assignee && assignee_id !== you.id).slice(0, 10);
    assert.deepEqual([mine.length, others.length], [11, 10]);
    for (const { id } of [...mine, ...others]) elsewhere(on.board(), { do: "comment", id, text: "Which of the two?" });
    on.board().act("0123456789abcdef", { do: "comment", id: mine.at(-1)!.id, text: "Half done." }, { person: you, session: "worker" });
    await on.open("home");
    await until(async () => (await part("What changed").locator("h2").innerText()).includes("10 or more since you last looked"), "all ten as new");
    await waiting(page, "Show 5 more");
    assert.equal(await part("Comments and answers").locator(`[data-id="${mine.at(-1)!.id}"]`).getByText("“Which of the two?”").count(), 1);
    // What comes to a line that is folded away is announced.
    const folded = (await part("Comments and answers").locator("[data-id]").evaluateAll((all) => all.map((one) => (one as HTMLElement).dataset.id)));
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

  withEachLetters(test, "on a phone what is known of a work item stands in chips, each with its name, and its text is on the first screen", async () => {
    const page = await on.open();
    await page.setViewportSize({ width: 390, height: 780 });
    const { id } = on.some(({ tags, roadmap }) => tags.length === 0 && !roadmap);
    await on.open(`board/${id}`);
    for (const name of ["List: ", "Assigned to: ", "Tags: None", "Roadmap item: None"]) await panel(page).getByRole("button", { name }).waitFor();
    assert.equal(await panel(page).locator("dt", { hasText: "Tags" }).evaluate((dt) => dt.clientHeight > 1), true, "none of what is said");
    assert.ok((await panel(page).getByRole("region", { name: "Description" }).boundingBox())!.y < 400);
  });

  withEachLetters(test, "the names of two lists that begin alike are told apart on their page, on a phone too", async () => {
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

  withEachLetters(test, "a list's name says that it can be changed, and is as wide as it is long", async () => {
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

  test("what is typed in a field the moment it is drawn stays there: the name of a list", async () => {
    await on.page.addInitScript(() => {
      new MutationObserver((_, me) => {
        const box = document.querySelector<HTMLInputElement>('input[aria-label="The name of the list Todo"]');
        if (!box) return;
        me.disconnect();
        box.focus();
        document.execCommand("selectAll");
        document.execCommand("insertText", false, "Next up");
      }).observe(document, { childList: true, subtree: true });
    });
    const page = await on.open("lists");
    await page.keyboard.press("Enter");
    await page.getByLabel("The name of the list Next up").waitFor();
    assert.equal(on.board().lists.find(({ key }) => key === "todo")!.name, "Next up");
    // Somebody else's name for it is there at once, all the same.
    elsewhere(on.board(), { do: "rename-list", list: "todo", name: "Soon" });
    await page.getByLabel("The name of the list Soon").waitFor();
    assert.equal(await page.getByLabel("The name of the list Soon").inputValue(), "Soon");
  });

  for (const [what, path, name] of [["the words of a search", "search", /^Words in titles/], ["the words of the board's filter", "board?words=", "Words in the title, or a number"]] as const)
    test(`what is typed in a field the moment it is drawn stays there: ${what}`, async () => {
      await on.page.addInitScript(() => {
        new MutationObserver((_, me) => {
          const box = document.querySelector<HTMLInputElement>('input[aria-label^="Words in "]');
          if (!box) return;
          me.disconnect();
          box.focus();
          document.execCommand("insertText", false, "cust");
        }).observe(document, { childList: true, subtree: true });
      });
      const page = await on.open(path);
      const box = page.getByLabel(name);
      await until(() => page.url().endsWith("?words=cust"), "the words in the address");
      assert.equal(await box.inputValue(), "cust");
      await page.keyboard.type("omer");
      await until(() => page.url().endsWith("?words=customer"), "all of the word in the address");
      assert.equal(await box.inputValue(), "customer");
      // Words that come with the address take their place, on the way back and forward again too.
      await page.evaluate(() => (history.pushState(history.state, "", "?words=invoice"), dispatchEvent(new PopStateEvent("popstate"))));
      await until(async () => (await box.inputValue()) === "invoice", "the words of the address");
      await page.goBack();
      await until(async () => (await box.inputValue()) === "customer", "those from before");
      await page.goForward();
      await until(async () => (await box.inputValue()) === "invoice", "and those after them");
    });

  withEachLetters(test, "the longest name of a list leaves the title its room in a search", async () => {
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

  withEachLetters(test, "the words of the title's filter are whole, and what leads on from Home can be hit, on a phone too", async () => {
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
      Object.assign(window, { isHeld: true });
      return Object.assign(answer, { json: () => typed });
    };
  });
  const page = await on.open("people", TEAMS.ours);
  // A letter that came before the answer would leave it waiting for a second one.
  await page.waitForFunction(() => "isHeld" in window);
  await page.getByLabel("Their name").pressSequentially("R");
  await page.getByRole("heading", { name: "In the team" }).locator("xpath=..").locator("li").first().waitFor();
  assert.equal(await page.getByLabel("Their name").inputValue(), "R");
});

test("the owner of a team that moved in is led to the list, confirms it at once but for what is not clear, and says all are here", async () => {
  await stopsTheClock(on.page);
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

test("a question that was answered does not come back with what was asked before that", async () => {
  const board = on.board(TEAMS.large);
  board.people.push({ id: "00000000000000f7", name: "pat" });
  const page = await on.open("people", TEAMS.large);
  const lines = page.locator("section", { hasText: "These wait for your word" }).locator("li");
  await until(async () => (await lines.count()) === 3, "three questions");
  // What is read after the first answer is on its way until the second one is answered too.
  const held: (() => Promise<void>)[] = [];
  await page.route("**/people", async (route) => {
    if (held.length > 0) return route.continue();
    const answer = await route.fetch();
    held.push(() => route.fulfill({ response: answer }));
  });
  await lines.nth(1).getByRole("button", { name: /^No, somebody new/ }).click();
  await until(() => held.length === 1, "what is read after the first answer");
  await lines.nth(0).getByRole("button", { name: /^Yes/ }).click();
  await until(async () => (await lines.count()) === 1, "the first two gone");
  const late = page.waitForResponse("**/people");
  await held[0]!();
  await (await late).finished();
  await page.waitForTimeout(100);
  assert.equal(await lines.count(), 1, "neither is back");
});

test("who is there is read once an answer is taken, and a refusal of it is said", async () => {
  const page = await on.open("people", TEAMS.large);
  const lines = page.locator("section", { hasText: "These wait for your word" }).locator("li");
  await until(async () => (await lines.count()) === 2, "two questions");
  let go = () => {};
  const held = new Promise<void>((over) => (go = over));
  await page.route("**/part-installation", async (route) => (await held, route.continue()));
  const read = on.server.asked.get("people")!;
  await lines.getByRole("button", { name: /^No, somebody new/ }).click();
  await page.waitForTimeout(200);
  assert.equal(on.server.asked.get("people"), read, "nothing is read before the answer is taken");
  go();
  await until(async () => (await lines.count()) === 1, "the question gone");
  on.server.switches.failing.set("remove", { code: "invalid_input", message: "They own something here.", retryable: false });
  await page.getByRole("button", { name: "Remove pat" }).click();
  await dialog(page).getByRole("button", { name: "Remove pat" }).click();
  await page.locator("main").getByRole("alert").getByText("They own something here.").waitFor();
});

test("the owner reads that somebody had the name before, where they have it no more", async () => {
  const said = async (labels: string[], name: string, human_label: string) => {
    const page = await on.open("people", TEAMS.large);
    await page.route("**/people", async (route) => {
      if (route.request().method() !== "POST") return route.continue();
      const answer = await (await route.fetch()).json();
      const { waiting, people } = answer.result;
      const line = waiting.find(({ principal_ref }: { principal_ref?: string }) => principal_ref);
      line.human_label = human_label;
      Object.assign(people.find(({ person_id }: { person_id: string }) => person_id === line.person_id), { labels, name });
      return route.fulfill({ json: answer });
    });
    await page.reload();
    const question = page.locator("section", { hasText: "These wait for your word" }).locator("li", { hasText: "calls its user" });
    return (await question.locator("span").first().innerText()).replace(/^.*calls its user /, "");
  };
  assert.equal(await said(["pat"], "pat", "robin"), "robin. Is that pat in the list below, who had that name before? Somebody else could be meant.");
  assert.equal(await said([], "Max", "max"), "max. Is that Max in the list below? Somebody else could be meant.");
  assert.equal(await said(["pat@example.com"], "Robin", "PAT"), "PAT. Is that Robin in the list below? Somebody else could be meant.");
  assert.equal(await said([], "Max", "max@example.com"), "max@example.com. Is that Max in the list below? Somebody else could be meant.");
  // Who was invited by one name and is shown by another has the first one still, which the board alone says.
  const pat = on.board(TEAMS.large).people.find(({ id }) => id === "00000000000000c2")!;
  Object.assign(pat, { name: "Max Weber", named: { label: "Max", by_id: pat.id, at: "2026-03-01T08:00:00Z" } });
  assert.equal(await said([], "Max Weber", "max"), "max. Is that Max Weber (Max) in the list below? Somebody else could be meant.");
});

test("somebody who signed in from a computer with a colleague's name is asked about for that", async () => {
  const asks = async (change: { human_label?: string; accounts?: object[]; into?: { name: string; labels: string[] } }) => {
    const board = on.board(TEAMS.large);
    if (!board.people.some(({ id }) => id === "00000000000000f7")) board.people.push({ id: "00000000000000f7", name: "pat" });
    const page = await on.open("people", TEAMS.large);
    await page.route("**/people", async (route) => {
      if (route.request().method() !== "POST") return route.continue();
      const answer = await (await route.fetch()).json();
      const came = answer.result.people.find(({ person_id }: { person_id: string }) => person_id === "00000000000000f7");
      came.installations = [{ principal_ref: "9b0f7c52-6f0e-4d43-8f1c-0000000000f7", human_label: "Pat", active: true, confirmed: true, ...change }];
      if (change.accounts) came.accounts = change.accounts;
      const { into } = answer.result.waiting.find(({ person_id }: { person_id: string }) => person_id === came.person_id);
      Object.assign(answer.result.people.find(({ person_id }: { person_id: string }) => person_id === into), change.into);
      return route.fulfill({ json: answer });
    });
    await page.reload();
    const line = page.locator("section", { hasText: "These wait for your word" }).locator("li").filter({ hasText: /pat \(2\)|quinn/, has: page.getByRole("button", { name: "No, two people" }) });
    await line.getByRole("button", { name: "No, two people" }).waitFor();
    return line.locator("span").first().innerText();
  };
  assert.equal(await asks({}), "pat (2) signed in from a computer that calls its user pat. Is that the same person as pat (1) in the list below? Somebody else could be meant.");
  // Without a computer of that name, or without an account, only the two names are known.
  for (const change of [{ human_label: "pat@desk" }, { accounts: [] }]) assert.equal(await asks(change), "Are pat (2) and pat (1), both in the list below, one person?");
  // The other one was never called so: it is not said of them that they were.
  const into = { name: "quinn", labels: ["quinn"] };
  assert.equal(await asks({ into }), "Are pat and quinn, both in the list below, one person?");
});

inEachZone(test, "each question to the owner says what it is about, whoever is called the same, and joining asks once more", async () => {
  const board = on.board(TEAMS.large);
  // Somebody who came by a link, and is called as the one who was there.
  board.people.push({ id: "00000000000000f7", name: "pat" });
  const page = await on.open("people", TEAMS.large);
  const lines = page.locator("section", { hasText: "These wait for your word" }).locator("li");
  await lines.first().waitFor();
  const asked = await lines.evaluateAll((all) => all.map((line) => line.querySelector("span")!.innerText));
  // Here a day always has its year.
  const day = (at: string) => new Date(at).toLocaleDateString("en-US", { dateStyle: "long" });
  assert.deepEqual(asked, [
    `Some work on the board is from before ${day("2026-02-03T08:00:00Z")} and is signed sam@example.com. Did sam@example.com in the list below do it?`,
    `A computer joined the team on ${day("2026-03-02T12:00:00Z")} and calls its user pat. Is that pat (1) in the list below? Somebody else could be meant.`,
    "Are pat (2) and pat (1), both in the list below, one person?",
  ]);
  const team = page.locator("section", { has: page.getByRole("heading", { name: "In the team" }) }).locator("li");
  for (const name of ["pat (1)", "pat (2)"]) assert.equal(await team.filter({ hasText: name }).locator(":scope > span").getByText(name).count(), 1);
  await lines.nth(2).getByRole("button", { name: /^Yes/ }).click();
  await dialog(page).getByText("Everything pat (2) did and is assigned to goes to pat (1). This cannot be undone.").waitFor();
  assert.equal(on.server.asked.get("confirm-list"), undefined);
  await dialog(page).getByRole("button", { name: "Yes, one person" }).click();
  await until(() => board.people.length === 6, "the two are one");
  const names = () => team.locator(":scope > span:not(.space)").allInnerTexts();
  await until(async () => (await names()).filter((name) => /^pat\b/.test(name)).length === 1, "one pat is left");
  assert.ok(!(await names()).some((name) => name.includes("(1)")), "one alone has no number");
});
