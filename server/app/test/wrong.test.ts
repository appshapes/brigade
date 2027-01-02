// What stands in the place of the board when there is none to show, on the stand-in: every way that this can come about has its page
// here, which says what happened, what became of what somebody wrote, and one thing to do. The pages before the board are in
// `door.test.ts`, and who is signed in while a page is open is in `others.test.ts`.

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { after, before, beforeEach, describe, test } from "node:test";
import type { Page } from "playwright-core";
import { OLDEST } from "../build.ts";
import type { Refusal } from "../src/shapes.ts";
import type { Board } from "../standin/board.ts";
import { TEAMS } from "../standin/server.ts";
import { BROWSERS, KINDS, Session, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";

const unavailable: Refusal = { code: "unavailable", message: "The server is moving.", retryable: true };
const internal: Refusal = { code: "internal", message: "Something went wrong on the server.", retryable: false, details: { reference: "7F3K-Q2M4" } };
const NOWHERE = "00000000-0000-4000-8000-000000000000";

interface State {
  name: string;
  /** Makes it so, on a server where all is well. */
  comes: (on: Session, page: Page) => unknown;
  path?: string;
  title: string;
  first: string;
  /** Whether what was written is shown. A page that was loaded while nobody was signed in does not know whose it is. */
  hasMine: boolean;
}
const STATES: State[] = [
  { name: "an address of no team", comes: () => {}, path: `${NOWHERE}/board`, title: "There is nothing at this address", first: "To the board", hasMine: false },
  { name: "an address of no page", comes: () => {}, path: `${TEAMS.ours}/no/such/page`, title: "There is nothing at this address", first: "To the board", hasMine: false },
  { name: "a team that let them go", comes: (on) => on.server.switches.letGo.add(TEAMS.ours), title: "You are not in harbour any more", first: "Copy a line to send them", hasMine: true },
  { name: "their only team let them go", comes: (on) => { for (const ref of on.server.boards.keys()) if (ref !== TEAMS.ours) on.server.boards.delete(ref); on.server.switches.letGo.add(TEAMS.ours); }, path: "", title: "You are not in harbour any more", first: "Copy a line to send them", hasMine: true },
  { name: "somebody in no team", comes: (on) => on.server.boards.clear(), path: "", title: "You are in no team here yet", first: "Copy a line to send them", hasMine: false },
  { name: "signed out", comes: (on) => (on.server.switches.signedOut = true), title: "You are signed out", first: "Sign in", hasMine: false },
  { name: "a server that does not answer", comes: (on) => on.server.switches.failing.set("board", unavailable), title: "The board does not answer just now", first: "Try now", hasMine: true },
  { name: "a fault of the server's", comes: (on) => on.server.switches.failing.set("board", internal), title: "Something broke on our side", first: "Try again", hasMine: true },
  { name: "a refusal this page has no words for", comes: (on) => on.server.switches.failing.set("board", { code: "unsupported", message: "This server does not do that.", retryable: false }), title: "This page could not be opened", first: "Try again", hasMine: true },
  { name: "a board that cannot be read", comes: (_, page) => breaks(page, (board) => (board.items = [null])), title: "This page has stopped", first: "Open it again", hasMine: true },
  { name: "a page that breaks", comes: (_, page) => breaks(page, untold), title: "This page has stopped", first: "Open it again", hasMine: true },
];

/** The board comes as no board is. */
const breaks = (page: Page, how: (board: any) => unknown) =>
  page.route("**/app/api/board", async (route) => {
    const response = await route.fetch();
    const answer = await response.json();
    how(answer.result);
    await route.fulfill({ response, json: answer });
  });
/** It is read, and fails as it is drawn, with an error whose message has a word of the board. */
const untold = (board: any) => board.items.forEach((item: any) => (item.title = { berths: 3 }));

for (const name of BROWSERS) {
  describe(`when there is no board to show, in ${name}`, () => {
    let on: Session;
    let axe: string;
    let boards: [string, Board][];
    before(async () => {
      axe = await readFile(createRequire(import.meta.url).resolve("axe-core/axe.min.js"), "utf8");
      on = await Session.start({ browser: await KINDS[name].launch() });
      boards = [...on.server.boards];
    });
    after(async () => {
      await on.end();
      await on.browser.close();
    });
    const heals = () => {
      const { switches } = on.server;
      switches.failing.clear();
      switches.letGo.clear();
      switches.signedOut = false;
      switches.app = undefined;
      for (const [ref, board] of boards) on.server.boards.set(ref, board);
    };
    beforeEach(heals);
    const go = async (page: Page, path = `${TEAMS.ours}/board`) => {
      await page.goto(`${on.server.address}/app/${path}`);
      await page.locator("main.door h1").waitFor();
    };
    /** React says in the console what broke, and that somebody caught it. */
    const broke = () => {
      assert.ok(on.faults.length > 0);
      on.faults.length = 0;
    };
    /** Writes a comment and leaves it unsent, in a browser of its own. */
    const writes = async (context = {}): Promise<Page> => {
      const page = await on.another(context);
      page.on("dialog", (dialog) => void dialog.accept());
      const { id } = on.some(() => true);
      await on.open(`board/${id}`, TEAMS.ours, page);
      await page.locator(".beside").getByPlaceholder("Comment").fill("Half a thought");
      await until(() => page.evaluate(() => Object.values(localStorage).some((kept) => String(kept).includes("Half a thought"))), "the text in the browser's storage");
      return page;
    };

    for (const colorScheme of ["light", "dark"] as const) {
      withEachLetters(test, `every page says what it is, has one clear thing to do and what was written, and has names and contrast, ${colorScheme}`, async () => {
        for (const { name, comes, path, title, first, hasMine } of STATES) {
          const page = await writes({ colorScheme });
          await comes(on, page);
          await go(page, path);
          const heading = page.locator("main.door h1");
          assert.equal((await heading.innerText()).replace(/\s+/g, " "), title, name);
          assert.equal(await page.title(), `${title} · Brigade Board`, name);
          assert.equal((await page.locator(".deeds .first").innerText()).trim(), first, name);
          assert.ok((await page.locator(".deeds > *").count()) <= 2, name);
          assert.equal(await page.locator(".kept-card pre").getByText("Half a thought").count(), hasMine ? 1 : 0, name);
          if (title === "You are signed out") await page.getByText("What was written in this browser and not sent is kept in it.").waitFor();
          // Whoever hears the page is taken to its title, and hears what it says with it.
          assert.equal(await page.evaluate(() => document.activeElement?.tagName), "H1", name);
          assert.ok(await heading.evaluate((it) => document.getElementById(it.getAttribute("aria-describedby")!)?.textContent), name);
          // No word of the machine's is the message.
          assert.doesNotMatch(await page.locator(".words").innerText(), /\b(?:unavailable|internal|unauthori[sz]ed|unsupported|error|TypeError|4\d\d|5\d\d)\b/i, name);
          await page.evaluate(`window.axe || (() => { ${axe} })()`);
          const faults = (await page.evaluate("axe.run().then(({ violations }) => violations)")) as { id: string; nodes: { html: string }[] }[];
          assert.deepEqual(faults.map(({ id, nodes }) => `${name}: ${id}: ${nodes[0]?.html}`), []);
          if (name === "a page that breaks") broke();
          await page.context().close();
          heals();
        }
      });
    }

    withEachLetters(test, "on a phone nothing is wider than the page, every button is large enough for a thumb, and the keyboard alone does it", async () => {
      for (const { name, comes, path, first } of STATES) {
        const page = await writes({ viewport: { width: 320, height: 640 } });
        await comes(on, page);
        await go(page, path);
        assert.ok((await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)) <= 0, name);
        for (const button of await page.locator(".deeds > *").all()) assert.ok((await button.boundingBox())!.height >= 44, name);
        const tab = KINDS[on.browser.browserType().name() as "webkit"] === KINDS.webkit ? "Alt+Tab" : "Tab";
        const reached: string[] = [];
        for (let nth = 0; nth < 4 && reached.at(-1) !== first; nth++) {
          await page.keyboard.press(tab);
          reached.push((await page.evaluate(() => document.activeElement?.textContent ?? "")).trim());
        }
        assert.equal(reached.at(-1), first, `${name}: ${reached.join(", ")}`);
        if (name === "a page that breaks") broke();
        await page.context().close();
        heals();
      }
    });

    test("a board that did not answer opens by itself, with what was written in its place", async () => {
      const page = await writes();
      on.server.switches.failing.set("board", unavailable).set("me", unavailable);
      await page.reload();
      await page.getByRole("heading", { name: "The board does not answer just now" }).waitFor();
      await page.getByText(/^We try again by ourselves, next in \d seconds?\.$/).waitFor();
      await page.getByRole("button", { name: "Try now" }).click();
      await page.getByRole("alert").getByText("There is no answer yet.").waitFor();
      on.server.switches.failing.clear();
      // Nobody presses anything.
      await page.locator(".beside").getByPlaceholder("Comment").waitFor();
      assert.equal(await page.locator(".beside").getByPlaceholder("Comment").inputValue(), "Half a thought");
    });

    test("a board that does not come while the rest answers is asked for later each time, and nothing moves under whoever reads", async () => {
      const page = await writes();
      on.server.switches.failing.set("board", unavailable);
      await page.reload();
      const heading = page.getByRole("heading", { name: "The board does not answer just now" });
      await heading.waitFor();
      const asked = () => on.server.asked.get("board") ?? 0;
      const first = asked();
      // The server answers one question, so the page tries the board, once.
      await until(() => asked() > first, "the board asked for again");
      await heading.waitFor();
      await page.getByText(/next in (?:10|[789]) seconds/).waitFor();
      const copy = page.getByRole("button", { name: "Copy the text" });
      await copy.focus();
      await heading.evaluate((it) => it.setAttribute("data-same", ""));
      await page.getByRole("button", { name: "Try now" }).click();
      await page.getByRole("alert").getByText("There is no answer yet.").waitFor();
      assert.equal(await page.locator("[data-same]").count(), 1, "the page stays as it is");
      on.server.switches.failing.clear();
      await page.getByRole("button", { name: "Try now" }).click();
      await page.locator(".beside").getByPlaceholder("Comment").waitFor();
    });

    test("whoever has no connection is told so, and the board opens as soon as they are back", async () => {
      const page = await writes();
      on.server.switches.failing.set("board", unavailable).set("me", unavailable);
      await page.clock.install();
      await page.reload();
      await page.getByRole("heading", { name: "The board does not answer just now" }).waitFor();
      // Nobody has said who is here, so the text is not shown. That there is one is said.
      await page.getByText("What was written in this browser and not sent is kept in it.").waitFor();
      assert.equal(await page.getByText("Half a thought").count(), 0);
      await page.context().setOffline(true);
      await page.getByRole("heading", { name: "You are offline" }).waitFor();
      on.server.switches.failing.clear();
      // The page's clock stands, so that no next look comes: it is the connection that opens the board.
      await page.clock.pauseAt(new Date(Date.now() + 1000));
      await page.context().setOffline(false);
      await page.locator(".beside").getByPlaceholder("Comment").waitFor();
    });

    test("a fault says the time and the reference that the server's log has, as small print", async () => {
      const page = await on.another();
      on.server.switches.failing.set("board", internal);
      await go(page);
      const [said] = await page.locator(".small-print").allInnerTexts();
      assert.match(said!, /^If it goes on, tell whoever looks after your server, with this: .*\d.*, 7F3K-Q2M4\.$/);
    });

    test("a page that breaks tells the server where, and nothing of what was on it", async () => {
      const page = await writes();
      await breaks(page, untold);
      await page.addInitScript(() => {
        const said = console.error;
        console.error = (...what: unknown[]) => (document.documentElement.setAttribute("data-said", what.map((one) => (one instanceof Error ? one.message : "")).join()), said(...what));
      });
      const [told] = await Promise.all([page.waitForRequest("**/app/api/fault"), page.goto(`${on.server.address}/app/${TEAMS.ours}/board?unknown=harbour+wall`)]);
      await until(async () => (await page.locator("html").getAttribute("data-said"))?.includes("berths") ?? false, "an error whose message has a word of the board");
      const { kind, place, app, ...rest } = told.postDataJSON();
      assert.equal(kind, "Error");
      assert.match(place, /^\d+:\d+$/);
      assert.match(app, /^app-[0-9a-f]{8}$/);
      // Nor the error's own message, nor what was searched for, nor who or which team it was.
      assert.deepEqual(rest, {});
      assert.equal((await told.allHeaders()).referer, `${on.server.address}/`);
      await page.locator(".ref").getByText("7F3K-Q2M4").waitFor();
      broke();
      await page.unrouteAll();
      await page.getByRole("button", { name: "Open it again" }).click();
      await page.locator("#main").waitFor();
      assert.ok(await page.evaluate(() => Object.values(localStorage).some((kept) => String(kept).includes("Half a thought"))));
    });

    test("whoever was let go keeps their text only until they sign out", async () => {
      const page = await writes();
      on.server.boards.clear();
      on.server.boards.set(...boards.find(([ref]) => ref === TEAMS.ours)!);
      on.server.switches.letGo.add(TEAMS.ours);
      await go(page);
      await page.getByRole("button", { name: "Sign out" }).click();
      await page.waitForURL("**/app/sign-in");
      assert.equal(await page.evaluate(() => Object.values(localStorage).some((kept) => String(kept).includes("Half a thought"))), false);
    });

    test("whoever was let go keeps their text when signing out came to nothing", async () => {
      const page = await writes();
      on.server.boards.clear();
      on.server.boards.set(...boards.find(([ref]) => ref === TEAMS.ours)!);
      on.server.switches.letGo.add(TEAMS.ours);
      await go(page);
      await page.route("**/app/api/sign-out", (route) => route.abort());
      const asked = on.server.asked.get("me") ?? 0;
      const ended = page.waitForResponse("**/app/api/me");
      await page.getByRole("button", { name: "Sign out" }).click();
      await ended;
      assert.ok((on.server.asked.get("me") ?? 0) > asked);
      await page.getByText("The server could not be reached.").waitFor();
      assert.ok(await page.evaluate(() => Object.values(localStorage).some((kept) => String(kept).includes("Half a thought"))));
    });

    test("whoever their only team let go is told so where they sign in, with what they had sent and nobody answered", async () => {
      const page = await writes();
      on.server.switches.failing.set("act", unavailable);
      await page.locator(".beside").getByPlaceholder("Comment").press("ControlOrMeta+Enter");
      await until(() => (on.server.asked.get("act") ?? 0) > 0, "the comment on its way");
      for (const ref of on.server.boards.keys()) if (ref !== TEAMS.ours) on.server.boards.delete(ref);
      on.server.switches.letGo.add(TEAMS.ours);
      for (const path of [`${TEAMS.ours}/board`, "sign-in"]) {
        await go(page, path);
        assert.equal(await page.locator("main.door h1").innerText(), "You are not in harbour any more", path);
        await page.locator(".kept-card pre").getByText("Half a thought").waitFor();
        await page.getByText("What you wrote here is deleted when you sign out.").waitFor();
      }
    });

    test("a copy of a tab does not bring back what the first one has sent", async () => {
      const page = await writes();
      const copied = await page.evaluate(() => ({ ...sessionStorage }));
      const copy = await page.context().newPage();
      await copy.addInitScript((copied) => sessionStorage.getItem("brigade-page") ?? Object.entries(copied).forEach(([name, value]) => sessionStorage.setItem(name, value as string)), copied);
      await copy.goto(page.url());
      const box = (of: Page) => of.locator(".beside").getByPlaceholder("Comment");
      await box(copy).waitFor();
      await box(page).press("ControlOrMeta+Enter");
      await copy.locator(".beside").getByText("Half a thought").waitFor();
      assert.equal(await box(copy).inputValue(), "");
      // A page that is loaded anew has its text at once.
      await box(copy).fill("Mine");
      await copy.reload();
      await box(copy).waitFor();
      assert.equal(await box(copy).inputValue(), "Mine");
    });

    test("a text that a closed page left does not keep the page from a new build", async () => {
      const page = await writes();
      const other = await page.context().newPage();
      await page.close();
      await other.goto(`${on.server.address}/app/${TEAMS.large}/board`);
      await other.locator("#main [data-id]").first().waitFor();
      await other.evaluate(() => Object.assign(window, { before: true }));
      on.server.switches.app = "app-00000000";
      await until(() => {
        // The request that waits was asked of the build before, so a later one says so.
        for (const board of on.server.boards.values()) board.wake();
        return other.evaluate(() => !("before" in window)).catch(() => false);
      }, "the page loaded anew");
      on.server.switches.app = undefined;
    });

    test("a browser whose storage is full opens the board all the same", async () => {
      const page = await on.another();
      await page.addInitScript(() => (Storage.prototype.setItem = () => { throw new DOMException("full", "QuotaExceededError"); }));
      await page.goto(`${on.server.address}/app/${TEAMS.ours}/board`);
      await page.locator("#main [data-id]").first().waitFor();
    });

    test("a text that the browser could not keep is said to be on this page only", async () => {
      const page = await on.another();
      await page.addInitScript(() => (Storage.prototype.setItem = () => { throw new DOMException("full", "QuotaExceededError"); }));
      await on.open(`board/${on.some(() => true).id}`, TEAMS.ours, page);
      await page.locator(".beside").getByPlaceholder("Comment").fill("Nowhere else");
      on.server.switches.letGo.add(TEAMS.ours);
      for (const board of on.server.boards.values()) board.wake();
      const card = page.locator(".kept-card");
      await card.getByText("Nowhere else").waitFor();
      assert.equal(await card.getByRole("heading").innerText(), "On this page only");
    });

    test("a work item and a project that the board does not have say so, beside a board that is there", async () => {
      const page = await on.another();
      await on.open(`board/${"0".repeat(16)}`, TEAMS.ours, page);
      const panel = page.locator(".beside");
      await panel.getByRole("heading", { name: "The board has no such work item" }).waitFor();
      await panel.getByText("Nothing is gone from this board.").waitFor();
      await panel.getByRole("button", { name: "To the board" }).click();
      await panel.waitFor({ state: "detached" });
      await on.open(`projects/${"0".repeat(16)}`, TEAMS.ours, page);
      await page.getByText("The board has no such project").waitFor();
      await page.getByText("Nothing is gone from this board.").waitFor();
    });

    test("a page whose script never comes says so after a while, and not before", async () => {
      for (const path of [`${TEAMS.ours}/board`, "sign-in"]) {
        const page = await on.another();
        await page.route(/\/app\/(?:app|door)-\w+\.js$/, (route) => route.abort());
        await page.goto(`${on.server.address}/app/${path}`);
        const late = page.locator(".unopened");
        assert.ok(!(await late.isVisible()), "nobody is told anything while it is on its way");
        await page.evaluate(() => document.getAnimations().forEach((one) => one.finish()));
        assert.ok(await late.isVisible());
        // A link's secret is in the address of the door alone, and a link here would lose it.
        assert.equal(await late.getByRole("link").count(), path === "sign-in" ? 0 : 1);
        await page.context().close();
      }
      on.faults.length = 0;
    });

    test("a browser that is too old is told so, with the ones that the build is made for, and no other is", async () => {
      for (const path of [`${TEAMS.ours}/board`, "sign-in"]) {
        const page = await on.another();
        await page.goto(`${on.server.address}/app/${path}`);
        const old = page.locator(".old");
        await page.locator("#main, main.door").first().waitFor();
        assert.ok(!(await old.isVisible()));
        // One that cannot do what the rule asks for passes it over.
        await page.route(/\.css$/, async (route) => {
          const response = await route.fetch();
          const text = await response.text();
          assert.match(text, /@supports[^{]*light-dark[^{]*text-wrap[^{]*\{/);
          await route.fulfill({ response, body: text.replace(/@supports[^{]*light-dark[^{]*text-wrap[^{]*\{/, "@supports (none:none){") });
        });
        await page.reload();
        await old.waitFor();
        assert.ok(!(await page.locator("#app").isVisible()));
        for (const [, version, called] of OLDEST) assert.ok((await old.innerText()).includes(`${called} ${version}`));
        await page.context().close();
      }
    });

    withEachLetters(test, "a browser that keeps nothing for the page is told so, where it would wait and say nothing that helps", async () => {
      for (const [path, first] of [[`${TEAMS.ours}/board`, "Load it again"], ["", "Load it again"], ["sign-in", "Load it again"], ["join#invited", ""]] as const) {
        const page = await on.another();
        // As it is with all cookies blocked: asking for the storage throws.
        await page.addInitScript(() => {
          for (const name of ["localStorage", "sessionStorage"]) Object.defineProperty(window, name, { configurable: true, get: () => { throw new DOMException("The operation is insecure.", "SecurityError"); } });
          window.BroadcastChannel = class { constructor() { throw new DOMException("The operation is insecure.", "SecurityError"); } } as never;
        });
        const asked: string[] = [];
        page.on("request", (request) => request.url().includes("/app/api/") && asked.push(request.url()));
        await page.goto(`${on.server.address}/app/${path}`);
        await page.getByRole("heading", { name: "Your browser keeps no cookies for this page" }).waitFor();
        assert.deepEqual(await page.locator(".deeds :is(button, a)").allInnerTexts(), first ? [first] : []);
        // A link's secret leaves the address here too, so that link is what has to be opened again.
        assert.equal(await page.getByText("open your link once more").count(), first ? 0 : 1);
        assert.ok(!page.url().includes("invited"));
        assert.deepEqual(asked, []);
        await page.evaluate(axe);
        const { violations } = await page.evaluate(() => (window as any).axe.run()) as { violations: { id: string }[] };
        assert.deepEqual(violations.map(({ id }) => id), []);
        await page.context().close();
      }
    });
  });
}
