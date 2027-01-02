// What somebody else does, in another tab or as another account, what this person did a moment ago, and what comes with time.

import assert from "node:assert/strict";
import { describe, test } from "node:test";
import type { Page } from "playwright-core";
import type { Refusal } from "../src/shapes.ts";
import { elsewhere, TEAMS } from "../standin/server.ts";
import { card, chip, choose, closes, column, dialog, edit, hold, leavesBehind, nothingStored, panel, until } from "./browser.ts";
import { isMac, on, ROBIN, told, send } from "./chromium.ts";
import { withEachLetters } from "./letters.ts";
import { ofProject, ofRequirement } from "../src/core/named.ts";
import { hasEnded } from "../src/core/view.ts";
import { LANTERN, requirement, withProjects } from "../standin/made.ts";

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
    // On a Mac the End key scrolls, in every browser but Chromium.
    await page.keyboard.press(isMac ? "Meta+ArrowRight" : "End");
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
    await page.getByRole("heading", { name: "You are signed out" }).waitFor();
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
    const first = hold(on);
    for (const item of items) {
      await card(page, item.id).click();
      await panel(page).getByRole("heading", { name: item.title }).waitFor();
      const title = await edit(page, `Mine ${item.number}`, "Title");
      elsewhere(on.board(), { do: "edit", id: item.id, title: { was: item.title, is: `Theirs ${item.number}` } });
      await title.press("Escape");
    }
    await until(() => on.server.asked.get("act") === 1, "the first on its way");
    const second = hold(on);
    first();
    await dialog(page).locator("[data-mine]").fill("Written here");
    const answered = page.waitForResponse("**/act");
    second();
    await (await answered).finished();
    await page.waitForTimeout(100);
    assert.equal(await dialog(page).locator("[data-mine]").inputValue(), "Written here");
    await dialog(page).getByRole("button", { name: "Use mine" }).click();
    await dialog(page).getByRole("heading", { name: `Two texts for work item ${items[1]!.number}` }).waitFor();
    await dialog(page).getByRole("button", { name: "Keep what is on the board" }).click();
    await until(() => on.there(items[0]!.id).title === "Written here", "the first");
  });

  test("a refused comment is shown when the next one is begun already", async () => {
    const page = await on.open(`board/${on.some(() => true).id}`);
    const box = panel(page).getByPlaceholder("Comment");
    on.server.switches.refuse = refusal;
    const answer = hold(on);
    await box.fill("The first");
    await box.press(send);
    await box.fill("The second");
    answer();
    await told().getByText("This is what you wrote.").waitFor();
    assert.equal(await told().locator("pre").innerText(), "The first");
    assert.equal(await box.inputValue(), "The second");
    await box.fill("");
    await told().getByRole("button", { name: "I have read this" }).click();
  });

  for (const when of ["is on its way", "is there"]) {
    test(`what waits to be sent is sent, and told of, when it is refused while another team's board ${when}`, async () => {
      const { id } = on.some(() => true);
      const page = await on.open(`board/${id}`);
      const asks: string[] = [];
      page.on("dialog", (dialog) => (asks.push(dialog.type()), void dialog.accept()));
      on.server.switches.refuse = refusal;
      // Which of the two answers comes first is not left to the machine.
      let come = () => {};
      const isDue = new Promise<void>((over) => (come = over));
      await page.route("**/act", async (route) => (await isDue, route.continue()));
      if (when === "is on its way") {
        // No page is there to say so then.
        await page.route("**/board", async (route) => {
          const refused = page.waitForResponse("**/act");
          come();
          await (await refused).finished();
          await new Promise((over) => setTimeout(over, 100));
          await route.continue();
        });
      }
      await panel(page).getByPlaceholder("Comment").fill("For harbour");
      await page.keyboard.press(send);
      await page.locator(".side .team").click();
      await dialog(page).getByRole("option", { name: "lantern" }).click();
      await page.locator(".side .team").getByText("lantern").waitFor();
      come();
      await told().getByText("This was not done in harbour.").waitFor();
      // It was told of there, and is about nothing on the next page.
      await page.getByRole("link", { name: "Lists" }).click();
      await until(async () => (await told().getByText("This was not done in harbour.").count()) === 0, "it gone with that page");
      // Nobody has to stay for the text: it is there again.
      await page.unroute("**/board");
      await page.reload();
      assert.deepEqual(asks, []);
      await page.goto(`${on.server.address}/app/${TEAMS.ours}/board/${id}`);
      await until(async () => (await panel(page).getByPlaceholder("Comment").inputValue()) === "For harbour", "the comment in its box");
    });
  }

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
    await page.getByRole("heading", { name: "You are signed out" }).waitFor();
    assert.deepEqual((await page.locator(".kept-card pre").allInnerTexts()).toSorted(), ["A new one", "Half a thought", "Not sent"]);
    assert.equal(await page.getByRole("link", { name: "Sign in in a new tab" }).getAttribute("target"), "_blank");
    // Still signed out: nothing changes.
    await page.evaluate(() => dispatchEvent(new Event("focus")));
    await page.waitForTimeout(100);
    assert.equal(await page.locator(".kept-card pre").count(), 3);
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
    await page.getByRole("heading", { name: "You are signed out" }).waitFor();
    await page.locator(".kept-card pre").getByText("On its way").waitFor();
    on.server.switches.signedOut = false;
    await page.evaluate(() => dispatchEvent(new Event("focus")));
    await panel(page).waitFor();
    assert.equal(await panel(page).getByPlaceholder("Comment").inputValue(), "On its way");
  });

  test("a draft outlives its page, for the one who wrote it", async () => {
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
    // It is there still for whoever wrote it, and goes when they sign out.
    on.server.switches.account = undefined;
    await page.goto(`${on.server.address}/app/${TEAMS.ours}/board/${item.id}`);
    await until(async () => (await box.inputValue()) === "For later", "the comment for its writer");
    await page.locator(".side .account").click();
    const out = page.getByRole("button", { name: "Sign out", exact: true });
    await out.click();
    await page.getByText("What you wrote last is not on the board.").waitFor();
    await out.click();
    await nothingStored(page);
  });

  test("what was written is there after the tab is closed, on whatever page its writer opens next", async () => {
    const [item, other] = [on.some(({ list }) => list === "todo"), on.some(({ list }) => list === "doing")];
    const comment = (page: Page) => panel(page).getByPlaceholder("Comment");
    const first = await on.open(`board/${item.id}`);
    await comment(first).fill("Begun in a tab that was closed");
    // Another tab that is open keeps its own.
    const second = await on.open(`board/${other.id}`, TEAMS.ours, await on.context.newPage());
    await comment(second).fill("In a tab that is open");
    const questions: string[] = [];
    first.on("dialog", (dialog) => (questions.push(dialog.type()), void dialog.accept()));
    await first.close({ runBeforeUnload: true });
    await until(() => first.isClosed(), "the tab closed");
    assert.deepEqual(questions, [], "nobody is asked to stay for a text that is kept");
    const third = await on.open(`board/${item.id}`, TEAMS.ours, await on.context.newPage());
    await until(async () => (await comment(third).inputValue()) === "Begun in a tab that was closed", "the comment in the next tab");
    await third.goto(`${on.server.address}/app/${TEAMS.ours}/board/${other.id}`);
    await panel(third).getByRole("heading", { name: other.title }).waitFor();
    assert.equal(await comment(third).inputValue(), "");
    assert.equal(await comment(second).inputValue(), "In a tab that is open");
  });

  test("a comment that nobody answered is sent by the next page, once", async () => {
    const item = on.some(() => true);
    const first = await on.open(`board/${item.id}`);
    // It arrives, and the page never hears of it.
    const ids: string[] = [];
    await on.context.route("**/app/api/act", async (route) => {
      ids.push(JSON.parse(route.request().postData()!).act_id);
      if (ids.length === 1) return void (await route.fetch());
      await route.continue();
    });
    await panel(first).getByPlaceholder("Comment").fill("Said once");
    await first.keyboard.press(send);
    await until(() => on.there(item.id).comments.some(({ text }) => text === "Said once"), "the comment at the server");
    const second = await on.open(`board/${item.id}`, TEAMS.ours, await closes(first));
    await until(() => ids.length === 2, "it sent again");
    assert.equal(ids[0], ids[1], "under the id it had");
    await nothingStored(second);
    assert.equal(on.there(item.id).comments.filter(({ text }) => text === "Said once").length, 1);
    await on.context.unroute("**/app/api/act");
  });

  test("what was put back before the server heard of it is put back by the next page too", async () => {
    const first = await on.open("board");
    on.server.switches.failing.set("act", { code: "unavailable", message: "The server is moving.", retryable: true });
    await first.keyboard.press("c");
    await first.getByRole("dialog").getByRole("textbox").first().fill("Thought better of");
    await first.keyboard.press(send);
    await first.getByRole("dialog").waitFor({ state: "detached" });
    await first.getByRole("button", { name: "Undo" }).waitFor();
    await first.keyboard.press("z");
    await first.getByText("Put back").waitFor();
    // The browser is gone before anything of it arrived.
    const next = await closes(first);
    on.server.switches.failing.delete("act");
    const second = await on.open("board", TEAMS.ours, next);
    const added = () => [...on.board().held.values()].filter(({ whole }) => whole.title === "Thought better of").map(({ whole }) => whole.state);
    await nothingStored(second);
    assert.deepEqual(added(), ["dropped"]);
    assert.equal(await second.getByRole("button", { name: "Undo" }).count(), 0, "nobody did it on this page");
  });

  test("what was put back is put back by the next page too when only the undo went unheard", async () => {
    const first = await on.open("board");
    // The new work item is answered, and what puts it back meets a server that is moving.
    await on.context.route("**/app/api/act", async (route) => {
      const { act } = JSON.parse(route.request().postData()!);
      if (act.do === "add") return void (await route.continue());
      await route.fulfill({ status: 503, contentType: "application/json", body: JSON.stringify({ protocol_version: "1", error: { code: "unavailable", message: "The server is moving.", retryable: true } }) });
    });
    await first.keyboard.press("c");
    await first.getByRole("dialog").getByRole("textbox").first().fill("Heard, and taken back");
    await first.keyboard.press(send);
    const added = () => [...on.board().held.values()].filter(({ whole }) => whole.title === "Heard, and taken back").map(({ whole }) => whole.state);
    await until(() => added().length === 1, "it on the board");
    await first.getByRole("dialog").waitFor({ state: "detached" });
    // The page has heard so: nothing is left of the new work item but what puts it back.
    await nothingStored(first);
    await first.keyboard.press("z");
    await first.getByText("Put back").waitFor();
    await until(() => first.evaluate(() => Object.entries(localStorage).some(([name, value]) => name.startsWith("brigade-drafts ") && value.includes('"undoes"'))), "the undo kept");
    await first.waitForTimeout(300);
    const next = await closes(first);
    await on.context.unroute("**/app/api/act");
    const second = await on.open("board", TEAMS.ours, next);
    await nothingStored(second);
    assert.deepEqual(added(), ["dropped"]);
    assert.equal(await second.locator(".refused").count(), 0, "it was sent, so nothing is told of");
  });

  // A title and a description keep themselves, and are drafts until they are answered. One that is put back is none any more.
  /** Lets no act of the page that is there now have an answer, also not as it goes, and those of the next page through. */
  const unheard = async (page: Page, arrives: boolean): Promise<string[]> => {
    const sent: string[] = [];
    let isNext = false;
    page.on("framenavigated", () => (isNext = true));
    await page.route("**/app/api/act", async (route) => {
      sent.push(JSON.parse(route.request().postData()!).act_id);
      if (isNext) return void (await route.continue());
      if (arrives) await route.fetch();
    });
    return sent;
  };
  const described = () => [...on.board().held.values()].map(({ whole }) => whole).find(({ description, state }) => description && state === "open")!;
  for (const arrives of [true, false]) {
    test(`an edit that was put back before its answer is put back by the next page too, when the edit ${arrives ? "arrived" : "did not arrive"}`, async () => {
      const page = await on.open("board");
      const asked: string[] = [];
      page.on("dialog", (dialog) => (asked.push(dialog.type()), void dialog.accept()));
      const item = described();
      const was = item.description;
      await on.open(`board/${item.id}`, TEAMS.ours, page);
      const sent = await unheard(page, arrives);
      await edit(page, "Written, and put back at once");
      await page.keyboard.press("Escape");
      await until(() => sent.length === 1 && (!arrives || on.there(item.id).description === "Written, and put back at once"), "the edit on its way");
      await page.keyboard.press("z");
      await page.getByText("Put back").first().waitFor();
      assert.equal(sent.length, 1, "the undo waits for the edit's answer");
      await page.reload();
      await until(() => sent.length === 3, "the edit once more, and what puts it back");
      await nothingStored(page);
      assert.equal(sent[1], sent[0], "the edit under the id it had");
      assert.equal(on.there(item.id).description, was);
      assert.deepEqual(asked, [], "nobody is asked to stay, for nothing is lost");
      assert.equal(await page.locator(".refused").count(), 0);
      assert.equal(await dialog(page).count(), 0);
    });
  }

  test("an edit of two writes is put back by the next page too, when only the second was not answered", async () => {
    const page = await on.open("board");
    const item = described();
    const was = item.description;
    await on.open(`board/${item.id}`, TEAMS.ours, page);
    await edit(page, "One");
    // Its writer looks at another window, and goes on.
    await page.evaluate(() => window.dispatchEvent(new Event("blur")));
    await until(() => on.there(item.id).description === "One", "the first write");
    await until(() => page.evaluate(() => Object.entries(localStorage).every(([name, value]) => !name.startsWith("brigade-drafts ") || !value.includes('"sent"'))), "its answer");
    const sent = await unheard(page, true);
    await page.keyboard.type(" two");
    await page.keyboard.press("Escape");
    await until(() => on.there(item.id).description === "One two", "the second write");
    await page.keyboard.press("z");
    await page.getByText("Put back").first().waitFor();
    assert.equal(sent.length, 1, "the undo waits for the write's answer");
    await page.reload();
    await until(() => sent.length === 3, "the write once more, and what puts the edit back");
    await nothingStored(page);
    assert.equal(sent[1], sent[0]);
    assert.equal(on.there(item.id).description, was, "the text from before both");
    assert.equal(await page.locator(".refused").count(), 0);
  });

  test("an edit that was answered is put back by the next page too when only the undo went unheard", async () => {
    const page = await on.open("board");
    const item = described();
    const was = item.description;
    await on.open(`board/${item.id}`, TEAMS.ours, page);
    await edit(page, "Heard, and put back");
    await page.keyboard.press("Escape");
    await until(() => on.there(item.id).description === "Heard, and put back", "the edit");
    await nothingStored(page);
    // What puts it back is lost on its way.
    const sent = await unheard(page, false);
    await page.keyboard.press("z");
    await until(() => sent.length === 1, "the undo on its way");
    await page.reload();
    await until(() => on.there(item.id).description === was, "the text from before");
    await nothingStored(page);
  });

  test("an edit that was put back longer ago than a day is told of with its text, and not sent", async () => {
    const first = await on.open("board");
    const item = described();
    await on.open(`board/${item.id}`, TEAMS.ours, first);
    const sent = await unheard(first, false);
    await edit(first, "Never heard of");
    await first.keyboard.press("Escape");
    await first.keyboard.press("z");
    await first.getByText("Put back").first().waitFor();
    // As it is kept, and more than 20 hours older.
    await first.evaluate(() => {
      const name = sessionStorage.getItem("brigade-page")!;
      const entry = JSON.parse(localStorage.getItem(name)!);
      for (const act of entry.acts) act.at -= 21 * 60 * 60 * 1000;
      addEventListener("pagehide", () => localStorage.setItem(name, JSON.stringify(entry)));
    });
    await first.reload();
    await first.locator(".refused").filter({ hasText: "You sent this and took it back" }).getByText("Never heard of").waitFor();
    assert.equal(await first.locator(".refused").count(), 1);
    assert.equal(sent.length, 1, "the page that is gone sent it, and this one nothing");
  });

  /**
   * From now on the server takes no act, for as long as the test runs. An act outlives its page, so one that is on its way as that
   * closes arrives whatever holds the page's requests (work item 711), and what another page sends is seen at that page alone.
   */
  const isMoving = () => void on.server.switches.failing.set("act", { code: "unavailable", message: "The server is moving.", retryable: true });
  const actsOf = (page: Page): string[] => {
    const sent: string[] = [];
    page.on("request", (request) => void (request.url().endsWith("/app/api/act") && sent.push(request.postData()!)));
    return sent;
  };

  test("what was put back longer ago than a day, and only the undo went unheard, is told of by its number, and not sent", async () => {
    const first = await on.open("board");
    await first.keyboard.press("c");
    await first.getByRole("dialog").getByRole("textbox").first().fill("Believed gone");
    await first.keyboard.press(send);
    const added = () => [...on.board().held.values()].filter(({ whole }) => whole.title === "Believed gone").map(({ whole }) => whole);
    await until(() => added().length === 1, "it on the board");
    await first.getByRole("dialog").waitFor({ state: "detached" });
    await nothingStored(first);
    isMoving();
    await first.keyboard.press("z");
    await first.getByText("Put back").waitFor();
    const other = await on.context.newPage();
    await other.goto(`${on.server.address}/app/${TEAMS.ours}/nowhere/at/all`);
    await closes(first, other);
    const aged = await other.evaluate(() => {
      let aged = 0;
      for (const name of Object.keys(localStorage).filter((name) => name.startsWith("brigade-drafts "))) {
        const entry = JSON.parse(localStorage[name]);
        for (const act of entry.acts) (act.at -= 21 * 60 * 60 * 1000), aged++;
        localStorage[name] = JSON.stringify(entry);
      }
      return aged;
    });
    assert.equal(aged, 1, "only what puts it back is left");
    const sent = actsOf(other);
    const second = await on.open("board", TEAMS.ours, other);
    const { number } = added()[0]!;
    const card = second.locator(".refused", { hasText: "You took back what you did" });
    await card.getByText(`Look whether it is still on the board: ${number}, "Believed gone".`).waitFor();
    assert.equal(await second.locator(".refused").count(), 1);
    await card.getByRole("button", { name: "Open it" }).click();
    await panel(second).getByText("Believed gone").first().waitFor();
    await nothingStored(second);
    await second.reload();
    await panel(second).getByText("Believed gone").first().waitFor();
    await second.waitForTimeout(500);
    assert.equal(await second.locator(".refused").count(), 0, "it is told of once");
    assert.deepEqual(sent, [], "the undo is not sent");
  });

  /** Opens a page on which edits of these were taken back a day ago, and nobody heard of that. */
  const afterADay = async (path: string, ids: string[]): Promise<Page> => {
    withProjects(on.board());
    const { name } = on.board().projects.page(LANTERN);
    const other = await on.context.newPage();
    await other.goto(`${on.server.address}/app/${TEAMS.ours}/nowhere/at/all`);
    await other.evaluate(([team_ref, ids, was]) => {
      const at = Date.now() - 21 * 60 * 60 * 1000;
      const acts = ids.map((id, nth) => ({ team_ref, act_id: crypto.randomUUID(), act: { do: "edit", id, title: { is: "Before", was } }, at, undoes: `one ${nth}` }));
      localStorage.setItem(`brigade-drafts ${crypto.randomUUID()}`, JSON.stringify({ writer: "a1", acts, left: [], drafts: [], choices: [] }));
    }, [TEAMS.ours, ids, name] as const);
    return on.open(path, TEAMS.ours, other);
  };
  const isAt = (page: Page, nth: number) => until(() => page.evaluate((id) => document.activeElement?.id === id, requirement(nth)), "the focus on the requirement");

  test("an undo on a requirement or a project that went unheard a day ago is told of with the project's name and the way there", async () => {
    const page = await afterADay("board", [ofRequirement(LANTERN, requirement(11)), ofProject(LANTERN)]);
    const { name } = on.board().projects.page(LANTERN);
    const says = (what: string) => page.locator(".refused", { hasText: `Look whether it is still on the board: ${what} "${name}".` });
    await says("the project").getByRole("button", { name: "Open it" }).waitFor();
    await says("a requirement of").getByRole("button", { name: "Open it" }).click();
    await page.waitForURL(new RegExp(`projects/${LANTERN}#${requirement(11)}$`));
    await isAt(page, 11);
    await nothingStored(page);
    assert.notEqual(on.board().projects.page(LANTERN).name, "Before", "nothing is sent");
  });

  withEachLetters(test, "the way to a requirement from its project's own page shows it again when the filter leaves it out, and says when it is not there", async () => {
    const page = await afterADay(`projects/${LANTERN}`, [ofRequirement(LANTERN, requirement(1)), ofRequirement(LANTERN, "00000000000000ff")]);
    await page.getByRole("button", { name: /not yet$/ }).click();
    await page.locator(`[id="${requirement(1)}"]`).waitFor({ state: "detached" });
    const open = page.locator(".refused").getByRole("button", { name: "Open it" });
    await open.first().click();
    await isAt(page, 1);
    const isNone = page.getByRole("alert").filter({ hasText: "This project has no such requirement" });
    assert.equal(await isNone.count(), 0);
    await open.last().click();
    await isNone.waitFor();
    // It is said again to whoever is further down by now.
    await page.locator("#comments").evaluate((at) => at.scrollIntoView());
    await until(async () => !(await isNone.evaluate((says) => says.getBoundingClientRect().bottom > 0)), "it out of sight");
    await open.last().click();
    await until(() => isNone.evaluate((says) => says.getBoundingClientRect().top >= 0), "it in sight");
    await open.first().click();
    await isNone.waitFor({ state: "detached" });
    await isAt(page, 1);
  });

  test("a way to a requirement goes with its project's page, and is no fault of the next one's", async () => {
    let lets = () => {};
    const held = new Promise<void>((let_) => (lets = let_));
    await on.context.route("**/app/api/project", async (route) => {
      if (JSON.parse(route.request().postData()!).id === LANTERN) await held;
      await route.continue().catch(() => {});
    });
    const page = await afterADay(`projects/${LANTERN}`, [ofRequirement(LANTERN, requirement(1))]);
    await page.locator(".refused").getByRole("button", { name: "Open it" }).click();
    await page.getByText("Reading the project…").waitFor();
    await page.getByRole("link", { name: "Harbour", exact: true }).click();
    await page.getByText("What will be true when it is done?").waitFor();
    const isNone = page.getByText("This project has no such requirement");
    assert.equal(await isNone.count(), 0);
    lets();
    await page.getByRole("link", { name: "Lantern", exact: true }).first().click();
    await page.locator(`[id="${requirement(1)}"]`).waitFor();
    await page.waitForTimeout(300);
    assert.equal(await isNone.count(), 0);
    assert.notEqual(await page.evaluate(() => document.activeElement?.id), requirement(1), "nobody is brought there later");
  });

  for (const [what, says] of [["sent", "You sent this, and the page was closed"], ["put back", "You sent this and took it back, and the page was closed"]] as const) test(`what was ${what} longer ago than a day is told of, with what was written on it, and not sent`, async () => {
    const first = await on.open("board");
    isMoving();
    await first.keyboard.press("c");
    await first.getByRole("dialog").getByRole("textbox").first().fill(`Long ago, ${what}`);
    await first.keyboard.press(send);
    await first.getByRole("dialog").waitFor({ state: "detached" });
    if (what === "put back") await first.keyboard.press("z");
    await first.getByText(what === "sent" ? "Added" : "Put back").first().waitFor();
    // The last of it is written as the page goes, so what it left is made older after that.
    const other = await on.context.newPage();
    await other.goto(`${on.server.address}/app/${TEAMS.ours}/nowhere/at/all`);
    await closes(first, other);
    await other.evaluate((team) => {
      for (const name of Object.keys(localStorage).filter((name) => name.startsWith("brigade-drafts "))) {
        const entry = JSON.parse(localStorage[name]);
        if (entry.acts.length === 0) continue;
        for (const act of entry.acts) act.at -= 21 * 60 * 60 * 1000;
        entry.drafts.push([`${team} new-${entry.acts[0].act_id} comment`, { text: "Said on it", of: "" }, Date.now()]);
        localStorage[name] = JSON.stringify(entry);
      }
    }, TEAMS.ours);
    const sent = actsOf(other);
    const second = await on.open("board", TEAMS.ours, other);
    const card = second.locator(".refused", { hasText: says });
    await card.waitFor();
    assert.equal(await second.locator(".refused").count(), 1, "told of once, with its text");
    assert.deepEqual(await card.locator("pre").allInnerTexts(), [`Long ago, ${what}`, "Said on it"]);
    assert.deepEqual(sent, [], "nothing of it sent");
  });

  test("nobody else sees what was written, and signing out leaves nothing of it in any tab", async () => {
    const id = on.some(() => true).id;
    const [page, second] = [await on.open(`board/${id}`), await on.open(`board/${id}`, TEAMS.ours, await on.context.newPage())];
    assert.notEqual(page, second);
    for (const one of [page, second]) await panel(one).getByPlaceholder("Comment").fill("Private");
    on.server.switches.signedOut = true;
    for (const board of on.server.boards.values()) board.wake();
    await page.locator(".kept-card pre").getByText("Private").waitFor();
    on.server.switches.signedOut = false;
    on.server.switches.account = ROBIN;
    await page.evaluate(() => dispatchEvent(new Event("focus")));
    await page.getByRole("heading", { name: "Another account is signed in here now" }).waitFor();
    assert.equal(await page.locator(".kept-card").count(), 0);
    on.server.switches.account = undefined;
    await page.evaluate(() => dispatchEvent(new Event("focus")));
    await panel(page).waitFor();
    assert.equal(await panel(page).getByPlaceholder("Comment").inputValue(), "Private");
    await page.locator(".side .account").click();
    await page.getByText("What you have written and not sent goes when you sign out.").waitFor();
    await page.getByRole("button", { name: "Sign out", exact: true }).click();
    await page.getByRole("heading", { name: "You are signed out" }).waitFor();
    for (const one of [page, second]) await nothingStored(one);
    assert.equal(await page.locator(".kept-card").count(), 0);
  });

  test("a tab that is signed out stays so for whoever signs in in another one, and is there again for the person who wrote in it", async () => {
    const id = on.some(() => true).id;
    const page = await on.open(`board/${id}`);
    const box = panel(page).getByPlaceholder("Comment");
    await box.fill("Private");
    on.server.switches.signedOut = true;
    for (const board of on.server.boards.values()) board.wake();
    await page.locator(".kept-card pre").getByText("Private").waitFor();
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
    await page.getByRole("heading", { name: "Another account is signed in here now" }).waitFor();
    assert.equal(await page.title(), "Another account is signed in here now · Brigade Board");
    assert.equal(await page.locator(".kept-card").count(), 0);
    on.server.switches.account = undefined;
    const back = await on.open("board", TEAMS.ours, await on.context.newPage());
    // Their own tab goes on by itself: nobody has to click into it.
    await card(page, first.id).getByText("While Robin is here").waitFor();
    assert.equal(await box.inputValue(), "Private");
    await until(async () => (await page.title()).includes(on.there(id).title), "its title again");
    assert.equal(await back.getByRole("heading", { name: "You are signed out" }).count(), 0);
  });

  test("another tab's word that nobody is signed in comes late, and does not put out a tab whose person is back", async () => {
    const { id } = on.some(() => true);
    const page = await on.open(`board/${id}`);
    await panel(page).getByPlaceholder("Comment").fill("Private");
    const second = await on.open("board", TEAMS.ours, await on.context.newPage());
    await second.locator("#main [data-id]").first().waitFor();
    await until(() => on.board().waiters() === 1, "that one of them waits at the server");
    // The second one is refused as well, and hears it only once the first one is there again.
    let refused = 0;
    let go = () => {};
    const isBack = new Promise<void>((then) => (go = then));
    await second.route("**/app/api/changes", async (route) => {
      const response = await route.fetch();
      if (!response.ok()) {
        refused++;
        await isBack;
      }
      await route.fulfill({ response });
    });
    on.server.switches.signedOut = true;
    for (const board of on.server.boards.values()) board.wake();
    await page.getByRole("heading", { name: "You are signed out" }).waitFor();
    await until(() => refused > 0, "that the second one is refused");
    on.server.switches.signedOut = false;
    await page.evaluate(() => dispatchEvent(new Event("focus")));
    await panel(page).waitFor();
    go();
    await second.getByRole("heading", { name: "You are signed out" }).waitFor();
    await page.waitForTimeout(300);
    assert.equal(await page.getByRole("heading", { name: "You are signed out" }).count(), 0);
    assert.equal(await panel(page).getByPlaceholder("Comment").inputValue(), "Private");
  });

  for (const isLaterFirst of [false, true])
    test(`one's own tab goes on by itself when the answer takes longer than its next look is away${isLaterFirst ? ", and that one is answered first" : ""}`, async () => {
      const page = await on.open();
      await page.locator("#main [data-id]").first().waitFor();
      let looks = 0;
      let hasLater = false;
      await page.route("**/app/api/me", async (route) => {
        const nth = ++looks;
        // Nothing reaches the server at first, so the tab looks again a second later. It is told before that second is over.
        if (nth === 1) return route.abort();
        const response = await route.fetch();
        if (nth === 2) {
          const end = Date.now() + 2000;
          await until(() => (isLaterFirst ? hasLater : looks > 2) || Date.now() > end, "the look after it, or none");
        } else if (!isLaterFirst) await new Promise((over) => setTimeout(over, 300));
        await route.fulfill({ response }).catch(() => {});
        if (nth === 3) setTimeout(() => (hasLater = true), 300);
      });
      on.server.switches.signedOut = true;
      for (const board of on.server.boards.values()) board.wake();
      await page.getByRole("heading", { name: "You are signed out" }).waitFor();
      await until(() => looks >= 1, "the look that comes to nothing");
      on.server.switches.signedOut = false;
      const other = await on.open("board", TEAMS.ours, await on.context.newPage());
      await other.locator("#main [data-id]").first().waitFor();
      await page.locator("#main [data-id]").first().waitFor();
    });

  for (const by of ["the word of another tab", "somebody who goes to it"] as const) {
    test(`one's own tab goes on when ${by} comes while it looks by itself, however the two looks end`, async () => {
      for (const ends of ["in order", "the later first", "the later lost", "the earlier lost"] as const) {
        const { id } = on.some(() => true);
        const page = await on.open(`board/${id}`, TEAMS.ours, await on.context.newPage());
        await panel(page).getByPlaceholder("Comment").fill("Private");
        let [foundNobody, isIn] = [false, false];
        // Each look has its answer from the server at once, and the page has it when the test says so.
        const looks: ((isLost: boolean) => Promise<void>)[] = [];
        await page.route("**/app/api/me", async (route) => {
          const response = await route.fetch();
          const end = (isLost: boolean) => (isLost ? route.abort() : route.fulfill({ response }));
          if (isIn && looks.length < 2) return void looks.push(end);
          await end(false);
          foundNobody = true;
        });
        on.server.switches.signedOut = true;
        for (const board of on.server.boards.values()) board.wake();
        await page.getByRole("heading", { name: "You are signed out" }).waitFor();
        await until(() => foundNobody, "a look that found nobody");
        on.server.switches.signedOut = false;
        isIn = true;
        await until(() => looks.length === 1, "the look by the clock");
        const other = by === "the word of another tab" ? await on.open("board", TEAMS.ours, await on.context.newPage()) : undefined;
        if (!other) await page.evaluate(() => dispatchEvent(new Event("focus")));
        await until(() => looks.length === 2, "the look for who comes back");
        const [first, second] = looks as [(typeof looks)[0], (typeof looks)[0]];
        for (const end of ends === "the later first" ? [second, first] : [first, second]) {
          await end((ends === "the later lost" && end === second) || (ends === "the earlier lost" && end === first));
          await page.waitForTimeout(100);
        }
        await page.locator("#main").waitFor();
        assert.equal(await panel(page).getByPlaceholder("Comment").inputValue(), "Private", ends);
        await page.close({ runBeforeUnload: false });
        await other?.close();
      }
    });
  }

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
    await page.getByRole("heading", { name: "Another account is signed in here now" }).waitFor();
    assert.equal(await theirs.locator("[data-was-out]").count(), 0);
  });

  test("somebody else who signs out takes nothing of the first person's with them", async () => {
    const page = await on.open(`board/${on.some(() => true).id}`);
    const box = panel(page).getByPlaceholder("Comment");
    await box.fill("Private");
    on.server.switches.account = ROBIN;
    const other = await on.open("board", TEAMS.ours, await on.context.newPage());
    await page.getByRole("heading", { name: "Another account is signed in here now" }).waitFor();
    await other.locator(".side .account").click();
    await other.getByRole("button", { name: "Sign out", exact: true }).click();
    await other.getByRole("heading", { name: "You are signed out" }).waitFor();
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
    await page.getByRole("heading", { name: "This page could not be opened" }).waitFor();
    await page.locator(".kept-card pre").getByText("Private").waitFor();
    on.server.switches.failing.clear();
    on.server.switches.account = ROBIN;
    await on.open("board", TEAMS.ours, await on.context.newPage());
    await page.getByRole("heading", { name: "Another account is signed in here now" }).waitFor();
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
    const box = panel(page).getByPlaceholder("Comment");
    // It is the comment that is refused first, and nothing that the page happens to read.
    let next = {};
    await page.route("**/app/api/act", (route) => (Object.assign(on.server.switches, next), route.continue()));
    // Nobody is signed in, and then somebody else.
    for (const account of [undefined, ROBIN]) {
      await until(() => on.board().waiters() === 1, "the wait for changes");
      await box.fill("Private");
      const looks = on.server.asked.get("changes") ?? 0;
      next = account ? { account } : { signedOut: true };
      await page.keyboard.press(send);
      const says = account ? "Another account is signed in here now" : "You are signed out";
      await page.getByRole("heading", { name: says }).waitFor();
      assert.equal((on.server.asked.get("changes") ?? 0) - looks, 1, "a page that was left before does not look as well");
      assert.equal(await page.getByText("Private").count(), account ? 0 : 1);
      assert.equal(await page.title(), `${says} · Brigade Board`);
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
    await page.getByRole("heading", { name: "Another account is signed in here now" }).waitFor();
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
    await page.getByRole("heading", { name: "You are signed out" }).waitFor();
    await until(() => isAnswered, "a second look after one that failed");
    on.server.switches.account = undefined;
    await page.evaluate(() => dispatchEvent(new Event("focus")));
    await page.locator("#main").waitFor();
    const late = page.waitForResponse("**/app/api/me");
    go();
    await late;
    // It would be gone, and not come back.
    await page.waitForTimeout(500);
    assert.equal(await page.getByRole("heading", { name: "You are signed out" }).count(), 0);
  });

  test("an answer that somebody else is signed in counts when a later look came to nothing, and is not the reason given once its person is back", async () => {
    const { id } = on.some(({ list }) => list === "todo");
    const page = await on.open(`board/${id}`);
    await panel(page).getByPlaceholder("Comment").fill("Private");
    // No tab is told who signs in. The first look has its answer late, and the second one none.
    let nth = 0;
    let go = () => {};
    const held = new Promise<void>((over) => (go = over));
    let isAnswered = false;
    await page.route("**/app/api/me", async (route) => {
      nth++;
      if (nth === 2) return route.abort();
      const response = await route.fetch();
      if (nth > 1) return route.fulfill({ response });
      isAnswered = true;
      await held;
      await route.fulfill({ response });
    });
    on.server.switches.account = ROBIN;
    await page.keyboard.press(send);
    await page.getByRole("heading", { name: "You are signed out" }).waitFor();
    await until(() => isAnswered, "the first look on its way back");
    await page.evaluate(() => dispatchEvent(new Event("focus")));
    await until(() => nth === 2, "the second one lost");
    go();
    await page.getByRole("heading", { name: "Another account is signed in here now" }).waitFor();
    assert.equal(await page.getByText("Private").count(), 0);
    on.server.switches.account = undefined;
    await page.evaluate(() => dispatchEvent(new Event("focus")));
    await told().getByText("You were signed out here when it was sent.").waitFor();
    assert.equal(await page.getByText("Another account").count(), 0);
    assert.equal(await panel(page).getByPlaceholder("Comment").inputValue(), "Private");
  });

  test("a tab whose person is back while nothing reaches the server is there again with the connection", async () => {
    const { id } = on.some(({ list }) => list === "todo");
    const page = await on.open(`board/${id}`);
    await panel(page).getByPlaceholder("Comment").fill("Kept");
    on.server.switches.account = ROBIN;
    const theirs = await on.context.newPage();
    // What the tab asks from now on comes to nothing.
    let failed = 0;
    await page.route("**/app/api/**", (route) => (failed++, route.abort()));
    await on.open("board", TEAMS.ours, theirs);
    await page.getByRole("heading", { name: "Another account is signed in here now" }).waitFor();
    on.server.switches.account = undefined;
    await theirs.reload();
    await theirs.locator("#main [data-id]").first().waitFor();
    const before = failed;
    await until(() => failed > before, "one more look that fails");
    assert.equal(await page.getByRole("heading", { name: "You are signed out" }).count(), 1);
    await page.unroute("**/app/api/**");
    // No focus and no click here: they bring it back too.
    await panel(page).waitFor();
    assert.equal(await panel(page).getByPlaceholder("Comment").inputValue(), "Kept");
  });

  test("a look that comes to nothing when its person signs in elsewhere is made again, and the board is read once for whoever comes back", async () => {
    const page = await on.open();
    await page.locator("#main [data-id]").first().waitFor();
    on.server.switches.account = ROBIN;
    for (const board of on.server.boards.values()) board.wake();
    await page.getByRole("heading", { name: "Another account is signed in here now" }).waitFor();
    await until(() => (on.server.asked.get("me") ?? 0) >= 2, "the answer that it is somebody else");
    let failed = 0;
    await page.route("**/app/api/**", (route) => (failed++, route.abort()));
    on.server.switches.account = undefined;
    const theirs = await on.open("board", TEAMS.ours, await on.context.newPage());
    await theirs.locator("#main [data-id]").first().waitFor();
    await until(() => failed > 0, "the look that comes to nothing");
    await page.unroute("**/app/api/**");
    await page.locator("#main [data-id]").first().waitFor();
    await theirs.close();
    // Signed out once more, and back with both words that a tab is told with.
    on.server.switches.signedOut = true;
    for (const board of on.server.boards.values()) board.wake();
    await page.getByRole("heading", { name: "You are signed out" }).waitFor();
    on.server.switches.signedOut = false;
    let boards = 0;
    page.on("request", (request) => request.url().endsWith("/board") && boards++);
    // The page asks for the stars as well, and first. The second look is answered once the board is there.
    let nth = 0;
    let go = () => {};
    const isThere = new Promise<void>((over) => (go = over));
    await page.route("**/app/api/me", async (route) => (++nth > 2 && (await isThere), route.continue()));
    await page.evaluate(() => (document.dispatchEvent(new Event("visibilitychange")), dispatchEvent(new Event("focus"))));
    await page.locator("#main [data-id]").first().waitFor();
    assert.equal(nth, 3);
    const late = page.waitForResponse("**/app/api/me");
    go();
    await (await late).finished();
    await page.waitForTimeout(300);
    assert.equal(boards, 1);
  });

  test("an answer from before somebody else signed in shows them nothing", async () => {
    const { id } = on.some(({ list }) => list === "todo");
    const page = await on.open(`board/${id}`);
    await panel(page).getByPlaceholder("Comment").fill("Private");
    let nth = 0;
    let go = () => {};
    const held = new Promise<void>((over) => (go = over));
    let isAnswered = false;
    await page.route("**/app/api/me", async (route) => {
      if (++nth > 1) return route.abort();
      on.server.switches.signedOut = false;
      const response = await route.fetch();
      isAnswered = true;
      await held;
      await route.fulfill({ response });
    });
    on.server.switches.signedOut = true;
    await page.keyboard.press(send);
    await page.getByRole("heading", { name: "You are signed out" }).waitFor();
    await until(() => isAnswered, "the answer that it is them, on its way");
    on.server.switches.account = ROBIN;
    await on.open("board", TEAMS.ours, await on.context.newPage());
    await page.getByRole("heading", { name: "Another account is signed in here now" }).waitFor();
    await page.evaluate(() => dispatchEvent(new Event("focus")));
    await until(() => nth > 1, "a later look that comes to nothing");
    const late = page.waitForResponse("**/app/api/me");
    go();
    await (await late).finished();
    await page.waitForTimeout(300);
    assert.equal(await page.getByRole("heading", { name: "Another account is signed in here now" }).count(), 1);
    assert.equal(await page.getByText("Private").count(), 0);
  });

  test("what was refused because the sign-in was over is told of on whatever page they come back to", async () => {
    const page = await on.open("roadmap");
    await page.getByRole("link", { name: "Board" }).first().click();
    const { id } = on.some(({ list }) => list === "todo");
    await card(page, id).hover();
    // The sign-in is over as the act comes: whatever else the app asks for would hear of it before, if the key came late.
    await page.route("**/app/api/act", (route) => ((on.server.switches.signedOut = true), route.continue()), { times: 1 });
    await page.keyboard.press("]");
    await page.getByRole("heading", { name: "You are signed out" }).waitFor();
    await page.goBack();
    on.server.switches.signedOut = false;
    await page.evaluate(() => dispatchEvent(new Event("focus")));
    await page.locator('[data-part="next"]').waitFor();
    await told().getByText("You were signed out here when it was sent.").waitFor();
  });

  test("a refusal nobody has put away yet is still there after a sign-in on the same page", async () => {
    const page = await on.open("board");
    const { id } = on.some(({ list }) => list === "todo");
    on.server.switches.refuse = refusal;
    await card(page, id).hover();
    await page.keyboard.press("]");
    await told().getByText(refusal.message).waitFor();
    on.server.switches.signedOut = true;
    for (const board of on.server.boards.values()) board.wake();
    await page.getByRole("heading", { name: "You are signed out" }).waitFor();
    on.server.switches.signedOut = false;
    await page.evaluate(() => dispatchEvent(new Event("focus")));
    await card(page, id).waitFor();
    await page.waitForTimeout(100);
    assert.equal(await told().getByText(refusal.message).count(), 1);
  });

  test("a dialog says what became of the text that was refused, and nothing that was told of before it opened", async () => {
    const page = await on.open("board");
    const { id } = on.some(({ list }) => list === "todo");
    on.server.switches.refuse = { ...refusal, message: "Told of before." };
    await card(page, id).hover();
    await page.keyboard.press("]");
    await told().getByText("Told of before.").waitFor();
    await card(page, id).click();
    on.server.switches.refuse = refusal;
    const answer = hold(on);
    await panel(page).getByPlaceholder("Comment").fill("Not lost");
    await page.keyboard.press(send);
    await page.keyboard.press("ControlOrMeta+k");
    await dialog(page).getByRole("combobox").waitFor();
    assert.equal(await dialog(page).getByRole("alert").textContent(), "");
    answer();
    await until(async () => (await dialog(page).getByRole("alert").textContent()) === `This was not done. ${refusal.message} Your comment is back in its box.`, "all of it, and it alone");
  });

  test("a refusal that a dialog tells of says which team it was in", async () => {
    const page = await on.open(`board/${on.some(() => true).id}`);
    on.server.switches.refuse = refusal;
    const answer = hold(on);
    await panel(page).getByPlaceholder("Comment").fill("For harbour");
    await page.keyboard.press(send);
    await page.locator(".side .team").click();
    await dialog(page).getByRole("option", { name: "lantern" }).click();
    await page.locator(".side .team").getByText("lantern").waitFor();
    await page.keyboard.press("ControlOrMeta+k");
    await dialog(page).getByRole("combobox").waitFor();
    answer();
    await dialog(page).getByRole("alert").getByText("This was not done in harbour.").waitFor();
  });

  test("whoever was removed from the team is told so by its name, never that they are signed out, and the page does not ask on and on", async () => {
    const page = await on.open();
    await page.locator("#main [data-id]").first().waitFor();
    await page.evaluate(() => {
      const looks = new MutationObserver(() => document.body.innerText.includes("signed out") && document.body.setAttribute("data-was-out", ""));
      looks.observe(document.body, { childList: true, subtree: true });
    });
    on.server.switches.letGo.add(TEAMS.ours);
    for (const board of on.server.boards.values()) board.wake();
    const heading = page.getByRole("heading", { name: `You are not in ${on.board().name} any more` });
    await heading.waitFor();
    assert.equal(await page.locator("[data-was-out]").count(), 0);
    await page.waitForTimeout(500);
    const all = () => [...on.server.asked.values()].reduce((sum, times) => sum + times, 0);
    const before = all();
    await page.waitForTimeout(1500);
    assert.ok(all() - before <= 2, `${all() - before} requests`);
    // The other team is there still, and somebody lets them in to this one again.
    await page.getByRole("button", { name: /^To / }).waitFor();
    on.server.switches.letGo.clear();
    await page.evaluate(() => dispatchEvent(new Event("focus")));
    await page.locator("#main [data-id]").first().waitFor();
  });

  test("a board that is refused to somebody who is in its team is not asked for on and on", async () => {
    on.server.switches.failing.set("board", { code: "unauthorized", message: "You are not in this team.", retryable: false });
    const page = await on.context.newPage();
    await page.goto(`${on.server.address}/app/${TEAMS.ours}/board`);
    await page.getByRole("heading", { name: "This page could not be opened" }).waitFor();
    const before = on.server.asked.get("board") ?? 0;
    await page.waitForTimeout(1000);
    assert.equal(on.server.asked.get("board") ?? 0, before);
    on.server.switches.failing.clear();
    await page.getByRole("button", { name: "Try again" }).click();
    await page.locator("#main [data-id]").first().waitFor();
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
    await page.getByRole("heading", { name: "Another account is signed in here now" }).waitFor();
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
    await third.getByRole("heading", { name: "You are signed out" }).waitFor();
    on.server.switches.signedOut = false;
    // The second has two texts open, and a comment that nobody has answered.
    const title = await edit(second, "Mine", "Title");
    elsewhere(on.board(), { do: "edit", id: two.id, title: { was: two.title, is: "Theirs" } });
    await title.press("Escape");
    await dialog(second).locator("[data-mine]").waitFor();
    await page.locator(".side .account").click();
    await page.getByRole("button", { name: "Sign out", exact: true }).click();
    for (const tab of [page, second, third]) {
      await tab.getByRole("heading", { name: "You are signed out" }).waitFor();
      await nothingStored(tab);
      // The server can refuse a tab a moment before the other one tells it who signed out: until then it shows its person their texts.
      await tab.locator(".kept-card").waitFor({ state: "detached" });
    }
    on.server.switches.signedOut = false;
    await second.evaluate(() => dispatchEvent(new Event("focus")));
    await panel(second).waitFor();
    assert.equal(await dialog(second).count(), 0);
    assert.equal(on.there(two.id).title, "Theirs");
  });

  const WORDS = "Nobody else's";
  /** Whether the texts are in the browser's storage, and whether a press is that nobody has the answer to. */
  const keeps = (page: Page, what: string) => page.evaluate((what) => Object.entries(localStorage).some(([name, kept]) => name.startsWith(what) || String(kept).includes(what)), what);
  const PRESS = "brigade-leaving";
  /** Has a page's "Sign out" reach the server, or not, and its answer not reach the page. */
  const losesIt = async (page: Page, { isReached = true, after = async () => {} } = {}) => {
    await page.route("**/app/api/sign-out", async (route) => {
      if (isReached) await route.fetch();
      await after();
      await route.abort().catch(() => {});
    });
  };
  const press = async (page: Page) => {
    await page.locator(".side .account").click();
    await page.getByRole("button", { name: "Sign out", exact: true }).click();
  };

  test("what was written goes with its person who signs out, also when the answer that says so is lost", async () => {
    const [one, two] = [on.some(({ list }) => list === "todo"), on.some(({ list }) => list === "doing")];
    const page = await on.open(`board/${one.id}`);
    const second = await on.open(`board/${two.id}`, TEAMS.ours, await on.context.newPage());
    for (const tab of [page, second]) await panel(tab).getByPlaceholder("Comment").fill(WORDS);
    await losesIt(page);
    // Whoever closes the tab right after the press is signed out all the same: the request outlives the page.
    await page.evaluate(() => {
      const fetched = window.fetch;
      window.fetch = (to, how) => (String(to).endsWith("/sign-out") && sessionStorage.setItem("outlives", String(how?.keepalive)), fetched(to, how));
    });
    await press(page);
    for (const tab of [page, second]) {
      await tab.getByRole("heading", { name: "You are signed out" }).waitFor();
      await until(async () => !(await keeps(tab, WORDS).catch(() => true)), "no text is kept");
      await tab.locator(".kept-card").waitFor({ state: "detached" });
      assert.equal(await keeps(tab, PRESS), false);
    }
    assert.equal(await page.evaluate(() => sessionStorage.getItem("outlives")), "true");
    // It is not there for the same person either.
    on.server.switches.signedOut = false;
    await second.evaluate(() => dispatchEvent(new Event("focus")));
    await panel(second).waitFor();
    assert.equal(await panel(second).getByPlaceholder("Comment").inputValue(), "");
  });

  for (const isAlone of [true, false]) test(`what was written goes with its person who closes the tab right after they signed out${isAlone ? ", when the app is opened again" : ", in another tab"}`, async () => {
    const item = on.some(({ list }) => list === "todo");
    const page = await on.open(`board/${item.id}`);
    await panel(page).getByPlaceholder("Comment").fill(WORDS);
    await until(() => keeps(page, WORDS), "the text is kept");
    const second = await on.open(`board/${item.id}`, TEAMS.ours, await on.context.newPage());
    await panel(second).getByPlaceholder("Comment").fill(`${WORDS} either`);
    if (isAlone) await second.close();
    const out = page.context().waitForEvent("request", (request) => request.url().endsWith("/sign-out"));
    await press(page);
    await out;
    await page.close();
    await until(() => on.server.switches.signedOut, "signed out");
    const later = isAlone ? await on.context.newPage() : second;
    if (isAlone) await later.goto(`${on.server.address}/app/`);
    await later.getByRole("heading", { name: "You are signed out" }).waitFor();
    await until(async () => !(await keeps(later, WORDS)), "no text is kept");
    await later.locator(".kept-card").waitFor({ state: "detached" });
    await until(async () => !(await keeps(later, PRESS)), "nor the mark of the press");
  });

  // What a page does to the storage and what it tells the others go two ways, and the browser may do only the first of it when the page is closed right then.
  const stopsAfter = (page: Page, steps: number) => page.evaluate((steps) => {
    const says = BroadcastChannel.prototype.postMessage;
    BroadcastChannel.prototype.postMessage = function (word) {
      if (this.name !== "brigade-signed-out") says.call(this, word);
    };
    const { setItem, removeItem } = Storage.prototype;
    // The mark of the press is before these. Nothing of the page's goes on after the last.
    let left = steps + 1;
    const counts = () => {
      if (left-- <= 0) throw new Error("The page is closed.");
    };
    Storage.prototype.setItem = function (name, value) {
      counts();
      setItem.call(this, name, value);
    };
    Storage.prototype.removeItem = function (name) {
      counts();
      removeItem.call(this, name);
    };
  }, steps);
  const ALL = 9;
  for (const isAlone of [false, true]) for (const steps of isAlone ? [1, 2] : [1, 2, 3, ALL]) test(`what was written goes with its person who signs out, when their tab is closed after ${steps === ALL ? "all but the word to the others" : `${steps} of what it does then`}${isAlone ? ", and the app is opened again" : ""}`, async () => {
    const item = on.some(({ list }) => list === "todo");
    const page = await on.open(`board/${item.id}`);
    await panel(page).getByPlaceholder("Comment").fill(WORDS);
    await until(() => keeps(page, WORDS), "the text is kept");
    const second = await on.open(`board/${item.id}`, TEAMS.ours, await on.context.newPage());
    await panel(second).getByPlaceholder("Comment").fill(`${WORDS} either`);
    await until(() => keeps(second, `${WORDS} either`), "the other text is kept");
    await second.evaluate(() => localStorage.setItem("brigade-drafts robin", JSON.stringify({ writer: "robin", drafts: [["some", { text: "Robin's", of: "" }, Date.now()]] })));
    if (isAlone) await second.close();
    await stopsAfter(page, steps);
    await press(page);
    if (steps === ALL) await page.getByRole("heading", { name: "You are signed out" }).waitFor();
    else {
      await page.waitForFunction(() => !/^[1-9]/.test(localStorage.getItem("brigade-leaving") ?? ""));
      await page.close();
    }
    const later = isAlone ? await on.context.newPage() : second;
    if (isAlone) await later.goto(`${on.server.address}/app/`);
    await later.getByRole("heading", { name: "You are signed out" }).waitFor();
    await later.locator(".kept-card").waitFor({ state: "detached" });
    for (const what of [WORDS, PRESS]) await until(async () => !(await keeps(later, what)), `${what} is gone`);
    assert.ok(await keeps(later, "Robin's"), "what somebody else wrote stays");
    on.faults.splice(0, Infinity, ...on.faults.filter((fault) => !fault.includes("The page is closed.")));
  });

  test("a tab that is signed out already does what one that was closed did not come to", async () => {
    const item = on.some(({ list }) => list === "todo");
    const page = await on.open(`board/${item.id}`);
    const second = await on.open(`board/${item.id}`, TEAMS.ours, await on.context.newPage());
    await press(page);
    for (const tab of [page, second]) await tab.getByRole("heading", { name: "You are signed out" }).waitFor();
    await until(async () => !(await keeps(second, PRESS)), "all of it is done");
    // Loaded anew, it does not know whose it was. It goes on asking who is signed in, and finds the mark then.
    await second.reload();
    await second.getByRole("heading", { name: "You are signed out" }).waitFor();
    await page.evaluate((text) => {
      localStorage.setItem("brigade-drafts late", JSON.stringify({ writer: "a1", drafts: [["some", { text, of: "" }, Date.now()]] }));
      localStorage.setItem("brigade-leaving", "0 a1");
    }, WORDS);
    for (const what of [WORDS, PRESS]) await until(async () => !(await keeps(second, what)), `${what} is gone`);
  });

  test("what was written goes with its person who signed out, also when no tab was left to do it and they signed in again", async () => {
    const item = on.some(({ list }) => list === "todo");
    const page = await on.open(`board/${item.id}`);
    await panel(page).getByPlaceholder("Comment").fill(WORDS);
    await until(() => keeps(page, WORDS), "the text is kept");
    // As a page leaves it that was closed right after it had heard that they are signed out.
    await page.evaluate(() => localStorage.setItem("brigade-leaving", `0 ${(JSON.parse(Object.entries(localStorage).find(([name]) => name.startsWith("brigade-drafts"))![1]) as { writer: string }).writer}`));
    await page.reload();
    await panel(page).waitFor();
    for (const what of [WORDS, PRESS]) await until(async () => !(await keeps(page, what)), `${what} is gone`);
    assert.equal(await panel(page).getByPlaceholder("Comment").inputValue(), "");
    // What they write from then on is kept.
    await panel(page).getByPlaceholder("Comment").fill("Anew");
    await until(() => keeps(page, "Anew"), "the new text is kept");
  });

  test("what somebody writes once they are signed in again stays, also when another tab hears only then that they had signed out", async () => {
    const item = on.some(({ list }) => list === "todo");
    const page = await on.open(`board/${item.id}`);
    const second = await on.open(`board/${item.id}`, TEAMS.ours, await on.context.newPage());
    await panel(second).getByPlaceholder("Comment").fill(WORDS);
    await until(() => keeps(second, WORDS), "the text is kept");
    // It stands still, as one does that the browser has put to sleep.
    await second.evaluate(() => void setTimeout(() => {
      for (const end = Date.now() + 5000; Date.now() < end; );
    }));
    await press(page);
    await page.getByRole("heading", { name: "You are signed out" }).waitFor();
    on.server.switches.signedOut = false;
    await page.goto(`${on.server.address}/app/${TEAMS.ours}/board/${item.id}`);
    await panel(page).getByPlaceholder("Comment").fill("Anew");
    await until(() => keeps(page, "Anew"), "the new text is kept");
    // It answers once it has come to itself, and has heard all of it a moment later.
    await second.evaluate(() => 0);
    await until(async () => (await second.locator(".kept-card").count()) === 0 && !(await second.getByPlaceholder("Comment").evaluateAll((all) => all.some((one) => (one as HTMLTextAreaElement).value !== ""))), "the old text is gone");
    await second.waitForTimeout(500);
    assert.equal(await panel(page).getByPlaceholder("Comment").inputValue(), "Anew");
    assert.ok(await keeps(page, "Anew"));
    assert.equal(await keeps(page, WORDS), false);
    await page.reload();
    await until(async () => (await panel(page).getByPlaceholder("Comment").inputValue()) === "Anew", "the new text is there after a reload");
  });

  for (const isTold of [true, false]) test(`what was written stays when signing out came to nothing, ${isTold ? "and its person was told so" : "and nobody knew it at first"}, also when the sign-in runs out some day after that`, async () => {
    const item = on.some(({ list }) => list === "todo");
    const page = await on.open(`board/${item.id}`);
    await panel(page).getByPlaceholder("Comment").fill(WORDS);
    await losesIt(page, { isReached: false });
    if (!isTold) await page.route("**/app/api/me", (route) => route.abort());
    await press(page);
    await page.getByRole("alert").filter({ hasText: "The server could not be reached." }).waitFor();
    await page.keyboard.press("Escape");
    assert.equal(await panel(page).getByPlaceholder("Comment").inputValue(), WORDS);
    assert.equal(await keeps(page, PRESS), !isTold);
    if (!isTold) {
      // Two minutes later the server tells them what changed, so they are signed in still.
      await page.evaluate((name) => localStorage.setItem(name, localStorage.getItem(name)!.replace(/^\d+/, (at) => String(Number(at) - 120_000))), PRESS);
      elsewhere(on.board(), { do: "edit", id: item.id, title: { was: item.title, is: "Theirs" } });
      await panel(page).getByRole("heading", { name: "Theirs" }).waitFor();
      elsewhere(on.board(), { do: "edit", id: item.id, title: { was: "Theirs", is: "Theirs again" } });
      await until(async () => !(await keeps(page, PRESS)), "the press is forgotten");
    }
    on.server.switches.signedOut = true;
    on.board().wake();
    await page.getByRole("heading", { name: "You are signed out" }).waitFor();
    await page.locator(".kept-card").getByText(WORDS).waitFor();
    assert.ok(await keeps(page, WORDS));
  });


  test("an act that is refused after its person signed out leaves no text", async () => {
    const page = await on.open(`board/${on.some(() => true).id}`);
    const second = await on.open("board", TEAMS.ours, await on.context.newPage());
    const answer = hold(on);
    await panel(page).getByPlaceholder("Comment").fill("On its way");
    on.server.switches.refuse = refusal;
    await page.keyboard.press(send);
    await second.locator(".side .account").click();
    await second.getByRole("button", { name: "Sign out", exact: true }).click();
    await page.getByRole("heading", { name: "You are signed out" }).waitFor();
    await page.locator(".kept-card").waitFor({ state: "detached" });
    answer();
    await page.waitForTimeout(400);
    assert.equal(await page.locator(".kept-card").count(), 0);
    await nothingStored(page);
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
    const draft = (text: string) => ({ text, of: "Old" });
    await leavesBehind(page, "a1", [
      [`${TEAMS.ours} ${item.id} description`, draft("The second")], [`${TEAMS.ours} ${item.id} conflict 3 description`, draft("The first")], [`${TEAMS.ours} new-1 comment`, draft("On a new one")],
    ]);
    await page.reload();
    await told().locator("pre").first().waitFor();
    assert.deepEqual((await told().locator("pre").allInnerTexts()).toSorted(), ["On a new one", "The first"]);
    assert.equal(await panel(page).getByRole("textbox", { name: "Description" }).inputValue(), "The second");
  });

  withEachLetters(test, "a comment on a new work item goes with it to the id it gets, wherever the page is by then", async () => {
    const other = on.some(({ list }) => list === "todo");
    const page = await on.open();
    page.on("dialog", (dialog) => void dialog.accept());
    const begin = async () => {
      const answer = hold(on);
      await page.getByRole("button", { name: "New work item" }).click();
      await dialog(page).getByLabel("Title").fill("Brand new");
      await page.keyboard.press(send);
      await told().getByRole("button", { name: "Open it" }).click();
      await panel(page).getByPlaceholder("Comment").fill("Begun early");
      await card(page, other.id).click();
      await panel(page).getByRole("heading", { name: other.title }).waitFor();
      answer();
    };
    await begin();
    const made = () => [...on.board().held.values()].find(({ whole }) => whole.title === "Brand new")?.whole;
    await until(() => !!made(), "the new one");
    // It is the last one, out of sight since the other card was clicked.
    await column(page, "todo").locator(".cards").evaluate((cards) => cards.scrollTo(0, cards.scrollHeight));
    await card(page, made()!.id).waitFor();
    // The page is loaded anew with it, by somebody who has just used it: one that nobody has touched since it was loaded may not
    // ask before it is left, and the browser says so.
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
    const there = [...on.board().held.values()].filter(({ whole }) => whole.list === done.key && !hasEnded(whole) && !whole.kind).map(({ whole }) => whole);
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
    if (hasEnded(third)) elsewhere(on.board(), { do: "state", id: third.id, is: "open" });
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
    const [before, began] = [on.server.asked.get("changes")!, performance.now()];
    await page.waitForTimeout(1500);
    // Four in a second and a half, and as many more as the wait was longer on a busy machine: the page goes on asking meanwhile.
    const [asked, took] = [on.server.asked.get("changes")! - before, performance.now() - began];
    assert.ok(asked <= Math.round(took / 375), `${asked} requests in ${Math.round(took)} ms`);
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
    // The tabs draw a change before one of them asks for the next.
    on.board().mostWaiters = 0;
    await move("doing", pages);
    await until(() => on.board().waiters() === 1, "that one of them waits again");
    assert.equal(on.board().mostWaiters, 1);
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

  withEachLetters(test, "the account's menu ends with the version of the server, whole on the lowest window, and says another once the server is one", async () => {
    const page = await on.open(`board/${on.some(() => true).id}`);
    on.server.switches.version = "0.74.0";
    const runs = dialog(page).locator(".runs");
    const menu = async () => {
      // On a narrow window the side bar comes and goes.
      if (page.viewportSize()!.width < 989) await page.getByRole("button", { name: "Where to go" }).click();
      await page.locator(".side .account").click();
    };
    await menu();
    assert.equal(await runs.innerText(), "Brigade 0.74.0");
    // The same app and the same board: only the version is another.
    on.server.switches.version = "0.75.0-dev+eec3083ec162";
    elsewhere(on.board(), { do: "comment", id: on.some(() => true).id, text: "Heard once" });
    await until(async () => (await runs.innerText()) === "Brigade 0.75.0-dev eec3083ec162", "the version of the server that answers now");
    await page.keyboard.press("Escape");
    await panel(page).getByPlaceholder("Comment").fill("Not yet sent");
    for (const [width, height] of [[1280, 800], [390, 844], [320, 640], [740, 340]] as const) {
      await page.setViewportSize({ width, height });
      await menu();
      await dialog(page).getByText("What you have written and not sent goes when you sign out.").waitFor();
      const at = await dialog(page).evaluate((box) => {
        const { top, bottom, left, right } = box.getBoundingClientRect();
        return { top, bottom, left, right, wide: box.scrollWidth - box.clientWidth };
      });
      assert.ok(at.top >= 0 && at.bottom <= height && at.left >= 0 && at.right <= width && at.wide <= 0, `${width}x${height}: ${JSON.stringify(at)}`);
      // The first line and the last can both be reached.
      for (const line of [dialog(page).locator(".who-it-is"), runs]) {
        await line.scrollIntoViewIfNeeded();
        const box = (await line.boundingBox())!;
        assert.ok(box.y >= at.top - 1 && box.y + box.height <= at.bottom + 1, `${width}x${height}: ${JSON.stringify(box)} in ${JSON.stringify(at)}`);
      }
      await page.keyboard.press("Escape");
      await dialog(page).waitFor({ state: "detached" });
      if (width >= 989) continue;
      await page.keyboard.press("Escape");
      await until(async () => !(await page.locator(".side .account").isVisible()), "the side bar gone");
    }
    // It can be selected, and is no link.
    await page.setViewportSize({ width: 1280, height: 800 });
    await menu();
    await runs.click({ clickCount: 3 });
    assert.equal((await page.evaluate(() => String(getSelection()))).trim(), "Brigade 0.75.0-dev eec3083ec162");
    assert.equal(await runs.locator("a, button").count(), 0);
    on.server.switches.version = "";
    elsewhere(on.board(), { do: "comment", id: on.some(() => true).id, text: "Heard again" });
    await runs.waitFor({ state: "detached" });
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
