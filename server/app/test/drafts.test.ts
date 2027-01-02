// What the browser keeps of texts that are not sent: over a page that is loaded anew or closed, and a person who signs out.

import assert from "node:assert/strict";
import { beforeEach, test } from "node:test";
import { KEPT_FOR, type Entry } from "../src/core/kept.ts";
import { draftOf, forgetDrafts, keepsAlso, takeLeft, putDraft, takeActs, whenAnswered, writes, type Draft } from "../src/page/drafts.ts";

const team = "7c1d1c1e-0b7f-4d0e-9a34-3f0a2f7f5a10";
const item = "00000000000000a1";
/** The browser's storage, as far as it is asked for anything. */
class Stored {
  [name: string]: unknown;
  constructor() {
    const methods = { getItem: (key: string) => this[key] ?? null, setItem: (key: string, value: string) => void (this[key] = value), removeItem: (key: string) => void delete this[key] };
    for (const [name, value] of Object.entries(methods)) Object.defineProperty(this, name, { value });
  }
}
let kept: Stored | undefined;
beforeEach(() => {
  if (kept) forgetDrafts(true);
  kept = new Stored();
  Object.defineProperty(globalThis, "localStorage", { configurable: true, value: kept });
  writes("nobody");
});

/** What a page that is gone had left in the browser. */
function leaves(name: string, writer: string, entry: Partial<Entry<Draft>>): void {
  kept![`brigade-drafts ${name}`] = JSON.stringify({ writer, drafts: [], choices: [], acts: [], left: [], ...entry });
}
const entries = () => Object.values(kept!).map((one) => JSON.parse(one as string) as Entry<Draft>);
/** Waits until the pages that are gone were looked at. */
const taken = () => new Promise((over) => setTimeout(over, 50));
const hour = 60 * 60 * 1000;

test("a text on what had no id yet is told of on the next page, and any other is there again", async () => {
  const named = `${team} requirement:00000000000000d1:00000000000000e3 title`;
  const now = Date.now();
  leaves("one", "kim", { drafts: [
    [named, { text: "On one that has an id", of: "" }, now],
    [`${team} requirement:00000000000000d1:new-4 comment`, { text: "On a new requirement", of: "" }, now],
    [`${team} new-5 comment`, { text: "On a new work item", of: "" }, now],
  ] });
  writes("kim");
  await taken();
  assert.deepEqual(takeLeft(), ["On a new requirement", "On a new work item"]);
  assert.equal(draftOf(named)?.text, "On one that has an id");
  assert.equal(entries().length, 1, "what was taken up is kept once");
});

test("one text has one box, and nothing of two pages that are gone is lost", async () => {
  const key = `${team} ${item} comment`;
  leaves("one", "kim", { drafts: [[key, { text: "In one tab", of: "" }, Date.now()]] });
  leaves("two", "kim", { drafts: [[key, { text: "In another", of: "" }, Date.now()]] });
  writes("kim");
  await taken();
  assert.deepEqual([draftOf(key)!.text, ...takeLeft()].toSorted(), ["In another", "In one tab"]);
});

test("what was sent and not answered is there for the page after it, with what was written on it", async () => {
  const act = { do: "add", title: "New", list: "todo" } as const;
  leaves("one", "kim", { acts: [{ team_ref: team, act_id: "a", act, at: Date.now() }], drafts: [[`${team} new-a comment`, { text: "On the new one", of: "" }, Date.now()]] });
  writes("kim");
  await taken();
  assert.deepEqual(takeLeft(), []);
  assert.equal(draftOf(`${team} new-a comment`)?.text, "On the new one");
  assert.deepEqual(takeActs("another team"), []);
  assert.equal(entries()[0]!.acts.length, 1, "until its board is open it stays where it is");
  const [sent] = takeActs(team);
  assert.deepEqual(sent!.act, act);
  keepsAlso([sent!], []);
  assert.equal(entries()[0]!.acts.length, 1);
  putDraft(`${team} new-a comment`, undefined);
  keepsAlso([], []);
  assert.deepEqual(entries(), [], "answered, and nothing is left of it");
});

test("nobody gets what somebody else wrote, and it is there when that one is back", async () => {
  const key = `${team} ${item} comment`;
  writes("kim");
  putDraft(key, { text: "Kim's", of: "" });
  writes("oto");
  await taken();
  assert.equal(draftOf(key), undefined);
  assert.deepEqual(entries().map(({ writer }) => writer), ["kim"]);
  putDraft(key, { text: "Oto's", of: "" });
  assert.deepEqual(entries().map(({ writer }) => writer).toSorted(), ["kim", "oto"], "neither writes over the other");
  forgetDrafts(true);
  assert.deepEqual(entries().map(({ writer }) => writer), ["kim"], "whoever signs out takes their own");
  writes("kim");
  await taken();
  assert.equal(draftOf(key)?.text, "Kim's");
});

test("what was sent, chosen and left goes after 30 days as a text does", async () => {
  assert.equal(KEPT_FOR, 30 * 24 * hour, "the days that docs/security.md promises");
  const act = { team_ref: team, act_id: "0b5c1a52-7d0e-4c55-9b1e-000000000001", act: { do: "add", title: "New", list: "todo" } as const };
  const key = `${team} ${item} comment`;
  const aged = (at: number): Partial<Entry<Draft>> => ({ drafts: [[key, { text: "Written", of: "" }, at]], choices: [[key, { is: "holds" }, at]], acts: [{ ...act, at }], left: [["Left", at]] });
  leaves("old", "sam", aged(Date.now() - KEPT_FOR - 1));
  leaves("new", "sam", aged(Date.now() - KEPT_FOR + hour));
  // Whoever opens the board next lets go of it, whoever wrote it.
  writes("kim");
  await taken();
  assert.deepEqual(entries().map(({ writer, drafts, choices, acts, left }) => [writer, drafts.length, choices.length, acts.length, left.length]), [["sam", 1, 1, 1, 1]]);
});

test("a text goes 30 days after it was written, however often the board was opened since", async () => {
  const [old, young] = [`${team} ${item} comment`, `${team} ${item} description`];
  const at = Date.now() - KEPT_FOR + hour;
  leaves("one", "kim", { drafts: [[old, { text: "Old", of: "" }, at], [young, { text: "Young", of: "" }, Date.now()]] });
  leaves("two", "somebody who never came back", { drafts: [[old, { text: "Theirs", of: "" }, at - 2 * hour]] });
  writes("kim");
  await taken();
  assert.equal(draftOf(old)?.text, "Old");
  assert.deepEqual(entries().map(({ writer }) => writer), ["kim"], "another's goes as well");
  putDraft(young, { text: "Younger", of: "" });
  assert.equal(entries()[0]!.drafts.find(([key]) => key === old)![2], at, "it is as old as it was");
});

test("nobody signs out over a text that keeps itself and is not on the board", async () => {
  writes("kim");
  assert.equal(await whenAnswered(), true);
  for (const key of ["00000000000000a1 title", "00000000000000a1 description", "requirement:00000000000000d1:00000000000000e3 title", "project:00000000000000d1 out_of_scope"]) {
    putDraft(`${team} ${key}`, { text: "Mine", of: "Theirs" });
    assert.equal(await whenAnswered(), false, key);
    putDraft(`${team} ${key}`, undefined);
  }
  // A comment waits in its box for whoever writes it, and signing out asks about it by itself.
  putDraft(`${team} 00000000000000a1 comment`, { text: "Mine", of: "" });
  assert.equal(await whenAnswered(), true);
});
