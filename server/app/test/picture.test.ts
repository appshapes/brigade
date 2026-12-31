// A team's own picture: who sets it, what is turned down, and where it stands.

import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Locator, Page } from "playwright-core";
import { TEAMS } from "../standin/server.ts";
import { BROWSERS, dialog, KINDS, Session, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";

/** A picture as a file that somebody chooses, drawn in the page: `draw` gets the canvas. */
async function drawn(page: Page, width: number, height: number, draw: string, type = "image/png"): Promise<{ name: string; mimeType: string; buffer: Buffer }> {
  const url = await page.evaluate(([width, height, draw, type]) => {
    const canvas = Object.assign(document.createElement("canvas"), { width, height });
    const on = canvas.getContext("2d", { willReadFrequently: true })!;
    const [colour, x, y, w, h] = draw.split(" ");
    if (colour === "noise") {
      const all = on.createImageData(width, height);
      let seed = 7;
      for (let at = 0; at < all.data.length; at++) all.data[at] = at % 4 === 3 ? 255 : (seed = (seed * 16807) % 2147483647) % 256;
      on.putImageData(all, 0, 0);
    } else if (colour) {
      on.fillStyle = colour;
      on.fillRect(Number(x ?? 0), Number(y ?? 0), Number(w ?? width), Number(h ?? height));
    }
    return canvas.toDataURL(type);
  }, [width, height, draw, type] as const);
  return { name: type === "image/png" ? "logo.png" : "logo.jpg", mimeType: type, buffer: Buffer.from(url.slice(url.indexOf(",") + 1), "base64") };
}
/** One of a colour whose corners are round, as many a logo is kept, with so many clear pixels round it. */
const rounded = async (page: Page, width: number, height: number, clear = 0) => {
  const url = await page.evaluate(([width, height, clear]) => {
    const canvas = Object.assign(document.createElement("canvas"), { width, height });
    const on = canvas.getContext("2d")!;
    on.fillStyle = "#0f766e";
    on.roundRect(clear, clear, width - 2 * clear, height - 2 * clear, 20);
    on.fill();
    return canvas.toDataURL();
  }, [width, height, clear] as const);
  return { name: "logo.png", mimeType: "image/png", buffer: Buffer.from(url.slice(url.indexOf(",") + 1), "base64") };
};
/** Holds the next answer to this request until it is let go. */
const holds = async (page: Page, request: string) => {
  let letGo = () => {};
  const goes = new Promise<void>((then) => (letGo = then));
  let isHeld = false;
  // With `times` Playwright lets go of every held request as soon as the last such route has had its own.
  const asked = new Promise<void>((then) => void page.route(`**/app/api/${request}`, async (route) => {
    if (isHeld) return route.continue();
    isHeld = true;
    const response = await route.fetch();
    then();
    await goes;
    await route.fulfill({ response });
  }));
  return { asked, letGo };
};
/** The colours of a picture at its corner and in its middle, as the page draws it. */
const colours = (picture: Locator): Promise<string[]> =>
  picture.locator("img").evaluate(async (img: HTMLImageElement) => {
    // One that another takes the place of meanwhile is refused, and that other one is waited for.
    for (let src = ""; src !== img.src; ) {
      src = img.src;
      await img.decode().catch((error) => {
        if (img.src === src) throw error;
      });
    }
    const canvas = Object.assign(document.createElement("canvas"), { width: img.naturalWidth, height: img.naturalHeight });
    const on = canvas.getContext("2d", { willReadFrequently: true })!;
    on.drawImage(img, 0, 0);
    return [[1, 1], [64, 64]].map(([x, y]) => [...on.getImageData(x!, y!, 1, 1).data.slice(0, 3)].join(" "));
  });
const head = (page: Page) => page.getByRole("button", { name: /^Team: / });
const its = (page: Page) => page.locator("section", { has: page.getByRole("heading", { name: "The team’s picture" }) });
const file = (page: Page) => page.getByLabel("The team’s picture", { exact: true }).and(page.locator("input"));

for (const name of BROWSERS) describe(`the team's own picture, in ${name}`, () => {
  let browser: Browser;
  before(async () => void (browser = await KINDS[name].launch()));
  after(() => browser.close());
  const start = () => Session.start({ browser });

  test("the owner chooses one, sees how it will stand, uses it, replaces it and takes it away", async () => {
    const on = await start();
    try {
      const page = await on.open("people", TEAMS.large);
      await its(page).getByText("No picture").waitFor();
      assert.equal(await head(page).locator(".our-mark").count(), 1);
      const [chooser] = await Promise.all([page.waitForEvent("filechooser"), its(page).getByRole("button", { name: "Choose a picture…" }).click()]);
      await chooser.setFiles(await drawn(page, 400, 400, "#0f766e"));
      await dialog(page).getByRole("heading", { name: "This is how it will stand" }).waitFor();
      assert.equal(await dialog(page).locator(".team-picture img").count(), 2);
      const grounds = await dialog(page).locator(".as-it-stands > span").evaluateAll((all) => all.map((one) => getComputedStyle(one).backgroundColor));
      assert.equal(new Set(grounds).size, 2, "in light and in dark");
      // A line of the app's holds the edge of one that is as light as the page.
      assert.match(await dialog(page).locator(".team-picture").first().evaluate((one) => getComputedStyle(one, "::after").boxShadow), /1px inset/);
      assert.equal(on.server.switches.pictures.size, 0, "nothing has changed for anybody yet");
      await page.keyboard.press("Enter");
      await dialog(page).waitFor({ state: "detached" });
      assert.deepEqual(await colours(head(page).locator(".team-picture")), ["15 118 110", "15 118 110"]);
      assert.equal(await head(page).locator(".our-mark").count(), 0);
      assert.equal(await its(page).locator(".team-picture.large").count(), 1);

      await file(page).setInputFiles(await drawn(page, 300, 300, "#991b1b", "image/jpeg"));
      await dialog(page).getByRole("button", { name: "Use this picture" }).click();
      await until(async () => (await colours(head(page).locator(".team-picture")))[0]!.startsWith("153 "), "the other one");
      // Loaded again, it is there with the name, and Brigade's mark was not there before it.
      await page.addInitScript(() => {
        const seen = ((window as unknown as { seen: string[] }).seen = [] as string[]);
        new MutationObserver(() => {
          const is = document.querySelector(".its-head .team > :first-child")?.className;
          if (is && seen.at(-1) !== is) seen.push(is);
        }).observe(document, { childList: true, subtree: true });
      });
      await page.reload();
      await head(page).locator(".team-picture img").waitFor();
      assert.deepEqual(await page.evaluate(() => (window as unknown as { seen: string[] }).seen), ["team-picture"]);
      await its(page).getByRole("button", { name: "Take it away" }).click();
      await head(page).locator(".our-mark").waitFor();
      await its(page).getByText("No picture").waitFor();
      assert.equal(on.server.switches.pictures.size, 0);
    } finally {
      await on.end();
    }
  });

  test("what does not fit is turned down with the reason, and nothing is sent", async () => {
    const on = await start();
    try {
      const page = await on.open("people", TEAMS.large);
      await its(page).waitFor();
      const plain = (name: string, mimeType: string, text: string) => ({ name, mimeType, buffer: Buffer.from(text) });
      const svg = '<svg xmlns="http://www.w3.org/2000/svg" width="200" height="200"><rect width="200" height="200"/></svg>';
      for (const [chosen, said] of [
        [await drawn(page, 400, 200, "#0f766e"), /too wide: .* Choose the sign alone, without the words\./],
        [await drawn(page, 200, 400, "#0f766e"), /too high: /],
        // As large as it seems, with nothing round it.
        [await drawn(page, 400, 400, "#0f766e 10 10 300 100"), /too wide: /],
        [await drawn(page, 63, 63, "#0f766e"), /is 63 pixels large\. It has to have at least 64/],
        [await drawn(page, 3000, 3000, "#0f766e 100 100 60 60"), /pixels large\. It has to have at least 64/],
        [await drawn(page, 200, 200, ""), /nothing to see/],
        [plain("logo.svg", "image/svg+xml", svg), /Choose a PNG or a JPEG\./],
        [plain("logo.gif", "image/gif", "GIF89a"), /Choose a PNG or a JPEG\./],
        // What it is, and not what it is called.
        [plain("logo.png", "image/png", svg), /Choose a PNG or a JPEG\./],
        [{ name: "logo.png", mimeType: "image/png", buffer: Buffer.from("R0lGODdhAQABAIAAAA92bgAAACwAAAAAAQABAAACAkQBADs=", "base64") }, /Choose a PNG or a JPEG\./],
        [{ name: "logo.png", mimeType: "image/png", buffer: (await drawn(page, 200, 200, "#0f766e")).buffer.subarray(0, 20) }, /could not be read as a picture/],
      ] as const) {
        await file(page).setInputFiles(chosen);
        await dialog(page).getByRole("heading", { name: "This picture does not fit" }).waitFor();
        assert.match(await dialog(page).getByRole("alert").first().innerText(), said);
        await dialog(page).getByRole("button", { name: "Leave it" }).click();
        await dialog(page).waitFor({ state: "detached" });
      }
      // The largest shape that is let in, and the smallest.
      for (const [width, height] of [[300, 200], [64, 64]] as const) {
        await file(page).setInputFiles(await drawn(page, width, height, "#0f766e"));
        await dialog(page).getByRole("button", { name: "Use this picture" }).waitFor();
        await page.keyboard.press("Escape");
        await dialog(page).waitFor({ state: "detached" });
      }
      assert.equal(on.server.asked.get("picture") ?? 0, 0);
    } finally {
      await on.end();
    }
  });

  test("a clear one gets a ground, and one full of detail goes as a small JPEG", async () => {
    const on = await start();
    try {
      const page = await on.open("people", TEAMS.large);
      await its(page).waitFor();
      const shown = dialog(page).locator(".team-picture").first();
      for (const [draw, ground] of [["#ffffff 50 50 100 100", "19 49 92"], ["#17202e 50 50 100 100", "255 255 255"]] as const) {
        await file(page).setInputFiles(await drawn(page, 200, 200, draw));
        await shown.waitFor();
        assert.equal((await colours(shown))[0], ground);
        await page.keyboard.press("Escape");
        await dialog(page).waitFor({ state: "detached" });
      }
      // Rounded corners are no clear ground: what is missing of the square has the colour of its edge.
      // Nor is an outermost row that is half clear: one drawn half a pixel off, and one that is made smaller with a thin clear rim.
      for (const [width, height, clear] of [[300, 200, 0], [300, 200, 0.5], [1500, 1000, 1]] as const) {
        await file(page).setInputFiles(await rounded(page, width, height, clear));
        await shown.waitFor();
        assert.deepEqual(await colours(shown), ["15 118 110", "15 118 110"], `${width} by ${height}, ${clear} clear`);
        await page.keyboard.press("Escape");
        await dialog(page).waitFor({ state: "detached" });
      }
      await file(page).setInputFiles(await drawn(page, 128, 128, "noise"));
      await dialog(page).getByRole("button", { name: "Use this picture" }).click();
      await dialog(page).waitFor({ state: "detached" });
      const sent = Buffer.from(on.server.switches.pictures.get(TEAMS.large)!, "base64");
      assert.deepEqual([...sent.subarray(0, 2)], [0xff, 0xd8]);
      assert.ok(sent.length <= 32 << 10, `${sent.length} bytes`);
    } finally {
      await on.end();
    }
  });

  test("a refusal stands in the dialog with the picture still chosen, and on the page when it was to be taken away", async () => {
    const on = await start();
    try {
      const page = await on.open("people", TEAMS.large);
      await its(page).waitFor();
      const refusal = { code: "unauthorized" as const, message: "Only an owner of the team can do that.", retryable: false };
      on.server.switches.failing.set("picture", refusal);
      await file(page).setInputFiles(await drawn(page, 200, 200, "#0f766e"));
      const has = (button: Locator, why: string) => until(() => button.evaluate((one) => one === document.activeElement), why);
      const uses = dialog(page).getByRole("button", { name: "Use this picture" });
      await has(uses, "the focus on what uses it");
      await page.keyboard.press("Enter");
      await dialog(page).getByText(refusal.message).waitFor();
      await has(uses, "the focus where it was");
      on.server.switches.failing.delete("picture");
      await page.keyboard.press("Enter");
      await dialog(page).waitFor({ state: "detached" });
      await head(page).locator(".team-picture").waitFor();
      on.server.switches.failing.set("picture", refusal);
      const takes = its(page).getByRole("button", { name: "Take it away" });
      await takes.focus();
      await page.keyboard.press("Enter");
      await its(page).getByText(refusal.message).waitFor();
      assert.equal(await head(page).locator(".team-picture").count(), 1);
      await has(takes, "the focus where it was, on the page");
      on.server.switches.failing.delete("picture");
      await page.keyboard.press("Enter");
      await its(page).getByText("No picture").waitFor();
      await has(its(page).getByRole("button", { name: "Choose a picture…" }), "the focus on what stands there now");
    } finally {
      await on.end();
    }
  });

  test("while one is on its way no other is chosen, and an answer from before it changes nothing", async () => {
    const on = await start();
    try {
      const page = await on.open("people", TEAMS.large);
      await its(page).waitFor();
      const me = await holds(page, "me");
      await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange")));
      await me.asked;
      const sent = await holds(page, "picture");
      await file(page).setInputFiles(await drawn(page, 200, 200, "#0f766e"));
      await dialog(page).getByRole("button", { name: "Use this picture" }).click();
      await sent.asked;
      let choosers = 0;
      page.on("filechooser", () => choosers++);
      const another = dialog(page).getByRole("button", { name: "Choose another…" });
      assert.equal(await another.getAttribute("aria-disabled"), "true");
      const looks = () => another.evaluate((one) => getComputedStyle(one).color);
      const [whileSending, url] = [await looks(), await dialog(page).locator("img").first().getAttribute("src")];
      await another.focus();
      await page.keyboard.press("Enter");
      // One that was chosen before, and whose file took its time, stands there when the answer comes: it stays.
      await file(page).setInputFiles(await drawn(page, 200, 200, "#991b1b"));
      await until(async () => (await dialog(page).locator("img").first().getAttribute("src")) !== url, "the other one is shown");
      sent.letGo();
      await until(async () => (await another.getAttribute("aria-disabled")) === "false", "the answer has come");
      assert.notEqual(whileSending, await looks(), "it is seen that a press does nothing meanwhile");
      assert.match((await colours(dialog(page).locator(".team-picture").first()))[0]!, /^153 /);
      await page.keyboard.press("Escape");
      await dialog(page).waitFor({ state: "detached" });
      await head(page).locator(".team-picture").waitFor();
      assert.equal(choosers, 0);
      const answered = page.waitForResponse("**/app/api/me");
      me.letGo();
      await (await answered).finished();
      await page.evaluate(() => new Promise((then) => setTimeout(then, 100)));
      assert.equal(await head(page).locator(".team-picture").count(), 1);
    } finally {
      await on.end();
    }
  });

  test("the mark stands for a picture that does not come", async () => {
    const on = await start();
    try {
      const page = await on.open();
      on.server.switches.pictures.set(TEAMS.ours, (await drawn(page, 128, 128, "#0f766e")).buffer.toString("base64"));
      // The page asks first for the picture of the team that was open last, which this person is not in any more, and then for that of the one that opens.
      await page.evaluate(() => localStorage.setItem("brigade-team", "0f0f0f0f-0f0f-4f0f-8f0f-0f0f0f0f0f0f"));
      let asked = 0;
      await page.route("**/app/api/me", (route) => (++asked === 2 ? route.abort() : route.continue()));
      await page.goto(`${on.server.address}/app/`);
      await head(page).locator(".our-mark").waitFor();
      assert.equal(asked, 2);
      await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange")));
      await head(page).locator(".team-picture img").waitFor();
    } finally {
      await on.end();
    }
  });

  test("everybody in the team sees it, and nobody but the owner has anything to set it with", async () => {
    const on = await start();
    try {
      const setup = await on.open("people");
      const one = (await drawn(setup, 128, 128, "#0f766e")).buffer.toString("base64");
      const other = (await drawn(setup, 128, 128, "#991b1b")).buffer.toString("base64");
      const { pictures } = on.server.switches;
      pictures.set(TEAMS.ours, one).set(TEAMS.large, other);
      const page = await on.open("people");
      await head(page).locator(".team-picture").waitFor();
      await page.getByRole("heading", { name: "In the team" }).waitFor();
      assert.equal(await its(page).count(), 0);
      // The mark stands beside the version now.
      await page.getByRole("button", { name: /^Your account/ }).click();
      assert.equal(await dialog(page).locator(".runs .our-mark").count(), 1);
      await page.keyboard.press("Escape");
      // Each team has its own in the list, and one that has none its letters, in a square.
      pictures.delete(TEAMS.large);
      await head(page).click();
      const row = (team: string) => dialog(page).getByRole("option", { name: new RegExp(`^${team}`) });
      assert.deepEqual(await colours(row("harbour").locator(".team-picture")), ["15 118 110", "15 118 110"]);
      assert.deepEqual(await colours(row("lantern").locator(".team-picture")), ["153 27 27", "153 27 27"]);
      await page.keyboard.press("Escape");
      // Whoever comes back to the tab has what is so now.
      await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange")));
      await head(page).click();
      await row("lantern").locator(".letters").waitFor();
      assert.equal(await row("lantern").locator(".team-picture").innerText(), "LA");
      assert.equal(await dialog(page).locator(".face").count(), 0);
    } finally {
      await on.end();
    }
  });

  test("the browser's tab has the picture of the team that is open, and Brigade's mark without one", async () => {
    const on = await start();
    try {
      const page = await on.open("people", TEAMS.large);
      await its(page).waitFor();
      const icons = () => page.locator('link[rel="icon"]').evaluateAll((all: HTMLLinkElement[]) => all.map((one) => one.href));
      const marks = await icons();
      assert.equal(marks.length, 2);
      /** Waits until the tab's one icon is a PNG of this colour, whose corners are clear. */
      const hasIts = (colour: string) => until(async () => {
        const [icon, ...others] = await icons();
        if (others.length || !icon!.startsWith("data:image/png;")) return false;
        const seen = await page.evaluate(async (src) => {
          const image = new Image();
          await new Promise((loads, fails) => Object.assign(image, { onload: loads, onerror: fails, src }));
          const context = Object.assign(document.createElement("canvas"), { width: image.naturalWidth, height: image.naturalHeight }).getContext("2d", { willReadFrequently: true })!;
          context.drawImage(image, 0, 0);
          const at = (x: number, y: number) => [...context.getImageData(x, y, 1, 1).data];
          return { corner: at(1, 1)[3], side: at(64, 1).join(" "), middle: at(64, 64).join(" ") };
        }, icon!);
        return seen.corner === 0 && seen.side === `${colour} 255` && seen.middle === `${colour} 255`;
      }, `the picture of ${colour}`);
      const hasMark = (why: string) => until(async () => JSON.stringify(await icons()) === JSON.stringify(marks), why);
      await file(page).setInputFiles(await drawn(page, 200, 200, "#0f766e"));
      await dialog(page).getByRole("button", { name: "Use this picture" }).click();
      await hasIts("15 118 110");
      await file(page).setInputFiles(await drawn(page, 200, 200, "#991b1b"));
      await dialog(page).getByRole("button", { name: "Use this picture" }).click();
      await hasIts("153 27 27");
      // Another team in the same tab, which has none, and back.
      const goes = async (team: string) => {
        await head(page).click();
        await dialog(page).getByRole("option", { name: new RegExp(`^${team}`) }).click();
        await page.getByRole("button", { name: `Team: ${team}` }).waitFor();
      };
      await goes("harbour");
      await hasMark("the mark for a team without one");
      // From here no picture is made ready for the tab until it is let go: one that the tab had is there without that.
      await page.evaluate(() => {
        const { Image } = window;
        const { set } = Object.getOwnPropertyDescriptor(HTMLImageElement.prototype, "src")!;
        const waiting: [HTMLImageElement, string][] = [];
        window.Image = function () {
          const image = new Image();
          Object.defineProperty(image, "src", { set: (src: string) => void waiting.push([image, src]) });
          return image;
        } as unknown as typeof Image;
        Object.assign(window, { letGo: async () => {
          window.Image = Image;
          await Promise.all(waiting.map(([image, src]) => new Promise((then) => {
            image.addEventListener("load", then);
            set!.call(image, src);
          })));
          // Whoever waited for one of them has gone on after this.
          await new Promise((then) => setTimeout(then));
          return waiting.length;
        } });
      });
      await goes("lantern");
      await until(async () => (await icons()).length === 1, "the picture that the tab had");
      await page.getByRole("link", { name: "People", exact: true }).click();
      await file(page).setInputFiles(await drawn(page, 200, 200, "#1d4ed8"));
      await dialog(page).getByRole("button", { name: "Use this picture" }).click();
      await dialog(page).waitFor({ state: "detached" });
      await hasMark("the mark while the new one is made ready");
      // One that is ready too late is not another team's.
      await goes("harbour");
      assert.equal(await page.evaluate(() => (window as unknown as { letGo: () => Promise<number> }).letGo()), 1);
      assert.deepEqual(await icons(), marks);
      await goes("lantern");
      await hasIts("29 78 216");
      // In a tab that nobody looks at, a picture is loaded and `decode()` does not end.
      await page.addInitScript(() => void (HTMLImageElement.prototype.decode = () => new Promise(() => undefined)));
      await page.reload();
      await hasIts("29 78 216");
      // A JPEG has no clear corners, and the tab's has them all the same.
      on.server.switches.pictures.set(TEAMS.ours, (await drawn(page, 128, 128, "#000000", "image/jpeg")).buffer.toString("base64"));
      await page.reload();
      await goes("harbour");
      await hasIts("0 0 0");
      await on.open("people", TEAMS.large, page);
      await its(page).getByRole("button", { name: "Take it away" }).click();
      await hasMark("the mark once it is taken away");
      // Whoever is signed out sees nothing of the team in the tab either.
      await file(page).setInputFiles(await drawn(page, 200, 200, "#0f766e"));
      await dialog(page).getByRole("button", { name: "Use this picture" }).click();
      await hasIts("15 118 110");
      on.server.switches.signedOut = true;
      for (const board of on.server.boards.values()) board.wake();
      await page.getByRole("heading", { name: "You are signed out" }).waitFor();
      await hasMark("the mark once somebody is signed out");
    } finally {
      await on.end();
    }
  });

  test("a picture that no browser can draw is as none", async () => {
    const on = await start();
    try {
      on.server.switches.pictures.set(TEAMS.ours, "iVBORw0KGgo=");
      const page = await on.open();
      await head(page).locator(".our-mark").waitFor();
      assert.equal(await head(page).locator("img").count(), 0);
      await page.getByRole("button", { name: /^Your account/ }).click();
      await dialog(page).locator(".runs").waitFor();
      assert.equal(await dialog(page).locator(".our-mark").count(), 0, "it stands once");
    } finally {
      await on.end();
    }
  });

  for (const width of [1440, 390, 320])
    withEachLetters(test, `it has the place and the size of the mark, at ${width} wide`, async () => {
      const on = await Session.start({ browser, context: { viewport: { width, height: 800 }, hasTouch: width < 500 } });
      try {
        const page = await on.open("people", TEAMS.large);
        const brings = async () => {
          if (width > 500) return;
          await page.getByRole("button", { name: "Where to go" }).click();
          // The side bar slides in, and stands once that is over.
          await until(() => page.evaluate(() => document.querySelector(".side.out") !== null && document.getAnimations().length === 0), "the side bar");
        };
        await its(page).getByText("No picture").waitFor();
        const [mark, none] = [await its(page).locator(".our-mark").boundingBox(), await its(page).getByText("No picture").boundingBox()];
        assert.deepEqual([mark!.width, mark!.height], [40, 40]);
        assert.ok(none!.x - (mark!.x + 40) <= 12, "the words stand beside the mark");
        await brings();
        const before = [await head(page).locator(".our-mark").boundingBox(), await head(page).locator("b").boundingBox()];
        on.server.switches.pictures.set(TEAMS.large, (await drawn(page, 128, 128, "#0f766e")).buffer.toString("base64"));
        await page.reload();
        await its(page).locator(".team-picture").waitFor();
        // Which one works best stands there whole, under a name that is as long as it likes.
        const name = its(page).locator(".cut");
        await name.evaluate((one) => (one.textContent = "harbour and everybody who works at the northern quay of the strait ".repeat(4)));
        const [its_name, line] = [await name.boundingBox(), await its(page).getByText("Works best: a square PNG, 512 by 512 pixels, your logo without its words.").boundingBox()];
        assert.ok(line!.y >= its_name!.y + its_name!.height && line!.x === its_name!.x, "the line stands under the name");
        assert.ok(await name.evaluate((one) => one.scrollWidth > one.clientWidth && one.clientHeight < 30), "the name is cut, on one line");
        await brings();
        assert.deepEqual([await head(page).locator(".team-picture").boundingBox(), await head(page).locator("b").boundingBox()], before);
        assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), true, "nothing leaves the page");
      } finally {
        await on.end();
      }
    });
});
