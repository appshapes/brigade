// A page beside an open work item, in a window that is narrow and no phone's (work items 684 and 708): each line has its title, and where
// there is no room for one the work item stands alone, as on a phone.

import assert from "node:assert/strict";
import { test } from "node:test";
import { LANTERN, withProjects } from "../standin/made.ts";
import { BROWSERS, KINDS, panel, saysToo, Session, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";

for (const browser of BROWSERS) {
  withEachLetters(test, `${browser}: Home shows its titles beside an open work item, and gives way to it where they have no room`, async () => {
    const opened = await KINDS[browser].launch();
    const session = await Session.start({ browser: opened });
    const { page } = session;
    try {
      const home = page.locator(".page.home");
      const line = page.getByRole("region", { name: "Your work" }).locator("a[data-id]").nth(1);
      const wide = (width: number) => page.setViewportSize({ width, height: 860 });
      /** The room of the narrowest title of a line, and whether the roadmap stands below the rest. */
      const seen = () =>
        home.evaluate((home) => {
          const [first, second] = [...home.querySelectorAll(".home-parts > *")].map((part) => part.getBoundingClientRect());
          const titles = [...home.querySelectorAll(".lines .title")].map((title) => title.getBoundingClientRect().width);
          return { least: Math.min(...titles), many: titles.length, isBelow: second!.top >= first!.bottom, isCut: document.querySelector("#main")!.scrollWidth > innerWidth };
        });

      // With nothing beside it nothing changes: two columns, as long as it is no phone.
      await wide(900);
      await session.open("home");
      await line.waitFor();
      assert.equal((await seen()).isBelow, false, "Home alone has two columns");

      const id = (await line.getAttribute("data-id"))!;
      await line.focus();
      await page.keyboard.press("Enter");
      await panel(page).waitFor();
      // With the side bar there is no room for both at 900.
      await until(async () => !(await home.isVisible()), "the work item alone");
      const box = (await panel(page).boundingBox())!;
      const stage = (await page.locator(".stage").boundingBox())!;
      assert.deepEqual([box.x, box.width], [stage.x, stage.width], "it has all the room");

      // The next one is a step away there too, and closing it is Home again, with the focus on its line.
      await panel(page).getByRole("button", { name: "The next one" }).click();
      await until(async () => !page.url().endsWith(id), "the next one");
      await panel(page).getByRole("button", { name: "The one before" }).click();
      await until(async () => page.url().endsWith(id), "the first again");
      await page.keyboard.press("Escape");
      await until(() => home.isVisible(), "Home again");
      await until(() => page.evaluate((id) => (document.activeElement as HTMLElement).dataset.id === id, id), "the focus on its line");

      await page.keyboard.press("Enter");
      await panel(page).waitFor();
      for (const width of [1000, 1100, 1200]) {
        await wide(width);
        const now = await seen();
        assert.ok(now.many > 5 && now.least > 150, `at ${width} each title has room: ${now.least}`);
        assert.deepEqual([now.isBelow, now.isCut], [true, false], `at ${width} one column, and nothing is wider than the page`);
      }
      await wide(1280);
      assert.equal((await seen()).isBelow, false, "a wide window has two columns, as before");
      // Without the side bar 900 has room for both.
      await wide(900);
      await page.keyboard.press("b");
      await until(() => home.isVisible(), "both, without the side bar");
      assert.ok((await seen()).least > 90, `each title has room: ${(await seen()).least}`);
    } catch (error) {
      await session.end().catch((faults: Error) => saysToo(error as Error, faults.message));
      await opened.close();
      throw error;
    }
    await session.end();
    await opened.close();
  });

  withEachLetters(test, `${browser}: every page gives way to an open work item where the two have no room, and is where it was when that is closed`, async () => {
    const opened = await KINDS[browser].launch();
    const session = await Session.start({ browser: opened });
    const { page } = session;
    try {
      withProjects(session.board());
      const all = [...session.board().held.values()].map(({ whole }) => whole);
      const goals = all.filter((item) => item.kind && item.project === LANTERN);
      const wide = (width: number) => page.setViewportSize({ width, height: 700 });
      const shown = page.locator(".stage > :first-child");
      /** The words of the path that are in sight, and those of them that are cut. */
      const path = () =>
        page.evaluate(() => {
          const words = [...document.querySelectorAll<HTMLElement>(".crumbs li:not(.of-item) > a")].filter((word) => word.getBoundingClientRect().width > 0);
          return { says: words.map((word) => word.textContent), cut: words.filter((word) => word.scrollWidth > word.clientWidth).map((word) => word.textContent) };
        });
      for (const [name, at, line, says] of [
        ["the board as rows", "board?as=list", ".rows a[data-id]", "Board"],
        ["the board as cards", "board?as=board", ".cards a[data-id]", "Board"],
        ["Home", "home", ".home .lines a[data-id]", "Home"],
        ["search", "search?words=the", ".hits a[data-id]", "Search"],
        ["the roadmap", "roadmap", `a[data-id="${goals[0]!.id}"]`, "Roadmap"],
        ["a project's page", `projects/${LANTERN}`, `a[data-id="${goals[0]!.id}"]`, "Lantern"],
      ] as const) {
        await wide(988);
        await session.open(at);
        // The last one that is in sight, so that the page has something to go back to.
        await page.locator(line).first().waitFor();
        const id = await page.evaluate((line) => [...document.querySelectorAll<HTMLElement>(line)].filter((one) => one.getBoundingClientRect().bottom < innerHeight).at(-1)?.dataset.id, line)
          ?? (await page.locator(line).first().getAttribute("data-id"))!;
        const one = page.locator(".stage > :first-child").locator(`a[data-id="${id}"]`).first();
        await one.focus();
        const before = (await one.boundingBox())!;
        await page.keyboard.press("Enter");
        await panel(page).waitFor();

        await until(async () => !(await shown.isVisible()), `${name}: the work item alone at 988`);
        const [box, stage] = [(await panel(page).boundingBox())!, (await page.locator(".stage").boundingBox())!];
        assert.deepEqual([box.x, box.y, box.width, box.height], [stage.x, stage.y, stage.width, stage.height], `${name}: it has all the room`);
        assert.deepEqual(await path(), { says: [says], cut: [] }, `${name}: the path begins with the page`);

        // Closing it gives the page back, with the focus on the line and the line where it stood.
        await page.keyboard.press("Escape");
        await until(() => shown.isVisible(), `${name}: the page again`);
        await until(() => page.evaluate((id) => (document.activeElement as HTMLElement).dataset.id === id, id), `${name}: the focus on its line`);
        const now = (await one.boundingBox())!;
        assert.ok(Math.abs(now.y - before.y) < 2, `${name}: the line stands where it stood, at ${before.y}, and not at ${now.y}`);

        await page.keyboard.press("Enter");
        await panel(page).waitFor();
        await wide(989);
        await until(() => shown.isVisible(), `${name}: both at 989`);
        assert.deepEqual((await path()).cut, [], `${name}: no word of the path is cut at 989`);
        assert.ok((await path()).says.length > 1, `${name}: the path has the team again`);
        await wide(761);
        await until(async () => !(await shown.isVisible()), `${name}: alone at 761`);
        await page.keyboard.press("b");
        await until(() => shown.isVisible(), `${name}: both at 761 without the side bar`);
        assert.deepEqual((await path()).cut, [], `${name}: nor at 761 without the side bar`);
        await page.keyboard.press("b");
      }
    } catch (error) {
      await session.end().catch((faults: Error) => saysToo(error as Error, faults.message));
      await opened.close();
      throw error;
    }
    await session.end();
    await opened.close();
  });
}
