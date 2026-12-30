// Which comment waits for the person, and what this browser keeps of what they have seen.

import assert from "node:assert/strict";
import { beforeEach, test } from "node:test";
import { hasOthers, isNoteSeen, isSeen, onOwn, see, seenOf, waitsIn } from "../src/core/own.ts";
import type { Comment, Item, ItemWhole } from "../src/shapes.ts";

const [you, sam] = ["00000000000000aa", "00000000000000bb"];
const said = (by_id: string, text: string, minute: number, session?: string): Comment => ({ at: `2026-12-24T10:${minute}:00Z`, by_id, text, ...(session ? { session } : {}) });
const whole = (comments: Comment[], updated_at = comments.at(-1)?.at ?? "2026-12-24T09:00:00Z"): ItemWhole => ({ id: "b0a2000000000001", comments, updated_at }) as ItemWhole;
const as = (one: ItemWhole): Item => ({ ...one, comments: one.comments.length }) as unknown as Item;

let kept: Map<string, string>;
let isFull: boolean;
let nth = 0;
let whose = "";
beforeEach(() => {
  kept = new Map();
  isFull = false;
  whose = `team ${++nth}`;
  Object.defineProperty(globalThis, "localStorage", { configurable: true, value: {
    getItem: (key: string) => kept.get(key) ?? null,
    setItem: (key: string, value: string) => {
      if (isFull) throw new Error("QuotaExceededError");
      kept.set(key, value);
    },
  } });
});
const isAsRead = () => true;
const waits = (one: ItemWhole) => waitsIn(one.comments, seenOf(whose)[one.id], you)?.text;

test("in a browser that has no mark, what waits is what nobody answered", () => {
  assert.equal(waits(whole([])), undefined);
  assert.equal(waits(whole([said(sam, "One", 10), said(sam, "Two", 11)])), "Two");
  assert.equal(waits(whole([said(sam, "One", 10), said(you, "Answered", 11)])), undefined);
  assert.equal(waits(whole([said(you, "Mine", 10), said(sam, "One", 11)])), "One");
  assert.equal(waits(whole([said(sam, "One", 10), said(you, "Half done", 11, "worker")])), "One", "a session of theirs answers nothing");
  assert.equal(waits(whole([said(you, "Half done", 11, "worker")])), undefined, "and asks nothing");
});

test("what the person wrote on Trello is no news to them, and what somebody else did there is", () => {
  const people = [{ id: you, name: "Kim", elsewhere: [{ tool: "trello", id: "k1" }] }];
  const there = (by: string, text: string, minute: number): Comment => ({ ...said("", text, minute), theirs: { tool: "trello", id: text, by } });
  const last = (...comments: Comment[]) => waitsIn(comments, undefined, you, people)?.text;
  assert.equal(last(there("k1", "Mine", 10)), undefined);
  assert.equal(last(there("k1", "Mine", 10), there("m1", "Mira's", 11)), "Mira's");
  assert.equal(last(there("m1", "Mira's", 10), there("k1", "Answered", 11)), undefined);
  // The row counts what was theirs there as theirs, and so does what is kept of a work item that was opened.
  const opened = whole([there("k1", "Mine", 10), there("m1", "Mira's", 11)]);
  see(whose, [opened], you, isAsRead, people);
  const row = (comments: number) => ({ comments, commented: { [you]: 1 } });
  assert.equal(hasOthers(row(2), seenOf(whose)[opened.id], you), false);
  assert.equal(hasOthers(row(3), seenOf(whose)[opened.id], you), true);
});

test("a comment that was changed or deleted on Trello is no new one", () => {
  const there = (more: object, text = "Mira's"): Comment => ({ ...said("", text, 10), theirs: { tool: "trello", id: "c1", by: "m1", ...more } });
  const opened = whole([there({})]);
  assert.equal(waits(opened), "Mira's");
  see(whose, [opened], you, isAsRead);
  assert.equal(waits(whole([there({}, "In other words")], opened.updated_at)), undefined);
  assert.equal(waitsIn([there({ deleted: true }, "")], undefined, you), undefined);
});

test("what was seen waits no longer, and one that comes in between the others does", () => {
  const before = whole([said(sam, "One", 10), said(you, "Answered", 20)]);
  see(whose, [before], you, isAsRead);
  assert.equal(isSeen(as(before), seenOf(whose)[before.id]), true);
  const late = whole([said(sam, "Written offline", 5), ...before.comments], before.updated_at);
  assert.equal(isSeen(as(late), seenOf(whose)[late.id]), false);
  assert.equal(waits(late), "Written offline");
});

test("a comment of the person's own that was refused hides nobody's", () => {
  const [one, mine] = [said(sam, "One", 10), said(you, "Refused", 11)];
  const before = whole([one]);
  see(whose, [before], you, isAsRead);
  see(whose, [whole([one, mine], before.updated_at)], you, () => false);
  const late = whole([said(sam, "Written offline", 5), one], before.updated_at);
  assert.equal(isSeen(as(late), seenOf(whose)[late.id]), false, "as many as were shown, at the same time");
  assert.equal(waits(late), "Written offline");
  const next = whole([one, said(sam, "Two", 12)]);
  assert.equal(isSeen(as(next), seenOf(whose)[next.id]), false);
  assert.equal(waits(next), "Two");
});

test("room is held for what others wrote, and what the person's sessions write is read all the same", () => {
  const row = (comments: Comment[]) => ({ ...as(whole(comments)), commented: { [you]: comments.filter(({ by_id }) => by_id === you).length } });
  const [asked, done] = [said(sam, "One", 10), said(you, "Done", 11, "worker")];
  const seen = () => seenOf(whose)["b0a2000000000001"];
  assert.deepEqual([hasOthers(row([done]), seen(), you), hasOthers(row([asked]), seen(), you)], [false, true]);
  see(whose, [whole([asked])], you, isAsRead);
  const more = row([asked, done]);
  assert.deepEqual([hasOthers(more, seen(), you), isSeen(more, seen())], [false, false]);
  assert.equal(hasOthers(row([asked, done, said(sam, "Two", 12)]), seen(), you), true);
  // Whoever has answered, in another browser too, has nothing that waits; their session has not answered for them.
  const answered = (by: string) => ({ ...row([asked, said(sam, "Two", 12), said(you, "Yes", 13)]), answered_by: by });
  assert.deepEqual([hasOthers(answered(you), undefined, you), hasOthers(answered(sam), undefined, you)], [false, true]);
  // A comment of nobody known turns out to be the person's, and one is new: as many as before, and it is read.
  const unknown = { at: "2026-12-24T10:09:00Z", text: "From before" };
  see(whose, [whole([unknown, asked])], you, isAsRead);
  const next = whole([{ ...unknown, by_id: you }, asked, said(sam, "Two", 12)]);
  assert.equal(isSeen(as(next), seen()), false);
  assert.equal(waits(next), "Two");
});

test("who wrote a comment can be said later, and it was seen all the same", () => {
  const [asked, answered] = [said(sam, "One", 10), said(you, "Answered", 11)];
  see(whose, [whole([{ at: asked.at, by: "sam", text: asked.text }, answered])], you, isAsRead);
  assert.equal(waits(whole([asked, answered], "2026-12-24T11:00:00Z")), undefined);
});

test("a tab that is behind takes back nothing, and two of them come to rest", () => {
  const old = whole([said(sam, "One", 10)]);
  const now = whole([said(sam, "One", 10), said(sam, "Two", 11)]);
  see(whose, [now], you, isAsRead);
  see(whose, [old], you, isAsRead);
  assert.equal(waits(now), undefined);
  let told = 0;
  const end = onOwn(() => told++);
  for (const one of [now, old, now, old]) see(whose, [one], you, isAsRead);
  end();
  assert.equal(told, 0);
});

test("in a browser that keeps nothing more, it holds for as long as the page is open, and is not told for ever", () => {
  const [one, other] = [whole([said(sam, "One", 10)]), { ...whole([said(sam, "Two", 11)]), id: "b0a2000000000002" }];
  see(whose, [whole([said(sam, "Before", 5)])], you, isAsRead);
  isFull = true;
  let told = 0;
  const end = onOwn(() => told++);
  for (let round = 0; round < 3; round++) for (const each of [one, other]) see(whose, [each], you, isAsRead);
  end();
  assert.equal(told, 2);
  assert.deepEqual([waits(one), waits(other)], [undefined, undefined]);
});

test("no text and no person is kept, and what this app did not write is passed over", () => {
  const one = whole([said(sam, "Which address?", 10)]);
  see(whose, [one], you, isAsRead);
  const written = [...kept.values()].join();
  for (const not of ["address", sam, you]) assert.ok(!written.includes(not), not);
  for (const bad of ["{", "null", "7", '{"b0a2000000000001":5}', '{"b0a2000000000001":{"comments":1}}']) {
    whose = `team ${++nth}`;
    kept.set(`brigade-seen ${whose}`, bad);
    assert.equal(waits(one), "Which address?");
  }
});

test("two decisions of one moment, which have no text of their own, are two", () => {
  const made = (version: string): Comment => ({ ...said(sam, "", 10, "worker"), decision: { version, kind: "decision", question: "Which colour?" } });
  see(whose, [whole([made("0000000a")])], you, isAsRead);
  assert.equal(waitsIn([made("0000000a")], seenOf(whose)["b0a2000000000001"], you), undefined);
  assert.equal(waitsIn([made("0000000a"), made("0000000b")], seenOf(whose)["b0a2000000000001"], you)?.decision?.version, "0000000b");
});

test("a comment that is for the person is no comment that waits, and is new until its work item was opened", () => {
  const note: Comment = { ...said(sam, "For you", 10), version: "0000001f", for_id: you };
  const one = whole([note]);
  const row = { ...as(one), notes: { [you]: [{ version: "0000001f", at: note.at, by_id: sam }] } };
  const seen = () => seenOf(whose)[one.id];
  assert.deepEqual([waits(one), hasOthers(row, seen(), you), isNoteSeen(seen(), "0000001f")], [undefined, false, false]);
  // Home looked through its comments, and nobody opened it.
  see(whose, [one], you, isAsRead, [], false);
  assert.deepEqual([isSeen(row, seen()), isNoteSeen(seen(), "0000001f")], [true, false]);
  see(whose, [one], you, isAsRead);
  assert.equal(isNoteSeen(seen(), "0000001f"), true);
  // What they write to themselves is their word all the same, and answers what stood before it.
  assert.equal(waits(whole([said(sam, "Which one?", 13), { ...said(you, "Look on Monday", 14), version: "00000021", for_id: you }])), undefined);
  // One for somebody else is a comment like any other.
  assert.equal(waits(whole([{ ...note, version: "00000020", for_id: sam }, said(sam, "Two", 12)])), "Two");
});
