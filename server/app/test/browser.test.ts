// What the tests of the page stand on: a drag that fails for the app's faults and for no others.

import assert from "node:assert/strict";
import { after, afterEach, before, beforeEach, describe, test } from "node:test";
import type { Browser } from "playwright-core";
import { BROWSERS, card, column, drag, KINDS, Session } from "./browser.ts";

for (const name of BROWSERS) {
  describe(`a drag in ${name}`, () => {
    let browser: Browser;
    let on: Session;
    before(async () => void (browser = await KINDS[name].launch()));
    after(() => browser.close());
    beforeEach(async () => void (on = await Session.start({ browser })));
    afterEach(() => on.end());

    const todo = () => on.some(({ list }) => list === "todo").id;
    /** Sends the pointer elsewhere at some of its moves, as a Mac does whose desktop changes. Every drag begins with two. */
    const goesOff = (at: (move: number) => boolean) => {
      const { mouse } = on.page;
      const move = mouse.move.bind(mouse);
      let moves = 0;
      mouse.move = (x, y, options) => move(at(++moves) ? x + 300 : x, y, options);
      return () => moves;
    };

    for (const [when, off] of [["before the press", 2], ["while a card is held", 3]] as const) {
      test(`a pointer that arrives elsewhere ${when} is sent again, and said`, async (t) => {
        const page = await on.open("board");
        const id = todo();
        const { mock } = t.mock.method(console, "log", () => {});
        const moves = goesOff((move) => move === off);
        await drag(page, card(page, id), column(page, "doing"));
        await column(page, "doing").locator(`[data-id="${id}"]`).waitFor();
        assert.equal(mock.callCount(), 1);
        assert.match(String(mock.calls[0]!.arguments[0]), /^the Mac moved the pointer: sent to /);
        assert.equal(moves(), off === 2 ? 5 : 4);
      });
    }

    test("a pointer that arrives elsewhere every time fails, and says why", async (t) => {
      const page = await on.open("board");
      t.mock.method(console, "log", () => {});
      goesOff((move) => move % 2 === 0);
      await assert.rejects(drag(page, card(page, todo()), column(page, "doing")), /the Mac moved the pointer/);
    });

    test("a drag that the page ignores fails the first time", async (t) => {
      const page = await on.open("board");
      const { mock } = t.mock.method(console, "log", () => {});
      await page.evaluate(() => document.addEventListener("pointerdown", (event) => event.stopPropagation(), true));
      const moves = goesOff(() => false);
      await assert.rejects(drag(page, card(page, todo()), column(page, "doing")), /the drag has begun/);
      assert.deepEqual([moves(), mock.callCount()], [3, 0]);
    });
  });
}
