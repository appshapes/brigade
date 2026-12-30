// What the tests of the page stand on: a drag that fails for the app's faults and for no others.

import assert from "node:assert/strict";
import { after, afterEach, before, beforeEach, describe, test } from "node:test";
import type { Browser, Page } from "playwright-core";
import { BROWSERS, card, column, drag, KINDS, Session } from "./browser.ts";
import { placeOf } from "./letters.ts";
import { canStray, ownMouse, patience } from "./pointer.ts";

// These move the pointer themselves, and count how often.
delete process.env.STRAYS;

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
    /**
     * Holds how often it is said that the pointer was elsewhere. Where the Mac can move it too, a strayed one of its own can be said beside the test's, or in its
     * place. The test's are 300 points aside of where they were sent.
     */
    const isSaid = (mock: { calls: { arguments: unknown[] }[] }, times: number, why?: string) => {
      const all = mock.calls.map(({ arguments: [said] }) => String(said));
      const mine = all.filter((said) => {
        const [x, y, x2, y2] = [...said.matchAll(/-?\d+(?:\.\d+)?/g)].map(Number);
        return /^the Mac moved the pointer: sent to .*, and the page was told of -?\d/.test(said) && Math.abs(x2! - x! - 300) < 2 && Math.abs(y2! - y!) < 2;
      });
      assert.ok(canStray(name) ? mine.length <= times && times <= all.length : all.length === times && mine.length === times, `${why ?? "said"}: ${all.length} times and not ${times}: ${all.join("; ")}`);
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
        const { x, width } = await placeOf(card(page, id));
        const { x: toX, width: toWidth } = await placeOf(column(page, "doing"));
        const { mock } = t.mock.method(console, "log", () => {});
        await page.mouse.move(5, 5);
        goesOff(step, (now) => now === nth);
        await drag(page, card(page, id), column(page, "doing"));
        await column(page, "doing").locator(`[data-id="${id}"]`).waitFor();
        isSaid(mock, 1);
        const told = await page.evaluate(() => (window as unknown as { heard: string[] }).heard);
        assert.deepEqual(told.filter((one) => !one.startsWith("click")), [`pointerdown ${Math.round(x + width / 2)}`, `pointerup ${Math.round(toX + toWidth / 2)}`], "one press and one letting go, each in its place");
      });
    }

    test("a pointer that arrives elsewhere every time fails, and says why", async (t) => {
      const page = await on.open("board");
      const { mock } = t.mock.method(console, "log", () => {});
      await page.mouse.move(5, 5);
      goesOff("move", () => true);
      const was = { ...patience };
      t.after(() => void Object.assign(patience, was));
      Object.assign(patience, { is: 1000, most: 1000 });
      await assert.rejects(drag(page, card(page, todo()), column(page, "doing")), /the Mac moved the pointer: sent to .* told of/);
      isSaid(mock, 1, "it was sent again, once in all that time, because the pointer was never steady");
    });

    test("a drag that the page ignores fails the first time", async (t) => {
      const page = await on.open("board");
      const { mock } = t.mock.method(console, "log", () => {});
      await page.evaluate(() => document.addEventListener("pointerdown", (event) => event.stopPropagation(), true));
      await page.mouse.move(5, 5);
      const done = goesOff("move", () => false);
      await assert.rejects(drag(page, card(page, todo()), column(page, "doing")), /the drag has begun/);
      isSaid(mock, 0);
      // Where the Mac moved the pointer meanwhile there were more steps, and what the test is about is that the drag failed.
      if (mock.callCount() === 0) assert.deepEqual(done, { move: 2, down: 1, up: 0 });
    });
  });
}
