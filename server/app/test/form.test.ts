// The form of a few rows (work item 710), by where things stand to each other and never by a font: the people with their sessions and
// their buttons, a project's line, finished work unfolded, and the lists.

import assert from "node:assert/strict";
import { test } from "node:test";
import type { Page } from "playwright-core";
import { LANTERN, withProjects } from "../standin/made.ts";
import type { Whole } from "../standin/board.ts";
import { elsewhere, TEAMS } from "../standin/server.ts";
import { BROWSERS, KINDS, saysToo, Session, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";

const LONG = "Somebody who waits for the word of whoever owns the team reads that on every page they open, and what they wrote is theirs from then on";
const at = (minutes: number): string => new Date(Date.now() - minutes * 60_000).toISOString();

/** The rows of a list as numbers: where the words end, where what stands beside them begins, and the room there is. */
const rowsOf = (page: Page, rows: string) => page.locator(rows).evaluateAll((all) => all.map((row) => {
  const box = (one: Element | null | undefined) => {
    const found = one?.getBoundingClientRect();
    return found && { left: found.left, right: found.right, top: found.top, bottom: found.bottom };
  };
  return {
    row: box(row)!, words: box(row.querySelector(":scope > .face + span, :scope > span:not(.space, .face, .folds-it)"))!, count: box(row.querySelector(":scope > .folds-it > button")),
    buttons: [...row.querySelectorAll(":scope > button, :scope > .its-acts > button")].map((one) => box(one)!),
  };
}));

for (const browser of BROWSERS) {
  const one = (name: string, run: (session: Session, page: Page) => Promise<void>) =>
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
  const each = (name: string, run: (session: Session, page: Page) => Promise<void>) => withEachLetters(one, name, run);

  each("where a person's buttons have a line of their own, the words have all the room beside the sessions", async (session, page) => {
    const large = session.board(TEAMS.large);
    const [pat, kim] = ["pat", "Kim Ortiz"].map((name) => large.people.find((one) => one.name === name)!);
    large.say({ by: pat!.name, by_id: pat!.id, text: "Reading.", at: at(7) }, { by: kim!.name, by_id: kim!.id, text: "Writing.", at: at(9) });
    // At 755 a window is a phone's and its list is wider than a narrow one.
    for (const width of [390, 755, 768, 900]) {
      await page.setViewportSize({ width, height: 900 });
      await session.open("people", TEAMS.large);
      await page.getByRole("button", { name: "1 session of pat" }).waitFor();
      const rows = await rowsOf(page, ".folks > li");
      assert.equal(rows.length, 6);
      assert.equal(rows.filter(({ count }) => count).length, 2);
      for (const { row, words, count, buttons } of rows) {
        // The owner's own one button too.
        assert.ok(buttons.length > 0 && buttons.every(({ top }) => top >= Math.max(words.bottom, count?.bottom ?? 0)), `the buttons are below, at ${width}`);
        assert.ok(buttons[0]!.left < words.left, `they begin where the row does, at ${width}`);
        if (width < 761) continue;
        if (count) assert.ok(count.left - words.right <= 12 && row.right - count.right <= 12 && count.top < words.bottom, `the words end at the sessions, which stand at the end, at ${width}`);
        else assert.ok(row.right - words.right <= 12, `the words have the whole row, at ${width}`);
      }
      if (width === 755) continue;
      // The questions that wait for the owner: one with one button, and one with two.
      const asked = await rowsOf(page, "section:has(> h2:text-is('These wait for your word')) > .settings > li");
      assert.deepEqual(asked.map(({ buttons }) => buttons.length).sort(), [1, 2]);
      for (const { row, words, buttons } of asked) {
        if (buttons.length === 1) assert.ok(buttons[0]!.left - words.right <= 24 && row.right - buttons[0]!.right <= 12, `the words end at the button, at ${width}`);
        else assert.ok(row.right - words.right <= 12 && buttons.every(({ top }) => top >= words.bottom), `the words have the whole row, at ${width}`);
      }
      assert.equal(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth), 0);
    }
    // Where there is room for all of it, it is one line as before.
    await page.setViewportSize({ width: 1280, height: 900 });
    for (const { words, buttons } of await rowsOf(page, ".folks > li")) assert.ok(buttons.every(({ top, bottom }) => top < words.bottom && bottom > words.top));
  });

  each("somebody who does not own the team has the one button of the list beside their own name", async (session, page) => {
    for (const width of [390, 755, 768, 1280]) {
      await page.setViewportSize({ width, height: 900 });
      await session.open("people", TEAMS.ours);
      await page.locator(".folks > li").first().waitFor();
      const rows = (await rowsOf(page, ".folks > li")).filter(({ buttons }) => buttons.length > 0);
      assert.equal(rows.length, 1);
      const [{ row, words, buttons }] = rows as [(typeof rows)[number]];
      assert.ok(buttons.length === 1 && buttons[0]!.top < words.bottom && buttons[0]!.left >= words.right && row.right - buttons[0]!.right <= 12, `at ${width}: ${JSON.stringify(rows)}`);
    }
  });

  each("of what a session says the time stands first, and the title after it, however long", async (session, page) => {
    const board = session.board();
    const work = session.some(({ list, stands, kind }) => list === "doing" && stands === "lists" && !kind);
    session.there(work.id).title = LONG;
    const sam = board.people.find(({ name }) => name === "sam@example.com")!;
    board.say({ by: sam.name, by_id: sam.id, text: `${work.number}: built.`, at: at(7) });
    for (const width of [390, 768, 1280]) {
      await page.setViewportSize({ width, height: 900 });
      await session.open("people");
      await page.getByRole("button", { name: /^1 session of sam/ }).click();
      const line = page.locator(".its-sessions li > span").first();
      assert.equal((await line.innerText()).replace(/\s+/g, " "), `7 minutes ago · ${work.number} ${LONG}`);
      const [time, title] = await line.evaluate((line) => [line.querySelector("time")!, line.querySelector("a")!].map((one) => one.getClientRects()[0]!).map(({ top, left }) => ({ top, left })));
      assert.ok(Math.abs(time!.top - title!.top) < 2 && time!.left < title!.left, `they begin on one line at ${width}`);
    }
  });

  each("of a project's line only the title of what is in progress is cut, and never how many more there are", async (session, page) => {
    withProjects(session.board());
    const goals = [...session.board().held.values()].map(({ whole }) => whole).filter(({ kind, project }) => kind && project === LANTERN);
    for (const goal of goals) goal.title = LONG;
    // Two lines of releases, one out and one to come of each.
    const { projects } = session.board();
    projects.put({ ...projects.page(LANTERN), releases: ["plugin", "server"].flatMap((line, at) => [
      { id: `00000000000000a${at}`, line, name: "0.67.0", published: "2026-12-20" }, { id: `00000000000000b${at}`, line, name: "0.68.0" },
    ]) as never });
    await session.open("projects");
    const line = page.locator(".released-now", { has: page.locator(".of-now", { hasText: LONG }) });
    await line.waitFor();
    assert.match((await line.textContent())!, /^Released: plugin 0\.67\.0 and server 0\.67\.0 · Next: plugin 0\.68\.0 and server 0\.68\.0 · Now: /);
    // Its words stay together, wherever the line breaks.
    assert.match((await line.textContent())!, / and\u00a0\d+\u00a0more$/);
    for (const width of [1280, 1000, 900, 768, 390]) {
      await page.setViewportSize({ width, height: 900 });
      const is = await line.evaluate((line) => {
        // By the width of the words, to a hundredth of a pixel: a browser draws the dots for that, and scrollWidth is a whole number.
        const wide = (one: Node) => {
          const range = document.createRange();
          range.selectNodeContents(one);
          return range.getBoundingClientRect();
        };
        const [title, now] = [line.querySelector(".of-now")!, line.querySelector(":scope > :has(.of-now)")!];
        const releases = [...line.children].filter((one) => one !== now);
        const isCut = (one: Element) => getComputedStyle(one).display !== "inline" && wide(one).width - one.getBoundingClientRect().width > 0.01;
        return {
          cut: releases.filter(isCut).length, title: isCut(title.firstElementChild!), over: wide(title.nextSibling!).right - line.getBoundingClientRect().right,
          rows: new Set([...line.children].map((one) => Math.round(one.getBoundingClientRect().top))).size, room: line.getBoundingClientRect().width,
          // What all of it asks for, with as much of the title as says something.
          asks: releases.reduce((sum, one) => sum + one.getBoundingClientRect().width, 0) + title.getBoundingClientRect().left - now.getBoundingClientRect().left + wide(title.nextSibling!).width + 12 * parseFloat(getComputedStyle(title).fontSize),
        };
      });
      const at = `at ${width}: ${JSON.stringify(is)}`;
      assert.equal(is.cut, 0, `no release is cut ${at}`);
      assert.ok(is.over <= 0.5, `how many more there are stands inside ${at}`);
      // Beside the side bar and on a phone each part has a line of its own, and is whole.
      if (width < 800) assert.deepEqual([is.title, is.rows], [false, 3], at);
      else assert.deepEqual([is.title || is.rows > 1, is.rows === 1], [true, is.asks <= is.room], at);
    }
  });

  each("a short title of what is in progress is whole, with nothing left open behind it", async (session, page) => {
    withProjects(session.board());
    for (const title of ["Initial list filter", "Fill till", "\u{1F468}\u200d\u{1F469}\u200d\u{1F467} kin"]) {
      for (const { whole } of session.board().held.values()) if (whole.kind && whole.project === LANTERN) whole.title = title;
      for (const width of [768, 900, 1280]) {
        await page.setViewportSize({ width, height: 900 });
        await session.open("projects");
        const now = page.locator(".of-now", { hasText: title }).first();
        await now.waitFor();
        const [text, box, after] = await now.evaluate((now) => {
          const wide = (one: Node) => {
            const range = document.createRange();
            range.selectNodeContents(one);
            return range.getBoundingClientRect();
          };
          return [wide(now.lastElementChild!).width, now.getBoundingClientRect().width, wide(now.nextSibling!).left - wide(now.lastElementChild!).right];
        }) as [number, number, number];
        assert.ok(Math.abs(box - text) < 1 && after < 6, `“${title}” at ${width}: ${text} in ${box}, then ${after}`);
      }
    }
  });

  each("on a phone what somebody writes a name into gives way, and the button beside it stays inside", async (session, page) => {
    for (const [path, team] of [["people", TEAMS.large], ["lists", TEAMS.large]] as const)
      for (const width of [320, 340, 360, 375, 390]) {
        await page.setViewportSize({ width, height: 844 });
        await session.open(path, team);
        const form = page.locator("form.row");
        await form.waitFor();
        const [over, field] = await form.evaluate((form) => [
          form.querySelector("button")!.getBoundingClientRect().right - form.getBoundingClientRect().right, form.querySelector("input")!.getBoundingClientRect().width,
        ]) as [number, number];
        assert.ok(over <= 0.5 && field > 100, `${path} at ${width}: ${over} over, the field ${field}`);
      }
  });

  each("work that one person finished names nobody again, and that of several has each name under the title", async (session, page) => {
    const board = session.board();
    withProjects(board);
    const [sam, dana] = ["sam@example.com", "dana@example.com"].map((name) => board.people.find((one) => one.name === name)!);
    await session.open(`projects/${LANTERN}`);
    const changed = page.getByRole("region", { name: "What changed", exact: true });
    await changed.locator("header").waitFor();
    const all: Whole[] = [...board.held.values()].map(({ whole }) => whole);
    const goal = all.find(({ id, kind, project, stands }) => kind && project === LANTERN && stands === "lists" && all.filter((one) => one.roadmap === id && one.stands === "lists").length >= 5)!;
    const work = all.filter(({ roadmap, stands }) => roadmap === goal.id && stands === "lists");
    for (const { id } of work.slice(0, 2)) elsewhere(board, { do: "state", id, is: "done" });
    for (const [nth, { id }] of work.slice(2, 5).entries()) board.act(`other ${nth}`, { do: "state", id, is: "dropped" }, { person: nth ? dana! : sam! });
    board.wake();
    for (const width of [390, 768, 1280]) {
      await page.setViewportSize({ width, height: 900 });
      for (const [says, names] of [["2 work items are done", 0], ["3 work items were dropped", 3]] as const) {
        const batch = changed.locator("li", { has: page.locator(":scope > .batch", { hasText: says }) });
        if (width === 390) await batch.locator(".batch").click();
        const lines = batch.locator("ul a");
        await until(async () => (await lines.count()) === (names || 2), "each of them");
        assert.equal(await lines.locator(".end").count(), names, says);
        const at = await lines.evaluateAll((all) => all.map((one) => [".number", ".title", ".end"].map((part) => one.querySelector(part)?.getBoundingClientRect())).map(([number, title, end]) => [end ? end.left - title!.left : 0, end ? end.top - title!.bottom : 0, title!.left - number!.right]));
        assert.ok(at.every(([left, below, beside]) => Math.abs(left!) < 1 && below! >= -1 && beside! > 0), `${says} at ${width}: ${JSON.stringify(at)}`);
      }
    }
  });

  each("\"Show\" and \"Hide\" take the same width, and all beside them is in line", async (session, page) => {
    for (const width of [390, 768, 1000, 1280]) {
      await page.setViewportSize({ width, height: 900 });
      await session.open("lists");
      const rows = page.locator("ol.settings > li");
      await rows.first().waitFor();
      assert.ok((await page.getByRole("button", { name: /^Show / }).count()) > 0 && (await page.getByRole("button", { name: /^Hide / }).count()) > 0);
      const lefts = await rows.evaluateAll((all) => all.map((row) => [...row.querySelectorAll("button")].flatMap((one) => [one.getBoundingClientRect().left, one.getBoundingClientRect().right])));
      for (const row of lefts) assert.ok(row.every((left, nth) => Math.abs(left - lefts[0]![nth]!) < 0.6), `at ${width}: ${JSON.stringify(lefts)}`);
      // A name keeps the room it had.
      const names = await rows.locator(".named input").evaluateAll((all) => all.map((one) => one.scrollWidth - one.clientWidth));
      assert.ok(names.every((over) => over <= 0), `a name is cut at ${width}: ${names}`);
    }
    // One that is as long as they may be is whole too, and its buttons stay together.
    const [list] = session.board().board("", "").lists;
    elsewhere(session.board(), { do: "rename-list", list: list!.key, name: "Waiting for a word from whoever owns the harbour" });
    for (const width of [768, 800, 850, 900, 960, 1280]) {
      await page.setViewportSize({ width, height: 900 });
      await session.open("lists");
      const row = page.locator("ol.settings > li").first();
      await row.waitFor();
      assert.ok(await row.locator(".named input").evaluate((one) => (one as HTMLInputElement).value.startsWith("Waiting") && one.scrollWidth <= one.clientWidth), `the long name is whole at ${width}`);
      assert.equal(new Set(await row.locator("button").evaluateAll((all) => all.map((one) => Math.round(one.getBoundingClientRect().top)))).size, 1, `its buttons at ${width}`);
    }
  });
}
