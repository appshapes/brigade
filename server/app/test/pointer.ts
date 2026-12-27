// The mouse of the tests' pages. A WebKit with no window, on a Mac, has told its page of a pointer hundreds of points from where the test had
// sent it, in the moment somebody at that Mac went to another desktop (work items 607 and 630). A press or a hover by a locator is held
// against what it hits by Playwright itself, and made again. What goes through `page.mouse` is held here: what the page is told of another
// place is kept from the app, and the step is made again, and that is said. It is made again once the pointer is steady, because two changes
// of desktop in a row take about two seconds (work item 637), and it fails when it has not arrived after `patience`. A step that arrives
// is never made again, whatever the app does of it. It arrives when the page hears its own event (a press is no move) at the place it was sent to.

import assert from "node:assert/strict";
import type { Locator, Mouse, Page } from "playwright-core";

type Point = [x: number, y: number];
interface Heard {
  /** The way on which the pointer is sent now. Nothing: whatever comes is kept from the app. None: whatever comes is right. */
  way?: [from: Point, to: Point] | "nothing" | undefined;
  /** The event that says that the step arrived where it was sent, and not merely on its way. */
  by?: string | undefined;
  /** Where the page was told of by that event, and elsewhere. */
  told?: Point | undefined;
  elsewhere?: Point | undefined;
  /** Where the app was last told of, by whatever sent it there. */
  last?: Point | undefined;
  /** Where the page was last told of while everything is kept from the app. */
  kept?: Point | undefined;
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
      if (way !== "nothing" && isOn(way, at)) {
        if (kind === heard.by && Math.hypot(way[1][0] - at[0], way[1][1] - at[1]) < 2) heard.told = at;
        return void (heard.last = at);
      }
      if (way !== "nothing") {
        heard.elsewhere = at;
        // A pointer that went on elsewhere is not there any more; a press that arrived was one.
        if (heard.by === "pointermove") heard.told = undefined;
      } else if (kind === "pointermove") heard.kept = at;
      event.preventDefault();
      event.stopImmediatePropagation();
    }, true);
}

/** How long a step is made again and again until it arrives, in milliseconds. A test of a pointer that never does may have less of it. */
export const patience = { is: 8000 };
/** How long the page is told of the right places, one after the other, before the pointer counts as steady. */
const STEADY = 300;
/** The mouse as Playwright has it, under the one that is held against the page. */
const own = new WeakMap<Page, Pick<Mouse, "move" | "down" | "up">>();
export const ownMouse = (page: Page): Pick<Mouse, "move" | "down" | "up"> => own.get(page)!;

/** Where a page's mouse sent the pointer last. None once a locator has moved it, which only Playwright knows where to. */
const sent = new WeakMap<Page, Point>();
const MOVES = ["check", "click", "dblclick", "dragTo", "hover", "setChecked", "tap", "uncheck"] as const;
let isTold = false;
/** Has every locator say that it moves the pointer. */
function hearLocators(page: Page): void {
  if (isTold) return;
  isTold = true;
  const all = Object.getPrototypeOf(page.locator("html")) as Record<string, (this: Locator, ...args: unknown[]) => Promise<void>>;
  for (const name of MOVES) {
    const does = all[name]!;
    all[name] = async function (...args) {
      sent.delete(this.page());
      return does.apply(this, args);
    };
  }
}

/** Holds every step of a page's mouse against what the page is told. */
export function steady(page: Page): void {
  const { mouse } = page;
  const raw = { move: mouse.move.bind(mouse), down: mouse.down.bind(mouse), up: mouse.up.bind(mouse) };
  own.set(page, raw);
  hearLocators(page);

  /** Where the pointer is by what the page was told. Nothing when it was told of none. */
  const stands = (): Promise<Point | undefined> =>
    // A page that a test opened by itself has it only from now on.
    page.evaluate(hearsThePointer).then(() => page.evaluate(() => (window as Hears).pointerHeard!.last)).catch(() => undefined);
  /** Does something while the page takes only what is on this way, and gives what it was told: nothing when the page has gone. */
  const heardOf = async (way: Heard["way"], by: string | undefined, send: () => Promise<void>, waits: number): Promise<Heard | undefined> => {
    await page.evaluate(([way, by]) => void Object.assign((window as Hears).pointerHeard!, { way, by, told: undefined, elsewhere: undefined }), [way, by] as const).catch(() => {});
    await send();
    // The page's own clock may stand, by a test's will.
    for (const end = Date.now() + waits; Date.now() < end; await new Promise((over) => setTimeout(over, 10)))
      if (await page.evaluate(() => { const heard = (window as Hears).pointerHeard; return !heard?.way || !!heard.told || !!heard.elsewhere; }).catch(() => true)) break;
    return page.evaluate(() => {
      const heard = (window as Hears).pointerHeard;
      // Another page is there by now.
      if (!heard?.way) return undefined;
      const { told, elsewhere } = heard;
      heard.way = undefined;
      return { told, elsewhere };
    }).catch(() => undefined);
  };
  const saying = (to: Point, told: Point | undefined) => `the Mac moved the pointer: sent to ${to.join(", ")}, and the page was told of ${told?.join(", ") ?? "none"}`;
  /**
   * Takes a press or a letting go back, if there is one, and sends the pointer to and fro at its place until the page has been told of nothing
   * else for a while, or until `end`. The app hears of none of it. The pointer is then at the place, or beside it for a move, which can be heard from there.
   */
  const steadies = (to: Point, end: number, back?: () => Promise<void>): Promise<unknown> => {
    const near: Point = [to[0], beside(to[1])];
    return heardOf("nothing", undefined, async () => {
      /** Whether the page is told of just this place soon. When the page has gone, or another one is there, nothing is waited for. */
      const isHeard = async (at: Point): Promise<boolean> => {
        await page.evaluate(() => void ((window as Hears).pointerHeard!.kept = undefined)).catch(() => {});
        await raw.move(...at);
        for (const until = Date.now() + 250; Date.now() < until; await new Promise((over) => setTimeout(over, 10))) {
          const kept = await page.evaluate(() => { const heard = (window as Hears).pointerHeard; return heard?.way ? heard.kept : "gone"; }).catch(() => "gone" as const);
          if (kept) return kept === "gone" || isSame(kept, at);
        }
        return false;
      };
      await back?.();
      for (let since = Date.now(); Date.now() - since < STEADY && Date.now() < end; )
        if (!(await isHeard(near)) || !(await isHeard(to))) since = Date.now();
      if (!back) await raw.move(...near);
    }, 0);
  };
  /** Makes a step until it arrives. `back` takes back a press, or a letting go, that went elsewhere: the app hears of neither. */
  const arrives = async (from: Point, to: Point, by: string, send: () => Promise<void>, back?: () => Promise<void>): Promise<void> => {
    let begins = from;
    for (const end = Date.now() + patience.is; ; ) {
      const heard = await heardOf([begins, to], by, send, 500);
      if (!heard || heard.told) return;
      const said = saying(to, heard.elsewhere);
      assert.ok(Date.now() < end, said);
      console.log(said);
      // A pointer that is there already tells of nothing, so it comes from beside.
      begins = back ? to : [to[0], beside(to[1])];
      await steadies(to, end, back);
    }
  };
  const beside = (y: number) => (y < 6 ? y + 6 : y - 6);
  const isSame = (one: Point, other: Point) => Math.hypot(one[0] - other[0], one[1] - other[1]) < 2;
  const isInside = ([x, y]: Point) => {
    const size = page.viewportSize();
    return !size || (x >= 0 && y >= 0 && x < size.width && y < size.height);
  };
  /** Brings a pointer back that the Mac moved while it rested where this mouse had sent it. */
  const comesBack = async (is: Point): Promise<void> => {
    const at = await stands();
    if (!at || isSame(is, at)) return;
    console.log(saying(is, at));
    const near: Point = [is[0], beside(is[1])];
    await heardOf("nothing", undefined, () => raw.move(...near), 0);
    await arrives(near, is, "pointermove", () => raw.move(...is));
  };
  mouse.move = async (x, y, options) => {
    const to: Point = [x, y];
    const is = sent.get(page);
    sent.set(page, to);
    // Of a pointer beside the page the page is told nothing, and of one that is there already neither.
    if (!isInside(to)) return raw.move(x, y, options);
    if (is && isSame(is, to)) return raw.move(x, y, options).then(() => comesBack(to));
    let from = is ?? (await stands());
    if (from && isSame(from, to)) return raw.move(x, y, options);
    if (!from) {
      // A locator can have been the last, on the page before: where it comes from is not known, and is made known.
      from = [x, beside(y)];
      await heardOf("nothing", undefined, () => raw.move(...from!), 0);
    }
    await arrives(from, to, "pointermove", () => raw.move(x, y, options));
  };
  /** A press, or a letting go, where this mouse is. After a locator's own step, and beside the page, it is made and not held. */
  const presses = async (by: string, send: () => Promise<void>, back: () => Promise<void>): Promise<void> => {
    const is = sent.get(page);
    if (!is || !isInside(is)) return send();
    await comesBack(is);
    await arrives(is, is, by, send, back);
  };
  mouse.down = (options) => presses("pointerdown", () => raw.down(options), () => raw.up(options));
  mouse.up = (options) => presses("pointerup", () => raw.up(options), () => raw.down(options));
  // `dblclick` is this one with a count of two.
  mouse.click = async (x, y, { button = "left", clickCount = 1, delay = 0 } = {}) => {
    await mouse.move(x, y);
    for (let nth = 1; nth <= clickCount; nth++) {
      await mouse.down({ button, clickCount: nth });
      if (delay) await new Promise((over) => setTimeout(over, delay));
      await mouse.up({ button, clickCount: nth });
    }
  };
}
