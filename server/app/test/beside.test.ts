// Home beside an open work item, in a window that is narrow and no phone's (work item 684): each line has its title, and where
// there is no room for one the work item stands alone, as on a phone.

import assert from "node:assert/strict";
import { test } from "node:test";
import { BROWSERS, KINDS, panel, saysToo, Session, until } from "./browser.ts";

for (const browser of BROWSERS) {
  test(`${browser}: Home shows its titles beside an open work item, and gives way to it where they have no room`, async () => {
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
}
