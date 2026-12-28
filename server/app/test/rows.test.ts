// A row of the board (work item 700): it has one height and its columns one place each, however the last change is told.

import assert from "node:assert/strict";
import { test } from "node:test";
import type { Page } from "playwright-core";
import type { Whole } from "../standin/board.ts";
import { BROWSERS, KINDS, saysToo, Session } from "./browser.ts";

const MINUTE = 60_000;
/** How long ago each was changed, and how a row says so. The last ones are days of the year before, whatever today is: the widest of them is in it. */
const FORMS: [at: () => Date, words: RegExp][] = [
  [() => new Date(), /^(now|1 min ago)$/],
  [() => new Date(Date.now() - 5 * MINUTE), /^[56] min ago$/],
  [() => new Date(Date.now() - 48 * MINUTE), /^4[89] min ago$/],
  [() => new Date(Date.now() - 23 * 60 * MINUTE), /^23 h ago$/],
  ...Array.from({ length: 12 }, (_, month): [() => Date, RegExp] => [() => new Date(new Date().getFullYear() - 1, month, 28, 12), new RegExp(`${new Date().getFullYear() - 1}|ago$`)]),
];

const rowsOf = (page: Page) =>
  page.locator(".line").evaluateAll((all) => all.map((line) => {
    const box = (at: string) => line.querySelector(at)!.getBoundingClientRect();
    const [row, told, words, face, title] = [line.getBoundingClientRect(), box(".changed"), box(".changed time"), box(".who"), line.querySelector(".title")!];
    return {
      says: line.querySelector(".changed")!.textContent!, high: row.height, face: face.x, column: [told.x, told.right],
      isInside: words.width === 0 || (words.left >= told.left - 0.1 && words.right <= told.right + 0.1),
      // The room of its last column where the row is a copy outside the list, as one that is dragged is.
      asCopy: (() => {
        const copy = line.cloneNode(true) as HTMLElement;
        copy.style.width = `${row.width}px`;
        document.body.append(copy);
        const { width } = copy.querySelector(".changed")!.getBoundingClientRect();
        copy.remove();
        return width;
      })(),
      isOneLine: title.getClientRects().length === 1 && title.getBoundingClientRect().height < 24,
    };
  }));

for (const browser of BROWSERS) {
  test(`${browser}: a row is as high and its columns stand where they do, whenever it was last changed`, async () => {
    const opened = await KINDS[browser].launch();
    const session = await Session.start({ browser: opened });
    try {
      const todo = [...session.board().held.values()].map(({ whole }) => whole).filter((item: Whole) => !item.kind && item.list === "todo" && item.stands === "lists" && item.state === "open");
      const told = new Map(FORMS.map(([at, words], nth) => {
        todo[nth]!.updated_at = at().toISOString();
        return [todo[nth]!.id, words];
      }));
      assert.equal(told.size, FORMS.length);
      const { page } = session;
      // On a desk, where the list has little room, and on a phone, which does not show the day.
      for (const [width, room] of [[1280, 6.5], [768, 4.5], [390, 0]] as const) {
        await page.setViewportSize({ width, height: 900 });
        await session.open("board?as=list");
        for (const [id, words] of told) assert.match(await page.locator(`.line[data-id="${id}"] .changed`).textContent() ?? "", words);
        const rows = await rowsOf(page);
        assert.ok(rows.length >= FORMS.length);
        const rem = await page.evaluate(() => parseFloat(getComputedStyle(document.documentElement).fontSize));
        assert.ok(Math.abs(rows[0]!.column[1]! - rows[0]!.column[0]! - room * rem) < 0.1, `at ${width}: the room of the day`);
        for (const row of rows) {
          assert.ok(Math.abs(row.asCopy - (row.column[1]! - row.column[0]!)) < 0.1, `at ${width}: a copy of “${row.says}” has the same columns`);
          assert.ok(row.isInside, `at ${width}: “${row.says}” is inside its column`);
          for (const [place, first] of [[row.face, rows[0]!.face], [row.column[0]!, rows[0]!.column[0]!], [row.column[1]!, rows[0]!.column[1]!]] as const)
            assert.ok(Math.abs(place - first) < 0.1, `at ${width}: the columns of “${row.says}” are the others'`);
          if (width === 1280 && row.isOneLine) assert.equal(row.high, 40, `at ${width}: “${row.says}”`);
        }
        assert.ok(width !== 1280 || rows.filter(({ isOneLine }) => isOneLine).length > FORMS.length, "most titles take one line there");
      }
    } catch (error) {
      await session.end().catch((faults: Error) => saysToo(error as Error, faults.message));
      await opened.close();
      throw error;
    }
    await session.end();
    await opened.close();
  });
}
