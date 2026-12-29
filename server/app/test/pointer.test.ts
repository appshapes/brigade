// What the mouse of `pointer.ts` has to hold, on a page of its own, so that what an app is told can be counted. No desktop is touched.

import assert from "node:assert/strict";
import { after, afterEach, before, beforeEach, describe, test } from "node:test";
import type { Browser, BrowserContext, Page } from "playwright-core";
import { BROWSERS, KINDS, newContext } from "./browser.ts";
import { ownMouse } from "./pointer.ts";

// These move the pointer themselves.
delete process.env.STRAYS;
const BARE = `<!doctype html><body style="margin:0"><button style="position:absolute;left:300px;top:200px;width:200px;height:60px">On or off</button>
<a href="/second" style="position:absolute;left:300px;top:500px">The second page</a>
<script>window.app = []; window.isOn = false; document.querySelector("button").onclick = () => (isOn = !isOn);
for (const kind of ["pointermove", "pointerdown", "pointerup"]) addEventListener(kind, (event) => app.push(kind + " " + event.clientX + "," + event.clientY), true);</script>`;

for (const name of BROWSERS) describe(`the mouse that is held, in ${name}`, () => {
  let [browser, context, page] = [] as unknown as [Browser, BrowserContext, Page];
  before(async () => void (browser = await KINDS[name].launch()));
  after(() => browser.close());
  beforeEach(async () => {
    context = await newContext(browser, { viewport: { width: 1000, height: 800 } });
    await context.route("**/*", (route) => route.fulfill({ contentType: "text/html", body: BARE }));
    page = await context.newPage();
    await page.goto("http://bare.test/first");
  });
  afterEach(() => context.close());
  const app = (kind: string) => page.evaluate((kind) => (window as unknown as { app: string[] }).app.filter((one) => one.startsWith(kind)), kind);
  const isOn = () => page.evaluate(() => (window as unknown as { isOn: boolean }).isOn);
  /** Does something else in place of a step, or after it, the first time alone. */
  const once = <Step extends "move" | "down" | "up">(step: Step, does: (own: ReturnType<typeof ownMouse>, ...args: any[]) => Promise<void>) => {
    const mouse = ownMouse(page);
    const own = { ...mouse };
    let isDone = false;
    mouse[step] = ((...args: any[]) => (isDone ? (own[step] as any)(...args) : ((isDone = true), does(own, ...args)))) as never;
  };
  const strays = async ({ move }: ReturnType<typeof ownMouse>) => (await move(700, 230), await move(400, 230));

  test("a press that arrived is not made again because the pointer was elsewhere after it", async (t) => {
    t.mock.method(console, "log", () => {});
    await page.mouse.move(400, 230);
    once("down", async (own) => (await own.down(), await strays(own)));
    await page.mouse.down();
    assert.deepEqual(await app("pointerdown"), ["pointerdown 400,230"]);
  });
  test("and neither is a letting go: what is pressed once is pressed once", async (t) => {
    t.mock.method(console, "log", () => {});
    await page.mouse.move(400, 230);
    once("up", async (own) => (await own.up(), await strays(own)));
    await page.mouse.down();
    await page.mouse.up();
    assert.deepEqual([await app("pointerup"), await isOn()], [["pointerup 400,230"], true]);
  });
  test("a move that ends on its way has not arrived", async (t) => {
    const { mock } = t.mock.method(console, "log", () => {});
    await page.mouse.move(100, 100);
    once("move", (own) => own.move(300, 200, { steps: 4 }));
    await page.mouse.move(500, 300, { steps: 8 });
    assert.deepEqual([(await app("pointermove")).at(-1), mock.callCount()], ["pointermove 500,300", 1]);
  });
  test("a press of which the page heard nothing but a move there is made again", async (t) => {
    t.mock.method(console, "log", () => {});
    await page.mouse.move(400, 230);
    once("down", (own) => own.move(401, 230));
    await page.mouse.down();
    assert.equal((await app("pointerdown")).length, 1);
  });
  // As the Mac's log had it on 2026-12-27: two changes of desktop, 1.2 seconds from the end of one to the end of the other. What lies between
  // them here is too short to count as steady.
  for (const [what, step] of [["elsewhere", "move"], ["of nothing", "down"]] as const)
    test(`a ${step} during two changes of desktop in a row, when the page is told ${what}, arrives once they are over`, async (t) => {
      const { mock } = t.mock.method(console, "log", () => {});
      await page.mouse.move(step === "move" ? 100 : 400, 230);
      const own = ownMouse(page);
      const { move, down, up } = own;
      const begun = Date.now();
      const changes = () => [[0, 850], [900, 1900]].some(([from, to]) => Date.now() - begun >= from! && Date.now() - begun < to!);
      own.move = async (x, y, options) => (changes() ? step === "move" ? move(x + 300, y, options) : undefined : move(x, y, options));
      own.down = async (options) => (changes() ? undefined : down(options));
      own.up = up;
      await (step === "move" ? page.mouse.move(400, 230) : page.mouse.down());
      const arrived = await app(`pointer${step}`);
      assert.deepEqual([arrived.at(-1), arrived.filter((one) => one.endsWith(" 400,230")).length], [`pointer${step} 400,230`, 1]);
      assert.ok(Date.now() - begun >= 1900, "both were waited for");
      assert.equal(mock.callCount(), 1, "it was sent again once, and said");
    });
  test("nothing that strays reaches the app between a step that did not arrive and the next try", async (t) => {
    t.mock.method(console, "log", () => {});
    await page.mouse.move(400, 230);
    const own = ownMouse(page);
    const { move, down } = own;
    let begun = 0;
    let strays: Promise<void> | undefined;
    own.down = async (options) => {
      if (begun && Date.now() - begun >= 700) return down(options);
      if (begun) return;
      begun = Date.now();
      strays = (async () => { for (let nth = 0; Date.now() - begun < 700; nth++) await move(700, 230 + (nth % 2)); })();
    };
    await page.mouse.down();
    await strays;
    assert.deepEqual([(await app("pointermove 70")).length, await app("pointerdown")], [0, ["pointerdown 400,230"]]);
  });
  test("a letting go during a change of desktop still makes its click", async (t) => {
    t.mock.method(console, "log", () => {});
    await page.mouse.move(400, 230);
    await page.mouse.down();
    const own = ownMouse(page);
    const { move, down, up } = own;
    const begun = Date.now();
    const isOff = () => Date.now() - begun < 700;
    own.move = (x, y, options) => move(isOff() ? x + 300 : x, y, options);
    own.down = async (options) => (isOff() && (await move(700, 230)), down(options));
    own.up = async (options) => (isOff() && (await move(700, 230)), up(options));
    await page.mouse.up();
    assert.deepEqual([await app("pointerdown"), await app("pointerup"), await isOn()], [["pointerdown 400,230"], ["pointerup 400,230"], true]);
  });
  test("the end of a drag that is made again is no click on what lies there", async (t) => {
    const { mock } = t.mock.method(console, "log", () => {});
    await page.mouse.move(100, 100);
    await page.mouse.down();
    await page.mouse.move(400, 230, { steps: 4 });
    once("up", async (own) => (await own.move(700, 230), await own.up()));
    await page.mouse.up();
    assert.deepEqual([await app("pointerdown"), await app("pointerup"), await isOn(), mock.callCount()], [["pointerdown 100,100"], ["pointerup 400,230"], false, 1]);
    // And a click there after it is one.
    await page.mouse.click(400, 230);
    assert.equal(await isOn(), true);
  });
  test("a pointer that strays in the middle of a drag selects no text, which the next press would drag", async (t) => {
    t.mock.method(console, "log", () => {});
    // As the app has it: from the first move of a drag on nothing can be selected.
    await page.evaluate(() => {
      document.body.insertAdjacentHTML("beforeend", "<style>.dragging, .dragging * { user-select: none; -webkit-user-select: none; }</style>" +
        [600, 640, 680].map((top) => `<p style="position:absolute;margin:0;left:100px;top:${top}px;width:400px;font-size:20px">A row that says something</p>`).join(""));
      addEventListener("pointermove", ({ buttons }) => document.documentElement.classList.toggle("dragging", buttons > 0));
    });
    for (const [x, y] of [[1400, 650], [300, 690]] as const) {
      await page.mouse.move(150, 610);
      await page.mouse.down();
      await ownMouse(page).move(x, y, { steps: 3 });
      await page.mouse.move(180, 650, { steps: 4 });
      await page.mouse.up();
      assert.equal(await page.evaluate(() => getSelection()!.toString()), "", `by way of ${x}, ${y}`);
      const before = (await app("pointerup")).length;
      await page.mouse.move(150, 655);
      await page.mouse.down();
      await page.mouse.move(180, 700, { steps: 4 });
      await page.mouse.up();
      assert.equal((await app("pointerup")).length, before + 1, "the next drag is one too");
    }
  });
  test("and text that is selected on purpose is selected all the same, from the press to the letting go", async (t) => {
    t.mock.method(console, "log", () => {});
    await page.evaluate(() => document.body.insertAdjacentHTML("beforeend", '<p style="position:absolute;margin:0;left:100px;top:600px;font-size:20px;white-space:nowrap">A row that says something, and says it at some length</p>'));
    const selected = () => page.evaluate(() => getSelection()!.toString());
    const selects = async (strays: boolean) => {
      await page.mouse.move(102, 610);
      await page.mouse.down();
      if (strays) await ownMouse(page).move(1400, 610, { steps: 3 });
      await page.mouse.move(250, 610, { steps: 4 });
      await page.mouse.up();
      return selected();
    };
    const honest = await selects(false);
    assert.match(honest, /^A row/);
    await page.mouse.click(600, 300);
    assert.equal(await selected(), "");
    assert.equal(await selects(true), honest);
  });
  test("a step whose page has gone is not made again on the next one, and does not hang", { timeout: 20_000 }, async (t) => {
    t.mock.method(console, "log", () => {});
    await page.mouse.move(400, 230);
    let nth = 0;
    let goes: Promise<unknown> | undefined;
    const own = ownMouse(page);
    own.down = async () => void nth++;
    // As Firefox has it, whose move never comes back when another page comes meanwhile. A real one would leave its whole browser without a mouse.
    own.move = () => ((goes ??= page.goto("http://bare.test/second")), new Promise<void>(() => {}));
    const over = await Promise.race([page.mouse.down().then(() => "over"), new Promise((then) => setTimeout(then, 5000, "hangs"))]);
    await goes;
    assert.deepEqual([over, nth, new URL(page.url()).pathname], ["over", 1, "/second"]);
  });
  test("a step that is lost while the page's clock stands is made again, and nothing hangs", { timeout: 20_000 }, async (t) => {
    t.mock.method(console, "log", () => {});
    await page.clock.install();
    await page.clock.pauseAt(new Date(Date.now() + 1000));
    once("move", async () => {});
    const over = await Promise.race([page.mouse.move(400, 230).then(() => "arrived"), new Promise((then) => setTimeout(then, 8000, "hangs"))]);
    assert.equal(over, "arrived");
  });
  test("a move on the page that a locator's press went to is an honest one", async (t) => {
    const { mock } = t.mock.method(console, "log", () => {});
    await page.mouse.move(5, 5);
    await page.getByRole("link").click();
    await page.waitForURL("**/second");
    await page.mouse.move(700, 100, { steps: 8 });
    assert.deepEqual([(await app("pointermove")).at(-1), mock.callCount()], ["pointermove 700,100", 0]);
  });
  test("a pointer that is moved while it rests comes back before the press, and that is said", async (t) => {
    const { mock } = t.mock.method(console, "log", () => {});
    await page.mouse.move(400, 230);
    await ownMouse(page).move(700, 230);
    await page.mouse.down();
    await page.mouse.up();
    assert.deepEqual([await app("pointerdown"), await isOn(), mock.callCount()], [["pointerdown 400,230"], true, 1]);
  });
  test("a press after a locator's own step is where that was, and nothing is said", async (t) => {
    const { mock } = t.mock.method(console, "log", () => {});
    await page.mouse.move(5, 5);
    await page.getByRole("button").hover();
    await page.mouse.down();
    await page.mouse.up();
    assert.deepEqual([await app("pointerdown"), await isOn(), mock.callCount()], [["pointerdown 400,230"], true, 0]);
  });
  /** What the app hears of keys, each with whether the pointer is on the button then. */
  const hearsKeys = () => page.evaluate(() => {
    for (const kind of ["keydown", "keyup"]) addEventListener(kind, (event) => {
      const { key, repeat } = event as KeyboardEvent;
      (window as unknown as { app: string[] }).app.push(`${kind} ${key}${repeat ? " again" : ""} ${document.querySelector("button")?.matches(":hover") ? "on" : "off"}`);
    }, true);
  });
  const ways = [["the mouse", () => page.mouse.move(400, 230)], ["a locator's hover", () => page.getByRole("button").hover()], ["a locator's press", () => page.getByRole("button").click()]] as const;
  for (const [what, goes] of ways)
    for (const aside of [300, 1791])
      test(`a key comes with the pointer where ${what} left it, though it was moved ${aside} points aside, and the app hears of nothing else`, async (t) => {
        const { mock } = t.mock.method(console, "log", () => {});
        await goes();
        await hearsKeys();
        const moves = (await app("pointer")).length;
        await ownMouse(page).move(400 + aside, 230);
        await page.keyboard.press("h");
        assert.deepEqual([await app("key"), mock.callCount()], [["keydown h on", "keyup h on"], 1]);
        assert.deepEqual([...new Set((await app("pointer")).slice(moves))].filter((one) => !one.endsWith(" 400,230")), []);
      });
  test("a pointer that goes in the very moment of the key is too late for it or is brought back", async (t) => {
    t.mock.method(console, "log", () => {});
    await page.getByRole("button").hover();
    await hearsKeys();
    for (let nth = 0; nth < 20; nth++) await Promise.all([ownMouse(page).move(700, 230), page.keyboard.press("h")]);
    // Letting go of it does nothing in the app that has to do with the pointer.
    assert.deepEqual(await app("keydown"), Array(20).fill("keydown h on"));
  });
  test("a key that is held down is one press that goes on, wherever the pointer went meanwhile", async (t) => {
    t.mock.method(console, "log", () => {});
    await page.getByRole("button").hover();
    await hearsKeys();
    for (let nth = 0; nth < 3; nth++) {
      await ownMouse(page).move(700, 230);
      await page.keyboard.down("h");
    }
    await page.keyboard.up("h");
    assert.deepEqual(await app("key"), ["keydown h on", "keydown h again on", "keydown h again on", "keyup h on"]);
  });
  test("a locator's own key is held as well, and words that are typed are not", async (t) => {
    t.mock.method(console, "log", () => {});
    await page.getByRole("button").hover();
    await hearsKeys();
    await ownMouse(page).move(700, 230);
    await page.keyboard.type("ab");
    await page.getByRole("button").press("h");
    assert.deepEqual(await app("keydown"), ["keydown a off", "keydown b off", "keydown h on"]);
  });
  test("a key that presses what has the focus does it, wherever the pointer rests", async () => {
    await page.mouse.move(700, 600);
    await page.getByRole("button").focus();
    await page.keyboard.press("Enter");
    assert.equal(await isOn(), true);
    await page.getByRole("link").focus();
    await page.keyboard.press("Enter");
    await page.waitForURL("**/second");
  });
  test("a key after no step of the pointer, or on another page than that, is a key", async (t) => {
    const { mock } = t.mock.method(console, "log", () => {});
    await hearsKeys();
    await page.keyboard.press("h");
    await page.getByRole("link").click();
    await page.waitForURL("**/second");
    await hearsKeys();
    await page.keyboard.press("j");
    assert.deepEqual([await app("keydown"), mock.callCount()], [["keydown j off"], 0]);
  });
  test("a locator's press that hit something else, and that Playwright makes again elsewhere, comes to the app", async () => {
    await page.evaluate(() => addEventListener("pointermove", () => (document.querySelector("button")!.style.left = "600px"), { once: true }));
    await page.getByRole("button").click();
    assert.equal(await isOn(), true);
    await hearsKeys();
    await page.keyboard.press("h");
    assert.deepEqual(await app("keydown"), ["keydown h on"]);
  });
  test("a page that is loaded again has the pointer where it was", async (t) => {
    const { mock } = t.mock.method(console, "log", () => {});
    for (const goes of [() => page.getByRole("button").hover(), () => page.getByRole("button").click()]) {
      await goes();
      await page.reload();
      await hearsKeys();
      await ownMouse(page).move(700, 230);
      await page.keyboard.press("h");
      assert.deepEqual([await app("keydown"), (await app("pointermove")).filter((one) => !one.endsWith(" 400,230"))], [["keydown h on"], []]);
    }
    assert.equal(mock.callCount(), 2);
  });
  /** Has the app write down what the pointer comes to and leaves, of the button alone. */
  const hearsWhatItLeaves = () => page.evaluate(() => { for (const kind of ["pointerenter", "pointerleave"]) document.querySelector("button")!.addEventListener(kind, () => (window as unknown as { app: string[] }).app.push(kind)); });
  test("what the pointer rested on hears that it left, wherever the pointer went before the next step", async (t) => {
    const { mock } = t.mock.method(console, "log", () => {});
    const goes = [() => page.mouse.move(700, 100), () => page.getByRole("link").hover(), () => page.getByRole("link").click({ trial: true }), () => page.mouse.move(700, 230)];
    for (const go of goes) {
      await page.reload();
      await hearsWhatItLeaves();
      await page.getByRole("button").hover();
      await ownMouse(page).move(700, 230);
      assert.deepEqual(await app("pointerleave"), []);
      await go();
      assert.deepEqual([await app("pointerenter"), await app("pointerleave")], [["pointerenter"], ["pointerleave"]], `${go}`);
    }
    assert.equal(mock.callCount(), goes.length);
  });
  for (const x of [700, 2191]) test(`a pointer that goes to ${x} before a locator's step has ended is brought back, and the app hears of both ways`, async (t) => {
    const { mock } = t.mock.method(console, "log", () => {});
    await hearsKeys();
    await hearsWhatItLeaves();
    // The step's own end asks the page where the press was let go: the pointer has gone by then.
    const asks = page.evaluate.bind(page);
    await page.evaluate(() => addEventListener("pointerup", () => ((window as unknown as { isUp: boolean }).isUp = true)));
    page.evaluate = (async (...args: Parameters<typeof asks>) => {
      if (await asks(() => (window as unknown as { isUp?: boolean }).isUp)) {
        page.evaluate = asks;
        await ownMouse(page).move(x, 230);
      }
      return asks(...args);
    }) as typeof asks;
    await page.getByRole("button").click();
    assert.equal(page.evaluate, asks);
    await page.keyboard.press("h");
    assert.deepEqual([await app("keydown"), (await app("pointermove")).at(-1), mock.callCount()], [["keydown h on"], "pointermove 400,230", 1]);
    assert.deepEqual([await app("pointerenter"), await app("pointerleave")], [["pointerenter", "pointerenter"], ["pointerleave"]]);
  });
  test("a key after the window was made smaller than where the pointer rests is a key", async (t) => {
    t.mock.method(console, "log", () => {});
    await page.mouse.move(700, 600);
    await page.setViewportSize({ width: 500, height: 400 });
    await hearsKeys();
    const moves = await app("pointermove");
    for (const key of ["h", "j"]) {
      await ownMouse(page).move(400, 230);
      await page.keyboard.press(key);
      await ownMouse(page).move(100, 100);
    }
    assert.deepEqual([(await app("keydown")).length, await app("pointermove")], [2, moves]);
  });
  test("the page that a link brought has the pointer where the link was pressed", async (t) => {
    const { mock } = t.mock.method(console, "log", () => {});
    await page.evaluate(() => document.querySelector("a")!.style.setProperty("top", "220px"));
    await page.getByRole("button").evaluate((button) => button.remove());
    await page.getByRole("link").click();
    await page.waitForURL("**/second");
    await hearsKeys();
    await ownMouse(page).move(700, 230);
    await page.keyboard.press("h");
    assert.deepEqual([await app("keydown"), mock.callCount()], [["keydown h on"], 1]);
  });
  test("and also when the pointer goes before the press has ended", async (t) => {
    const { mock } = t.mock.method(console, "log", () => {});
    await page.evaluate(() => document.querySelector("a")!.style.setProperty("top", "220px"));
    await page.getByRole("button").evaluate((button) => button.remove());
    const { move, down, up } = ownMouse(page);
    await move(330, 230);
    await down();
    await up();
    await page.waitForURL("**/second");
    await hearsKeys();
    await move(700, 230);
    await page.keyboard.press("h");
    assert.deepEqual([await app("keydown"), mock.callCount()], [["keydown h on"], 1]);
  });
  test("a locator's step that presses nothing leaves the pointer where it is", async (t) => {
    const { mock } = t.mock.method(console, "log", () => {});
    await page.evaluate(() => document.body.insertAdjacentHTML("beforeend", '<input type="checkbox" checked>'));
    await hearsKeys();
    const steps = [() => page.getByRole("checkbox").check(), () => page.getByRole("button").click({ trial: true }), () => assert.rejects(page.locator("#none").click({ timeout: 50 }))];
    for (const step of steps) {
      await page.getByRole("button").hover();
      await step();
      await ownMouse(page).move(700, 230);
      await page.keyboard.press("h");
    }
    assert.deepEqual([await app("keydown"), mock.callCount()], [Array(3).fill("keydown h on"), 3]);
  });
  test("a pointer that comes to something which goes away for it rests where that was", async (t) => {
    const { mock } = t.mock.method(console, "log", () => {});
    await page.evaluate(() => document.querySelector("button")!.addEventListener("pointermove", ({ target }) => setTimeout(() => (target as Element).remove())));
    // It goes while the button is still asked for, and again after that.
    const asks = page.getByRole("button").hover();
    await page.waitForFunction(() => !document.querySelector("button"));
    await page.waitForTimeout(500);
    await ownMouse(page).move(700, 100);
    await asks;
    await hearsKeys();
    await ownMouse(page).move(600, 100);
    await page.keyboard.press("h");
    assert.deepEqual([(await app("pointermove")).at(-1), (await app("keydown")).length, mock.callCount()], ["pointermove 400,230", 1, 1]);
  });
  test("a key after words that could not be typed is held", async (t) => {
    const { mock } = t.mock.method(console, "log", () => {});
    await page.getByRole("button").hover();
    await hearsKeys();
    await assert.rejects(page.locator("#none").pressSequentially("words", { timeout: 50 }));
    await ownMouse(page).move(700, 230);
    await page.keyboard.press("h");
    assert.deepEqual([await app("keydown"), mock.callCount()], [["keydown h on"], 1]);
  });
  test("two presses in a row are two, and a press that is held is held", async (t) => {
    const { mock } = t.mock.method(console, "log", () => {});
    await page.evaluate(() => addEventListener("dblclick", () => (window as unknown as { app: string[] }).app.push("twice")));
    await page.mouse.dblclick(400, 230);
    assert.deepEqual([(await app("pointerdown")).length, await app("twice"), await isOn()], [2, ["twice"], false]);
    const begun = Date.now();
    await page.mouse.click(400, 230, { delay: 300 });
    assert.ok(Date.now() - begun >= 300);
    assert.deepEqual([await isOn(), mock.callCount()], [true, 0]);
  });
});
