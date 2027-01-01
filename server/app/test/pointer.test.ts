// What the mouse of `pointer.ts` has to hold, on a page of its own, so that what an app is told can be counted. No desktop is touched.

import assert from "node:assert/strict";
import { after, afterEach, before, beforeEach, describe, test, type TestContext } from "node:test";
import type { Browser, BrowserContext, Page } from "playwright-core";
import { BROWSERS, KINDS, newContext, stopsTheClock, until } from "./browser.ts";
import { canStray as canStrayIn, ownMouse, patience } from "./pointer.ts";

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
  const canStray = canStrayIn(name);
  const isBy = ([x, y]: readonly number[], [x2, y2]: readonly number[]) => Math.hypot(x! - x2!, y! - y2!) < 2;
  /**
   * Moves the pointer aside as a change of desktop does. A real one in that very moment can keep the page from hearing of it, and then it is moved again. Of a place
   * outside the page nobody can ask that there: the page is told that the pointer went, and not where to. Firefox can tell it after the step.
   */
  const straysTo = async (x: number, y: number) => {
    const { move } = ownMouse(page);
    const told = () => page.evaluate(() => (window as unknown as { pointerHeard?: { last?: number[] } }).pointerHeard?.last);
    let last = await told();
    if (x >= 1000) {
      const was = last;
      await move(x, y);
      if (!canStray && was) await until(async () => !isBy((await told())!, was), "the page hears that the pointer went");
      return;
    }
    for (const until = Date.now() + patience.is; Date.now() < until; await move(x, y - 6)) {
      await move(x, y);
      if (!canStray) return;
      last = await told();
      if (last && isBy(last, [x, y])) return;
    }
    assert.fail(`the page never heard that the pointer went to ${x},${y}, and was told of ${last ?? "none"} last`);
  };
  /**
   * The place that the app was told of last, and so where the pointer rests. It is the button's but where the Mac moved the pointer before it was at rest. Of a
   * place outside the page the app hears as the pointer leaves, and by no move.
   */
  const restsAt = async (): Promise<string> => {
    const at = await page.evaluate(() => (window as unknown as { pointerHeard: { app: number[] } }).pointerHeard.app.join(","));
    if (!canStray) assert.deepEqual([at, (await app("pointermove")).at(-1)], ["400,230", "pointermove 400,230"]);
    return at;
  };
  /**
   * Hears what the mouse says, and holds how often it says that the pointer was moved. Where the Mac can move it too (work item 776), what names a place to which
   * the test itself sent the pointer is the test's, and there are no more of those than there should be. Anything else can be the Mac's, and each of them can stand
   * in place of one that the test would have made.
   */
  const hearsWhatIsSaid = (t: TestContext) => {
    const { mock } = t.mock.method(console, "log", () => {});
    const own = ownMouse(page);
    const { move } = own;
    // Where the button is, to which the locators go.
    const sent = [[400, 230]];
    own.move = (x, y, options) => (sent.push([x, y]), move(x, y, options));
    const heard = () => {
      const all = mock.calls.map(({ arguments: [said] }) => String(said));
      return [all, all.filter((said) => {
        const [to, told] = [...said.matchAll(/(?:sent to|told of) (-?[\d.]+), (-?[\d.]+)/g)].map(([, x, y]) => [Number(x), Number(y)]).slice(-2);
        return !said.endsWith("told of none") && [...sent, ...(told ? [to!] : [])].some((at) => isBy(at, (told ?? to)!));
      })] as const;
    };
    const times = (times: number) => {
      const [all, mine] = heard();
      assert.ok(canStray ? mine.length <= times && times <= all.length : all.length === times, `said ${all.length} times and not ${times}: ${all.join("; ")}`);
    };
    return Object.assign(times, { ofTheMac: () => { const [all, mine] = heard(); return canStray && all.length > mine.length; } });
  };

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
    const said = hearsWhatIsSaid(t);
    await page.mouse.move(100, 100);
    once("move", (own) => own.move(300, 200, { steps: 4 }));
    await page.mouse.move(500, 300, { steps: 8 });
    assert.equal((await app("pointermove")).at(-1), "pointermove 500,300");
    said(1);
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
      const said = hearsWhatIsSaid(t);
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
      said(1);
    });
  // As it was on 2026-12-30, twice in one run: the window slid aside for longer than a step has, and every place that the page was told of was further off.
  for (const [what, does, comes] of [
    ["move", () => page.mouse.move(400, 230), "pointermove 400,230"],
    ["click", () => page.mouse.click(400, 230), "pointerup 400,230"],
    ["key", () => page.keyboard.press("k"), "keydown k"],
  ] as const)
    test(`a ${what} during a change of desktop that takes longer than a step has comes once it is over`, async (t) => {
      const said = hearsWhatIsSaid(t);
      await page.evaluate(() => addEventListener("keydown", ({ key }) => (window as unknown as { app: string[] }).app.push(`keydown ${key}`)));
      await page.mouse.move(what === "key" ? 400 : 100, 230);
      const was = { ...patience };
      t.after(() => void Object.assign(patience, was));
      patience.is = 600;
      const own = ownMouse(page);
      const { move, down, up } = own;
      const begun = Date.now();
      const aside = () => (Date.now() - begun < 2500 ? 9 + (Date.now() - begun) / 6 : 0);
      let is = [100, 230] as [number, number];
      own.move = (x, y, options) => ((is = [x, y]), move(x + aside(), y, options));
      own.down = async (options) => (aside() && (await move(is[0] + aside(), is[1])), down(options));
      own.up = async (options) => (aside() && (await move(is[0] + aside(), is[1])), up(options));
      if (what === "key") await move(409, 230);
      await does();
      assert.ok(Date.now() - begun >= 2500, "it was waited for");
      assert.equal((await app(comes)).length, 1);
      assert.deepEqual((await app("pointermove")).at(-1), "pointermove 400,230");
      // Before a key, that the pointer was moved is said once, and that it is not back yet once more.
      said(what === "key" ? 2 : 1);
    });
  test("a pointer that never comes back ends the step all the same", async (t) => {
    t.mock.method(console, "log", () => {});
    await page.mouse.move(100, 230);
    const was = { ...patience };
    t.after(() => void Object.assign(patience, was));
    Object.assign(patience, { is: 300, most: 1500 });
    const own = ownMouse(page);
    const { move } = own;
    own.move = (x, y, options) => move(x + 300, y, options);
    const begun = Date.now();
    await assert.rejects(page.mouse.move(400, 230), /the Mac moved the pointer: sent to 400, 230, and the page was told of 700, 230/);
    assert.ok(Date.now() - begun >= 1500, "as long as it was moved, and no longer than anything may hang");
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
    const said = hearsWhatIsSaid(t);
    await page.mouse.move(100, 100);
    await page.mouse.down();
    await page.mouse.move(400, 230, { steps: 4 });
    once("up", async (own) => (await own.move(700, 230), await own.up()));
    await page.mouse.up();
    assert.deepEqual([await app("pointerdown"), await app("pointerup"), await isOn()], [["pointerdown 100,100"], ["pointerup 400,230"], false]);
    said(1);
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
    const said = hearsWhatIsSaid(t);
    await page.evaluate(() => document.body.insertAdjacentHTML("beforeend", '<p style="position:absolute;margin:0;left:100px;top:600px;font-size:20px;white-space:nowrap">A row that says something, and says it at some length</p>'));
    const selected = () => page.evaluate(() => getSelection()!.toString());
    const selects = async (strays: boolean) => {
      await page.mouse.move(102, 610);
      await page.mouse.down();
      if (strays) for (const x of [540, 970, 1400]) await ownMouse(page).move(x, 610);
      await page.mouse.move(250, 610, { steps: 4 });
      await page.mouse.up();
      return selected();
    };
    // A press that is made again selects anew, and the browser selects what the pointer goes over meanwhile: with the Mac's hand in it
    // there is nothing to hold here.
    const isSpoiled = () => said.ofTheMac() && (t.skip("the Mac moved the pointer while text was selected"), true);
    const honest = await selects(false);
    if (isSpoiled()) return;
    assert.match(honest, /^A row/);
    await page.mouse.click(600, 300);
    const none = await selected();
    if (isSpoiled()) return;
    assert.equal(none, "");
    const then = await selects(true);
    if (isSpoiled()) return;
    assert.equal(then, honest);
  });
  test("a step whose page has gone is not made again on the next one, and does not hang", { timeout: 20_000 }, async (t) => {
    t.mock.method(console, "log", () => {});
    await page.mouse.move(400, 230);
    let nth = 0;
    let goes: Promise<unknown> | undefined;
    const own = ownMouse(page);
    own.down = async () => {
      nth++;
      // As Firefox has it, whose move never comes back when another page comes meanwhile. A real one would leave its whole browser without a mouse.
      own.move = () => ((goes ??= page.goto("http://bare.test/second")), new Promise<void>(() => {}));
    };
    const over = await Promise.race([page.mouse.down().then(() => "over"), new Promise((then) => setTimeout(then, 5000, "hangs"))]);
    await goes;
    assert.deepEqual([over, nth, new URL(page.url()).pathname], ["over", 1, "/second"]);
  });
  test("a step that is lost while the page's clock stands is made again, and nothing hangs", { timeout: 20_000 }, async (t) => {
    t.mock.method(console, "log", () => {});
    await stopsTheClock(page);
    once("move", async () => {});
    const over = await Promise.race([page.mouse.move(400, 230).then(() => "arrived"), new Promise((then) => setTimeout(then, 8000, "hangs"))]);
    assert.equal(over, "arrived");
  });
  test("a move on the page that a locator's press went to is an honest one", async (t) => {
    const said = hearsWhatIsSaid(t);
    await page.mouse.move(5, 5);
    await page.getByRole("link").click();
    await page.waitForURL("**/second");
    await page.mouse.move(700, 100, { steps: 8 });
    assert.equal((await app("pointermove")).at(-1), "pointermove 700,100");
    said(0);
  });
  test("a pointer that is moved while it rests comes back before the press, and that is said", async (t) => {
    const said = hearsWhatIsSaid(t);
    await page.mouse.move(400, 230);
    await straysTo(700, 230);
    await page.mouse.down();
    await page.mouse.up();
    assert.deepEqual([await app("pointerdown"), await isOn()], [["pointerdown 400,230"], true]);
    said(1);
  });
  test("a press after a locator's own step is where that was, and nothing is said", async (t) => {
    const said = hearsWhatIsSaid(t);
    await page.mouse.move(5, 5);
    await page.getByRole("button").hover();
    const at = await restsAt();
    await page.mouse.down();
    await page.mouse.up();
    assert.deepEqual([await app("pointerdown"), await isOn()], [[`pointerdown ${at}`], true]);
    said(0);
  });
  /** What the app hears of keys, and of a press whether the pointer is on the button then. A letting go is held against no pointer. */
  const hearsKeys = () => page.evaluate(() => {
    for (const kind of ["keydown", "keyup"]) addEventListener(kind, (event) => {
      const { key, repeat } = event as KeyboardEvent;
      (window as unknown as { app: string[] }).app.push(`${kind} ${key}${repeat ? " again" : ""}${kind === "keyup" ? "" : document.querySelector("button")?.matches(":hover") ? " on" : " off"}`);
    }, true);
  });
  const ways = [["the mouse", () => page.mouse.move(400, 230)], ["a locator's hover", () => page.getByRole("button").hover()], ["a locator's press", () => page.getByRole("button").click()]] as const;
  for (const [what, goes] of ways)
    for (const aside of [300, 1791])
      test(`a key comes with the pointer where ${what} left it, though it was moved ${aside} points aside, and the app hears of nothing else`, async (t) => {
        const said = hearsWhatIsSaid(t);
        await goes();
        await hearsKeys();
        const [moves, rests] = [(await app("pointer")).length, await restsAt()];
        await straysTo(400 + aside, 230);
        await page.keyboard.press("h");
        assert.deepEqual(await app("key"), ["keydown h on", "keyup h"]);
        said(1);
        // Of the way back neither, unless it was told of another place before the pointer was at rest, as the Mac can have it.
        assert.deepEqual((await app("pointer")).slice(moves).filter((one) => !(rests !== "400,230" && one.endsWith(" 400,230"))), []);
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
      await straysTo(700, 230);
      await page.keyboard.down("h");
    }
    await page.keyboard.up("h");
    assert.deepEqual(await app("key"), ["keydown h on", "keydown h again on", "keydown h again on", "keyup h"]);
  });
  test("a locator's own key is held as well, and words that are typed are not", async (t) => {
    t.mock.method(console, "log", () => {});
    await page.getByRole("button").hover();
    await hearsKeys();
    await straysTo(700, 230);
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
    const said = hearsWhatIsSaid(t);
    await hearsKeys();
    await page.keyboard.press("h");
    await page.getByRole("link").click();
    await page.waitForURL("**/second");
    await hearsKeys();
    await page.keyboard.press("j");
    assert.deepEqual(await app("keydown"), ["keydown j off"]);
    said(0);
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
    const said = hearsWhatIsSaid(t);
    for (const goes of [() => page.getByRole("button").hover(), () => page.getByRole("button").click()]) {
      await goes();
      await page.reload();
      await hearsKeys();
      await straysTo(700, 230);
      await page.keyboard.press("h");
      assert.deepEqual([await app("keydown"), (await app("pointermove")).filter((one) => !one.endsWith(" 400,230"))], [["keydown h on"], []]);
    }
    said(2);
  });
  /** Has the app write down what the pointer comes to and leaves, of the button alone. */
  const hearsWhatItLeaves = () => page.evaluate(() => { for (const kind of ["pointerenter", "pointerleave"]) document.querySelector("button")!.addEventListener(kind, () => (window as unknown as { app: string[] }).app.push(kind)); });
  test("what the pointer rested on hears that it left, wherever the pointer went before the next step", async (t) => {
    const said = hearsWhatIsSaid(t);
    const goes = [() => page.mouse.move(700, 100), () => page.getByRole("link").hover(), () => page.getByRole("link").click({ trial: true }), () => page.mouse.move(700, 230)];
    for (const go of goes) {
      await page.reload();
      await hearsWhatItLeaves();
      await page.getByRole("button").hover();
      // Until the hover has ended the app hears of every place, also of one that the Mac moves the pointer to.
      const heard = async () => (await app("pointer")).filter((one) => /^pointer(enter|leave)$/.test(one));
      const before = await heard();
      assert.deepEqual(canStray ? before.slice(-1) : before, ["pointerenter"]);
      await straysTo(700, 230);
      assert.deepEqual(await heard(), before);
      await go();
      assert.deepEqual(await heard(), [...before, "pointerleave"], `${go}`);
    }
    said(goes.length);
  });
  for (const x of [700, 2191]) test(`a pointer that goes to ${x} before a locator's step has ended is brought back, and the app hears of both ways`, async (t) => {
    const said = hearsWhatIsSaid(t);
    await hearsKeys();
    await hearsWhatItLeaves();
    // The step's own end asks the page where the press was let go: the pointer has gone by then.
    const asks = page.evaluate.bind(page);
    await page.evaluate(() => addEventListener("pointerup", () => ((window as unknown as { isUp: boolean }).isUp = true)));
    page.evaluate = (async (...args: Parameters<typeof asks>) => {
      if (await asks(() => (window as unknown as { isUp?: boolean }).isUp)) {
        page.evaluate = asks;
        await straysTo(x, 230);
      }
      return asks(...args);
    }) as typeof asks;
    await page.getByRole("button").click();
    assert.equal(page.evaluate, asks);
    await page.keyboard.press("h");
    assert.deepEqual([await app("keydown"), (await app("pointermove")).at(-1)], [["keydown h on"], "pointermove 400,230"]);
    said(1);
    const both = (await app("pointer")).filter((one) => /^pointer(enter|leave)$/.test(one));
    // The Mac can have it leave and come back once more, before the button is pressed.
    assert.deepEqual(canStray ? both.slice(-3) : both, ["pointerenter", "pointerleave", "pointerenter"]);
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
    const said = hearsWhatIsSaid(t);
    await page.evaluate(() => document.querySelector("a")!.style.setProperty("top", "220px"));
    await page.getByRole("button").evaluate((button) => button.remove());
    await page.getByRole("link").click();
    await page.waitForURL("**/second");
    await hearsKeys();
    await straysTo(700, 230);
    await page.keyboard.press("h");
    assert.deepEqual(await app("keydown"), ["keydown h on"]);
    said(1);
  });
  test("and also when the pointer goes before the press has ended", async (t) => {
    const said = hearsWhatIsSaid(t);
    await page.evaluate(() => document.querySelector("a")!.style.setProperty("top", "220px"));
    await page.getByRole("button").evaluate((button) => button.remove());
    // The step's own end asks the page that came: the pointer has gone by then.
    const asks = page.evaluate.bind(page);
    page.evaluate = (async (...args: Parameters<typeof asks>) => {
      if ((await asks(() => location.pathname)) === "/second") {
        page.evaluate = asks;
        await straysTo(700, 230);
      }
      return asks(...args);
    }) as typeof asks;
    await page.getByRole("link").click();
    await page.waitForURL("**/second");
    assert.equal(page.evaluate, asks);
    await hearsKeys();
    await page.keyboard.press("h");
    assert.deepEqual([await app("keydown"), (await app("pointermove")).filter((one) => one.endsWith(" 700,230"))], [["keydown h on"], []]);
    said(1);
  });
  test("a locator's step that presses nothing leaves the pointer where it is", async (t) => {
    const said = hearsWhatIsSaid(t);
    await page.evaluate(() => document.body.insertAdjacentHTML("beforeend", '<input type="checkbox" checked>'));
    await hearsKeys();
    const steps = [() => page.getByRole("checkbox").check(), () => page.getByRole("button").click({ trial: true }), () => assert.rejects(page.locator("#none").click({ timeout: 50 }))];
    for (const step of steps) {
      await page.getByRole("button").hover();
      await step();
      await straysTo(700, 230);
      await page.keyboard.press("h");
    }
    assert.deepEqual(await app("keydown"), Array(3).fill("keydown h on"));
    said(3);
  });
  test("a pointer that comes to something which goes away for it rests where that was", async (t) => {
    const said = hearsWhatIsSaid(t);
    // Once the hover is over, and before it is asked whether the pointer is there: one that the Mac kept from the button is made again.
    await page.evaluate(() => document.querySelector("button")!.addEventListener("pointermove", () => ((window as unknown as { isMet: boolean }).isMet = true)));
    const evaluates = page.evaluate.bind(page);
    page.evaluate = (async (...args: Parameters<typeof evaluates>) => {
      if (await evaluates(() => (window as unknown as { isMet?: boolean }).isMet)) {
        page.evaluate = evaluates;
        await evaluates(() => document.querySelector("button")!.remove());
      }
      return evaluates(...args);
    }) as typeof evaluates;
    // It goes while the button is still asked for, and again after that.
    const asks = page.getByRole("button").hover();
    await page.waitForFunction(() => !document.querySelector("button"));
    await page.waitForTimeout(500);
    const rests = await restsAt();
    await straysTo(700, 100);
    await asks;
    await hearsKeys();
    await straysTo(600, 100);
    await page.keyboard.press("h");
    assert.deepEqual([await restsAt(), (await app("keydown")).length], [rests, 1]);
    // One that the Mac moved out of the page before it was at rest cannot be brought back there, and nothing is said.
    const [x, y] = rests.split(",").map(Number);
    said(x! >= 0 && x! < 1000 && y! >= 0 && y! < 800 ? 1 : 0);
  });
  test("a key after words that could not be typed is held", async (t) => {
    const said = hearsWhatIsSaid(t);
    await page.getByRole("button").hover();
    await hearsKeys();
    await assert.rejects(page.locator("#none").pressSequentially("words", { timeout: 50 }));
    await straysTo(700, 230);
    await page.keyboard.press("h");
    assert.deepEqual(await app("keydown"), ["keydown h on"]);
    said(1);
  });
  test("two presses in a row are two, and a press that is held is held", async (t) => {
    const said = hearsWhatIsSaid(t);
    await page.evaluate(() => addEventListener("dblclick", () => (window as unknown as { app: string[] }).app.push("twice")));
    await page.mouse.dblclick(400, 230);
    assert.deepEqual([(await app("pointerdown")).length, await app("twice"), await isOn()], [2, ["twice"], false]);
    const begun = Date.now();
    await page.mouse.click(400, 230, { delay: 300 });
    assert.ok(Date.now() - begun >= 300);
    assert.equal(await isOn(), true);
    said(0);
  });
});
