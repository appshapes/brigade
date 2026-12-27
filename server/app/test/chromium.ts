// What the files share that try the app in one browser: Chromium, or the first that `BROWSERS` names. One is opened for a file, and
// each test has a session of its own.

import { after, afterEach, before, beforeEach } from "node:test";
import type { Browser } from "playwright-core";
import { elsewhere } from "../standin/server.ts";
import { BROWSERS, KINDS, Session } from "./browser.ts";
import { hasEnded } from "../src/core/view.ts";

export let browser: Browser;
export let on: Session;
before(async () => (browser = await KINDS[BROWSERS[0]!].launch()));
after(() => browser.close());
beforeEach(async () => (on = await Session.start({ browser })));
afterEach(() => on.end());

/** Somebody else who uses the same browser. */
export const ROBIN = { id: "b2", provider: "google", name: "Robin", address: "robin@example.com" } as const;
export const told = () => on.page.locator(".told");
export const isMac = process.platform === "darwin";
export const send = isMac ? "Meta+Enter" : "Control+Enter";

/** Has the roadmap items stand where a test wants them: what is under each is done, in Doing or in Todo. */
export const standing = (goal: string, list: "done" | "doing" | "todo") => {
  for (const { whole } of [...on.board().held.values()].filter(({ whole }) => whole.roadmap === goal && !hasEnded(whole))) {
    elsewhere(on.board(), { do: "state", id: whole.id, is: list === "done" ? "done" : "open" });
    elsewhere(on.board(), { do: "move", id: whole.id, list });
  }
};

/** The open work items of a list, in the board's order. */
export const inList = (list: string): string[] =>
  [...on.board().held.values()].map(({ whole }) => whole).filter((one) => one.list === list && !one.kind && one.state === "open").sort((a, b) => (a.place < b.place ? -1 : 1)).map(({ id }) => id);
