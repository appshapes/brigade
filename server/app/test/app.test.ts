// The app in Chromium: what it shows, every act by mouse and by keyboard, and what happens when an act does not go well.

import assert from "node:assert/strict";
import { after, afterEach, before, beforeEach, describe, test } from "node:test";
import { chromium, type Browser } from "playwright-core";
import type { Refusal } from "../src/shapes.ts";
import { elsewhere, TEAMS } from "../standin/server.ts";
import { card, column, dialog, drag, panel, Session, tabTo, until } from "./browser.ts";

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
    await page.getByRole("button", { name: "Tag", exact: true }).click();
    await page.keyboard.type("bill");
    await page.keyboard.press("Enter");
    await dialog(page).getByRole("button", { name: "Done" }).click();
    await page.getByLabel("Words in the title").pressSequentially("the");
    await until(() => new URL(page.url()).search === "?tag=billing&words=the", "the filters in the address");
    const fits = [...on.board().held.values()].filter(({ whole }) => !whole.closed && !whole.kind && whole.tags.includes("billing") && /the/i.test(whole.title));
    const hidden = new Set(on.board().lists.filter((list) => list.hidden).map(({ key }) => key));
    const seen = fits.filter(({ whole }) => !hidden.has(whole.list)).length;
    await page.getByText(`${seen} work items`).waitFor();
    await page.getByRole("button", { name: "Rows" }).click();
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
    await page.getByRole("button", { name: "Take off the filter: Tag billing" }).click();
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
    assert.match(await comment.innerText(), /sam@example.com\s+in worker/);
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

describe("every act with the mouse", () => {
  test("add, from the frame and from a list", async () => {
    const page = await on.open();
    await page.getByRole("button", { name: /^Add C?$/ }).click();
    const form = dialog(page);
    await form.getByLabel("Title").fill("Written with the mouse");
    await form.getByLabel("Description").fill("And **more**.");
    await form.getByRole("combobox", { name: "List", exact: true }).selectOption("doing");
    await form.getByLabel("Assigned to").selectOption({ label: "Noor Haddad" });
    await form.getByLabel("Tags").fill("web, new one");
    await form.getByLabel("Under the roadmap item").selectOption({ index: 2 });
    await form.getByRole("button", { name: "Add" }).click();
    await column(page, "doing").getByText("Written with the mouse").waitFor();
    await until(() => [...on.board().held.values()].some(({ whole }) => whole.title === "Written with the mouse"), "the new one at the server");
    const added = on.some(({ title }) => title === "Written with the mouse");
    const { list, assignee, tags, roadmap, description } = on.there(added.id);
    assert.deepEqual([list, assignee, tags, roadmap, description], ["doing", "Noor Haddad", ["web", "new one"], on.board().order[1], "And **more**."]);
    await page.getByRole("button", { name: "Add a work item to Review" }).click();
    assert.equal(await dialog(page).getByRole("combobox", { name: "List", exact: true }).inputValue(), "review");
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
    await card(page, item.id).click();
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
    await drag(page, rows.nth(0).locator(".handle"), rows.nth(3).locator(".handle"));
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
    await page.getByRole("heading", { name: "Lists" }).click();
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
    await page.getByRole("button", { name: /^Yes sam@example.com/ }).click();
    await page.getByRole("button", { name: /^No, somebody new/ }).click();
    await page.getByRole("heading", { name: "These wait for your word" }).waitFor({ state: "detached" });

    await page.getByRole("button", { name: "Remove pat" }).click();
    await dialog(page).getByRole("heading", { name: "Remove pat?" }).waitFor();
    await dialog(page).getByRole("button", { name: "No", exact: true }).click();
    assert.equal(on.server.asked.get("remove"), undefined);
    await page.getByRole("button", { name: "Remove pat" }).click();
    await dialog(page).getByRole("button", { name: "Remove pat" }).click();
    await page.getByText("was removed, and cannot open the board here").waitFor();

    await page.getByLabel("Noor Haddad is the same person as").selectOption({ label: "sam@example.com" });
    await dialog(page).getByText("This cannot be undone.").waitFor();
    assert.match(await dialog(page).innerText(), /Everything Noor Haddad did and is assigned to becomes sam@example.com's/);
    assert.equal(board.people.length, 6);
    await dialog(page).getByRole("button", { name: "Yes, one person" }).click();
    await until(() => board.people.length === 5, "the two are one");
  });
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
      await panel(page).getByText("Somebody has changed this while you write.").waitFor();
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
    assert.equal(await page.getByRole("link", { name: "Sign in" }).getAttribute("href"), "/app/sign-in");
    await page.reload();
    await page.getByRole("heading", { name: "You are signed out here" }).waitFor();
  });
});

describe("what somebody else does, or this person did a moment ago, is not lost", () => {
  const refusal: Refusal = { code: "invalid_input", message: "This has the shape of a credential.", retryable: false };

  test("letters typed in a filter are letters, with a work item open", async () => {
    const page = await on.open();
    const item = on.some(({ title }) => title.includes("invoice"));
    await card(page, item.id).click();
    await panel(page).waitFor();
    const acts = on.server.asked.get("act") ?? 0;
    await page.getByLabel("Words in the title").click();
    await page.keyboard.type("invoice x", { delay: 30 });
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
    await panel(page).getByText("Somebody has changed this while you write.").waitFor();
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
    await page.getByLabel("Team", { exact: true }).selectOption({ label: "lantern" });
    await told().getByText("This was not done in harbour.").waitFor();
    // Leaving the page would lose it, so the browser asks.
    await page.reload();
    assert.deepEqual(asks, ["beforeunload"]);
  });

  test("who is signed out while a comment is on its way still has its text", async () => {
    const page = await on.open(`board/${on.some(() => true).id}`);
    await panel(page).getByPlaceholder("Comment").fill("On its way");
    on.server.switches.signedOut = true;
    await page.keyboard.press(send);
    for (const board of on.server.boards.values()) board.wake();
    await page.getByRole("heading", { name: "You are signed out here" }).waitFor();
    await told().locator("pre").getByText("On its way").waitFor();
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
    await until(() => page.url().includes(`${TEAMS.large}/board`), "the team that was open last");
  });
});
