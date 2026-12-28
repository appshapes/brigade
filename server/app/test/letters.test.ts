// A test that measures a page has it with the machine's own letters and with wide ones (work item 715).

import assert from "node:assert/strict";
import { test } from "node:test";
import type { Page } from "playwright-core";
import { BROWSERS, KINDS, Session } from "./browser.ts";
import { isWide, placeOf, withEachLetters } from "./letters.ts";

/** How wide a letter of the wide ones' words is, in regular and in bold together, by what stands in a page and by what a style writes there. */
const wide = (page: Page) => page.evaluate(() => {
  const mine = new CSSStyleSheet();
  mine.replaceSync('.of-this-test { position: fixed; font: 400 13px system-ui; letter-spacing: 0.02em; white-space: pre; } .of-this-test.is-bold { font-weight: 600; } .of-this-test[data-by]::after { content: attr(data-by); }');
  document.adoptedStyleSheets = [...document.adoptedStyleSheets, mine];
  const words = "What somebody who is asked reads of a work item";
  return ["is-there", "is-written"].map((how) => ["", "is-bold"].map((weight) => {
    const said = document.body.appendChild(Object.assign(document.createElement("p"), { className: `of-this-test ${weight}`, textContent: how === "is-there" ? words : "" }));
    if (how === "is-written") said.dataset.by = words;
    const { width } = said.getBoundingClientRect();
    said.remove();
    return width / 13 / words.length;
  }).reduce((sum, one) => sum + one / 2, 0));
});

for (const browser of BROWSERS) {
  withEachLetters(test, `${browser}: every page has the letters of its test, and so has all that is written on it`, async () => {
    const opened = await KINDS[browser].launch();
    const session = await Session.start({ browser: opened });
    try {
      await session.open("home");
      await session.page.reload();
      const other = await session.another();
      await other.goto(session.server.address);
      for (const page of [session.page, other])
        for (const by of await wide(page)) assert.ok(isWide() ? Math.abs(by - 0.612) < 0.005 : by > 0.4 && by < 0.61, `${by}`);
    } finally {
      await session.end();
      await opened.close();
    }
  });

  // The name of another that has them is in this one's.
  test(`${browser}: a test that measures without them fails, and one that asks where to point does not`, async () => {
    const opened = await KINDS[browser].launch();
    const session = await Session.start({ browser: opened });
    try {
      const page = await session.open("home");
      const body = page.locator("body");
      for (const measures of [
        () => page.evaluate(() => document.body.scrollWidth), () => page.evaluate("document.body.offsetHeight"), () => body.boundingBox(),
        () => page.mainFrame().evaluate(() => document.body.offsetTop), () => page.$eval("body", (one) => one.scrollHeight), () => page.evaluate(() => document.elementFromPoint(1, 1)?.localName),
        () => body.evaluate((one) => one.getBoundingClientRect().top), () => page.locator("a").evaluateAll((all) => all.map((one) => one.clientWidth)),
      ]) assert.throws(measures, /make it with withEachLetters/);
      for (const takes of [() => body.elementHandle(), () => page.$("body"), () => page.evaluateHandle(() => document.body)]) assert.throws(takes, /takes a locator and no handle/);
      assert.ok((await placeOf(body)).width > 0);
      assert.equal(await page.evaluate(() => document.body.localName), "body");
    } finally {
      await session.end();
      await opened.close();
    }
  });
}
