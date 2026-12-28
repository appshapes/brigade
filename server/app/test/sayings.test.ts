// What a session at an open work item in progress says of it: whose, how long ago, and since when the work is in its list.

import assert from "node:assert/strict";
import { test } from "node:test";
import type { Page } from "playwright-core";
import type { Saying } from "../src/shapes.ts";
import { agoOf, nearDay, sayingsOf, sayingsOn, sessionOf } from "../src/core/sayings.ts";
import { BROWSERS, KINDS, saysToo, Session, until } from "./browser.ts";
import { inEachZone } from "./when.ts";

const at = (minutes: number): string => new Date(Date.now() - minutes * 60_000).toISOString();

test("the one that begins with the number is first, then the latest, and one that names many is last", () => {
  const say = (text: string, minutes: number | undefined, more: Partial<Saying> = {}): Saying => ({ by: "sam", text, on: ["a"], ...(minutes !== undefined && { at: at(minutes) }), ...more });
  const all = [
    say("many", 1, { many: true, first: true }), say("undated", undefined), say("old", 60), say("begins", 90, { first: true }),
    say("begins with another", 30, { first: true, on: ["b", "a"] }), say("of another", 1, { on: ["b"] }), say("new", 2),
  ];
  assert.deepEqual(sayingsOn(all, "a").map(({ text }) => text), ["begins", "new", "begins with another", "old", "undated", "many"]);
});

test("the sessions of a person: the latest first, and those that say nothing at the end", () => {
  const say = (by_id: string | undefined, text: string, minutes?: number): Saying => ({ by: "x", ...(by_id && { by_id }), text, on: [], ...(minutes !== undefined && { at: at(minutes) }) });
  const people = [{ id: "1", name: "kim" }, { id: "2", name: "sam" }];
  const sayings = [say("1", "old", 60), say("1", ""), say("2", "theirs", 1), say("1", "undated"), say("1", "new", 2), say(undefined, "nobody knows whose")];
  assert.deepEqual(sayingsOf({ people, sayings }, "1").map(({ text }) => text), ["new", "old", "undated", ""]);
  assert.deepEqual(sayingsOf({ people, sayings }, "3"), []);
});

inEachZone(test, "whose session it is, how long ago and which day, in words", () => {
  const people = [
    { id: "1", name: "kim@example.com" }, { id: "2", name: "Sam Rivers", named: { label: "sam@example.com", by_id: "2", at: at(0) } }, { id: "3", name: "dana@example.com" },
  ];
  const of = (by: string, by_id?: string) => sessionOf({ people, you: "1" }, { by, ...(by_id && { by_id }), text: "", on: [] });
  assert.equal(of("kim@example.com", "1"), "Your session");
  assert.equal(of("sam@example.com", "2"), "Sam Rivers’s session (sam@example.com)");
  assert.equal(of("dana@example.com", "3"), "dana’s session");
  assert.equal(of("pat@example.com"), "pat’s session");
  assert.equal(of(""), "Somebody’s session");
  const now = new Date(2026, 11, 27, 14, 0).getTime();
  const before = (minutes: number) => new Date(now - minutes * 60_000).toISOString();
  assert.deepEqual([-3, 0, 1, 59, 60, 119, 120, 1439, 1440, 4000].map((minutes) => agoOf(before(minutes), now)), [
    "just now", "just now", "1 minute ago", "59 minutes ago", "1 hour ago", "1 hour ago", "2 hours ago", "23 hours ago", "1 day ago", "2 days ago",
  ]);
  assert.deepEqual([-5, 0, 14 * 60, 14 * 60 + 1, 38 * 60, 38 * 60 + 1].map((minutes) => nearDay(before(minutes), now)), ["today", "today", "today", "yesterday", "yesterday", undefined]);
});

const SAM = { by: "sam@example.com", by_id: "fedcba9876543210" };
const DANA = { by: "dana@example.com", by_id: "0123456789abcdef" };
const block = (page: Page) => page.locator(".beside .at-work");
const doing = (session: Session, nth = 0) => session.board().board("", "").items.filter(({ list, stands, kind }) => list === "doing" && stands === "lists" && !kind)[nth]!;

for (const browser of BROWSERS) {
  const each = (name: string, run: (session: Session, page: Page) => Promise<void>) =>
    test(`${browser}: ${name}`, async () => {
      const opened = await KINDS[browser].launch();
      const session = await Session.start({ browser: opened });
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

  each("an open work item in progress says what a session said of it, and follows it within a second", async (session, page) => {
    const { id, number } = doing(session);
    const other = doing(session, 1);
    session.board().say({ ...SAM, text: `${number}: half of it is built.`, at: at(20) });
    await session.open(`board/${id}`);
    await block(page).getByText(`“${number}: half of it is built.”`).waitFor();
    assert.match(await block(page).locator("li .quiet").innerText(), /^sam’s session, 20 minutes ago · In Doing since /);
    // It says something else, and then something of other work.
    session.board().say({ ...SAM, text: `${number}: all of it is built.`, at: at(0) });
    await block(page).getByText("all of it is built").waitFor({ timeout: 1500 });
    assert.match(await block(page).locator("li .quiet").innerText(), /^sam’s session, just now · /);
    session.board().say({ ...SAM, text: `${other.number}: begun.`, at: at(0) });
    await block(page).getByText(/^In Doing since .+, last change /).waitFor({ timeout: 1500 });
    assert.equal(await block(page).locator("li").count(), 0);
    // A session that the server knows no time of.
    session.board().say({ by: "pat@example.com", text: `#${number} is with me` });
    await block(page).getByText(/^pat’s session · In Doing since /).waitFor({ timeout: 1500 });
    assert.equal(await page.locator(".card .at-work").count(), 0);
  });

  inEachZone(each, "it goes with the work: nothing is said of what is not in progress", async (session, page) => {
    const { id, number } = doing(session);
    session.board().say({ ...SAM, text: `${number}: on it.`, at: at(3) });
    await session.open(`board/${id}`);
    await block(page).getByText("on it").waitFor();
    const by = { person: session.board().people[1]!, session: "" };
    session.board().act("back", { do: "move", id, list: "todo" }, by);
    await until(async () => (await block(page).count()) === 0, "gone with the list");
    session.board().act("again", { do: "move", id, list: "doing" }, by);
    await block(page).getByText("on it").waitFor({ timeout: 1500 });
    await block(page).getByText("In Doing since today").waitFor();
    // Both days are the same: it is said once.
    session.board().say();
    await until(async () => (await block(page).innerText()) === "In Doing since today", "since today, and no more");
    session.board().act("done", { do: "state", id, is: "done" }, by);
    await until(async () => (await block(page).count()) === 0, "gone with the work");
  });

  each("what is said while another tab opens is in that tab too", async (session, page) => {
    const { id, number } = doing(session);
    session.board().say({ ...SAM, text: `${number}: begun.`, at: at(3) });
    await session.open(`board/${id}`);
    await block(page).getByText("begun").waitFor();
    // The second tab has its answer, and listens to nobody yet.
    const other = await session.context.newPage();
    await other.route("**/app/api/board", async (route) => {
      const response = await route.fetch();
      session.board().say({ ...SAM, text: `${number}: finished.`, at: at(0) });
      await block(page).getByText("finished").waitFor();
      await route.fulfill({ response });
    });
    await session.open(`board/${id}`, undefined, other);
    await block(other).getByText("finished").waitFor({ timeout: 3000 });
  });

  inEachZone(each, "work that is moved is in its new list since today, before the server has heard of it", async (session, page) => {
    const { id } = doing(session);
    await session.open(`board/${id}`);
    await block(page).getByText(/^In Doing since (?!today)/).waitFor();
    let go = () => {};
    const held = new Promise<void>((over) => (go = over));
    await page.route("**/app/api/act", async (route) => {
      await held;
      await route.continue();
    });
    await page.locator(".beside").getByRole("button", { name: "Doing" }).click();
    await page.keyboard.type("Review");
    await page.keyboard.press("Enter");
    await until(async () => (await block(page).innerText()).startsWith("In Review since today"), "since today");
    assert.equal(session.there(id).list, "doing");
    go();
    await until(() => session.there(id).list === "review", "moved");
    assert.match(await block(page).innerText(), /^In Review since today/);
  });

  each("three stand there, and the rest at a press, where a key goes on", async (session, page) => {
    const { id, number } = doing(session);
    session.board().say(
      { ...DANA, text: `Leading ${number} and more.`, at: at(200) },
      { ...SAM, text: `QA: ${number} passed.`, at: at(5) },
      { ...SAM, text: `Work item ${number}: built.`, at: at(300) },
      { ...DANA, text: `Reading ${number}.`, at: at(60) },
      { ...DANA, text: `Reading ${number}.`, at: at(1000) },
    );
    await session.open(`board/${id}`);
    const texts = () => block(page).locator("li p").allInnerTexts();
    await block(page).getByText("built").waitFor();
    assert.deepEqual(await texts(), [`“Work item ${number}: built.”`, `“QA: ${number} passed.”`, `“Reading ${number}.”`]);
    assert.match(await block(page).locator(".since").innerText(), /^In Doing since /);
    await block(page).getByRole("button", { name: "Show 2 more" }).focus();
    await page.keyboard.press("Enter");
    await until(async () => (await texts()).length === 5, "all of them");
    assert.equal(await page.evaluate(() => document.activeElement?.querySelector("p")?.textContent), `“Leading ${number} and more.”`);
    assert.equal(await block(page).getByRole("button").count(), 0);
  });

  each("People says how many sessions somebody has, and opens to what each says", async (session, page) => {
    const [one, two] = [doing(session), doing(session, 1)];
    session.board().say(
      { ...SAM, text: "Cleaning up old pictures.", at: at(1500) },
      { ...SAM, text: `${one.number}: built, and ${two.number} is next.`, at: at(2) },
      { ...SAM, text: "" },
      { ...DANA, text: "" },
    );
    await session.open("people");
    const sams = page.getByRole("button", { name: "3 sessions of sam" });
    const line = page.locator(".folks > li", { has: page.getByRole("button", { name: /sessions? of sam/ }) });
    await sams.waitFor();
    assert.equal(await page.getByRole("button", { name: /^\d+ sessions? of/ }).count(), 2);
    await page.getByRole("button", { name: "1 session of dana" }).waitFor();
    assert.equal(await page.locator(".its-sessions").count(), 0);
    await sams.focus();
    await page.keyboard.press("Enter");
    await line.getByText("says nothing").waitFor();
    const says = () => line.locator(".its-sessions li").allInnerTexts().then((all) => all.map((text) => text.replace(/\s+/g, " ")));
    assert.deepEqual(await says(), [
      `“${one.number}: built, and ${two.number} is next.” ${one.number} ${one.title}, ${two.number} ${two.title} · 2 minutes ago`, "“Cleaning up old pictures.” 1 day ago", "says nothing",
    ]);
    // It is open while they go on, and what one says anew is there at once.
    session.board().say({ ...SAM, text: "Reading the mail.", at: at(0) });
    await line.getByText("“Reading the mail.”").waitFor({ timeout: 1500 });
    await page.getByRole("button", { name: "1 session of sam" }).waitFor();
    session.board().say({ ...SAM, text: `${two.number}: begun.`, at: at(0) });
    await line.getByRole("link", { name: `${two.number} ${two.title}` }).click();
    await page.getByRole("complementary", { name: new RegExp(`^Work item ${two.number}: `) }).getByText(`“${two.number}: begun.”`).waitFor();
    session.board().say();
    await until(async () => (await page.getByRole("button", { name: /^\d+ sessions? of/ }).count()) === 0, "gone with the last");
  });

  each("back on People the sessions are open as they were left, with the focus on what was pressed", async (session, page) => {
    const [one, two, three, four] = [0, 1, 2, 3].map((nth) => doing(session, nth));
    const all = [
      { ...SAM, text: `${one!.number}: built.`, at: at(2) },
      { ...SAM, text: `QA: ${one!.number} passed.`, at: at(9) },
      { ...SAM, text: `Leading ${one!.number}, ${two!.number}, ${three!.number} and ${four!.number}.`, at: at(30) },
    ];
    session.board().say(...all, { ...DANA, text: "Reading the mail.", at: at(1) });
    await session.open("people");
    const count = page.getByRole("button", { name: /sessions? of sam/ });
    const said = page.locator(".its-sessions > li");
    await count.click();
    // One that names many has the numbers alone, and each has its title for whoever cannot see it.
    assert.equal(await said.nth(2).locator("a").first().evaluate((link) => link.firstChild?.textContent), String(one!.number));
    await said.nth(2).getByRole("link", { name: `${two!.number} ${two!.title}`, exact: true }).waitFor();
    assert.equal(await said.nth(2).locator("a").nth(1).getAttribute("title"), two!.title);
    // Both name it: it is the second that was pressed.
    await said.nth(1).getByRole("link").press("Enter");
    await page.getByRole("complementary", { name: new RegExp(`^Work item ${one!.number}: `) }).waitFor();
    await page.goBack();
    const focus = () => page.evaluate(() => document.activeElement?.closest(".its-sessions li")?.querySelector("p")?.textContent ?? document.activeElement?.textContent ?? "");
    await until(async () => (await focus()) === `“QA: ${one!.number} passed.”`, "the focus is where it was");
    assert.equal(await count.getAttribute("aria-expanded"), "true");
    assert.equal(await page.getByRole("button", { name: /session of dana/ }).getAttribute("aria-expanded"), "false");
    // The way there and back again brings it there once more.
    await page.goForward();
    await page.getByRole("complementary", { name: new RegExp(`^Work item ${one!.number}: `) }).waitFor();
    await page.goBack();
    await until(async () => (await focus()) === `“QA: ${one!.number} passed.”`, "it is there again");
    // A sentence that is said anew keeps the focus on the work item it still names, and on the count when it names it no more.
    const [first, , third] = all;
    session.board().say(first!, { ...SAM, text: `QA: ${one!.number} is released.`, at: at(0) }, third!);
    await until(async () => (await focus()).includes(String(one!.number)) && !(await focus()).includes("passed"), "the focus is on the same work item");
    session.board().say({ ...SAM, text: "Reading the mail.", at: at(0) }, third!);
    await said.nth(1).getByRole("link").first().focus();
    session.board().say({ ...SAM, text: "Reading the mail.", at: at(0) });
    await until(async () => (await focus()).startsWith("1 session"), "the count has it");
    session.board().say({ ...DANA, text: "Reading the mail.", at: at(1) });
    await until(async () => (await page.evaluate(() => document.activeElement?.id)) === "main", "the page has it");
    session.board().say(...all);
    if ((await count.getAttribute("aria-expanded")) === "false") await count.click();
    // That session turned to other work meanwhile.
    await said.nth(2).getByRole("link", { name: String(four!.number) }).click();
    await page.getByRole("complementary", { name: new RegExp(`^Work item ${four!.number}: `) }).waitFor();
    session.board().say(...all.slice(0, 2));
    await page.goBack();
    await until(async () => (await focus()).startsWith("2 sessions"), "the count has it");
    // Somebody who comes to the page afresh finds it folded.
    await page.getByRole("link", { name: "Home", exact: true }).click();
    await page.getByRole("link", { name: "People", exact: true }).click();
    await count.waitFor();
    assert.equal(await said.count(), 0);
  });
}
