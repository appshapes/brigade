// Every act by mouse and by keyboard, the order in a list, and what happens when an act does not go well.

import assert from "node:assert/strict";
import { describe, test } from "node:test";
import type { Locator, Page } from "playwright-core";
import { isOff } from "../src/core/view.ts";
import type { Refusal } from "../src/shapes.ts";
import { elsewhere, TEAMS } from "../standin/server.ts";
import { card, chip, choose, column, dialog, drag, edit, hold, panel, tabTo, until } from "./browser.ts";
import { on, told, send, standing, inList } from "./chromium.ts";
import { withEachLetters } from "./letters.ts";
import { hasEnded } from "../src/core/view.ts";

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
    await until(() => hasEnded(on.there(item.id)), "it closed at the server");
    const whole = on.there(item.id);
    assert.deepEqual(
      [whole.list, whole.assignee, whole.roadmap, whole.title, whole.description, whole.comments.at(-1)?.text],
      ["review", "pat", on.board().order[3], "Another title", "Another text", "Said with the mouse"],
    );
    assert.notDeepEqual(whole.tags, item.tags);
    await card(page, item.id).waitFor({ state: "detached" });
    await beside.getByRole("button", { name: "Reopen" }).click();
    await card(page, item.id).waitFor();
    await until(() => !hasEnded(on.there(item.id)), "it open again at the server");
  });

  test("Home says that all is put off, and not that there is nothing", async () => {
    const you = on.board().people[0]!.id;
    for (const id of on.board().order) if (!hasEnded(on.there(id))) elsewhere(on.board(), { do: "state", id, is: "later" });
    for (const { whole } of [...on.board().held.values()]) if (whole.assignee_id === you && !hasEnded(whole) && !whole.kind) elsewhere(on.board(), { do: "state", id: whole.id, is: "later" });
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
    const hidden = [...on.board().held.values()].filter(({ whole }) => whole.list === "later" && !hasEnded(whole) && !whole.kind).length;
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
    const waits = () => on.there(item.id).waits_on!.map((wait) => ("item" in wait ? wait.item : "member" in wait ? wait.member : ""));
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

  withEachLetters(test, "Home says what waits on this person, and announces what comes later", async () => {
    const you = on.board().people[0]!;
    const [one, two] = [...on.board().held.values()].map(({ whole }) => whole).filter(({ state, kind, list, assignee_id }) => !hasEnded({ state }) && !kind && list === "doing" && assignee_id !== you.id);
    const ask = (id: string, words: string) => elsewhere(on.board(), { do: "waits", id, on: [{ member: you.name, member_id: you.id, for: words }] });
    ask(one!.id, "a yes to the wording");
    const page = await on.open("home");
    const part = page.getByRole("region", { name: "Waiting on you" });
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
    await page.getByRole("button", { name: /new for you|new things for you/ }).click();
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
    await page.getByRole("button", { name: /new for you|new things for you/ }).click();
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
    const [one, two, three] = [...on.board().held.values()].map(({ whole }) => whole).filter(({ state, kind, list, assignee_id }) => !hasEnded({ state }) && !kind && list === "todo" && assignee_id !== you.id);
    const ask = (id: string) => elsewhere(on.board(), { do: "waits", id, on: [{ member: you.name, member_id: you.id, for: "a yes" }] });
    ask(one!.id);
    ask(two!.id);
    const page = await on.open("home");
    const lines = page.getByRole("region", { name: "Waiting on you" }).locator("[data-id]");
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
    const [dropped, ...rest] = [...on.board().held.values()].map(({ whole }) => whole).filter(({ roadmap, state }) => roadmap === goal && !hasEnded({ state }));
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

  withEachLetters(test, "a full name shows whole in the field for it, or the field has all the room there is, and the button beside it is on the page", async () => {
    for (const [where, field, button, words] of [["people", "Their name", "Make a link", "Maximiliana Featherstone-Lund"], ["lists", "The name of a new list", "Add", "Waiting for the harbour master"]] as const) {
      const page = await on.open(where, TEAMS.large);
      const box = page.getByLabel(field);
      await box.fill(words);
      for (const width of [1280, 390, 320]) {
        await page.setViewportSize({ width, height: 800 });
        const [has, needs] = await box.evaluate((one: HTMLInputElement) => [one.clientWidth, one.scrollWidth]);
        const its = page.getByRole("button", { name: button, exact: true });
        const [ends, row] = await its.evaluate((one) => [one, one.closest(".row")!].map((of) => of.getBoundingClientRect().right));
        // Whether a name is whole on a phone is for its letters to say, which are wider on one machine than on another.
        if (width === 1280) assert.equal(needs, has, `${words} at ${width}`);
        else assert.ok(Math.abs(row! - ends!) < 1, `${button} ends at ${ends} of ${row}, at ${width}`);
        assert.ok(ends! <= width, `${button} at ${width}`);
      }
    }
  });

  withEachLetters(test, "a roadmap item is dragged by all of its row, which opens nothing, and a click on it opens it", async () => {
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
    const { number, title } = on.there(before[0]!);
    await page.locator(".told").getByText(`${number} "${title}" is 3 of ${before.length} under Next on the roadmap`).waitFor();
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

  withEachLetters(test, "a finger on a roadmap row scrolls the page, and drags by the handle alone", async () => {
    on.board().order.forEach((id) => standing(id, "todo"));
    const page = await on.open("roadmap");
    const row = page.locator('[data-part="next"] .roadmap > li').first();
    await row.waitFor();
    for (const [part, holds] of [[".title", 0], ["progress", 0], [".handle", 1]] as const) {
      const at = row.locator(".goal").locator(part).first();
      const { x, y } = (await at.boundingBox())!;
      const touch = (type: string, down: number) =>
        at.dispatchEvent(type, { bubbles: true, cancelable: true, pointerType: "touch", pointerId: 7, button: 0, buttons: 1, clientX: x + 4, clientY: y + 4 + down });
      await touch("pointerdown", 0);
      await touch("pointermove", 40);
      await touch("pointermove", 90);
      assert.equal(await page.locator(".dragged").count(), holds, part);
      await touch("pointercancel", 90);
      await page.locator(".dragged").waitFor({ state: "detached" });
    }
    assert.equal(on.server.asked.get("act"), undefined);
  });

  withEachLetters(test, "a held row goes before the row that is marked, whatever others do to the roadmap and wherever the page scrolls", async () => {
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
    await page.getByText("Where is the team going?").waitFor();
    assert.equal(await page.locator("[data-part]").count(), 0);
    await page.getByRole("button", { name: "Add the first goal" }).click();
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

  withEachLetters(test, "a drag on the roadmap goes by the roadmap as it is when it is let go", async () => {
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
    for (const goal of [second!, third!]) for (const { whole } of [...on.board().held.values()]) if (whole.roadmap === goal && !hasEnded(whole)) elsewhere(on.board(), { do: "state", id: whole.id, is: "done" });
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
    // Its own page says the same of it, and asks the same; one that is under way says where it stands.
    await part("To settle").locator("[data-id]").first().click();
    await panel(page).getByRole("note").getByText("Nothing of it is left on the lists. Has it ended?").waitFor();
    assert.match(await panel(page).locator("dl").first().innerText(), /Stands:\s*To settle/);
    await panel(page).getByRole("note").getByRole("button").click();
    await dialog(page).getByRole("option", { name: /^Done/ }).waitFor();
    await page.keyboard.press("Escape");
    await part("Now").locator(".goal [data-id]").first().click();
    await until(async () => /Stands:\s*On the roadmap, under Now/.test(await panel(page).locator("dl").first().innerText()), "where the other stands");
    assert.equal(await panel(page).getByRole("note").count(), 0);
    await page.keyboard.press("Escape");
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
    await dialog(page).getByText(/^The \d+ work items in it stay/).waitFor();
    await dialog(page).getByRole("button", { name: "Take it off" }).click();
    await until(() => names() === "Later,Todo,Doing,Blocked,Done", "it off the board");
    await page.getByRole("button", { name: "Bring back Check" }).click();
    await until(() => names() === "Later,Todo,Doing,Blocked,Done,Check", "it back");
  });

  test("a list with open work goes off the board only by the page that says how much is in it", async () => {
    const page = await on.open("lists");
    const board = on.board();
    const names = () => board.lists.map(({ name }) => name).join();
    const undo = () => page.getByRole("button", { name: "Undo" }).click();
    // What was in a list when it was brought back goes with it again.
    const { length } = [...board.held.values()].filter(({ whole }) => whole.list === "review" && !isOff(whole));
    assert.ok(length > 1);
    await page.getByRole("button", { name: "Take off the board: Review" }).click();
    await dialog(page).getByText(`The ${length} work items in it stay`).waitFor();
    await dialog(page).getByRole("button", { name: "Take it off" }).click();
    await until(() => names() === "Later,Todo,Doing,Done", "it off the board");
    await page.getByRole("button", { name: "Bring back Review" }).click();
    await until(() => names() === "Later,Todo,Doing,Done,Review", "it back");
    await undo();
    await until(() => names() === "Later,Todo,Doing,Done", "it gone again, with what was in it");
    // Work that came to a new list since is no part of what is undone.
    await page.getByLabel("The name of a new list").fill("Blocked");
    await page.getByRole("button", { name: "Add", exact: true }).click();
    await until(() => names() === "Later,Todo,Doing,Done,Blocked", "the new list");
    const { id } = on.some(({ list }) => list === "todo");
    elsewhere(board, { do: "move", id, list: "blocked" });
    await page.locator(".settings li", { has: page.getByLabel("The name of the list Blocked") }).getByText("1 open", { exact: true }).waitFor();
    // As the board has it: what is put off is not open.
    elsewhere(board, { do: "state", id, is: "later" });
    await page.locator(".settings li", { has: page.getByLabel("The name of the list Blocked") }).getByText("0 open, 1 put off", { exact: true }).waitFor();
    elsewhere(board, { do: "state", id, is: "open" });
    await page.locator(".settings li", { has: page.getByLabel("The name of the list Blocked") }).getByText("1 open", { exact: true }).waitFor();
    await undo();
    await told().getByText("Blocked holds 1 work item, so nothing was taken off the board.").waitFor();
    assert.equal(names(), "Later,Todo,Doing,Done,Blocked");
    await page.getByRole("button", { name: "Take off the board: Blocked" }).click();
    await dialog(page).getByText("The 1 work item in it stays").waitFor();
    await dialog(page).getByRole("button", { name: "Take it off" }).click();
    await until(() => names() === "Later,Todo,Doing,Done", "it off the board");
    assert.equal(on.there(id).list, "blocked");
  });

  test("a roadmap item that an older Brigade put in a list is called one, and whoever changes the lists reads what they were", async () => {
    const board = on.board();
    const names = () => board.lists.map(({ name }) => name).join();
    elsewhere(board, { do: "lists", was: board.lists.map(({ key }) => key), lists: [...board.lists.map(({ key }) => key), "Goals"] });
    const goal = board.order.find((id) => !on.there(id).list)!;
    const puts = (list: string) => {
      on.board().held.get(goal)!.whole.list = list;
      elsewhere(board, { do: "comment", id: goal, text: "Seen." });
    };
    puts("goals");
    const page = await on.open("lists");
    await page.locator(".settings li", { has: page.getByLabel("The name of the list Goals") }).getByText("0 open", { exact: true }).waitFor();
    // Without the word that its question sends, the act is refused, and says of what.
    const was = board.lists.map(({ key }) => key);
    assert.throws(() => elsewhere(board, { do: "lists", was, lists: was.slice(0, -1) }), /Goals holds 1 roadmap item, so nothing was taken off the board\./);
    await page.getByRole("button", { name: "Take off the board: Goals" }).click();
    const words = (await dialog(page).innerText()).replace(/\s+/g, " ");
    assert.match(words, /No open work item is in it\. An older Brigade put a roadmap item in it, which stays on the roadmap\. It can be brought back\./);
    await dialog(page).getByRole("button", { name: "Take it off" }).click();
    await until(() => names() === "Later,Todo,Doing,Review,Done", "it off the board");
    await page.getByText("The lists are now Later, Todo, Doing, Review, Done; they were Later, Todo, Doing, Review, Done, Goals").waitFor();
    // One that comes back has its name there, and not its key.
    await page.getByRole("button", { name: "Bring back Goals" }).click();
    await page.getByText("The lists are now Later, Todo, Doing, Review, Done, Goals; they were Later, Todo, Doing, Review, Done", { exact: true }).waitFor();
    puts("review");
    const { length } = [...board.held.values()].filter(({ whole }) => whole.list === "review" && !isOff(whole) && !whole.kind);
    await page.getByRole("button", { name: "Take off the board: Review" }).click();
    await dialog(page).getByText(new RegExp(`The ${length} work items in it stay, .* An older Brigade put a roadmap item in it`)).waitFor();
  });

  test("a list that was said to be empty stays when work comes to it before the server hears of it", async () => {
    const page = await on.open("lists");
    const board = on.board();
    await page.getByLabel("The name of a new list").fill("Soon");
    await page.getByRole("button", { name: "Add", exact: true }).click();
    await until(() => board.lists.at(-1)!.key === "soon", "the new list");
    await page.getByRole("button", { name: "Take off the board: Soon" }).click();
    await dialog(page).getByText("No open work item is in it.").waitFor();
    // The act waits on its way, and the work comes first.
    let hold!: () => void;
    const held = new Promise<void>((go) => (hold = go));
    let sent = false;
    await page.route("**/act", async (route) => {
      sent = true;
      await held;
      await route.continue();
    });
    await dialog(page).getByRole("button", { name: "Take it off" }).click();
    await until(() => sent, "the act on its way");
    const { id } = on.some(({ list }) => list === "todo");
    elsewhere(board, { do: "move", id, list: "soon" });
    hold();
    await told().getByText("Soon holds 1 work item, so nothing was taken off the board.").waitFor();
    assert.equal(board.lists.at(-1)!.key, "soon");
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
    assert.match(await dialog(page).innerText(), /Everything Noor Haddad did and is assigned to goes to sam@example.com/);
    assert.equal(board.people.length, 6);
    await dialog(page).getByRole("button", { name: "Yes, one person" }).click();
    await until(() => board.people.length === 5, "the two are one");
  });
});

describe("every act with the keyboard alone", () => {
  const inOrder = (list: string) =>
    [...on.board().held.values()].map(({ whole }) => whole).filter((one) => one.list === list && !one.kind && !hasEnded(one)).sort((a, b) => (a.place < b.place ? -1 : 1)).map(({ id }) => id);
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
    await until(() => !hasEnded(on.there(id)), "it open again");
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
    const press = async (name: string, way?: "Shift+Tab") => {
      await tabTo(page, page.getByRole("button", { name }), way);
      await page.keyboard.press("Enter");
    };
    await press("Move Later down");
    await until(() => names() === "Todo,Later,Doing,Review,Done", "the new order");
    await tabTo(page, page.getByLabel("The name of the list Done"));
    await page.keyboard.press("ControlOrMeta+a");
    await page.keyboard.type("Shipped");
    await page.keyboard.press("Enter");
    await until(() => names() === "Todo,Later,Doing,Review,Shipped", "the new name");
    // It is before that: in Firefox the way on from the end of a page is to the browser's own bars.
    await press("Take off the board: Review", "Shift+Tab");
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
    // The pointer has moved, and so means the card that it is over now, which can stand where the other one stood.
    await page.mouse.move(0, 0);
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

  /** Waits until a list scrolls no more: some frames in which it stood still. */
  const rests = (list: Locator) => list.evaluate((list) => new Promise<void>((over) => {
    let [was, still] = [NaN, 0];
    const look = () => {
      still = list.scrollTop === was ? still + 1 : 0;
      was = list.scrollTop;
      if (still < 10) requestAnimationFrame(look);
      else over();
    };
    look();
  }));

  withEachLetters(test, "a key goes on with a card until somebody scrolls, goes to another page or the card is gone", async () => {
    const page = await on.open();
    await follow(page);
    const acts = () => on.server.asked.get("act") ?? 0;
    const [a, b] = inList("todo") as [string, string];
    await card(page, a).hover();
    await page.keyboard.press("i");
    await until(() => acts() === 1, "the first key's act");
    // What scrolls soon after the wheel is the person's, and a busy machine can take longer than that to scroll.
    await page.evaluate(() => {
      const now = Date.now();
      globalThis.Date = new Proxy(Date, { get: (real, name) => (name === "now" ? () => now : Reflect.get(real, name)) });
      if (Date.now() !== now) throw new Error("the date goes on");
    });
    await page.mouse.wheel(0, 400);
    await until(async () => ![a, b, undefined].includes(await pointed(page)), "another card under the pointer");
    await rests(column(page, "todo").locator(".cards"));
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

  withEachLetters(test, "a list that others make shorter puts no other card under a key", async () => {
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

  test("a card that somebody went to by key comes before the one they point at afterwards", async () => {
    const page = await on.open();
    const todo = page.getByRole("region", { name: /^Todo/ }).locator("[data-id]");
    const [a, b] = await todo.evaluateAll((all) => all.map((one) => (one as HTMLElement).dataset.id!)) as [string, string];
    await card(page, a).focus();
    await page.keyboard.press("ArrowDown");
    await card(page, a).hover();
    await page.keyboard.press("]");
    await until(() => on.there(b).list === "doing", "the one with the focus");
    assert.equal(on.there(a).list, "todo");
  });

  for (const where of ["roadmap", "board"] as const) {
    test(`on the ${where}, what has the focus is taken away, and a key is not for the one that the pointer went to since`, async () => {
      on.board().order.forEach((id) => standing(id, "todo"));
      const page = await on.open(where);
      const row = (id: string) => (where === "roadmap" ? page.locator(`.goal [data-id="${id}"]`) : card(page, id));
      const [a, b, c, d] = (where === "roadmap" ? on.board().order : inList("todo")) as [string, string, string, string];
      elsewhere(on.board(), { do: "assign", id: b, to: null });
      await row(d).focus();
      await page.keyboard.press("ArrowUp");
      await until(() => page.evaluate((id) => (document.activeElement as HTMLElement).dataset.id === id, c), "the focus on the third");
      await row(a).hover();
      elsewhere(on.board(), { do: "state", id: c, is: "dropped" });
      await until(() => page.evaluate(() => !document.activeElement?.closest("[data-id]")), "the focus on none of them");
      for (const key of ["l", "i", "x"]) await page.keyboard.press(key);
      await page.waitForTimeout(100);
      assert.deepEqual([on.server.asked.get("act") ?? 0, await dialog(page).count()], [0, 0]);
      // The pointer moves, and means the one it is over.
      await row(b).hover();
      await page.keyboard.press("i");
      await until(() => on.there(b).assignee !== undefined, "the one that is pointed at");
    });
  }

  for (const where of ["roadmap", "board"] as const)
    for (const hasMouse of [true, false])
      test(`on the ${where}, what has the focus is taken away while another one is open beside, and a key is not for that one${hasMouse ? "" : ", without a mouse"}`, async () => {
        on.board().order.forEach((id) => standing(id, "todo"));
        const [a, b, c] = (where === "roadmap" ? on.board().order : inList("todo")) as [string, string, string];
        for (const id of [a, b]) elsewhere(on.board(), { do: "assign", id, to: null });
        const page = await on.open(`${where}/${a}`);
        await panel(page).getByPlaceholder("Comment").waitFor();
        const row = (id: string) => (where === "roadmap" ? page.locator(`.goal [data-id="${id}"]`) : card(page, id));
        const to = async (id: string, from: string) => {
          await row(from).focus();
          await page.keyboard.press("ArrowDown");
          await until(() => page.evaluate((id) => (document.activeElement as HTMLElement).dataset.id === id, id), "the focus on the next");
        };
        await to(c, b);
        if (hasMouse) await row(b).hover();
        elsewhere(on.board(), { do: "state", id: c, is: "dropped" });
        await until(() => page.evaluate(() => !document.activeElement?.closest("[data-id]")), "the focus on none of them");
        for (const key of ["l", "i", "]", "x"]) await page.keyboard.press(key);
        await page.waitForTimeout(100);
        assert.deepEqual([on.server.asked.get("act") ?? 0, await dialog(page).count()], [0, 0]);
        // Whoever goes into the one that is open means that.
        await panel(page).getByRole("button", { name: /^Assigned/ }).focus();
        await page.keyboard.press("i");
        await until(() => on.there(a).assignee !== undefined, "the one that is open");
        assert.equal(on.there(b).assignee, undefined);
      });

  /** Nothing is in the middle of the bar over the page. */
  const middle = async (page: Page): Promise<[number, number]> => {
    const { x, y, width, height } = (await page.locator(".top").boundingBox())!;
    return [x + width / 2, y + height / 2];
  };
  /** What a person does on their own after a card had the focus: from then on a key is for the one that is open again. */
  const goneOn: [string, "before" | "after", (page: Page) => Promise<unknown>][] = [
    ["by Tab", "after", (page) => tabTo(page, page.locator(".top button").last(), "Shift+Tab")],
    ["with the pointer", "after", async (page) => page.mouse.move(...(await middle(page)))],
    ["to the next one beside", "after", async (page) => {
      const was = page.url();
      await page.keyboard.press("j");
      await until(() => page.url() !== was, "the next one");
      await page.locator("#main").focus();
    }],
    ["with a click beside the page", "before", (page) => page.locator(".side").click({ position: { x: 100, y: 600 } })],
    ["with a click on nothing", "before", async (page) => page.mouse.click(...(await middle(page)))],
    ["to another filter", "after", (page) => page.evaluate(() => (history.pushState(history.state, "", "?words=e"), dispatchEvent(new PopStateEvent("popstate"))))],
  ];
  for (const [how, when, goOn] of goneOn)
    withEachLetters(test, `whoever goes on ${how} has the keys again for the one that is open`, async () => {
      const [a, b, c] = inList("todo") as [string, string, string];
      for (const id of inList("todo")) elsewhere(on.board(), { do: "assign", id, to: null });
      const page = await on.open(`board/${a}`);
      await panel(page).getByPlaceholder("Comment").waitFor();
      await card(page, b).focus();
      await page.keyboard.press("ArrowDown");
      await until(() => page.evaluate((id) => (document.activeElement as HTMLElement).dataset.id === id, c), "the focus on the next");
      if (when === "before") await goOn(page);
      elsewhere(on.board(), { do: "state", id: c, is: "dropped" });
      await card(page, c).waitFor({ state: "detached" });
      if (when === "after") await goOn(page);
      const open = new URL(page.url()).pathname.split("/").at(-1)!;
      await page.keyboard.press("i");
      await until(() => on.there(open).assignee !== undefined, "the one that is open");
    });

  test("at Home, what has the focus goes from where it stood, and a key is for nothing though it stands in another place", async () => {
    const you = on.board().people[0]!.id;
    const [a, b] = inList("doing").filter((id) => on.there(id).assignee_id === you) as [string, string];
    const other = on.board().people[1]!.id;
    const page = await on.open(`home/${a}`);
    await panel(page).getByPlaceholder("Comment").waitFor();
    const mine = page.getByRole("region", { name: "Your work" }).locator(`[data-id="${b}"]`);
    await mine.focus();
    await page.keyboard.press("Shift");
    elsewhere(on.board(), { do: "assign", id: b, to: { person_id: other } });
    await mine.waitFor({ state: "detached" });
    await page.getByRole("region", { name: "What changed" }).locator(`[data-id="${b}"]`).waitFor();
    for (const key of ["i", "]"]) await page.keyboard.press(key);
    await page.waitForTimeout(100);
    assert.equal(on.server.asked.get("act") ?? 0, 0);
  });

  test("whoever takes the last card off the page themselves has the keys for the one that is open", async () => {
    const [a, b] = inList("todo") as [string, string];
    const you = on.board().people[0]!.id;
    for (const { whole } of on.board().held.values()) if (whole.assignee_id === you && whole.id !== b) elsewhere(on.board(), { do: "assign", id: whole.id, to: null });
    elsewhere(on.board(), { do: "assign", id: b, to: { person_id: you } });
    const page = await on.open(`board/${a}?assignee=${you}`);
    await panel(page).getByPlaceholder("Comment").waitFor();
    await card(page, b).focus();
    await page.keyboard.press("i");
    await until(() => on.there(b).assignee === undefined, "their name taken off");
    await card(page, b).waitFor({ state: "detached" });
    await page.keyboard.press("i");
    await until(() => on.there(a).assignee_id === you, "the one that is open");
  });

  withEachLetters(test, "a pointer that rests has pointed at nothing, though a browser tells of a move when the page has scrolled", async () => {
    const [a, b, c] = inList("todo") as [string, string, string];
    const page = await on.open("board");
    // Safari does this by itself, a moment after the scrolling, and the other two never.
    const box = (await card(page, a).boundingBox())!;
    const [x, y] = [Math.round(box.x + box.width / 2), Math.round(box.y + box.height / 2)];
    const move = (x: number, y: number) => page.evaluate(([x, y]) => void document.elementFromPoint(x!, y!)!.dispatchEvent(
      new PointerEvent("pointermove", { bubbles: true, clientX: x!, clientY: y!, pointerType: "mouse" }),
    ), [x, y]);
    // It rests where it came last, and not where it was first.
    await page.mouse.move(x, y + 1);
    await page.mouse.move(x, y);
    await card(page, b).focus();
    await page.keyboard.press("ArrowDown");
    await until(() => page.evaluate((id) => (document.activeElement as HTMLElement).dataset.id === id, c), "the focus on the next");
    elsewhere(on.board(), { do: "state", id: c, is: "dropped" });
    await card(page, c).waitFor({ state: "detached" });
    await move(x, y);
    for (const key of ["l", "i", "]", "x"]) await page.keyboard.press(key);
    await page.waitForTimeout(100);
    assert.deepEqual([on.server.asked.get("act") ?? 0, await dialog(page).count()], [0, 0]);
    await move(x + 1, y);
    await page.keyboard.press("]");
    await until(() => on.there(a).list === "doing", "the one that is pointed at");
  });

  test("whoever puts the open one away after that has not pointed at the card where the pointer rests", async () => {
    const [d, a, b, c] = inList("todo") as [string, string, string, string];
    const page = await on.open(`board/${a}`);
    await panel(page).getByPlaceholder("Comment").waitFor();
    await card(page, b).focus();
    await page.keyboard.press("ArrowDown");
    await until(() => page.evaluate((id) => (document.activeElement as HTMLElement).dataset.id === id, c), "the focus on the next");
    await card(page, d).hover();
    elsewhere(on.board(), { do: "state", id: c, is: "dropped" });
    await card(page, c).waitFor({ state: "detached" });
    await page.keyboard.press("Escape");
    await panel(page).waitFor({ state: "detached" });
    for (const key of ["l", "i", "]", "x"]) await page.keyboard.press(key);
    await page.waitForTimeout(100);
    assert.deepEqual([on.server.asked.get("act") ?? 0, await dialog(page).count()], [0, 0]);
    // The pointer moves, and means the one it is over.
    await card(page, b).hover();
    await page.keyboard.press("]");
    await until(() => on.there(b).list === "doing", "the one that is pointed at");
  });

  test("what had the focus is taken away while a dialog is open over it, and a key is not for the one beside", async () => {
    const [a, b, c] = inList("todo") as [string, string, string];
    elsewhere(on.board(), { do: "assign", id: a, to: null });
    const page = await on.open(`board/${a}`);
    await panel(page).getByPlaceholder("Comment").waitFor();
    await card(page, b).focus();
    await page.keyboard.press("ArrowDown");
    await until(() => page.evaluate((id) => (document.activeElement as HTMLElement).dataset.id === id, c), "the focus on the next");
    await page.keyboard.press("?");
    await dialog(page).waitFor();
    elsewhere(on.board(), { do: "state", id: c, is: "dropped" });
    await card(page, c).waitFor({ state: "detached" });
    await page.keyboard.press("Escape");
    await dialog(page).waitFor({ state: "detached" });
    await page.keyboard.press("i");
    await page.waitForTimeout(100);
    assert.equal(on.server.asked.get("act") ?? 0, 0);
  });

  test("what has the focus and is open beside is taken away, and a key is for it all the same", async () => {
    const [, b, c] = inList("todo") as [string, string, string];
    const page = await on.open(`board/${c}`);
    await panel(page).getByPlaceholder("Comment").waitFor();
    await card(page, b).focus();
    await page.keyboard.press("ArrowDown");
    await until(() => page.evaluate((id) => (document.activeElement as HTMLElement).dataset.id === id, c), "the focus on the one that is open");
    elsewhere(on.board(), { do: "state", id: c, is: "dropped" });
    await card(page, c).waitFor({ state: "detached" });
    // It says that it was dropped, and `x` opens it again.
    await page.keyboard.press("x");
    await until(() => !hasEnded(on.there(c)), "the one that is open");
  });

  test("whoever goes on from a card by Tab to what is none has the pointer's again", async () => {
    const page = await on.open();
    const [a, b] = inList("todo") as [string, string];
    await card(page, a).focus();
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("ArrowUp");
    await card(page, b).hover();
    for (let presses = 0; presses < 20; presses++) {
      if (await page.evaluate(() => !document.activeElement?.closest("[data-id]"))) break;
      await page.keyboard.press(process.platform === "darwin" && page.context().browser()!.browserType().name() === "webkit" ? "Alt+Shift+Tab" : "Shift+Tab");
    }
    await page.keyboard.press("]");
    await until(() => on.there(b).list === "doing", "the one that is pointed at");
    assert.equal(on.there(a).list, "todo");
  });

  test("whoever lets go of a row or a card that is gone has not pointed at the one below", async () => {
    on.board().order.forEach((id) => standing(id, "todo"));
    const page = await on.open("roadmap");
    const goal = (id: string) => page.locator(`.goal [data-id="${id}"]`);
    const [a, , c] = on.board().order as [string, string, string];
    await drag(page, goal(a), goal(c), false);
    elsewhere(on.board(), { do: "state", id: a, is: "dropped" });
    await until(async () => (await page.locator(`[data-part="next"] .goal [data-id="${a}"]`).count()) === 0, "it gone from there");
    await page.mouse.up();
    await page.keyboard.press("l");
    await page.waitForTimeout(100);
    assert.equal(on.server.asked.get("act") ?? 0, 0);
    await on.open("board");
    const [first, second] = [inList("todo")[0]!, inList("doing")[0]!];
    await drag(page, card(page, first), card(page, second), false);
    elsewhere(on.board(), { do: "state", id: first, is: "done" });
    await page.waitForTimeout(300);
    await page.keyboard.press("Escape");
    await page.mouse.up();
    const before = on.server.asked.get("act") ?? 0;
    await page.keyboard.press("i");
    await page.waitForTimeout(100);
    assert.equal(on.server.asked.get("act") ?? 0, before);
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

  withEachLetters(test, "all of a row of the roadmap is that row, and others do not make the page jump", async () => {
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
    // The focus scrolls too. WebKit loses a wheel that is turned within a few milliseconds of that, which no hand is.
    await page.evaluate(async () => {
      for (let frames = 0; frames < 3; frames++) await new Promise(requestAnimationFrame);
    });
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

  withEachLetters(test, "a card that slid under the pointer is not what somebody pointed at, and Enter opens the one that is", async () => {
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
    // What was found for the letters before the last stays until then, and its rows go with the answer.
    const answered = page.waitForResponse((answer) => answer.url().endsWith("/app/api/search") && answer.request().postDataJSON().query === "customer the");
    await page.keyboard.type("customer the");
    await (await answered).finished();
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
    const answer = hold(on);
    on.server.switches.refuse = refusal;
    await card(page, id).focus();
    await page.keyboard.press("]");
    await column(page, "doing").locator(`[data-id="${id}"]`).waitFor();
    answer();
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
    const answer = hold(on);
    on.server.switches.refuse = refusal;
    await add("Row two");
    await title.fill("Row t");
    await page.keyboard.press("Escape");
    await gone();
    answer();
    await page.locator(".told .refused").waitFor();
    await page.keyboard.press("c");
    await form.getByText("Added “Row one”.").waitFor();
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

  test("a description alone is something written, and a row with nothing written is over after a reload", async () => {
    const page = await on.open();
    const form = dialog(page);
    const [title, words] = ["Title", "Description"].map((name) => form.getByRole("textbox", { name }));
    const more = form.getByRole("switch", { name: "Add another after it" });
    const begins = async () => {
      await page.locator("#main [data-id]").first().waitFor();
      await page.keyboard.press("c");
      await title!.waitFor();
      return [await more.isChecked(), await title!.inputValue(), await words!.inputValue(), /Noor/.test(await chip(page, "Assigned to").innerText())];
    };
    await begins();
    await more.check();
    await choose(page, "Assigned to", "Noor");
    await title!.fill("Row one");
    await title!.press("ControlOrMeta+Enter");
    await form.getByText("Added “Row one”.").waitFor();
    await words!.fill("Words alone");
    await page.keyboard.press("Escape");
    await form.waitFor({ state: "detached" });
    assert.deepEqual(await begins(), [true, "", "Words alone", true]);
    await page.reload();
    assert.deepEqual(await begins(), [true, "", "Words alone", true]);
    // Emptied, and never left with Escape.
    await words!.fill("");
    await page.reload();
    assert.deepEqual(await begins(), [false, "", "", false]);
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
    on.server.switches.refuse = refusal;
    const answer = hold(on);
    await page.keyboard.press("c");
    await form.getByRole("textbox", { name: "Title" }).fill("Brand new");
    await page.keyboard.press("ControlOrMeta+Enter");
    await page.locator(".told").getByRole("button", { name: "Open it" }).click();
    await panel(page).getByRole("textbox", { name: /comment/i }).fill("Nowhere else");
    answer();
    await page.locator(".told .refused").getByText("Nowhere else").waitFor();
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
    on.server.switches.refuse = refusal;
    const answer = hold(on);
    await title.press("ControlOrMeta+Enter");
    assert.equal(await form.locator(".refused").count(), 0, "what was sent again is not refused yet");
    await description.fill("Of the next one");
    answer();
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
    const answer = hold(on);
    on.server.switches.refuse = refusal;
    await card(page, item.id).focus();
    await page.keyboard.press("]");
    await page.keyboard.press("g");
    await page.keyboard.press("r");
    await page.locator(".now-next").waitFor();
    answer();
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
    const [item, other] = [...on.board().held.values()].map(({ whole }) => whole).filter((one) => !one.kind && !hasEnded(one) && one.list === "todo");
    const page = await on.open(`board/${item!.id}`);
    const box = panel(page).getByPlaceholder("Comment");
    on.server.switches.refuse = refusal;
    const first = hold(on);
    await box.fill("Kept in its box");
    await box.press(send);
    await card(page, other!.id).click();
    await panel(page).getByRole("heading", { name: other!.title }).waitFor();
    first();
    await told().getByText("Your comment is back in its box.").waitFor();
    await told().getByRole("button", { name: "Open it" }).click();
    await until(async () => (await box.inputValue()) === "Kept in its box", "the comment in its box");
    on.server.switches.refuse = refusal;
    const second = hold(on);
    await box.press(send);
    await box.fill("Another");
    second();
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
    await page.getByRole("heading", { name: "You are signed out" }).waitFor();
    assert.equal(await page.getByRole("link", { name: "Sign in" }).getAttribute("href"), `/app/sign-in?back=${encodeURIComponent(new URL(page.url()).pathname)}`);
    await page.reload();
    await page.getByRole("heading", { name: "You are signed out" }).waitFor();
  });
});

describe("the order in a list", () => {
  /** What is on the page of a list, from the top, as far as it is drawn. */
  const drawn = (page: Page, list: string) =>
    page.locator(`[data-list="${list}"] [data-id]`).evaluateAll((all) =>
      all.map((one) => ({ id: (one as HTMLElement).dataset.id!, top: one.getBoundingClientRect().top })).sort((a, b) => a.top - b.top).map(({ id }) => id));
  const there = (list: string) =>
    [...on.board().held.values()].map(({ whole }) => whole).filter((one) => one.list === list && !hasEnded(one) && !one.kind)
      .sort((a, b) => (a.place < b.place ? -1 : 1)).map(({ id }) => id);
  const starts = async (page: Page, list: string, want: string[], what: string) =>
    until(async () => (await drawn(page, list)).slice(0, want.length).join() === want.join(), what);

  withEachLetters(test, "a card dragged within its column stays there: after a reload, in another tab and in another person's browser", async () => {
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

  withEachLetters(test, "the order is the same in a browser whose language sorts letters otherwise", async () => {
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

  withEachLetters(test, "a card dropped beside its own place, or on it, moves nothing", async () => {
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

  withEachLetters(test, "a card goes between two of another list, as columns and as rows", async () => {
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

  withEachLetters(test, "Escape lets go of a card that is held, and nothing is moved or opened", async () => {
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

  withEachLetters(test, "what cannot be put before another says why, and offers the board's order", async () => {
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

  withEachLetters(test, "a card moved by keys stays in sight, and each move says where it is", async () => {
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

  withEachLetters(test, "the page follows a card that the answer puts elsewhere, and not what somebody else does", async () => {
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

  withEachLetters(test, "the ends are the whole list's where a filter leaves some of it", async () => {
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
