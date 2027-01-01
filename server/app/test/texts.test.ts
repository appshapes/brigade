// A title and a description keep themselves.

import assert from "node:assert/strict";
import { describe, test } from "node:test";
import type { Refusal } from "../src/shapes.ts";
import { elsewhere, TEAMS } from "../standin/server.ts";
import { card, dialog, edit, hold, leavesBehind, newContext, nothingStored, panel, stopsTheClock, until } from "./browser.ts";
import { browser, on, told, send } from "./chromium.ts";
import { withEachLetters } from "./letters.ts";
import { hasEnded } from "../src/core/view.ts";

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

  withEachLetters(test, "a click puts the cursor on the line that was clicked, and nothing else moves", async () => {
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

  withEachLetters(test, "a click on a link follows it, and selecting text opens nothing", async () => {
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
    await stopsTheClock(on.page);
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
    const answer = hold(on);
    await edit(page, "One");
    await page.evaluate(() => dispatchEvent(new Event("blur")));
    await until(async () => (await said()) === "Keeping it", "that it is on its way");
    await page.keyboard.type(" two");
    await page.evaluate(() => dispatchEvent(new Event("blur")));
    await page.keyboard.type(" three");
    await page.keyboard.press("Escape");
    assert.equal(acts(), 1);
    assert.equal(await panel(page).locator(".description .marks").innerText(), "One two three", "the page shows what was typed");
    answer();
    await until(() => on.there(item.id).description === "One two three", "all of it");
    assert.equal(acts(), 2);
    assert.equal(await dialog(page).count(), 0, "nobody is asked about their own text");
    // They leave the window while a write is on its way, and the rest follows with nobody at it.
    await until(async () => (await said()) === "Kept", "the answer to that");
    const again = hold(on);
    await edit(page, "Four");
    await away();
    await page.keyboard.type(" five");
    await away();
    again();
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
    await page.getByRole("heading", { name: "You are signed out" }).waitFor();
    assert.deepEqual(order, ["the act is answered", "the sign-out is asked for"]);
    assert.equal(on.there(item.id).description, "Typed last");
    assert.equal(await page.locator(".kept-card").count(), 0);
  });

  test("what was on its way when a page went is kept by the next one, whatever that shows", async () => {
    const [item, other] = [on.some(({ list }) => list === "todo"), on.some(({ list }) => list === "doing")];
    const page = await on.open(`board/${item.id}`);
    page.on("dialog", (dialog) => void dialog.accept());
    // As a page leaves two that went while a write was on its way: the first arrived, and the second did not.
    await leavesBehind(page, "a1", [
      [`${TEAMS.ours} ${item.id} description`, { of: item.description ?? "", sent: "Arrived", text: "Arrived, and more" }],
      [`${TEAMS.ours} ${other.id} title`, { of: other.title, sent: "Did not arrive", text: "Did not arrive" }],
    ]);
    elsewhere(on.board(), { do: "edit", id: item.id, description: { was: item.description ?? "", is: "Arrived" } });
    await page.goto(`${on.server.address}/app/${TEAMS.ours}/roadmap`);
    await until(() => on.there(item.id).description === "Arrived, and more", "the rest of the first");
    await until(() => on.there(other.id).title === "Did not arrive", "the second");
    await nothingStored(page);
    assert.equal(await dialog(page).count(), 0, "it is this person's own text");
  });

  const away = () => on.page.evaluate(() => dispatchEvent(new Event("blur")));
  const changed: Refusal = { code: "conflict", message: "Somebody changed the description while you wrote.", retryable: false, details: { reason: "text_changed", field: "description" } };

  test("what was typed after a write that met another text is shown beside it too", async () => {
    const item = long();
    const page = await on.open(`board/${item.id}`);
    const answer = hold(on);
    on.server.switches.refuse = changed;
    await edit(page, "One");
    await away();
    await page.keyboard.type(" and a long second part");
    elsewhere(on.board(), { do: "edit", id: item.id, description: { was: item.description!, is: "Theirs" } });
    answer();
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
    await until(() => hasEnded(on.there(item.id)), "it closed");
    await edit(page, "Typed since");
    await away();
    await until(() => on.there(item.id).description === "Typed since", "the text");
    await told().getByRole("button", { name: /^Undo/ }).click({ delay: 80 });
    await until(() => !hasEnded(on.there(item.id)), "it open again");
    assert.equal(on.there(item.id).description, "Typed since");
    assert.equal(await box().inputValue(), "Typed since");
  });

  withEachLetters(test, "a press that lasts arrives too, though leaving the text changes the page", async () => {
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
    await page.getByRole("heading", { name: "You are signed out" }).waitFor();
    await nothingStored(page);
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
    await until(() => on.there(item.id).description === "One two" && hasEnded(on.there(item.id)), "both");
    assert.match(await told().getByRole("status").innerText(), /is done/);
    await told().getByRole("button", { name: /^Undo/ }).click();
    await until(() => !hasEnded(on.there(item.id)), "it open again");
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
    await until(() => hasEnded(on.there(item.id)), "it closed");
    await box().fill("Put right");
    await page.keyboard.press("Escape");
    await until(() => on.there(item.id).description === "Put right", "the text put right");
    await page.keyboard.press("z");
    await until(() => on.there(item.id).description === "One two three", "the text from before");
    assert.equal(hasEnded(on.there(item.id)), true);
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
    const context = await newContext(browser, { viewport: { width: 1000, height: 900 }, hasTouch: true });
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
    const answer = hold(on);
    await edit(page, "One");
    await page.keyboard.press("Escape");
    await edit(page, "One, and two");
    await page.keyboard.press("Escape");
    await page.keyboard.press("z");
    assert.equal(await panel(page).locator(".description .marks").innerText(), "One");
    await until(() => on.there(item.id).description === "One", "the first");
    const answered = page.waitForResponse("**/act");
    answer();
    await (await answered).finished();
    await page.waitForTimeout(200);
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
    await stopsTheClock(on.page);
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
    await leavesBehind(page, "a1", [[`${TEAMS.ours} ${gone} description`, { of: "", sent: "Written on it", text: "Written on it" }]]);
    await page.reload();
    await told().locator("pre").getByText("Written on it").waitFor();
    // It stays until it was read, over another page too.
    await page.reload();
    await told().locator("pre").getByText("Written on it").waitFor();
    await told().getByRole("button", { name: "I have read this" }).click();
    await nothingStored(page);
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

  withEachLetters(test, "the cursor goes to the word that was clicked, in every kind of formatted text", async () => {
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
    await page.getByRole("heading", { name: "You are signed out" }).waitFor();
    await page.locator(".kept-card pre").getByText("Written before").waitFor();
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
    await page.getByRole("heading", { name: "You are signed out" }).waitFor();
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

  test("a title that was refused is told of until it is on the board, whatever else is written meanwhile", async () => {
    const item = long();
    const page = await on.open(`board/${item.id}`);
    await edit(page, "A title that is refused", "Title");
    on.server.switches.signedOut = true;
    await page.getByRole("link", { name: "Home" }).first().click();
    await page.getByRole("heading", { name: "You are signed out" }).waitFor();
    on.server.switches.signedOut = false;
    await page.evaluate(() => dispatchEvent(new Event("focus")));
    await told().getByText("This was not done.").waitFor();
    await told().getByRole("button", { name: "Open it" }).click();
    await edit(page, "Another description");
    await page.keyboard.press("Escape");
    await until(() => on.there(item.id).description === "Another description", "the description on the board");
    await page.waitForTimeout(300);
    assert.notEqual(on.there(item.id).title, "A title that is refused");
    assert.equal(await told().getByText("This was not done.").count(), 1);
  });

  test("a page that is left while the server does not answer asks nothing, and the text goes to the board from the next one", async () => {
    const item = long();
    const page = await on.open(`board/${item.id}`);
    const asked: string[] = [];
    page.on("dialog", (dialog) => (asked.push(dialog.type()), void dialog.accept()));
    await edit(page, "Typed last");
    on.server.switches.down = true;
    await away();
    // The app tries again only when it has heard that nobody answered. A browser can send one request twice by itself.
    await until(() => acts() > 2, "a try after another");
    await page.goto("about:blank");
    assert.deepEqual(asked, []);
    on.server.switches.down = false;
    await on.open("board");
    await until(() => on.there(item.id).description === "Typed last", "the text on the board");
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
