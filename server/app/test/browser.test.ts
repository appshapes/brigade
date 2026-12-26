// What the tests of the page stand on: a drag that fails for the app's faults and for no others.

import assert from "node:assert/strict";
import { after, afterEach, before, beforeEach, describe, test } from "node:test";
import type { Browser, Page } from "playwright-core";
import { BROWSERS, card, column, drag, KINDS, Session } from "./browser.ts";
import { ownMouse } from "./pointer.ts";

for (const name of BROWSERS) {
  describe(`a drag in ${name}`, () => {
    let browser: Browser;
    let on: Session;
    before(async () => void (browser = await KINDS[name].launch()));
    after(() => browser.close());
    beforeEach(async () => void (on = await Session.start({ browser })));
    afterEach(() => on.end());

    const todo = () => on.some(({ list }) => list === "todo").id;
    /** Sends the pointer elsewhere at some of its steps, as a Mac does whose desktop changes, and counts them. */
    const goesOff = (step: "move" | "down" | "up", at: (nth: number) => boolean) => {
      const mouse = ownMouse(on.page);
      const { move, down, up } = mouse;
      const done = { move: 0, down: 0, up: 0 };
      let is: [number, number] = [0, 0];
      const isOff = (now: keyof typeof done) => ++done[now] && now === step && at(done[now]);
      mouse.move = (x, y, options) => ((is = [x, y]), move(isOff("move") ? x + 300 : x, y, options));
      mouse.down = async (options) => (isOff("down") && (await move(is[0] + 300, is[1])), down(options));
      mouse.up = async (options) => (isOff("up") && (await move(is[0] + 300, is[1])), up(options));
      return done;
    };
    /** What reaches the app of presses and lettings go. */
    const heard = (page: Page): Promise<string[]> =>
      page.evaluate(() => {
        const heard: string[] = ((window as unknown as { heard: string[] }).heard = []);
        for (const kind of ["pointerdown", "pointerup", "click"]) document.addEventListener(kind, ({ clientX }: MouseEventInit) => heard.push(`${kind} ${Math.round(clientX!)}`), true);
        return heard;
      });

    for (const [when, step, nth] of [["before the press", "move", 1], ["with the press", "down", 1], ["while a card is held", "move", 2], ["as it lets go", "up", 1]] as const) {
      test(`a pointer that arrives elsewhere ${when} is sent again, and said`, async (t) => {
        const page = await on.open("board");
        const id = todo();
        await heard(page);
        const { x, width } = (await card(page, id).boundingBox())!;
        const { x: toX, width: toWidth } = (await column(page, "doing").boundingBox())!;
        const { mock } = t.mock.method(console, "log", () => {});
        goesOff(step, (now) => now === nth);
        await drag(page, card(page, id), column(page, "doing"));
        await column(page, "doing").locator(`[data-id="${id}"]`).waitFor();
        assert.equal(mock.callCount(), 1);
        assert.match(String(mock.calls[0]!.arguments[0]), /^the Mac moved the pointer: sent to .*, and the page was told of \d/);
        const told = await page.evaluate(() => (window as unknown as { heard: string[] }).heard);
        assert.deepEqual(told.filter((one) => !one.startsWith("click")), [`pointerdown ${Math.round(x + width / 2)}`, `pointerup ${Math.round(toX + toWidth / 2)}`], "one press and one letting go, each in its place");
      });
    }

    test("a pointer that arrives elsewhere every time fails, and says why", async (t) => {
      const page = await on.open("board");
      const { mock } = t.mock.method(console, "log", () => {});
      goesOff("move", () => true);
      await assert.rejects(drag(page, card(page, todo()), column(page, "doing")), /the Mac moved the pointer: sent to .* told of/);
      assert.equal(mock.callCount(), 3, "it was sent four times");
    });

    test("a drag that the page ignores fails the first time", async (t) => {
      const page = await on.open("board");
      const { mock } = t.mock.method(console, "log", () => {});
      await page.evaluate(() => document.addEventListener("pointerdown", (event) => event.stopPropagation(), true));
      const done = goesOff("move", () => false);
      await assert.rejects(drag(page, card(page, todo()), column(page, "doing")), /the drag has begun/);
      assert.deepEqual([done, mock.callCount()], [{ move: 2, down: 1, up: 0 }, 0]);
    });

    test("a press after a locator's own step is where that was, and nothing is made again", async (t) => {
      const page = await on.open("board");
      const { mock } = t.mock.method(console, "log", () => {});
      await page.mouse.move(5, 5);
      await card(page, todo()).hover();
      await heard(page);
      const done = goesOff("move", () => false);
      await page.mouse.down();
      await page.mouse.up();
      const { x, width } = (await card(page, todo()).boundingBox())!;
      const [press] = await page.evaluate(() => (window as unknown as { heard: string[] }).heard);
      assert.ok(Math.abs(Number(press!.split(" ")[1]) - x - width / 2) < 2, press);
      assert.deepEqual([done, mock.callCount()], [{ move: 0, down: 1, up: 1 }, 0]);
    });
  });
}
