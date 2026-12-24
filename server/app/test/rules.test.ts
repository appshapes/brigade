// The rules of the look: what a page looks like is said once, in the first block of `src/app.css`, and every page uses that.

import assert from "node:assert/strict";
import { readdir, readFile } from "node:fs/promises";
import { describe, test } from "node:test";

const src = new URL("../src/", import.meta.url);
const css = (await readFile(new URL("app.css", src), "utf8")).replace(/\/\*[^]*?\*\//g, (comment) => comment.replace(/[^\n]/g, " "));
const end = css.indexOf("\n}");
const [named, rest] = [css.slice(0, end), css.slice(end)];
const before = css.slice(0, end).split("\n").length;
const pages = await Promise.all(
  (await readdir(src, { recursive: true })).filter((name) => name.endsWith(".tsx")).map(async (name) => ({ name, text: await readFile(new URL(name, src), "utf8") })),
);

/** The lines below the named values in which something is said that has a name there, or has to have one. */
const found = (what: RegExp, but?: RegExp): string[] =>
  rest.split("\n").flatMap((line, at) => [...line.matchAll(what)].filter(([one]) => !but?.test(one)).map(([one]) => `app.css:${before + at}: ${one}`));

describe("nothing but the named values says", () => {
  // A person's or a tag's own hue is the one colour that is reckoned.
  test("a colour", () => assert.deepEqual(found(/#[0-9a-f]{3,8}\b|\b(?:rgba?|hsla?|oklch|oklab|lab|lch)\([^)]*\)?\)/gi, /var\(--hue\)/), []));
  test("a size, a weight or a kind of type", () =>
    assert.deepEqual(found(/\bfont(?:-size|-weight|-family)?:\s*[^;}]+/g, /^font(?:-size|-weight|-family)?:\s*(?:var\(--[a-z-]+\)(?:\/[\d.]+)?\s*)+$|: inherit$/), []));
  test("a corner", () => assert.deepEqual(found(/\bborder-radius:\s*[^;}]+/g, /^border-radius:\s*(?:(?:var\(--(?:round|pill)[a-z-]*\)|0|50%)\s*)+$/), []));
  test("a shadow that is no line", () =>
    assert.deepEqual(found(/\bbox-shadow:\s*[^;}]+/g, /^box-shadow:\s*(?:none|var\(--(?:rests|lies|floats)\)|(?:inset )?(?:-?[\d.]+(?:px)? ){2}0(?: [\d.]+px)? (?:var\(--[a-z-]+\)|color-mix\(.*))$/), []));
  test("how long something takes", () => assert.deepEqual(found(/\b[\d.]+m?s\b/g, /^0s$/), []));
});

test("every named value is used, and every one that is used has a name", () => {
  const names = new Set([...named.matchAll(/^\s*(--[a-z-]+):/gm)].map(([, name]) => name!));
  const used = new Set([...css.matchAll(/var\((--[a-z-]+)/g)].map(([, name]) => name!));
  for (const said of ["--hue", "--lists"]) used.delete(said); // By the page.
  assert.deepEqual([...names].filter((name) => !used.has(name)), []);
  assert.deepEqual([...used].filter((name) => !names.has(name) && !rest.includes(`${name}:`)), []);
});

test("no page has a control of the browser's own look, or says how something looks", () => {
  for (const { name, text } of pages) {
    assert.deepEqual([...text.matchAll(/<select\b|<details\b|type="(?:date|color|range|number)"/g)].map(([one]) => `${name}: ${one}`), []);
    // A place that is reckoned, and the hue of a name, are all that a page says itself.
    const styles = [...text.matchAll(/style=\{\{([^}]*\}?)/g)].map(([, style]) => style!.trim());
    assert.deepEqual(styles.filter((style) => !/^(?:height: |transform: |"--hue": |"--lists": )/.test(style)), [], name);
  }
});
