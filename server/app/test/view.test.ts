// What the page reads of the board, with no page.

import assert from "node:assert/strict";
import { test } from "node:test";
import type { Item, ProjectRow } from "../src/shapes.ts";
import { after, said, undo, type Seen } from "../src/core/acts.ts";
import { goesOutIn, marked } from "../src/core/view.ts";

test("every word that was looked for is marked, as the server compares them, and no letter of the text is lost", () => {
  const is = (text: string, words: string) => marked(text, words).map(([part, is]) => (is ? `[${part}]` : part)).join("");
  assert.equal(is("The customer and the invoice", "the customer"), "[The] [customer] and [the] invoice");
  assert.equal(is("invoices", "in voice invoice"), "[invoice]s");
  assert.equal(is("aaa", "aa"), "[aaa]");
  assert.equal(is("a.b (c) *", ". ( *"), "a[.]b [(]c) [*]");
  assert.equal(is("In İstanbul, 😀 groß", "istanbul groß 😀"), "In [İstanbul], [😀] [groß]");
  assert.equal(is("ΟΔΟΣ", "οδος"), "[ΟΔΟΣ]");
  assert.equal(is("nothing here", ""), "nothing here");
  assert.equal(is("", "word"), "");
});

test("what an item goes out in is its own release, or its roadmap item's while it names none that counts", () => {
  const [out, next, last, gone, other] = ["f1", "f2", "f3", "f4", "f5"];
  const projects = [
    { id: "d1", name: "Mooring", releases: [{ id: out, name: "1.4", published: "2026-12-18" }, { id: next, name: "1.5" }, { id: last, name: "1.6" }, { id: gone, name: "1.3", dropped: true }] },
    { id: "d2", name: "Harbour desk", releases: [{ id: other, name: "2.0" }] },
    { id: "d3", name: "Tide" },
  ] as unknown as ProjectRow[];
  const goal = { id: "a1", kind: "roadmap", stands: "lists", state: "open", in_project: "d1", project: "d1", releases: [next] } as Item;
  const is = (item: Partial<Item>, above: Partial<Item> = {}) => {
    const byId = new Map([[goal.id, { ...goal, ...above }]]);
    const goes = goesOutIn({ projects, byId }, { id: "b1", stands: "lists", state: "open", roadmap: "a1", in_project: "d1", ...item } as Item);
    return goes && [goes.releases.map(({ name }) => name).join(), goes.by, ...(goes.isAsked ? ["asked"] : [])].join(" ");
  };
  assert.equal(is({}), "1.5 roadmap");
  assert.equal(is({}, { releases: [next, last] }), "1.5,1.6 roadmap");
  assert.equal(is({ releases: [last] }), "1.6 own");
  assert.equal(is({ releases: [gone] }), "1.5 roadmap", "one that was dropped counts for nothing");
  // What is put off goes out in nothing, and neither does what is under something put off.
  assert.equal(is({ stands: "later" }), " own");
  assert.equal(is({}, { stands: "later" }), " own");
  assert.equal(is({ project: "d2", in_project: "d2" }), " own", "work of another project");
  assert.equal(is({ project: "d1" }), "1.5 roadmap", "work that is put in the same project by itself");
  assert.equal(is({ project: "d3", in_project: "d3" }, { releases: [] }), undefined, "a project with no release");
  // It was closed: whether that was before the last release came out, the server says.
  assert.equal(is({ stands: "done", state: "done" }), " own");
  assert.equal(is({ stands: "done", state: "done", with_roadmap: { [next]: "planned" } }), "1.5 roadmap");
  // It went out: by its own name, with its roadmap item, or nobody has said.
  assert.equal(is({ stands: "done", shipped: true, releases: [out], in_releases: { [out]: "carried" } }), "1.4 own");
  assert.equal(is({ stands: "done", shipped: true, carried_by: [out] }), "1.4 carried");
  assert.equal(is({ stands: "done", with_roadmap: { [out]: "unsaid" } }, { releases: [out] }), "1.4 roadmap asked");
  assert.equal(is({ stands: "done", releases: [out], in_releases: { [out]: "unsaid" } }), "1.4 own asked");
  // One that came out without it is what there is to say only while nothing else is.
  const without = { [out]: "without" } as const;
  assert.equal(is({ releases: [out], in_releases: without }), "1.4 own");
  assert.equal(is({ releases: [out, last], in_releases: without }), "1.6 own");
  assert.equal(is({ releases: [out, last], in_releases: { [out]: "carried" } }), "1.4,1.6 own");
  // The other one is out too, and carried it: the first is why it is still on the lists.
  const later = { id: "f6", name: "1.45", published: "2026-12-20" };
  projects[0]!.releases!.push(later as never);
  assert.equal(is({ stands: "done", releases: [out, later.id], in_releases: { ...without, [later.id]: "carried" } }), "1.4 own");
  // Opened again since, it goes out with its roadmap item once more; under none, what it was in is all there is to say.
  assert.equal(is({ releases: [out], in_releases: { [out]: "earlier" } }), "1.5 roadmap");
  assert.equal(is({ releases: [out], in_releases: { [out]: "earlier" } }, { releases: [] }), "1.4 own");
});

test("what a release carried is what it carried before, once the item is opened again, and what is put off is put back into none", () => {
  const item = { id: "b1", number: 7, title: "Open a booking", list: "done", state: "open", stands: "done", shipped: true, releases: ["f1"], in_releases: { f1: "carried" } } as unknown as Item;
  const seen = { lists: ["todo", "doing", "done"].map((key) => ({ key, name: key })), finished_list: "done", byId: new Map([[item.id, item]]) } as unknown as Seen;
  const moved = after(item, { do: "move", id: item.id, list: "doing" } as never, seen);
  assert.deepEqual([moved.stands, moved.shipped, moved.in_releases], ["lists", undefined, { f1: "earlier" }]);
  assert.deepEqual(after(item, { do: "state", id: item.id, is: "done" }, seen).in_releases, { f1: "carried" });
  const back = (stands: Item["stands"]) => undo({ do: "releases", id: item.id, add: [], remove: ["f2"] }, seen, { ...seen, byId: new Map([[item.id, { ...item, stands }]]) }, item.id);
  assert.deepEqual(back("lists"), { acts: [{ do: "releases", id: item.id, add: ["f2"], remove: [] }] });
  const then = { ...seen, items: [item], projects: [{ id: "d1", name: "Mooring", releases: [{ id: "f2", name: "1.5" }, { id: "f3", name: "1.6" }] }] } as unknown as Parameters<typeof said>[2];
  assert.equal(said({ do: "releases", id: item.id, add: ["f3"], remove: ["f2"] }, then, then), "7 goes out in 1.6 of Mooring");
  assert.equal(said({ do: "releases", id: item.id, add: [], remove: ["f2"] }, then, then), "7 goes out in 1.5 of Mooring no more");
  assert.deepEqual(back("later"), { not: "What is put off or dropped goes out in no release." });
});
