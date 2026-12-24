// The app in a browser with no window, on the stand-in: what every test of the page needs.

import assert from "node:assert/strict";
import { chromium, firefox, webkit, type Browser, type BrowserContext, type BrowserContextOptions, type Locator, type Page } from "playwright-core";
import { build, type Built } from "../build.ts";
import type { Board, Whole } from "../standin/board.ts";
import { standIn, TEAMS, type Options, type StandIn } from "../standin/server.ts";

export const KINDS = { chromium, firefox, webkit };
/** The browsers a test is to open: `BROWSERS=chromium` is one of the three alone. */
export const BROWSERS = Object.keys(KINDS).filter((name) => !process.env.BROWSERS || process.env.BROWSERS.split(",").includes(name)) as (keyof typeof KINDS)[];
let built: Promise<Built> | undefined;

/** One server and one browser session, with nothing left of any other test's. */
export class Session {
  server!: StandIn;
  browser!: Browser;
  context!: BrowserContext;
  page!: Page;
  /** What a page said went wrong: every test ends by finding nothing here. */
  faults: string[] = [];

  static async start(options: Options & { browser?: Browser; context?: BrowserContextOptions } = {}): Promise<Session> {
    const session = new Session();
    built ??= build();
    session.server = await standIn({ built: await built, ...options });
    session.browser = options.browser ?? (await chromium.launch());
    session.context = await session.browser.newContext({ viewport: { width: 1440, height: 900 }, ...options.context });
    session.context.on("page", (page) => session.watch(page));
    session.page = await session.context.newPage();
    return session;
  }

  private watch(page: Page): void {
    page.setDefaultTimeout(10_000);
    page.on("pageerror", (error) => this.faults.push(`${error.stack}`));
    page.on("console", (message) => {
      // A request that the test had refused or lost is told by the browser as well.
      if (["error", "warning"].includes(message.type()) && !/Failed to load resource/.test(message.text())) this.faults.push(message.text());
    });
    page.on("request", (request) => {
      if (!request.url().startsWith(this.server.address) && !request.url().startsWith("data:")) this.faults.push(`asked elsewhere: ${request.url()}`);
    });
  }

  async end(): Promise<void> {
    await this.context.close();
    await this.server.close();
    assert.deepEqual(this.faults, []);
  }

  board(team: string = TEAMS.ours): Board {
    return this.server.boards.get(team)!;
  }

  /** A work item as the server has it. */
  there(id: string, team?: string): Whole {
    return this.board(team).held.get(id)!.whole;
  }

  /** The newest open work item that fits, as it is now: what happens to it later is `there`'s to say. */
  some(fits: (item: Whole) => boolean, team?: string): Whole {
    const items = [...this.board(team).held.values()].map(({ whole }) => whole);
    return structuredClone(items.filter((item) => !item.kind && !item.closed && fits(item)).at(-1)!);
  }

  async open(path = "board", team: string = TEAMS.ours, page = this.page): Promise<Page> {
    await page.goto(`${this.server.address}/app/${team}/${path}`);
    await page.locator("#main").waitFor();
    return page;
  }
}

export const card = (page: Page, id: string): Locator => page.locator(`#main [data-id="${id}"]`);
export const column = (page: Page, list: string): Locator => page.locator(`section[data-list="${list}"]`);
export const panel = (page: Page): Locator => page.locator(".beside");
export const dialog = (page: Page): Locator => page.locator("dialog[open]");

/** Waits until it is so, and says what never was. */
export async function until(isSo: () => boolean | Promise<boolean>, what: string): Promise<void> {
  const end = Date.now() + 10_000;
  while (!(await isSo())) {
    if (Date.now() > end) assert.fail(`never: ${what}`);
    await new Promise((over) => setTimeout(over, 10));
  }
}

/** Goes to something with Tab alone, as somebody without a mouse does. */
export async function tabTo(page: Page, to: Locator, key = "Tab"): Promise<void> {
  await to.waitFor();
  for (let presses = 0; presses < 200; presses++) {
    if (await to.evaluate((element) => element === document.activeElement)) return;
    await page.keyboard.press(key);
  }
  assert.fail(`Tab never comes to ${to}`);
}

/** Drags with the mouse in steps, as a hand does. */
export async function drag(page: Page, from: Locator, to: Locator, drop = true): Promise<void> {
  const [start, end] = [(await from.boundingBox())!, (await to.boundingBox())!];
  await page.mouse.move(start.x + start.width / 2, start.y + 12);
  await page.mouse.down();
  await page.mouse.move(end.x + end.width / 2, end.y + Math.min(end.height / 2, 300), { steps: 8 });
  if (drop) await page.mouse.up();
}
