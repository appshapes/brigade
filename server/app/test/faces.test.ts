// The colours of the faces: up to ten people have one each, and nobody's changes because somebody joins.

import assert from "node:assert/strict";
import { test } from "node:test";
import { faceHue, placesOf } from "../src/core/faces.ts";
import type { Person } from "../src/shapes.ts";

/** People with ids that a number picks, who came one a day. */
const team = (many: number, seed: number): Person[] =>
  Array.from({ length: many }, (_, nth) => ({
    id: (Math.imul(seed * 64 + nth + 1, 2654435761) >>> 0).toString(16).padStart(16, "0"),
    name: `person ${nth}`,
    came: new Date(Date.UTC(2026, 0, 1 + nth)).toISOString(),
  }));

test("up to ten people have a colour each, and up to twenty share one with one other", () => {
  for (let seed = 1; seed <= 300; seed += 1) {
    assert.equal(new Set(placesOf(team(10, seed)).values()).size, 10);
    const times = new Map<number, number>();
    for (const place of placesOf(team(20, seed)).values()) times.set(place, (times.get(place) ?? 0) + 1);
    assert.deepEqual([...times.values()], Array(10).fill(2));
  }
});

test("somebody who joins changes nobody else's colour, wherever their id stands among the others", () => {
  for (let seed = 1; seed <= 300; seed += 1) {
    const all = team(25, seed);
    // The server sends them by their ids.
    const byId = (some: Person[]) => some.toSorted((a, b) => (a.id < b.id ? -1 : 1));
    for (let many = 1; many < all.length; many += 1) {
      const before = placesOf(byId(all.slice(0, many)));
      const after = placesOf(byId(all.slice(0, many + 1)));
      for (const [id, place] of before) assert.equal(after.get(id), place);
    }
  }
});

test("a new name changes no colour, and an id somebody had before has theirs", () => {
  const all = team(7, 1);
  const hues = all.map(({ name, id }) => faceHue(all, name, id));
  const renamed = all.map((one) => ({ ...one, name: "Kim", former_ids: [`${one.id}-before`] }));
  assert.deepEqual(renamed.map(({ name, id }) => faceHue(renamed, name, id)), hues);
  assert.deepEqual(renamed.map(({ name, former_ids: [had] }) => faceHue(renamed, name, had)), hues);
});

test("of two who turned out to be one, the colour of whoever came first stays, and so does everybody's before the other", () => {
  for (let seed = 1; seed <= 300; seed += 1) {
    const all = team(8, seed);
    const before = placesOf(all);
    const [had, now] = [all[seed % 7]!, all[7]!];
    // They go on under the later id, or under the earlier one: it is the same to the eye.
    const later = all.filter((one) => one !== had).map((one) => (one === now ? { ...one, former_ids: [had.id], came: had.came!, came_as: had.id } : one));
    const earlier = all.filter((one) => one !== now).map((one) => (one === had ? { ...one, former_ids: [now.id] } : one));
    for (const joined of [later, earlier]) {
      const after = placesOf(joined);
      for (const { id } of all.slice(0, 7)) assert.equal(after.get(id), before.get(id));
      assert.equal(after.get(now.id), before.get(had.id));
    }
  }
});

test("what is no person of the board has one of the ten colours too", () => {
  for (const hue of [faceHue([], "pat"), faceHue(team(7, 1), "pat"), faceHue(team(7, 1), "pat", "nobody we know")]) assert.equal((hue - 15) % 36, 0);
});
