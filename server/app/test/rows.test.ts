// A row of the board: it has one height and its columns one place each, however the last change is told (work item 700). In a narrow
// list what it says about the work has a line of its own (704), and a row that is dragged looks as it did in its list (701).

import assert from "node:assert/strict";
import { test } from "node:test";
import type { Locator, Page } from "playwright-core";
import type { Whole } from "../standin/board.ts";
import { BROWSERS, dialog, KINDS, panel, saysToo, Session, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";
import { inZones } from "./when.ts";

const MINUTE = 60_000;
/** How long ago each was changed, and how a row says so. The last ones are days of the year before, whatever today is: the widest of them is in it. */
const forms = (): [at: () => Date, words: RegExp][] => [
  [() => new Date(), /^(now|1 min ago)$/],
  [() => new Date(Date.now() - 5 * MINUTE), /^[56] min ago$/],
  [() => new Date(Date.now() - 48 * MINUTE), /^4[89] min ago$/],
  [() => new Date(Date.now() - 23 * 60 * MINUTE), /^23 h ago$/],
  ...Array.from({ length: 12 }, (_, month): [() => Date, RegExp] => [() => new Date(new Date().getFullYear() - 1, month, 28, 12), new RegExp(`${new Date().getFullYear() - 1}|ago$`)]),
];

/** Long titles and many tags, as a team's board has them. */
const TITLES = [
  "Tell a person when a work item is assigned to them or waits on them, and say it once for each command that they send",
  "A long finished work item says where its ending is: one line that leads to the comment",
  "Keep the audit log",
  "On Windows a session can fail to read a file that another session is just writing at that very moment",
];
const TAGS = [["brigade", "server"], ["brigade", "server", "decision", "documentation"], [], ["brigade"]];

/** Where each part of a row stands in it, and what of it is cut. */
const partsOf = (line: Element) => {
  const row = line.getBoundingClientRect();
  const place = (at: string) => {
    const box = line.querySelector(at)!.getBoundingClientRect();
    return [box.left - row.left, box.top - row.top, box.width, box.height].map((one) => Math.round(one * 10) / 10);
  };
  const [title, about] = [line.querySelector(".title")!, line.querySelector(".about")!];
  const [words, tags] = [title.getBoundingClientRect(), about.getBoundingClientRect()];
  return {
    high: row.height, says: line.querySelector(".changed")!.textContent!,
    places: Object.fromEntries([".number", ".title", ".about", ".who", ".changed"].map((at) => [at, place(at)])),
    /** What its line has for the title, from where it begins: all but the face, the day and the room before each. The face itself, since its column takes what the title leaves. */
    room: row.right - parseFloat(getComputedStyle(line).paddingRight) - words.left
      - [".who .face", ".changed"].reduce((sum, at) => sum + line.querySelector(at)!.getBoundingClientRect().width + parseFloat(getComputedStyle(title.parentElement!).columnGap), 0),
    isUnder: about.childElementCount === 0 ? undefined : tags.top >= words.bottom - 0.5,
    /** How far from the title the first of them begins: the sign of the comments has some room of its own drawing. */
    starts: about.childElementCount === 0 ? undefined : Math.min(...[...about.children].map((one) => (one.querySelector(":scope > svg") && one.matches(".talk") ? one.querySelector("svg")! : one).getBoundingClientRect().left)) - words.left,
    isCut: [...about.children].some((one) => one.getBoundingClientRect().right > tags.right + 0.5),
  };
};

// Rows are found and measured in one step: the list may let go of one between two, and one that is gone has no place at all.
const rowsOf = (page: Page) =>
  page.evaluate(() => [...document.querySelectorAll(".line")].map((line) => {
    const box = (at: string) => line.querySelector(at)!.getBoundingClientRect();
    const [row, told, words, face, title] = [line.getBoundingClientRect(), box(".changed"), box(".changed time"), box(".who"), line.querySelector(".title")!];
    return {
      says: line.querySelector(".changed")!.textContent!, high: row.height, face: face.x, column: [told.x, told.right],
      isInside: words.width === 0 || (words.left >= told.left - 0.1 && words.right <= told.right + 0.1),
      isOneLine: title.getClientRects().length === 1 && title.getBoundingClientRect().height < 24,
    };
  }));

for (const browser of BROWSERS) {
  const each = (name: string, run: (session: Session, todo: Whole[]) => Promise<void>) =>
    test(`${browser}: ${name}`, async () => {
      const opened = await KINDS[browser].launch();
      const session = await Session.start({ browser: opened });
      try {
        await run(session, [...session.board().held.values()].map(({ whole }) => whole).filter((item) => !item.kind && item.list === "todo" && item.stands === "lists" && item.state === "open"));
      } catch (error) {
        await session.end().catch((faults: Error) => saysToo(error as Error, faults.message));
        await opened.close();
        throw error;
      }
      await session.end();
      await opened.close();
    });

  withEachLetters(inZones(each), "a row is as high and its columns stand where they do, whenever it was last changed", async (session, todo) => {
      const all = forms();
      const told = new Map(all.map(([at, words], nth) => {
        todo[nth]!.updated_at = at().toISOString();
        return [todo[nth]!.id, words];
      }));
      assert.equal(told.size, all.length);
      const { page } = session;
      // On a desk, in a narrow list, and on a phone, which does not show the day.
      for (const [width, room] of [[1280, 7.2], [768, 7.2], [390, 0]] as const) {
        await page.setViewportSize({ width, height: 900 });
        await session.open("board?as=list");
        for (const [id, words] of told) assert.match(await page.locator(`.line[data-id="${id}"] .changed`).textContent() ?? "", words);
        const rows = await rowsOf(page);
        assert.ok(rows.length >= all.length);
        const rem = await page.evaluate(() => parseFloat(getComputedStyle(document.documentElement).fontSize));
        assert.ok(Math.abs(rows[0]!.column[1]! - rows[0]!.column[0]! - room * rem) < 0.1, `at ${width}: the room of the day`);
        for (const row of rows) {
          assert.ok(row.isInside, `at ${width}: “${row.says}” is inside its column`);
          for (const [place, first] of [[row.face, rows[0]!.face], [row.column[0]!, rows[0]!.column[0]!], [row.column[1]!, rows[0]!.column[1]!]] as const)
            assert.ok(Math.abs(place - first) < 0.1, `at ${width}: the columns of “${row.says}” are the others'`);
          if (width === 1280 && row.isOneLine) assert.equal(row.high, 40, `at ${width}: “${row.says}”`);
        }
        assert.ok(width !== 1280 || rows.filter(({ isOneLine }) => isOneLine).length > all.length, "most titles take one line there");
      }
  });

  withEachLetters(each, "in a narrow list tags have a line of their own, a title has all the room of its line and nothing is cut that has room", async (session, todo) => {
    todo.forEach((item, nth) => Object.assign(item, { title: TITLES[nth % 4], tags: TAGS[nth % 4] }));
    const { page } = session;
    // The list has 1015 pixels inside in a window of 1279, and 616 beside an open work item in one of 1280. How many lines a title takes is
    // not asked: the machine's own font decides it, and that of a Linux can be a fifth wider than a Mac's.
    for (const [width, isNarrow, path] of [
      [1280, false, "board"], [1279, true, "board"], [1000, true, "board"], [768, true, "board"], [1280, true, `board/${todo[0]!.id}`],
    ] as const) {
      const at = `at ${width}${path === "board" ? "" : ", beside an open work item"}`;
      await page.setViewportSize({ width, height: 900 });
      await session.open(`${path}?as=list`);
      await page.locator(".line").first().waitFor();
      const rows = await page.evaluate((parts) => [...document.querySelectorAll(".line")].map((line) => (new Function(`return (${parts})`)() as (line: Element) => never)(line)), String(partsOf)) as ReturnType<typeof partsOf>[];
      assert.ok(rows.length > 8, at);
      const boxes = await page.evaluate(() => [...document.querySelectorAll(".rows li:has(.line)")].map((one) => {
        const [box, number] = [".pick", ".number"].map((at) => one.querySelector(at)!.getBoundingClientRect());
        return Math.abs(box!.top + box!.height / 2 - number!.top - number!.height / 2);
      }));
      assert.ok(Math.max(...boxes) < 1, `${at}: the box that chooses a row is beside its number`);
      for (const row of rows) {
        assert.ok(row.isUnder === undefined || row.isUnder === isNarrow, `${at}: the tags ${isNarrow ? "under" : "beside"} the title`);
        // Beside the title the tags have 480 pixels at most, and whether that is enough is the machine's own font's to say.
        assert.ok(!row.isCut || (!isNarrow && row.places[".about"]![2]! >= 479.5), `${at}: nothing is cut that has room`);
        for (const part of [".title", ".who", ".changed"]) assert.equal(row.places[part]![0], rows[0]!.places[part]![0], `${at}: ${part} stands where the others' does`);
        if (!isNarrow) continue;
        assert.ok(Math.abs(row.places[".title"]![2]! - row.room) < 1, `${at}: a title has ${row.places[".title"]![2]} of the ${row.room} pixels of its line`);
        if (row.starts !== undefined) assert.ok(Math.abs(row.starts) < 1, `${at}: what is first there begins where the title does`);
      }
      // On paper a row has the place that the window gave it, so no second line may come to it there.
      await page.emulateMedia({ media: "print" });
      assert.equal(await page.evaluate(() => [...document.querySelectorAll(".line")].some((line) => line.querySelector(".about")!.getBoundingClientRect().top >= line.querySelector(".title")!.getBoundingClientRect().bottom)), false, `${at}, printed`);
      await page.emulateMedia({ media: null });
    }
  });

  withEachLetters(each, "beside an open work item a title keeps its room, and where there is none the work item stands alone", async (session, todo) => {
    todo.forEach((item, nth) => Object.assign(item, { title: TITLES[nth % 4], tags: TAGS[nth % 4] }));
    const { page } = session;
    const [board, first] = [page.locator(".board"), page.locator(".line").first()];
    await page.setViewportSize({ width: 1280, height: 860 });
    await session.open(`board/${todo[0]!.id}?as=list`);
    await first.waitFor();
    for (const isAway of [false, true]) {
      if (isAway) await page.keyboard.press("b");
      const seen = new Set<string>();
      for (const width of [761, 768, 820, 860, 900, 940, 988, 989, 1000, 1040, 1080, 1120, 1140, 1200, 1280]) {
        await page.setViewportSize({ width, height: 860 });
        const at = `at ${width}, the side bar ${isAway ? "away" : "there"}`;
        // The two have one room, and the list is there when it is 745 pixels or more.
        const room = await page.locator(".stage").evaluate((stage) => stage.getBoundingClientRect().width);
        assert.equal(await board.isVisible(), room >= 745, `${at}: ${room} pixels for the two`);
        if (room < 745) {
          seen.add("alone");
          assert.equal((await panel(page).boundingBox())!.width, room, `${at}: the work item has all of it`);
          continue;
        }
        // Rows come to the page when the list has its place again.
        await first.waitFor();
        const rows = await page.evaluate(() => [...document.querySelectorAll(".line")].map((line) => {
          const [row, title, about] = [line.getBoundingClientRect(), line.querySelector(".title")!, line.querySelector(".about")!];
          const words = [...title.childNodes].filter((node) => node instanceof Text).flatMap((text) => [...text.data.matchAll(/\S+/g)].map((word) => {
            const range = document.createRange();
            range.setStart(text, word.index);
            range.setEnd(text, word.index + word[0].length);
            return new Set([...range.getClientRects()].map(({ top }) => Math.round(top))).size;
          }));
          return {
            title: title.getBoundingClientRect().width, hasUnder: (line.querySelector(".under")?.getBoundingClientRect().width ?? 0) > 0, hasDay: line.querySelector(".changed")!.getBoundingClientRect().width > 0, words: words.length, broken: words.filter((lines) => lines > 1).length,
            isOut: [...line.querySelectorAll(".number, .title, .about, .who, .changed")].some((part) => part.getBoundingClientRect().right > row.right || part.getBoundingClientRect().left < row.left && part.getBoundingClientRect().width > 0),
            isCut: [...about.children].some((one) => one.getBoundingClientRect().right > about.getBoundingClientRect().right + 0.5),
          };
        }));
        assert.ok(rows.length > 3, at);
        for (const row of rows) {
          assert.ok(row.title >= 180, `${at}: a title has ${row.title} pixels`);
          assert.ok(row.words > 1 && row.broken === 0, `${at}: ${row.broken} words are broken`);
          assert.deepEqual([row.isCut, row.isOut], [false, false], `${at}: nothing is cut, and nothing stands outside its row`);
          assert.equal(row.hasUnder && !row.hasDay, false, `${at}: the roadmap item is not there without the day`);
          seen.add(row.hasDay ? "with the day" : "without it");
          if (row.hasUnder) seen.add("and a roadmap item");
        }
      }
      assert.deepEqual([...seen].sort(), ["alone", "and a roadmap item", "with the day", "without it"].slice(isAway ? 1 : 0), "each form was there");
    }
  });

  withEachLetters(each, "a work item that stood alone gives the list back as it was, with the focus on its row", async (session, todo) => {
    const { page } = session;
    await page.setViewportSize({ width: 900, height: 700 });
    await session.open("board?as=list");
    await page.locator(".line").first().waitFor();
    // One that is there only when the list has been scrolled to it.
    const far = todo.at(-1)!.id;
    const row = page.locator(`.line[data-id="${far}"]`);
    await until(async () => (await page.locator(".rows").evaluate((rows) => void (rows.scrollTop += 100)), await row.isVisible() && (await row.boundingBox())!.y < 500), "a row far down");
    await row.evaluate((line) => line.focus({ preventScroll: true }));
    const before = (await row.boundingBox())!.y;
    await page.keyboard.press("Enter");
    await panel(page).waitFor();
    await until(async () => !(await page.locator(".board").isVisible()), "the work item alone");
    await page.keyboard.press("Escape");
    await until(() => row.isVisible(), "the list again, where it was");
    await until(() => page.evaluate((id) => (document.activeElement as HTMLElement).dataset.id === id, far), "the focus on its row");
    assert.ok(Math.abs((await row.boundingBox())!.y - before) < 2, `the row stands where it stood: ${before}, now ${(await row.boundingBox())!.y}`);
  });

  withEachLetters(each, "a list stays where it went with a row that was moved, when an arrow is pressed at once", async (session, todo) => {
    const { page } = session;
    await session.open("board?as=list");
    const { id } = todo.sort((a, b) => (a.place < b.place ? -1 : 1))[0]!;
    await page.locator(`.line[data-id="${id}"]`).focus();
    await page.keyboard.press("s");
    await dialog(page).getByRole("combobox").fill("Doing");
    // The arrow comes from the page itself: by way of the test it would be too late most times.
    await page.evaluate(() => {
      const stood: number[] = [];
      Object.assign(window, { stood });
      document.addEventListener("scroll", ({ target }) => {
        if (!(target instanceof Element) || !target.matches(".rows")) return;
        if (stood.push(target.scrollTop) === 1) setTimeout(() => document.activeElement!.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowUp", bubbles: true, cancelable: true })), 4);
      }, true);
    });
    await page.keyboard.press("Enter");
    await until(() => page.evaluate((id) => {
      const at = (document.activeElement as HTMLElement).dataset.id;
      return at !== undefined && at !== id && (window as never as { stood: number[] }).stood.length > 0;
    }, id), "the focus on the one above it");
    await page.evaluate(() => new Promise((done) => setTimeout(done, 300)));
    const [went, ...then] = await page.evaluate(() => (window as never as { stood: number[] }).stood);
    assert.ok(went! > 0, "it went with the row");
    assert.deepEqual(then.filter((at) => at !== went), [], `it went to ${went}, and then somewhere else`);
  });

  for (const [name, address, list, one] of [["a list", "board?as=list", ".rows", ".line"], ["a column of the board", "board", ".cards", ".card"]] as const) {
    for (const then of ["an arrow goes to the next one", "one of it is opened and closed"] as const) {
      withEachLetters(each, `${name} that has not heard of its last scroll stays where it is when ${then}`, async (session, todo) => {
        const { page } = session;
        await page.setViewportSize({ width: 900, height: 700 });
        // A machine that is slow to draw tells of a scroll late: here not at all, once it is asked to.
        await page.addInitScript(() => {
          const add = Element.prototype.addEventListener;
          Element.prototype.addEventListener = function (this: Element, kind: string, hears: never, options: never) {
            if (kind !== "scroll" || !this.matches(".rows, .cards")) return add.call(this, kind, hears, options);
            return add.call(this, kind, ((event: Event) => "isLate" in window || (hears as (event: Event) => void)(event)) as never, options);
          } as never;
        });
        await session.open(address);
        const [id, next] = [todo.at(-3)!.id, todo.at(-4)!.id];
        const row = page.locator(`${one}[data-id="${id}"]`);
        const box = page.locator(list).first();
        // Each step is drawn before the next one, or it goes too far.
        const step = () => box.evaluate((box) => new Promise<void>((done) => ((box.scrollTop += 100), requestAnimationFrame(() => requestAnimationFrame(() => done())))));
        await until(async () => (await step(), await row.isVisible() && (await row.boundingBox())!.y < 500), "one far down");
        await row.evaluate((row) => (row as HTMLElement).focus({ preventScroll: true }));
        // A while after the last scroll that it heard of it looks where it stands: that has to be over (150 ms, by the same clock).
        await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(done, 200)))));
        const was = await box.evaluate((box) => box.scrollTop);
        const at = await box.evaluate((box) => (Object.assign(window, { isLate: true }), (box.scrollTop += 60)));
        assert.equal(at, was + 60, "there is room for one more step");
        const before = (await row.boundingBox())!.y;
        const focused = (id: string) => until(() => page.evaluate((id) => (document.activeElement as HTMLElement).dataset.id === id, id), `the focus on ${id}`);
        if (then === "an arrow goes to the next one") {
          await page.keyboard.press("ArrowUp");
          await focused(next);
        } else {
          await row.click();
          await panel(page).waitFor();
          await until(async () => !(await page.locator(".board").isVisible()), "the work item alone");
          await page.keyboard.press("Escape");
          await focused(id);
        }
        assert.deepEqual([await box.evaluate((box) => box.scrollTop), (await row.boundingBox())!.y], [at, before], "where it stands, and one of it");
      });
    }
    // A browser that holds what is in sight where it is does so on top of what the lists do themselves.
    each(`${name} is never shifted by the browser itself`, async (session) => {
      const { page } = session;
      await session.open(address);
      const box = page.locator(list).first();
      await box.waitFor();
      if (!(await page.evaluate(() => CSS.supports("overflow-anchor", "none")))) return; // A browser that never does.
      assert.equal(await box.evaluate((box) => getComputedStyle(box).getPropertyValue("overflow-anchor")), "none");
    });
    // In Safari the lists put off what they measure above the window for as long as the wheel turns, and for 150 ms after it.
    withEachLetters(each, `${name} does not jump when an arrow is pressed while the wheel still turns`, async (session, todo) => {
      const { page } = session;
      // Low enough that the wheel brings rows that were never measured.
      await page.setViewportSize({ width: 900, height: list === ".rows" ? 420 : 700 });
      await session.open(address);
      const first = page.locator(`${list} ${one}`).first();
      await first.waitFor();
      await first.evaluate((row) => (row as HTMLElement).focus());
      await page.keyboard.press("End");
      await page.locator(`${one}[data-id="${todo.at(-1)!.id}"]`).waitFor();
      const at = (await page.locator(list).first().boundingBox())!;
      await page.mouse.move(at.x + 200, at.y + 200);
      const end = await page.locator(list).first().evaluate(async (box) => {
        for (let still = 0, was = -1; still < 5; still = box.scrollTop === was ? still + 1 : 0, was = box.scrollTop) await new Promise(requestAnimationFrame);
        return box.scrollTop;
      });
      for (let turn = 0; turn < 8; turn++) await page.mouse.wheel(0, -50);
      const [were, pressed] = await page.evaluate(async ([list, one, to]) => {
        // All of the wheel's way, and no longer: what was put off is made good soon after.
        for (let frame = 0; frame < 60 && Math.abs(document.querySelector(list)!.scrollTop - to) > 1; frame++) await new Promise(requestAnimationFrame);
        const box = document.querySelector(list)!.getBoundingClientRect();
        // Those in sight: one above them goes up when it is measured, and nobody sees that.
        const rows = [...document.querySelectorAll<HTMLElement>(`${list} ${one}`)].filter((row) => row.getBoundingClientRect().top >= box.top && row.getBoundingClientRect().top < box.bottom);
        const middle = rows.find((row) => row.getBoundingClientRect().top > box.top + box.height / 2)!;
        middle.focus({ preventScroll: true });
        return [Object.fromEntries(rows.map((row) => [row.dataset.id!, row.getBoundingClientRect().top])), middle.dataset.id!] as const;
      }, [list, one, end - 400] as const);
      await page.keyboard.press("ArrowUp");
      await until(() => page.evaluate((id) => (document.activeElement as HTMLElement).dataset.id !== id, pressed), "the focus on the next one");
      const by = await page.evaluate(([list, one, were]) => [...document.querySelectorAll<HTMLElement>(`${list} ${one}`)]
        .flatMap((row) => (row.dataset.id! in were ? [Math.abs(row.getBoundingClientRect().top - were[row.dataset.id!]!)] : [])), [list, one, were] as const);
      assert.ok(by.length > 0 && Math.max(...by) < 2, `they moved by ${Math.max(...by)}`);
    });
  }

  withEachLetters(each, "a row that is dragged, and one on its way, looks as it did in its list", async (session, todo) => {
    todo.forEach((item, nth) => Object.assign(item, { title: TITLES[nth % 4], tags: TAGS[nth % 4] }));
    const { page } = session;
    const parts = String(partsOf);
    const seen = (at: Locator) => at.evaluate((line, parts) => (new Function(`return (${parts})`)() as (line: Element) => never)(line), parts) as Promise<ReturnType<typeof partsOf>>;
    // Every width at which it had another form than its list, and both sides of the narrow one.
    for (const width of [1280, 1279, 1000, 880, 768]) {
      await page.setViewportSize({ width, height: 900 });
      await session.open("board?as=list");
      const row = page.locator(".line").nth(1);
      await row.waitFor();
      const [is, box] = [await seen(row), (await row.boundingBox())!];
      await page.evaluate((parts) => {
        const of = new Function(`return (${parts})`)() as (line: Element) => unknown;
        const kept = window as never as { going?: unknown };
        delete kept.going;
        new MutationObserver((_, all) => {
          const copy = document.querySelector(".flight .going");
          if (!copy) return;
          kept.going = of(copy);
          all.disconnect();
        }).observe(document.body, { childList: true, subtree: true });
      }, parts);
      await page.mouse.move(box.x + 200, box.y + 12);
      await page.mouse.down();
      await page.mouse.move(box.x + 210, box.y + 90, { steps: 4 });
      const held = page.locator(".ghost");
      await held.waitFor();
      // Drawn as held as well, a moment after: one that was not yet has no way back to go.
      await page.locator("li[data-held]").waitFor();
      assert.deepEqual(await seen(held), is, `at ${width}: the one under the pointer`);
      await page.keyboard.press("Escape");
      await page.mouse.up();
      await until(() => page.evaluate(() => "going" in window), `at ${width}: one on its way`);
      assert.deepEqual(await page.evaluate(() => (window as never as { going: unknown }).going), is, `at ${width}: the one on its way`);
    }
  });
}
