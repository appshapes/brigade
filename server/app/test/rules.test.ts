// The rules of the look: what a page looks like is said once, in `src/tokens.css`, and every page uses that.

import assert from "node:assert/strict";
import { readdir, readFile } from "node:fs/promises";
import { describe, test } from "node:test";

const src = new URL("../src/", import.meta.url);
const bare = async (name: string) => (await readFile(new URL(name, src), "utf8")).replace(/\/\*[^]*?\*\//g, (comment) => comment.replace(/[^\n]/g, " "));
const named = await bare("tokens.css");
// `first.css` is not among them: a browser that knows no named value reads it too, and it says so itself.
const styles = await Promise.all(["app.css", "mark.css", "door/door.css", "door/page.css"].map(async (name) => ({ name, text: await bare(name) })));
const rest = styles.map(({ text }) => text).join("\n");
const css = `${named}\n${rest}`;
const pages = await Promise.all(
  (await readdir(src, { recursive: true })).filter((name) => name.endsWith(".tsx")).map(async (name) => ({ name, text: await readFile(new URL(name, src), "utf8") })),
);

/** The lines below the named values in which something is said that has a name there, or has to have one. */
const found = (what: RegExp, but?: RegExp): string[] =>
  styles.flatMap(({ name, text }) =>
    text.split("\n").flatMap((line, at) => (/^@font-face /.test(line) ? [] : [...line.matchAll(what)].filter(([one]) => !but?.test(one)).map(([one]) => `${name}:${at + 1}: ${one}`))));

// The names CSS has for colours.
const NAMES = new RegExp(`(?<![-\\w.#])(?:${(
  "aliceblue antiquewhite aqua aquamarine azure beige bisque black blanchedalmond blue blueviolet brown burlywood " +
  "cadetblue chartreuse chocolate coral cornflowerblue cornsilk crimson cyan darkblue darkcyan darkgoldenrod " +
  "darkgray darkgreen darkgrey darkkhaki darkmagenta darkolivegreen darkorange darkorchid darkred darksalmon " +
  "darkseagreen darkslateblue darkslategray darkslategrey darkturquoise darkviolet deeppink deepskyblue dimgray " +
  "dimgrey dodgerblue firebrick floralwhite forestgreen fuchsia gainsboro ghostwhite gold goldenrod gray green " +
  "greenyellow grey honeydew hotpink indianred indigo ivory khaki lavender lavenderblush lawngreen lemonchiffon " +
  "lightblue lightcoral lightcyan lightgoldenrodyellow lightgray lightgreen lightgrey lightpink lightsalmon " +
  "lightseagreen lightskyblue lightslategray lightslategrey lightsteelblue lightyellow lime limegreen linen magenta " +
  "maroon mediumaquamarine mediumblue mediumorchid mediumpurple mediumseagreen mediumslateblue mediumspringgreen " +
  "mediumturquoise mediumvioletred midnightblue mintcream mistyrose moccasin navajowhite navy oldlace olive " +
  "olivedrab orange orangered orchid palegoldenrod palegreen paleturquoise palevioletred papayawhip peachpuff peru " +
  "pink plum powderblue purple rebeccapurple red rosybrown royalblue saddlebrown salmon sandybrown seagreen " +
  "seashell sienna silver skyblue slateblue slategray slategrey snow springgreen steelblue tan teal thistle tomato " +
  "turquoise violet wheat white whitesmoke yellow yellowgreen"
).split(" ").join("|")})(?![-\\w])`, "gi");

describe("nothing but the named values says", () => {
  // A person's or a tag's own hue is the one colour that is reckoned.
  test("a colour by its name", () => assert.deepEqual(found(NAMES), []));
  test("a colour", () => assert.deepEqual(found(/#[0-9a-f]{3,8}\b|\b(?:rgba?|hsla?|oklch|oklab|lab|lch)\([^)]*\)?\)/gi, /var\(--hue\)/), []));
  test("a size, a weight or a kind of type", () =>
    assert.deepEqual(found(/\bfont(?:-size|-weight|-family)?:\s*[^;}]+/g, /^font(?:-size|-weight|-family)?:\s*(?:var\(--[a-z-]+\)(?:\/[\d.]+)?\s*)+$|: inherit$/), []));
  test("a corner", () => assert.deepEqual(found(/\bborder(?:-[a-z]+)*-radius:\s*[^;}]+/g, /^border(?:-[a-z]+)*-radius:\s*(?:(?:var\(--(?:round|pill)[a-z-]*\)|0|50%)\s*)+$/), []));
  test("a shadow that is no line", () =>
    assert.deepEqual(found(/\bbox-shadow:\s*[^;}]+/g, /^box-shadow:\s*(?:none|var\(--(?:rests|lies|floats)\)|(?:inset )?(?:-?[\d.]+(?:px)? ){2}0(?: [\d.]+px)? (?:var\(--[a-z-]+\)|color-mix\(.*))$/), []));
  test("a filter, which can draw a shadow or a colour", () => assert.deepEqual(found(/\b(?:backdrop-)?filter:\s*[^;}]+/g, /^$/), []));
  test("how long something takes", () => assert.deepEqual(found(/\b[\d.]+m?s\b/g, /^0s$/), []));
});

test("every named value is used, and every one that is used has a name", () => {
  const names = new Set([...named.matchAll(/^\s*(--[a-z-]+):/gm)].map(([, name]) => name!));
  const used = new Set([...css.matchAll(/var\((--[a-z-]+)/g)].map(([, name]) => name!));
  for (const said of ["--hue", "--lists", "--at", "--all"]) used.delete(said); // By the page.
  assert.deepEqual([...names].filter((name) => !used.has(name)), []);
  assert.deepEqual([...used].filter((name) => !names.has(name) && !rest.includes(`${name}:`)), []);
});

test("no page has a control of the browser's own look, or says how something looks", () => {
  for (const { name, text } of pages) {
    // What chooses a file is hidden, and a button of the page's own opens it.
    assert.deepEqual([...text.matchAll(/<(?:select|details|datalist)\b|<input[^>]*? type="(?!(?:text|search|checkbox|radio)"|file" hidden)[^"]*"/g)].map(([one]) => `${name}: ${one}`), []);
    const drawn = [...text.matchAll(/\b(?:fill|stroke|color|stopColor)="([^"]*)"/g)].map(([, colour]) => colour!);
    assert.deepEqual(drawn.filter((colour) => !/^(?:none|currentColor|var\(--[a-z-]+\))$/.test(colour)), [], name);
    assert.deepEqual([...text.matchAll(/style=(?!\{\{).{0,20}/g)].map(([one]) => `${name}: ${one}`), []);
    // A place that is reckoned, how large a file's picture is drawn, and the hue of a name, are all that a page says itself.
    const styles = [...text.matchAll(/style=\{\{([^}]*\}?)/g)].map(([, style]) => style!.trim());
    assert.deepEqual(styles.filter((style) => !/^(?:height: |width: |transform: |"--hue": |"--lists": |"--at": |"--all": )/.test(style)), [], name);
  }
});

test("what a page shows before its script does anything has names of its own, because the board has these rules as well", async () => {
  const first = new Set([...(await bare("first.css")).matchAll(/(?:^|,|[{}])\s*\.([a-z-]+)/gm)].map(([, name]) => name!));
  assert.deepEqual([...first], ["old", "unopened"]);
  // `?.old` is a part of an answer, and no name of a rule.
  const names = new RegExp(`(?<!\\?)\\.(?:${[...first].join("|")})(?![\\w-])|className="[^"]*\\b(?:${[...first].join("|")})\\b`);
  for (const { name, text } of [...styles, ...pages]) assert.doesNotMatch(text, names, name);
});

test("what an old browser reads has nothing in it that it would not know", async () => {
  const [before] = (await bare("first.css")).split("@supports");
  assert.doesNotMatch(before!, /var\(|light-dark|oklch|color-mix|&|@layer/);
});
