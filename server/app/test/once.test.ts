// What is said once: when it is due, what puts it away, and what the server is told of it.

import assert from "node:assert/strict";
import { beforeEach, test } from "node:test";
import { count, isDue, isShown, PutAway, type Quick } from "../src/core/once.ts";
import type { PutAwayAsk } from "../src/shapes.ts";
import { inEachZone } from "./when.ts";

const kept = new Map<string, string>();
beforeEach(() => {
  kept.clear();
  Object.defineProperty(globalThis, "localStorage", { configurable: true, value: { getItem: (key: string) => kept.get(key) ?? null, setItem: (key: string, value: string) => void kept.set(key, value) } });
});
const day = (nth: number) => new Date(2026, 11, nth, 10);
const QUICK: Quick[] = ["menu", "keys", "stars"];
/** Which is said, of those that are due for nothing in particular: the first that is due is shown. */
const saidNow = (account: string, now: Date) => {
  const what = QUICK.find((what) => isDue(account, what, "", now));
  if (what) isShown(account, what, "", now);
  assert.ok(QUICK.filter((what) => isDue(account, what, "", now)).length < 2, "one at a time");
  return what;
};
const often = (account: string, ...all: Quick[]) => all.forEach((what) => [1, 2, 3].forEach(() => count(account, what)));
const turn = () => new Promise((then) => setImmediate(then));

inEachZone(test, "a quick way is due at the third time of the long one, and one a day", () => {
  const menu = () => (count("a", "menu"), saidNow("a", day(1)));
  assert.deepEqual([menu(), menu(), menu()], [undefined, undefined, "menu"]);
  often("a", "keys");
  assert.equal(saidNow("a", day(1)), "menu", "nothing else that day");
  assert.equal(saidNow("a", day(2)), "keys");
  assert.equal(saidNow("b", day(2)), undefined, "it is one person's");
});

inEachZone(test, "each is said on one day, and takes none from the others after it, though it was never put away", () => {
  often("c", ...QUICK);
  assert.deepEqual([1, 2, 3, 4].map((nth) => saidNow("c", day(nth))), ["menu", "keys", "stars", undefined]);
  often("c", ...QUICK);
  assert.equal(saidNow("c", day(5)), undefined);
});

inEachZone(test, "what was due and never on a page is due the next day still", () => {
  often("e", "keys");
  assert.ok(isDue("e", "keys", "", day(1)));
  assert.equal(saidNow("e", day(2)), "keys");
});

inEachZone(test, "a star is due for one filter that somebody came back to, and not for three that they looked at", () => {
  for (const filter of ["board?tag=web", "board?tag=api", "board?tag=mail", "board?tag=web"]) count("d", "stars", filter);
  assert.ok(!isDue("d", "stars", "board?tag=web", day(1)));
  for (const filter of ["board?tag=web", "board?tag=api", "board?tag=api"]) count("d", "stars", filter);
  isShown("d", "stars", "board?tag=web", day(1));
  assert.deepEqual(["board?tag=web", "board?tag=api"].map((filter) => isDue("d", "stars", filter, day(1))), [true, false]);
  assert.doesNotMatch([...kept.values()].join(), /web|api|mail|tag/, "no word of a filter is kept");
});

test("of many filters the oldest are forgotten, and what this app did not write is nothing", () => {
  for (let nth = 0; nth < 300; nth++) count("a", "stars", `board?words=${nth}`);
  assert.ok(kept.get("brigade-once a")!.length < 2000);
  for (const text of ["", "null", "[]", '"x"', '{"times":3,"said":{"what":4}}', "{"]) {
    kept.set("brigade-once a", text);
    assert.equal(QUICK.some((what) => isDue("a", what)), false, text);
    count("a", "menu");
  }
});

test("what is put away stays away: the welcome in its team, the quick ways in each", async () => {
  const asked: PutAwayAsk[] = [];
  const away = new PutAway(async (asks) => (asked.push(asks), { team_ref: asks.team_ref, put_away: [asks.what] }));
  let heard = 0;
  away.subscribe(() => heard++);
  away.put("one", "welcome");
  away.put("one", "keys");
  away.put("two", "keys");
  await turn();
  assert.deepEqual([away.has("one", "welcome"), away.has("two", "welcome"), away.has("two", "keys"), away.has("two", "menu")], [true, false, true, false]);
  assert.deepEqual(asked, [{ team_ref: "one", what: "welcome" }, { team_ref: "one", what: "keys" }]);
  assert.equal(heard, 2);
  // Nor does one of a server that knows nothing of it.
  away.read([{ team_ref: "one" }]);
  // An answer from before it was put away takes nothing back.
  away.read([{ team_ref: "one", put_away: [] }]);
  assert.ok(away.has("one", "welcome"));
});

test("what the server did not hear is said to it again, and nobody is told", async () => {
  let isDown = true;
  let asked = 0;
  const away = new PutAway(async (asks) => {
    asked++;
    if (isDown) throw new Error("No.");
    return { team_ref: asks.team_ref, put_away: [asks.what] };
  });
  away.put("one", "stars");
  await turn();
  assert.ok(away.has("one", "stars"));
  isDown = false;
  away.read([]);
  await turn();
  away.read([]);
  await turn();
  assert.equal(asked, 2);
});
