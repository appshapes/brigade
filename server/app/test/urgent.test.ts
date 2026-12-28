// The mark "Urgent" (work item 677): one press puts it on and takes it off, it stands wherever a work item does, it can be filtered
// by, and it moves nothing but in the two short views that would leave it out.

import assert from "node:assert/strict";
import { test } from "node:test";
import type { BrowserContextOptions, Locator, Page } from "playwright-core";
import type { Whole } from "../standin/board.ts";
import { elsewhere } from "../standin/server.ts";
import { isInProgress } from "../src/core/view.ts";
import { BROWSERS, card, dialog, KINDS, panel, saysToo, Session, tabTo, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";

const sign = (at: Locator): Locator => at.locator(".urgent");
const fact = (page: Page): Locator => panel(page).locator('[data-fact="Urgency"] button');
const ids = (at: Locator): Promise<string[]> => at.evaluateAll((all) => all.map((one) => (one as HTMLElement).dataset.id!));
const mark = (session: Session, id: string, is = true) => elsewhere(session.board(), { do: "urgent", id, is });
/** Work on the lists, with nothing put off. */
const work = (session: Session, fits: (item: Whole) => boolean = () => true): Whole[] =>
  [...session.board().held.values()].map(({ whole }) => whole).filter((item) => !item.kind && item.stands === "lists" && item.state === "open" && fits(item));
const LONG = "Hold a refund on a phone until the office has looked at the booking and said that it may go out today";

for (const browser of BROWSERS) {
  const each = (name: string, run: (session: Session, page: Page) => Promise<void>, context: BrowserContextOptions = {}) =>
    test(`${browser}: ${name}`, async () => {
      const opened = await KINDS[browser].launch();
      const session = await Session.start({ browser: opened, context });
      try {
        await run(session, session.page);
      } catch (error) {
        await session.end().catch((faults: Error) => saysToo(error as Error, faults.message));
        await opened.close();
        throw error;
      }
      await session.end();
      await opened.close();
    });

  each("one press on the open work item puts it on, another takes it off, and the story has both", async (session, page) => {
    const [item] = work(session, ({ list, tags }) => list === "todo" && tags.length > 0);
    await session.open(`board/${item!.id}`);
    const names = await panel(page).locator("dl [data-fact]").evaluateAll((all) => all.map((one) => (one as HTMLElement).dataset.fact));
    assert.deepEqual(names.slice(names.indexOf("Assigned to"), names.indexOf("Tags") + 1), ["Assigned to", "Urgency", "Tags"]);
    assert.equal(await fact(page).innerText().then((text) => text.replace(/^Urgency:\s*/, "")), "Not urgent");
    assert.equal(await fact(page).getAttribute("aria-pressed"), "false");
    // With the keyboard alone, and the focus stays for whoever thinks again.
    await tabTo(page, fact(page));
    // Held down, it is one press.
    for (let times = 0; times < 4; times++) await page.keyboard.down("Enter");
    await page.keyboard.up("Enter");
    await sign(fact(page)).waitFor();
    assert.equal(await dialog(page).count(), 0, "nothing opens");
    assert.equal(await fact(page).getAttribute("aria-pressed"), "true");
    assert.ok(await fact(page).evaluate((it) => it === document.activeElement));
    // The first in the line of tags.
    assert.equal(await card(page, item!.id).locator(".about > *").first().getAttribute("class"), "urgent");
    await until(() => session.there(item!.id).urgent === true, "the mark at the server");
    await panel(page).locator(".story").getByText("marked this urgent").waitFor();
    await page.keyboard.press("Enter");
    await until(() => session.there(item!.id).urgent === undefined, "no mark at the server");
    await panel(page).locator(".story").getByText("took the mark Urgent off").waitFor();
    assert.equal(await sign(page.locator("body")).count(), 0);
  });

  each("the key and the menu do it, a key that is held does it once, and an undo takes it back", async (session, page) => {
    const [item] = work(session, ({ list }) => list === "doing");
    await session.open();
    await card(page, item!.id).focus();
    await page.keyboard.down("u");
    await page.keyboard.down("u");
    await page.keyboard.up("u");
    await sign(card(page, item!.id)).waitFor();
    await page.locator(".told").getByText(`${item!.number} marked as urgent`).waitFor();
    await until(() => session.there(item!.id).urgent === true, "the mark at the server");
    await page.keyboard.press("ControlOrMeta+k");
    await page.keyboard.type("urgent");
    const options = dialog(page).getByRole("option");
    await options.filter({ hasText: "No longer urgent" }).click();
    await page.locator(".told").getByText(`${item!.number} is no longer urgent`).waitFor();
    assert.equal(await sign(card(page, item!.id)).count(), 0);
    await page.keyboard.press("z");
    await sign(card(page, item!.id)).waitFor();
    await until(() => session.there(item!.id).urgent === true, "the mark back at the server");
  });

  each("of several that are chosen it marks all while one is not marked, then takes it off all", async (session, page) => {
    const [first, second] = work(session, ({ list }) => list === "todo").sort((a, b) => (a.place < b.place ? -1 : 1));
    mark(session, first!.id);
    await session.open();
    const choose = async () => {
      for (const { id } of [first!, second!]) {
        await card(page, id).focus();
        await page.keyboard.press("Space");
      }
      await page.getByRole("group", { name: "The 2 chosen" }).waitFor();
    };
    await choose();
    await page.keyboard.press("u");
    await sign(card(page, second!.id)).waitFor();
    await page.locator(".told").getByText("1 work item marked as urgent. 1 was urgent already.").waitFor();
    await choose();
    await page.keyboard.press("u");
    await page.locator(".told").getByText("2 work items no longer urgent.").waitFor();
    await until(() => !session.there(first!.id).urgent && !session.there(second!.id).urgent, "no mark at the server");
  });

  each("what is over shows no mark and offers none, and has it again once it is opened", async (session, page) => {
    const [item, other] = work(session, ({ list }) => list === "todo");
    const goal = session.board().order[0]!;
    mark(session, item!.id);
    await session.open(`board/${item!.id}`);
    await sign(fact(page)).waitFor();
    await panel(page).getByRole("button", { name: "Close work item" }).click();
    await dialog(page).getByRole("option", { name: /^Done/ }).click();
    await panel(page).getByRole("button", { name: "Reopen" }).waitFor();
    assert.equal(await fact(page).count(), 0);
    await until(() => session.there(item!.id).state === "done", "its end at the server");
    assert.equal(session.there(item!.id).urgent, true, "the board keeps it");
    await page.keyboard.press("ControlOrMeta+k");
    await page.keyboard.type("urgent");
    await dialog(page).getByRole("option", { name: /Show only what is urgent/ }).waitFor();
    assert.equal(await dialog(page).getByRole("option", { name: /Mark as urgent|No longer urgent/ }).count(), 0);
    await page.keyboard.press("Escape");
    await panel(page).getByRole("button", { name: "Reopen" }).click();
    await sign(fact(page)).waitFor();
    // The list for finished work is an end too.
    await panel(page).locator('[data-fact="List"] button').click();
    await dialog(page).getByRole("option", { name: /^Done/ }).click();
    await until(async () => (await fact(page).count()) === 0, "no fact in the list Done");
    // What is put off is work still.
    mark(session, other!.id);
    elsewhere(session.board(), { do: "state", id: other!.id, is: "later" });
    await session.open(`board/${other!.id}?state=later`);
    await sign(fact(page)).waitFor();
    await sign(card(page, other!.id)).waitFor();
    // A roadmap item takes none.
    await session.open(`roadmap/${goal}`);
    await panel(page).locator('[data-fact="Tags"]').waitFor();
    assert.equal(await fact(page).count(), 0);
  });

  each("the filter has its count, is one press, stands in the address and moves nothing", async (session, page) => {
    const todo = work(session, ({ list }) => list === "todo").sort((a, b) => (a.place < b.place ? -1 : 1));
    const [first, last] = [todo[2]!, todo.at(-1)!];
    await session.open();
    const before = await ids(page.locator('section[data-list="todo"] [data-id]'));
    for (const { id } of [last, first]) mark(session, id);
    await sign(card(page, first.id)).waitFor();
    assert.deepEqual((await ids(page.locator('section[data-list="todo"] [data-id]'))).slice(0, 4), before.slice(0, 4), "nothing moves");
    await page.keyboard.press("f");
    const options = dialog(page).getByRole("option");
    await options.first().waitFor();
    assert.match(await options.nth(1).innerText(), /^Urgent\s+2$/);
    await options.nth(1).click();
    await until(async () => (await page.locator("#main [data-id]").count()) === 2, "the two alone");
    assert.deepEqual(await ids(page.locator("#main [data-id]")), [first.id, last.id], "in the board's own order");
    assert.equal(new URL(page.url()).search, "?urgent=1");
    // It can be starred, and is called what it is.
    await page.getByRole("button", { name: "Star Urgent", exact: true }).click();
    await page.locator(".stars").getByText("Urgent").waitFor();
    // Another filter beside it.
    await page.reload();
    await page.getByRole("button", { name: "Take off the filter: Urgent" }).click();
    await until(async () => (await page.locator("#main [data-id]").count()) > 2, "the others again");
    assert.equal(new URL(page.url()).search, "");
  });

  each("a short view shows urgent work first: one's own on Home, and what is under a roadmap item", async (session, page) => {
    const you = session.board().people[0]!.id;
    const goal = [...session.board().order].find((id) => {
      const under = work(session, ({ roadmap }) => roadmap === id);
      return under.some((item) => isInProgress(around(session), item)) && under.filter((item) => !isInProgress(around(session), item)).length > 1;
    })!;
    const under = work(session, ({ roadmap }) => roadmap === goal);
    const begun = under.filter((item) => isInProgress(around(session), item));
    const late = under.filter((item) => !isInProgress(around(session), item)).at(-1)!;
    const mine = work(session, ({ assignee_id, list }) => assignee_id === you && list === "todo").sort((a, b) => (a.place < b.place ? -1 : 1));
    assert.ok(mine.length > 1);
    await session.open("home");
    const lines = page.getByRole("region", { name: "Your work" }).locator("[data-id]");
    await lines.first().waitFor();
    const last = mine.at(-1)!;
    assert.ok(!(await ids(lines)).includes(last.id), "without the mark it is one of those on the board alone");
    mark(session, last.id);
    await until(async () => (await ids(lines))[0] === last.id, "the urgent one first");
    await sign(lines.first()).waitFor();

    await session.open("roadmap");
    const row = page.locator(`li:has(> .goal[data-row="${goal}"])`);
    assert.deepEqual(new Set(await ids(row.locator(".short [data-id]"))), new Set(begun.map(({ id }) => id)));
    mark(session, late.id);
    await until(async () => (await ids(row.locator(".short [data-id]")))[0] === late.id, "the one that nobody has begun, first");
    assert.equal(await row.locator(".short [data-id]").count(), begun.length + 1);
    // What is left does not have it a second time.
    await row.locator(".goal button[aria-expanded]").click();
    await row.getByRole("list", { name: /^What else is left/ }).waitFor();
    assert.equal(await row.locator(`.short [data-id="${late.id}"]`).count(), 1);
    await session.open(`roadmap/${goal}`);
    await until(async () => (await ids(panel(page).getByRole("region", { name: /^Under it/ }).locator("[data-id]")))[0] === late.id, "first under the open one too");
  });

  for (const [width, at] of [[320, "on a small phone"], [1280, "on a desk"]] as const) {
    withEachLetters(each, `a long title leaves the sign whole wherever it stands, ${at}`, async (session, page) => {
      const you = session.board().people[0]!.id;
      const [item, other] = work(session, ({ roadmap, assignee_id, list }) => !!roadmap && assignee_id === you && list === "doing");
      elsewhere(session.board(), { do: "edit", id: item!.id, title: { was: item!.title, is: LONG } });
      mark(session, item!.id);
      elsewhere(session.board(), { do: "waits", id: item!.id, on: [{ member: "x", member_id: you, for: "a yes" }] });
      if (other) elsewhere(session.board(), { do: "waits", id: other.id, on: [{ item: item!.id }] });
      const holds = async (name: string, path: string, within: string, isNarrow = width <= 760) => {
        await session.open(path);
        const signs = page.locator(`${within} [data-id="${item!.id}"] .urgent`);
        await signs.first().waitFor();
        const found = await signs.evaluateAll((all) => all.map((one) => {
          const box = one.getBoundingClientRect();
          const clips: string[] = [];
          for (let up = one.parentElement; up && up.id !== "main"; up = up.parentElement) {
            // What scrolls can be scrolled to; what hides cuts it off.
            if (!["hidden", "clip"].includes(getComputedStyle(up).overflowX)) continue;
            const by = up.getBoundingClientRect();
            if (box.left < by.left - 0.5 || box.right > by.right + 0.5 || box.top < by.top - 0.5 || box.bottom > by.bottom + 0.5) clips.push(up.className);
          }
          const words = one.parentElement!.querySelector(".words")?.getBoundingClientRect();
          return { high: Math.round(box.height), clips, isOneLine: one.scrollWidth <= one.clientWidth + 1, isUnder: words ? box.top >= words.bottom - 1 : undefined, wide: words?.width };
        }));
        for (const one of found) {
          assert.deepEqual([one.high, one.clips, one.isOneLine], [20, [], true], `${name}: the whole of it is seen`);
          if (one.isUnder === undefined) continue;
          if (isNarrow) assert.ok(one.isUnder, `${name}: on a line of its own`);
          // There the words have all the room that a title has.
          else assert.ok(one.wide! > 100, `${name}: the words have room, ${one.wide}`);
        }
        assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth && document.querySelector("#main")!.scrollWidth <= innerWidth), `${name}: nothing is wider than the page`);
      };
      await holds("Home", "home", '.part[aria-label="Your work"]');
      await holds("what waits on them", "home", '.part[aria-label="Work that waits on you"]');
      await holds("what changed", "home", '.part[aria-label="What changed"]');
      // The list is narrower there than on a phone, whatever the window is.
      if (width > 760) await holds("Home beside an open item", `home/${other?.id ?? item!.id}`, '.part[aria-label="Your work"]', true);
      await holds("a card", "board?words=refund", "#main");
      await holds("a row", "board?as=list&words=refund", "#main");
      // Nor is what stands after it in its row cut at the edge.
      const cut = await page.locator(".line .about").evaluateAll((all) => all.filter((one) => one.scrollWidth > one.clientWidth + 1).length);
      if (width <= 760) assert.equal(cut, 0, "what a row says about the work is all seen");
      await holds("search", "search?words=refund", ".hits");
      await holds("the roadmap", "roadmap", ".roadmap");
      await holds("under the open roadmap item", `roadmap/${item!.roadmap}`, ".beside");
      if (other) await holds("what it waits on", `board/${other.id}`, ".beside");
      if (width > 760) await holds("the roadmap beside an open item", `roadmap/${item!.roadmap}`, ".roadmap");
    }, { viewport: { width, height: 800 }, ...(width <= 760 && { hasTouch: true }) });
  }
}

/** What says whether work is under way. */
function around(session: Session) {
  const { lists } = session.board();
  return { lists, finished_list: "done", byId: new Map([...session.board().held].map(([id, { whole }]) => [id, whole as never])) };
}
