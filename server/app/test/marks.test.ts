import assert from "node:assert/strict";
import { test } from "node:test";
import { read, spans, unwrapped, type Block, type Entry, type Span } from "../src/core/marks.ts";
import { after } from "../src/page/caret.ts";

test("what people write is read as they mean it", () => {
  const words: [string, Span[]][] = [
    ["a **b** c", ["a ", { is: "strong", spans: ["b"] }, " c"]],
    ["*a* _b_ ~~c~~", [{ is: "em", spans: ["a"] }, " ", { is: "em", spans: ["b"] }, " ", { is: "struck", spans: ["c"] }]],
    ["**a `b` c**", [{ is: "strong", spans: ["a ", { is: "code", text: "b" }, " c"] }]],
    ["snake_case_name, 2 * 3 * 4", ["snake_case_name, 2 * 3 * 4"]],
    ["`a **b**` c", [{ is: "code", text: "a **b**" }, " c"]],
    ["\\*a\\*", ["*", "a", "*"]],
    ["[a](https://example.com/b)", [{ is: "link", to: "https://example.com/b", spans: ["a"] }]],
    ["(see https://example.com/b).", ["(see ", { is: "link", to: "https://example.com/b", spans: ["https://example.com/b"] }, ")."]],
    ["as work item 12 says", ["as ", { is: "item", number: 12, text: "work item 12" }, " says"]],
    ["an ** open end", ["an ** open end"]],
  ];
  for (const [text, want] of words) assert.deepEqual(spans(text), want, text);
});

test("nothing but http and https is a link, and HTML is text", () => {
  for (const text of [
    "[a](javascript:alert(1))", "[a](data:text/html,b)", "[a](//example.com)", "![a](file:///etc/passwd)", "[a](/app/)",
    "<img src=x onerror=alert(1)>", "<script>alert(1)</script>",
  ]) {
    const flat = JSON.stringify(read(text));
    assert.ok(!flat.includes('"link"'), `${text}: ${flat}`);
    assert.deepEqual(read(text), [{ is: "text", lines: [[text]] }]);
  }
});

test("lines that were broken at a width are one, and those that mean something stay", () => {
  const wrapped = "Brigade 1.0 keeps\na text.\n\n## New\n- **One thing\n  that is bold** and [a\n  link](https://example.com/a)\n  - Within\n    it\n- Two\n\n  Its own paragraph,\n  wrapped too\n1. Three\n\n"
    + "```\na\n  b\n```\nafter\nthat\n\nl | m\n--- | ---\nn | o\np | q\n\nA break  \nthat was meant\\\nand another\n\n---\nEnd";
  const one = "Brigade 1.0 keeps a text.\n\n## New\n- **One thing that is bold** and [a link](https://example.com/a)\n  - Within it\n- Two\n\n  Its own paragraph, wrapped too\n1. Three\n\n"
    + "```\na\n  b\n```\nafter that\n\nl | m\n--- | ---\nn | o\np | q\n\nA break  \nthat was meant\\\nand another\n\n---\nEnd";
  assert.equal(unwrapped(wrapped), one);
  assert.equal(unwrapped(one), one);
});

test("blocks", () => {
  const text = "# A\n\nb\nc\n\n- d\n  - e\n- [x] f\n\n1. g\n2. h\n\n```\ni *j*\n```\n> k\n\n---\n\n| l | m |\n| --- | --- |\n| n | o |";
  const kinds = read(text).map(({ is }) => is);
  assert.deepEqual(kinds, ["heading", "text", "list", "list", "code", "quote", "rule", "table"]);
  const [, lines, list] = read(text) as [Block, Extract<Block, { is: "text" }>, Extract<Block, { is: "list" }>];
  assert.equal(lines.lines.length, 2);
  assert.equal(list.entries.length, 2);
  assert.equal(list.entries[0]!.blocks[0]!.is, "list");
  assert.equal(list.entries[1]!.done, true);
});

test("each part knows the line it begins on, when that is asked for", () => {
  const text = "# A\n\nb\nc\n\n- d\n  - e\n\n    f\n- [x] g\n\n```\ni\n```\n> k\n> - l\n\n| m |\n| --- |\n| n |";
  const lines = text.split("\n");
  let parts = 0;
  const look = (part: Block | Entry): void => {
    if ("line" in part) {
      parts++;
      const word = /"([A-Za-z])"/.exec(JSON.stringify(part))![1]!;
      assert.ok(lines[part.line!]!.includes(word), `${word} on ${part.line}: ${lines[part.line!]}`);
    }
    for (const inner of "entries" in part ? part.entries : "blocks" in part ? part.blocks : []) look(inner);
  };
  read(text, true).forEach(look);
  assert.equal(parts, 10);
  assert.ok(!JSON.stringify(read(text)).includes('"line"'));
});

test("the cursor's place in a line comes after the words before it", () => {
  const cases: [string, string, string][] = [
    ["plain words here", "plain wo", "plain wo|rds here"],
    ["## A heading", "A he", "## A he|ading"],
    ["- [x] done **with** it", "done with", "- [x] done **with|** it"],
    ["see [the page](https://a.example/b) now", "see the page n", "see [the page](https://a.example/b) n|ow"],
    ["12. `a_b` and", "", "12. |`a_b` and"],
    ["> quoted text", "quoted", "> quoted| text"],
    ["", "", "|"],
  ];
  for (const [line, before, want] of cases) {
    const at = after(line, before);
    assert.equal(`${line.slice(0, at)}|${line.slice(at)}`, want);
  }
  assert.equal(after("  - code", "  - c", true), 5);
});

test("no word of a text is lost", () => {
  const text = "- a\n\n  b\n- c\nd\n\n   e\n1. f\n\n\n   g\n> h\ni | j\n--- | ---\nk | l";
  const flat = JSON.stringify(read(text));
  for (const word of "abcdefghijkl") assert.ok(flat.includes(`"${word}"`), `${word} in ${flat}`);
});

test("three backticks that end on their line are code within a text", () => {
  assert.deepEqual(read("```make test``` fails on CI\n\nPlease look at it."), [
    { is: "text", lines: [[{ is: "code", text: "make test" }, " fails on CI"]] },
    { is: "text", lines: [["Please look at it."]] },
  ]);
  assert.deepEqual(read("```sh\n``` no end\n````\nafter"), [{ is: "code", text: "``` no end" }, { is: "text", lines: [["after"]] }]);
});

test("the longest hostile text is read in time that grows with its length and no faster", () => {
  const most = 65_536;
  const hostile = [
    "[", "[a](", "[a](b", "*", "**", "**a ", "*a", "_a ", "~~", "`", "``a", "` ", "\\", "> ", "- ", "  - a\n", " ", "|", "- |",
    "a|b\n", "https://", "http://a.b/(", "work item 1", "work item ", "#", "# ", "1. a\n", "1. a\n\n", "- a\n\n", "```\n", "~~~\na\n", "```a``` ",
    "![a](file:", "![a](https://trello.com/1/cards/", "\n", "* * ", "-", "=", "[]()", "**a** ", "[a](https://b.c) ", "|-", "\t",
  ];
  const nested = Array.from({ length: 360 }, (_, at) => `${" ".repeat(at)}- a`).join("\n");
  // The time that this thread had the processor. The clock counts what other programs do meanwhile, and the process's own time
  // what the engine does beside it: compiling, and clearing memory.
  const took = (text: string) => {
    const start = process.threadCpuUsage();
    read(text);
    const { user, system } = process.threadCpuUsage(start);
    return (user + system) / 1000;
  };
  // The first times, the engine is still at work on the reader itself.
  const quickest = (text: string) => Math.min(...Array.from({ length: 8 }, () => took(text)));
  for (const piece of [...hostile, nested, "`".repeat(60_000) + "a`", ">".repeat(300) + "\n", "> ".repeat(300) + "a\n"]) {
    const text = piece.repeat(Math.ceil(most / piece.length)).slice(0, most);
    const [part, whole] = [quickest(text.slice(0, most / 8)), quickest(text)];
    const name = JSON.stringify(piece.slice(0, 20));
    // Eight times the text takes about eight times as long, and 64 times when each place looks through all of it. Below
    // 20 ms there is nothing to tell apart.
    assert.ok(whole < 20 || whole < part * 30, `${name}: ${part.toFixed(1)} ms, then ${whole.toFixed(1)} ms`);
  }
});
