// What the page says of a question, its answer and a decision, which stand among the comments with no text of their own.

import assert from "node:assert/strict";
import { test } from "node:test";
import { textOf } from "../src/core/decided.ts";
import { withWait } from "../src/core/view.ts";
import type { Comment, Decision, Item, Wait } from "../src/shapes.ts";

const of = (decision: Decision): Comment => ({ at: "2026-12-25T10:00:00Z", by: "Alice", text: "", decision });

test("each kind says itself, and names the question it is of", () => {
  const asked = of({
    version: "0000000a", kind: "question", question: "Which colour?", of: "Bob", by: "2027-01-04", reads: "answered",
    options: [{ text: "Blue", why: "it reads well", recommended: true }, { text: "Green" }],
  });
  const answered = of({ version: "0000000b", kind: "answer", to: "0000000a", given_by: "Bob", options: [{ text: "Blue", recommended: true }, { text: "Green", chosen: true }] });
  const made = of({ version: "0000000c", kind: "decision", question: "How soon?", answer: "In spring.", by_session: true, reads: "replaced", links: ["docs/a.md"] });
  const withdrawn = of({ version: "0000000d", kind: "withdrawn", to: "0000000a", why: "Needed no longer." });
  const lost = of({ version: "0000000e", kind: "taken_back", to: "0000ffff" });
  const all = [asked, answered, made, withdrawn, lost];
  assert.deepEqual(all.map((one) => textOf(one, all)), [
    "**Asked Bob:** Which colour?\n\n- Blue (recommended): it reads well\n- Green\n\nAn answer is needed by 2027-01-04.",
    "**Answered by Bob:** Which colour?\n\n- Blue (turned down, recommended)\n- Green (chosen)",
    "**Decided by a session:** How soon?\n\nIn spring.\n\nSomething else was decided since.\n\ndocs/a.md",
    "**Withdrew the question:** Which colour?\n\nNeeded no longer.",
    "**Took back what was decided.**",
  ]);
  assert.equal(textOf({ at: "2026-12-25T10:00:00Z", text: "Words." }, all), "Words.");
});

test("a question somebody is asked takes no room among what an item waits on", () => {
  const asked: Wait = { member: "Bob", question: "0000000a" };
  const item = { state: "open", stands: "lists", waits_on: [asked, { member: "Pat", for: "a yes" }] } as Item;
  const on = withWait({ byId: new Map(), projects: [], limits: { waits: 2 } } as never, item, { member: "Kim", for: "a word" });
  assert.deepEqual(on, [asked, { member: "Pat", for: "a yes" }, { member: "Kim", for: "a word" }]);
});
