// What the page does for each act on a board of 5,000 work items: what it asks the server, which cards it draws again and how much of
// the board it keeps on the page. That is what makes it fast, on any machine. No test here holds a time: `speed.ts` measures those.

import assert from "node:assert/strict";
import { test } from "node:test";
import type { Page } from "playwright-core";
import { LANTERN, requirement, withProjects } from "../standin/made.ts";
import { elsewhere, TEAMS } from "../standin/server.ts";
import { BROWSERS, card, dialog, KINDS, panel, saysToo, Session, until } from "./browser.ts";

/** What React gave an element when it last drew it is another object each time, whether the page changed for it or not. */
const watches = () => {
  const given = (at: Element) => {
    const name = Object.keys(at).find((key) => key.startsWith("__reactProps$"));
    if (!name) throw new Error("React keeps what it gave an element under another name now");
    return (at as never as Record<string, unknown>)[name];
  };
  const all = () => [...document.querySelectorAll("#main [data-id], #main .need")];
  let was = new Map<Element, unknown>();
  Object.assign(window, {
    looks: () => void (was = new Map(all().map((at) => [at, given(at)]))),
    drawn: () => ({
      again: all().filter((at) => was.has(at) && was.get(at) !== given(at)).length,
      first: all().filter((at) => !was.has(at)).length,
    }),
  });
};
type Watched = { looks: () => void; drawn: () => { again: number; first: number } };

const team = TEAMS.large;
/** All that is on the page of a list, seen or just out of sight. The board has 5,000. */
const ON_THE_PAGE = 100;

for (const browser of BROWSERS) {
  const each = (name: string, run: (on: Session, does: (act: () => Promise<unknown>, isDone: () => Promise<unknown>) => Promise<{ asked: Record<string, number>; again: number; first: number }>) => Promise<void>) =>
    test(`${browser}: ${name}`, async () => {
      const opened = await KINDS[browser].launch();
      const on = await Session.start({ browser: opened });
      const { page } = on;
      await page.addInitScript(`(${watches})()`);
      try {
        await run(on, async (act, isDone) => {
          await settled(on);
          const before = new Map(on.server.asked);
          await page.evaluate(() => (window as never as Watched).looks());
          await act();
          await isDone();
          await settled(on);
          const asked = Object.fromEntries([...on.server.asked].map(([what, times]) => [what, times - (before.get(what) ?? 0)] as const).filter(([, times]) => times > 0));
          return { asked, ...(await page.evaluate(() => (window as never as Watched).drawn())) };
        });
      } catch (error) {
        await on.end().catch((faults: Error) => saysToo(error as Error, faults.message));
        await opened.close();
        throw error;
      }
      await on.end();
      await opened.close();
    });

  /** The page has said all it had to say, and waits for changes again. */
  const settled = async ({ server, page }: Session) => {
    let last = "";
    await until(async () => {
      const now = JSON.stringify([...server.asked]);
      const isSame = now === last && server.boards.get(team)!.waiters() === 1;
      last = now;
      await frames(page);
      return isSame;
    }, "a page that has nothing more to ask");
  };
  const frames = (page: Page) => page.evaluate(() => new Promise<void>((done) => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(done, 50)))));

  each("of 5,000 work items the page has those in sight, and an act asks once and draws its own card", async (on, does) => {
    const { page } = on;
    const board = on.board(team);
    await on.open("board", team);
    await page.locator("#main [data-id]").first().waitFor();
    await settled(on);
    assert.ok(board.held.size >= 5000);
    for (const what of ["me", "board", "changes"]) assert.equal(on.server.asked.get(what), 1, `${what} is asked once for the page`);
    const isShort = async (when: string) => assert.ok((await page.locator("#main [data-id]").count()) <= ON_THE_PAGE, `${when}: what is far down a list is not on the page`);
    await isShort("opened");

    const lists = board.lists.filter(({ hidden }) => !hidden).map(({ key }) => key);
    const { id } = on.some(({ list }) => list === lists[0], team);
    const newest = on.some((item) => item.id !== id, team).id;
    const isIn = (id: string, list: string) => () => page.locator(`[data-list="${list}"] [data-id="${id}"]`).waitFor();
    await card(page, id).focus();
    for (const [key, list] of [["]", lists[1]!], ["[", lists[0]!]] as const) {
      const own = await does(() => page.keyboard.press(key), isIn(id, list));
      assert.deepEqual(own.asked, { act: 1, changes: 1 }, "an act of one's own");
      assert.ok(own.again === 0 && own.first <= 2, `one's own act draws its card alone, and it drew ${JSON.stringify(own)}`);
    }
    for (const list of [lists[1]!, lists[2]!]) {
      const other = await does(async () => elsewhere(board, { do: "move", id: newest, list }), isIn(newest, list));
      assert.deepEqual(other.asked, { changes: 1 }, "an act of somebody else's");
      assert.ok(other.again === 0 && other.first <= 2, `somebody else's act draws its card alone, and it drew ${JSON.stringify(other)}`);
    }

    await card(page, id).focus();
    await does(() => page.keyboard.press("Enter"), () => panel(page).waitFor());
    const number = page.locator(".beside header .number");
    for (let nth = 0; nth < 2; nth++) {
      const was = await number.textContent();
      const next = await does(() => page.keyboard.press("j"), () => until(async () => (await number.textContent()) !== was, "the next one beside"));
      assert.deepEqual(next.asked, { item: 1 }, "the next work item");
      assert.ok(next.first === 0 && next.again === 2, `the one that was open and the one that is, and it drew ${JSON.stringify(next)}`);
    }
    await page.keyboard.press("Escape");

    // The words of a filter are looked for in the page: no letter asks anything.
    await page.keyboard.press("f");
    const words = dialog(page).getByRole("combobox");
    await words.waitFor();
    const typed = await does(() => page.keyboard.type("customer"), () => until(async () => (await page.locator(".options li").first().textContent())!.includes("customer"), "the line that offers the words"));
    assert.deepEqual([typed.asked, typed.again, typed.first], [{}, 0, 0], "the board stands while a filter is written");
    await page.keyboard.press("Enter");
    await page.getByLabel("Words in the title").waitFor();
    await isShort("filtered");
    const scrolled = await does(
      () => page.evaluate(async () => {
        const cards = document.querySelector(".cards")!;
        for (let nth = 0; nth < 60; nth++) {
          cards.scrollTop += 400;
          await new Promise(requestAnimationFrame);
        }
      }),
      async () => {},
    );
    assert.deepEqual(scrolled.asked, {}, "scrolling asks nothing");
    await isShort("scrolled");
  });

  each("a project of 40 requirements is asked for once, and again only when something of it changed", async (on, does) => {
    const { page } = on;
    const board = withProjects(on.board(team), 40);
    await on.open(`projects/${LANTERN}`, team);
    const needs = page.locator("#main .need");
    await needs.first().waitFor();
    await settled(on);
    assert.equal(await needs.count(), 40);
    for (const what of ["me", "board", "project", "project-since"]) assert.equal(on.server.asked.get(what), 1, `${what} is asked once for the page`);
    const which = page.getByRole("group", { name: "Show only" }).getByRole("button", { name: /not yet$/ });
    for (const count of [10, 40]) {
      const { asked } = await does(() => which.click(), () => until(async () => (await needs.count()) === count, `${count} of them`));
      assert.deepEqual(asked, {}, "which are shown is the page's own");
    }
    const id = requirement(4);
    const other = await does(async () => elsewhere(board, { do: "mark-requirement", id, is: "holds" }), () => page.locator(`[id="${id}"] .sign.holds`).waitFor());
    assert.deepEqual(other.asked, { changes: 1, project: 1, "project-since": 1 }, "a mark of somebody else's");
    assert.equal(other.first, 0, "no requirement is made anew");
  });

  each("a hundred of 5,000 are closed, moved and put back with one act each, and the page has those in sight all along", async (on, does) => {
    const { page } = on;
    const board = on.board(team);
    const [list, other] = board.lists.filter(({ hidden }) => !hidden).map(({ key }) => key) as [string, string];
    const ids = [...board.held.values()].map(({ whole }) => whole).filter((whole) => !whole.kind && whole.state === "open" && whole.list === list).slice(0, 100).map(({ id }) => id);
    assert.equal(ids.length, 100);
    for (const id of ids) board.held.get(id)!.whole.tags.push("batch");
    await on.open("board?tag=batch", team);
    const first = page.locator(`[data-list="${list}"] [data-id]`).first();
    const isAll = (is: (id: string) => boolean, what: string) => () => until(() => ids.every(is), what);
    for (const [key, words, isDone] of [["x", "Done", (id: string) => on.there(id, team).state === "done"], ["s", other, (id: string) => on.there(id, team).list === other]] as const) {
      await first.waitFor();
      await first.focus();
      await page.keyboard.press("ControlOrMeta+a");
      await page.locator(".several b", { hasText: "100 chosen" }).waitFor();
      await page.keyboard.press(key);
      await dialog(page).getByRole("combobox").fill(words);
      for (const [press, isSo] of [["Enter", isDone], ["z", (id: string) => !isDone(id)]] as const) {
        const { asked } = await does(() => page.keyboard.press(press), isAll(isSo, `${press} at the server`));
        assert.equal(asked.act, 100, `${key}, then ${press}: one act for each`);
        assert.deepEqual(Object.keys(asked).filter((what) => !["act", "changes"].includes(what)), [], `${key}, then ${press}: nothing else is asked`);
        assert.ok(asked.changes! <= 101, `${key}, then ${press}: ${asked.changes} looks for what changed`);
        assert.ok((await page.locator("#main [data-id]").count()) <= ON_THE_PAGE * 1.5, "what is far down a list is not on the page");
      }
      await page.keyboard.press("Escape");
    }
  });
}
