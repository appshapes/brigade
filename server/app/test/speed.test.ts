// The speeds the plan promises, on a board of 5,000 work items: open within a second, an act of one's own within 50 ms,
// anybody else's within half a second. Each is measured several times and the middle one counts, so that a machine that
// is busy for a moment fails nothing. `CAP=1` measures the largest board a server takes too, and holds nothing for it. On
// a runner of CI's the times are said and not held: they would be the runner's, and fail for nothing of ours.

import assert from "node:assert/strict";
import { test } from "node:test";
import { LANTERN, requirement, withProjects } from "../standin/made.ts";
import { elsewhere, TEAMS } from "../standin/server.ts";
import { BROWSERS, card, dialog, panel, Session, until } from "./browser.ts";

const middle = (all: number[]): number => all.toSorted((a, b) => a - b)[Math.floor(all.length / 2)]!;

interface Measured {
  open: number[];
  own: number[];
  panel: number[];
  others: number[];
  filter: number[];
  typing: number[];
  scrolling: number[];
  megabytes: number;
}

/** Runs in the page: when it first has what is looked for, once that is painted. */
const seen = (selector: string) =>
  new Promise<number>((found) => {
    const look = () => {
      if (!document.querySelector(selector)) return false;
      watcher.disconnect();
      requestAnimationFrame(() => setTimeout(() => found(performance.timeOrigin + performance.now())));
      return true;
    };
    const watcher = new MutationObserver(look);
    watcher.observe(document, { childList: true, subtree: true, attributes: true });
    look();
  });

async function measure(on: Session, team: string): Promise<Measured> {
  const { page } = on;
  const all: Measured = { open: [], own: [], panel: [], others: [], filter: [], typing: [], scrolling: [], megabytes: 0 };
  await page.addInitScript(`window.seen = ${seen}; window.opened = seen("#main [data-id]")`);
  for (let nth = 0; nth < 7; nth++) {
    await on.open("board", team);
    all.open.push(await page.evaluate(() => (window as never as { opened: Promise<number> }).opened.then((at) => at - performance.timeOrigin)));
  }
  /** Presses a key, and says how long it took from the key to the page as `what` wants it, painted; -1 when it never was. */
  const press = async (key: string, what: string): Promise<number> => {
    // The watching is set up before the key is pressed: a key can overtake what is not waited for.
    await page.evaluate((what) => {
      const is = new Function("was", `return ${what}`) as (was: string | null | undefined) => boolean;
      const was = document.querySelector(".beside header .number, .count")?.textContent;
      const time = new Promise<number>((done) => {
        addEventListener("keydown", (event) => {
          const end = performance.now() + 1000;
          const look = () => {
            if (is(was) || performance.now() > end) setTimeout(() => done(performance.now() > end ? -1 : performance.now() - event.timeStamp));
            else requestAnimationFrame(look);
          };
          requestAnimationFrame(look);
        }, { once: true, capture: true });
      });
      Object.assign(window, { time });
    }, what);
    await page.keyboard.press(key);
    return page.evaluate(() => (window as never as { time: Promise<number> }).time);
  };
  const lists = on.board(team).lists.filter(({ hidden }) => !hidden).map(({ key }) => key);
  const { id } = on.some(({ list }) => list === lists[0], team);
  await card(page, id).focus();
  for (let nth = 0; nth < 21; nth++) {
    const there = lists.indexOf(on.there(id, team).list);
    const [key, next] = there === 0 ? ["]", lists[1]] : ["[", lists[there - 1]];
    all.own.push(await press(key!, `document.querySelector('[data-list="${next}"] [data-id="${id}"]')`));
    await until(() => on.there(id, team).list === next, "the act at the server");
    await until(() => page.evaluate((id) => (document.activeElement as HTMLElement).dataset.id === id, id), "the focus on the card");
  }
  // The newest of all, which is at the top of whichever list it goes to: what is far down a list is not on the page.
  const newest = on.some((item) => item.id !== id, team).id;
  for (let nth = 0; nth < 11; nth++) {
    const list = lists[1 + (nth % 2)]!;
    const waits = page.evaluate((selector) => (window as never as { seen: typeof seen }).seen(selector), `[data-list="${list}"] [data-id="${newest}"]`);
    await page.evaluate(() => 0);
    const from = Date.now();
    elsewhere(on.board(team), { do: "move", id: newest, list });
    all.others.push((await waits) - from);
  }
  await card(page, id).focus();
  await page.keyboard.press("Enter");
  await panel(page).waitFor();
  for (let nth = 0; nth < 11; nth++) all.panel.push(await press("j", "document.querySelector('.beside header .number')?.textContent !== was"));
  await page.keyboard.press("Escape");
  await page.keyboard.press("f");
  await dialog(page).getByRole("combobox").waitFor();
  // In the menu, until the line that offers these words says how many have them.
  for (const letter of "customer's") all.filter.push(await press(letter, `document.querySelector('.options li')?.textContent.includes(document.querySelector('dialog input').value)`));
  await page.keyboard.press("Enter");
  await page.getByLabel("Words in the title").focus();
  await page.keyboard.press("ControlOrMeta+a");
  // A letter that takes nothing away changes nothing.
  for (const letter of "customer's") all.typing.push(await press(letter, "document.querySelector('.count').textContent !== was"));
  all.scrolling = await page.evaluate(async () => {
    const cards = document.querySelector(".cards")!;
    const times: number[] = [];
    let last = await new Promise<number>(requestAnimationFrame);
    for (let nth = 0; nth < 60; nth++) {
      cards.scrollTop += 400;
      const now = await new Promise<number>(requestAnimationFrame);
      times.push(now - last);
      last = now;
    }
    return times;
  });
  all.typing = all.typing.filter((time) => time > 0);
  const devtools = await on.context.newCDPSession(page);
  await devtools.send("HeapProfiler.collectGarbage");
  all.megabytes = (await devtools.send("Runtime.getHeapUsage")).usedSize / 1e6;
  return all;
}

const said = ({ megabytes, ...times }: Measured): string =>
  Object.entries(times).map(([name, all]) => `${name} ${middle(all).toFixed(0)} ms (at most ${Math.max(...all).toFixed(0)})`).join(", ") + `, ${megabytes.toFixed(0)} MB`;

/** The plan's figures are for one browser, and only Chromium says what memory a page takes. */
const skip = !BROWSERS.includes("chromium");

test("5,000 work items open, change and follow at the plan's speeds", { skip }, async (t) => {
  const on = await Session.start();
  try {
    const measured = await measure(on, TEAMS.large);
    t.diagnostic(said(measured));
    assert.ok(Math.min(...measured.own, ...measured.panel) > 0, "every key did what it does");
    if (process.env.CI) return;
    assert.ok(middle(measured.open) < 1000, "the board is there within a second");
    assert.ok(middle(measured.own) < 50, "an act of one's own within 50 ms");
    assert.ok(middle(measured.others) < 500, "anybody else's within half a second");
  } finally {
    await on.end();
    await on.browser.close();
  }
});

test("a project of 40 requirements opens, changes and follows at the same speeds", { skip }, async (t) => {
  const on = await Session.start();
  try {
    const { page } = on;
    const board = withProjects(on.board(TEAMS.large), 40);
    await page.addInitScript(`window.seen = ${seen}; window.opened = seen("#main .need")`);
    const open: number[] = [];
    for (let nth = 0; nth < 7; nth++) {
      await on.open(`projects/${LANTERN}`, TEAMS.large);
      open.push(await page.evaluate(() => (window as never as { opened: Promise<number> }).opened.then((at) => at - performance.timeOrigin)));
    }
    const watch = (selector: string) => page.evaluate((selector) => (window as never as { seen: typeof seen }).seen(selector), selector);
    const [own, others]: [number[], number[]] = [[], []];
    for (let nth = 0; nth < 11; nth++) {
      // One's own, from the press to the page: which are shown.
      const which = page.getByRole("group", { name: "Show only" }).getByRole("button", { name: /not yet$/ });
      const pressed = nth % 2 === 0;
      const at = page.evaluate((pressed) => new Promise<number>((done) => addEventListener("click", ({ timeStamp }) => {
        const look = () => (document.querySelectorAll(".need").length === (pressed ? 10 : 40) ? setTimeout(() => done(performance.now() - timeStamp)) : requestAnimationFrame(look));
        requestAnimationFrame(look);
      }, { once: true, capture: true })), pressed);
      await page.evaluate(() => 0);
      await which.click();
      own.push(await at);
    }
    await page.reload();
    for (let nth = 0; nth < 11; nth++) {
      const id = requirement(4 * (nth % 10) + 4);
      const is = nth === 10 ? "in_part" : "holds";
      const waits = watch(`[id="${id}"] .sign.${is}`);
      await page.evaluate(() => 0);
      const from = Date.now();
      elsewhere(board, { do: "mark-requirement", id, is, ...(is === "in_part" && { does: "One.", does_not: "Two." }) });
      others.push((await waits) - from);
    }
    t.diagnostic(Object.entries({ open, own, others }).map(([name, all]) => `${name} ${middle(all).toFixed(0)} ms (at most ${Math.max(...all).toFixed(0)})`).join(", "));
    if (process.env.CI) return;
    assert.ok(middle(open) < 1000, "the project is there within a second");
    assert.ok(middle(own) < 50, "an act of one's own within 50 ms");
    assert.ok(middle(others) < 500, "anybody else's within half a second");
  } finally {
    await on.end();
    await on.browser.close();
  }
});

test("a hundred of 5,000 are chosen, closed, moved and put back at the same speeds", { skip }, async (t) => {
  const on = await Session.start();
  try {
    const { page } = on;
    const board = on.board(TEAMS.large);
    const list = board.lists.find(({ hidden }) => !hidden)!.key;
    const other = board.lists.filter(({ hidden, key }) => !hidden && key !== list)[0]!.key;
    const ids = [...board.held.values()].map(({ whole }) => whole).filter((whole) => !whole.kind && whole.state === "open" && whole.list === list).slice(0, 100).map(({ id }) => id);
    assert.equal(ids.length, 100);
    for (const id of ids) board.held.get(id)!.whole.tags.push("batch");
    const whole = [...board.held.values()].map(({ whole }) => whole).filter(({ kind, state, list: its }) => !kind && state === "open" && its === list).length;
    await on.open("board?tag=batch", TEAMS.large);
    await page.locator(`[data-list="${list}"] [data-id]`).first().focus();
    /** From a key to the page as it is to be, painted, and the longest time without a frame until every act is answered. */
    const press = async (key: string, is: string): Promise<void> => {
      await page.evaluate(([is]) => {
        const isSo = new Function(`return ${is}`) as () => boolean;
        const time = new Promise((done) => addEventListener("keydown", ({ timeStamp }) => {
          let [last, longest, took] = [timeStamp, 0, 0];
          const look = () => {
            const now = performance.now();
            if (took > 0) longest = Math.max(longest, now - last);
            if (took === 0 && isSo()) setTimeout(() => (took = performance.now() - timeStamp));
            last = now;
            if ((took > 0 && (window as never as { over: boolean }).over) || now - timeStamp > 60_000) done({ took, longest });
            else requestAnimationFrame(look);
          };
          requestAnimationFrame(look);
        }, { once: true, capture: true }));
        Object.assign(window, { time, over: false });
      }, [is]);
      await page.keyboard.press(key);
    };
    const over = async (): Promise<{ took: number; longest: number }> => {
      await page.evaluate(() => void Object.assign(window, { over: true }));
      return page.evaluate(() => (window as never as { time: Promise<{ took: number; longest: number }> }).time);
    };
    const count = `Number(document.querySelector('[data-list="${list}"] h2 .quiet').textContent)`;
    await press(process.platform === "darwin" ? "Meta+a" : "Control+a", "document.querySelector('.several b')?.textContent === '100 chosen'");
    await page.locator(".several").waitFor();
    const all: Record<string, { took: number; longest: number }> = { choose: await over() };
    const choose = async () => {
      await page.evaluate(() => (history.pushState({}, "", "?tag=batch"), dispatchEvent(new PopStateEvent("popstate"))));
      await until(async () => (await page.evaluate(count)) === 100, "the hundred alone");
      await page.locator(`[data-list="${list}"] [data-id]`).first().focus();
      if ((await page.locator(".several").count()) === 0) await page.keyboard.press(process.platform === "darwin" ? "Meta+a" : "Control+a");
      await page.evaluate(() => (history.pushState({}, "", "?"), dispatchEvent(new PopStateEvent("popstate"))));
      await until(async () => ((await page.evaluate(count)) as number) > 100, "all of the board");
      await page.locator(".several b", { hasText: "100 chosen" }).waitFor();
      return (await page.evaluate(count)) as number;
    };
    for (const [name, key, words, done] of [["close", "x", "Done", (id: string) => on.there(id, TEAMS.large).state === "done"], ["move", "s", other, (id: string) => on.there(id, TEAMS.large).list === other]] as const) {
      const had = await choose();
      await page.keyboard.press(key);
      await dialog(page).getByRole("combobox").fill(words);
      await press("Enter", `${count} === ${had - 100}`);
      await until(() => ids.every(done), `${name} at the server`);
      all[name] = await over();
      await press("z", `${count} === ${had}`);
      await until(() => ids.every((id) => !done(id)), `${name} put back at the server`);
      all[`${name} undone`] = await over();
    }
    // And all of the longest list there is to choose, which the promise is not for.
    await page.keyboard.press("Escape");
    await page.locator(`[data-list="${list}"] [data-id]`).first().focus();
    await page.keyboard.press(process.platform === "darwin" ? "Meta+a" : "Control+a");
    await page.keyboard.press("s");
    await dialog(page).getByRole("combobox").fill(other);
    await press("Enter", `document.querySelector('.told [role=status]').textContent.includes('moved to')`);
    await until(async () => ids.every((id) => on.there(id, TEAMS.large).list === other), "all of it at the server");
    const { took, longest } = await over();
    t.diagnostic(`all ${whole} of a list: ${took.toFixed(0)} ms, then no frame for ${longest.toFixed(0)} ms at most`);
    t.diagnostic(Object.entries(all).map(([name, { took, longest }]) => `${name} ${took.toFixed(0)} ms, then no frame for ${longest.toFixed(0)} ms at most`).join("; "));
    assert.ok(Object.values(all).every(({ took }) => took > 0), "every key did what it does");
    if (process.env.CI) return;
    for (const [name, { took, longest }] of Object.entries(all)) {
      assert.ok(took < 100, `${name}: a hundred acts of one's own within 100 ms, and it took ${took}`);
      assert.ok(longest < 100, `${name}: the page goes on while they are answered, and stood for ${longest}`);
    }
  } finally {
    await on.end();
    await on.browser.close();
  }
});

test("a board at the cap of 20,000", { skip: skip || !process.env.CAP }, async (t) => {
  const on = await Session.start({ cap: true });
  try {
    t.diagnostic(said(await measure(on, TEAMS.cap)));
  } finally {
    await on.end();
    await on.browser.close();
  }
});
