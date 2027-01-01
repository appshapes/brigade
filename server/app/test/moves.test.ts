// A card that is held, and one that goes to another place: what is seen of it, in the three browsers.

import assert from "node:assert/strict";
import { after, afterEach, before, beforeEach, describe, test } from "node:test";
import type { Browser, Page } from "playwright-core";
import { elsewhere, TEAMS } from "../standin/server.ts";
import { atRest, BROWSERS, card, column, drag, hold, KINDS, panel, Session, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";
import { still } from "./still.ts";
import { hasEnded } from "../src/core/view.ts";

interface Box {
  x: number;
  y: number;
}
/** One thing that was drawn on its way. */
interface Way {
  /** The number of its card, or the name of a list. */
  what: string;
  /** Between two lists it is a copy that goes. */
  copy: boolean;
  from: Box;
  to: Box;
  /** Whether it is gone at the end of its way. */
  gone: boolean;
  takes: number;
}

for (const kind of BROWSERS) {
  describe(`a card on its way, in ${kind}`, () => {
    let browser: Browser;
    let on: Session;
    before(async () => void (browser = await KINDS[kind].launch()));
    after(() => browser.close());
    beforeEach(async () => {
      on = await Session.start({ browser });
      await on.context.addInitScript(() => {
        const ways: unknown[] = [];
        const animate = Element.prototype.animate;
        Element.prototype.animate = function (frames, timing) {
          const animation = animate.call(this, frames, timing);
          const steps = frames as Keyframe[];
          const stops = "stops" in window;
          if (steps.some(({ transform }) => transform)) {
            const takes = (timing as KeyframeAnimationOptions).duration as number;
            const at = (time: number) => {
              animation.currentTime = time;
              const { x, y } = this.getBoundingClientRect();
              return { x, y };
            };
            const to = at(takes - 0.001);
            const what = this.querySelector(".number")?.textContent ?? this.textContent;
            ways.push({ what, copy: this.matches(".going"), from: at(0), to, gone: steps.at(-1)!.opacity === 0, takes });
            if (stops) at(takes / 2);
          }
          // Stopped half way, for a test that looks at it there, or asks what the next move does with it.
          if (stops) animation.pause();
          return animation;
        };
        Object.assign(window, { ways });
      });
    });
    afterEach(() => on.end());

    const there = (list: string, team?: string) =>
      [...on.board(team).held.values()].map(({ whole }) => whole).filter((item) => item.list === list && !item.kind && !hasEnded(item))
        .sort((a, b) => (a.place < b.place ? -1 : 1)).map(({ id }) => id);
    /** What was drawn on its way since this was asked last. */
    const ways = (page: Page): Promise<Way[]> =>
      page.evaluate(async () => {
        // It is drawn with the frame after the change.
        for (let nth = 0; nth < 2; nth++) await new Promise(requestAnimationFrame);
        return (window as never as { ways: Way[] }).ways.splice(0);
      });
    const boxOf = async (page: Page, id: string) => (await card(page, id).boundingBox())!;
    const near = (one: Box, other: Box, what: string) =>
      assert.ok(Math.abs(one.x - other.x) < 2 && Math.abs(one.y - other.y) < 2, `${what}: ${JSON.stringify([one, other])}`);
    const isAt = (page: Page, id: string, to: Box, what: string) =>
      until(async () => {
        const { x, y } = await boxOf(page, id);
        return Math.abs(x - to.x) < 2 && Math.abs(y - to.y) < 2;
      }, what);
    const numberOf = (id: string) => String(on.there(id).number);
    const nothingLeft = (page: Page) =>
      until(async () => (await page.locator(".going, .ghost, [data-goes], [data-held], [data-aimed]").count()) === 0, "nothing left over");
    const start = async (path = "board") => {
      const page = await on.open(path);
      await page.locator("#main [data-id]").first().waitFor();
      return page;
    };

    withEachLetters(test, "a held card is there once, its list closes and the other one makes room for it", async () => {
      const page = await start();
      const [a, b, c] = there("todo") as [string, string, string];
      const [first, second, third] = there("doing") as [string, string, string];
      const was = Object.fromEntries(await Promise.all([a, b, c, first, second, third].map(async (id) => [id, await boxOf(page, id)] as const)));
      assert.deepEqual(await ways(page), [], "nothing goes anywhere when a board is first drawn");
      await drag(page, card(page, a), card(page, second), false);
      const height = was[b]!.y - was[a]!.y;
      await isAt(page, b, was[a]!, "the next one in its place");
      await isAt(page, first, was[first]!, "the one above the gap where it was");
      await isAt(page, second, { x: was[second]!.x, y: was[second]!.y + height }, "the one below it further down");
      assert.equal(await page.locator(".ghost").count(), 1);
      assert.equal(await card(page, a).evaluate((card) => getComputedStyle(card.parentElement!).opacity), "0");
      assert.equal(await page.locator(".column[data-aimed]").getAttribute("data-list"), "doing");
      assert.equal(await page.locator(".ghost .why").count(), 0);
      assert.deepEqual(await ways(page), [], "they make room by themselves");
      const isUnder = await card(page, third).evaluate((card) => {
        const { x, y } = card.getBoundingClientRect();
        return card.contains(document.elementFromPoint(x + 80, y + 12));
      });
      assert.equal(isUnder, false, "none of them lights up under it");
      // Back over its own list, one further down.
      await page.mouse.move(was[b]!.x + 100, was[b]!.y + was[b]!.height - 4, { steps: 4 });
      await isAt(page, b, was[a]!, "the one it is after now");
      await isAt(page, c, was[c]!, "the one it is before");
      await isAt(page, second, was[second]!, "the other list as it was");
      await page.mouse.up();
      await until(() => there("todo").slice(0, 3).join() === [b, a, c].join(), "it where the room was");
      await nothingLeft(page);
    });

    withEachLetters(test, "it goes from the pointer into its place, and nothing of it waits for that", async () => {
      const page = await start();
      const [a, b] = there("todo") as [string, string];
      const [, second] = there("doing") as [string, string];
      const [mine, next, other] = [await boxOf(page, a), await boxOf(page, b), await boxOf(page, second)];
      await drag(page, card(page, a), card(page, second), false);
      // Every card that makes room is where it goes, to the pixel: one that is not would be drawn going there.
      await isAt(page, b, mine, "its own list closed");
      await isAt(page, second, { ...other, y: other.y + next.y - mine.y }, "the room for it");
      await atRest(page);
      const [held, room] = [(await page.locator(".ghost").boundingBox())!, await boxOf(page, second)];
      await page.mouse.up();
      await column(page, "doing").locator(`[data-id="${a}"]`).waitFor({ state: "attached" });
      const gone = await ways(page);
      assert.equal(gone.length, 1, `the others had made room already: ${JSON.stringify(gone)}`);
      const [way] = gone as [Way];
      assert.deepEqual([way.what, way.copy, way.gone, way.takes], [numberOf(a), true, false, 120]);
      near(way.from, held, "from the pointer");
      near(way.to, await boxOf(page, a), "to its card");
      assert.ok(way.to.y < room.y);
      await until(() => there("doing")[1] === a, "it at the server");
      await nothingLeft(page);
      assert.equal(await card(page, a).evaluate((card) => getComputedStyle(card).opacity), "1");
    });

    withEachLetters(test, "Escape, and a drop over nothing, bring it back to where it was", async () => {
      const page = await start();
      const [a] = there("todo") as [string];
      const [, second] = there("doing") as [string, string];
      const was = await boxOf(page, a);
      for (const end of [() => page.keyboard.press("Escape"), async () => (await page.mouse.move(60, 600, { steps: 3 }), page.mouse.up())]) {
        await drag(page, card(page, a), card(page, second), false);
        await page.locator(".column[data-aimed]").waitFor();
        await end();
        await until(async () => (await page.locator(".ghost").count()) === 0, "it let go");
        const way = (await ways(page)).find(({ copy }) => copy)!;
        assert.equal(way.what, numberOf(a));
        near(way.to, was, "back in its place");
        await page.mouse.up();
        await nothingLeft(page);
        near(await boxOf(page, a), was, "there");
      }
      assert.equal(on.server.asked.get("act") ?? 0, 0);
    });

    withEachLetters(test, "the button that is let go after Escape opens nothing, wherever the card was by then", async () => {
      for (const path of ["board", "board?as=list"]) {
        const page = await start(path);
        const [a] = there("todo") as [string];
        const at = await boxOf(page, a);
        await page.mouse.move(at.x + 60, at.y + 12);
        await page.mouse.down();
        await page.mouse.move(at.x + 75, at.y + 16, { steps: 4 });
        await page.locator(".ghost").waitFor();
        await page.keyboard.press("Escape");
        await nothingLeft(page);
        // A hand is slower than the page.
        await page.waitForTimeout(100);
        await page.mouse.up();
        await page.waitForTimeout(100);
        assert.equal(await page.locator(".beside").count(), 0, `nothing is opened, ${path}`);
        // The next click is a click.
        await card(page, a).click();
        await page.locator(".beside").waitFor();
      }
    });

    withEachLetters(test, "where nothing is put before another, that is said while it is held, and no room is made", async () => {
      const page = await start();
      const [a] = there("todo") as [string];
      const why = page.locator(".ghost .why");
      await drag(page, card(page, a), column(page, "done"), false);
      await until(async () => (await why.allInnerTexts()).join() === "Goes to Done. It shows the last changed first.", "what is said of Done");
      const drawn = () => column(page, "done").locator("li").evaluateAll((all) => all.every((line) => (line as HTMLElement).style.transform === `translateY(${(line as HTMLElement).dataset.at}px)`));
      assert.equal(await drawn(), true);
      assert.equal(await page.locator(".column[data-aimed]").getAttribute("data-list"), "done");
      // Low in the window it is said above the card, where it can be read.
      const done = (await column(page, "done").boundingBox())!;
      await page.mouse.move(done.x + 90, done.y + done.height - 8, { steps: 3 });
      const [says, held] = [(await why.boundingBox())!, (await page.locator(".ghost").boundingBox())!];
      assert.ok(says.y > 0 && says.y + says.height <= held.y);
      // And at the side of the window all of it is in it.
      await page.setViewportSize({ width: 1160, height: 900 });
      const end = (await column(page, "done").boundingBox())!;
      await page.mouse.move(end.x + end.width - 6, end.y + 200, { steps: 3 });
      await until(async () => (await why.count()) === 1, "it said again");
      const beside = (await why.boundingBox())!;
      assert.ok(beside.x + beside.width <= 1160 - 7, JSON.stringify(beside));
      await page.setViewportSize({ width: 1440, height: 900 });
      const review = (await column(page, "review").boundingBox())!;
      await page.mouse.move(review.x + 90, review.y + 200, { steps: 3 });
      await until(async () => (await why.count()) === 0, "nothing said where it has a place");
      await page.keyboard.press("Escape");
      await page.mouse.up();
      for (const [sort, words] of [["number", "the highest number"], ["changed", "the last changed"]] as const) {
        await on.open(`board?sort=${sort}`);
        await page.locator("#main [data-id]").first().waitFor();
        const cards = column(page, "todo").locator("[data-id]");
        await drag(page, cards.nth(0), cards.nth(2), false);
        await until(async () => (await why.allInnerTexts()).join().startsWith(`This page shows ${words} first. One is put`), `why not by ${sort}`);
        assert.equal(await page.locator("[data-aimed]").count(), 0, "nothing would happen");
        const doing = (await column(page, "doing").boundingBox())!;
        await page.mouse.move(doing.x + 90, doing.y + 200, { steps: 3 });
        await until(async () => (await why.allInnerTexts()).join() === `Goes to Doing. This page shows ${words} first.`, `where it goes by ${sort}`);
        await page.keyboard.press("Escape");
        await page.mouse.up();
      }
      assert.equal(on.server.asked.get("act") ?? 0, 0);
    });

    withEachLetters(test, "in a list of 5,000 the room is where it goes", async () => {
      const page = await on.open("board", TEAMS.large);
      const cards = column(page, "todo").locator("[data-id]");
      await cards.first().waitFor();
      await column(page, "todo").locator(".cards").evaluate((cards) => (cards.scrollTop = 20_000));
      await until(async () => Number(await cards.nth(3).locator("xpath=..").getAttribute("data-index")) > 50, "far down");
      await still(page);
      const seen = await column(page, "todo").evaluate((list) => {
        const { top, bottom } = list.querySelector(".cards")!.getBoundingClientRect();
        return [...list.querySelectorAll<HTMLElement>("[data-id]")].filter((card) => card.getBoundingClientRect().top > top + 60 && card.getBoundingClientRect().bottom < bottom - 60).map((card) => card.dataset.id!);
      });
      const [a, b, c] = seen as [string, string, string];
      const d = there("todo", TEAMS.large)[there("todo", TEAMS.large).indexOf(c) + 1]!;
      const [own, was, third, next] = [await boxOf(page, a), await boxOf(page, b), await boxOf(page, c), await boxOf(page, d)];
      const low = (await card(page, c).boundingBox())!;
      await drag(page, card(page, a), card(page, c), false);
      await page.mouse.move(low.x + low.width / 2, low.y + low.height - 4, { steps: 3 });
      // While it is held: the two after it go up by as much as it took, and the room is between them and the next.
      await isAt(page, b, own, "the next one in its place");
      await isAt(page, c, { x: third.x, y: third.y - (was.y - own.y) }, "the one after that as far up");
      await isAt(page, d, next, "the one below the room where it was");
      assert.equal(await page.locator(".ghost").count(), 1, "it is held still");
      await page.mouse.up();
      await isAt(page, b, own, "the next one in its place, once it is let go");
      const order = there("todo", TEAMS.large);
      await until(() => there("todo", TEAMS.large).join() !== order.join() || order.indexOf(a) === order.indexOf(c) + 1, "the move at the server");
      const now = there("todo", TEAMS.large);
      assert.deepEqual(now.slice(now.indexOf(b), now.indexOf(b) + 3), [b, c, a]);
      assert.ok(was.y > own.y);
    });

    withEachLetters(test, "as rows it is the same: room among the rows, and under the name of another list", async () => {
      const page = await start("board?as=list");
      const [a, b, c] = there("todo") as [string, string, string];
      const [was, next, third] = [await boxOf(page, a), await boxOf(page, b), await boxOf(page, c)];
      await drag(page, card(page, a), card(page, b), false);
      await page.mouse.move(next.x + 200, next.y + next.height - 4, { steps: 3 });
      await isAt(page, b, was, "the next row in its place while it is held");
      await isAt(page, c, third, "and the third where it was, with the room above it");
      await page.mouse.up();
      await isAt(page, b, was, "the next row in its place");
      await isAt(page, a, next, "it in the next one's");
      await isAt(page, c, third, "the third where it was");
      await until(() => there("todo").slice(0, 2).join() === [b, a].join(), "the two the other way round");
      await nothingLeft(page);
    });

    withEachLetters(test, "as rows the room in a list further down is where it goes too", async () => {
      const page = await start("board?as=list");
      // High enough for two lists.
      await page.setViewportSize({ width: 1440, height: 2400 });
      const [a] = there("todo") as [string];
      const [first, second] = there("doing") as [string, string];
      await card(page, second).waitFor();
      const [was, next] = [await boxOf(page, first), await boxOf(page, second)];
      await drag(page, card(page, a), card(page, second), "above");
      await until(() => there("doing").slice(0, 3).join() === [first, a, second].join(), "it between the two");
      await nothingLeft(page);
      await isAt(page, first, { x: was.x, y: was.y - (next.y - was.y) }, "the first at rest, one row up");
      // Held, it has its room between the same two: the first goes up into what it left, and the second stays.
      const b = there("todo")[0]!;
      const [above, below] = [await boxOf(page, first), await boxOf(page, a)];
      await drag(page, card(page, b), card(page, a), false);
      await page.mouse.move(below.x + 200, below.y + 4, { steps: 2 });
      await isAt(page, first, { x: above.x, y: above.y - (next.y - was.y) }, "the one above the room");
      await isAt(page, a, below, "the one below it");
      await page.mouse.up();
      await until(() => there("doing").slice(0, 3).join() === [first, b, a].join(), "it where the room was");
    });

    withEachLetters(test, "one that a key moves has the focus at once, and is seen to go; so are those that make room", async () => {
      const page = await start();
      const [a, b] = there("todo") as [string, string];
      const [was, next] = [await boxOf(page, a), await boxOf(page, b)];
      await card(page, a).focus();
      await ways(page);
      // Two at once: the second does not wait for the first.
      await page.keyboard.press("]");
      const first = await ways(page);
      assert.equal(await page.evaluate(() => (document.activeElement as HTMLElement).dataset.id), a);
      const copy = first.find(({ what }) => what === numberOf(a))!;
      near(copy.from, was, "from its place");
      assert.equal(copy.copy, true);
      const other = first.find(({ what }) => what === numberOf(b))!;
      near(other.from, next, "the next one from its own");
      near(other.to, was, "to the one that is free");
      assert.equal(other.copy, false);
      await page.keyboard.press("[");
      await until(() => on.there(a).list === "todo", "it back");
      await nothingLeft(page);
      assert.equal(await page.evaluate(() => (document.activeElement as HTMLElement).dataset.id), a);
    });

    withEachLetters(test, "one that is moved again on its way goes on from where it is", async () => {
      const page = await start();
      const [a] = there("todo") as [string];
      const was = await boxOf(page, a);
      await card(page, a).focus();
      await page.evaluate(() => Object.assign(window, { stops: true }));
      await page.keyboard.press("]");
      const [first] = (await ways(page)).filter(({ what }) => what === numberOf(a)) as [Way];
      const middle = (await page.locator(".going").boundingBox())!;
      assert.ok(middle.x > was.x + 10 && middle.x < first.to.x, "it on its way");
      assert.equal(await card(page, a).evaluate((card) => getComputedStyle(card).opacity), "0", "and not in its place too");
      assert.match(await page.locator(".flight").evaluate((over) => getComputedStyle(over).clipPath), /^inset/, "over the lists alone");
      await page.evaluate(() => Reflect.deleteProperty(window, "stops"));
      await page.keyboard.press("]");
      const [second] = (await ways(page)).filter(({ what }) => what === numberOf(a)) as [Way];
      near(second.from, middle, "from there");
      assert.ok(second.to.x > first.to.x);
      await until(() => on.there(a).list === "review", "both at the server");
      await nothingLeft(page);
      // In its own list it goes over those that make room for it, which are drawn after it.
      const b = there("todo")[0]!;
      await card(page, b).focus();
      await page.evaluate(() => Object.assign(window, { stops: true }));
      await page.keyboard.press("Alt+ArrowDown");
      await page.locator("li[data-goes]").waitFor();
      const [zone, isOver] = await card(page, b).evaluate((card) => {
        const { x, y, width, height } = card.getBoundingClientRect();
        return [getComputedStyle(card.parentElement!).zIndex, card.contains(document.elementFromPoint(x + width / 2, y + height / 2))];
      });
      assert.deepEqual([zone, isOver], ["1", true]);
      // Another page has nothing of it.
      await page.keyboard.press("]");
      await page.locator(".going").waitFor();
      await page.locator(".side").getByRole("link", { name: "Home" }).click();
      await until(async () => (await page.locator(".lists, .flight").count()) === 0, "nothing of the board on the next page");
    });

    withEachLetters(test, "two moves before anybody saw the first are one", async () => {
      const page = await start();
      const [a] = there("todo") as [string];
      const was = await boxOf(page, a);
      await card(page, a).focus();
      await ways(page);
      await page.evaluate(async () => {
        for (let nth = 0; nth < 2; nth++) {
          document.activeElement!.dispatchEvent(new KeyboardEvent("keydown", { key: "]", bubbles: true, cancelable: true }));
          // The page has changed by then, and no frame was drawn.
          for (let nth = 0; nth < 5; nth++) await Promise.resolve();
        }
      });
      const went = (await ways(page)).filter(({ what }) => what === numberOf(a));
      assert.equal(went.length, 1);
      near(went[0]!.from, was, "from where it was seen last");
      near(went[0]!.to, await boxOf(page, a), "to where it is");
      await until(() => on.there(a).list === "review", "both at the server");
    });

    withEachLetters(test, "a narrow window scrolls sideways to a list that is out of it", async () => {
      const page = await start();
      await page.setViewportSize({ width: 740, height: 900 });
      // The side bar slides away over the lists when the window gets narrow, and would be what is pressed.
      await page.locator(".side").waitFor({ state: "hidden" });
      const lists = page.locator(".lists");
      const [a] = there("todo") as [string];
      await drag(page, card(page, a), card(page, a), false);
      const { x, width } = (await lists.boundingBox())!;
      await page.mouse.move(x + width - 10, 400, { steps: 4 });
      await until(() => lists.evaluate((lists) => lists.scrollLeft > 0 && lists.scrollWidth - lists.clientWidth - lists.scrollLeft < 2), "its end");
      await page.keyboard.press("Escape");
      await page.mouse.up();
    });

    withEachLetters(test, "a list scrolls under a held card near its lower and its upper edge, and takes it there", async () => {
      const page = await start();
      const [a] = there("todo") as [string];
      const cards = column(page, "doing").locator(".cards");
      const { x, y, width, height } = (await cards.boundingBox())!;
      const scrolled = () => cards.evaluate(({ scrollTop }) => scrollTop);
      const middle = x + width / 2;
      await drag(page, card(page, a), column(page, "doing"), false);
      assert.equal(await scrolled(), 0);
      await page.mouse.move(middle, y + height - 10, { steps: 3 });
      await until(async () => (await scrolled()) > 200, "further down");
      await page.mouse.move(middle, y + 10, { steps: 3 });
      await until(async () => (await scrolled()) === 0, "its beginning");
      await page.mouse.up();
      await until(() => there("doing")[0] === a, "it before the first");
      await nothingLeft(page);
    });

    withEachLetters(test, "one that somebody else moves is seen to go, and out of sight it goes to the edge of its list", async () => {
      const page = await start();
      const [a, b] = there("todo") as [string, string];
      const [was, next] = [await boxOf(page, a), await boxOf(page, b)];
      const [first] = there("doing") as [string];
      elsewhere(on.board(), { do: "move", id: a, list: "doing", place: { before: first } });
      await column(page, "doing").locator(`[data-id="${a}"]`).waitFor({ state: "attached" });
      const way = (await ways(page)).find(({ what }) => what === numberOf(a))!;
      near(way.from, was, "from its place");
      near(way.to, await boxOf(page, a), "to where it is");
      await nothingLeft(page);
      // To the end of a long list, which stays where it is.
      const list = (await column(page, "doing").locator(".cards").boundingBox())!;
      const last = there("doing").at(-1)!;
      near(await boxOf(page, b), { x: next.x, y: was.y }, "the next one is the first now");
      elsewhere(on.board(), { do: "move", id: b, list: "doing", place: { after: last } });
      await until(async () => (await card(page, b).count()) === 0, "it out of sight");
      const far = (await ways(page)).find(({ what }) => what === numberOf(b))!;
      assert.equal(far.gone, true);
      near(far.to, { x: far.to.x, y: list.y + list.height }, "the lower edge");
      assert.equal(await column(page, "doing").locator(".cards").evaluate(({ scrollTop }) => scrollTop), 0);
      // One that is drawn just below what is in sight goes no further than that either.
      const c = there("todo")[0]!;
      const below = await column(page, "doing").locator("[data-id]").evaluateAll((all, end) => all.find((one) => one.getBoundingClientRect().top > end)!.getAttribute("data-id")!, list.y + list.height);
      elsewhere(on.board(), { do: "move", id: c, list: "doing", place: { before: below } });
      await column(page, "doing").locator(`[data-id="${c}"]`).waitFor({ state: "attached" });
      const just = (await ways(page)).find(({ what }) => what === numberOf(c))!;
      assert.equal(just.gone, true);
      near(just.to, { x: just.to.x, y: list.y + list.height }, "the edge");
      await nothingLeft(page);
    });

    test("behind an open work item that stands alone nothing is seen to go, whoever moves it", async () => {
      const page = await start();
      for (const as of ["board", "list"]) for (const width of [900, 390]) {
        const at = `as ${as}, at ${width}`;
        await page.setViewportSize({ width, height: 800 });
        const [a, b, open, next] = there("todo") as [string, string, string, string];
        await page.goto(`${on.server.address}/app/${TEAMS.ours}/board/${open}?as=${as}`);
        await panel(page).locator("h1").waitFor();
        assert.equal(await page.locator(".board").isVisible(), false, `${at}: it stands alone`);
        await card(page, a).waitFor({ state: "attached" });
        await ways(page);
        const [first] = there("doing") as [string];
        elsewhere(on.board(), { do: "move", id: a, list: "doing", place: { before: first } });
        // The page has it: it stands before that one no more. In a long list it is too far down to be on the page.
        const isGone = (id: string, other: string) => page.evaluate(([id, other]) => {
          const at = (id: string) => document.querySelector(`#main .board [data-id="${id}"]`);
          return !!at(other) && (!at(id) || !!(at(other)!.compareDocumentPosition(at(id)!) & Node.DOCUMENT_POSITION_FOLLOWING));
        }, [id, other] as const);
        await until(() => isGone(a, b), `${at}: the move is on the page`);
        assert.deepEqual([await ways(page), await page.locator(".going").count()], [[], 0], `${at}: somebody else's`);
        await page.keyboard.press("]");
        await until(() => there("doing").includes(open), `${at}: one's own is written`);
        await until(() => isGone(open, next), `${at}: and on the page`);
        assert.deepEqual([await ways(page), await page.locator(".going").count()], [[], 0], `${at}: one's own`);
      }
      // Where the two have room again, a card is seen to go.
      await page.setViewportSize({ width: 1280, height: 800 });
      await until(() => page.locator(".board").isVisible(), "both");
      await ways(page);
      const [a] = there("todo") as [string];
      elsewhere(on.board(), { do: "move", id: a, list: "doing", place: { before: there("doing")[0]! } });
      await until(async () => (await ways(page)).some(({ what }) => what === numberOf(a)), "it goes");
    });

    test("held while somebody else moves it, it goes where it is let go", async () => {
      const page = await start();
      const [a] = there("todo") as [string];
      const [, second] = there("doing") as [string, string];
      await drag(page, card(page, a), card(page, second), false);
      await page.locator(".column[data-aimed]").waitFor();
      elsewhere(on.board(), { do: "move", id: a, list: "review" });
      await column(page, "review").locator(`[data-id="${a}"]`).waitFor({ state: "attached" });
      assert.equal(await page.locator(".ghost").count(), 1);
      assert.deepEqual(await ways(page), [], "it is in a hand, and goes nowhere");
      await page.mouse.up();
      await until(() => there("doing")[1] === a, "it where it was let go");
      await nothingLeft(page);
      assert.equal(await page.locator(`#main [data-id="${a}"]`).count(), 1);
    });

    withEachLetters(test, "one whose list has to scroll for it goes to where it is after that", async () => {
      const page = await start();
      await page.setViewportSize({ width: 900, height: 900 });
      const lists = page.locator(".lists");
      // The last of its list, which comes last in the next one too, and that is half out of the window.
      const id = there("todo").at(-1)!;
      await card(page, there("todo")[0]!).focus();
      await page.keyboard.press("End");
      await until(() => page.evaluate((id) => (document.activeElement as HTMLElement).dataset.id === id, id), "the last one");
      for (const list of ["doing", "review", "done"]) {
        await page.evaluate(() => Object.assign(window, { stops: true }));
        await ways(page);
        await page.keyboard.press("]");
        const copies = (await ways(page)).filter(({ copy }) => copy);
        assert.deepEqual(copies.map(({ what }) => what), [numberOf(id)], "those that scroll away are not on their way");
        const [way] = copies as [Way];
        const is = await boxOf(page, id);
        near(way.to, is, `to where it is in ${list}`);
        assert.equal(way.gone, false);
        const { x, width } = (await lists.boundingBox())!;
        assert.ok(is.x >= x && is.x + is.width <= x + width, "in sight");
        await until(() => on.there(id).list === list, "the move at the server");
      }
      assert.ok((await lists.evaluate(({ scrollLeft }) => scrollLeft)) > 0, "the board scrolled");
    });

    test("a list that somebody scrolls stays under their hand while others move cards", async () => {
      const page = await start();
      const id = there("review")[0]!;
      await ways(page);
      await page.evaluate((id) => {
        const review = document.querySelector('[data-list="review"] .cards ul')!;
        // After the change and before the frame it is drawn with.
        new MutationObserver((_, seen) => {
          if (review.querySelector(`[data-id="${id}"]`)) return;
          seen.disconnect();
          document.querySelector('[data-list="todo"] .cards')!.scrollTop += 60;
        }).observe(review, { childList: true, subtree: true });
      }, id);
      elsewhere(on.board(), { do: "move", id, list: "doing", place: { before: there("doing")[0]! } });
      await column(page, "doing").locator(`[data-id="${id}"]`).waitFor({ state: "attached" });
      const went = (await ways(page)).map(({ what }) => what);
      assert.equal(await column(page, "todo").locator(".cards").evaluate(({ scrollTop }) => scrollTop), 60);
      assert.ok(went.includes(numberOf(id)));
      const todo = new Set(there("todo").map(numberOf));
      assert.deepEqual(went.filter((what) => todo.has(what)), []);
    });

    withEachLetters(test, "lists that change take their cards with them", async () => {
      const page = await start();
      const { lists } = on.board();
      const keys = lists.map(({ key }) => key);
      const first = column(page, "todo");
      const was = (await first.boundingBox())!.x;
      elsewhere(on.board(), { do: "lists", was: keys, lists: [...keys.filter((key) => key !== "todo"), "todo"] });
      await until(async () => (await first.boundingBox())!.x !== was, "another order of the lists");
      assert.deepEqual(await ways(page), []);
    });

    test("where the last changed is first, the one that goes is over the others", async () => {
      const page = await start("board?sort=changed");
      const cards = column(page, "todo").locator("[data-id]");
      const id = (await cards.nth(4).getAttribute("data-id"))!;
      await page.evaluate(() => Object.assign(window, { stops: true }));
      elsewhere(on.board(), { do: "tag", id, add: ["looked-at"], remove: [] });
      await until(async () => (await cards.first().getAttribute("data-id")) === id, "it at the top");
      await ways(page);
      const over = () => page.locator("li[data-goes] [data-id]").evaluateAll((all) => all.map((one) => (one as HTMLElement).dataset.id));
      assert.deepEqual(await over(), [id]);
      // Back down again too, when the server does not take it.
      const other = (await cards.nth(3).getAttribute("data-id"))!;
      on.server.switches.refuse = { code: "invalid", message: "Not this one." } as never;
      const answer = hold(on);
      await cards.nth(3).focus();
      await page.keyboard.press("i");
      await until(async () => (await cards.first().getAttribute("data-id")) === other, "it at the top");
      answer();
      await until(async () => (await cards.nth(3).getAttribute("data-id")) === other, "it back");
      await ways(page);
      assert.deepEqual(await over(), [other]);
    });

    withEachLetters(test, "whoever goes to another page, or to rows, with a card in hand", async () => {
      const page = await start();
      const [a] = there("todo") as [string];
      const [, second] = there("doing") as [string, string];
      await drag(page, card(page, a), card(page, second), false);
      await page.locator(".column[data-aimed]").waitFor();
      await page.keyboard.press("v");
      const line = page.locator(".rows li[data-held]");
      await line.waitFor({ state: "attached" });
      await until(async () => {
        const [heading, first] = await page.locator(".rows li").evaluateAll((all) => all.slice(0, 3).filter((one) => !one.matches("[data-held]")).map((one) => one.getBoundingClientRect()));
        return first!.top >= heading!.bottom - 1 && first!.top - heading!.bottom < 45;
      }, "room for a row, and none over the name of its list");
      await page.keyboard.press("v");
      await page.locator(".column[data-aimed]").waitFor();
      await page.evaluate(() => (history.pushState(null, "", location.href.replace("/board", "/roadmap")), dispatchEvent(new PopStateEvent("popstate"))));
      await until(async () => (await page.locator(".lists, .ghost").count()) === 0, "it let go");
      await page.mouse.up();
      await page.waitForTimeout(100);
      assert.equal(on.server.asked.get("act") ?? 0, 0);
    });

    test("nothing is seen to go with less movement, with another view, on a page nobody looks at, or when many go at once", async () => {
      const page = await start();
      const move = async (what: string) => {
        const id = there("todo")[0]!;
        elsewhere(on.board(), { do: "move", id, list: "doing", place: { before: there("doing")[0]! } });
        await column(page, "doing").locator(`[data-id="${id}"]`).waitFor({ state: "attached" });
        return assert.deepEqual(await ways(page), [], what);
      };
      await page.emulateMedia({ reducedMotion: "reduce" });
      await move("less movement");
      await page.emulateMedia({ reducedMotion: "no-preference" });
      await page.evaluate(() => Object.defineProperty(document, "hidden", { get: () => true, configurable: true }));
      await move("a page nobody looks at");
      await page.evaluate(() => Reflect.deleteProperty(document, "hidden"));
      await page.keyboard.press("v");
      await page.locator(".rows [data-id]").first().waitFor();
      await page.keyboard.press("v");
      await column(page, "todo").locator("[data-id]").first().waitFor();
      assert.deepEqual(await ways(page), [], "columns and rows");
      const all = await column(page, "todo").locator("[data-id]").count();
      await page.keyboard.press("f");
      await page.getByRole("combobox").fill("welcome");
      await page.keyboard.press("Enter");
      await until(async () => (await column(page, "todo").locator("[data-id]").count()) < all, "some of them");
      await page.goBack();
      await until(async () => (await column(page, "todo").locator("[data-id]").count()) === all, "all of them again");
      assert.deepEqual(await ways(page), [], "a filter");
      for (const many of [9, 8]) {
        on.server.switches.down = true;
        const ids = there("todo").slice(0, many);
        for (const id of ids) elsewhere(on.board(), { do: "move", id, list: "review", place: { before: there("review")[0]! } });
        on.server.switches.down = false;
        await column(page, "review").locator(`[data-id="${ids.at(-1)}"]`).waitFor({ state: "attached" });
        const went = await ways(page);
        if (many > 8) assert.deepEqual(went, [], "nine at once");
        else assert.ok(went.filter(({ copy }) => copy).length > 1, "eight at once");
        await nothingLeft(page);
      }
    });
  });
}
