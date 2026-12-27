// What the page reads of the board, with no page.

import assert from "node:assert/strict";
import { test } from "node:test";
import { marked } from "../src/core/view.ts";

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
