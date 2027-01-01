// What the tests without a browser wait with: they run the app's own store in this program.

import { strict as assert } from "node:assert";

/** How long one waits for what never comes: as long as a test in a browser does (`HANG` in `browser.ts`). */
const HANG = 60_000;

// The store sends an act again after 20 seconds with no answer. Within so long a wait that second try would hide that the first one is broken.
const ends = AbortSignal.timeout;
AbortSignal.timeout = (after) => (after >= 20_000 ? new AbortController().signal : ends.call(AbortSignal, after));

/** Waits until it is so, and says what never was. */
export async function until(isSo: () => boolean, what: string): Promise<void> {
  const end = Date.now() + HANG;
  while (!isSo()) {
    if (Date.now() > end) assert.fail(`never: ${what}`);
    await new Promise((over) => setTimeout(over, 2));
  }
}
