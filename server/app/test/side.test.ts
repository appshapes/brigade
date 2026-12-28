// The side bar hidden and brought back on a wide screen, and the drawer that it is then as it is on a phone (work item 633).

import assert from "node:assert/strict";
import { describe, test } from "node:test";
import type { Page } from "playwright-core";
import { BROWSERS, card, dialog, panel, until } from "./browser.ts";
import { on } from "./chromium.ts";
import { withEachLetters } from "./letters.ts";

const bar = (page: Page) => page.locator(".side");
const brings = (page: Page) => page.getByRole("button", { name: "Where to go" });
const hides = (page: Page) => page.getByRole("button", { name: "Hide the side bar" });
const keeps = (page: Page) => page.getByRole("button", { name: "Keep the side bar open" });
/** Where the focus is, by the name of what has it. */
const at = (page: Page) => page.evaluate(() => {
  const one = document.activeElement!;
  return one.getAttribute("aria-label") ?? (one.id || one.textContent);
});
const isAt = (page: Page, name: string) => until(async () => (await at(page)) === name, `the focus at ${name}`);
const away = (page: Page) => bar(page).waitFor({ state: "hidden" });
const left = async (page: Page) => (await page.locator("main").boundingBox())!.x;
/** It is beside the page, and not over it. */
const isBeside = async (page: Page) => {
  // One that was on its way over the page comes to its end.
  await until(() => page.evaluate(() => {
    const [bar, main] = [".side", "main"].map((one) => document.querySelector(one)!.getBoundingClientRect());
    return getComputedStyle(document.querySelector(".side")!).visibility === "visible" && bar!.left === 0 && main!.left >= bar!.right;
  }), "it beside the page");
  assert.equal(await page.locator(".behind").count(), 0);
};
const hidden = async (path = "board") => {
  const page = await on.open(path);
  await hides(page).click();
  await away(page);
  return page;
};

describe("on a wide screen", () => {
  withEachLetters(test, "a button hides it, and the page has the whole width", async () => {
    const page = await on.open();
    await isBeside(page);
    assert.equal(await brings(page).isVisible(), false);
    const before = (await page.locator("main").boundingBox())!.width;
    await hides(page).click();
    await away(page);
    const { x, width } = (await page.locator("main").boundingBox())!;
    assert.deepEqual([x, width], [8, 1440 - 16], `it was ${before}`);
    await isAt(page, "Where to go");
    // The columns take what there is now.
    const lists = page.locator(".as-columns");
    assert.ok(await lists.evaluate((lists) => lists.scrollWidth <= lists.clientWidth), "the lists fit");
  });

  withEachLetters(test, "a key hides it and brings it back for good, and the focus stays where it is", async () => {
    const page = await on.open();
    const one = on.some(({ list }) => list === "todo");
    await card(page, one.id).focus();
    await page.keyboard.press("b");
    await away(page);
    assert.equal(await page.evaluate(() => (document.activeElement as HTMLElement).dataset.id), one.id);
    await page.keyboard.press("b");
    await isBeside(page);
    assert.equal(await page.evaluate(() => (document.activeElement as HTMLElement).dataset.id), one.id);
    // Unless it is in what goes.
    await bar(page).getByRole("link", { name: "Roadmap" }).focus();
    await page.keyboard.press("b");
    await isAt(page, "Where to go");
    await page.keyboard.press("b");
    await isAt(page, "Hide the side bar");
    await isBeside(page);
  });

  test("the key held down is one press, where somebody writes it is a letter, and after G it goes to the board", async () => {
    const page = await on.open("home");
    await page.keyboard.down("b");
    for (let nth = 0; nth < 3; nth++) await page.keyboard.down("b");
    await page.keyboard.up("b");
    await away(page);
    await page.keyboard.press("g");
    await page.keyboard.press("b");
    await page.waitForURL(/\/board$/);
    await away(page);
    await page.keyboard.press("c");
    await dialog(page).waitFor();
    await page.keyboard.type("bb");
    await until(() => page.evaluate(() => (document.activeElement as HTMLInputElement).value === "bb"), "the letters");
    await away(page);
  });

  withEachLetters(test, "hidden it is brought over the page, and a place, a press beside it and Escape put it away again", async () => {
    const page = await hidden();
    const out = async () => {
      await brings(page).click();
      await bar(page).waitFor();
      await until(async () => (await bar(page).boundingBox())!.x === 0, "all of it");
      assert.equal(await left(page), 8, "the page stays as wide as it was");
      await until(() => page.evaluate(() => !!document.activeElement!.closest(".side")), "the focus in it");
    };
    await out();
    await page.keyboard.press("Escape");
    await away(page);
    await isAt(page, "Where to go");
    await out();
    await page.mouse.click(900, 500);
    await away(page);
    await isAt(page, "Where to go");
    assert.equal(await panel(page).count(), 0, "nothing behind it was pressed");
    await out();
    await bar(page).getByRole("link", { name: "Roadmap" }).click();
    await page.waitForURL(/\/roadmap$/);
    await away(page);
    await isAt(page, "main");
    // The page that is open already is a place too.
    await out();
    await bar(page).getByRole("link", { name: "Roadmap" }).click();
    await away(page);
    await isAt(page, "main");
    // So does a key that goes somewhere.
    await out();
    await page.keyboard.press("g");
    await page.keyboard.press("h");
    await page.waitForURL(/\/home$/);
    await away(page);
    await isAt(page, "main");
  });

  test("Escape closes it first, wherever the focus is, and a dialog over it before that", async () => {
    const one = on.some(({ list }) => list === "todo");
    const page = await hidden(`board/${one.id}`);
    await panel(page).waitFor();
    await brings(page).click();
    await bar(page).waitFor();
    // Beside its rows there is nothing that takes the focus.
    await bar(page).click({ position: { x: 100, y: 700 } });
    await page.keyboard.press("Escape");
    await away(page);
    assert.equal(await panel(page).count(), 1, "the work item is still open");
    await brings(page).click();
    await bar(page).locator(".account").click();
    await dialog(page).waitFor();
    await page.keyboard.press("Escape");
    await dialog(page).waitFor({ state: "detached" });
    assert.equal(await bar(page).isVisible(), true);
    await page.keyboard.press("Escape");
    await away(page);
  });

  withEachLetters(test, "nobody goes on behind it: it goes away when the focus leaves it", async () => {
    const page = await hidden();
    await brings(page).click();
    await bar(page).locator(".account").focus();
    await page.keyboard.press("Tab");
    await away(page);
    // Beside its rows there is nothing that takes the focus, and in Safari the next Tab goes to a card.
    await brings(page).click();
    await until(async () => (await bar(page).boundingBox())!.x === 0, "all of it");
    await bar(page).click({ position: { x: 100, y: 700 } });
    for (let nth = 0; nth < 3 && (await page.evaluate(() => document.activeElement === document.body || !!document.activeElement!.closest(".side"))); nth++) await page.keyboard.press("Tab");
    await away(page);
    assert.equal(await page.evaluate(() => !document.activeElement!.closest(".side")), true);
  });

  for (const reducedMotion of ["no-preference", "reduce"] as const) {
    withEachLetters(test, `a command that hides it or brings it back loses no focus, with movement: ${reducedMotion}`, async () => {
      await on.page.emulateMedia({ reducedMotion });
      const page = await on.open();
      const asks = async (words: string) => {
        await page.keyboard.press("ControlOrMeta+k");
        await dialog(page).getByRole("combobox").fill(words);
        await page.keyboard.press("Enter");
      };
      await bar(page).getByRole("link", { name: "Roadmap" }).focus();
      await asks("hide the side bar");
      await away(page);
      await isAt(page, "Where to go");
      await asks("show the side bar");
      await isBeside(page);
      await isAt(page, "Hide the side bar");
      // By the key as well.
      await page.keyboard.press("b");
      await away(page);
      await isAt(page, "Where to go");
    });
  }

  test("Escape held down closes it and nothing behind it", async () => {
    const page = await hidden(`board/${on.some(({ list }) => list === "todo").id}`);
    await brings(page).click();
    await bar(page).waitFor();
    for (let nth = 0; nth < 4; nth++) await page.keyboard.down("Escape");
    await page.keyboard.up("Escape");
    await away(page);
    await panel(page).waitFor();
    await page.keyboard.press("Escape");
    await panel(page).waitFor({ state: "detached" });
  });

  withEachLetters(test, "Escape lets go of a star that is held, and leaves the side bar out", async () => {
    const page = await on.open(`board/${on.some(({ list }) => list === "todo").id}`);
    await page.getByRole("button", { name: /^Star / }).click();
    const star = page.locator(".stars li");
    await star.waitFor();
    await page.keyboard.press("b");
    await away(page);
    await brings(page).click();
    await until(async () => (await bar(page).boundingBox())!.x === 0, "all of it");
    const { x, y } = (await star.boundingBox())!;
    await page.mouse.move(x + 60, y + 10);
    await page.mouse.down();
    await page.mouse.move(x + 60, y + 40);
    await page.locator(".stars .dragged").waitFor();
    await page.keyboard.press("Escape");
    await page.locator(".stars .dragged").waitFor({ state: "detached" });
    await page.mouse.up();
    assert.equal(await page.locator(".side.out").count(), 1);
    await page.keyboard.press("Escape");
    await away(page);
  });

  withEachLetters(test, "brought over it stays for good by the same button and the same key", async () => {
    const page = await hidden();
    await brings(page).click();
    await keeps(page).click();
    await isBeside(page);
    await isAt(page, "Hide the side bar");
    await page.keyboard.press("Enter");
    await away(page);
    await isAt(page, "Where to go");
    await brings(page).click();
    await bar(page).waitFor();
    await page.keyboard.press("b");
    await isBeside(page);
    assert.equal(await page.evaluate(() => !!document.activeElement!.closest(".side")), true);
    // Hidden once more it does not come by itself.
    await page.keyboard.press("b");
    await away(page);
    assert.equal(await page.locator(".behind").count(), 0);
  });

  withEachLetters(test, "the choice is kept, and a page that loads with it hidden never shows it", async () => {
    let page = await hidden();
    // Looked at in every frame, from the outline that stands there before the board does.
    await on.context.addInitScript(() => {
      const seen: string[] = ((window as unknown as { seen: string[] }).seen = []);
      const look = () => {
        const side = document.querySelector(".side");
        if (side) seen.push(getComputedStyle(side).visibility === "hidden" ? "hidden" : "shown");
        requestAnimationFrame(look);
      };
      requestAnimationFrame(look);
    });
    await page.route("**/app/api/board*", async (route) => {
      await new Promise((then) => setTimeout(then, 300));
      await route.continue();
    });
    const seen = async () => [...new Set(await page.evaluate(() => (window as unknown as { seen: string[] }).seen))];
    await on.open("board");
    await page.locator("#main [data-id]").first().waitFor();
    assert.deepEqual(await seen(), ["hidden"]);
    // In another tab of this browser too, and when it was brought back that is kept as well.
    page = await on.context.newPage();
    await on.open("roadmap", undefined, page);
    assert.deepEqual(await seen(), ["hidden"]);
    await page.keyboard.press("b");
    await isBeside(page);
    await on.open("home", undefined, page);
    await isBeside(page);
  });

  test("it is among the commands and in the list of keys, by what it does now", async () => {
    const page = await on.open();
    await page.keyboard.press("ControlOrMeta+k");
    await dialog(page).getByRole("combobox").fill("side bar");
    await dialog(page).getByRole("option", { name: "Hide the side bar" }).click();
    await away(page);
    await page.keyboard.press("?");
    const row = dialog(page).locator("dl > div").filter({ hasText: "Show the side bar" });
    assert.equal(await row.locator("kbd").textContent(), "B");
    // What it says of the stars leads to where they are now.
    await dialog(page).getByText("it stands in the side bar, which “Where to go” brings.").waitFor();
  });
});

withEachLetters(test, "in a narrow window nothing of it is there, and one that is made wide again shows what was chosen", async () => {
  const page = await on.open();
  await page.setViewportSize({ width: 760, height: 780 });
  await away(page);
  await page.keyboard.press("b");
  await page.keyboard.press("ControlOrMeta+k");
  await dialog(page).getByRole("combobox").fill("side bar");
  await dialog(page).getByText("Nothing has these words.").waitFor();
  await page.keyboard.press("Escape");
  await dialog(page).waitFor({ state: "detached" });
  await brings(page).click();
  await bar(page).waitFor();
  assert.equal(await hides(page).count() + (await keeps(page).count()), 0);
  // The key did nothing, and one that was out is over nothing there.
  await page.setViewportSize({ width: 761, height: 780 });
  await isBeside(page);
  await hides(page).click();
  await away(page);
  await page.setViewportSize({ width: 760, height: 780 });
  await until(async () => (await left(page)) === 0, "a phone's page");
  await away(page);
  await page.setViewportSize({ width: 1440, height: 900 });
  await until(async () => (await left(page)) === 8, "a wide one");
  await away(page);
});

test("a window that gets narrow takes no focus with the button that it has no room for", async () => {
  const page = await on.open();
  const wide = () => page.setViewportSize({ width: 1440, height: 900 });
  await hides(page).focus();
  await page.setViewportSize({ width: 700, height: 780 });
  await isAt(page, "Where to go");
  await wide();
  await isAt(page, "Hide the side bar");
  await page.keyboard.press("b");
  await away(page);
  await brings(page).click();
  await keeps(page).focus();
  await page.setViewportSize({ width: 700, height: 780 });
  await until(() => page.evaluate(() => document.activeElement!.matches(".side.out .team")), "the first thing in it");
});

// Only Chromium prints for a test.
withEachLetters(BROWSERS[0] === "chromium" ? test : test.skip, "a page that is printed on narrow paper is as it was after it", async () => {
  const page = await on.open();
  await bar(page).getByRole("link", { name: "Roadmap" }).focus();
  await page.pdf({ format: "A5" });
  await isBeside(page);
  assert.equal(await page.evaluate(() => document.activeElement!.textContent), "Roadmap");
});

withEachLetters(test, "a window that got narrow while its page was printed is narrow after it", async () => {
  const page = await on.open();
  await page.emulateMedia({ media: "print" });
  // Playwright's own, which does not wait for the side bar: it goes only when the paper is gone.
  await Object.getPrototypeOf(page).setViewportSize.call(page, { width: 500, height: 780 });
  await page.emulateMedia({ media: "screen" });
  await brings(page).waitFor();
  await away(page);
  assert.equal(await left(page), 0);
});
