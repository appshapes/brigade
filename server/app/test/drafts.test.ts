// What a tab keeps of texts that are not sent, over a page that is loaded anew and a person who signs out.

import assert from "node:assert/strict";
import { beforeEach, test } from "node:test";
import { draftOf, forgetDrafts, putDraft, whenAnswered, writes } from "../src/page/drafts.ts";

const team = "7c1d1c1e-0b7f-4d0e-9a34-3f0a2f7f5a10";
let kept: Map<string, string>;
beforeEach(() => {
  kept = new Map();
  Object.defineProperty(globalThis, "sessionStorage", { configurable: true, value: {
    getItem: (key: string) => kept.get(key) ?? null,
    setItem: (key: string, value: string) => void kept.set(key, value),
    removeItem: (key: string) => void kept.delete(key),
  } });
  writes("nobody");
  forgetDrafts();
});

/** What the page has once it is loaded anew: the texts with no box any more. */
function anew(person: string): string[] {
  const stored = kept.get("brigade-drafts")!;
  writes("somebody else");
  kept.set("brigade-drafts", stored);
  return writes(person);
}

test("a text on what had no id yet is told of once the page is loaded anew, and any other is there again", () => {
  writes("kim");
  const named = `${team} requirement:00000000000000d1:00000000000000e3 title`;
  putDraft(named, { text: "On one that has an id", of: "" });
  putDraft(`${team} requirement:00000000000000d1:new-4 comment`, { text: "On a new requirement", of: "" });
  putDraft(`${team} new-5 comment`, { text: "On a new work item", of: "" });
  assert.deepEqual(anew("kim"), ["On a new requirement", "On a new work item"]);
  assert.equal(draftOf(named)?.text, "On one that has an id");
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
