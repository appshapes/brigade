// How the app looks, for everyone: names and contrast by axe in light and in dark, a phone's width, and the other browsers.

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { after, afterEach, before, describe, test } from "node:test";
import { createRequire } from "node:module";
import { chromium, type Browser, type Page } from "playwright-core";
import { elsewhere, TEAMS } from "../standin/server.ts";
import { BROWSERS, card, column, dialog, KINDS, panel, Session, until } from "./browser.ts";

/** Where the pictures go (a picture needs a style of Playwright's own, which the policy would stop), when somebody wants to look: `SHOTS=<directory> node --test test/look.test.ts`. */
const SHOTS = process.env.SHOTS;

let browser: Browser;
let on: Session;
let axe: string;
let unsound: string[] = [];
before(async () => {
  browser = await chromium.launch();
  axe = await readFile(createRequire(import.meta.url).resolve("axe-core/axe.min.js"), "utf8");
});
after(() => browser.close());
afterEach(async () => {
  const found = unsound;
  unsound = [];
  await on.end();
  assert.deepEqual(found, []);
});

interface Fault {
  id: string;
  help: string;
  nodes: { html: string; failureSummary: string }[];
}

async function sound(page: Page, name: string): Promise<void> {
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/${name}.png` });
  await page.evaluate(`window.axe || (() => { ${axe} })()`);
  const faults = (await page.evaluate("axe.run().then(({ violations }) => violations)")) as Fault[];
  const said = faults.map(({ id, help, nodes }) => `${id}: ${help}\n${nodes.slice(0, 3).map(({ html, failureSummary }) => `  ${html}\n  ${failureSummary}`).join("\n")}`);
  if (said.length > 0) unsound.push(name, ...said);
}

for (const colorScheme of ["light", "dark"] as const) {
  test(`every page has names and contrast, ${colorScheme}`, async () => {
    on = await Session.start({ browser, context: { viewport: { width: 1440, height: 900 }, colorScheme, bypassCSP: true, reducedMotion: "reduce" } });
    const item = on.some(({ comments, tags }) => comments.length > 1 && tags.length > 1);
    const see = async (name: string, path: string, act?: (page: Page) => Promise<unknown>, team?: string) => {
      const page = await on.open(path, team);
      await page.locator("#main :is([data-id], h1)").first().waitFor({ state: "attached" });
      await act?.(page);
      await sound(page, `${name} ${colorScheme}`);
    };
    const over = (page: Page) => dialog(page).waitFor();
    await see("home", "home", async (page) => {
      // Somebody who was here before has something that waits for them.
      await on.open();
      await card(page, item.id).or(page.locator("#main [data-id]").first()).first().waitFor();
      await page.evaluate(() => Object.keys(localStorage).filter((key) => key.startsWith("brigade-looked")).forEach((key) => localStorage.setItem(key, "2026-01-01T00:00:00Z")));
      await on.open("home");
      await page.getByRole("heading", { name: /^Waits for you/ }).waitFor();
    });
    await see("board", "board");
    await see("filter", "board", async (page) => {
      await page.keyboard.press("f");
      await over(page);
      await page.keyboard.type("we");
      await dialog(page).getByRole("option", { name: /^Title has/ }).waitFor();
    });
    await see("display", "board", async (page) => {
      await page.getByRole("button", { name: /^Display/ }).click();
      await over(page);
    });
    await see("teams", "board", async (page) => {
      await page.locator(".side .team").click();
      await over(page);
    });
    await see("account", "board", async (page) => {
      await page.locator(".side .account").click();
      await over(page);
    });
    await see("starred", `board/${item.id}`, async (page) => {
      await panel(page).locator(".comment").first().waitFor();
      await page.locator(".top button[aria-pressed]").click();
      await page.locator(".stars li").waitFor();
    });
    await see("starred page", `board?tag=${encodeURIComponent(item.tags[0]!)}`, (page) => page.locator(".top button[aria-pressed]").waitFor());
    await see("board with filters", "board?tag=web&assignee=nobody&state=all&hidden=yes");
    await see("rows", "board?as=list");
    await see("nothing fits", "board?words=quillwort");
    await see("work item", `board/${item.id}`, (page) => panel(page).locator(".comment").first().waitFor());
    await see("editing", `board/${item.id}`, async (page) => {
      await panel(page).getByRole("button", { name: /^Edit/ }).click();
    });
    await see("roadmap", "roadmap", (page) => page.getByRole("button", { name: /^Show the/ }).first().click());
    await see("roadmap item", `roadmap/${on.board().order[0]}`, (page) => panel(page).locator(".short a").first().waitFor());
    await see("search", "search?words=customer", (page) => page.locator(".hits a").first().waitFor());
    await see("search for nothing", "search");
    await see("search that finds nothing", "search?words=quillwort");
    await see("lists", "lists");
    await see("the same as", "people", async (page) => {
      await page.getByRole("button", { name: /^The same as/ }).first().click();
      await over(page);
    }, TEAMS.large);
    await see("people", "people", async (page) => {
      await page.getByLabel("Their name").fill("Robin");
      await page.keyboard.press("Enter");
      await page.getByLabel("The link for Robin").waitFor();
    }, TEAMS.large);
    await see("menu", `board/${item.id}`, async (page) => {
      await panel(page).locator(".comment").first().waitFor();
      await page.keyboard.press("ControlOrMeta+k");
      await over(page);
    });
    await see("list", `board/${item.id}`, async (page) => {
      await panel(page).locator("dl button").first().click();
      await over(page);
    });
    await see("tags", `board/${item.id}`, async (page) => {
      await page.keyboard.press("t");
      await over(page);
    });
    await see("add", "board", async (page) => {
      await page.keyboard.press("c");
      await over(page);
    });
    await see("keys", `board/${item.id}`, async (page) => {
      await page.keyboard.press("?");
      await over(page);
    });
    await see("two texts", `board/${item.id}`, async (page) => {
      await panel(page).getByRole("button", { name: /^Edit/ }).click();
      await panel(page).getByLabel("Description").fill("Mine");
      elsewhere(on.board(), { do: "edit", id: item.id, description: { was: on.there(item.id).description ?? "", is: "Theirs" } });
      await panel(page).getByRole("button", { name: "Save" }).click();
      await dialog(page).getByText("Theirs").waitFor();
    });
    await see("refused", "board", async (page) => {
      on.server.switches.refuse = { code: "invalid_input", message: "The board has as many work items as it can hold.", retryable: false, details: { reason: "board_full" } };
      await page.locator("#main [data-id]").first().focus();
      await page.keyboard.press("x");
      await page.getByText("This was not done.").waitFor();
    });
    await see("opened", "board", async (page) => {
      let go = () => {};
      const held = new Promise<void>((then) => (go = then));
      await page.route("**/app/api/**", (route) => held.then(() => route.continue()));
      await page.reload();
      await page.locator(".opening").waitFor();
      await sound(page, `opening ${colorScheme}`);
      go();
      await page.locator("#main [data-id]").first().waitFor();
    });
    await see("signed out", `board/${item.id}`, async (page) => {
      await panel(page).getByPlaceholder("Comment").fill("It is the second address in the mail that is wrong, and nobody has looked at the first.");
      on.server.switches.signedOut = true;
      for (const board of on.server.boards.values()) board.wake();
      await page.getByRole("heading", { name: "You are signed out here" }).waitFor();
      await page.locator(".kept pre").getByText("the second address").waitFor();
    });
  });
}

test("on a phone everything fits, and a card is moved with taps", async () => {
  on = await Session.start({ browser, context: { viewport: { width: 375, height: 700 }, hasTouch: true, isMobile: true, bypassCSP: true } });
  const { id } = on.some(({ list }) => list === "todo");
  for (const path of ["home", "board", "board?tag=web&assignee=nobody", "board?as=list", `board/${id}`, "roadmap", "lists", "people", "search?words=customer"]) {
    const page = await on.open(path, path === "people" ? TEAMS.large : TEAMS.ours);
    await page.locator("#main :is([data-id], h1, h2)").first().waitFor({ state: "attached" });
    const over = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
    assert.ok(over <= 0, `${path} is ${over} pixels too wide`);
    await sound(page, `phone ${path.replace(/\W+/g, " ")}`);
  }
  const page = await on.open();
  await card(page, id).tap();
  await panel(page).getByRole("button", { name: /^List: / }).tap();
  await dialog(page).getByRole("option", { name: "Doing" }).tap();
  await until(() => on.there(id).list === "doing", "the move at the server");
  await panel(page).getByRole("button", { name: "Close this panel" }).tap();
  await column(page, "doing").locator(`[data-id="${id}"]`).waitFor();
});

describe("the other browsers", () => {
  for (const kind of BROWSERS.filter((name) => name !== "chromium")) {
    test(`${kind} opens the board, does an act, and keeps two tabs live`, async () => {
      const other = await KINDS[kind].launch();
      try {
        on = await Session.start({ browser: other, context: { bypassCSP: !!SHOTS } });
        const page = await on.open();
        const second = await on.open("board", TEAMS.ours, await on.context.newPage());
        const { id } = on.some(({ list }) => list === "todo");
        await card(page, id).focus();
        await page.keyboard.press("]");
        await column(second, "doing").locator(`[data-id="${id}"]`).waitFor();
        assert.equal(on.there(id).list, "doing");
        const { id: theirs } = on.some(({ list }) => list === "todo");
        elsewhere(on.board(), { do: "move", id: theirs, list: "review" });
        await Promise.all([page, second].map((page) => column(page, "review").locator(`[data-id="${theirs}"]`).waitFor()));
        assert.equal(on.board().waiters(), 1);
        await page.keyboard.press("ControlOrMeta+k");
        await dialog(page).waitFor();
        await page.keyboard.press("Escape");
        await dialog(page).waitFor({ state: "detached" });
        await card(page, id).click();
        await panel(page).getByRole("button", { name: /^Edit/ }).waitFor();
        if (SHOTS) await page.screenshot({ path: `${SHOTS}/${kind}.png` });
        // A page that is loaded again is there again, and the tabs go on with one waiting request.
        await page.reload();
        await second.reload();
        await column(second, "review").locator(`[data-id="${theirs}"]`).waitFor();
        elsewhere(on.board(), { do: "move", id: theirs, list: "todo" });
        await Promise.all([page, second].map((page) => column(page, "todo").locator(`[data-id="${theirs}"]`).waitFor()));
        assert.equal(on.board().waiters(), 1);
      } finally {
        await on.context.close();
        await other.close();
      }
    });
  }
});
