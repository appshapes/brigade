// The app in a browser with no window, on the stand-in: what every test of the page needs.

import assert from "node:assert/strict";
import { hearsThePointer, steady } from "./pointer.ts";
import { chromium, firefox, webkit, type Browser, type BrowserContext, type BrowserContextOptions, type Locator, type Page, type Request } from "playwright-core";
import { build, type Built } from "../build.ts";
import type { Board, Whole } from "../standin/board.ts";
import { standIn, TEAMS, type Options, type StandIn } from "../standin/server.ts";
import { hasEnded } from "../src/core/view.ts";
import { holdsMeasures, isHitAt, isWide, placeOf, WIDE } from "./letters.ts";
import { CLOCK, isInEachZone, place } from "./when.ts";

export const KINDS = { chromium, firefox, webkit };
type Kind = keyof typeof KINDS;
/** The browsers a test is to open, in the order they are named: `BROWSERS=chromium` is one of the three alone. */
export const BROWSERS = (process.env.BROWSERS ? process.env.BROWSERS.split(",") : Object.keys(KINDS)).filter((name): name is Kind => name in KINDS);
let built: Promise<Built> | undefined;

/** A browser of somebody's own, in the zone and at the time of these tests. Only what is no test keeps the time of its pages (`withoutTime`). */
export async function newContext(browser: Browser, options: BrowserContextOptions = {}, hasTime = false): Promise<BrowserContext> {
  const context = await browser.newContext({ viewport: { width: 1440, height: 900 }, ...place(), ...options });
  if (!hasTime) await context.addInitScript(withoutTime);
  if (CLOCK) await context.addInitScript(CLOCK);
  if (isWide()) await context.addInitScript(WIDE);
  await context.addInitScript(hearsThePointer);
  context.on("page", steady);
  context.on("page", holdsMeasures);
  return context;
}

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

/**
 * The page hears of another width with its next frame, and only then is its side bar where it belongs (`page/sidebar.ts`). Nobody sees
 * it before, but a test that measures at once would.
 */
function settles(page: Page): void {
  const sets = page.setViewportSize.bind(page);
  page.setViewportSize = async (size) => {
    await sets(size);
    // A page that is not the board's, or is on its way to another, has nothing to wait for.
    const isSettled = () => page.evaluate(() => !document.querySelector(".app") || (document.documentElement.dataset.sideAway === "narrow") === matchMedia("(max-width: 760px)").matches).catch(() => true);
    await until(isSettled, "the side bar where this width has it");
  };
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
    session.context = await newContext(session.browser, options.context);
    session.context.on("page", (page) => session.watch(page));
    await session.context.addInitScript(tellsOfLocks);
    // Nor does the server end a wait for changes by itself: a tab asks anew when it does, and hears then what it was not told.
    for (const board of session.server.boards.values()) {
      const { changes } = board;
      board.changes = (after, seconds, ...rest) => changes.call(board, after, seconds && 3600, ...rest);
    }
    session.page = await session.context.newPage();
    return session;
  }

  /** A page in a browser that is another person's: it shares nothing with this one but the board. */
  async another(context: BrowserContextOptions = {}): Promise<Page> {
    const other = await newContext(this.browser, context);
    this.others.push(other);
    other.on("page", (page) => this.watch(page));
    return other.newPage();
  }

  /** What each page asked and had answered, and what it said of its lock: kept here, because a page that hangs answers nothing. */
  private record: [at: number, what: string][] = [];

  private watch(page: Page): void {
    settles(page);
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
    // Now and then a page in WebKit never ends loading, and nobody knows yet what it waits for (work item 616).
    const goes = page.goto.bind(page);
    page.goto = (url, options) => {
      const from = Date.now();
      note(`goes to ${url}`);
      return goes(url, options).catch((error: Error) => {
        const said = this.record.slice(-120).map(([at, what]) => `  ${at - from} ms: ${what}`);
        saysToo(error, [`In all the pages of the test, before it and since:`, ...said, `At the server and not answered: ${this.server.open().join(", ") || "nothing"}`].join("\n"));
        throw error;
      });
    };
    page.on("pageerror", (error) => this.faults.push(`${error.stack}`));
    page.on("console", (message) => {
      // A request that the test had refused or lost is told by the browser as well.
      // Firefox says of every long list that is drawn in parts that its places follow the scrolling.
      // It says so too of a font that was still on its way when the page was left (NS_BINDING_ABORTED). One that is not there has another status.
      // What Playwright does in Firefox is told of as well, from an address of its own.
      // On a page that is there for long and on which nobody presses anything, Firefox says that it takes its address for a tracker's.
      if (["error", "warning"].includes(message.type()) && !/Failed to load resource|scroll-linked positioning|chrome:\/\/juggler|has been classified as a bounce tracker|downloadable font: download failed .*status=2152398850\b/.test(message.text())) this.faults.push(message.text());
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
    await page.goto(`${this.server.address}/app/${team}/${path}`);
    await page.locator("#main").waitFor({ timeout: LOADS });
    // What is open beside takes the focus a moment after it is drawn: what a test gives the focus before that loses it again.
    if (/^(board|roadmap|timeline|home|search|projects\/\w+)\/\w/.test(path)) await until(() => page.evaluate(() => document.activeElement !== document.body), "the focus on what is open beside");
    return page;
  }
}

export const card = (page: Page, id: string): Locator => page.locator(`#main [data-id="${id}"]`);
export const column = (page: Page, list: string): Locator => page.locator(`section[data-list="${list}"]`);
export const panel = (page: Page): Locator => page.locator(".beside");
export const dialog = (page: Page): Locator => page.locator("dialog[open]");

/** The line that waits at Home. On a slow machine Home is there before it, and says that something came. */
export async function waiting(page: Page, text: string | RegExp): Promise<Locator> {
  const line = page.getByRole("region", { name: "Comments and answers" }).getByText(text);
  const came = page.locator(".late button");
  await until(async () => {
    if ((await line.count()) > 0) return true;
    if ((await came.count()) > 0) await came.click();
    return false;
  }, `${text} at Home`);
  return line;
}

/** Home has kept when it was looked at, a moment after it is drawn: to whoever leaves it before that, nothing is new the next time. */
export const looked = (page: Page): Promise<void> =>
  until(() => page.evaluate(() => Object.keys(localStorage).some((key) => key.startsWith("brigade-looked "))), "the time of the look kept");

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
/**
 * Chooses a radio button or a checkbox by the words beside it, as a person does: it is not seen itself, and takes no pointer. A press
 * with `force` would go where the button stands and nobody would look whether it got there; this one Playwright holds against what it hits.
 */
export async function pick(one: Locator): Promise<void> {
  if (!(await one.isChecked())) await one.locator("xpath=ancestor::label").click();
  assert.ok(await one.isChecked(), "what was pressed is chosen");
}
export const chip = (page: Page, name: string): Locator => dialog(page).first().getByRole("button", { name: new RegExp(`^${name}: `) });

/** How long a page has to load. It ends a test that hangs: a busy machine takes more than ten seconds for one in Firefox. */
export const LOADS = 60_000;
/**
 * How long a test waits for what never comes on a page that is there. Only a test that fails waits it out, so it is long enough for a busy
 * machine. It can be, because the app's own second tries are taken out of every page (`withoutTime`): an act is sent again after 20 seconds
 * with no answer, a tab that is told nothing asks again after 25, a text is kept after 30, and a tab whose request never ends asks for
 * itself after 40. With those in it, a wait of this length would miss that what comes before them is broken.
 */
export const HANG = 60_000;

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

/**
 * Runs in the page: nothing is asked there because time went by. On a slow machine it goes by within a step of a test, and the app's second
 * try would hide that its first one is broken. Out go the looks at set times of 5 seconds and more, a wait of 10 and more, and the end of a
 * request after 20 and more. What stays is one wait for each request that was refused or had no answer, until that one is answered: to try
 * it again is the page's way on. A press that had no answer and is not tried again so lets one later look through. What stays too is the page
 * that counts down to its next try. A test that is about the time stops the page's clock (`stopsTheClock`), which puts the looks and the waits
 * back.
 */
function withoutTime(): void {
  const [every, later, ends, asks] = [window.setInterval, window.setTimeout, AbortSignal.timeout, window.fetch];
  const refused = new Set<string>();
  // These two are no try again: a text that is kept after a pause, and a wait for changes that is ended when it is silent.
  const never = [30_000, 35_000];
  const isTry = (after: number) => {
    const [one] = refused;
    return !never.includes(after) && one !== undefined && refused.delete(one);
  };
  Object.assign(window, {
    setInterval: (then: () => void, each = 0, ...rest: []) => (each >= 5000 ? 0 : every(then, each, ...rest)),
    setTimeout: (then: () => void, after = 0, ...rest: []) => (after >= 10_000 && !isTry(after) ? 0 : later(then, after, ...rest)),
    fetch: async (...given: Parameters<typeof fetch>) => {
      const { pathname } = new URL(given[0] instanceof Request ? given[0].url : given[0], location.href);
      if (!pathname.startsWith("/app/api/")) return asks.apply(window, given);
      // What the page itself broke off was not refused.
      const failed = (error: Error) => void (error.name !== "AbortError" && refused.add(pathname));
      const answer = await asks.apply(window, given).catch((error: Error) => (failed(error), Promise.reject(error)));
      type Says = { ok: boolean; error?: { retryable: boolean } };
      // An act that the board does not take is over. Others are asked again, whatever the answer says of that.
      const isOver = ({ ok, error }: Says) => ok || (pathname === "/app/api/act" && !error?.retryable);
      await answer.clone().json().then((says: Says) => void refused[isOver(says) ? "delete" : "add"](pathname), failed);
      return answer;
    },
  });
  AbortSignal.timeout = (after) => (after >= 20_000 ? new AbortController().signal : ends.call(AbortSignal, after));
}

/**
 * From now on the time of this page's context goes on only as the test says (`page.clock.runFor`). A clock that is set and goes on by itself
 * would bring back what `withoutTime` takes out, and a wait of a minute would see it.
 */
export async function stopsTheClock(page: Page): Promise<void> {
  // It is set a minute back first: the clock goes on until it is stopped, and cannot be stopped at a time that is over by then.
  await page.clock.install({ time: Date.now() - 60_000 });
  await page.clock.pauseAt(new Date(Date.now() + 1000));
}

/** The page of a tool looks again every ten seconds at how its board is. This goes past the next look, on a page whose clock `stopsTheClock`. */
export const looksAgain = (page: Page): Promise<void> => page.clock.runFor(11_000);

/** Waits until it is so, and says what never was. */
export async function until(isSo: () => boolean | Promise<boolean>, what: string): Promise<void> {
  const end = Date.now() + HANG;
  while (!(await isSo())) {
    if (Date.now() > end) assert.fail(`never: ${what}`);
    await new Promise((over) => setTimeout(over, 10));
  }
}

/**
 * Closes a page, and gives the next one once the browser has let go of what the first held: its lock goes a moment after it. Until then
 * another page takes it for one that is open still, and leaves it what was written there.
 */
export async function closes(page: Page, next?: Page): Promise<Page> {
  const then = next ?? (await page.context().newPage());
  if (!next) await then.goto(new URL("/app/licences.txt", page.url()).href);
  await page.close();
  const isHeld = () => then.evaluate(async () => (await navigator.locks.query()).held!.some(({ name }) => localStorage.getItem(name!) !== null));
  await until(async () => !(await isHeld()), "the closed page is gone");
  return then;
}

/** A day as a page says it, `2026-12-13` as December 13: with its year once that is not this year's. Of a moment it is the day that has it where the test is. */
export function dayWords(day: string, month: "long" | "short" = "long"): string {
  assert.ok(isInEachZone(), "a test that writes or reads a day runs in each zone: make it with inEachZone");
  const date = new Date(day.length === 10 ? `${day}T12:00` : day);
  const year = date.getFullYear() === new Date().getFullYear() ? {} : ({ year: "numeric" } as const);
  return date.toLocaleDateString("en-US", { day: "numeric", month, ...year });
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

/** Waits until no card is on its way any more. What is in a list already begins to move with the next frame. */
export const atRest = (page: Page): Promise<void> =>
  until(() => page.evaluate(async () => {
    for (let frames = 0; frames < 2; frames++) await new Promise(requestAnimationFrame);
    return document.getAnimations().every(({ playState, effect }) => playState !== "running" || !(effect as KeyframeEffect).target?.closest("#main li"));
  }), "every card at rest");

/**
 * Presses `from`, moves to `to` and lets go there, or not. No step is made again because the app did not do what it should: that fails
 * at once. One that the Mac sent elsewhere is made again by the page's mouse itself (`pointer.ts`).
 */
export async function drag(page: Page, from: Locator, to: Locator, drop: boolean | "above" | "below" = true): Promise<void> {
  // Nobody grips a card that is still on its way: its place is read once none is, and those that make room move as well.
  await atRest(page);
  const start = await placeOf(from);
  const [x, y] = [start.x + start.width / 2, start.y + 12];
  await page.mouse.move(x, y);
  // That the pointer came there the mouse has seen to, and a Mac may have moved it since. Asked is whether anything lies over what is to be dragged.
  assert.ok(await isHitAt(from, x, y), "nothing lies over what is dragged");
  await page.mouse.down();
  const end = await placeOf(to);
  await page.mouse.move(end.x + end.width / 2, end.y + (drop === "above" ? 4 : drop === "below" ? end.height - 4 : Math.min(end.height / 2, 300)), { steps: 8 });
  assert.ok(await page.locator("html.dragging, .dragged").count(), "the drag has begun");
  if (drop) await page.mouse.up();
}
