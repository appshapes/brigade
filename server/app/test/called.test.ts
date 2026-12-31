// What somebody is called in passing: an address is cut at its at sign, and never down to what a colleague is shown by.

import assert from "node:assert/strict";
import { test } from "node:test";
import { called } from "../src/core/called.ts";
import type { Person } from "../src/shapes.ts";

const people = (...names: (string | [name: string, label: string])[]): { people: Person[] } => ({
  people: names.map((one, at) => (typeof one === "string" ? { id: `p${at}`, name: one } : { id: `p${at}`, name: one[0], named: { label: one[1] } }) as Person),
});

test("an address is said by what is before its at sign, unless two would read alike", () => {
  const shown = people("sam@example.com", "kim@example.com", "kim@example.org");
  assert.deepEqual(["sam@example.com", "kim@example.com", "dana@example.com", undefined].map((name) => called(shown, name)), ["sam", "kim@example.com", "dana", undefined]);
});

test("nobody's address is cut down to a name that a colleague was given, alone or with the label beside it", () => {
  const shown = people(["Rob", "bob"], "rob@example.com", "ROB (Bob)@example.com", "rob @example.com");
  for (const { name } of shown.people) assert.equal(called(shown, name), name);
});

test("letter case makes no other name, and the label of somebody who was given a name counts", () => {
  assert.equal(called(people("Max", "max@example.com"), "max@example.com"), "max@example.com");
  assert.equal(called(people(["Max Weber", "Max"], "max@example.com"), "max@example.com"), "max@example.com");
  assert.equal(called(people(["Kim Ortiz", "kim@example.com"], "kim@example.org"), "kim@example.org"), "kim@example.org");
  assert.equal(called(people("Kim@Example.com"), "Kim@Example.com"), "Kim");
});

test("an address stays whole where the server says that somebody else went by the short form", () => {
  const shown = people("samuel", "robin@example.org", ["Kim Ortiz", "kim@example.com"], "sam@example.com");
  for (const at of [1, 2]) shown.people[at]!.whole = true;
  assert.deepEqual(["robin@example.org", "Robin@Example.org", "kim@example.com", "Kim Ortiz", "sam@example.com"].map((name) => called(shown, name)), ["robin@example.org", "Robin@Example.org", "kim@example.com", "Kim Ortiz", "sam"]);
});

test("a name that somebody was given stands as it is, also with an at sign in it", () => {
  assert.equal(called(people(["Rob@sea", "bob"]), "Rob@sea"), "Rob@sea");
});

test("whoever wrote in another tool is said with it, and by nothing that the board knows of somebody who is called alike", () => {
  const theirs = { tool: "trello", by: "5f0000000000000000000a01" };
  const shown = people("Mira Lund", "sam@example.com");
  assert.equal(called(shown, "Mira Lund, on Trello", theirs), "Mira Lund on Trello");
  assert.equal(called(shown, "sam@example.com, on Trello", theirs), "sam@example.com on Trello");
  assert.equal(called(shown, undefined, theirs), undefined);
  // The words alone prove nothing.
  assert.equal(called(shown, "Mira Lund, on Trello"), "Mira Lund, on Trello");
});
