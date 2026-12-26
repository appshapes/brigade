// The mouse of the tests' pages. A WebKit with no window, on a Mac, has told its page of a pointer hundreds of points from where the test had
// sent it, in the moment somebody at that Mac went to another desktop (work items 607 and 630). A press or a hover by a locator is held
// against what it hits by Playwright itself, and made again. What goes through `page.mouse` is held here: what the page is told of another
// place is kept from the app, and the step is made again, at most three times, and said. A step that arrives is never made again,
// whatever the app does of it.

import assert from "node:assert/strict";
import type { Mouse, Page } from "playwright-core";

type Point = [x: number, y: number];
interface Heard {
  /** The way on which the pointer is sent now. Nothing: whatever comes is kept from the app. None: whatever comes is right. */
  way?: [from: Point, to: Point] | "nothing" | undefined;
  /** Where the page was last told of on that way, and elsewhere. */
  told?: Point | undefined;
  elsewhere?: Point | undefined;
  /** Where the app was last told of, by whatever sent it there. */
  last?: Point | undefined;
}
type Hears = Window & { pointerHeard?: Heard };

/** Runs in the page, before anything of the app: hears where the pointer is, and keeps from the app what the test did not send. */
export function hearsThePointer(): void {
  const here = window as Hears;
  if (here.pointerHeard) return;
  const heard: Heard = (here.pointerHeard = {});
  const isOn = ([[x1, y1], [x2, y2]]: [Point, Point], [x, y]: Point): boolean => {
    const [dx, dy] = [x2 - x1, y2 - y1];
    const part = Math.min(1, Math.max(0, ((x - x1) * dx + (y - y1) * dy) / (dx * dx + dy * dy || 1)));
    return Math.hypot(x1 + part * dx - x, y1 + part * dy - y) < 2;
  };
  const kinds = ["move", "down", "up", "over", "out"].flatMap((kind) => [`pointer${kind}`, `mouse${kind}`]);
  for (const kind of [...kinds, "click", "dblclick"])
    addEventListener(kind, (event) => {
      const { way } = heard;
      const { clientX, clientY, isTrusted } = event as MouseEvent;
      // A key that presses a button makes a click too.
      if (!isTrusted || (kind === "click" && (event as MouseEvent).detail === 0)) return;
      const at: Point = [clientX, clientY];
      if (!way) return void (heard.last = at);
      if (way !== "nothing" && isOn(way, at)) return void (heard.told = heard.last = at);
      if (way !== "nothing") heard.elsewhere = at;
      event.preventDefault();
      event.stopImmediatePropagation();
    }, true);
}

/** How often a step is made again. */
const AGAIN = 3;
/** The mouse as Playwright has it, under the one that is held against the page. */
const own = new WeakMap<Page, Pick<Mouse, "move" | "down" | "up">>();
export const ownMouse = (page: Page): Pick<Mouse, "move" | "down" | "up"> => own.get(page)!;

/** Holds every step of a page's mouse against what the page is told. */
export function steady(page: Page): void {
  const { mouse } = page;
  const raw = { move: mouse.move.bind(mouse), down: mouse.down.bind(mouse), up: mouse.up.bind(mouse) };
  own.set(page, raw);
  /** Where this mouse sent the pointer last. */
  let is: Point | undefined;

  /** Where the pointer is by what the page was told: somebody can have pressed or hovered by a locator since. Nothing when no page is there. */
  const stands = (): Promise<Point | undefined> =>
    // A page that a test opened by itself has it only from now on.
    page.evaluate(hearsThePointer).then(() => page.evaluate(() => (window as Hears).pointerHeard!.last)).catch(() => undefined);
  /** Does something while the page takes only what is on this way, and gives what it was told: nothing when the page has gone. */
  const heardOf = async (way: Heard["way"], send: () => Promise<void>, waits: number): Promise<Heard | undefined> => {
    await page.evaluate((way) => void Object.assign((window as Hears).pointerHeard!, { way, told: undefined, elsewhere: undefined }), way).catch(() => {});
    await send();
    return page.evaluate(async (waits) => {
      const heard = (window as Hears).pointerHeard;
      // Another page is there by now.
      if (!heard?.way) return undefined;
      for (const end = performance.now() + waits; !heard.told && !heard.elsewhere && performance.now() < end;) await new Promise((over) => setTimeout(over, 10));
      const { told, elsewhere } = heard;
      heard.way = undefined;
      return { told, elsewhere };
    }, waits).catch(() => undefined);
  };
  /** Makes a step until it arrives. `back` takes back a press, or a letting go, that went elsewhere: the app hears of neither. */
  const arrives = async (from: Point, to: Point, send: () => Promise<void>, back?: () => Promise<void>): Promise<void> => {
    let begins = from;
    for (let nth = 0; ; nth++) {
      const heard = await heardOf([begins, to], send, 500);
      if (!heard || (heard.told && !heard.elsewhere)) return;
      const said = `the Mac moved the pointer: sent to ${to.join(", ")}, and the page was told of ${heard.elsewhere?.join(", ") ?? "none"}`;
      assert.ok(nth < AGAIN, said);
      console.log(said);
      // A pointer that is there already tells of nothing, so it comes from beside.
      begins = back ? to : [to[0], to[1] - 6];
      await heardOf("nothing", async () => {
        await back?.();
        await raw.move(to[0], to[1] - 6);
        if (back) await raw.move(...to);
      }, 0);
    }
  };
  const isSame = (one: Point, other: Point) => Math.hypot(one[0] - other[0], one[1] - other[1]) < 2;
  const isInside = ([x, y]: Point) => {
    const size = page.viewportSize();
    return !size || (x >= 0 && y >= 0 && x < size.width && y < size.height);
  };
  mouse.move = async (x, y, options) => {
    const to: Point = [x, y];
    const from = (await stands()) ?? is;
    is = to;
    // Of one that is there already, and of one beside the page, the page is told nothing.
    if ((from && isSame(from, to)) || !isInside(to)) return raw.move(x, y, options);
    // Where it comes from on a page that has heard of none is the corner, by Playwright.
    await arrives(from ?? [0, 0], to, () => raw.move(x, y, options));
  };
  /** A press, or a letting go, where this mouse is. One after a locator's own step is where that was, which only Playwright knows. */
  const presses = async (send: () => Promise<void>, back: () => Promise<void>): Promise<void> => {
    const at = await stands();
    if (!is || !at || !isSame(is, at)) return send();
    await arrives(is, is, send, back);
  };
  mouse.down = (options) => presses(() => raw.down(options), () => raw.up(options));
  mouse.up = (options) => presses(() => raw.up(options), () => raw.down(options));
  mouse.click = async (x, y, options) => {
    await mouse.move(x, y);
    await mouse.down(options);
    await mouse.up(options);
  };
}
