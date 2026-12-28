// The tests are where and when `when.ts` says, in Node and in every browser, and not where and when the machine is (work item 705).

import assert from "node:assert/strict";
import { readdir, readFile } from "node:fs/promises";
import { test } from "node:test";
import { BROWSERS, KINDS, Session } from "./browser.ts";
import { inEachZone, ZONES } from "./when.ts";

const YEARS: Record<string, string> = { UTC: "2027-01-01", "America/Los_Angeles": "2026-12-31" };
/** The zone, the day there, the language and the time. */
const tells = () => [Intl.DateTimeFormat().resolvedOptions().timeZone, new Date().toLocaleDateString("sv"), Date.now()] as const;

for (const browser of BROWSERS)
  inEachZone(test, `${browser} is there with Node, and at one time`, async () => {
    const opened = await KINDS[browser].launch();
    const session = await Session.start({ browser: opened });
    try {
      const [zone, day, now] = tells();
      assert.equal(zone, process.env.TZ);
      if (zone in YEARS) assert.equal(day, YEARS[zone]);
      // A page that is loaded again and another person's are there too.
      await session.open("home");
      await session.page.reload();
      const other = await session.another();
      const [opens] = await Promise.all([session.page.waitForEvent("popup"), session.page.evaluate(() => void window.open("/app/"))]);
      await opens.waitForLoadState();
      for (const page of [session.page, other, opens]) {
        const [zoneThere, dayThere, nowThere] = await page.evaluate(tells);
        assert.deepEqual([zoneThere, dayThere, await page.evaluate(() => navigator.language)], [zone, day, "en-US"]);
        assert.ok(nowThere >= now && nowThere - now < 60_000, "one time");
      }
    } finally {
      await session.end();
      await opened.close();
    }
  });

test("every test has its pages from newContext, which says where and when they are", async () => {
  const files = (await readdir(import.meta.dirname)).filter((name) => name.endsWith(".test.ts") && name !== "when.test.ts");
  const texts = await Promise.all(files.map(async (name) => [name, await readFile(new URL(name, import.meta.url), "utf8")] as const));
  assert.deepEqual(texts.filter(([, text]) => /\.(newContext|newPage)\(\{|browser\.newPage\(/.test(text)).map(([name]) => name), []);
});

/** How a day is written here: by a function, by its parts on the calendar of the zone, or in words. */
const DAY = /\bdayWords\(|\.toLocaleDateString\(|\.toISOString\(\)\.slice\(|\bnew Date\(\d{4}, |\b(Jan(uary)?|Feb(ruary)?|March?|Apr(il)?|May|June?|July?|Aug(ust)?|Sep(tember)?|Oct(ober)?|Nov(ember)?|Dec(ember)?) \d/;

test("a file with a test that writes or reads a day has it run in each zone", async () => {
  assert.notEqual(ZONES[1], "UTC");
  const files = (await readdir(import.meta.dirname)).filter((name) => name.endsWith(".test.ts") && name !== "when.test.ts");
  const texts = await Promise.all(files.map(async (name) => [name, await readFile(new URL(name, import.meta.url), "utf8")] as const));
  const [writes, runs] = [DAY, /\bin(?:EachZone|Zones)\(/].map((what) => texts.filter(([, text]) => what.test(text)).map(([name]) => name));
  assert.deepEqual(writes!.filter((name) => !runs!.includes(name)), [], "make the test with inEachZone of when.ts");
  assert.ok(writes!.length > 5);
});
