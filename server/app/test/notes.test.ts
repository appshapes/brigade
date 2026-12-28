// A comment that is for somebody (work item 639): it is written in the box, stands on their Home until they put it away or answer, and
// is put away in each of their browsers.

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { test } from "node:test";
import type { BrowserContextOptions, Locator, Page } from "playwright-core";
import type { Whole } from "../standin/board.ts";
import { elsewhere } from "../standin/server.ts";
import { BROWSERS, dialog, hold, KINDS, panel, saysToo, Session, until, waiting } from "./browser.ts";
import { withEachLetters } from "./letters.ts";

const PHONE: BrowserContextOptions = { viewport: { width: 390, height: 844 }, hasTouch: true };
const waits = (page: Page): Locator => page.getByRole("region", { name: "Comments and answers" });
const heading = (page: Page): Locator => waits(page).locator("h2");
const lines = (page: Page): Locator => waits(page).locator("li[data-note]");
/** Who has no name is called by the first part of the address. */
const called = (name: string): string => name.split("@")[0]!;
const box = (page: Page): Locator => panel(page).getByRole("textbox", { name: "Comment" });

/** Two work items: the person's own, and one of nobody's. */
const two = (session: Session): [mine: Whole, other: Whole] => {
  const you = session.board().people[0]!.id;
  return [session.some(({ assignee_id }) => assignee_id === you), session.some(({ assignee_id, comments }) => !assignee_id && comments.length === 0)];
};

for (const browser of BROWSERS) {
  const each = (name: string, run: (session: Session, page: Page) => Promise<void>, context: BrowserContextOptions = {}) =>
    test(`${browser}: ${name}`, async () => {
      const opened = await KINDS[browser].launch();
      const session = await Session.start({ browser: opened, context });
      // Nothing waits but what a test writes.
      for (const { whole } of session.board().held.values()) whole.comments = [];
      try {
        await run(session, session.page);
      } catch (error) {
        await session.end().catch((faults: Error) => saysToo(error as Error, faults.message));
        await opened.close();
        throw error;
      }
      await session.end();
      await opened.close();
    });

  each("a comment is for a teammate, with the keys alone, and says before it is sent what comes of it", async (session, page) => {
    const [, item] = two(session);
    const dana = session.board().people[1]!;
    dana.name = "Dana Field";
    await session.open(`board/${item.id}`);
    await box(page).focus();
    await page.keyboard.type("@");
    const pick = dialog(page);
    await pick.waitFor();
    // Somebody else first, and oneself last.
    const people = await pick.getByRole("option").allInnerTexts();
    assert.match(people[0]!, /Dana Field/);
    assert.match(people.at(-1)!, /Kim Ortiz/);
    await page.keyboard.press("Escape");
    await until(async () => (await box(page).inputValue()) === "@", "the letter, which is theirs to keep");
    await until(() => box(page).evaluate((it) => it === document.activeElement), "the focus in the box");
    await page.keyboard.press("Backspace");
    await page.keyboard.type("@");
    await pick.waitFor();
    await page.keyboard.type("dana");
    await page.keyboard.press("Enter");
    // At once: no letter is a key of the page's.
    await page.keyboard.type("Is this the address?");
    assert.equal(await box(page).inputValue(), "Is this the address?");
    const says = "It stands on Dana Field’s Home until they put it away or answer. It is not sent to Slack or mail. The whole team can read it.";
    await panel(page).getByText(says).waitFor();
    assert.equal(await box(page).evaluate((it) => document.getElementById(it.getAttribute("aria-describedby")!)?.textContent?.trim()), says);
    assert.equal(await panel(page).getByRole("button", { name: "For…" }).count(), 0);
    // It is kept with what is not sent.
    await page.reload();
    await panel(page).getByText(says).waitFor();
    assert.equal(await box(page).inputValue(), "Is this the address?");
    await panel(page).getByRole("button", { name: "Comment", exact: true }).click();
    await panel(page).locator(".story .by", { hasText: "for Dana Field" }).waitFor();
    await until(() => session.there(item.id).comments.at(-1)?.for_id === dana.id, "the comment at the server, with whom it is for");
    assert.equal(await panel(page).getByText(says).count(), 0, "the next one is for nobody");
    assert.equal(await panel(page).getByRole("button", { name: "Put away" }).count(), 0, "it is Dana's to put away");
  });

  each("whom it is for can be taken back, and one for oneself says so", async (session, page) => {
    const [, item] = two(session);
    await session.open(`board/${item.id}`);
    await panel(page).getByRole("button", { name: "For…" }).click();
    await dialog(page).getByRole("option", { name: /Kim Ortiz/ }).click();
    await panel(page).getByText("It stands on your own Home until you put it away. Nothing is sent. The whole team can read it.").waitFor();
    await panel(page).getByRole("button", { name: "Not for yourself" }).click();
    await panel(page).getByRole("button", { name: "For…" }).waitFor();
    await panel(page).getByRole("button", { name: "For…" }).click();
    await dialog(page).getByRole("option", { name: /Kim Ortiz/ }).click();
    await box(page).fill("Look at this on Monday");
    await panel(page).getByRole("button", { name: "Comment", exact: true }).click();
    await panel(page).locator(".story .by", { hasText: "for you" }).waitFor();
    await until(() => session.there(item.id).comments.length === 1, "the comment at the server");
    // The writer's own next comment is no answer to it.
    await box(page).fill("And bring the list");
    await panel(page).getByRole("button", { name: "Comment", exact: true }).click();
    await until(() => session.there(item.id).comments.length === 2, "the next one at the server");
    await session.open("home");
    await waiting(page, "Your note:");
    assert.equal(await lines(page).count(), 1);
    // It is their own, and nothing new to them.
    assert.equal(await heading(page).innerText(), "Comments and answers 1");
  });

  each("a note stands on Home whoever has the work item, stays when it was opened, and goes when it is put away", async (session, page) => {
    const [mine, item] = two(session);
    const you = session.board().people[0]!.id;
    elsewhere(session.board(), { do: "comment", id: mine.id, text: "Which one?" });
    elsewhere(session.board(), { do: "comment", id: item.id, text: "Look at the **second** page", for: you });
    await session.open("home");
    await waiting(page, "“Look at the second page”");
    await waiting(page, "“Which one?”");
    assert.equal(await heading(page).innerText(), "Comments and answers 2 new");
    assert.equal(await waits(page).getByRole("button", { name: /^Put away/ }).count(), 1, "a comment on their own work item goes when it is opened");
    await lines(page).locator("a").click();
    await panel(page).getByText("Look at the second page").waitFor();
    await page.keyboard.press("Escape");
    await until(async () => (await heading(page).innerText()) === "Comments and answers 2, 1 new", "one that was opened");
    await page.reload();
    await waiting(page, "“Look at the second page”");
    assert.equal(await lines(page).locator(".fresh-dot").count(), 0);
    assert.equal(await waits(page).locator("li[data-note], li:has([data-id])").last().getAttribute("data-row"), item.id, "what is new stands first");
    await lines(page).getByRole("button", { name: /^Put away/ }).click();
    await until(async () => (await lines(page).count()) === 0, "the line gone");
    await page.getByText(/^Put away: .+’s note on /).waitFor();
    await until(() => session.server.asked.get("note-away") === 1, "the server told");
    // It comes back where it stood, and is not announced.
    await page.keyboard.press("z");
    await until(async () => (await lines(page).count()) === 1, "the line back");
    assert.equal(await page.getByRole("button", { name: /new (things )?for you/ }).count(), 0);
    await until(() => session.server.asked.get("note-away") === 2, "the server told");
    await lines(page).locator("a").focus();
    await page.keyboard.press("h");
    await until(async () => (await lines(page).count()) === 0, "the line gone");
    await until(() => page.evaluate(() => document.activeElement !== document.body), "the focus on something");
    await until(() => session.server.asked.get("note-away") === 3, "the server told");
    // In each of their browsers.
    const other = await session.another();
    await session.open("home", undefined, other);
    await waiting(other, "“Which one?”");
    assert.equal(await lines(other).count(), 0);
  });

  each("of two on one work item, `h` puts away the one that is pointed at, and one that was not opened comes back new", async (session, page) => {
    const [mine] = two(session);
    const you = session.board().people[0]!.id;
    for (const text of ["The older", "The newer"]) {
      elsewhere(session.board(), { do: "comment", id: mine.id, text, for: you });
      await new Promise((then) => setTimeout(then, 5));
    }
    await session.open("home");
    await waiting(page, "“The newer”");
    const older = lines(page).filter({ hasText: "The older" });
    await older.locator("a").hover();
    await page.keyboard.press("h");
    await until(async () => (await older.count()) === 0, "the older one gone");
    assert.equal(await lines(page).filter({ hasText: "The newer" }).count(), 1);
    await until(async () => (await heading(page).innerText()) === "Comments and answers 1 new", "the count without it");
    await page.keyboard.press("z");
    await until(async () => (await heading(page).innerText()) === "Comments and answers 2 new", "it is new still");
  });

  each("a comment of their own answers it, one of their session does not, and it is put away where it is read", async (session, page) => {
    const [, item] = two(session);
    const [you] = session.board().people;
    elsewhere(session.board(), { do: "comment", id: item.id, text: "The first", for: you!.id });
    await session.open(`board/${item.id}`);
    const note = panel(page).locator(".comment[data-note]");
    await note.getByRole("button", { name: /^Put away/ }).waitFor();
    elsewhere(session.board(), { do: "comment", id: item.id, text: "Done, I think" }, you!.name);
    await panel(page).getByText("Done, I think").waitFor();
    assert.equal(await note.count(), 1, "a session of theirs has not answered for them");
    await box(page).fill("Yes, that one");
    const answer = hold(session);
    await panel(page).getByRole("button", { name: "Comment", exact: true }).click();
    await until(async () => (await note.count()) === 0, "nothing to put away, before the server says so");
    answer();
    await until(() => session.there(item.id).comments.some(({ answered }) => answered), "answered at the server");
    elsewhere(session.board(), { do: "comment", id: item.id, text: "The second", for: you!.id });
    await note.waitFor();
    await page.keyboard.press("Escape");
    await session.open(`board/${item.id}`);
    await note.waitFor();
    await page.locator("#main").focus();
    await page.keyboard.press("h");
    await until(async () => (await note.count()) === 0, "put away in the open work item");
    await session.open("home");
    await waits(page).waitFor({ state: "detached" }).catch(() => undefined);
    assert.equal(await lines(page).count(), 0);
  });

  each("a comment written while the page was offline answers nothing that came meanwhile", async (session, page) => {
    const [, item] = two(session);
    const [you] = session.board().people;
    elsewhere(session.board(), { do: "comment", id: item.id, text: "The first", for: you!.id });
    await session.open(`board/${item.id}`);
    await panel(page).locator(".comment[data-note]").waitFor();
    await page.context().setOffline(true);
    await box(page).fill("Yes, that one");
    await panel(page).getByRole("button", { name: "Comment", exact: true }).click();
    await until(async () => (await panel(page).locator(".comment[data-note]").count()) === 0, "the one that they had read is answered");
    elsewhere(session.board(), { do: "comment", id: item.id, text: "The second", for: you!.id });
    await page.context().setOffline(false);
    await until(() => session.there(item.id).comments.some(({ text }) => text === "Yes, that one"), "it went out");
    assert.deepEqual(session.there(item.id).comments.map(({ text, answered }) => [text, answered]).slice(-3), [["The first", true], ["The second", undefined], ["Yes, that one", undefined]]);
    await panel(page).locator(".comment[data-note]").filter({ hasText: "The second" }).waitFor();
    await session.open("home");
    await lines(page).filter({ hasText: "The second" }).waitFor();
    assert.equal(await lines(page).count(), 1);
  });

  for (const [width, context] of [[1280, {}], [390, PHONE]] as const) {
    withEachLetters(each, `a long name is cut in the box, and what puts a note away stands at the end of its first line, at ${width}`, async (session, page) => {
      const [, item] = two(session);
      const [you, dana] = session.board().people;
      dana!.name = "Dana Alexandra Field-Montgomery of the Northern Harbour Office";
      elsewhere(session.board(), { do: "comment", id: item.id, text: "Both keys are at the desk", for: you!.id }, you!.name);
      await session.open("home");
      await waiting(page, "Your session’s note:");
      await session.open(`board/${item.id}`);
      const by = panel(page).locator(".comment[data-note] .by");
      const [line, put] = [(await by.boundingBox())!, (await by.getByRole("button", { name: /^Put away/ }).boundingBox())!];
      assert.ok(put.y < line.y + 8 && put.height >= (width === 390 ? 38 : 28), `the button at ${put.y}, ${put.height} high, the line at ${line.y}`);
      const over = await by.evaluate((it) => {
        const end = it.querySelector("button")!.getBoundingClientRect().left;
        return [...it.querySelectorAll(":scope > :not(button)")].filter((one) => one.getBoundingClientRect().right > end + 8).length;
      });
      assert.equal(over, 0, "nothing under the button");
      await panel(page).getByRole("button", { name: "For…" }).click();
      await dialog(page).getByRole("option", { name: /Dana Alexandra/ }).click();
      await panel(page).getByRole("button", { name: /^Not for Dana/ }).waitFor();
      const past = await panel(page).evaluate((aside) => [...aside.querySelectorAll(".write, .write *")].filter((one) => one.getBoundingClientRect().right > aside.getBoundingClientRect().right).map((one) => one.className || one.tagName));
      assert.deepEqual(past, [], "nothing past the side of the panel");
    }, context);
  }

  each("what the server does not take comes back to the box with whom it is for", async (session, page) => {
    const [, item] = two(session);
    const [, dana] = session.board().people;
    await session.open(`board/${item.id}`);
    await box(page).fill("Too long for the board");
    await panel(page).getByRole("button", { name: "For…" }).click();
    await dialog(page).getByRole("option").first().click();
    session.server.switches.refuse = { code: "invalid_input", message: "The comment is too long.", retryable: false, details: { reason: "too_long", field: "text" } };
    await panel(page).getByRole("button", { name: "Comment", exact: true }).click();
    await until(async () => (await box(page).inputValue()) === "Too long for the board", "the comment in its box");
    await panel(page).getByText(`It stands on ${called(dana!.name)}’s Home`).waitFor();
    // With another text in the box, whom the first was for says nothing of that one.
    session.server.switches.refuse = { code: "invalid_input", message: "The comment is too long.", retryable: false, details: { reason: "too_long", field: "text" } };
    const answer = hold(session);
    await panel(page).getByRole("button", { name: "Comment", exact: true }).click();
    await box(page).fill("One for nobody");
    answer();
    await page.getByText("Too long for the board").first().waitFor();
    await page.getByText("The comment is too long.").first().waitFor();
    assert.deepEqual([await box(page).inputValue(), await panel(page).getByRole("button", { name: "For…" }).count()], ["One for nobody", 1]);
    assert.equal(session.there(item.id).comments.length, 0);
  });

  withEachLetters(each, "at a phone's width the button is in words, nothing is cut off, and light and dark hold by axe", async (session, page) => {
    const [, item] = two(session);
    const [you, dana] = session.board().people;
    dana!.name = "Alexandrina Featherstonehaugh-Cholmondeley of the harbour office";
    elsewhere(session.board(), { do: "comment", id: item.id, text: "Look at the second page, and then at the third one", for: you!.id }, dana!.name);
    const axe = await readFile(createRequire(import.meta.url).resolve("axe-core/axe.min.js"), "utf8");
    const holds = async (where: string) => {
      for (const colorScheme of ["light", "dark"] as const) {
        await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
        await page.evaluate(`window.axe || (() => { ${axe} })()`);
        const faults = (await page.evaluate("axe.run().then(({ violations }) => violations)")) as { id: string; nodes: { html: string }[] }[];
        assert.deepEqual(faults.map(({ id, nodes }) => [id, nodes[0]!.html]), [], `${where}, ${colorScheme}`);
      }
      assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), true, where);
    };
    await session.open("home");
    await waiting(page, /Look at the second page/);
    const put = await lines(page).getByRole("button").boundingBox();
    assert.ok(put && put.x >= 0 && put.x + put.width <= 390, JSON.stringify(put));
    assert.equal(await lines(page).locator("a .end").isVisible(), false);
    await holds("Home");
    await session.open(`board/${item.id}`);
    await panel(page).getByRole("button", { name: "For…" }).click();
    await dialog(page).getByRole("option").first().click();
    await panel(page).getByText(`It stands on ${dana!.name}’s Home`).waitFor();
    await holds("the box");
  }, PHONE);
}
