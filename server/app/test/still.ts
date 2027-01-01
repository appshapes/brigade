// What a test waits for in place of a time: a machine that is busy makes any time too short (work item 827).

import type { Page } from "playwright-core";
import { until } from "./browser.ts";

/**
 * Until nothing on the page moves: in ten frames that follow each other every list is scrolled as far as it was, and every row and card stands
 * where it stood. The last steps of a page that scrolls by itself are less than a pixel, which some browsers round away, so two frames that are
 * alike say nothing yet. A test that asks this measures a page: make it with `withEachLetters`.
 */
export const still = (page: Page): Promise<void> =>
  until(() => page.evaluate(async () => {
    const places = () => JSON.stringify([
      [...document.querySelectorAll("*")].map(({ scrollTop }) => scrollTop).filter((scrolled) => scrolled > 0),
      [...document.querySelectorAll<HTMLElement>("[data-id]")].map((one) => [one.dataset.id, one.getBoundingClientRect().top]),
    ]);
    const was = places();
    for (let frames = 0; frames < 10; frames++) {
      await new Promise(requestAnimationFrame);
      if (places() !== was) return false;
    }
    return true;
  }), "the page stands still");
