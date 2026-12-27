// The lines of what waits on the person who reads, while others change it.

import assert from "node:assert/strict";
import { test } from "node:test";
import { follow, linesOf, takenIn, type Asked } from "../src/core/asked.ts";

const on = (...all: string[]): Asked[] => all.map((words) => ({ id: "41", words }));
/** Somebody else's acts one after the other, or with a "!" at its front the person's own: what the lines say after each. */
function told(first: Asked[], ...then: (Asked[] | ["!", Asked[]])[]): string[] {
  let lines = linesOf(first);
  return then.map((step) => {
    const [all, own] = step[0] === "!" ? [step[1] as Asked[], true] : [step as Asked[], false];
    const next = follow(lines, all, () => own);
    lines = next.lines;
    assert.equal(follow(lines, all, () => own).lines, lines, "it comes to rest");
    return [...lines.filter(({ is }) => is !== "gone").map(({ is, words }) => (is === "over" ? "over" : words)), ...(next.news ? [`${next.news} new`] : [])].join(", ");
  });
}

test("other words are read in the same line, and a wait that goes says so in its own", () => {
  assert.deepEqual(told(on("a"), on("b"), [], on("b")), ["b", "over", "b"]);
  assert.deepEqual(told(on("a", "b"), on("b"), on("b", "c")), ["over, b", "over, b, 1 new"]);
  assert.deepEqual(told(on("a", "a"), on("a")), ["a, over"]);
});

test("a new question is news, whatever stood there before", () => {
  assert.deepEqual(told(on("a"), [], on("c")), ["over", "over, 1 new"]);
  assert.deepEqual(told(on("a", "b"), on("c", "d")), ["over, over, 2 new"]);
  assert.deepEqual(told(on("a"), on("a", "c"), [...on("a"), { id: "42", words: "a" }]), ["a, 1 new", "a, 1 new"]);
});

test("what the person does themself is no news, and neither is its undo", () => {
  assert.deepEqual(told(on("a", "b"), ["!", on("b")], ["!", on("a", "b")]), ["b", "a, b"]);
  assert.deepEqual(told(on("a"), ["!", on("a", "mine")]), ["a, mine"]);
  // Somebody else brings back what the person took off.
  assert.deepEqual(told(on("a"), ["!", []], on("a")), ["", "1 new"]);
});

test("what is taken in leaves each line that still waits as it was", () => {
  const before = linesOf([...on("a", "b", "b"), { id: "42", words: "a" }]);
  const now = [{ id: "43", words: "new" }, { id: "42", words: "a" }, ...on("b", "c", "b")];
  const after = takenIn(before, now);
  assert.deepEqual(after.map(({ id, words, is }) => ({ id, words, is })), now.map((one) => ({ ...one, is: "waits" })));
  assert.equal(after[1]!.key, before[3]!.key);
  assert.deepEqual([after[2]!.key, after[4]!.key], [before[1]!.key, before[2]!.key]);
  assert.equal(new Set(after.map(({ key }) => key)).size, 5);
  // Nothing of what is over stays, whoever took it off.
  assert.deepEqual(takenIn(follow(before, [], () => false).lines, []), []);
});

test("a question is itself by its version, whatever it says: one that is answered is over, and the next is news", () => {
  const asks = (...versions: string[]): Asked[] => versions.map((question) => ({ id: "items/41", words: "When?", question }));
  assert.deepEqual(told(asks("a"), [...asks("a"), { id: "items/41", words: "When?" }]), ["When?, 1 new"]);
  assert.deepEqual(told(asks("a"), asks("b")), ["over, 1 new"]);
  assert.deepEqual(told(asks("a", "b"), ["!", asks("b")]), ["When?"]);
  // One's own answer was undone or refused: the question is back in its line, whenever the server says so. Else it is news.
  const { lines } = follow(linesOf(asks("a", "b")), asks("b"), () => true);
  assert.deepEqual(told(asks("a", "b"), ["!", asks("b")], asks("a", "b")), ["When?", "When?, 1 new"]);
  assert.deepEqual(follow(lines, asks("a", "b"), () => false, (question) => question === "a").lines.map(({ is }) => is), ["waits", "waits"]);
});
