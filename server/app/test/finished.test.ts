// The work that was finished, put off or dropped, in "What changed" on a project's page (work item 673).

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";
import type { Locator, Page } from "playwright-core";
import { atFirst, batchWords, byDay, linesOf, workTold, type Day } from "../src/core/changed.ts";
import type { Changed, Finished, Project, Stands } from "../src/shapes.ts";
import { LANTERN, withProjects } from "../standin/made.ts";
import { elsewhere } from "../standin/server.ts";
import { BROWSERS, dialog, KINDS, panel, saysToo, Session, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";
import { inEachZone } from "./when.ts";

const project = { ...(JSON.parse(await readFile(new URL("project.json", import.meta.url), "utf8")) as Project), comments: [] };
const noon = (day: number, minute = 0) => new Date(2026, 11, day, 12, minute).toISOString();
const goal = { id: "00000000000000a1", number: 180, title: "A note can be read in a browser", stands: "lists" as const };
const work = (number: number, day: number, stands: Stands, under?: typeof goal, by = "kim"): Finished => ({ item: { id: String(number), number, title: `Work ${number}`, stands }, ...(under && { under }), at: noon(day, number % 60), by });

inEachZone(test, "the work of a day is a line for each roadmap item: what is done, then what was put off, then what was dropped", () => {
  const finished = [work(9, 19, "dropped"), work(8, 19, "later", goal), work(7, 19, "done"), work(6, 19, "done", goal), work(5, 19, "done", goal, "dana"), work(4, 19, "done"), work(3, 18, "done", goal), work(2, 1, "done")];
  const days = byDay(project, [], "2026-12-10", 0, undefined, finished);
  assert.deepEqual(days.map(({ day, work }) => [day, work.map((one) => batchWords(one))]), [
    ["2026-12-19", [
      { says: "2 work items are done", title: "Under no roadmap item" },
      { says: "2 work items are done", title: "180 A note can be read in a browser" },
      { says: "8 was put off", title: "Work 8" },
      { says: "9 was dropped", title: "Work 9" },
    ]],
    ["2026-12-18", [{ says: "3 is done", title: "Work 3" }]],
  ]);
  assert.deepEqual(batchWords({ key: "", is: "later", all: finished.slice(0, 3) }), { says: "3 work items were put off", title: "Under no roadmap item" });
});

inEachZone(test, "work takes no place of what else changed in what the list opens with", () => {
  const news = (day: number, many: number): Changed[] => Array.from({ length: many }, (_, nth) => ({ what: "commented", requirement: project.requirements[nth]!.id, at: noon(day, nth), by: "kim" }));
  const batches = (day: number, many: number) => Array.from({ length: many }, (_, nth) => work(day * 100 + nth, day, "done", { ...goal, id: `a${nth}` }));
  const opens = (changed: Changed[], finished: Finished[]) => {
    const days = byDay(project, changed, "2026-12-01", 0, undefined, finished);
    return atFirst(days, 6).map(({ day, changed, work }: Day) => [Number(day.slice(8)), changed.length, work.length]);
  };
  const many = Math.min(4, project.requirements.length);
  assert.equal(many, 4, "the project of these tests has four requirements");
  // The work of the days down to that of the sixth, and none of the days before it.
  assert.deepEqual(opens([...news(19, 4), ...news(18, 4), ...news(17, 4)], [...batches(19, 3), ...batches(18, 2), ...batches(17, 1)]), [[19, 4, 3], [18, 2, 2]]);
  // Few of the rest are all there, with the work of their days, and the list is filled to six with work alone.
  assert.deepEqual(opens(news(18, 1), [...batches(19, 2), ...batches(17, 9)]), [[19, 0, 2], [18, 1, 0], [17, 0, 3]]);
  assert.deepEqual(opens(news(18, 1), [...batches(19, 9), ...batches(17, 9)]), [[19, 0, 9], [18, 1, 0]]);
  // Work alone, and a single line more.
  assert.deepEqual(opens([], [...batches(19, 4), ...batches(18, 9)]), [[19, 0, 4], [18, 0, 2]]);
  assert.deepEqual(opens([], batches(19, 7)), [[19, 0, 7]]);
  assert.equal(linesOf(byDay(project, news(19, 2), "2026-12-01", 0, undefined, batches(19, 3))), 5);
});

inEachZone(test, "where the server had more than it sent, a day has all of its work or none, and the rest is counted", () => {
  const news: Changed[] = [{ what: "commented", requirement: project.requirements[0]!.id, at: noon(18), by: "kim" }];
  const finished = [work(9, 19, "done"), work(8, 18, "done"), work(7, 17, "done"), work(6, 16, "done")];
  const numbers = (more: number, finished_more: number, all = finished) => {
    const { finished: told, older } = workTold({ changed: news, more, finished: all, finished_more });
    return [told.map(({ item }) => item.number), older];
  };
  assert.deepEqual(numbers(0, 0), [[9, 8, 7, 6], 0]);
  assert.deepEqual(numbers(3, 0), [[9, 8], 2]);
  // The oldest day that came can lack some of its work, so it is not told either.
  assert.deepEqual(numbers(0, 5), [[9, 8, 7], 6]);
  assert.deepEqual(numbers(3, 5), [[9, 8], 7]);
  // One day alone is told as far as it came.
  assert.deepEqual(numbers(0, 5, [work(9, 19, "done"), work(8, 19, "done")]), [[9, 8], 5]);
});

const changed = (page: Page): Locator => page.getByRole("region", { name: "What changed", exact: true });

for (const browser of BROWSERS) {
  const each = (name: string, run: (session: Session, page: Page) => Promise<void>, look: { width?: number; dark?: boolean } = {}) =>
    test(`${browser}: ${name}`, async () => {
      const opened = await KINDS[browser].launch();
      const session = await Session.start({ browser: opened });
      withProjects(session.board());
      if (look.width) await session.page.setViewportSize({ width: look.width, height: 800 });
      if (look.dark) await session.page.emulateMedia({ colorScheme: "dark" });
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
  /** Work of the project that is on the lists, under the roadmap item that has the most of it. */
  const some = (session: Session) => {
    // How each work item stands is made out when the board is read, and a test can come before the page does that.
    session.board().board("", "");
    const all = [...session.board().held.values()].map(({ whole }) => whole);
    const open = (id: string) => all.filter(({ kind, roadmap, stands }) => !kind && roadmap === id && stands === "lists");
    const goals = all.filter(({ kind, project, stands }) => kind && project === LANTERN && stands === "lists");
    const most = goals.sort((a, b) => open(b.id).length - open(a.id).length)[0]!;
    assert.ok(open(most.id).length >= 3, "a roadmap item with three open work items");
    return { goal: most, work: open(most.id) };
  };

  each("what was finished comes in by itself, is one line, and opens to each with who it was by the keyboard", async (session, page) => {
    await session.open(`projects/${LANTERN}`);
    const part = changed(page);
    await part.locator("header").waitFor();
    const { goal, work: [one, two, three] } = some(session);
    elsewhere(session.board(), { do: "state", id: one!.id, is: "done" });
    // One alone is named at once, and a press opens it.
    const alone = part.getByRole("link", { name: new RegExp(`^${one!.number} is done`) });
    await alone.click();
    await panel(page).waitFor();
    await page.keyboard.press("Escape");
    await until(() => page.evaluate((id) => !!document.activeElement?.matches(`#what-changed a[data-id="${id}"]`), one!.id), "the focus on what was pressed");
    elsewhere(session.board(), { do: "state", id: two!.id, is: "done" });
    const line = part.getByRole("button", { name: new RegExp(`^2 work items are done.* · ${goal.number} `, "s") });
    await line.waitFor();
    assert.equal(await line.getAttribute("aria-expanded"), "false");
    for (const key of ["Enter", "Space"]) {
      await line.focus();
      await page.keyboard.press(key);
      assert.equal(await line.getAttribute("aria-expanded"), "true", key);
      assert.equal(await line.evaluate((button) => document.activeElement === button), true, "the focus stays on it");
      assert.deepEqual(await line.locator("xpath=following-sibling::ul").locator("a .number").allInnerTexts(), [String(two!.number), String(one!.number)]);
      await page.keyboard.press(key);
      assert.equal(await line.locator("xpath=following-sibling::ul").count(), 0);
    }
    // It stays open while a third comes in.
    await line.click();
    elsewhere(session.board(), { do: "state", id: three!.id, is: "done" });
    const more = part.getByRole("button", { name: /^3 work items are done/ });
    await more.waitFor();
    assert.equal(await more.getAttribute("aria-expanded"), "true");
    // Safari goes from link to link with the option key held.
    await page.keyboard.press(browser === "webkit" ? "Alt+Tab" : "Tab");
    await page.keyboard.press("Enter");
    await panel(page).getByText(three!.title).first().waitFor();
    await page.keyboard.press("Escape");
    // What is taken up again is told no more, and what was dropped is a line of its own.
    elsewhere(session.board(), { do: "state", id: three!.id, is: "open" });
    await part.getByRole("button", { name: /^2 work items are done/ }).waitFor();
    elsewhere(session.board(), { do: "state", id: two!.id, is: "dropped" });
    await part.getByRole("link", { name: new RegExp(`^${two!.number} was dropped`) }).waitFor();
  });

  each("what the reader finishes and takes up again is told on their page, and the focus stays where a line becomes several", async (session, page) => {
    await session.open(`projects/${LANTERN}`);
    const part = changed(page);
    await part.locator("header").waitFor();
    const { work: [one, two, three] } = some(session);
    // By the reader's own hand, beside the page.
    await page.evaluate((id) => (location.href = `${location.pathname}/${id}`), one!.id);
    await panel(page).getByText(one!.title).first().waitFor();
    await panel(page).getByRole("button", { name: "Close work item" }).click();
    await dialog(page).getByRole("option", { name: /^Done/ }).click();
    await until(() => session.board().held.get(one!.id)!.whole.stands === "done", "it is done");
    const alone = part.getByRole("link", { name: new RegExp(`^${one!.number} is done`) });
    await alone.waitFor();
    // Opened from its line, which is one of two when it is closed.
    await page.keyboard.press("Escape");
    await alone.click();
    await panel(page).waitFor();
    elsewhere(session.board(), { do: "state", id: two!.id, is: "done" });
    const line = part.getByRole("button", { name: /^2 work items are done/ });
    await line.waitFor();
    await page.keyboard.press("Escape");
    await until(() => line.evaluate((button) => document.activeElement === button), "the focus on the line that has it now");
    // One again, and several again, with the focus on it.
    elsewhere(session.board(), { do: "state", id: one!.id, is: "open" });
    const other = part.getByRole("link", { name: new RegExp(`^${two!.number} is done`) });
    await other.waitFor();
    await until(() => other.evaluate((link) => document.activeElement === link), "the focus on the one that is left");
    elsewhere(session.board(), { do: "state", id: three!.id, is: "done" });
    await line.waitFor();
    await until(() => line.evaluate((button) => document.activeElement === button), "the focus on the two");
    // Another title is told too.
    elsewhere(session.board(), { do: "edit", id: three!.id, title: { was: three!.title, is: "Another name for it" } } as never);
    await line.click();
    await part.getByText("Another name for it").waitFor();
  });

  each("what is not told is counted by its kind, and the link at the top says that there is more", async (session, page) => {
    const { work: [one, two] } = some(session);
    for (const { id } of [one!, two!]) elsewhere(session.board(), { do: "state", id, is: "done" });
    await page.route("**/project-since", async (route) => {
      const response = await route.fetch();
      const answer = (await response.json()) as { result: { finished: Finished[] } };
      const { finished } = answer.result;
      // The last one is of an earlier day, which may have had more.
      const earlier = { ...finished.at(-1)!, at: new Date(Date.parse(finished[0]!.at) - 2 * 86_400_000).toISOString() };
      await route.fulfill({ response, json: { ...answer, result: { ...answer.result, finished: [finished[0], earlier], finished_more: 7 } } });
    });
    await session.open(`projects/${LANTERN}`);
    const part = changed(page);
    await part.locator(".lines li").first().waitFor();
    const all = part.getByRole("button", { name: /^Show all/ });
    if (await all.count()) await all.click();
    await part.getByText("And 8 older work items that were finished, put off or dropped, which are not shown.").waitFor();
    const lines = await part.locator(".day > .lines > li").count();
    await page.locator("header").getByRole("link", { name: `More than ${lines} ${lines === 1 ? "change" : "changes"} in the last 7 days` }).waitFor();
  });

  for (const look of [{ width: 390 }, { width: 320, dark: true }, { width: 1280, dark: true }]) {
    withEachLetters(each, `the work of a day fits a page of ${look.width} pixels${look.dark ? ", dark" : ""}`, async (session, page) => {
      // Two who go by one name are said by the whole of their addresses.
      const sam = session.board().people.find(({ name }) => name === "sam@example.com");
      const other = { ...sam!, id: "00000000000000f9", name: "sam@harbour-office.example.com" };
      session.board().people.push(other);
      await session.open(`projects/${LANTERN}`);
      await changed(page).locator("header").waitFor();
      for (const [nth, { id }] of some(session).work.slice(0, 3).entries()) session.board().act(`by one of two ${nth}`, { do: "state", id, is: "done" }, { person: nth === 1 ? other : sam! });
      session.board().wake();
      const line = changed(page).getByRole("button", { name: /^3 work items are done/ });
      await line.click();
      const wide = await page.evaluate(() => [document.documentElement.scrollWidth - innerWidth, ...[...document.querySelectorAll("#what-changed .batch, #what-changed .batch + ul a")].map((one) => one.scrollWidth - one.clientWidth)]);
      assert.ok(wide.every((over) => over <= 0), `something runs over the side: ${wide}`);
      const heights = await changed(page).locator(".batch + ul a").evaluateAll((all) => all.map((one) => one.getBoundingClientRect().height));
      assert.ok(heights.every((high) => high >= 36), `a line to press is too low: ${heights}`);
      // The person takes no room of the title.
      const all = changed(page).locator(".batch + ul a");
      assert.deepEqual((await all.locator(".end").allInnerTexts()).sort(), [sam!.name, sam!.name, other.name]);
      const titles = () => all.locator(".title").evaluateAll((all) => all.map((one) => Math.round(one.getBoundingClientRect().height)));
      const beside = await titles();
      await all.locator(".end").evaluateAll((all) => all.forEach((one) => (one as HTMLElement).style.setProperty("display", "none")));
      assert.deepEqual(beside, await titles());
    }, look);
  }
}
