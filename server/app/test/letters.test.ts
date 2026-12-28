// A test that measures a page has it with the machine's own letters and with wide ones (work item 715).

import assert from "node:assert/strict";
import { test } from "node:test";
import type { Page } from "playwright-core";
import { BROWSERS, KINDS, Session } from "./browser.ts";
import { isWide, placeOf, withEachLetters } from "./letters.ts";

/** How much wider than its own letters a text of a page is, by what stands in the page and by what a style writes there. */
const wider = (page: Page) => page.evaluate(() => ["", "::after"].map((part) => {
  const [letters, mine] = [[...document.adoptedStyleSheets], new CSSStyleSheet()];
  mine.replaceSync('#said { position: fixed; font: 500 13px var(--font); letter-spacing: 0.02em; white-space: pre; } #said[data-by="::after"]::after { content: "The same as before"; }');
  const said = document.body.appendChild(Object.assign(document.createElement("p"), { id: "said", textContent: part ? "" : "The same as before" }));
  said.dataset.by = part;
  const [now, own] = [[...letters, mine], [mine]].map((sheets) => {
    document.adoptedStyleSheets = sheets;
    return said.getBoundingClientRect().width;
  }) as [number, number];
  document.adoptedStyleSheets = letters;
  said.remove();
  return now / own;
}));

for (const browser of BROWSERS) {
  withEachLetters(test, `${browser}: every page has the letters of its test, and so has all that is written on it`, async () => {
    const opened = await KINDS[browser].launch();
    const session = await Session.start({ browser: opened });
    try {
      await session.open("home");
      await session.page.reload();
      const other = await session.another();
      const [opens] = await Promise.all([session.page.waitForEvent("popup"), session.page.evaluate(() => void window.open("/app/"))]);
      await opens.waitForLoadState();
      for (const page of [session.page, other, opens])
        for (const by of await wider(page)) assert.ok(isWide() ? by > 1.1 && by < 1.35 : by === 1, `${by}`);
    } finally {
      await session.end();
      await opened.close();
    }
  });

  test(`${browser}: a test that measures without them fails, and one that asks where to point does not`, async () => {
    const opened = await KINDS[browser].launch();
    const session = await Session.start({ browser: opened });
    try {
      const page = await session.open("home");
      const body = page.locator("body");
      for (const measures of [
        () => page.evaluate(() => document.body.scrollWidth), () => page.evaluate("document.body.offsetHeight"), () => body.boundingBox(),
        () => body.evaluate((one) => one.getBoundingClientRect().top), () => page.locator("a").evaluateAll((all) => all.map((one) => one.clientWidth)),
      ]) assert.throws(measures, /make it with withEachLetters/);
      assert.ok((await placeOf(body)).width > 0);
      assert.equal(await page.evaluate(() => document.body.localName), "body");
    } finally {
      await session.end();
      await opened.close();
    }
  });
}
