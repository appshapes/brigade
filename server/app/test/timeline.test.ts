// The timeline, in trial: what was written on work items along a day of the reader's own, and on one work item from its beginning.

import assert from "node:assert/strict";
import { after, before, describe, test, type TestFn } from "node:test";
import type { Browser, Page } from "playwright-core";
import { dayBeside, dayFrom, hoursOf, isComment, isOfEntry, marksOf, rowsOfDay, rowsOfOne, stepIn, timelineView } from "../src/core/timeline.ts";
import type { Written } from "../src/shapes.ts";
import { elsewhere, TEAMS } from "../standin/server.ts";
import { BROWSERS, dialog, KINDS, panel, Session, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";
import { inEachZone, inZones } from "./when.ts";
import { openOnes, writes, type Entry } from "./written.ts";

const HOUR = 3_600_000;
const entry = (item: string, at: string, more: Partial<Written> = {}): Written => ({ item, at, by: "sam", by_id: "p1", session: "worker", what: "commented", ...more });

test("a day is the reader's own, also one on which their clocks change", () => {
  const was = process.env.TZ;
  try {
    for (const [zone, day, from, hours] of [
      ["UTC", "2026-12-10", "2026-12-10T00:00:00.000Z", 24],
      ["Asia/Tokyo", "2026-12-10", "2026-12-09T15:00:00.000Z", 24],
      ["Asia/Kolkata", "2026-12-10", "2026-12-09T18:30:00.000Z", 24],
      ["America/Los_Angeles", "2026-12-10", "2026-12-10T08:00:00.000Z", 24],
      ["Europe/Berlin", "2026-03-29", "2026-03-28T23:00:00.000Z", 23],
      ["Europe/Berlin", "2026-10-25", "2026-10-24T22:00:00.000Z", 25],
    ] as const) {
      process.env.TZ = zone;
      const along = dayFrom(day);
      assert.equal(along.from.toISOString(), from, zone);
      assert.equal((along.until.getTime() - along.from.getTime()) / HOUR, hours, `${zone} ${day}`);
      const [first, , , , noon, ...rest] = hoursOf(along);
      assert.deepEqual([first!.at, rest.at(-1)!.at, rest.at(-1)!.hour], [0, 1, 0]);
      // Noon stands where noon is, and not in the middle of a day that is an hour shorter.
      assert.equal(noon!.at, (hours - 12) / hours);
      // Every entry of the day has its place on it, the last moment too.
      const last = entry("a", new Date(along.until.getTime() - 1).toISOString());
      for (const step of [30, 60, 120, 180]) for (const { at } of marksOf([entry("a", from), last], along, step)) assert.ok(at > 0 && at < 1, `${zone} ${step} ${at}`);
    }
  } finally {
    process.env.TZ = was;
  }
});

inEachZone(test, "the days beside a day, and what of an address is one", () => {
  assert.equal(dayBeside("2026-03-01", -1), "2026-02-28");
  assert.equal(dayBeside("2026-12-31", 1), "2027-01-01");
  assert.deepEqual(timelineView({ day: "2026-12-10", as: "list", of: "b1", by: "sam", person: "p1" }), { day: "2026-12-10", as: "list", of: "b1" });
  // Today has no day in its address, and neither has one that is none or is not here yet.
  const today = process.env.TZ === "UTC" ? "2027-01-01" : "2026-12-31";
  for (const day of [today, "2027-01-02", "2026-02-30", "yesterday", 3, undefined]) assert.deepEqual(timelineView({ day, as: "drawing" }), {});
});

test("a mark is of one entry or of several, and stands in the middle of its time", () => {
  assert.deepEqual([1200, 900, 700, 500, 300, 100].map(stepIn), [30, 30, 60, 60, 120, 180]);
  process.env.TZ = "UTC";
  const along = dayFrom("2026-12-10");
  const [one, two, three] = ["09:05", "09:55", "10:00"].map((at) => entry("a", `2026-12-10T${at}:00Z`)) as [Written, Written, Written];
  assert.deepEqual(marksOf([one, two, three], along, 60), [{ at: 9.5 / 24, entries: [one, two] }, { at: 10.5 / 24, entries: [three] }]);
  assert.equal(marksOf([one, two, three], along, 30).length, 3);
});

test("a day has a row for each work item, and a work item one for each member under each name of a session", () => {
  const [a, b, c, d] = [entry("a", "2026-12-10T09:00:00Z"), entry("b", "2026-12-10T10:30:00Z"), entry("a", "2026-12-10T11:00:00+01:00"), entry("c", "2026-12-10T09:30:00Z")] as const;
  // By the time and not by its letters: the third was written at ten, before the second.
  assert.deepEqual(rowsOfDay([a, d, b, c]).map(({ key, entries }) => [key, entries.length]), [["b", 1], ["a", 2], ["c", 1]]);
  const of = [entry("a", "1"), entry("a", "2", { by_id: "p2" }), entry("a", "3", { session: "lead" }), { item: "a", at: "4", by: "sam", by_id: "p1", what: "moved" }, entry("a", "5")];
  assert.deepEqual(rowsOfOne(of).map(({ entries }) => entries.map(({ at }) => at).join("")), ["15", "2", "3", "4"]);
  assert.deepEqual(["commented", "commented; moved to Done", "wrote down a decision", "moved to Done", "tags changed"].map((what) => isComment({ what })), [true, true, true, false, false]);
  assert.ok(isOfEntry({ at: "1", by: "Sam E.", by_id: "p1" }, { at: "1", by: "sam", by_id: "p1" }));
  assert.ok(!isOfEntry({ at: "1", by: "sam", by_id: "p2" }, { at: "1", by: "sam", by_id: "p1" }));
  assert.ok(isOfEntry({ at: "1", by: "sam" }, { at: "1", by: "sam" }));
});

const marks = (page: Page) => page.locator(".mark-at");
const row = (page: Page, id: string) => page.locator(".its-row", { has: page.locator(`[data-id="${id}"]`) });
const says = (page: Page) => page.evaluate(() => document.activeElement?.getAttribute("aria-label") ?? document.activeElement?.textContent ?? "");
const DAY = "2026-12-10";

for (const name of BROWSERS) describe(`the timeline, in ${name}`, () => {
  let browser: Browser;
  before(async () => void (browser = await KINDS[name].launch()));
  after(() => browser.close());

  /** Ours with the timeline on for whoever looks, and the entries of a day, at the hours of the reader's own clock. */
  async function start(is: "everybody" | "some" | "off" = "everybody", options: Parameters<typeof Session.start>[0] = {}) {
    const on = await Session.start({ browser, ...options });
    const board = on.board();
    if (is !== "off") on.server.switches.trials.set(`${TEAMS.ours} timeline`, is === "some" ? board.people.map(({ id }) => id) : is);
    // What the board is made with has times of its own, some of them on these days.
    for (const { whole } of board.held.values()) {
      whole.history = whole.history.filter(({ at }) => at < "2026-12-08");
      whole.comments = whole.comments.filter(({ at }) => at < "2026-12-08");
    }
    const at = (hour: string, day = DAY) => new Date(`${day}T${hour}:00`).toISOString();
    const items = openOnes(board, 6);
    const put = (...entries: Entry[]) => writes(board, ...entries);
    return { on, board, at, items, put };
  }

  inZones<TestFn, []>(test)("a day has the entries of the reader's own day, each at its hour", async () => {
    const { on, at, items: [one, two, three], put } = await start();
    try {
      put(
        { on: one!, at: at("00:01"), what: "moved to Doing" }, { on: one!, at: at("23:58"), session: "worker", by: 1 },
        { on: two!, at: at("12:10"), session: "lead" }, { on: two!, at: at("12:20"), what: "tags changed", session: "lead" },
        // The days beside it, by a minute.
        { on: three!, at: new Date(Date.parse(at("00:00")) - 60_000).toISOString() }, { on: three!, at: at("00:00", "2026-12-11") },
      );
      const page = await on.open(`timeline?day=${DAY}`);
      await marks(page).first().waitFor();
      assert.equal(await page.locator(".its-row").count(), 2);
      // The one that was written on last first.
      assert.deepEqual(await page.locator(".its-row a").evaluateAll((all) => all.map((one) => (one as HTMLElement).dataset.id)), [one!.id, two!.id]);
      assert.deepEqual(await row(page, one!.id).locator(".mark-at").evaluateAll((all) => all.map((one) => (one as HTMLElement).dataset.is)), ["change", "comment"]);
      const labels = await marks(page).evaluateAll((all) => all.map((one) => one.getAttribute("aria-label")));
      assert.deepEqual(labels, [
        `${one!.number}, 00:01, ${labels[0]!.split(", ")[2]}, in the app: moved to Doing`, `${one!.number}, 23:58, ${labels[1]!.split(", ")[2]}`,
        `${two!.number}, 2 entries, 12:10 to 12:20`,
      ]);
      assert.match(labels[1]!, / in worker: commented$/);
      assert.equal(await row(page, two!.id).locator(".mark-at").innerText(), "2");
      assert.equal(on.server.asked.get("written"), 1);

      await page.getByRole("button", { name: "The day after" }).click();
      await row(page, three!.id).waitFor();
      assert.equal(await page.locator(".its-row").count(), 1);
      assert.match(page.url(), /day=2026-12-11/);
      await page.goBack();
      await row(page, one!.id).waitFor();
    } finally {
      await on.end();
    }
  });

  inZones<TestFn, []>(test)("today is not over, has no address of its own, and goes on by itself", async () => {
    const { on, board, items: [one] } = await start();
    try {
      const page = await on.open("timeline");
      await page.getByText("Nothing was written on a work item this day.").waitFor();
      const [day, before] = process.env.TZ === "UTC" ? ["Friday, January 1", "Thursday, December 31"] : ["Thursday, December 31", "Wednesday, December 30"];
      await page.getByRole("heading", { name: "Today" }).getByText(day!).waitFor();
      assert.equal(await page.getByRole("button", { name: "The day after" }).getAttribute("aria-disabled"), "true");
      elsewhere(board, { do: "comment", id: one!.id, text: "It is so." });
      await row(page, one!.id).locator(".mark-at").waitFor();
      await page.getByRole("button", { name: "The day before" }).click();
      await page.getByRole("heading", { name: "Yesterday" }).getByText(before!).waitFor();
      await page.getByText("Nothing was written on a work item this day.").waitFor();
      await page.getByRole("button", { name: "The day after" }).click();
      await page.getByRole("heading", { name: "Today" }).waitFor();
      assert.ok(!page.url().includes("day="));
    } finally {
      await on.end();
    }
  });

  test("pointing at a mark says who, in which session and what", async () => {
    const { on, at, items: [one], put } = await start();
    try {
      put(...["10:01", "10:02", "10:03", "10:04", "10:05", "10:06"].map((hour): Entry => ({ on: one!, at: at(hour), by: 1, session: "search", what: hour === "10:02" ? "moved to Doing" : "commented" })));
      const page = await on.open(`timeline?day=${DAY}`);
      await marks(page).first().hover();
      const tip = page.locator(".its-tip");
      await tip.waitFor();
      const who = on.board().people[1]!.name.split("@")[0]!;
      const lines = (await tip.innerText()).split("\n");
      assert.equal(lines.length, 5);
      assert.ok(lines[1]!.startsWith("10:02 moved to Doing") && lines[1]!.includes(who) && lines[1]!.endsWith("in search"), lines[1]);
      assert.equal(lines[4], "and 2 more");
      await page.getByRole("button", { name: "The day before" }).hover();
      await tip.waitFor({ state: "detached" });
    } finally {
      await on.end();
    }
  });

  test("a mark opens its work item at that entry, a change in a fold too, and gives the focus back", async () => {
    const { on, at, items: [one, two], put } = await start();
    try {
      put(
        { on: one!, at: at("08:00"), session: "lead", text: "The first of them." },
        ...["09:00", "10:00", "11:00", "12:00"].map((hour, nth): Entry => ({ on: one!, at: at(hour), session: "worker", what: `tags changed; moved to step ${nth}` })),
        { on: one!, at: at("15:00"), session: "lead", text: "The one that is meant." }, { on: one!, at: at("15:10"), session: "lead", text: "The one after it." },
        { on: one!, at: at("16:00"), session: "worker", what: "commented; moved to Done", text: "It came with a change." },
        { on: two!, at: at("07:00") },
      );
      const page = await on.open(`timeline?day=${DAY}`);
      const its = row(page, one!.id).locator(".mark-at");
      const atEntry = (text: string) => until(async () => (await says(page)).includes(text), `the focus is on: ${text}`);
      await its.nth(5).click();
      await atEntry("The one that is meant.");
      assert.ok(await row(page, one!.id).evaluate((row) => row.classList.contains("is-open")));
      assert.match(page.url(), new RegExp(`/timeline/${one!.id}\\?day=${DAY}`));
      // With the panel open already, and into what stands folded there.
      await its.nth(2).focus();
      await page.keyboard.press("Enter");
      await atEntry("moved to step 1");
      await panel(page).getByRole("button", { name: "Fold these changes" }).waitFor();
      await its.nth(6).focus();
      await page.keyboard.press("Enter");
      await atEntry("It came with a change.");
      // The focus comes back to the mark, and not to the row.
      await page.keyboard.press("Escape");
      await panel(page).waitFor({ state: "detached" });
      await until(async () => (await says(page)).includes("16:00"), "the focus is on the mark");
    } finally {
      await on.end();
    }
  });

  for (const width of [1280, 1600]) test(`at ${width} wide, where the panel gathers the entries anew, the focus comes back to the mark`, async () => {
    const { on, at, items: [one, two], put } = await start("everybody", { context: { viewport: { width, height: 800 } } });
    try {
      put({ on: two!, at: at("07:00") }, { on: one!, at: at("08:10") }, { on: one!, at: at("12:10") }, { on: one!, at: at("13:40") }, { on: one!, at: at("20:00") });
      const page = await on.open(`timeline?day=${DAY}`);
      await marks(page).first().waitFor();
      await row(page, one!.id).locator(".mark-at").nth(2).focus();
      await page.keyboard.press("Enter");
      await panel(page).waitFor();
      await until(() => panel(page).evaluate((panel) => panel.contains(document.activeElement)), "the focus is in the panel");
      await page.keyboard.press("Escape");
      await panel(page).waitFor({ state: "detached" });
      await until(async () => /, 13:40, /.test(await says(page)), "the focus is on the mark");
      assert.equal(await page.locator('.mark-at[tabindex="0"]').count(), 1);
    } finally {
      await on.end();
    }
  });

  test("while the board is read anew, the day stays as it was", async () => {
    const { on, at, items: [one, two], put } = await start();
    try {
      put({ on: one!, at: at("08:00") }, { on: two!, at: at("09:00") });
      for (const [nth, as] of ["", "&as=list"].entries()) {
        const page = await on.open(`timeline?day=${DAY}${as}`);
        const all = page.locator(".timeline [data-id]");
        await until(async () => (await all.count()) === 2, "both are there");
        // The positions begin anew, and an act is answered before the board is.
        on.server.switches.failing.set("board", { code: "rate_limited", message: "Too many requests.", retryable: true });
        on.board().forget();
        await page.keyboard.press("c");
        await dialog(page).getByRole("textbox").first().fill(`Made meanwhile ${nth}`);
        await page.keyboard.press("ControlOrMeta+Enter");
        await page.locator(".told").getByText(`Made meanwhile ${nth}`).waitFor();
        assert.equal(await all.count(), 2);
        assert.deepEqual(on.faults.filter((fault) => /TypeError/.test(fault)), []);
        on.server.switches.failing.delete("board");
      }
    } finally {
      await on.end();
    }
  });

  test("the focus comes back to the first mark, also when another work item is above it since", async () => {
    const { on, board, at, items: [one, two], put } = await start("everybody", { context: { viewport: { width: 1280, height: 800 } } });
    try {
      put({ on: one!, at: at("08:10") }, { on: one!, at: at("08:40") }, { on: two!, at: at("07:00") });
      const page = await on.open(`timeline?day=${DAY}`);
      await marks(page).first().waitFor();
      await page.locator('.mark-at[tabindex="0"]').focus();
      const had = await says(page);
      assert.match(had, /08:10/);
      await page.keyboard.press("Enter");
      await panel(page).waitFor();
      put({ on: two!, at: at("15:00") });
      elsewhere(board, { do: "state", id: two!.id, is: "done" });
      await until(async () => (await marks(page).count()) === 3, "the new entry is there");
      await page.keyboard.press("Escape");
      await panel(page).waitFor({ state: "detached" });
      await until(async () => (await says(page)) === had, "the focus is on the mark");
    } finally {
      await on.end();
    }
  });

  test("a mark that was left takes no focus later, after the window became a little narrower", async () => {
    const { on, board, at, items: [one, two], put } = await start("everybody", { context: { viewport: { width: 1280, height: 800 } } });
    try {
      put({ on: one!, at: at("08:00") }, { on: two!, at: at("09:00") });
      const page = await on.open(`timeline?day=${DAY}`);
      await marks(page).first().waitFor();
      await marks(page).first().focus();
      await page.setViewportSize({ width: 1270, height: 800 });
      await until(() => page.evaluate(() => innerWidth === 1270), "it is narrower");
      // The drawing hears of it with the next picture, and draws itself anew in the one after.
      await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(drawn)))));
      assert.match(await says(page), /09:00/);
      await page.evaluate(() => (document.activeElement as HTMLElement).blur());
      put({ on: two!, at: at("15:00") });
      elsewhere(board, { do: "state", id: two!.id, is: "done" });
      await until(async () => (await marks(page).count()) === 3, "the new entry is there");
      assert.equal(await page.evaluate(() => document.activeElement === document.body), true);
    } finally {
      await on.end();
    }
  });

  test("the keys of the panel go from work item to work item, in the order of the rows and of the list", async () => {
    const { on, at, items: [one, two, three], put } = await start();
    try {
      put({ on: three!, at: at("08:00") }, { on: one!, at: at("08:10") }, { on: two!, at: at("12:10") }, { on: one!, at: at("13:40") });
      for (const as of ["", "&as=list"]) {
        const page = await on.open(`timeline/${one!.id}?day=${DAY}${as}`);
        // The keys go by what is drawn: the rows, and which work item is beside them.
        const isOpen = (id: string) => page.locator(`.timeline .is-open [data-id="${id}"], .timeline [data-id="${id}"][aria-current]`).first().waitFor();
        for (const { id } of [one!, two!, three!]) await page.locator(`.timeline [data-id="${id}"]`).first().waitFor();
        await isOpen(one!.id);
        for (const [key, to] of [["j", two], ["j", three], ["k", two], ["k", one]] as const) {
          await page.keyboard.press(key);
          await page.waitForURL(`**/timeline/${to!.id}?**`);
          await isOpen(to!.id);
        }
      }
    } finally {
      await on.end();
    }
  });

  withEachLetters(test, "a mark is pressed where it stands, also where a work item has many entries", async () => {
    const { on, at, items: [one], put } = await start("everybody", { context: { viewport: { width: 1280, height: 800 } } });
    try {
      put(...Array.from({ length: 56 }, (_, nth): Entry => ({ on: one!, at: at(`${String(8 + Math.floor(nth / 10)).padStart(2, "0")}:${String((nth % 10) * 6).padStart(2, "0")}`), session: "lead" })));
      const page = await on.open(`timeline/${one!.id}?day=${DAY}&of=${one!.id}`);
      await marks(page).nth(55).waitFor();
      assert.deepEqual(await marks(page).evaluateAll((all) => all.flatMap((mark) => {
        const { left, top, width, height } = mark.getBoundingClientRect();
        return document.elementFromPoint(left + width / 2, top + height / 2)?.closest("button") === mark ? [] : [mark.ariaLabel];
      })), []);
    } finally {
      await on.end();
    }
  });

  withEachLetters(test, "the days with the most entries have their names over one work item", async () => {
    const { on, at, items: [one], put } = await start("everybody", { context: { viewport: { width: 1024, height: 800 } } });
    try {
      const whole = on.there(one!.id);
      whole.history = [];
      const of = (day: string, count: number) => Array.from({ length: count }, (_, nth): Entry => ({ on: one!, at: at(`10:${String(nth).padStart(2, "0")}`, day) }));
      put(...of("2026-10-05", 1), ...of("2026-11-02", 2), ...of("2026-12-09", 15), ...of(DAY, 4));
      const page = await on.open(`timeline?day=${DAY}`);
      await marks(page).first().click();
      await page.getByRole("button", { name: `${one!.number} from its beginning` }).click();
      await page.locator(".in-order").waitFor();
      const names = page.locator(".its-axis .from");
      assert.ok((await names.allInnerTexts()).some((name) => name.includes("Dec 9")), String(await names.allInnerTexts()));
      const boxes = await names.evaluateAll((all) => all.map((one) => one.getBoundingClientRect().left));
      assert.ok(boxes.every((left, nth) => nth === 0 || left - boxes[nth - 1]! >= 90), boxes.join());
    } finally {
      await on.end();
    }
  });

  test("the keys go from mark to mark and from row to row", async () => {
    const { on, at, items: [one, two], put } = await start();
    try {
      put(
        { on: one!, at: at("08:00") }, { on: one!, at: at("12:00") }, { on: one!, at: at("20:00") },
        { on: two!, at: at("09:00") }, { on: two!, at: at("13:00") },
      );
      const page = await on.open(`timeline?day=${DAY}`);
      await marks(page).first().waitFor();
      assert.equal(await page.locator('.mark-at[tabindex="0"]').count(), 1);
      const press = async (key: string, text: string) => {
        await page.keyboard.press(key);
        assert.ok((await says(page)).includes(text), `${key}: ${await says(page)} and not ${text}`);
      };
      await row(page, one!.id).locator("a").focus();
      await press("ArrowRight", "08:00");
      await page.locator(".its-tip").waitFor();
      await press("ArrowRight", "12:00");
      await press("ArrowDown", "13:00");
      await press("ArrowUp", "12:00");
      await press("ArrowLeft", "08:00");
      await press("ArrowLeft", one!.title);
      await press("ArrowDown", two!.title);
      await press("ArrowUp", one!.title);
      // Where somebody was is the one stop for the Tab key.
      assert.match((await page.locator('.mark-at[tabindex="0"]').getAttribute("aria-label"))!, /08:00/);
      await press("Enter", "");
      await panel(page).waitFor();
    } finally {
      await on.end();
    }
  });

  test("one work item from its beginning asks the server for nothing, and has a row for each session", async () => {
    const { on, at, items: [one], put } = await start("some");
    try {
      put({ on: one!, at: at("08:00"), session: "lead" }, { on: one!, at: at("09:00"), session: "worker", what: "moved to Doing" }, { on: one!, at: at("10:00"), session: "lead", by: 1 }, { on: one!, at: at("11:00") });
      const page = await on.open(`timeline?day=${DAY}`);
      await page.getByText("Only some of the team have this page.").waitFor();
      await marks(page).first().click();
      await panel(page).getByRole("heading", { level: 1 }).waitFor();
      await until(() => (on.server.asked.get("item") ?? 0) > 0 && on.server.open().every((one) => one.includes("changes")), "nothing is on its way");
      const asked = () => [...on.server.asked].filter(([name]) => name !== "changes").toString();
      const before = asked();
      await page.getByRole("button", { name: `${one!.number} from its beginning` }).focus();
      await page.keyboard.press("Enter");
      await page.getByRole("button", { name: "The day", exact: true }).waitFor();
      // The button that was pressed is gone, and the way back has the focus.
      assert.equal(await says(page), "The day");
      const { history } = on.there(one!.id);
      assert.equal(await marks(page).count(), history.length);
      assert.equal(await page.locator(".its-row").count(), new Set(history.map(({ by_id, session }) => `${by_id} ${session}`)).size);
      await page.getByText("in their order, not to scale").waitFor();
      assert.match((await marks(page).last().getAttribute("aria-label"))!, /December 10, 2026, \d\d:00/);
      assert.equal(asked(), before);
      await page.keyboard.press("Enter");
      await page.getByRole("heading", { name: /December 10/ }).waitFor();
      assert.equal(await says(page), `${one!.number} from its beginning`);
      assert.equal(asked(), before);
    } finally {
      await on.end();
    }
  });

  test("the list has the same entries, and opens them too", async () => {
    const { on, at, items: [one, two], put } = await start();
    try {
      put({ on: one!, at: at("08:10"), session: "lead" }, { on: two!, at: at("08:20"), session: "worker", what: "moved to Doing" }, { on: one!, at: at("21:30"), text: "The last word." });
      const page = await on.open(`timeline?day=${DAY}`);
      await page.getByRole("button", { name: "List", exact: true }).click();
      const lines = page.locator(".its-hour a");
      await until(async () => (await lines.count()) === 3, "three lines");
      assert.deepEqual(await page.locator(".its-hour h3").allInnerTexts(), ["21:00", "08:00"]);
      assert.deepEqual(await lines.locator("time").allInnerTexts(), ["21:30", "08:20", "08:10"]);
      assert.match(page.url(), /as=list/);
      await lines.first().click();
      await until(async () => (await says(page)).includes("The last word."), "the comment has the focus");
      assert.equal(await page.locator('.its-hour a[aria-current="true"]').count(), 2);
    } finally {
      await on.end();
    }
  });

  test("whoever does not have it sees no trace of it, and a link from it leads to the board", async () => {
    const { on, items: [one] } = await start("off");
    try {
      const page = await on.open("home");
      await page.locator("nav.side").getByRole("link", { name: "Search" }).waitFor();
      assert.equal(await page.getByRole("link", { name: "Timeline" }).count(), 0);
      await page.keyboard.press("ControlOrMeta+k");
      await page.keyboard.type("timeline");
      assert.equal(await page.getByRole("option", { name: "The timeline" }).count(), 0);
      await page.keyboard.press("Escape");
      await on.open(`timeline/${one!.id}?day=${DAY}`);
      await panel(page).getByRole("heading", { level: 1 }).waitFor();
      await page.waitForURL(`**/board/${one!.id}`);
      for (const address of ["timeline", `timeline?day=${DAY}&of=${one!.id}`]) {
        await on.open(address);
        await page.waitForURL("**/board");
      }
      assert.equal(on.server.asked.get("written") ?? 0, 0);
    } finally {
      await on.end();
    }
  });

  test("an open page that loses it says so, and has a way to Home", async () => {
    const { on, at, items: [one, two], put } = await start();
    try {
      put({ on: one!, at: at("08:00") });
      const page = await on.open(`timeline?day=${DAY}`);
      await marks(page).first().waitFor();
      await page.getByRole("link", { name: "Timeline" }).first().waitFor();
      // The owner turned it off, and the page asks for another day.
      on.server.switches.trials.clear();
      await page.getByRole("button", { name: "The day before" }).click();
      await page.getByText("This page is no longer on for you.").waitFor();
      await page.getByText("It is in trial, and an owner of your team says who has it. Nothing is gone from the board.", { exact: true }).waitFor();
      assert.deepEqual(await page.locator(".empty button").allInnerTexts(), ["To Home"]);
      assert.equal(await page.locator("nav.side").getByRole("link", { name: "Timeline" }).count(), 0);
      // Somebody writes meanwhile, and the owner turns it on again: the day is not the one from before.
      put({ on: two!, at: at("09:00") });
      on.server.switches.trials.set(`${TEAMS.ours} timeline`, "everybody");
      await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange")));
      await page.getByRole("button", { name: "The day after" }).click();
      await row(page, two!.id).waitFor();
      assert.equal(await page.locator(".its-row").count(), 2);
      on.server.switches.trials.clear();
      await page.getByRole("button", { name: "The day after" }).click();
      await page.getByRole("button", { name: "To Home" }).click();
      await page.waitForURL("**/home");
      // Whoever owns the team says it themselves, and is taken there.
      on.server.switches.owns = true;
      on.server.switches.trials.set(`${TEAMS.ours} timeline`, "everybody");
      await on.open(`timeline?day=${DAY}`);
      await marks(page).first().waitFor();
      on.server.switches.trials.clear();
      await page.getByRole("button", { name: "The day after" }).click();
      await page.getByText("It is in trial, and you say who has it. Nothing is gone from the board.", { exact: true }).waitFor();
      await page.getByRole("button", { name: "See who has it" }).click();
      await page.waitForURL("**/people#in-trial");
    } finally {
      await on.end();
    }
  });

  test("nothing on it is a sum for a person, asks for one person alone, or joins two entries", async () => {
    const { on, at, items, put } = await start();
    try {
      put(...items.flatMap((one, nth): Entry[] => [{ on: one, at: at(`0${nth + 1}:00`), by: nth % 3, session: "lead" }, { on: one, at: at(`1${nth + 1}:00`), by: nth % 3 }]));
      const page = await on.open(`timeline?day=${DAY}&by=sam&person=${on.board().people[0]!.id}`);
      await marks(page).first().waitFor();
      // Whoever names a person in the address has the same page.
      assert.equal(await page.locator(".its-row").count(), items.length);
      const names = on.board().people.flatMap(({ name }) => [name, name.split("@")[0]!]);
      const text = await page.locator(".timeline").innerText();
      assert.deepEqual(names.filter((name) => text.includes(name)), []);
      assert.deepEqual(await page.locator(".timeline :is(button, select, input):not(.mark-at)").evaluateAll((all) => all.map((one) => one.getAttribute("aria-label") ?? one.textContent)), ["The day before", "The day after", "Drawing", "List"]);
      // In a row stand the lines of the hours and the marks, and nothing else.
      assert.equal(await page.locator(".its-line > :not(i, .mark-at)").count(), 0);
      assert.equal(await page.locator(".its-line > i").count(), 8 * items.length);
    } finally {
      await on.end();
    }
  });

  for (const width of [390, 320]) withEachLetters(test, `it fits a phone ${width} wide, where one work item has no drawing`, async () => {
    const { on, at, items: [one, two], put } = await start("some", { context: { viewport: { width, height: 800 } } });
    try {
      put(...Array.from({ length: 20 }, (_, nth): Entry => ({ on: nth % 2 ? one! : two!, at: at(`${String(nth + 3).padStart(2, "0")}:10`), by: nth % 3 })));
      const page = await on.open(`timeline?day=${DAY}`);
      await marks(page).first().waitFor();
      const isWithin = () => page.evaluate(() => document.querySelector(".timeline")!.scrollWidth <= document.querySelector(".timeline")!.clientWidth && document.documentElement.scrollWidth <= innerWidth);
      assert.ok(await isWithin(), "the drawing");
      // Marks beside each other are told apart.
      const lefts = await row(page, one!.id).locator(".mark-at").evaluateAll((all) => all.map((one) => one.getBoundingClientRect().left));
      assert.ok(lefts.every((left, nth) => nth === 0 || left - lefts[nth - 1]! >= 17.5), lefts.join());
      await page.getByRole("button", { name: "List", exact: true }).click();
      await page.locator(".its-hour").first().waitFor();
      assert.ok(await isWithin(), "the list");
      await on.open(`timeline/${one!.id}?day=${DAY}&of=${one!.id}`);
      await panel(page).getByRole("heading", { level: 1 }).waitFor();
      assert.equal(await page.getByRole("button", { name: /from its beginning/ }).count(), 0);
      assert.equal(await page.locator(".in-order").count(), 0);
    } finally {
      await on.end();
    }
  });
});
