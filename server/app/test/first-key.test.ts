// A key that comes in the first moment of a page (work item 827): it is pressed as soon as the page has what it is for, before React runs
// the effects that it puts off until the page is drawn, and no person and no test can be earlier.

import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { until } from "./browser.ts";
import { on } from "./chromium.ts";

/** Presses `key` once, in the same turn in which the first `what` comes into the page. */
const atOnce = ({ what, key }: { what: string; key: string }) => {
  const sees = new MutationObserver(() => {
    if (!document.querySelector(what)) return;
    sees.disconnect();
    document.body.dispatchEvent(new KeyboardEvent("keydown", { key, code: key.length === 1 ? `Key${key.toUpperCase()}` : key, bubbles: true, cancelable: true }));
    (window as { wasPressed?: boolean }).wasPressed = true;
  });
  sees.observe(document, { childList: true, subtree: true });
};

describe("a key in the first moment of a page", () => {
  const opens = async (path: string, what: string, key: string) => {
    await on.page.addInitScript(atOnce, { what, key });
    const page = await on.open(path);
    await page.waitForFunction(() => (window as { wasPressed?: boolean }).wasPressed);
    return page;
  };

  test("B hides the side bar", async () => {
    // A side bar with nothing in it stands there while the board is read, and has no key yet.
    const page = await opens("home", "#main", "b");
    await page.locator(".side").waitFor({ state: "hidden" });
  });

  for (const path of ["board", "roadmap"]) {
    test(`an arrow goes to the first row or card, on ${path}`, async () => {
      const page = await opens(path, "#main a[data-id]", "ArrowDown");
      await until(() => page.evaluate(() => document.activeElement?.matches("#main [data-id]") === true), "a card that has the focus");
      assert.equal(await page.locator("dialog[open]").count(), 0);
    });
  }
});
