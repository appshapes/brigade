// How the app looks, for everyone: names and contrast by axe in light and in dark, a phone's width, and the other browsers.

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { after, afterEach, before, describe, test } from "node:test";
import { createRequire } from "node:module";
import type { Browser, Page } from "playwright-core";
import type { Project, Requirement } from "../src/shapes.ts";
import { LANTERN, requirement, withProjects } from "../standin/made.ts";
import type { LookName } from "../standin/look.ts";
import { elsewhere, TEAMS, THERE } from "../standin/server.ts";
import { BROWSERS, card, column, dialog, edit, hold, KINDS, panel, Session, stopsTheClock, until, waiting } from "./browser.ts";
import { withEachLetters } from "./letters.ts";
import { hasEnded } from "../src/core/view.ts";

/** Where the pictures go (a picture needs a style of Playwright's own, which the policy would stop), when somebody wants to look: `SHOTS=<directory> node --test test/look.test.ts`. */
const SHOTS = process.env.SHOTS;

let browser: Browser;
let on: Session;
let axe: string;
let unsound: string[] = [];
before(async () => {
  browser = await KINDS[BROWSERS[0]!].launch();
  axe = await readFile(createRequire(import.meta.url).resolve("axe-core/axe.min.js"), "utf8");
});
after(() => browser.close());
afterEach(async () => {
  const found = unsound;
  unsound = [];
  await on.end();
  assert.deepEqual(found, []);
});

interface Fault {
  id: string;
  help: string;
  nodes: { html: string; failureSummary: string }[];
}

async function sound(page: Page, name: string): Promise<void> {
  if (SHOTS) await page.screenshot({ path: `${SHOTS}/${name}.png` });
  await page.evaluate(`window.axe || (() => { ${axe} })()`);
  const faults = (await page.evaluate("axe.run().then(({ violations }) => violations)")) as Fault[];
  const said = faults.map(({ id, help, nodes }) => `${id}: ${help}\n${nodes.slice(0, 3).map(({ html, failureSummary }) => `  ${html}\n  ${failureSummary}`).join("\n")}`);
  if (said.length > 0) unsound.push(name, ...said);
}

for (const colorScheme of ["light", "dark"] as const) {
  withEachLetters(test, `every page has names and contrast, ${colorScheme}`, async () => {
    on = await Session.start({ browser, context: { viewport: { width: 1440, height: 900 }, colorScheme, bypassCSP: true, reducedMotion: "reduce" } });
    const item = on.some(({ comments, tags }) => comments.length > 1 && tags.length > 1);
    // One of each kind: what waits, on something dropped too, what is put off and what ended.
    const others = [...on.board().held.values()].map(({ whole }) => whole).filter(({ id, state, kind, list }) => id !== item.id && !hasEnded({ state }) && !kind && list === "doing");
    const you = on.board().people[0]!;
    const goals = on.board().order.slice(-3);
    elsewhere(on.board(), { do: "waits", id: item.id, on: [{ item: others[0]!.id }, { item: others[1]!.id }, { member: "pat", member_id: "00000000000000c2", for: "a price" }] });
    elsewhere(on.board(), { do: "waits", id: others[1]!.id, on: [{ member: you.name, member_id: you.id, for: "a yes to the wording" }] });
    elsewhere(on.board(), { do: "state", id: others[0]!.id, is: "dropped" });
    elsewhere(on.board(), { do: "state", id: others[2]!.id, is: "later" });
    for (const { id } of [item, ...others.slice(1, 4)]) elsewhere(on.board(), { do: "urgent", id, is: true });
    elsewhere(on.board(), { do: "state", id: goals[1]!, is: "later" });
    elsewhere(on.board(), { do: "state", id: goals[2]!, is: "done" });
    const see = async (name: string, path: string, act?: (page: Page) => Promise<unknown>, team?: string) => {
      const page = await on.open(path, team);
      await page.locator("#main :is([data-id], h1)").first().waitFor({ state: "attached" });
      await act?.(page);
      await sound(page, `${name} ${colorScheme}`);
    };
    /** On a phone too. */
    const seeBoth = async (name: string, path: string, act?: (page: Page) => Promise<unknown>) => {
      await see(name, path, act);
      await on.page.setViewportSize({ width: 390, height: 844 });
      await sound(on.page, `${name}, on a phone ${colorScheme}`);
      await on.page.setViewportSize({ width: 1440, height: 900 });
    };
    const over = (page: Page) => dialog(page).waitFor();
    await see("home", "home", async (page) => {
      // Somebody who was here before has something that waits for them.
      await on.open();
      await card(page, item.id).or(page.locator("#main [data-id]").first()).first().waitFor();
      await page.evaluate(() => Object.keys(localStorage).filter((key) => key.startsWith("brigade-looked ")).forEach((key) => localStorage.setItem(key, "2026-01-01T00:00:00Z")));
      await on.open("home");
      await waiting(page, /^Show \d+ more/);
      await page.getByRole("region", { name: "Waiting on you" }).waitFor();
    });
    await see("board", "board", async (page) => {
      // A star of a work item that the board has no more.
      const whole = structuredClone(on.board().held.get(others[2]!.id)!);
      on.board().held.set("00000000000000ee", { ...whole, whole: { ...whole.whole, id: "00000000000000ee" } });
      await on.open("board/00000000000000ee");
      await page.locator(".top button[aria-pressed]").click();
      await until(() => on.server.asked.get("star") === 1, "the star");
      on.board().held.delete("00000000000000ee");
      await on.open("board");
      const gone = page.locator(".stars .gone .cut");
      await gone.getByText("Gone from the board").waitFor();
      assert.ok(await gone.evaluate((name) => name.scrollWidth <= name.clientWidth), "all of it is seen");
    });
    await see("filter", "board", async (page) => {
      await page.keyboard.press("f");
      await over(page);
      await page.keyboard.type("we");
      await dialog(page).getByRole("option", { name: /^Title has/ }).waitFor();
    });
    await see("display", "board", async (page) => {
      await page.getByRole("button", { name: /^Display/ }).click();
      await over(page);
    });
    await see("side hidden", "board", async (page) => {
      await page.getByRole("button", { name: "Hide the side bar" }).click();
      await page.locator(".side").waitFor({ state: "hidden" });
    });
    await see("side brought over", "board", async (page) => {
      await page.getByRole("button", { name: "Where to go" }).click();
      await page.getByRole("button", { name: "Keep the side bar open" }).waitFor();
    });
    await on.page.keyboard.press("b");
    await on.page.getByRole("button", { name: "Hide the side bar" }).waitFor();
    await see("teams", "board", async (page) => {
      await page.locator(".side .team").click();
      await over(page);
    });
    await see("account", "board", async (page) => {
      await page.locator(".side .account").click();
      await over(page);
    });
    await see("starred", `board/${item.id}`, async (page) => {
      await panel(page).locator(".comment").first().waitFor();
      await page.locator(".top button[aria-pressed]").click();
      await page.locator(".stars li[data-star]:not(.gone)").first().waitFor();
    });
    await see("starred page", `board?tag=${encodeURIComponent(item.tags[0]!)}`, (page) => page.locator(".top button[aria-pressed]").waitFor());
    await see("board with filters", "board?tag=web&assignee=nobody&state=all&hidden=yes");
    await see("rows", "board?as=list");
    await see("nothing fits", "board?words=quillwort");
    await see("work item", `board/${item.id}`, (page) => panel(page).locator(".comment").first().waitFor());
    // What was decided, what was taken back, and a question that asks the reader with a day that has come.
    const asking = on.some(({ id, stands, waits_on }) => id !== item.id && stands === "lists" && !waits_on);
    const place = `items/${asking.id}`;
    const options = [{ text: "At noon", why: "One rule." }, { text: "At midnight", recommended: true as const }];
    const taken = elsewhere(on.board(), { do: "add-decision", in: place, question: "Who sees it?", options: [{ text: "All of us", chosen: true, why: "We all answer." }, { text: "Two of us" }] }).decision!;
    elsewhere(on.board(), { do: "take-back-decision", in: place, version: taken });
    elsewhere(on.board(), { do: "add-decision", in: place, question: "Who sees it now?", options: [{ text: "All of us", chosen: true }, { text: "Two of us", why: "They are away." }], next: [] });
    elsewhere(on.board(), { do: "add-decision", in: place, question: "Does pat want it?", of: { person_id: "00000000000000c2" } });
    const version = elsewhere(on.board(), { do: "add-decision", in: place, question: "When does it end?", options, of: { person_id: you.id }, by: "2026-12-01" }).decision!;
    await see("asked at home", "home", (page) => page.getByRole("button", { name: "Answer: When does it end?" }).waitFor());
    await see("answering at home", "home", async (page) => {
      await page.getByRole("button", { name: "Answer: When does it end?" }).click();
      await dialog(page).getByText("At noon").waitFor();
    });
    await see("a question", `board/${asking.id}`, (page) => page.getByRole("region", { name: "A question for you" }).waitFor());
    await see("answering", `board/${asking.id}`, async (page) => {
      const card = page.getByRole("region", { name: "A question for you" });
      await card.getByText("At noon").click();
      await card.getByRole("button", { name: "Somebody", exact: true }).click();
      await dialog(page).getByRole("option", { name: /pat$/ }).click();
      await dialog(page).getByRole("textbox").fill("a price");
      await page.keyboard.press("Enter");
      elsewhere(on.board(), { do: "answer-decision", in: place, version, options: [{ text: "At midnight", chosen: true }], next: [] });
      await card.getByText("answered it meanwhile").waitFor();
    });
    await see("withdrawing", `board/${asking.id}`, async (page) => {
      on.board().act("own", { do: "add-decision", in: place, question: "Do they want it?", of: { person_id: "00000000000000c2" } }, { person: you });
      await panel(page).getByRole("button", { name: "Withdraw the question" }).click();
      await over(page);
    });
    await see("writing a decision", `board/${asking.id}`, async (page) => {
      await panel(page).locator(".comment").first().waitFor();
      await page.keyboard.press("d");
      await dialog(page).getByRole("button", { name: "Add what you turned down" }).click();
    });
    await see("editing", `board/${item.id}`, async (page) => {
      await panel(page).getByRole("button", { name: /^Edit/ }).click();
    });
    await see("roadmap", "roadmap", async (page) => {
      await page.locator(".goal button[aria-expanded]").first().click();
      await page.getByRole("button", { name: /^Show the \d+ that ended/ }).click();
    });
    await see("put off", "board?state=later");
    await see("ended", "board?state=ended&as=list");
    await see("how it ended", `board/${item.id}`, async (page) => {
      await page.keyboard.press("x");
      await over(page);
    });
    await see("what it waits on", `board/${item.id}`, async (page) => {
      await panel(page).getByRole("note").waitFor();
      await page.keyboard.press("w");
      await over(page);
    });
    await see("what for", `board/${item.id}`, async (page) => {
      await page.keyboard.press("w");
      await dialog(page).getByRole("option", { name: /pat$/ }).click();
      await dialog(page).getByRole("textbox").waitFor();
    });
    await see("roadmap item", `roadmap/${on.board().order[0]}`, (page) => panel(page).locator(".short a").first().waitFor());
    await see("search", "search?words=customer", (page) => page.locator(".hits a").first().waitFor());
    await see("search for nothing", "search");
    await see("search that finds nothing", "search?words=quillwort");
    await see("lists", "lists");
    await see("the same as", "people", async (page) => {
      await page.getByRole("button", { name: /^The same as/ }).first().click();
      await over(page);
    }, TEAMS.large);
    await see("your name", "board", async (page) => {
      await page.locator(".side .account").click();
      await dialog(page).getByRole("button", { name: /^Your name in/ }).click();
      await dialog(page).getByRole("textbox").first().waitFor();
    });
    await see("a name for somebody", "people", async (page) => {
      const board = on.board(TEAMS.large);
      const one = board.people.find(({ name }) => name === "sam@example.com") ?? board.people[1]!;
      board.call(one, "Samira", board.people[0]!.id);
      await page.getByText(/named by you on/).waitFor();
      await page.getByRole("button", { name: /^Edit….*Samira/ }).click();
      await over(page);
    }, TEAMS.large);
    await see("people", "people", async (page) => {
      const board = on.board(TEAMS.large);
      board.people[0]!.says = "Runs the booking pages";
      for (const kind of ["email", "slack"] as const) board.carry(kind);
      await page.getByLabel("Their name").fill("Robin");
      await page.keyboard.press("Enter");
      await page.getByLabel("The link for Robin").waitFor();
    }, TEAMS.large);
    const trello = (look: LookName) => {
      Object.assign(on.server.switches, { look, owns: true });
      on.server.switches.trials.set(`${TEAMS.ours} trello`, "everybody");
    };
    for (const look of ["work", "public"] as const) {
      trello(look);
      await see(`a Trello board, ${look}`, `trello?board=${THERE.id}`);
    }
    await see("where a list goes", `trello?board=${THERE.id}`, async (page) => {
      await page.getByRole("button", { name: "Choose others" }).click();
      await page.getByRole("button", { name: /^Where Done 2024 goes/ }).click();
      await over(page);
    });
    const wayIn = async (page: Page) => {
      await page.getByRole("button", { name: "Bring it from Trello" }).click();
      await dialog(page).getByText("brigade@ferry.example").waitFor();
    };
    await see("the way in from Trello", "lists", wayIn);
    on.server.switches.trello = { is_alone: false, boards: [], word: "ferry-7Q2K" };
    await see("the way in from Trello, by a name", "lists", wayIn);
    Object.assign(on.server.switches, { look: "work", trello: {} });
    await seeBoth("a Trello board on its way", `trello?board=${THERE.id}`, async (page) => {
      // The first come, and no more after them while somebody looks.
      const { brings } = on.server.switches;
      Object.assign(brings, { cards: 8, every: 100, stopsAt: 8 });
      await page.getByRole("button", { name: "Bring it here" }).click();
      await page.locator(".state-bar").getByText("Ferry app is on its way from Trello.").waitFor();
    });
    await seeBoth("the page Trello, on its way", "trello", (page) => page.getByRole("heading", { name: "Ferry app is on its way" }).waitFor());
    on.server.switches.brings.held = "added_again";
    await seeBoth("a Trello board that stopped", "board", (page) => page.locator(".state-bar").getByText("Ferry app stopped on its way from Trello.").waitFor());
    await seeBoth("the page Trello, stopped", "trello", (page) => page.getByRole("heading", { name: "Ferry app stopped on its way" }).waitFor());
    Object.assign(on.server.switches.brings, { held: undefined, stopsAt: undefined });
    await until(async () => [...on.board().held.values()].filter(({ whole }) => whole.elsewhere).length === 22, "it came");
    const { switches } = on.server;
    const ago = (minutes: number) => new Date(Date.now() - minutes * 60_000).toISOString();
    const here = [...on.board().held.values()].map(({ whole }) => whole).filter((one) => one.elsewhere);
    const [moved, over_, said, ticked] = here;
    const of = ({ id, number, title }: (typeof here)[number]) => ({ id, number, title });
    const byOf = (who: string) => {
      const { name, elsewhere } = on.board().people.find((one) => one.name === who)!;
      return { by: `${name}, on Trello`, theirs: { tool: "trello", id: "e1", by: elsewhere!.find(({ tool }) => tool === "trello")!.id } };
    };
    switches.stands = {
      changed: ago(2), apart_count: 2,
      apart: [{ ...of(moved!), here: "Doing", there: "Next up", state: "open", what: ["list"] }, { ...of(over_!), here: "Doing", there: "In progress", state: "done", what: ["ended"] }],
      left: [{ why: "password", board: THERE.name, card: 48, title: "Test shop login", count: 1 }, { why: "files", board: THERE.name, count: 1 }],
      archived: { here: 0, there: 27, can_come: 27 },
    };
    switches.came = [{ ...of(said!), board: THERE.id, at: ago(2), ...byOf("Mira Lund"), what: "commented" }, { ...of(ticked!), board: THERE.id, at: ago(9), ...byOf("Jonas Beck"), what: "moved to Review; archived on Trello" }];
    // The labels have their own colours on the whole board, and one that has none there has none here.
    switches.colours = { Bug: "red", "Customer asked": "yellow", Payments: "green", App: "black" };
    await see("the board, with the colours of the labels", "board", async (page) => {
      await page.locator(".card .tag").first().waitFor();
    });
    await seeBoth("the page Trello, in step", "trello", (page) => page.getByRole("heading", { name: "Ferry app is in step" }).waitFor());
    await see("whether its archived cards come too", "trello", async (page) => {
      await page.getByRole("button", { name: "Bring them too…" }).click();
      await over(page);
    });
    await see("a work item that was moved here and not there", `board/${moved!.id}`, (page) => page.getByText(", still in Next up").waitFor());
    switches.stands = { archived: { here: 12, there: 15, can_come: 15, comes: { cards: 12, of: 27 } } };
    await seeBoth("the page Trello, with its archived cards on their way", "trello", (page) => page.getByText("27 archived cards are on their way").waitFor());
    switches.stands = { read: ago(40), held: "down" };
    await seeBoth("the page Trello, behind", "trello", (page) => page.getByRole("heading", { name: /^Ferry app has been behind since/ }).waitFor());
    switches.stands = { paused: { by: on.board().people[0]!.id, since: ago(3) } };
    await see("the page Trello, paused", "trello", (page) => page.getByRole("button", { name: "Go on" }).waitFor());
    switches.stands = { cut: { is: "taken_off", since: ago(30 * 60) } };
    await seeBoth("a Trello board that Brigade was taken off", "board", (page) => page.locator(".state-bar").getByText("Brigade was taken off Ferry app on Trello").waitFor());
    await seeBoth("the page Trello, taken off", "trello", (page) => page.getByRole("button", { name: "Bring it back" }).waitFor());
    switches.unready = "not_shown";
    switches.trello = { word: "ferry-7Q2K" };
    await see("bringing it back by a name", "trello", async (page) => {
      await page.getByRole("button", { name: "Bring it back" }).click();
      await dialog(page).getByText("ferry-7Q2K").waitFor();
    });
    Object.assign(switches, { stands: {}, came: [], unready: undefined, trello: {}, colours: undefined });
    await see("letting go of a Trello board", "trello", async (page) => {
      await page.getByRole("button", { name: "Let go of it…" }).click();
      await over(page);
    });
    await on.page.getByRole("button", { name: "Let go of it", exact: true }).click();
    await seeBoth("the page Trello, with none", "trello", (page) => page.getByText("No board from Trello comes here.").waitFor());
    on.server.switches.trials.clear();
    on.server.switches.owns = false;
    await see("menu", `board/${item.id}`, async (page) => {
      await panel(page).locator(".comment").first().waitFor();
      await page.keyboard.press("ControlOrMeta+k");
      await over(page);
    });
    await see("list", `board/${item.id}`, async (page) => {
      await panel(page).locator("dl button").first().click();
      await over(page);
    });
    await see("tags", `board/${item.id}`, async (page) => {
      await page.keyboard.press("t");
      await over(page);
    });
    await see("add", "board", async (page) => {
      await page.keyboard.press("c");
      await over(page);
    });
    await see("keys", `board/${item.id}`, async (page) => {
      await page.keyboard.press("?");
      await over(page);
    });
    await see("two texts", `board/${item.id}`, async (page) => {
      await edit(page, "Mine");
      elsewhere(on.board(), { do: "edit", id: item.id, description: { was: on.there(item.id).description ?? "", is: "Theirs" } });
      await page.keyboard.press("Escape");
      await dialog(page).getByText("Theirs").waitFor();
    });
    await see("refused", "board", async (page) => {
      on.server.switches.refuse = { code: "invalid_input", message: "The board has as many work items as it can hold.", retryable: false, details: { reason: "board_full" } };
      await page.locator("#main [data-id]").first().focus();
      await page.keyboard.press("l");
      await page.getByText("This was not done.").waitFor();
    });
    await see("opened", "board", async (page) => {
      let go = () => {};
      const held = new Promise<void>((then) => (go = then));
      await page.route("**/app/api/**", (route) => held.then(() => route.continue()));
      await page.reload();
      await page.locator(".opening").waitFor();
      await sound(page, `opening ${colorScheme}`);
      go();
      await page.locator("#main [data-id]").first().waitFor();
    });
    await see("signed out", `board/${item.id}`, async (page) => {
      await panel(page).getByPlaceholder("Comment").fill("It is the second address in the mail that is wrong, and nobody has looked at the first.");
      on.server.switches.signedOut = true;
      for (const board of on.server.boards.values()) board.wake();
      await page.getByRole("heading", { name: "You are signed out" }).waitFor();
      await page.locator(".kept-card pre").getByText("the second address").waitFor();
    });
  });
}

// Playwright has no phone in Firefox: there it is a window of that width, with taps.
withEachLetters(test, "on a phone everything fits, and a card is moved with taps", async () => {
  on = await Session.start({ browser, context: { viewport: { width: 375, height: 700 }, hasTouch: true, ...(BROWSERS[0] !== "firefox" && { isMobile: true }), bypassCSP: true } });
  const { id } = on.some(({ list }) => list === "todo");
  const options = [{ text: "At noon, as everybody does who has a berth for the night in one of the harbours", why: "One rule." }, { text: "At midnight" }];
  elsewhere(on.board(), { do: "add-decision", in: `items/${id}`, question: "When does the code end?", options, of: { person_id: on.board().people[0]!.id } });
  on.server.switches.look = "public";
  on.server.switches.trials.set(`${TEAMS.ours} trello`, "everybody");
  for (const path of ["trello", "home", "board", "board?tag=web&assignee=nobody", "board?as=list", `board/${id}`, "roadmap", "lists", "people", "search?words=customer"]) {
    const page = await on.open(path, path === "people" ? TEAMS.large : TEAMS.ours);
    await page.locator("#main :is([data-id], h1, h2)").first().waitFor({ state: "attached" });
    const over = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
    assert.ok(over <= 0, `${path} is ${over} pixels too wide`);
    await sound(page, `phone ${path.replace(/\W+/g, " ")}`);
  }
  const page = await on.open();
  await card(page, id).tap();
  await panel(page).getByRole("button", { name: /^List: / }).tap();
  await dialog(page).getByRole("option", { name: "Doing" }).tap();
  await until(() => on.there(id).list === "doing", "the move at the server");
  await panel(page).getByRole("button", { name: "Hide this panel" }).tap();
  await column(page, "doing").locator(`[data-id="${id}"]`).waitFor();
});

describe("a text that is edited where it stands, in every browser", () => {
  for (const kind of BROWSERS) {
    test(`${kind} puts the cursor where the click was, and delivers what was typed when the tab is closed or left`, async () => {
      const own = await KINDS[kind].launch();
      try {
        on = await Session.start({ browser: own });
        const { id } = on.some(({ description }) => !!description?.includes("- a second try works"));
        for (const [nth, leave] of [
          async (page: Page) => page.close({ runBeforeUnload: true }),
          async (page: Page) => void (await page.goto("about:blank")),
          async (page: Page) => void (await page.reload()),
        ].entries()) {
          const page = await on.context.newPage();
          const asked: string[] = [];
          page.on("dialog", (dialog) => (asked.push(dialog.type()), void dialog.accept()));
          await on.open(`board/${id}`, TEAMS.ours, page);
          await panel(page).getByText("a second try works;").first().click({ position: { x: 1, y: 8 } });
          const line = await page.evaluate(() => {
            const at = document.activeElement as HTMLTextAreaElement;
            return at.value.slice(0, at.selectionStart).split("\n").at(-1);
          });
          assert.equal(line, "- ");
          await page.keyboard.type(`${nth} and `);
          await leave(page);
          await until(() => on.there(id).description!.includes(`- ${nth} and `), `what was typed before leaving, the ${nth}th way`);
          assert.deepEqual(asked, [], "nobody is held back, for nothing is lost");
        }
        assert.equal(on.server.asked.get("act"), 3);
        // One that is too long for a request that outlives its page is kept in the browser, and there again.
        const page = await on.context.newPage();
        const asked: string[] = [];
        page.on("dialog", (dialog) => (asked.push(dialog.type()), void dialog.accept()));
        await on.open(`board/${id}`, TEAMS.ours, page);
        const long = "0123456789 ".repeat(5900);
        on.server.switches.slow = 1000;
        await edit(page, long);
        await page.reload();
        assert.deepEqual(asked, []);
        // Asked of the boxes that are there now: waiting for one would last as long as all of this, and the text may come to the board meanwhile.
        const isInBox = () => panel(page).getByRole("textbox", { name: "Description" }).evaluateAll((boxes, long) => boxes.some((box) => (box as HTMLTextAreaElement).value === long), long).catch(() => false);
        await until(async () => on.there(id).description === long.trim() || (await isInBox()), "the long text, on the board or in its box");
      } finally {
        await own.close();
      }
    });
  }
});

describe("the other browsers", () => {
  for (const kind of BROWSERS.filter((name) => name !== "chromium")) {
    test(`${kind} opens the board, does an act, and keeps two tabs live`, async () => {
      const other = await KINDS[kind].launch();
      try {
        on = await Session.start({ browser: other, context: { bypassCSP: !!SHOTS } });
        const page = await on.open();
        const second = await on.open("board", TEAMS.ours, await on.context.newPage());
        const { id } = on.some(({ list }) => list === "todo");
        await card(page, id).focus();
        await page.keyboard.press("]");
        await column(second, "doing").locator(`[data-id="${id}"]`).waitFor();
        assert.equal(on.there(id).list, "doing");
        const { id: theirs } = on.some(({ list }) => list === "todo");
        // The tabs draw a change before one of them asks for the next.
        const isOneWaiting = async (change: () => Promise<unknown>) => {
          await until(() => on.board().waiters() === 1, "that one of the tabs waits at the server");
          on.board().mostWaiters = 0;
          await change();
          await until(() => on.board().waiters() === 1, "that one of them waits there again");
          assert.equal(on.board().mostWaiters, 1);
        };
        const goesTo = (list: string) => isOneWaiting(() => {
          elsewhere(on.board(), { do: "move", id: theirs, list });
          return Promise.all([page, second].map((page) => column(page, list).locator(`[data-id="${theirs}"]`).waitFor()));
        });
        await goesTo("review");
        await page.keyboard.press("ControlOrMeta+k");
        await dialog(page).waitFor();
        await page.keyboard.press("Escape");
        await dialog(page).waitFor({ state: "detached" });
        await card(page, id).click();
        await panel(page).getByRole("button", { name: /^Edit/ }).waitFor();
        if (SHOTS) await page.screenshot({ path: `${SHOTS}/${kind}.png` });
        // A page that is loaded again is there again, and the tabs go on with one waiting request.
        await page.reload();
        await second.reload();
        await column(second, "review").locator(`[data-id="${theirs}"]`).waitFor();
        await goesTo("todo");
      } finally {
        await on.context.close();
        await other.close();
      }
    });
  }
});

describe("a page whose style comes after its script", () => {
  for (const kind of BROWSERS) {
    test(`${kind} draws the board once, with its style, and without one when none comes`, async () => {
      const own = await KINDS[kind].launch();
      try {
        on = await Session.start({ browser: own });
        await on.context.addInitScript(() => {
          // The app draws after ten seconds in any case. Here it never does, or that would hide that it no longer hears of the style.
          const later = setTimeout;
          Object.assign(globalThis, { setTimeout: (then: () => void, ms?: number, ...rest: unknown[]) => (ms === 10_000 ? 0 : later(then, ms, ...rest)) });
          const drawn = new Set<number>();
          Object.assign(globalThis, { drawn });
          new MutationObserver(() => {
            const card = document.querySelector("section[data-list] [data-id]");
            if (card) drawn.add(card.getBoundingClientRect().height);
          }).observe(document, { subtree: true, childList: true });
        });
        // It comes a good while after the script was there, however slow the machine is.
        await on.context.route("**/*.css", async (route) => {
          await on.page.waitForFunction(() => performance.getEntriesByType("resource").some(({ name }) => name.endsWith(".js")), undefined, { polling: 20 });
          await new Promise((over) => setTimeout(over, 500));
          await route.continue();
        });
        const page = await on.open();
        await page.locator("#main [data-id]").first().waitFor();
        const drawn = await page.evaluate(() => [...(globalThis as unknown as { drawn: Set<number> }).drawn]);
        assert.equal(drawn.length, 1, `the first card was ${drawn.join(" and then ")} high`);
        await on.context.unrouteAll();
        await on.context.route("**/*.css", (route) => route.abort());
        await page.reload();
        await page.locator("#main [data-id]").first().waitFor();
      } finally {
        await on.context.close();
        await own.close();
      }
    });
  }
});

// Another browser holds the script back itself, as it does on any page.
test("webkit draws the board when its style neither comes nor fails", { skip: !BROWSERS.includes("webkit") }, async () => {
  const own = await KINDS.webkit.launch();
  try {
    on = await Session.start({ browser: own });
    await stopsTheClock(on.page);
    await on.page.route("**/*.css", () => {});
    const app = on.page.waitForResponse((answer) => answer.url().endsWith(".js"));
    await on.page.goto(`${on.server.address}/app/${TEAMS.ours}/board`, { waitUntil: "commit" });
    await (await app).finished();
    await until(async () => {
      await on.page.clock.runFor(1000);
      return (await on.page.locator("#main [data-id]").count()) > 0;
    }, "the board");
  } finally {
    await on.context.close();
    await own.close();
  }
});

// Several tabs of a team stand in line for one lock, and the one that has it waits at the server for all of them.
describe("two tabs, in every browser", () => {
  const inLine = (page: Page) => page.evaluate(async () => (await navigator.locks.query()).pending!.length);
  const standsInLine = (page: Page) => until(async () => (await inLine(page)) === 1, "that one tab leads and the other stands in line");

  for (const kind of BROWSERS) {
    test(`${kind} loads each of them again, the one that leads and the one that waits, with a draft and with none`, async () => {
      const own = await KINDS[kind].launch();
      try {
        on = await Session.start({ browser: own });
        const { id } = on.some(({ list }) => list === "todo");
        let leads = await on.open(`board/${id}`);
        await until(() => on.board().waiters() === 1, "that the first tab waits at the server");
        let waits = await on.open(`board/${id}`, TEAMS.ours, await on.context.newPage());
        for (const page of [leads, waits]) page.on("dialog", (dialog) => void dialog.accept());
        for (const draft of ["", "Not sent yet"]) {
          for (const page of [leads, waits]) if (draft) await panel(page).getByPlaceholder("Comment").fill(draft);
          await standsInLine(waits);
          // The one that waits first: the other's place in the line is another's once it is loaded again.
          for (const page of [waits, leads]) {
            await page.reload();
            await panel(page).getByRole("button", { name: /^Edit/ }).waitFor();
            assert.equal(await panel(page).getByPlaceholder("Comment").inputValue(), draft);
            await standsInLine(page);
          }
          [leads, waits] = [waits, leads];
          const is = `Heard in both, ${draft || "with no draft"}`;
          elsewhere(on.board(), { do: "edit", id, title: { was: on.there(id).title, is } });
          await Promise.all([leads, waits].map((page) => panel(page).getByRole("heading", { name: is }).waitFor()));
          await until(() => on.board().waiters() === 1, "that one of them waits at the server");
        }
      } finally {
        await on.context.close();
        await own.close();
      }
    });

    test(`${kind} has a tab that was left and shown again while it loaded stand in line once`, async () => {
      const own = await KINDS[kind].launch();
      try {
        on = await Session.start({ browser: own });
        const page = await on.context.newPage();
        let go = () => {};
        const held = new Promise<void>((then) => (go = then));
        let asks = 0;
        await page.route("**/app/api/board", (route) => (asks++, held.then(() => route.continue())));
        const opened = on.open("board", TEAMS.ours, page);
        await until(() => asks === 1, "that the page asks for the board");
        for (const event of ["pagehide", "pageshow"]) await page.evaluate((event) => void dispatchEvent(new PageTransitionEvent(event, { persisted: true })), event);
        go();
        await opened;
        await until(() => on.board().waiters() === 1, "that the tab waits at the server");
        // The other lock that a page has says that what is written on it is still in a page.
        assert.deepEqual(await page.evaluate(async () => {
          const { held, pending } = await navigator.locks.query();
          return [held!, pending!].map((all) => all.filter(({ name }) => !name!.startsWith("brigade-drafts ")).length);
        }), [1, 0]);
      } finally {
        await on.context.close();
        await own.close();
      }
    });

    test(`${kind} has a tab that it kept stand in line once when it shows it again`, async () => {
      const own = await KINDS[kind].launch();
      try {
        on = await Session.start({ browser: own });
        await on.open("board");
        await until(() => on.board().waiters() === 1, "that the first tab waits at the server");
        const second = await on.open("board", TEAMS.ours, await on.context.newPage());
        const goes = (event: string) => second.evaluate((event) => void dispatchEvent(new PageTransitionEvent(event, { persisted: true })), event);
        await standsInLine(second);
        await goes("pagehide");
        await until(async () => (await inLine(second)) === 0, "that a page which is left stands in no line");
        await goes("pageshow");
        await standsInLine(second);
      } finally {
        await on.context.close();
        await own.close();
      }
    });
  }
});

for (const colorScheme of ["light", "dark"] as const) {
  withEachLetters(test, `what of a project is on the pages has names and contrast, ${colorScheme}`, async () => {
    on = await Session.start({ browser, context: { viewport: { width: 1440, height: 900 }, colorScheme, bypassCSP: true, reducedMotion: "reduce" } });
    withProjects(on.board());
    const one = (on.board().projects as unknown as { all: Map<string, { project: Project; requirements: Requirement[] }> }).all.get(LANTERN)!;
    one.project.releases = [{ id: "00000000000000a1", name: "1.4", published: "2026-12-18" }];
    for (const nth of [3, 7]) one.requirements[nth]!.coming = [{ version: "7b1c22d9", is: "holds", since: { releases: ["00000000000000a1"] }, at: "2026-12-13T09:00:00Z", by: "dana@example.com" }];
    const at = `projects/${LANTERN}`;
    const row = (page: Page, nth: number) => page.locator(`[id="${requirement(nth)}"]`);
    const see = async (name: string, path: string, act?: (page: Page) => Promise<unknown>) => {
      const page = await on.open(path);
      if (path === at) await page.getByRole("heading", { level: 1, name: "Lantern" }).waitFor();
      await act?.(page);
      await sound(page, `${name} ${colorScheme}`);
    };
    const press = (nth: number, key: string) => async (page: Page) => {
      await row(page, nth).focus();
      await page.keyboard.press(key);
      await dialog(page).waitFor();
    };
    await see("project", at, async (page) => {
      await page.getByRole("button", { name: "What it is for" }).click();
      await page.getByRole("button", { name: "What it is not to do" }).click();
      await row(page, 1).getByRole("button", { name: /^2 comments/ }).click();
    });
    await see("what changed", `${at}?since=2026-11-01`, async (page) => {
      await page.getByRole("button", { name: /^Show all/ }).click();
      await page.getByRole("button", { name: /^Since / }).click();
      await dialog(page).waitFor();
    });
    await see("a filter of it", at, (page) => page.getByRole("button", { name: "3 not yet" }).click());
    await see("a requirement written", at, async (page) => {
      await row(page, 3).focus();
      await page.keyboard.press("e");
      await page.getByLabel("Title of R3").waitFor();
    });
    await see("how true", at, press(2, "s"));
    await see("what serves it", at, press(9, "p"));
    await see("an answer to take back", at, press(3, "Shift+Z"));
    await see("a requirement added", at, async (page) => {
      await page.getByRole("button", { name: /^Add a requirement/ }).first().click();
      await dialog(page).waitFor();
    });
    await see("roadmap of a project", `roadmap?project=${LANTERN}`, (page) => page.locator("#main [data-id]").first().waitFor());
    await see("item of a project", `roadmap/${on.board().order[0]}`, (page) => panel(page).locator("dl").first().waitFor());
    await see("no such project", "projects/00000000000000ff", (page) => page.getByText("The board has no such project").waitFor());
    await see("does it hold", "roadmap", async (page) => {
      const goal = on.board().order.slice(0, 6).map((id) => on.board().held.get(id)!.whole).find(({ serves }) => serves?.includes(requirement(4)))!;
      elsewhere(on.board(), { do: "state", id: goal.id, is: "open" });
      await page.locator(`#main [data-id="${goal.id}"]`).first().focus();
      await page.keyboard.press("x");
      await dialog(page).getByRole("option", { name: /^Done/ }).click();
      await page.getByText("Work that serves it is done. Does it hold now?").waitFor();
    });
    const page = on.page;
    await page.setViewportSize({ width: 390, height: 780 });
    await see("project on a phone", at);
    assert.ok(await page.evaluate(() => document.querySelector("#main")!.scrollWidth <= innerWidth), "nothing of it is wider than a phone");
  });
}

/** What a screen reader is told, by the browser's own tree. Chromium alone lets a test read it. */
async function tree(page: Page): Promise<{ role: string; name: string }[]> {
  const devtools = await page.context().newCDPSession(page);
  const { nodes } = (await devtools.send("Accessibility.getFullAXTree")) as { nodes: { ignored: boolean; role?: { value: string }; name?: { value: string } }[] };
  await devtools.detach();
  return nodes.filter(({ ignored }) => !ignored).map(({ role, name }) => ({ role: role?.value ?? "", name: name?.value ?? "" }));
}

describe("a refusal while something is open over the page is there for a screen reader, in every browser", () => {
  for (const kind of BROWSERS) {
    test(`${kind} has it in what is uppermost, and takes nothing from who is choosing there`, async () => {
      const own = await KINDS[kind].launch();
      try {
        on = await Session.start({ browser: own });
        const page = await on.open();
        const form = dialog(page);
        const title = form.getByRole("textbox", { name: "Title" });
        const refuses = (why: string) => {
          on.server.switches.refuse = { code: "invalid_input", message: why, retryable: false };
          return hold(on);
        };
        /** It is said within what is uppermost, whose box still has the cursor and the words that were typed. */
        const isTold = async (words: string, typed: string, answer: () => void) => {
          const [box, alert] = [form.last().getByRole("combobox"), form.last().getByRole("alert")];
          await box.pressSequentially(typed);
          answer();
          await alert.getByText(words).waitFor();
          assert.equal(await alert.evaluate((element) => element.closest("dialog") === document.activeElement!.closest("dialog") && element.closest("dialog")!.matches(":modal")), true);
          assert.deepEqual([await box.inputValue(), await box.evaluate((element) => element === document.activeElement)], [typed, true]);
          if (kind !== "chromium") return;
          const said = await tree(page);
          assert.ok(said.some(({ role }) => role === "alert"), "an alert");
          assert.equal(said.filter(({ role, name }) => role === "StaticText" && name.includes(words)).length, 1, "once, and with its words");
        };
        // Over the composer, which stays for the next one.
        await page.keyboard.press("c");
        await form.getByRole("switch", { name: "Add another after it" }).check();
        await title.fill("One of a row");
        const first = refuses("A picker is open.");
        await title.press("ControlOrMeta+Enter");
        await form.getByRole("button", { name: /^Tags: / }).click();
        await isTold("“One of a row” was not added. A picker is open.", "we", first);
        // The composer has it once the picker is gone, and says it once.
        await page.keyboard.press("Escape");
        await until(async () => (await form.count()) === 1, "the picker gone");
        await form.getByText("A picker is open.").waitFor();
        assert.equal(await form.getByText("A picker is open.").count(), 1);
        if (kind === "chromium") assert.ok((await tree(page)).some(({ name }) => name.includes("A picker is open.")));
        // Over the page, when the composer has gone with the act.
        await form.getByRole("switch", { name: "Add another after it" }).uncheck();
        const second = refuses("The menu is open.");
        await title.fill("One by itself");
        await title.press("ControlOrMeta+Enter");
        await form.waitFor({ state: "detached" });
        await page.keyboard.press("ControlOrMeta+k");
        await isTold("“One by itself” was not added. The menu is open.", "ho", second);
      } finally {
        await own.close();
      }
    });
  }
});
