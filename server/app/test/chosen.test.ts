// Several work items chosen on the board, with the mouse, by key and by finger, and what is done to all of them.

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { after, afterEach, before, beforeEach, describe, test } from "node:test";
import type { Browser, Locator, Page } from "playwright-core";
import { requirement, withProjects } from "../standin/made.ts";
import { elsewhere, TEAMS } from "../standin/server.ts";
import { hasEnded } from "../src/core/view.ts";
import { BROWSERS, card, column, dialog, hold, KINDS, panel, Session, tabTo, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";

const SHOTS = process.env.SHOTS;

let browser: Browser;
let on: Session;
let axe: string;
before(async () => {
  browser = await KINDS[BROWSERS[0]!].launch();
  axe = await readFile(createRequire(import.meta.url).resolve("axe-core/axe.min.js"), "utf8");
});
after(() => browser.close());
beforeEach(async () => void (on = await Session.start({ browser })));
afterEach(() => on.end());

const mod = process.platform === "darwin" ? "Meta" : "Control";
const box = (page: Page, id: string): Locator => page.locator(`#main .pick[data-row="${id}"]`);
const bar = (page: Page): Locator => page.locator(".several");
const told = (page: Page): Locator => page.locator(".told [role=status]");
/** The cards of a list from the top, as the page has them. */
const idsIn = (page: Page, list: string): Promise<string[]> => column(page, list).locator("[data-id]").evaluateAll((cards) => cards.map((card) => (card as HTMLElement).dataset.id!));
const chosen = async (page: Page, count: number): Promise<void> => {
  await until(async () => (count === 0 ? (await bar(page).count()) === 0 : (await bar(page).count()) === 1 && (await bar(page).locator("b").textContent()) === `${count} chosen`), `${count} chosen`);
};
const ticked = (page: Page): Promise<string[]> => page.locator("#main .pick[data-row]:checked").evaluateAll((all) => all.map((one) => (one as HTMLElement).dataset.row!));
const opacity = (one: Locator): Promise<string> => one.evaluate((element) => getComputedStyle(element).opacity);
const number = (id: string): number => on.there(id).number;

describe("choosing", () => {
  withEachLetters(test, "no box is seen at rest, one is under the pointer, and nothing moves when it is", async () => {
    const page = await on.open();
    const [id, other] = await idsIn(page, "todo") as [string, string];
    await page.mouse.move(5, 5);
    const where = () => page.locator("#main [data-id], #main .number, #main .who").evaluateAll((all) => all.map((one) => JSON.stringify(one.getBoundingClientRect())).join());
    const before = await where();
    assert.equal(await opacity(box(page, id)), "0");
    await card(page, id).hover();
    assert.equal(await opacity(box(page, id)), "1");
    assert.equal(await opacity(box(page, other)), "0");
    assert.equal(await where(), before);
    await box(page, id).click();
    await chosen(page, 1);
    assert.equal(await opacity(box(page, other)), "1", "once one is chosen all are seen");
    assert.equal(await where(), before);
    assert.equal(await panel(page).count(), 0, "a press on the box opens nothing");
    await card(page, other).click();
    await panel(page).waitFor();
    await chosen(page, 1);
  });

  for (const as of ["columns", "rows"] as const) {
    test(`one, a run and all of a list by pointer, in ${as}`, async () => {
      const page = await on.open(as === "rows" ? "board?as=list" : "board");
      const items = on.board().lists.find(({ key }) => key === "todo")!;
      const ids = await page.locator("#main [data-id]").evaluateAll((cards) => cards.slice(0, 8).map((card) => (card as HTMLElement).dataset.id!));
      const list = on.there(ids[0]!).list;
      const same = ids.filter((id) => on.there(id).list === list);
      assert.ok(same.length >= 5 && items);
      await card(page, same[0]!).hover();
      await box(page, same[0]!).click();
      await card(page, same[3]!).click({ modifiers: ["Shift"] });
      await chosen(page, 4);
      assert.deepEqual(await ticked(page), same.slice(0, 4));
      assert.equal(await panel(page).count(), 0, "a click with Shift opens nothing");
      await box(page, same[1]!).click({ modifiers: ["Shift"] });
      await chosen(page, 2);
      const name = on.board().lists.find(({ key }) => key === list)!.name;
      const all = page.getByRole("checkbox", { name: new RegExp(`^Choose all \\d+ in ${name}$`) });
      const count = Number((await all.getAttribute("aria-label"))!.match(/\d+/)![0]);
      assert.ok(count > (await ticked(page)).length);
      assert.equal(await all.evaluate((one: HTMLInputElement) => one.indeterminate), true);
      await all.click();
      await chosen(page, count);
      assert.deepEqual(await all.evaluate((one: HTMLInputElement) => [one.checked, one.indeterminate]), [true, false]);
      await all.click();
      await chosen(page, 0);
    });
  }

  test("a run in another list begins there and lets go of nothing", async () => {
    const page = await on.open();
    const [a, b] = [await idsIn(page, "todo"), await idsIn(page, "doing")];
    await card(page, a[0]!).hover();
    await box(page, a[0]!).click();
    await card(page, b[1]!).click({ modifiers: ["Shift"] });
    await chosen(page, 2);
    await card(page, b[3]!).click({ modifiers: ["Shift"] });
    await chosen(page, 4);
  });

  test("by key alone: one, a run, all of the list, and Escape lets go before it hides what is open", async () => {
    const page = await on.open();
    const ids = await idsIn(page, "todo");
    await card(page, ids[1]!).focus();
    await page.keyboard.press("Space");
    await chosen(page, 1);
    assert.equal(await page.locator(".board > [role=status]").textContent(), "1 chosen");
    await page.keyboard.press("Shift+ArrowDown");
    await page.keyboard.press("Shift+ArrowDown");
    await chosen(page, 3);
    await page.keyboard.press("Shift+ArrowUp");
    await chosen(page, 2);
    await until(() => card(page, ids[2]!).evaluate((one) => one === document.activeElement), "the focus goes with the run");
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("Space");
    await chosen(page, 3);
    assert.deepEqual((await ticked(page)).sort(), [ids[1]!, ids[2]!, ids[4]!].sort());
    await page.keyboard.press("Space");
    await chosen(page, 2);
    await page.keyboard.press(`${mod}+a`);
    const count = Number(await column(page, "todo").locator("h2 .quiet").textContent());
    await chosen(page, count);
    await page.keyboard.press("Enter");
    await panel(page).waitFor();
    await chosen(page, count);
    await page.keyboard.press("Escape");
    await chosen(page, 0);
    assert.equal(await panel(page).count(), 1);
    await page.keyboard.press("Escape");
    await until(async () => (await panel(page).count()) === 0, "what is open hidden");
  });

  test("all of a list is what the filters leave of it, and what they take away is let go", async () => {
    const tag = on.some(({ list, tags }) => list === "todo" && tags.length > 0).tags[0]!;
    const page = await on.open();
    await card(page, (await idsIn(page, "todo"))[0]!).focus();
    await page.keyboard.press(`${mod}+a`);
    const whole = Number(await column(page, "todo").locator("h2 .quiet").textContent());
    await chosen(page, whole);
    await page.evaluate((tag) => (history.pushState({}, "", `?tag=${tag}`), dispatchEvent(new PopStateEvent("popstate"))), tag);
    await until(async () => Number(await column(page, "todo").locator("h2 .quiet").textContent()) < whole, "the filter");
    const left = Number(await column(page, "todo").locator("h2 .quiet").textContent());
    await chosen(page, left);
    await page.goBack();
    await until(async () => Number(await column(page, "todo").locator("h2 .quiet").textContent()) === whole, "the filter is off");
    await chosen(page, left);
  });

  test("one that somebody else closes or adds meanwhile is let go, or is not chosen", async () => {
    const page = await on.open();
    const ids = await idsIn(page, "todo");
    await card(page, ids[0]!).focus();
    await page.keyboard.press(`${mod}+a`);
    const whole = Number(await column(page, "todo").locator("h2 .quiet").textContent());
    await chosen(page, whole);
    elsewhere(on.board(), { do: "state", id: ids[1]!, is: "done" });
    await chosen(page, whole - 1);
    elsewhere(on.board(), { do: "add", title: "One that came later", list: "todo" });
    await column(page, "todo").locator("h2 .quiet", { hasText: new RegExp(`^${whole}$`) }).waitFor();
    await chosen(page, whole - 1);
    elsewhere(on.board(), { do: "state", id: ids[1]!, is: "open" });
    await column(page, "todo").locator("h2 .quiet", { hasText: new RegExp(`^${whole + 1}$`) }).waitFor();
    await chosen(page, whole - 1);
  });

  test("a narrow window has no box and no bar, and lets go", async () => {
    const page = await on.open();
    const [id] = await idsIn(page, "todo") as [string];
    await card(page, id).focus();
    await page.keyboard.press("Space");
    await chosen(page, 1);
    await page.setViewportSize({ width: 760, height: 900 });
    await chosen(page, 0);
    assert.equal(await page.locator(".pick").count(), 0);
    await card(page, id).focus();
    await page.keyboard.press("Space");
    await page.keyboard.press(`${mod}+a`);
    await page.setViewportSize({ width: 1440, height: 900 });
    await box(page, id).waitFor({ state: "attached" });
    await chosen(page, 0);
  });

  test("another page lets go", async () => {
    const page = await on.open();
    await card(page, (await idsIn(page, "todo"))[0]!).focus();
    await page.keyboard.press("Space");
    await chosen(page, 1);
    await page.keyboard.press("g");
    await page.keyboard.press("r");
    await page.locator(".roadmap").first().waitFor();
    await page.goBack();
    await column(page, "todo").waitFor();
    await chosen(page, 0);
  });

  // Firefox makes no phone of a window: it knows of no finger there.
  if (BROWSERS[0] !== "firefox") {
    withEachLetters(test, "a finger has every box at rest, with more room to press it that does not reach the face", async () => {
      const page = await on.another({ viewport: { width: 1180, height: 820 }, hasTouch: true, isMobile: true });
      await on.open("board", TEAMS.ours, page);
      const [id] = await idsIn(page, "todo") as [string];
      assert.equal(await opacity(box(page, id)), "1");
      const [area, face] = [(await box(page, id).boundingBox())!, (await card(page, id).locator(".who").boundingBox())!];
      assert.ok(area.width >= 36 && area.height >= 36 && area.x + area.width <= face.x);
      await box(page, id).tap();
      await chosen(page, 1);
      await box(page, id).tap();
      await chosen(page, 0);
      const all = page.getByRole("checkbox", { name: /^Choose all \d+ in Todo$/ });
      assert.equal(await opacity(all), "1");
      const count = Number((await all.getAttribute("aria-label"))!.match(/\d+/)![0]);
      await all.tap();
      await chosen(page, count);
      await box(page, id).tap();
      await chosen(page, count - 1);
    });
  }
});

describe("what is done to all that are chosen", () => {
  const three = async (page: Page): Promise<string[]> => {
    const ids = (await idsIn(page, "todo")).slice(0, 3);
    await card(page, ids[0]!).focus();
    await page.keyboard.press("Space");
    await page.keyboard.press("Shift+ArrowDown");
    await page.keyboard.press("Shift+ArrowDown");
    await chosen(page, 3);
    return ids;
  };

  test("close, by the picker that says how many, with one message and one undo", async () => {
    const page = await on.open();
    const ids = await three(page);
    await bar(page).getByRole("button", { name: "Close" }).click();
    await page.getByRole("dialog", { name: "Close 3 work items" }).waitFor();
    assert.equal(await dialog(page).locator(".about-it").textContent(), "Close 3 work items");
    assert.equal(await dialog(page).getByRole("option", { name: /Open again/ }).count(), 0);
    await dialog(page).getByRole("option", { name: /^Done/ }).click();
    await told(page).getByText("3 work items closed as done.").waitFor();
    await chosen(page, 0);
    await until(() => ids.every((id) => on.there(id).state === "done"), "closed at the server");
    assert.equal(await told(page).locator("> div").count(), 1);
    await until(() => page.evaluate(() => !!document.activeElement?.matches("[data-id]")), "the focus is on a card");
    await page.mouse.move(5, 5);
    await until(() => page.locator("#main .pick").evaluateAll((all) => all.every((one) => getComputedStyle(one).opacity === "0")), "no box is seen at rest");
    await told(page).getByRole("button", { name: /^Undo/ }).click();
    await told(page).getByText("3 put back.").waitFor();
    await until(() => ids.every((id) => on.there(id).state === "open"), "open at the server");
  });

  test("by key: x, s, a and p open their pickers, l the one that closes, and nothing is done without one", async () => {
    const page = await on.open();
    const ids = await three(page);
    for (const [key, name] of [["x", "Close 3 work items"], ["l", "Close 3 work items"], ["s", "Move 3 work items to a list"], ["a", "Assign 3 work items to somebody"], ["p", "Put 3 work items under a roadmap item"]] as const) {
      await page.keyboard.press(key);
      await page.getByRole("dialog", { name }).waitFor();
      await page.keyboard.press("Escape");
      await until(async () => (await dialog(page).count()) === 0, "it is closed");
      await chosen(page, 3);
    }
    const before = ids.map((id) => JSON.stringify(on.there(id)));
    for (const key of ["i", "t", "]", "[", "e", "m", "w", "d", "Alt+ArrowDown", "Shift+E"]) {
      await page.keyboard.press(key);
      await told(page).getByText("That is for one work item at a time.").waitFor();
      assert.equal(await dialog(page).count(), 0, key);
      await page.keyboard.press("z").catch(() => {});
      await told(page).getByText("That is for one work item at a time.").waitFor({ state: "detached" });
    }
    assert.deepEqual(ids.map((id) => JSON.stringify(on.there(id))), before);
    await page.keyboard.press("s");
    await page.getByRole("dialog", { name: "Move 3 work items to a list" }).waitFor();
    await page.keyboard.type("doing");
    await page.keyboard.press("Enter");
    await told(page).getByText("3 work items moved to Doing.").waitFor();
    await until(() => ids.every((id) => on.there(id).list === "doing"), "moved at the server");
    const places = ids.map((id) => on.there(id).place);
    assert.deepEqual(places, places.toSorted(), "in the order they had");
    assert.ok([...on.board().held.values()].every(({ whole }) => whole.kind || whole.list !== "doing" || ids.includes(whole.id) || whole.place < places[0]!), "at the end");
    await page.keyboard.press("z");
    await until(() => ids.every((id) => on.there(id).list === "todo"), "back at the server");
  });

  test("the keys and the buttons of the work item that is open are for that one alone", async () => {
    const page = await on.open();
    const ids = await three(page);
    const other = (await idsIn(page, "doing"))[0]!;
    await card(page, other).click();
    await panel(page).getByRole("button", { name: "Edit", exact: true }).focus();
    await page.keyboard.press("i");
    await until(() => on.there(other).assignee_id === on.board().people[0]!.id || !on.there(other).assignee_id, "assigned or taken off");
    await page.keyboard.press("x");
    await page.getByRole("dialog", { name: `Close ${number(other)}` }).waitFor();
    await page.keyboard.press("Escape");
    await chosen(page, 3);
    assert.ok(ids.every((id) => on.there(id).state === "open"));
  });

  withEachLetters(test, "while the open work item stands alone the keys are for it, and those that are chosen are there again when it is closed", async () => {
    const page = await on.open();
    for (const as of ["board", "list"]) {
      await page.goto(`${on.server.address}/app/${TEAMS.ours}/board?as=${as}`);
      await page.setViewportSize({ width: 900, height: 800 });
      const [a, b, open] = [...on.board().held.values()].map(({ whole }) => whole).filter((item) => item.list === "todo" && !item.kind && !hasEnded(item) && !item.urgent)
        .sort((a, b) => (a.place < b.place ? -1 : 1)).map(({ id }) => id) as [string, string, string];
      await card(page, a).focus();
      await page.keyboard.press("Space");
      await card(page, b).focus();
      await page.keyboard.press("Space");
      await chosen(page, 2);
      await card(page, open).click();
      await panel(page).locator("h1").waitFor();
      assert.equal(await bar(page).isVisible(), false, `${as}: the bar is out of sight with the list`);
      // Wherever the focus is: in the work item, or nowhere after a press on the bar at the top.
      for (const where of ["in it", "nowhere"]) {
        if (where === "nowhere") {
          // On the bar at the top, between the path and the star: nothing there takes a press.
          const top = (await page.locator("header.top").boundingBox())!;
          await page.mouse.click(top.x + 6, top.y + 4);
          assert.equal(await page.evaluate(() => document.activeElement?.closest(".beside, a, button")), null, "the focus is nowhere");
          assert.equal(await panel(page).count(), 1, "and the work item still open");
        }
        const urgent = !!on.there(open).urgent;
        await page.keyboard.press("u");
        await until(() => !!on.there(open).urgent !== urgent, `${as}, ${where}: the open one`);
        for (const [key, name] of [["x", "Close"], ["s", "Move"], ["a", "Assign"], ["p", "Put"], ["t", "tags"]] as const) {
          await page.keyboard.press(key);
          await page.getByRole("dialog", { name: new RegExp(`${name}.*${number(open)}`, "i") }).waitFor();
          await page.keyboard.press("Escape");
          await until(async () => (await page.locator("dialog[open]").count()) === 0, `${key} closed`);
        }
        for (const key of ["Space", "Shift+ArrowDown", "Shift+ArrowUp", `${mod}+a`]) await page.keyboard.press(key);
        await page.keyboard.press(`${mod}+k`);
        assert.equal(await dialog(page).getByText("The chosen", { exact: true }).count(), 0, `${as}, ${where}: nothing in the menu`);
        await page.keyboard.press("Escape");
        await until(async () => (await page.locator("dialog[open]").count()) === 0, "the menu closed");
        assert.ok([a, b].every((id) => !on.there(id).urgent && on.there(id).state === "open"), `${as}, ${where}: nothing was done to the two`);
      }
      await page.keyboard.press("Escape");
      await until(async () => (await panel(page).count()) === 0, `${as}: the first closes the work item`);
      await chosen(page, 2);
      assert.deepEqual((await ticked(page)).sort(), [a, b].sort(), as);
      await page.keyboard.press("Escape");
      await chosen(page, 0);
    }
    // A phone has nothing chosen, and its keys are for the open one as well.
    await page.setViewportSize({ width: 390, height: 800 });
    const [one] = await idsIn(page, "todo").catch(() => []) as [string | undefined];
    const id = one ?? (await page.locator("#main [data-id]").first().getAttribute("data-id"))!;
    await card(page, id).click();
    await panel(page).locator("h1").waitFor();
    const urgent = !!on.there(id).urgent;
    await page.keyboard.press("u");
    await until(() => !!on.there(id).urgent !== urgent, "at 390");
  });

  test("a card that is pointed at is meant no more once a key has opened it over the lists", async () => {
    const page = await on.open();
    await page.setViewportSize({ width: 900, height: 800 });
    const [pointed, next] = await idsIn(page, "todo") as [string, string];
    // The pointer rests on it from here on: what a key has done to it is still meant for it, as long as it is in sight.
    await card(page, pointed).hover();
    await page.keyboard.press("Enter");
    await panel(page).locator("h1").waitFor();
    assert.equal(await page.locator(".board").isVisible(), false);
    await page.keyboard.press("j");
    await until(() => page.url().includes(next), "the next one is open");
    await page.evaluate(() => (document.activeElement as HTMLElement).blur());
    await page.keyboard.press("Space");
    const [was, urgent] = [!!on.there(pointed).urgent, !!on.there(next).urgent];
    await page.keyboard.press("u");
    await until(() => !!on.there(next).urgent !== urgent, "the open one");
    assert.equal(!!on.there(pointed).urgent, was, "and not the one under the pointer");
    await page.keyboard.press("Escape");
    await until(async () => (await panel(page).count()) === 0, "closed");
    await chosen(page, 0);
  });

  test("what the server refuses is told of once and stays chosen", async () => {
    const page = await on.open();
    const ids = await three(page);
    const go = hold(on);
    await page.keyboard.press("x");
    await dialog(page).getByRole("option", { name: /^Done/ }).click();
    await told(page).getByText("3 work items closed as done.").waitFor();
    // Gone at the server, and this page has not heard of it.
    const held = on.board().held.get(ids[2]!)!;
    on.board().held.delete(ids[2]!);
    go();
    const refused = page.locator(".told .refused");
    await refused.getByText("1 of 3 was not closed as done.").waitFor();
    on.board().held.set(ids[2]!, held);
    assert.equal(await refused.count(), 1);
    await told(page).getByText("2 work items closed as done.").waitFor();
    await chosen(page, 1);
    assert.deepEqual(await ticked(page), [ids[2]]);
  });

  test("what is refused while a dialog is open is heard there with how many it was", async () => {
    const page = await on.open();
    const ids = await three(page);
    const go = hold(on);
    await page.keyboard.press("x");
    await dialog(page).getByRole("option", { name: /^Done/ }).click();
    await told(page).getByText("3 work items closed as done.").waitFor();
    const held = on.board().held.get(ids[2]!)!;
    on.board().held.delete(ids[2]!);
    await page.keyboard.press("c");
    await page.getByRole("dialog").waitFor();
    go();
    const heard = page.getByRole("dialog").getByRole("alert").filter({ hasText: "1 of 3 was not closed as done." });
    await heard.waitFor({ state: "attached" });
    on.board().held.set(ids[2]!, held);
    assert.doesNotMatch((await heard.textContent())!, /This was not done/);
  });

  for (const as of ["board", "board?as=list"]) {
    for (const way of ["one alone", "the key", "the bar by key", "the bar by pointer", "all of a list"]) {
      withEachLetters(test, `the focus goes with those that are moved, and is in sight there: ${way}, ${as}`, async () => {
        const page = await on.open(as);
        const there = () => page.evaluate(() => {
          const card = document.activeElement?.closest<HTMLElement>("[data-id]");
          if (!card) return "the focus is on no card";
          const [is, box] = [card, card.closest(".cards, .rows")!].map((one) => one.getBoundingClientRect()) as [DOMRect, DOMRect];
          return is.top >= box.top - 1 && is.bottom <= box.bottom + 1 ? card.dataset.id : `at ${is.top} to ${is.bottom}, and the list is at ${box.top} to ${box.bottom}`;
        });
        const [first, second] = [...on.board().held.values()].map(({ whole }) => whole).filter(({ kind, state, list }) => !kind && state === "open" && list === "todo").sort((a, b) => (a.place < b.place ? -1 : 1)).map(({ id }) => id) as [string, string];
        await card(page, first).focus();
        const isAlone = way === "one alone";
        if (!isAlone) {
          await page.keyboard.press(way === "all of a list" ? "ControlOrMeta+a" : "Space");
          if (way !== "all of a list") await page.keyboard.press("Shift+ArrowDown");
          await bar(page).waitFor();
        }
        const move = bar(page).getByRole("button", { name: "Move" });
        if (way === "the bar by pointer") await move.click();
        else if (way === "the bar by key") {
          await tabTo(page, move);
          await page.keyboard.press("Enter");
        } else await page.keyboard.press("s");
        await dialog(page).getByRole("combobox").fill("Doing");
        await page.keyboard.press("Enter");
        await chosen(page, 0);
        await until(() => (isAlone || on.there(second).list === "doing") && on.there(first).list === "doing", "moved at the server");
        let is: string | undefined;
        await until(async () => on.board().held.get((is = await there()) ?? "")?.whole.list === "doing", "the focus in sight on one that was moved").catch((error: Error) => {
          throw new Error(`${error.message}: ${is}`);
        });
        // The keys go on from there.
        await page.keyboard.press("ArrowUp");
        await until(async () => { const next = await there(); return next !== is && on.board().held.has(next ?? ""); }, "the one above it, in sight");
        await page.keyboard.press("ArrowDown");
        await until(async () => (await there()) === is, "and back");
        await page.keyboard.press("z");
        await until(() => on.there(is!).list === "todo", "put back at the server");
        await until(async () => (await there()) === is, "the focus in sight on it where it was").catch(async (error: Error) => {
          throw new Error(`${error.message}: ${await there()}`);
        });
      });
    }
  }

  test("Escape that is held down lets go of them, and does not go on to the open work item", async () => {
    const page = await on.open();
    const ids = await three(page);
    await card(page, ids[2]!).press("Enter");
    await page.locator(".beside").waitFor();
    await card(page, ids[2]!).focus();
    await page.keyboard.down("Escape");
    await page.keyboard.down("Escape");
    await page.keyboard.down("Escape");
    await page.keyboard.up("Escape");
    await chosen(page, 0);
    assert.equal(await page.locator(".beside").count(), 1);
    await page.keyboard.press("Escape");
    await page.locator(".beside").waitFor({ state: "detached" });
  });

  test("by Tab to the bar and back, and from a list's box, and the focus is never lost", async () => {
    const page = await on.open();
    const onCard = () => until(() => page.evaluate(() => !!document.activeElement?.matches("[data-id]")), "the focus is on a card");
    await three(page);
    assert.match((await card(page, (await ticked(page))[0]!).innerText()), /chosen/);
    await tabTo(page, bar(page).getByRole("button", { name: "Assign" }));
    await page.keyboard.press("Enter");
    await page.getByRole("dialog", { name: "Assign 3 work items to somebody" }).waitFor();
    await page.keyboard.press("1");
    await chosen(page, 0);
    await onCard();
    await three(page);
    await tabTo(page, bar(page).getByRole("button", { name: "Let go" }));
    await page.keyboard.press("Enter");
    await chosen(page, 0);
    await onCard();
    await three(page);
    await tabTo(page, bar(page).getByRole("button", { name: "Close" }));
    await page.keyboard.press("Enter");
    await dialog(page).waitFor();
    await page.keyboard.press("1");
    await chosen(page, 0);
    await onCard();
    const all = page.getByRole("checkbox", { name: /^Choose all \d+ in Todo$/ });
    await tabTo(page, all);
    await page.keyboard.press("Space");
    await bar(page).waitFor();
    await page.keyboard.press("x");
    await dialog(page).waitFor();
    await page.keyboard.press("1");
    await chosen(page, 0);
    await onCard();
  });

  test("those that ended are opened again, and only that is offered for them", async () => {
    const page = await on.open("board?state=ended");
    const ids = (await page.locator("#main [data-id]").evaluateAll((all) => all.map((one) => (one as HTMLElement).dataset.id!))).slice(0, 2);
    await card(page, ids[0]!).focus();
    await page.keyboard.press("Space");
    await page.keyboard.press("Shift+ArrowDown");
    await chosen(page, 2);
    await page.keyboard.press("x");
    await page.getByRole("dialog", { name: "Open 2 work items again" }).waitFor();
    assert.deepEqual(await dialog(page).getByRole("option").count(), 1);
    await page.keyboard.press("Enter");
    await told(page).getByText("2 work items opened again.").waitFor();
    await until(() => ids.every((id) => !hasEnded(on.there(id))), "open at the server");
  });

  test("the command menu and the page of keys say what is done to all of them", async () => {
    const page = await on.open();
    await three(page);
    await page.keyboard.press(`${mod}+k`);
    await dialog(page).locator('li[data-group="The 3 chosen"]').waitFor();
    assert.equal(await dialog(page).getByRole("option", { name: /Change the tags/ }).count(), 0);
    await page.keyboard.type("assign");
    await page.keyboard.press("Enter");
    await page.getByRole("dialog", { name: "Assign 3 work items to somebody" }).waitFor();
    await page.keyboard.press("Escape");
    await page.keyboard.press("?");
    await dialog(page).getByRole("heading", { name: "The 3 chosen" }).waitFor();
  });

  test("what it may change of a project is asked in one line", async () => {
    withProjects(on.board());
    const goals = on.board().order.slice(0, 3);
    const page = await on.open();
    const ids = (await idsIn(page, "todo")).slice(0, 3);
    ids.forEach((id, nth) => {
      elsewhere(on.board(), { do: "put", id, roadmap: goals[nth]! });
      elsewhere(on.board(), { do: "serves", id, add: [requirement(nth + 3)], remove: [] });
    });
    await three(page);
    await page.keyboard.press("x");
    await dialog(page).getByRole("option", { name: /^Done/ }).click();
    await told(page).getByText("3 work items closed as done.").waitFor();
    const line = page.getByText(/^What you did may change \d requirements of Lantern\.$/);
    await line.waitFor();
    assert.equal(await page.locator(".to-say").count(), 0);
    await told(page).locator("> div", { has: line }).getByRole("button", { name: "Open it" }).click();
    await page.locator(".project").waitFor();
  });
});

for (const colorScheme of ["light", "dark"] as const) {
  withEachLetters(test, `its pages have names and contrast, ${colorScheme}`, async () => {
    const page = await on.another({ viewport: { width: 1440, height: 900 }, colorScheme, bypassCSP: true, reducedMotion: "reduce" });
    const unsound: string[] = [];
    const sound = async (name: string) => {
      if (SHOTS) await page.screenshot({ path: `${SHOTS}/${name} ${colorScheme}.png` });
      await page.evaluate(`window.axe || (() => { ${axe} })()`);
      const faults = (await page.evaluate("axe.run().then(({ violations }) => violations)")) as { id: string; help: string; nodes: { html: string; failureSummary: string }[] }[];
      for (const { id, help, nodes } of faults) unsound.push(`${name}: ${id}: ${help}\n${nodes.slice(0, 2).map(({ html, failureSummary }) => `  ${html}\n  ${failureSummary}`).join("\n")}`);
    };
    for (const as of ["columns", "rows"]) {
      await on.open(as === "rows" ? "board?as=list" : "board", TEAMS.ours, page);
      const ids = await page.locator("#main [data-id]").evaluateAll((all) => all.map((one) => (one as HTMLElement).dataset.id!));
      await page.mouse.move(5, 5);
      await sound(`${as} 0 at rest`);
      await card(page, ids[0]!).hover();
      await box(page, ids[0]!).click();
      await card(page, ids[2]!).hover();
      await box(page, ids[2]!).click();
      await chosen(page, 2);
      await sound(`${as} 1 a few chosen`);
      const list = on.there(ids[0]!).list;
      const all = page.getByRole("checkbox", { name: new RegExp(`^Choose all \\d+ in ${on.board().lists.find(({ key }) => key === list)!.name}$`) });
      await all.click();
      await sound(`${as} 2 all of a list`);
      await bar(page).getByRole("button", { name: "Close" }).click();
      await dialog(page).waitFor();
      const [over, under] = [(await dialog(page).boundingBox())!, (await bar(page).boundingBox())!];
      assert.ok(under.y - over.y - over.height >= 6, "the picker stands clear above the bar");
      await sound(`${as} 3 the picker`);
      await dialog(page).getByRole("option", { name: /^Dropped/ }).click();
      await told(page).getByText(/closed as dropped/).waitFor();
      await until(() => on.server.open().every((path) => !path.includes("act")), "every act answered");
      await sound(`${as} 4 the message`);
      await page.keyboard.press("z");
      await told(page).getByText(/put back/).waitFor();
      await until(() => [...on.board().held.values()].filter(({ whole }) => whole.state === "dropped" && ids.includes(whole.id)).length === 0, "all put back");
      await sound(`${as} 5 put back`);
    }
    assert.deepEqual(unsound, []);
  });
}
