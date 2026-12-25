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
  private others: BrowserContext[] = [];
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

  /** A page in a browser that is another person's: it shares nothing with this one but the board. */
  async another(context: BrowserContextOptions = {}): Promise<Page> {
    const other = await this.browser.newContext({ viewport: { width: 1440, height: 900 }, ...context });
    this.others.push(other);
    other.on("page", (page) => this.watch(page));
    return other.newPage();
  }

  private watch(page: Page): void {
    page.setDefaultTimeout(HANG);
    page.setDefaultNavigationTimeout(LOADS);
    page.on("pageerror", (error) => this.faults.push(`${error.stack}`));
    page.on("console", (message) => {
      // A request that the test had refused or lost is told by the browser as well.
      // Firefox says of every long list that is drawn in parts that its places follow the scrolling.
      if (["error", "warning"].includes(message.type()) && !/Failed to load resource|scroll-linked positioning/.test(message.text())) this.faults.push(message.text());
    });
    page.on("request", (request) => {
      if (!request.url().startsWith(this.server.address) && !request.url().startsWith("data:")) this.faults.push(`asked elsewhere: ${request.url()}`);
    });
  }

  async end(): Promise<void> {
    // The server waits for every request that is still open.
    for (const context of [this.context, ...this.others]) await context.close();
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

  /** The first open work item that fits, whose card is in sight, as it is now: what happens to it later is `there`'s to say. */
  some(fits: (item: Whole) => boolean, team?: string): Whole {
    const items = [...this.board(team).held.values()].map(({ whole }) => whole);
    return structuredClone(items.filter((item) => !item.kind && !item.closed && fits(item))[0]!);
  }

  async open(path = "board", team: string = TEAMS.ours, page = this.page): Promise<Page> {
    await page.goto(`${this.server.address}/app/${team}/${path}`);
    await page.locator("#main").waitFor({ timeout: LOADS });
    return page;
  }
}

export const card = (page: Page, id: string): Locator => page.locator(`#main [data-id="${id}"]`);
export const column = (page: Page, list: string): Locator => page.locator(`section[data-list="${list}"]`);
export const panel = (page: Page): Locator => page.locator(".beside");
export const dialog = (page: Page): Locator => page.locator("dialog[open]");

/** The line that waits at Home. On a slow machine Home is there before it, and says that something came. */
export async function waiting(page: Page, text: string | RegExp): Promise<Locator> {
  const line = page.getByRole("region", { name: "Waits for you" }).getByText(text);
  const came = page.locator(".late button");
  await until(async () => {
    if ((await line.count()) > 0) return true;
    if ((await came.count()) > 0) await came.click();
    return false;
  }, `${text} at Home`);
  return line;
}

/** Writes a text of the open work item, and leaves the cursor at its end. */
export async function edit(page: Page, text: string, field: "Title" | "Description" = "Description"): Promise<Locator> {
  if (field === "Title") await panel(page).getByRole("heading", { level: 1 }).click();
  else await panel(page).getByRole("button", { name: "Edit", exact: true }).click();
  const box = panel(page).getByRole("textbox", { name: field });
  await box.fill(text);
  return box;
}

/** What is chosen for a new work item: a chip of the form, and in what it opens the option. */
export async function choose(page: Page, chip: string, option: string | RegExp): Promise<void> {
  await dialog(page).getByRole("button", { name: new RegExp(`^${chip}: `) }).click();
  await dialog(page).last().getByRole("option", { name: option }).first().click();
}
export const chip = (page: Page, name: string): Locator => dialog(page).first().getByRole("button", { name: new RegExp(`^${name}: `) });

/** How long a page has to load. It ends a test that hangs: a busy machine takes more than ten seconds for one in Firefox. */
export const LOADS = 60_000;
/**
 * How long a test waits for what never comes on a page that is there. It is less than what the app itself falls back on: an act
 * is sent again after 20 seconds with no answer, a text is kept after 30, and a tab that hears nothing asks for itself after 40.
 * A longer wait would see those, and miss that what comes before them is broken.
 */
export const HANG = 15_000;

/** Waits until it is so, and says what never was. */
export async function until(isSo: () => boolean | Promise<boolean>, what: string): Promise<void> {
  const end = Date.now() + HANG;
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

/** Drags with the mouse in steps, as a hand does: to the middle of something, or to its upper or its lower part. */
export async function drag(page: Page, from: Locator, to: Locator, drop: boolean | "above" | "below" = true): Promise<void> {
  // Nobody grips a card that is still on its way: its place is read once none is, and those that make room move as well. And
  // WebKit on a Mac has told the page of a pointer a screen's width beside this one, in several browsers at once: probably while
  // somebody went to another desktop. So the press waits until the pointer is there.
  await until(async () => {
    const start = (await from.boundingBox())!;
    await page.mouse.move(start.x + start.width / 2, start.y + 12);
    return from.evaluate((element) => element.matches(":hover") && document.getAnimations().every(({ playState, effect }) =>
      playState !== "running" || !(effect as KeyframeEffect).target?.closest("#main li")));
  }, "the pointer on what is dragged");
  const end = (await to.boundingBox())!;
  await page.mouse.down();
  const down = drop === "above" ? 4 : drop === "below" ? end.height - 4 : Math.min(end.height / 2, 300);
  await page.mouse.move(end.x + end.width / 2, end.y + down, { steps: 8 });
  if (drop) await page.mouse.up();
}
