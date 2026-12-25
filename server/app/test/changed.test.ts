// What a project's page says of what changed, and of what was said for a release, with no page.

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";
import { askedFor, byDay, changedWords, daysAgo, isDay } from "../src/core/changed.ts";
import type { Changed, Project } from "../src/shapes.ts";

const project = JSON.parse(await readFile(new URL("project.json", import.meta.url), "utf8")) as Project;
const [first] = project.requirements;
const [out, next] = project.releases;
const item = { id: "00000000000000c1", number: 77, title: "A note is lost", stands: "done" as const };
const by = { by: "sam@example.com" };

test("everything that can change is a sentence, and what this app does not know is left out", () => {
  const says = (one: Partial<Changed>) => changedWords(project, { at: "2026-12-20T10:00:00Z", ...by, ...one } as Changed)?.says;
  const requirement = first!.id;
  assert.equal(says({ what: "marked", requirement, is: "in_part" }), `${first!.label} was said to hold in part`);
  assert.equal(says({ what: "demanded", requirement, is: "new" }), `${first!.label} is new`);
  assert.equal(says({ what: "demanded", requirement }), `${first!.label} asks for something else`);
  assert.equal(says({ what: "ended", item }), "77 is done");
  assert.equal(says({ what: "ended", item: { ...item, stands: "ended" } }), "77 ended");
  assert.equal(says({ what: "put_off", item }), "77 was put off");
  assert.equal(says({ what: "slipped", item, release: out!.id }), "77 did not go out in desktop 1.4");
  assert.equal(says({ what: "slipped", item, release: next!.id }), "77 is not to go out in desktop 1.5 any more");
  assert.equal(says({ what: "published", release: out!.id }), "desktop 1.4 came out");
  assert.equal(says({ what: "broken", item, requirement }), `77 breaks ${first!.label}`);
  assert.equal(says({ what: "marked", is: "same", requirement }), `${first!.label} was said to be still so`);
  assert.equal(says({ what: "marked", is: "taken_back", requirement }), `${first!.label} had an answer taken back`);
  assert.deepEqual(changedWords(project, { what: "in_doubt", is: "put_off", item, requirement, at: "2026-12-24T09:00:00Z", ...by }), { says: `${first!.label} is in doubt`, title: `after 77 “${item.title}” was put off` });
  assert.equal(says({ what: "of tomorrow" as "broken" }), undefined);
  for (const what of ["marked", "demanded", "ended", "put_off", "slipped", "published", "broken", "in_doubt"] as const) assert.doesNotMatch(says({ what })!, /undefined|null/);
});

test("a day is the reader's own, on both sides of UTC and where a clock changes", () => {
  assert.deepEqual([isDay("2026-12-01"), isDay("2026-02-30"), isDay("2099-01-01"), isDay("yesterday"), isDay(7)], [true, false, false, false, false]);
  const zone = process.env.TZ;
  try {
    // The first moment of the day there, and the last before it. In Santiago that day begins at one o'clock.
    const days = [
      ["UTC", "2026-12-18", "2026-12-18T00:00:00Z", "2026-12-17"], ["Pacific/Auckland", "2026-12-18", "2026-12-17T11:00:00Z", "2026-12-16"],
      ["America/Los_Angeles", "2026-12-18", "2026-12-18T08:00:00Z", "2026-12-17"], ["America/Santiago", "2026-09-06", "2026-09-06T04:00:00Z", "2026-09-05"],
    ] as const;
    for (const [there, day, begins, asks] of days) {
      process.env.TZ = there;
      assert.equal(askedFor(day), asks, there);
      const marked = (at: number): Changed => ({ what: "marked", requirement: first!.id, is: "holds", at: new Date(at).toISOString(), ...by });
      const start = Date.parse(begins);
      assert.deepEqual(byDay({ ...project, history: [] }, [marked(start), marked(start - 1000)], day).map(({ day, changed }) => [day, changed.length]), [[day, 1]], there);
      assert.equal(daysAgo(1, new Date(start)), daysAgo(0, new Date(start - 1000)), there);
    }
  } finally {
    if (zone === undefined) delete process.env.TZ;
    else process.env.TZ = zone;
  }
});

test("a release that says a day alone came out on that day everywhere, and the days are in order", () => {
  // It was written down later than it came out.
  const release = { ...out!, published: "2026-12-18" };
  const with14 = { ...project, releases: [release] };
  const late: Changed = { what: "marked", requirement: first!.id, is: "holds", at: new Date(2026, 11, 19, 0, 10).toISOString(), ...by };
  const published: Changed = { what: "published", release: release.id, at: "2026-12-20T12:00:00Z", ...by };
  assert.deepEqual(byDay(with14, [published, late], "2026-12-01").map(({ day, changed }) => [day, changed[0]!.what]), [["2026-12-19", "marked"], ["2026-12-18", "published"]]);
});

test("a demand that put a mark in doubt is told once, and one that did not is told as what it is", () => {
  const at = new Date(2026, 11, 19, 9).toISOString();
  const demanded: Changed = { what: "demanded", requirement: first!.id, at, ...by };
  const doubt: Changed = { what: "in_doubt", is: "demand", requirement: first!.id, at, ...by };
  const told = (...changed: Changed[]) => byDay(project, changed, "2026-12-01").flatMap(({ changed }) => changed.map(({ what }) => what));
  assert.deepEqual([told(demanded, doubt), told(demanded), told(demanded, { ...doubt, is: "put_off" })], [["in_doubt"], ["demanded"], ["demanded", "in_doubt"]]);
});

test("a decision on the project, which has no text of its own, says itself", () => {
  const at = new Date(2026, 11, 19, 9).toISOString();
  const comments = [{ at, ...by, text: "", decision: { version: "0000000a", kind: "decision" as const, question: "Which colour?", answer: "Blue.", given_by: "Kim", reads: "stands" } }];
  const told = byDay({ ...project, comments, history: [] }, [], "2026-12-01").flatMap(({ changed }) => changed.map((one) => changedWords(project, one)!.says));
  assert.deepEqual(told, ["**Decided by Kim:** Which colour?\n\nBlue."]);
});

test("a comment and a changed text of the project stand among what changed, and nothing else of its history", () => {
  const at = (hour: number) => new Date(2026, 11, 19, hour).toISOString();
  const own = {
    ...project,
    comments: [{ at: at(9), ...by, text: "Ruled." }, { at: "2026-11-01T09:00:00Z", ...by, text: "Long ago." }],
    history: [{ at: at(8), ...by, what: "created" }, { at: at(9), ...by, what: "commented" }, { at: at(11), ...by, what: "renamed; what is out of scope changed; of tomorrow" }],
  };
  const told = byDay(own, [{ what: "marked", is: "holds", requirement: first!.id, at: at(10), ...by }], "2026-12-01").flatMap(({ changed }) => changed.map((one) => changedWords(own, one)!.says));
  assert.deepEqual(told, ["It has another name", "What it is not to do was changed", `${first!.label} was said to hold`, "Ruled.", "The project was added"]);
  // Where the server had more, what is older than what it sent would hide that something is missing between.
  const cut = byDay(own, [{ what: "marked", is: "holds", requirement: first!.id, at: at(10), ...by }], "2026-12-01", 3).flatMap(({ changed }) => changed);
  assert.equal(cut.length, 3);
});
