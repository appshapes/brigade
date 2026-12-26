// The app in a browser with no window, on the stand-in: what every test of the page needs.

import assert from "node:assert/strict";
import { chromium, firefox, webkit, type Browser, type BrowserContext, type BrowserContextOptions, type Locator, type Page, type Request } from "playwright-core";
import { build, type Built } from "../build.ts";
import type { Board, Whole } from "../standin/board.ts";
import { standIn, TEAMS, type Options, type StandIn } from "../standin/server.ts";
import { hasEnded } from "../src/core/view.ts";

export const KINDS = { chromium, firefox, webkit };
type Kind = keyof typeof KINDS;
/** The browsers a test is to open, in the order they are named: `BROWSERS=chromium` is one of the three alone. */
export const BROWSERS = (process.env.BROWSERS ? process.env.BROWSERS.split(",") : Object.keys(KINDS)).filter((name): name is Kind => name in KINDS);
let built: Promise<Built> | undefined;

/** Has an error say more. Node prints of a failed test the stack alone, which was written with the message as it was at first. */
export function saysToo(error: Error, more: string): void {
  error.message += `\n${more}`;
  error.stack += `\n${more}`;
}

/** Runs in the page: says when it asks for a lock, has it and lets it go. */
function tellsOfLocks(): void {
  // An empty page has none.
  if (!("locks" in navigator)) return;
  const { locks } = navigator;
  const asks = locks.request.bind(locks) as (name: string, ...rest: unknown[]) => Promise<unknown>;
  locks.request = ((name: string, ...rest: unknown[]) => {
    const run = rest.pop() as (lock: Lock | null) => unknown;
    console.debug("asks for its lock");
    const over = asks(name, ...rest, async (lock: Lock | null) => {
      console.debug(lock ? "has its lock" : "has no lock");
      try {
        return await run(lock);
      } finally {
        console.debug("lets its lock go");
      }
    });
    over.catch(() => console.debug("is turned away from its lock"));
    return over;
  }) as typeof locks.request;
}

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
    await session.context.addInitScript(tellsOfLocks);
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

  /** What each page asked and had answered, and what it said of its lock: kept here, because a page that hangs answers nothing. */
  private record: [at: number, what: string][] = [];

  private watch(page: Page): void {
    const nth = this.context.pages().length;
    const note = (what: string) => void this.record.push([Date.now(), `page ${nth} ${what}`]);
    const calledBy = (request: Request) => `${request.method()} ${new URL(request.url()).pathname.split("/").slice(-2).join("/")}`;
    page.on("request", (request) => note(`asks ${calledBy(request)}`));
    page.on("requestfinished", (request) => note(`has ${calledBy(request)}`));
    page.on("requestfailed", (request) => note(`has not ${calledBy(request)}: ${request.failure()?.errorText}`));
    page.on("framenavigated", () => note("is the new document"));
    page.on("domcontentloaded", () => note("DOMContentLoaded"));
    page.on("load", () => note("load"));
    page.on("console", (message) => message.type() === "debug" && note(message.text()));
    page.setDefaultTimeout(HANG);
    page.setDefaultNavigationTimeout(LOADS);
    page.on("pageerror", (error) => this.faults.push(`${error.stack}`));
    page.on("console", (message) => {
      // A request that the test had refused or lost is told by the browser as well.
      // Firefox says of every long list that is drawn in parts that its places follow the scrolling.
      // It says so too of a font that was still on its way when the page was left (NS_BINDING_ABORTED). One that is not there has another status.
      // What Playwright does in Firefox is told of as well, from an address of its own.
      if (["error", "warning"].includes(message.type()) && !/Failed to load resource|scroll-linked positioning|chrome:\/\/juggler|downloadable font: download failed .*status=2152398850\b/.test(message.text())) this.faults.push(message.text());
    });
    page.on("request", (request) => {
      if (!request.url().startsWith(this.server.address) && !request.url().startsWith("data:")) this.faults.push(`asked elsewhere: ${request.url()}`);
    });
  }

  async end(): Promise<void> {
    // The server waits for every request that is still open.
    for (const context of [this.context, ...this.others]) {
      // A request that a test holds in its hands may be under way still.
      for (const page of context.pages()) await page.unrouteAll({ behavior: "ignoreErrors" });
      await context.close();
    }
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
    return structuredClone(items.filter((item) => !item.kind && !hasEnded(item) && fits(item))[0]!);
  }

  async open(path = "board", team: string = TEAMS.ours, page = this.page): Promise<Page> {
    const from = Date.now();
    this.record.push([from, `goes to ${path}`]);
    // Now and then a page in WebKit never ends loading, and nobody knows yet what it waits for (work item 616).
    await page.goto(`${this.server.address}/app/${team}/${path}`).catch((error: Error) => {
      const said = this.record.slice(-120).map(([at, what]) => `  ${at - from} ms: ${what}`);
      saysToo(error, [`In all the pages of the test, before it and since:`, ...said, `At the server and not answered: ${this.server.open().join(", ") || "nothing"}`].join("\n"));
      throw error;
    });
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

/**
 * Holds the answers to the acts that come from now on, until what this gives is called. Where a test does something while an act is
 * on its way, it says itself when the answer comes: a busy machine takes longer for that than any time a test could name.
 */
export function hold({ server: { switches } }: Session): () => void {
  let go = () => {};
  const held = new Promise<void>((over) => (go = over));
  switches.held = held;
  return () => {
    if (switches.held === held) switches.held = undefined;
    go();
  };
}

/** Waits until it is so, and says what never was. */
export async function until(isSo: () => boolean | Promise<boolean>, what: string): Promise<void> {
  const end = Date.now() + HANG;
  while (!(await isSo())) {
    if (Date.now() > end) assert.fail(`never: ${what}`);
    await new Promise((over) => setTimeout(over, 10));
  }
}

/** Waits until no text is stored in the browser. A tab that is signed out is loaded anew, and cannot be asked in that moment. */
export const nothingStored = (page: Page): Promise<void> =>
  until(() => page.evaluate(() => !Object.keys(localStorage).some((name) => name.startsWith("brigade-drafts "))).catch(() => false), "nothing stored");

/** Has the page leave these texts behind when it goes, as one does that went in the middle of something. */
export const leavesBehind = (page: Page, writer: string, drafts: [key: string, draft: object][]): Promise<void> =>
  page.evaluate((stored) => {
    const name = sessionStorage.getItem("brigade-page")!;
    addEventListener("pagehide", () => localStorage.setItem(name, stored));
  }, JSON.stringify({ writer, choices: [], acts: [], left: [], drafts: drafts.map((draft) => [...draft, Date.now()]) }));

/** Goes to something with Tab alone, as somebody without a mouse does. On a Mac, Safari goes to links and buttons with Option too. */
export async function tabTo(page: Page, to: Locator, way: "Tab" | "Shift+Tab" = "Tab"): Promise<void> {
  const isSafari = process.platform === "darwin" && page.context().browser()?.browserType().name() === "webkit";
  const key = isSafari ? `Alt+${way}` : way;
  await to.waitFor();
  for (let presses = 0; presses < 200; presses++) {
    if (await to.evaluate((element) => element === document.activeElement)) return;
    await page.keyboard.press(key);
  }
  assert.fail(`Tab never comes to ${to}`);
}

/** Where the page was told of the pointer last. */
type Told = { told?: [x: number, y: number] | undefined };

/** Waits until no card is on its way any more. What is in a list already begins to move with the next frame. */
export const atRest = (page: Page): Promise<void> =>
  until(() => page.evaluate(async () => {
    for (let frames = 0; frames < 2; frames++) await new Promise(requestAnimationFrame);
    return document.getAnimations().every(({ playState, effect }) => playState !== "running" || !(effect as KeyframeEffect).target?.closest("#main li"));
  }), "every card at rest");

/**
 * Presses `from`, moves to `to` and lets go there, or not. No step is made again because the app did not do what it should:
 * that fails at once. But a WebKit with no window, on a Mac, has told the page of a pointer hundreds of points from where the
 * test had sent it, in the moment somebody at that Mac went to another desktop. So every step is held against what the page
 * was told, and one that arrived elsewhere is made again, at most three times, and said.
 */
export async function drag(page: Page, from: Locator, to: Locator, drop: boolean | "above" | "below" = true): Promise<void> {
  // Nobody grips a card that is still on its way: its place is read once none is, and those that make room move as well.
  await atRest(page);
  await page.evaluate(() => {
    const here = window as Told;
    if ("told" in here) return;
    here.told = undefined;
    for (const kind of ["pointermove", "pointerdown", "pointerup"] as const) addEventListener(kind, ({ clientX, clientY }) => (here.told = [clientX, clientY]), true);
  });
  let elsewhere = 0;
  /** Whether the page was told of the place that the pointer was sent to. */
  const arrives = async (x: number, y: number, send: () => Promise<void>): Promise<boolean> => {
    await page.evaluate(() => void ((window as Told).told = undefined));
    await send();
    const told = await page.evaluate(async ([x, y]) => {
      const here = window as Told;
      const isThere = () => !!here.told && Math.hypot(here.told[0] - x!, here.told[1] - y!) < 2;
      for (const end = performance.now() + 500; !isThere() && performance.now() < end;) await new Promise((over) => setTimeout(over, 10));
      return isThere() ? undefined : here.told ?? null;
    }, [x, y]);
    if (told === undefined) return true;
    assert.ok(told, `the page was told of no pointer at ${x}, ${y}`);
    const said = `the Mac moved the pointer: sent to ${x}, ${y}, and the page was told of ${told.join(", ")}`;
    assert.ok(++elsewhere <= 3, said);
    console.log(said);
    return false;
  };
  const start = (await from.boundingBox())!;
  const [x, y] = [start.x + start.width / 2, start.y + 12];
  for (let isPressed = false; !isPressed;) {
    // A pointer that is there already would tell of nothing.
    await page.mouse.move(x, y - 6);
    if (!(await arrives(x, y, () => page.mouse.move(x, y)))) continue;
    assert.ok(await from.evaluate((element) => element.matches(":hover")), "the pointer is on what is dragged");
    isPressed = await arrives(x, y, () => page.mouse.down());
    if (!isPressed) await page.mouse.up();
  }
  const end = (await to.boundingBox())!;
  const [toX, toY] = [end.x + end.width / 2, end.y + (drop === "above" ? 4 : drop === "below" ? end.height - 4 : Math.min(end.height / 2, 300))];
  while (!(await arrives(toX, toY, () => page.mouse.move(toX, toY, { steps: 8 }))));
  assert.ok(await page.locator("html.dragging, .dragged").count(), "the drag has begun");
  // What is let go elsewhere is let go: there is nothing to make again.
  if (drop) assert.ok(await arrives(toX, toY, () => page.mouse.up()), "the pointer let go where it was sent");
}
