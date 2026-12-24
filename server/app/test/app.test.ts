// The app in Chromium: what it shows, every act by mouse and by keyboard, and what happens when an act does not go well.

import assert from "node:assert/strict";
import { after, afterEach, before, beforeEach, describe, test } from "node:test";
import { chromium, type Browser, type Page } from "playwright-core";
import type { Refusal } from "../src/shapes.ts";
import { elsewhere, TEAMS } from "../standin/server.ts";
import { card, chip, choose, column, dialog, drag, panel, Session, tabTo, until } from "./browser.ts";

let browser: Browser;
let on: Session;
before(async () => (browser = await chromium.launch()));
after(() => browser.close());
beforeEach(async () => (on = await Session.start({ browser })));
afterEach(() => on.end());

const told = () => on.page.locator(".told");
const isMac = process.platform === "darwin";
const send = isMac ? "Meta+Enter" : "Control+Enter";

describe("what is shown", () => {
  test("the board has every open work item, in its list, and says what a hidden list holds", async () => {
    const page = await on.open();
    for (const { key, name, hidden } of on.board().lists) {
      const there = [...on.board().held.values()].filter(({ whole }) => whole.list === key && !whole.closed && !whole.kind).length;
      if (hidden) await page.getByRole("button", { name: `${there} more in ${name}` }).waitFor();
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
    await on.page.goto(`${on.server.address}/app/${TEAMS.ours}`);
    const { page } = on;
    await until(() => page.url().endsWith(`${TEAMS.ours}/home`), "Home");
    const part = (name: string) => page.getByRole("region", { name });
    const you = on.board().people[0]!.id;
    const done = on.board().lists.at(-1)!.key;
    const own = [...on.board().held.values()].filter(({ whole }) => whole.assignee_id === you && !whole.closed && !whole.kind && whole.list !== done).length;
    assert.equal(await part("Your work").locator("h2").innerText(), `Your work ${own}`);
    assert.equal(await part("Waits for you").count(), 0, "nothing waits on a first look");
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

  test("a comment on one's own work item waits at Home until it was seen there, however much else changed since", async () => {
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
    await waits.getByText("“Which address is meant?”").waitFor();
    assert.equal(await waits.locator("[data-id]").count(), 1);
    assert.match(await waits.innerText(), /\bsam “/, "who has no name is called by the first part of the address");
    await page.reload();
    await page.getByRole("region", { name: "Your work" }).waitFor();
    await page.getByRole("region", { name: "What changed" }).getByText("Seen").first().waitFor();
    assert.equal(await waits.count(), 0);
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

  test("no title and no address of a person is kept in the browser by a star", async () => {
    const item = on.some(() => true);
    const page = await on.open(`board/${item.id}`);
    await page.locator(".top button[aria-pressed]").click();
    await page.getByRole("list", { name: "Starred" }).waitFor();
    const kept = await page.evaluate(() => JSON.stringify({ ...localStorage }));
    assert.ok(kept.includes(item.id));
    for (const text of [item.title, "@"]) assert.ok(!kept.includes(text), `${text} in ${kept}`);
  });

  test("an address that ends after the team leads Home, with a slash too", async () => {
    const page = await on.open();
    await page.goto(`${on.server.address}/app/${TEAMS.ours}/`);
    await page.getByRole("region", { name: "Your work" }).waitFor();
  });

  test("on a phone the hidden lists are still named, and the account's menu scrolls where it is low", async () => {
    const page = await on.open();
    await page.setViewportSize({ width: 390, height: 780 });
    await page.locator(".board-bar .hidden-ones").waitFor();
    await page.setViewportSize({ width: 740, height: 340 });
    await page.getByRole("button", { name: "Where to go" }).click();
    await page.locator(".side .account").click();
    await dialog(page).getByRole("button", { name: "Sign out everywhere" }).click({ trial: true });
    await page.keyboard.press("Escape");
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
    await beside.getByRole("button", { name: /^Edit/ }).click();
    await beside.getByLabel("Title").fill("Another title");
    await beside.getByLabel("Description").fill("Another text");
    await beside.getByRole("button", { name: "Save" }).click();
    await beside.getByPlaceholder("Comment").fill("Said with the mouse");
    await beside.getByRole("button", { name: "Comment", exact: true }).click();
    await beside.locator(".comment", { hasText: "Said with the mouse" }).waitFor();
    await beside.getByRole("button", { name: "Close work item" }).click();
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

  test("the roadmap by dragging", async () => {
    const page = await on.open("roadmap");
    const [first, second, third] = on.board().order;
    const rows = page.locator(".roadmap > li");
    await drag(page, rows.nth(0).locator(".handle"), rows.nth(3).locator(".handle"), "above");
    await until(() => on.board().order[0] === second, "the order at the server");
    assert.deepEqual(on.board().order.slice(0, 3), [second, third, first]);
    assert.equal(await rows.nth(2).locator("[data-id]").getAttribute("data-id"), first);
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

describe("every act with the keyboard alone", () => {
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
    await until(() => on.there(id).closed, "it closed");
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
    const [first, second] = on.board().order;
    await tabTo(page, card(page, first!));
    await page.keyboard.press("Alt+ArrowDown");
    await until(() => on.board().order[1] === first && on.board().order[0] === second, "the new order");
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
    await panel(page).getByRole("button", { name: /^Edit/ }).click();
    await panel(page).getByLabel("Description").fill("A long description");
    await panel(page).getByRole("button", { name: "Save" }).click();
    await told().getByText("Your text is there when you edit it again.").waitFor();
    await panel(page).getByRole("button", { name: /^Edit/ }).click();
    assert.equal(await panel(page).getByLabel("Description").inputValue(), "A long description");
    await box.fill("");
    await panel(page).getByRole("button", { name: "Cancel" }).click();
  });

  test("two texts are both shown, and either can be taken", async () => {
    const item = on.some(({ list }) => list === "todo");
    const page = await on.open(`board/${item.id}`);
    const write = async (mine: string, theirs: string) => {
      await panel(page).getByRole("button", { name: /^Edit/ }).click();
      await panel(page).getByLabel("Description").fill(mine);
      const was = on.there(item.id).description ?? "";
      elsewhere(on.board(), { do: "edit", id: item.id, description: { was, is: theirs } });
      await panel(page).getByText("Somebody has changed the description while you write. When you save, you see both and choose.").waitFor();
      await panel(page).getByRole("button", { name: "Save" }).click();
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
    const [item, other] = [on.some(({ list }) => list === "todo"), on.some(({ list }) => list === "doing")];
    const page = await on.open(`board/${item.id}`);
    await panel(page).getByRole("button", { name: /^Edit/ }).click();
    await panel(page).getByLabel("Description").fill("Mine");
    await card(page, other.id).click();
    await panel(page).getByRole("heading", { name: other.title }).waitFor();
    elsewhere(on.board(), { do: "edit", id: item.id, description: { was: item.description ?? "", is: "Theirs" } });
    await card(page, item.id).click();
    await panel(page).getByText("Somebody has changed the description while you write. When you save, you see both and choose.").waitFor();
    assert.equal(await panel(page).getByLabel("Description").inputValue(), "Mine");
    await panel(page).getByRole("button", { name: "Save" }).click();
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
      await panel(page).getByRole("button", { name: /^Edit/ }).click();
      elsewhere(on.board(), { do: "edit", id: item.id, title: { was: item.title, is: `Theirs ${item.number}` } });
      await panel(page).getByLabel("Title").fill(`Mine ${item.number}`);
      await panel(page).getByRole("button", { name: "Save" }).click();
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
    await panel(page).getByRole("button", { name: /^Edit/ }).click();
    await panel(page).getByLabel("Description").fill("Half a thought");
    await page.getByRole("button", { name: "New work item" }).click();
    await dialog(page).getByLabel("Title").fill("A new one");
    await chip(page, "Tags").click();
    for (const tag of ["web", "mail"]) {
      await page.keyboard.type(tag);
      await page.keyboard.press("Enter");
    }
    await page.keyboard.press(send);
    await choose(page, "Assigned to", "Noor Haddad");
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
    assert.equal(await panel(page).getByLabel("Description").inputValue(), "Half a thought");
    await panel(page).getByRole("button", { name: "Save" }).click();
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
    await panel(page).getByRole("button", { name: /^Edit/ }).click();
    elsewhere(on.board(), { do: "edit", id: other.id, title: { was: other.title, is: "Theirs too" } });
    await panel(page).getByLabel("Title").fill("Mine");
    await panel(page).getByRole("button", { name: "Save" }).click();
    await dialog(page).locator("[data-mine]").fill("Mine and theirs");
    await page.reload();
    await until(async () => (await panel(page).getByLabel("Title").inputValue()) === "Mine and theirs", "the edit after a reload");
    await panel(page).getByRole("button", { name: "Cancel" }).click();
    // Somebody else signs in in this tab.
    on.server.switches.account = { provider: "google", name: "Robin", address: "robin@example.com" };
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
    on.server.switches.account = { provider: "google", name: "Robin", address: "robin@example.com" };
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
    await panel(second).getByRole("button", { name: /^Edit/ }).click();
    elsewhere(on.board(), { do: "edit", id: two.id, title: { was: two.title, is: "Theirs" } });
    await panel(second).getByLabel("Title").fill("Mine");
    await panel(second).getByRole("button", { name: "Save" }).click();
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
        writer: "google kim@example.com", choices: [],
        drafts: [[`${team} ${id} description`, draft("The second")], [`${team} ${id} conflict 3 description`, draft("The first")], [`${team} new-1 comment`, draft("On a new one")]],
      };
      sessionStorage.setItem("brigade-drafts", JSON.stringify(stored));
    }, [TEAMS.ours, item.id]);
    await page.reload();
    await told().locator("pre").first().waitFor();
    assert.deepEqual((await told().locator("pre").allInnerTexts()).toSorted(), ["On a new one", "The first"]);
    assert.equal(await panel(page).getByLabel("Description").inputValue(), "The second");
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
    elsewhere(on.board(), { do: "close", id: goal.id });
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
    elsewhere(on.board(), { do: "close", id: ids[1]! });
    await card(page, ids[1]!).waitFor({ state: "detached" });
    await page.keyboard.press("x");
    await page.waitForTimeout(100);
    assert.equal(on.there(ids[2]!).closed, false);
    await page.keyboard.press("j");
    await until(() => page.evaluate((id) => (document.activeElement as HTMLElement).dataset.id === id, ids[2]!), "the focus on the next");
    // After one's own act the focus goes on by itself.
    await page.keyboard.press("x");
    await until(() => page.evaluate((id) => (document.activeElement as HTMLElement).dataset.id === id, ids[3]!), "the focus on the one after");
    assert.equal(on.there(ids[2]!).closed, true);
  });

  test("a form says what somebody else changed, and that theirs stays where this person changed nothing", async () => {
    const item = on.some(() => true);
    const page = await on.open(`board/${item.id}`);
    await panel(page).getByRole("button", { name: /^Edit/ }).click();
    await panel(page).getByLabel("Description").fill("Mine");
    elsewhere(on.board(), { do: "edit", id: item.id, title: { was: item.title, is: "Theirs" } });
    await panel(page).getByText("Somebody has changed the title while you write. You have not, so theirs stays.").waitFor();
    await panel(page).getByRole("button", { name: "Save" }).click();
    await until(() => on.there(item.id).description === "Mine", "saved");
    assert.equal(on.there(item.id).title, "Theirs");
    assert.equal(await dialog(page).count(), 0);
  });

  test("a hidden list is named when only it has what fits", async () => {
    const hidden = on.some(({ list }) => list === "later");
    elsewhere(on.board(), { do: "edit", id: hidden.id, title: { was: hidden.title, is: "Quillwort" } });
    const page = await on.open("board?words=quillwort");
    await page.getByRole("button", { name: "1 more in Later" }).click();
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
    const was = third.closed;
    await hits.nth(2).focus();
    await page.keyboard.press("x");
    await until(() => on.there(ids[2]!).closed !== was, "the third hit changed");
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
    elsewhere(on.board(), { do: "close", id: on.some(() => true).id });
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
    await page.locator("[data-above], [data-below]").waitFor();
    await page.keyboard.press("Escape");
    assert.equal(await page.locator(".ghost, [data-above], [data-below]").count(), 0);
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
    const id = there("todo")[0]!;
    await card(page, id).waitFor();
    await page.emulateMedia({ forcedColors: "active" });
    const shadow = await card(page, id).evaluate((card) => {
      card.setAttribute("data-above", "");
      return getComputedStyle(card).boxShadow;
    });
    assert.match(shadow, /inset/);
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
