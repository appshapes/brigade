// The line on a long work item that is done (work item 668): it leads to the comment that was written when it was moved to the list
// for finished work, where others stand after it.

import assert from "node:assert/strict";
import { test } from "node:test";
import type { BrowserContextOptions, Locator, Page } from "playwright-core";
import { commentAtMove } from "../src/core/ending.ts";
import type { Comment, Event, List } from "../src/shapes.ts";
import type { Whole } from "../standin/board.ts";
import { elsewhere } from "../standin/server.ts";
import { BROWSERS, dayWords, KINDS, panel, saysToo, Session, tabTo, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";
import { inZones } from "./when.ts";

const LISTS: List[] = [{ key: "todo", name: "Todo" }, { key: "done", name: "Done" }];
const LEE = { by: "Lee", by_id: "00000000000000a1" };
const KIM = { by: "Kim", by_id: "00000000000000a2" };
/** A time of one day, by its hour, minute and second. */
const at = (time: string): string => `2026-11-30T${time}Z`;
const says = (time: string, text: string, more: Partial<Comment> = {}): Comment => ({ at: at(time), ...LEE, session: "worker", text, ...more });
const did = (time: string, what: string, more: Partial<Event> = {}): Event => ({ at: at(time), ...LEE, session: "worker", what, ...more });
const BEFORE = ["08:00:00", "08:10:00", "08:20:00"].map((time) => says(time, "Before"));
const AFTER = [says("18:00:00", "After", KIM)];
const MOVED = did("12:00:00", "moved to Done");

/** What the line leads to, and how many comments stand after it. */
const found = (comments: Comment[], history: Event[] = [MOVED], more: { stands?: "done" | "dropped" | "lists"; list?: string; lists?: List[]; finished_list?: string | null } = {}) => {
  const { stands = "done", list = "done", lists = LISTS, finished_list = "done" } = more;
  const one = commentAtMove({ stands, list, comments, history }, { lists, finished_list });
  return one && [one.comment.text, one.after];
};

test("it is the last comment that the same session wrote before the move, or else the first after it", () => {
  assert.deepEqual(found([...BEFORE, says("11:59:58", "Landed"), ...AFTER]), ["Landed", 1]);
  assert.deepEqual(found([...BEFORE, says("11:55:00", "Checked"), says("12:00:00", "Landed"), says("12:01:00", "One thing more"), ...AFTER]), ["Landed", 2]);
  assert.deepEqual(found([...BEFORE, says("12:00:05", "Landed"), says("12:01:00", "One thing more"), ...AFTER]), ["Landed", 2]);
  assert.deepEqual(found([...BEFORE, says("11:59:58", "Landed"), ...AFTER], [did("08:00:00", "created in Todo"), did("12:00:00", "assigned to Lee; moved to Done; tagged web")]), ["Landed", 1]);
  // Whole seconds and parts of one are compared as times.
  assert.deepEqual(found([...BEFORE, says("12:00:00", "Landed"), ...AFTER], [{ ...MOVED, at: at("12:00:00.5") }]), ["Landed", 1]);
  // A person who has no session.
  const { session: _, ...byHand } = MOVED;
  const { session: __, ...landed } = says("11:58:00", "Landed");
  assert.deepEqual(found([...BEFORE, landed, says("11:59:00", "From a session"), ...AFTER], [byHand]), ["Landed", 2]);
});

test("there is none where nobody wrote at the move, where it is the last, and on a short one", () => {
  const landed = says("11:59:58", "Landed");
  assert.equal(found([...BEFORE, says("11:49:59", "Too early"), says("12:10:01", "Too late"), ...AFTER]), undefined);
  assert.equal(found([...BEFORE, { ...landed, ...KIM }, { ...landed, session: "another" }, ...AFTER]), undefined);
  assert.equal(found([...BEFORE, { ...landed, text: "", decision: { version: "0000000a", kind: "decision" } }, ...AFTER]), undefined);
  assert.equal(found([...BEFORE, ...AFTER.map((one) => ({ ...one, at: at("09:00:00") })), landed]), undefined);
  assert.equal(found([...BEFORE.slice(1), landed, ...AFTER]), undefined, "four comments are found by the eye");
});

test("it is the last move that counts, to the list that the work item is in now, and of work that is done", () => {
  const landed = says("11:59:58", "Landed");
  const comments = [...BEFORE, landed, says("15:00:00", "Landed again"), ...AFTER];
  assert.deepEqual(found(comments, [MOVED, did("14:00:00", "moved to Todo"), did("15:00:01", "moved to Done")]), ["Landed again", 1]);
  // This page moved it just now, and the server has not answered: the move there is an older one, to another list.
  assert.equal(found([...BEFORE, landed, ...AFTER], [did("12:00:00", "moved to Todo")]), undefined);
  assert.equal(found(comments, [MOVED], { stands: "dropped" }), undefined);
  assert.equal(found(comments, [MOVED], { stands: "lists", list: "todo" }), undefined);
  assert.equal(found(comments, [did("09:00:00", "created in Done")]), undefined);
  assert.equal(found(comments, [MOVED], { finished_list: null }), undefined);
  // The list has another name by now, and the history says it as the board does.
  assert.deepEqual(found(comments, [did("12:00:00", "moved to Shipped")], { lists: [{ key: "done", name: "Shipped" }] }), ["Landed", 2]);
});

const PHONE: BrowserContextOptions = { viewport: { width: 390, height: 844 }, hasTouch: true };
const PARAGRAPHS = Array.from({ length: 6 }, (_, nth) => `Paragraph ${nth + 1} of a comment that somebody wrote with care, so that it takes a few lines of the panel.`).join("\n\n");
const line = (page: Page): Locator => panel(page).locator(".when-done");
const way = (page: Page): Locator => line(page).getByRole("button", { name: "The comment when it was moved to Done" });

const time = (nth: number) => new Date(Date.UTC(2026, 10, 30, 6) + nth * 20 * 60_000).toISOString();
/** Makes one of the board a long one that is done: so many comments, one at the move, and so many after it. */
function long(session: Session, before: number, after: number): Whole {
  const { whole } = [...session.board().held.values()].find(({ whole }) => !whole.kind && whole.list === "done" && whole.state === "done")!;
  const by = { by: "Lee", by_id: session.board().people[1]!.id, session: "worker" };
  const texts = [...Array.from({ length: before }, (_, nth) => `Before ${nth + 1}`), "Landed on master", ...Array.from({ length: after }, (_, nth) => `After ${nth + 1}`)];
  whole.description = PARAGRAPHS;
  whole.comments = texts.map((text, nth) => ({ at: time(nth), ...by, text: `${text}\n\n${PARAGRAPHS}` }));
  // One change between any two comments, so that each is a part of its own.
  whole.history = texts.flatMap((_, nth) => [{ at: time(nth), ...by, what: "commented" }, { at: new Date(Date.parse(time(nth)) + 1000).toISOString(), ...by, what: nth === before ? "moved to Done" : "tagged web" }]);
  return whole;
}

/** The comment has the focus, and its first line is at the top of what the panel shows. */
async function isThere(page: Page): Promise<void> {
  await until(() => page.evaluate(() => !!document.activeElement?.matches(".comment") && document.activeElement.textContent!.includes("Landed on master")), "the focus on the comment");
  assert.notEqual(await page.evaluate(() => getComputedStyle(document.activeElement!).outlineStyle), "none", "it is seen which one was meant, by the mouse and by a tap too");
  const [top, body] = await page.evaluate(() => [document.activeElement!, document.querySelector(".beside .body")!].map((one) => one.getBoundingClientRect().top)) as [number, number];
  assert.ok(top >= body - 1 && top < body + 40, `it stands ${top - body} px below the top of the panel`);
}

for (const browser of BROWSERS) {
  const each = (name: string, run: (session: Session, page: Page) => Promise<void>, context: BrowserContextOptions = {}) =>
    test(`${browser}: ${name}`, async () => {
      const opened = await KINDS[browser].launch();
      const session = await Session.start({ browser: opened, context });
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

  withEachLetters(inZones(each), "a press on the line brings the comment to the top, and what comes after it is counted as it comes", async (session, page) => {
    const item = long(session, 5, 1);
    await session.open(`board/${item.id}`);
    await way(page).waitFor();
    assert.match(await line(page).innerText(), new RegExp(`^The comment when it was moved to Done, ${dayWords(time(5))}, and 1 comment after it$`));
    assert.ok(await line(page).evaluate((it) => it.previousElementSibling!.matches("dl") && it.nextElementSibling!.matches(".description")), "it stands between the facts and the description");
    await way(page).click();
    await isThere(page);
    assert.equal(new URL(page.url()).hash, "", "the address is the work item's still");
    elsewhere(session.board(), { do: "comment", id: item.id, text: "And one more" });
    await line(page).getByText("and 2 comments after it").waitFor();
    elsewhere(session.board(), { do: "state", id: item.id, is: "open" });
    elsewhere(session.board(), { do: "move", id: item.id, list: "doing" });
    await until(async () => (await line(page).count()) === 0, "no line on work that is open again");
  });

  withEachLetters(each, "the keys alone go there, past comments that are folded", async (session, page) => {
    const item = long(session, 8, 25);
    await session.open(`board/${item.id}`);
    await way(page).waitFor();
    assert.equal(await panel(page).getByText("Landed on master").count(), 0, "it is among those that are folded");
    // Safari goes to buttons with Tab only where its user has said so, and Playwright's WebKit does.
    await tabTo(page, way(page));
    await page.keyboard.press("Enter");
    await isThere(page);
    await page.keyboard.press("Escape");
    await until(async () => (await panel(page).count()) === 0, "the panel closed, as from any place in it");
  });

  withEachLetters(each, "on a phone the line keeps to the width, and a tap goes there", async (session, page) => {
    const item = long(session, 5, 12);
    await session.open(`board/${item.id}`);
    await way(page).waitFor();
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), "nothing is wider than the phone");
    await way(page).tap();
    await isThere(page);
  }, PHONE);

  each("a short one, one whose comment at the move is the last, and one that is not done have no line", async (session, page) => {
    const item = long(session, 5, 0);
    await session.open(`board/${item.id}`);
    await panel(page).getByText("Landed on master").waitFor();
    assert.equal(await line(page).count(), 0);
    long(session, 1, 2);
    await page.reload();
    await panel(page).getByText("Landed on master").waitFor();
    assert.equal(await line(page).count(), 0);
  });
}
