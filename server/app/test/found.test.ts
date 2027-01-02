// What the search finds of the projects: a requirement stands among the work items, says what it is and leads to its project's page
// (work item 669).

import assert from "node:assert/strict";
import { test } from "node:test";
import type { BrowserContextOptions, Locator, Page } from "playwright-core";
import { LANTERN, requirement, withProjects } from "../standin/made.ts";
import { elsewhere } from "../standin/server.ts";
import { BROWSERS, dialog, KINDS, saysToo, Session, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";

const box = (page: Page): Locator => page.getByRole("searchbox");
const hits = (page: Page): Locator => page.locator(".hits a");
const found = (page: Page, nth: number): Locator => page.locator(`.hits a[href$="projects/${LANTERN}#${requirement(nth)}"]`);
const isAt = (page: Page, nth: number) => until(() => page.evaluate((id) => document.activeElement?.id === id, requirement(nth)), "the focus on the requirement");
const words = (page: Page, text: string) => page.getByText(text, { exact: true });

for (const browser of BROWSERS) {
  const each = (name: string, run: (session: Session, page: Page) => Promise<void>, { hasProjects = true, context = {} }: { hasProjects?: boolean; context?: BrowserContextOptions } = {}) =>
    test(`${browser}: ${name}`, async () => {
      const opened = await KINDS[browser].launch();
      const session = await Session.start({ browser: opened, context });
      if (hasProjects) withProjects(session.board());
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
  /** What the page calls a requirement. */
  const titleOf = (session: Session, nth: number) => session.board().projects.requirement(requirement(nth)).title.text;

  each("a requirement is found by its label, says how it stands and of which project, and a press leads to it and Back to the words", async (session, page) => {
    await session.open("search");
    await words(page, "Search work items and requirements").waitFor();
    await words(page, "Titles, descriptions and comments, whatever became of them. Every word has to be somewhere in the one work item or requirement.").waitFor();
    assert.equal(await box(page).getAttribute("aria-label"), "Words in titles, descriptions and comments, or a number or label");
    await box(page).fill("r7");
    await found(page, 7).waitFor();
    assert.equal(await hits(page).first().getAttribute("href"), await found(page, 7).getAttribute("href"), "it stands first");
    assert.equal(await found(page, 7).locator(".number mark").innerText(), "R7", "what was typed is marked");
    assert.equal(await found(page, 7).locator(".title").innerText(), titleOf(session, 7));
    assert.equal(await found(page, 7).locator(".in").innerText().then((text) => text.replace(/\s+/g, " ")), "Not yet · Lantern");
    await found(page, 7).click();
    await isAt(page, 7);
    assert.equal(new URL(page.url()).hash, `#${requirement(7)}`);
    await page.goBack();
    await found(page, 7).waitFor();
    assert.equal(await box(page).inputValue(), "r7");
  });

  withEachLetters(each, "it stands among the work items, and the keys go through both and act on a work item alone", async (session, page) => {
    const text = titleOf(session, 1).split(" ").slice(0, 2).join(" ");
    const item = session.some(({ list }) => list === "doing");
    elsewhere(session.board(), { do: "edit", id: item.id, title: { was: item.title, is: `${titleOf(session, 1)} first` } });
    await session.open("search");
    await page.keyboard.type(text);
    // What was found for the first letters stands there until all of them are answered, and it is another list.
    await page.getByRole("status").filter({ hasText: / found$/ }).waitFor();
    await found(page, 1).waitFor();
    await page.locator(`.hits [data-id="${item.id}"]`).waitFor();
    const all = await hits(page).evaluateAll((all) => all.map((one) => one.getAttribute("href")!));
    const has = (nth: number) => until(() => page.evaluate((to) => document.activeElement?.getAttribute("href") === to, all[nth]!), `the focus on ${nth}`);
    const at = all.findIndex((to) => to.endsWith(`#${requirement(1)}`));
    await page.keyboard.press("ArrowDown");
    await has(0);
    for (let nth = 1; nth <= at; nth++) {
      await page.keyboard.press("j");
      await has(nth);
    }
    // The pointer rests on a work item: a key is still not for that one.
    const other = (await page.locator(".hits [data-id]").first().boundingBox())!;
    await page.mouse.move(other.x + 30, other.y + 10);
    await page.keyboard.press("x");
    await page.keyboard.press("a");
    assert.equal(await dialog(page).count(), 0, "nothing opens for a requirement");
    await page.keyboard.press("k");
    await has(at - 1);
    await page.keyboard.press("j");
    await page.keyboard.press("Enter");
    await isAt(page, 1);
  });

  each("a comment on it is searched, and one that was dropped is found and says so", async (session, page) => {
    elsewhere(session.board(), { do: "comment-requirement", id: requirement(3), text: "The quillwort grows here" });
    elsewhere(session.board(), { do: "mark-requirement", id: requirement(3), is: "dropped" });
    await session.open("search?words=quillwort");
    await found(page, 3).waitFor();
    assert.equal(await hits(page).count(), 1);
    assert.match(await found(page, 3).locator(".in").innerText(), /^Dropped/);
    assert.equal(await found(page, 3).locator(".excerpt mark").innerText(), "quillwort");
    await found(page, 3).click();
    await isAt(page, 3);
  });

  each("the menu finds them too, from their own page as well, whatever that one leaves out", async (session, page) => {
    await session.open("board");
    await page.keyboard.press("/");
    await page.keyboard.type("lantern r7");
    const option = dialog(page).getByRole("option", { name: titleOf(session, 7) });
    await option.waitFor();
    assert.equal(await dialog(page).locator('[data-group="Requirements"]').count(), 1);
    assert.match((await option.innerText()).replace(/\s+/g, " "), /^R7 .* Not yet · Lantern$/);
    await option.click();
    await isAt(page, 7);
    // The filter of the page leaves the other one out.
    await page.getByRole("group", { name: "Show only" }).getByRole("button", { name: /not yet/ }).click();
    await until(async () => (await page.locator(`[id="${requirement(1)}"]`).count()) === 0, "the page with some alone");
    await page.keyboard.press("/");
    await page.keyboard.type("lantern r1");
    await dialog(page).getByRole("option", { name: titleOf(session, 1) }).first().click();
    await isAt(page, 1);
  });

  each("Enter in the menu waits for what the words as they are find", async (session, page) => {
    await session.open("board");
    await page.keyboard.press("/");
    await page.keyboard.type("lantern r");
    await dialog(page).getByRole("option").first().waitFor();
    const first = await dialog(page).getByRole("option").first().innerText();
    assert.ok(!first.includes(titleOf(session, 7)), "another one stands first until then");
    await page.keyboard.type("7");
    await page.keyboard.press("Enter");
    await isAt(page, 7);
  });

  withEachLetters(each, "a click that left the focus on a requirement does not take a key from the work item that is pointed at", async (session, page) => {
    const item = session.some(({ list }) => list === "doing");
    elsewhere(session.board(), { do: "edit", id: item.id, title: { was: item.title, is: "Say what R7 is" } });
    await session.open("search?words=r7");
    await found(page, 7).waitFor();
    // A press that goes nowhere here, as one that opens another tab.
    await page.evaluate(() => addEventListener("click", (event) => (event.preventDefault(), event.stopPropagation()), { capture: true, once: true }));
    const box = (await found(page, 7).boundingBox())!;
    await page.mouse.click(box.x + 80, box.y + 10);
    await found(page, 7).evaluate((row) => (row as HTMLElement).focus());
    const other = (await page.locator(`.hits [data-id="${item.id}"]`).boundingBox())!;
    await page.mouse.move(other.x + 60, other.y + 8);
    await page.mouse.move(other.x + 80, other.y + 10);
    await page.keyboard.press("a");
    await dialog(page).waitFor();
  });

  each("one of a dropped project says so, and its page still opens there", async (session, page) => {
    elsewhere(session.board(), { do: "drop-project", id: LANTERN, dropped: true });
    await session.open("search?words=r7");
    await found(page, 7).waitFor();
    assert.equal(await found(page, 7).locator(".in").innerText().then((text) => text.replace(/\s+/g, " ")), "Not yet · dropped project Lantern");
    await found(page, 7).click();
    await isAt(page, 7);
  });

  each("one that cannot come to the top of the page is ringed, by the mouse and by a key", async (session, page) => {
    const isRinged = () => page.evaluate(() => getComputedStyle(document.activeElement!, "::after").borderTopStyle === "solid");
    await session.open("search?words=r12");
    await found(page, 12).click();
    await isAt(page, 12);
    assert.ok(await isRinged(), "by the mouse");
    await page.goBack();
    await found(page, 12).focus();
    await page.keyboard.press("Enter");
    await isAt(page, 12);
    assert.ok(await isRinged(), "by a key");
  });

  each("a way to a requirement on its own page rings it too, and so does the same one again", async (session, page) => {
    const isRinged = (nth: number) => until(() => page.evaluate((id) => document.activeElement?.id === id && getComputedStyle(document.activeElement!, "::after").borderTopStyle === "solid", requirement(nth)), `the ring on ${nth}`);
    await session.open(`projects/${LANTERN}`);
    const way = (nth: number) => page.locator(`a.label[href="#${requirement(nth)}"]`);
    await way(6).click();
    await isRinged(6);
    await way(11).focus();
    await page.keyboard.press("Enter");
    await isRinged(11);
    await way(11).click();
    await isRinged(11);
    // Typed over the address of the page.
    await page.evaluate((id) => void (location.hash = id), requirement(5));
    await isRinged(5);
  });

  each("a way to a part of the page gives it the focus and no ring", async (session, page) => {
    for (const part of ["comments", "what-changed"]) {
      const isPlain = async (how: string) => {
        await until(() => page.evaluate((id) => document.activeElement?.id === id, part), `the focus on ${part}, ${how}`);
        assert.equal(await page.evaluate(() => (document.activeElement as HTMLElement).dataset.ledTo), undefined, `${part}, ${how}`);
      };
      await session.open(`projects/${LANTERN}`);
      await page.locator(`[id="${part}"]`).waitFor();
      await page.evaluate((id) => void (location.hash = id), part);
      await isPlain("typed");
      await session.open(`projects/${LANTERN}#${part}`);
      await isPlain("opened there");
    }
  });

  withEachLetters(each, "the name of the project is whole where there is room", async (session, page) => {
    elsewhere(session.board(), { do: "rename-project", id: LANTERN, name: "The harbour master's office" });
    elsewhere(session.board(), { do: "drop-project", id: LANTERN, dropped: true });
    for (const width of [1440, 1000]) {
      await page.setViewportSize({ width, height: 900 });
      await session.open("search?words=r7");
      await found(page, 7).waitFor();
      // Where the title is long as well, which is a matter of the fonts, the two have half of the room each.
      const [is, whole, end, title] = await found(page, 7).evaluate((row) => {
        const [cut, end, title] = [".cut", ".in", ".title"].map((part) => row.querySelector(part)!);
        return [cut!.clientWidth, cut!.scrollWidth, end!.getBoundingClientRect().width, title!.getBoundingClientRect().width];
      });
      assert.ok(is! >= whole! || end! >= title! - 1, `${width}: ${is} of ${whole}, ${end} beside ${title}`);
      // In the menu as well, and what it asks for keeps the most of the row.
      await page.keyboard.press("Escape");
      await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
      await page.keyboard.press("/");
      await page.keyboard.type("r7");
      const option = dialog(page).getByRole("option", { name: titleOf(session, 7) });
      await option.waitFor();
      const [cut, name, row] = await option.evaluate((row) => [row.querySelector(".cut")!, row.querySelector(".and-how > span")!, row].map(({ clientWidth, scrollWidth }) => [clientWidth, scrollWidth] as const));
      assert.ok(cut![0] >= cut![1], `in the menu: ${cut}`);
      assert.ok(name![0] > row![0] / 2, `${name} of ${row}`);
      await page.keyboard.press("Escape");
    }
  });

  withEachLetters(each, "one that is the first under a heading is shown with it, and another clear of the line over it", async (session, page) => {
    for (const [nth, part] of [[5, "h2"], [6, ".need"]] as const) {
      await session.open(`search?words=lantern r${nth}`);
      await found(page, nth).click();
      await isAt(page, nth);
      const [over, first] = await page.evaluate((part) => {
        const [line, row] = [document.querySelector(".tally")!, document.activeElement!.closest("li")!];
        return [line.getBoundingClientRect().bottom, row.querySelector(part)!.getBoundingClientRect().top];
      }, part);
      assert.ok(first! >= over! + 8 && first! < over! + 40, `${nth}: ${first} under ${over}`);
    }
  });

  each("each kind is counted in its own number", async (session, page) => {
    elsewhere(session.board(), { do: "comment-requirement", id: requirement(2), text: "The quillwort grows here" });
    await session.open("search?words=quillwort");
    await words(page, "1 requirement found").waitFor();
    elsewhere(session.board(), { do: "comment-requirement", id: requirement(3), text: "The quillwort grows here" });
    await box(page).fill("quillwort grows");
    await words(page, "2 requirements found").waitFor();
    elsewhere(session.board(), { do: "comment", id: session.some(({ list }) => list === "doing").id, text: "The moonwort grows here" });
    elsewhere(session.board(), { do: "comment-requirement", id: requirement(4), text: "The moonwort grows here" });
    await box(page).fill("moonwort");
    await words(page, "1 work item, 1 requirement found").waitFor();
  });

  each("requirements take no work item's place, and each kind is counted", async (session, page) => {
    const board = session.board();
    const items = [...board.held.values()].slice(0, 45);
    for (const { whole } of items) elsewhere(board, { do: "comment", id: whole.id, text: "The quillwort grows here" });
    for (let nth = 1; nth <= 12; nth++) elsewhere(board, { do: "comment-requirement", id: requirement(nth), text: "The quillwort grows here" });
    await session.open("search?words=quillwort");
    await words(page, "45 work items, 12 requirements found").waitFor();
    assert.equal(await page.locator(".hits [data-id]").count(), 45);
  });

  each("with the line lost the menu says so", async (session, page) => {
    await session.open("board");
    await page.route("**/app/api/search", (route) => route.abort());
    await page.keyboard.press("/");
    await page.keyboard.type("quillwort");
    await dialog(page).getByText("The server could not be reached.").waitFor();
    assert.equal(await dialog(page).getByText("Nothing has these words.").count(), 0);
  });

  withEachLetters(each, "on a phone the end of a row is cut in the project's name and never in how it stands", async (session, page) => {
    elsewhere(session.board(), { do: "rename-project", id: LANTERN, name: "Everything for the skippers of the north coast" });
    await session.open("search?words=r7");
    await found(page, 7).waitFor();
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), "nothing is wider than the phone");
    const [end, row] = [await found(page, 7).locator(".in").boundingBox(), await found(page, 7).boundingBox()];
    assert.ok(end!.x + end!.width <= row!.x + row!.width + 1, "it stays inside its row");
    assert.ok(await found(page, 7).locator(".in").evaluate((end) => {
      const range = document.createRange();
      range.selectNode([...end.childNodes].find((one) => one.nodeType === Node.TEXT_NODE)!);
      return range.getBoundingClientRect().right <= end.querySelector(".cut")!.getBoundingClientRect().left;
    }), "the word is whole");
    await found(page, 7).tap();
    await isAt(page, 7);
  }, { context: { viewport: { width: 390, height: 844 }, hasTouch: true } });

  each("a team with no project has the search it had", async (session, page) => {
    await session.open("search");
    await words(page, "Search everything anybody wrote").waitFor();
    await words(page, "Titles, descriptions and comments, whatever became of the work item. Every word has to be somewhere in the work item.").waitFor();
    assert.equal(await box(page).getAttribute("aria-label"), "Words in titles, descriptions and comments, or a number");
  }, { hasProjects: false });
}
