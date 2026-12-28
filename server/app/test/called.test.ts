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

test("a name that somebody was given stands as it is, also with an at sign in it", () => {
  assert.equal(called(people(["Rob@sea", "bob"]), "Rob@sea"), "Rob@sea");
});
