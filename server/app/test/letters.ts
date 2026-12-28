// How wide the letters are. The app has each machine's own, and those of GitHub's Linux are up to a fifth wider than a Mac's, so a test that
// measures a page runs with the machine's own and with wide ones: a form that stands in both stands on either machine (work item 715).

import assert from "node:assert/strict";
import { beforeEach } from "node:test";
import type { Locator, Page } from "playwright-core";

const wide = ", with wide letters";
const both = new Set<string>();
let running = "";
beforeEach((test) => void (running = test.name));

/** Runs in the page, before anything of its own: a tenth of an em more between two letters, in every text and in what a style writes. */
function widens(): void {
  const sheet = new CSSStyleSheet();
  sheet.replaceSync("*, ::before, ::after { letter-spacing: 0.1em !important; }");
  document.adoptedStyleSheets = [sheet];
}
export const WIDE = `(${widens})()`;
export const isWide = (): boolean => running.includes(wide);

/** A test that measures a page: it runs with both. The first argument is what makes a test of the others, as `test` does. */
export function withEachLetters<Run, More extends unknown[]>(makes: (name: string, run: Run, ...more: More) => unknown, name: string, run: Run, ...more: More): void {
  for (const one of [name, `${name}${wide}`]) makes(one, run, ...more);
  both.add(name);
}
const isWithEach = (): boolean => running === "" || [...both].some((name) => running.replace(wide, "").includes(name));

const MEASURES = /getBoundingClientRect|getClientRects|(scroll|client|offset)(Width|Height)/;
let where: Locator["boundingBox"];
let isHeld = false;
/** A test that measures a page or something on it, and does not run with both, fails with what to do. Every page is given to it. */
export function holdsMeasures(page: Page): void {
  if (isHeld) return;
  isHeld = true;
  const says = () => assert.ok(isWithEach(), "a test that measures a page runs with narrow and with wide letters: make it with withEachLetters");
  const locator = page.locator("html");
  where = locator.boundingBox;
  for (const kind of [page, locator].map((one) => Object.getPrototypeOf(one) as Record<string, (...given: unknown[]) => unknown>))
    for (const name of ["evaluate", "evaluateAll", "evaluateHandle", "waitForFunction", "boundingBox"]) {
      const own = kind[name];
      if (own) kind[name] = function (this: unknown, ...given) {
        if (name === "boundingBox" || given.some((one) => MEASURES.test(String(one)))) says();
        return own.apply(this, given);
      };
    }
}
/** Where something stands, for the pointer to go there, and not to be held against anything. */
export const placeOf = async (one: Locator) => (await where.call(one))!;
