// The product's mark on the pages and in the browser's tab: the logo's own files (`brand/`), and of those the one that was drawn
// for so many pixels and for a light or a dark page.

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { after, before, test } from "node:test";
import type { Browser, Page } from "playwright-core";
import { BRAND } from "../build.ts";
import { BROWSERS, KINDS, Session } from "./browser.ts";
import { withEachLetters } from "./letters.ts";

let browser: Browser;
before(async () => void (browser = await KINDS[BROWSERS[0]!].launch()));
after(() => browser.close());

/** The picture that the page's mark is drawn with, and how wide it stands there. */
const drawn = async (page: Page): Promise<{ svg: string; wide: number }> => {
  const mark = page.locator(".our-mark").first();
  const { image, wide } = await mark.evaluate((element) => ({ image: getComputedStyle(element).backgroundImage, wide: element.getBoundingClientRect().width }));
  return { svg: decodeURIComponent(/^url\("data:image\/svg\+xml,(.*)"\)$/s.exec(image)![1]!.replaceAll('\\"', '"')).trim(), wide };
};
const ofTheSet = async (name: string): Promise<string> => (await readFile(join(BRAND, name), "utf8")).trim();
const LIGHT = "icon/brigade-icon";
const DARK = "mark/brigade-mark-on-dark";

// A screen's, and what the page's size in the browser makes of one: 90% and 110% of an ordinary screen, 150% and 175% as Windows has them.
for (const deviceScaleFactor of [0.9, 1, 1.1, 1.5, 1.75, 2]) {
  withEachLetters(test, `the mark is the logo's own drawing for the page and the screen, at ${deviceScaleFactor} to a pixel`, async () => {
    const on = await Session.start({ browser, context: { colorScheme: "light", deviceScaleFactor } });
    const { page } = on;
    const is = async (file: string, wide: number) => {
      const is = await drawn(page);
      assert.deepEqual(is, { svg: await ofTheSet(`${file}.svg`), wide }, file);
      const shows = await page.evaluate((svg) => new Promise((done) => {
        const image = Object.assign(new Image(), { onload: () => done(true), onerror: () => done(false) });
        image.src = `data:image/svg+xml,${encodeURIComponent(svg)}`;
      }), is.svg);
      assert.ok(shows, `brand/${file}.svg is no picture that a browser shows`);
    };
    /** As the system has it, and then as somebody chose in this browser, against the system. */
    const inEachTheme = async (wide: number) => {
      const px = wide * deviceScaleFactor < 32 ? 16 : 32;
      await is(`${LIGHT}-${px}`, wide);
      await page.emulateMedia({ colorScheme: "dark" });
      await is(`${DARK}-${px}`, wide);
      await page.evaluate(() => void (document.documentElement.dataset.theme = "light"));
      await is(`${LIGHT}-${px}`, wide);
      await page.emulateMedia({ colorScheme: "light" });
      await page.evaluate(() => void (document.documentElement.dataset.theme = "dark"));
      await is(`${DARK}-${px}`, wide);
      // Paper is light, whatever somebody chose for the screen, and has more points than one.
      await page.emulateMedia({ media: "print", colorScheme: "dark" });
      await is(`${LIGHT}-32`, wide);
      await page.emulateMedia({ media: null, colorScheme: "light" });
    };
    await on.open();
    await inEachTheme(20);
    on.server.switches.signedOut = true;
    await page.goto(`${on.server.address}/app/sign-in`);
    await page.locator(".door h1").waitFor();
    await inEachTheme(32);
    await on.end();
  });
}

test("the logo's blue is the app's own", async () => {
  // The app's colours are `tokens.css`'s, and a change of the logo repaints nothing: here is where somebody hears that the two parted.
  const [, act] = /--act: light-dark\((#[0-9a-f]{6}),/.exec(await readFile(new URL("../src/tokens.css", import.meta.url), "utf8"))!;
  const [, tile] = /<rect [^>]*fill="(#[0-9a-f]{6})"/.exec(await ofTheSet(`${LIGHT}-32.svg`))!;
  assert.equal(tile, act, `brand/${LIGHT}-32.svg and --act in src/tokens.css`);
});

test("the browser's tab has the logo's icon, for each kind of screen, on every page", async () => {
  const on = await Session.start({ browser });
  for (const path of ["app", "app/sign-in"]) {
    await on.page.goto(`${on.server.address}/${path}`);
    const icons = on.page.locator('link[rel="icon"]');
    assert.deepEqual(await icons.evaluateAll((all) => all.map((one) => one.getAttribute("sizes"))), ["16x16", "32x32"], path);
    for (const [at, px] of [16, 32].entries()) {
      const icon = icons.nth(at);
      const [kind, bytes] = (await icon.getAttribute("href"))!.split(",");
      assert.equal(kind, "data:image/png;base64");
      assert.deepEqual(Buffer.from(bytes!, "base64"), await readFile(join(BRAND, `favicon/favicon-${px}.png`)));
      // The page's own policy lets it be shown.
      assert.equal(await icon.evaluate(async (link: HTMLLinkElement) => { const image = new Image(); image.src = link.href; await image.decode(); return image.naturalWidth; }), px);
    }
  }
  await on.end();
});
