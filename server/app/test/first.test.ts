// A person's first time on the board: invited to one with work, invited to an empty one, and the first in a team. And the
// three things that make the app quick, each said once.

import assert from "node:assert/strict";
import { test } from "node:test";
import type { BrowserContextOptions, Locator, Page } from "playwright-core";
import { elsewhere, TEAMS } from "../standin/server.ts";
import { BROWSERS, column, dialog, KINDS, panel, Session, tabTo, until } from "./browser.ts";

const PHONE: BrowserContextOptions = { viewport: { width: 390, height: 844 }, hasTouch: true };
const welcome = (page: Page): Locator => page.getByRole("region", { name: /^Welcome to / });
const hint = (page: Page): Locator => page.getByRole("note", { name: "A quicker way" });
/** One would be there by now. */
const noHint = async (page: Page, why?: string) => {
  await page.waitForTimeout(800);
  assert.equal(await hint(page).count(), 0, why);
};
const isOnMain = (page: Page) => until(() => page.evaluate(() => document.activeElement?.id === "main"), "the focus on the page");

for (const browser of BROWSERS) {
  const each = (name: string, run: (session: Session, page: Page) => Promise<void>, context: BrowserContextOptions = {}) =>
    test(`${browser}: ${name}`, async () => {
      const opened = await KINDS[browser].launch();
      const session = await Session.start({ browser: opened, context });
      try {
        session.server.switches.isFirst = true;
        await run(session, session.page);
      } catch (error) {
        await session.end().catch((faults: Error) => ((error as Error).message += `\n${faults.message}`));
        await opened.close();
        throw error;
      }
      await session.end();
      await opened.close();
    });
  const empty = (session: Session, alone = false, board = session.board()) => {
    board.held.clear();
    board.order.splice(0);
    if (alone) board.people = board.people.slice(0, 1);
  };

  each("whoever comes to a board with work is told what it is, once, in each of their browsers", async (session, page) => {
    await session.open("home");
    await welcome(page).getByText(/Each card is a work item, one thing to do/).waitFor();
    assert.equal(await welcome(page).getByRole("link").count(), 1, "one thing to do");
    const lists = session.board().lists.filter(({ hidden }) => !hidden).map(({ name }) => name);
    assert.deepEqual((await welcome(page).locator(".way-of-it").innerText()).split(/\s*\n\s*/), lists, "the lists that the board shows");
    await tabTo(page, welcome(page).getByRole("button", { name: "Put this away" }));
    await page.keyboard.press("Enter");
    await welcome(page).waitFor({ state: "detached" });
    await isOnMain(page);
    await until(() => session.server.asked.get("put-away") === 1, "the server told");
    const other = await session.another();
    await session.open("home", TEAMS.ours, other);
    await other.getByRole("region", { name: "Roadmap" }).waitFor();
    assert.equal(await welcome(other).count(), 0);
    // Another team is another board.
    await session.open("home", TEAMS.large, other);
    await welcome(other).waitFor();
  });

  each("the one thing it offers leads there, and it is not said again", async (session, page) => {
    await session.open("home");
    const there = welcome(page).getByRole("link");
    const mine = /yours$/.test(await there.innerText());
    await there.click();
    await until(() => new URL(page.url()).search.includes(mine ? "assignee=" : "list="), "what it said");
    await page.goBack();
    await page.getByRole("region", { name: "Roadmap" }).waitFor();
    assert.equal(await welcome(page).count(), 0);
  });

  for (const [who, alone, says] of [["whoever comes to an empty board", false, /Nothing is on it yet/], ["the first one in a team", true, /You are the first one here/]] as const) {
    each(`${who} begins with one thing that has to be done, and what they wrote goes on with them`, async (session, page) => {
      empty(session, alone);
      await session.open("home");
      await page.getByText(says).waitFor();
      assert.doesNotMatch(await page.locator("main").innerText(), /project|roadmap/i);
      await page.getByLabel("What has to be done?").fill("Paint the gate");
      await page.keyboard.press("Enter");
      assert.equal(await dialog(page).getByLabel("Title").inputValue(), "Paint the gate");
      await page.keyboard.press("ControlOrMeta+Enter");
      await until(() => [...session.board().held.values()].some(({ whole }) => whole.title === "Paint the gate"), "it on the board");
      await page.keyboard.press("Escape");
      await page.getByRole("region", { name: "Roadmap" }).waitFor();
      assert.equal(await welcome(page).count(), 0, "they have been welcomed");
      assert.equal(await page.getByLabel("What has to be done?").count(), 0);
    });
  }

  each("whoever was welcomed to an empty board is not welcomed again when a colleague begins", async (session, page) => {
    empty(session);
    await session.open("home");
    await page.getByLabel("What has to be done?").waitFor();
    await until(() => session.server.asked.get("put-away") === 1, "the server told");
    elsewhere(session.board(), { do: "add", title: "Paint the gate", list: "todo" });
    await page.getByRole("region", { name: "Roadmap" }).waitFor();
    assert.equal(await welcome(page).count(), 0);
  });

  each("what only the owner can say is asked on an empty board too", async (session, page) => {
    empty(session, false, session.server.boards.get(TEAMS.large)!);
    await session.open("home", TEAMS.large);
    await page.getByLabel("What has to be done?").waitFor();
    await page.getByRole("button", { name: "Answer them" }).waitFor();
  });

  each("an empty board says where the first card goes, and an empty list what belongs in it", async (session, page) => {
    empty(session);
    await session.open("board");
    await page.getByText("The first card goes here").waitFor();
    assert.equal(await page.getByText(/^Nothing is in /).count(), 0);
    await page.getByRole("button", { name: "Add the first one" }).click();
    await page.keyboard.type("Paint the gate");
    await page.keyboard.press("ControlOrMeta+Enter");
    await page.keyboard.press("Escape");
    await page.getByText("The first card goes here").waitFor({ state: "detached" });
    await column(page, "doing").getByText("Drag a card here").waitFor();
  });

  each("a list that holds work is not said to be empty, whatever the page leaves out of it", async (session, page) => {
    await session.open("board?state=ended");
    await column(page, "todo").waitFor();
    assert.equal(await page.getByText(/^Nothing is in /).count(), 0);
  });

  each("a list whose work is all done says what belongs in it, and the one for finished work does not", async (session, page) => {
    const board = session.board();
    for (const { whole } of board.held.values()) if (!whole.kind && ["doing", "done"].includes(whole.list)) elsewhere(board, { do: "state", id: whole.id, is: "done" });
    await session.open("board");
    await column(page, "doing").getByText(/^Nothing is in Doing now/).waitFor();
    assert.equal(await column(page, "done").getByText(/^Nothing is in /).count(), 0);
  });

  each("the keys beside a command are words, and no boxes", async (session, page) => {
    await session.open("board");
    await page.keyboard.press("ControlOrMeta+k");
    const key = dialog(page).locator(".options .hint").first();
    await key.waitFor();
    assert.deepEqual(await key.evaluate((key) => { const { padding, boxShadow, display } = getComputedStyle(key); return [padding, boxShadow, display === "flex"]; }), ["0px", "none", false]);
  });

  each("what is told lies beside a quicker way, and not over it", async (session, page) => {
    await session.open("board");
    for (let nth = 0; nth < 3; nth++) {
      await page.locator("#main a[data-id]").nth(nth).click();
      await panel(page).waitFor();
      await page.keyboard.press("Escape");
      await panel(page).waitFor({ state: "detached" });
    }
    await hint(page).waitFor();
    await page.getByRole("button", { name: /^New work item/ }).click();
    await page.keyboard.type("Paint the gate");
    await page.keyboard.press("ControlOrMeta+Enter");
    await page.keyboard.press("Escape");
    await page.getByRole("status").getByText(/^Added /).waitFor();
    await hint(page).getByRole("button", { name: "Got it" }).click();
    await hint(page).waitFor({ state: "detached" });
  });

  each("the command menu is told of at the third page reached by hand, and never beside the welcome", async (session, page) => {
    await session.open("home");
    const side = page.getByRole("navigation", { name: "The board" });
    for (const name of ["Board", "Roadmap", "Home"]) await side.getByRole("link", { name, exact: true }).click();
    await welcome(page).waitFor();
    await noHint(page, "one thing at a time");
    await welcome(page).getByRole("button", { name: "Put this away" }).click();
    await hint(page).getByText(/There is a quicker way/).waitFor();
    // It stands when the page is loaded anew, until it is put away or the day is over.
    await session.open("board");
    await hint(page).waitFor();
    assert.ok(await page.evaluate(() => innerHeight - document.querySelector("main")!.getBoundingClientRect().bottom < 12), "the page to the foot of the window");
    await hint(page).getByRole("button", { name: "Got it" }).click();
    await hint(page).waitFor({ state: "detached" });
    await isOnMain(page);
    await until(() => session.server.asked.get("put-away") === 2, "the server told");
    // One a day.
    for (let nth = 0; nth < 4; nth++) {
      await page.locator("#main a[data-id]").nth(nth).click();
      await panel(page).waitFor();
      await page.keyboard.press("Escape");
      await panel(page).waitFor({ state: "detached" });
    }
    await noHint(page);
  });

  each("the keys are told of at the third card opened with the pointer, and not to whoever uses them", async (session, page) => {
    await session.open("board");
    const open = async (times: number) => {
      for (let nth = 0; nth < times; nth++) {
        await page.locator("#main a[data-id]").nth(nth).click();
        await panel(page).waitFor();
        await page.keyboard.press("Escape");
        await panel(page).waitFor({ state: "detached" });
      }
    };
    await open(2);
    await noHint(page);
    await page.locator("#main a[data-id]").nth(2).click();
    await panel(page).waitFor();
    await noHint(page, "not over what they opened");
    await page.keyboard.press("Escape");
    await hint(page).getByText(/Point at a card and press a key/).waitFor();
    // It is heard once, and not again whenever a work item is closed.
    const heard = () => page.locator(".hints").getAttribute("aria-live");
    assert.equal(await heard(), "polite");
    await page.locator("#main a[data-id]").nth(3).click();
    await panel(page).waitFor();
    await page.keyboard.press("Escape");
    await hint(page).waitFor();
    assert.equal(await heard(), "off");
    await page.locator("#main a[data-id]").first().focus();
    await page.keyboard.press("i");
    await hint(page).waitFor({ state: "detached" });
    await until(() => session.server.asked.get("put-away") === 1, "the server told");
  });

  each("a star is told of beside a filter that somebody comes back to, and pressing it is enough", async (session, page) => {
    const tag = session.some(({ tags }) => tags.length > 0).tags[0]!;
    for (let nth = 0; nth < 3; nth++) {
      await session.open("board");
      await session.open(`board?tag=${encodeURIComponent(tag)}`);
      await until(() => page.evaluate((nth) => Object.values(JSON.parse(localStorage.getItem(Object.keys(localStorage).find((key) => key.startsWith("brigade-once "))!) ?? "{}").times ?? {})[0] === nth, nth + 1), "it counted");
    }
    await hint(page).getByText(/You come to this filter often/).waitFor();
    await hint(page).getByRole("button", { name: "Star it" }).click();
    await hint(page).waitFor({ state: "detached" });
    await isOnMain(page);
    await session.open(`board?tag=${encodeURIComponent(tag)}`);
    await page.getByRole("button", { name: /^Star / }).and(page.locator('[aria-pressed="true"]')).waitFor();
  });

  each("the three are found again with the keys", async (session, page) => {
    session.server.switches.isFirst = false;
    await session.open("board");
    await page.keyboard.press("?");
    assert.equal(await dialog(page).getByRole("list", { name: "What makes it quick" }).getByRole("listitem").count(), 3);
  });

  // Firefox makes no phone of a window: it knows of no finger there.
  if (browser !== "firefox") {
    each("a phone is told of no keys and of no dragging", async (session, page) => {
      await session.open("board");
      await page.evaluate(() => {
        const key = "brigade-once a1";
        const day = new Date().toLocaleDateString("sv");
        localStorage.setItem(key, JSON.stringify({ times: { menu: 3, keys: 3 }, said: { menu: { what: "menu", day }, keys: { what: "keys", day } } }));
      });
      const doing = session.board();
      for (const { whole } of doing.held.values()) if (whole.list === "doing") whole.list = "todo";
      await session.open("board?as=board");
      await page.getByText("Open a card to move it here").filter({ visible: true }).first().waitFor();
      assert.equal(await page.getByText("Drag a card here").filter({ visible: true }).count(), 0);
      await noHint(page);
      await session.open("home");
      await welcome(page).waitFor();
      assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), "nothing past the side");
    }, PHONE);
  }
}
