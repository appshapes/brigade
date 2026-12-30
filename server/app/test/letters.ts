// How wide the letters are. The app has each machine's own, and those of GitHub's Linux are up to a fifth wider than a Mac's, so a test that
// measures a page runs with the machine's own and with wide ones, which are as wide everywhere: a form that stands in both stands on either
// machine (work item 715).

import assert from "node:assert/strict";
import { afterEach, beforeEach } from "node:test";
import type { Locator, Page } from "playwright-core";
import { inSecond } from "./when.ts";

const wide = ", with wide letters";
const both = new Set<string>();
let running = "";
beforeEach((test) => void (running = test.name));
// What a `before` starts is no test's, and has the machine's own.
afterEach(() => void (running = ""));

/**
 * Runs in the page, before anything of its own: every text has more between two letters, and so has what a style writes. The wide ones are as
 * wide on every machine, a tenth of an em wider than a Mac's own: a letter of these words is 0.612 em then, half of it in bold. Linux's are
 * wide by themselves and get the rest alone. A window that a page opens has the machine's own.
 */
function widens(): void {
  const words = "What somebody who is asked reads of a work item";
  const by = document.createElement("canvas").getContext("2d")!;
  const [plain, bold] = [400, 600].map((weight) => {
    by.font = `${weight} 13px system-ui`;
    return by.measureText(words).width / 13 / words.length;
  }) as [number, number];
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(`*, ::before, ::after { letter-spacing: ${Math.max(0, 0.612 - (plain + bold) / 2).toFixed(3)}em !important; }`);
  document.adoptedStyleSheets = [sheet];
}
export const WIDE = `(${widens})()`;
export const isWide = (): boolean => running.includes(wide);

/** A test that measures a page: it runs with both. The first argument is what makes a test of the others, as `test` does. */
export function withEachLetters<Run, More extends unknown[]>(makes: (name: string, run: Run, ...more: More) => unknown, name: string, run: Run, ...more: More): void {
  for (const one of [name, `${name}${wide}`]) makes(one, run, ...more);
  both.add(name);
}
/** Whether the test that runs is one of those. What makes a test can put the browser before its name, and a colon. */
const isWithEach = (): boolean => {
  const name = running.replace(wide, "").replace(inSecond, "");
  return running === "" || [...both].some((one) => name === one || name.endsWith(`: ${one}`));
};

const MEASURES = /getBoundingClientRect|getClientRects|elementFromPoint|(scroll|client|offset)(Width|Height)|offset(Top|Left)/;
const HANDLES = ["elementHandle", "elementHandles", "$", "$$", "waitForSelector", "evaluateHandle"];
let where: Locator["boundingBox"];
let asks: Locator["evaluate"];
let isHeld = false;
/**
 * A test that measures a page or something on it, and does not run with both, fails with what to do. Every page is given to it. It goes by
 * the words of what a test runs in the page, so it does not know a size that is read of a computed style, or by a script put in before.
 */
export function holdsMeasures(page: Page): void {
  if (isHeld) return;
  isHeld = true;
  const says = () => assert.ok(isWithEach(), "a test that measures a page runs with narrow and with wide letters: make it with withEachLetters");
  const locator = page.locator("html");
  [where, asks] = [locator.boundingBox, locator.evaluate];
  // What a handle measures is not heard, and a locator does all that one does.
  const refuses = () => assert.fail("a test takes a locator and no handle, which measures unheard");
  for (const kind of [page, page.mainFrame(), locator].map((one) => Object.getPrototypeOf(one) as Record<string, (...given: unknown[]) => unknown>))
    for (const name of ["evaluate", "evaluateAll", "waitForFunction", "$eval", "$$eval", "boundingBox", ...HANDLES]) {
      const own = kind[name];
      if (own) kind[name] = function (this: unknown, ...given) {
        if (HANDLES.includes(name)) refuses();
        if (name === "boundingBox" || given.some((one) => MEASURES.test(String(one)))) says();
        return own.apply(this, given);
      };
    }
}
/** Where something stands, for the pointer to go there, and not to be held against anything. */
export const placeOf = async (one: Locator) => (await where.call(one))!;
/** Whether a press at a place would hit this, with nothing over it. Like the place itself it is for the pointer, and wherever that is by now. */
export const isHitAt = (one: Locator, x: number, y: number): Promise<boolean> =>
  asks.call(one, ((element: Element, [x, y]: [number, number]) => element.contains(document.elementFromPoint(x, y))) as never, [x, y]) as Promise<boolean>;
