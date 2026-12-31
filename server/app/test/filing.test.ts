// What the page knows of files, with no page: what goes up of a photo, what a text says of a file, and what an act does to a work item.

import assert from "node:assert/strict";
import { test } from "node:test";
import { after, said, undo, wired, type Act, type Seen } from "../src/core/acts.ts";
import { inBytes, nameIn, opens, shownIn, type Added } from "../src/core/files.ts";
import { inShort, read, spans } from "../src/core/marks.ts";
import { isHeic, mayShowPlace, NoPicture, withoutPlace } from "../src/core/photo.ts";
import { standIn } from "../standin/server.ts";
import type { Item, ItemWhole } from "../src/shapes.ts";

const ascii = (text: string): number[] => [...text].map((one) => one.charCodeAt(0));
/** A part of a JPEG, with its length before it. */
const part = (mark: number, bytes: number[]): number[] => [0xff, mark, (bytes.length + 2) >> 8, (bytes.length + 2) & 255, ...bytes];
/** What a camera writes: which side is up, and where it was. */
const camera = (side: number): number[] =>
  part(0xe1, [...ascii("Exif\0\0"), ...ascii("II"), 42, 0, 8, 0, 0, 0, 2, 0, 0x12, 1, 3, 0, 1, 0, 0, 0, side, 0, 0, 0, 0x25, 0x88, 4, 0, 1, 0, 0, 0, 99, 0, 0, 0, 0, 0, 0, 0, ...ascii("48.2082 N")]);
const jfif = part(0xe0, [...ascii("JFIF\0"), 1, 1, 0, 0, 1, 0, 1, 0, 0]);
const colours = part(0xe2, [...ascii("ICC_PROFILE\0"), 1, 1, 7, 7]);
const size = part(0xc0, [8, 0, 40, 0, 30, 1, 1, 17, 0]);
// In the picture's own bytes an 0xff has a nought or one of the marks between two parts behind it.
const picture = [...part(0xda, [1, 1, 0, 0, 63, 0]), 5, 0xff, 0, 6, 0xff, 0xd3, 7];
const jpeg = (...parts: number[][]): Uint8Array<ArrayBuffer> => Uint8Array.from([0xff, 0xd8, ...parts.flat(), 0xff, 0xd9]);

test("a photo goes up without where and when it was taken, and as it stands and in its colours", () => {
  const taken = jpeg(jfif, camera(6), part(0xe1, ascii("http://ns.adobe.com/xap/1.0/ 48.2082")), part(0xed, ascii("Vienna")), colours, part(0xfe, ascii("by Kim")), size, picture);
  const whole = Uint8Array.from([...taken, ...taken]);
  const goes = withoutPlace(whole);
  const words = String.fromCharCode(...goes);
  for (const gone of ["48.2082", "Vienna", "Kim", "adobe"]) assert.ok(!words.includes(gone), gone);
  const side = part(0xe1, [...ascii("Exif\0\0"), ...ascii("MM"), 0, 42, 0, 0, 0, 8, 0, 1, 1, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0, 0, 0, 0, 0]);
  assert.deepEqual([...goes], [...jpeg(side, jfif, colours, size, picture)]);
  // Nothing more is taken out of it, and one that stands as it is says nothing of it.
  assert.deepEqual(withoutPlace(goes), goes);
  assert.deepEqual([...withoutPlace(jpeg(camera(1), size, picture))], [...jpeg(size, picture)]);
});

test("a file that is no photo goes up as it is, half of one as far as it goes, and one whose parts cannot be told apart not at all", () => {
  for (const bytes of [[], [0xff], ascii("a line"), ascii("GIF89a")]) {
    const file = Uint8Array.from(bytes);
    assert.deepEqual(withoutPlace(file), file);
  }
  const whole = jpeg(jfif, camera(3), size, picture);
  const drawnFrom = whole.length - picture.length - 2 + 4;
  for (let end = 3; end <= whole.length; end++) {
    const cut = whole.slice(0, end);
    if (end < drawnFrom) assert.throws(() => withoutPlace(cut), NoPicture, String(end));
    else assert.ok(!String.fromCharCode(...withoutPlace(cut)).includes("48.2082"));
  }
  // What stands between two parts is of neither, and every browser draws the picture all the same.
  const strays = Uint8Array.from([0xff, 0xd8, ...jfif, 9, 0xff, 0, ...camera(1), 0xff, ...size, 0, ...picture, 0xff, 0xd9]);
  assert.deepEqual([...withoutPlace(strays)], [...jpeg(jfif, size, picture)]);
  // Nor does one that has no length take the part behind it for its own.
  for (const mark of [0x01, 0xd0, 0xd7]) assert.deepEqual([...withoutPlace(jpeg(jfif, [0xff, mark], camera(1), size, picture))], [...jpeg(jfif, size, picture)]);
  assert.throws(() => withoutPlace(jpeg([0xff, 0xd8], camera(1), size, picture)), NoPicture);
});

test("a PNG and a WebP go up without what a camera or a program wrote into them", () => {
  const long = (size: number, isLittle = false) => { const all = [size >>> 24, (size >> 16) & 255, (size >> 8) & 255, size & 255]; return isLittle ? all.reverse() : all; };
  const of = (kind: string, bytes: number[]) => [...long(bytes.length), ...ascii(kind), ...bytes, 1, 2, 3, 4];
  const png = (...parts: number[][]) => Uint8Array.from([0x89, ...ascii("PNG\r\n\x1a\n"), ...parts.flat()]);
  const [head, colour, drawn, end] = [of("IHDR", [0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0]), of("iCCP", [7]), of("IDAT", [5, 6]), of("IEND", [])];
  const place = ascii("48.2082 N");
  assert.deepEqual([...withoutPlace(png(head, of("eXIf", place), colour, of("iTXt", place), of("tEXt", place), drawn, of("tIME", [1]), end, place))], [...png(head, colour, drawn, end)]);
  assert.throws(() => withoutPlace(png(head, of("eXIf", place))), NoPicture);
  const riff = (kind: string, bytes: number[]) => [...ascii(kind), ...long(bytes.length, true), ...bytes, ...(bytes.length % 2 ? [0] : [])];
  const webp = (...parts: number[][]) => Uint8Array.from([...ascii("RIFF"), ...long(4 + parts.flat().length, true), ...ascii("WEBP"), ...parts.flat()]);
  assert.deepEqual([...withoutPlace(webp(riff("VP8X", [0x3c, 0, 0, 0, 1, 0, 0, 1, 0, 0]), riff("VP8 ", [1, 2, 3]), riff("EXIF", place), riff("XMP ", place)))], [...webp(riff("VP8X", [0x30, 0, 0, 0, 1, 0, 0, 1, 0, 0]), riff("VP8 ", [1, 2, 3]))]);
});

test("a picture or a film of a kind that nothing is taken out of is told of, whatever is in it", () => {
  const box = (kind: string, words = "") => ["\0\0\0", String.fromCharCode(8 + words.length), kind, words].join("");
  const may = (bytes: string, name = "a", type = "") => mayShowPlace(Uint8Array.from(ascii(bytes)), name, type);
  // Some go by what the browser calls them, some by their first characters, and some by their names.
  for (const [bytes, name, type] of [
    ["abcd", "a", "video/mp4"], ["abcd", "a", "image/bmp"], ["GIF89a", "a.gif", "image/gif"], [box("ftyp", "isom")], [box("free") + box("moov")], [box("ftyp", "heic")], ["\x1a\x45\xdf\xa3"], ["II*\0abcd"],
    ["IIRO", "P1.ORF"], ["IIU\0", "P1.rw2"], ["FUJIFILMCCD-RAW", "D.RAF"], ["RIFFabcdAVI ", "a.avi"], ["abcd", "a.3gp"], ["abcdG" + "a".repeat(191) + "G", "00001.MTS"],
  ] as const) assert.equal(may(bytes, name, type), true, name ?? bytes);
  for (const [bytes, name, type] of [
    ["a line", "a.txt", "text/plain"], ["%PDF", "a.pdf", "application/pdf"], ["<svg", "a.svg", "image/svg+xml"], ["export {}", "index.mts", "video/mp2t"], ["Good", "a.ts"],
    ["\xff\xd8\xff\xd9", "a.jpg", "image/jpeg"], ["\x89PNG\r\n\x1a\n", "a.png", "image/png"], ["RIFFabcdWEBP", "a.webp", "image/webp"],
  ] as const) assert.equal(may(bytes, name, type), false, name);
  assert.deepEqual(["heic", "avif\0\0\0\0mif1", "isom"].map((words) => isHeic(Uint8Array.from(ascii(box("ftyp", words))))), [true, false, false]);
});

test("a picture keeps what it is drawn by, and nothing that nobody here knows", () => {
  const long = (value: number) => [value >>> 24, (value >> 16) & 255, (value >> 8) & 255, value & 255];
  const part = (kind: string, bytes: number[]) => [...long(bytes.length), ...ascii(kind), ...bytes, 0, 0, 0, 0];
  const png = (...parts: number[][]) => Uint8Array.from([0x89, ...ascii("PNG\r\n\x1a\n"), ...parts.flat()]);
  const [size, dots, end] = [part("IHDR", [1]), part("IDAT", [1, 2]), part("IEND", [])];
  assert.deepEqual([...withoutPlace(png(size, part("caBX", [7]), part("zXIf", [7]), part("gAMA", [1]), dots, end, [9, 9]))], [...png(size, part("gAMA", [1]), dots, end)]);
  // Which side is up is no place.
  const side = [...ascii("MM\0*"), ...long(8), 0, 1, 0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0, 0, 0, 0, 0];
  const kept = withoutPlace(png(size, part("eXIf", [...side, ...ascii("+48.2+16.3/")]), dots, end));
  const said = String.fromCharCode(...kept);
  assert.ok(said.includes("eXIf") && !said.includes("+48.2"), JSON.stringify(said));
  const riff = (kind: string, bytes: number[]) => [...ascii(kind), bytes.length, 0, 0, 0, ...bytes];
  const webp = (...parts: number[][]) => Uint8Array.from([...ascii("RIFF"), 4 + parts.flat().length, 0, 0, 0, ...ascii("WEBP"), ...parts.flat()]);
  const [first, picture] = [riff("VP8X", [0x08, 0, 0, 0, 1, 0, 0, 1, 0, 0]), riff("VP8 ", [1, 2])];
  const only = [...ascii("MM\0*"), ...long(8), 0, 1, 1, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0, 0, 0, 0, 0];
  for (const before of [[], ascii("Exif\0\0")]) {
    assert.deepEqual([...withoutPlace(webp(first, picture, riff("EXIF", [...before, ...side, ...ascii("+48.2+16.3/x")])))], [...webp(first, picture, riff("EXIF", only))]);
  }
});

test("a text names a file by its id, whatever its name is, and everything else in brackets is a text", () => {
  const id = "00000000000000f1";
  for (const [name, is] of [["a.png", "a.png"], ["a [1] (2).png", "a  1  (2).png"], ["a\\]b.png", "a  b.png"], ["**b**.png", "**b**.png"]] as const) {
    assert.deepEqual(spans(nameIn({ id, name })), [{ is: "file", id, name: is }], name);
  }
  assert.deepEqual([...shownIn([`- **see ![a.png](file:${id})**\n\n| a |\n| - |\n| ![b.png](file:00000000000000f2) |`, "`![c](file:00000000000000f3)`"], [])], [id, "00000000000000f2"]);
  for (const text of ["![a](file:f1)", "![a](file:00000000000000F1)", "[a](file:00000000000000f1)", "![a](https://example.com/a.png)"]) {
    assert.ok(!JSON.stringify(read(text)).includes('"file"'), text);
  }
  // In a line of a list it is its name.
  assert.equal(inShort(`See ![a.png](file:${id}).`), "See a.png.");
});

test("a picture that a text from Trello shows is found by its id there", () => {
  const [card, one, small] = ["a", "b", "c"].map((of) => of.repeat(24));
  const to = `https://trello.com/1/cards/${card}/attachments/${one}/previews/${small}/download/image.webp`;
  const pasted = `![image.webp](${to})`;
  assert.deepEqual(spans(`See ${pasted}.`), ["See ", { is: "file-there", there: one, name: "image.webp", to }, "."]);
  assert.deepEqual([...shownIn([pasted], [{ id: "f0" }, { id: "f1", there: one! }])], ["f1"]);
  assert.deepEqual([...shownIn([pasted], [])], []);
  assert.equal(inShort(`See ${pasted}.`), "See image.webp.");
  for (const text of [pasted.replace("trello.com", "trello.example"), pasted.replace(one!, "b".repeat(23)), pasted.replace("https", "http"), pasted.slice(1), pasted.replace("/download/", "/")]) {
    assert.ok(!JSON.stringify(read(text)).includes('"file-there"'), text);
  }
});

test("a size is said as a person says it", () => {
  const of: [number, string][] = [[0, "0 bytes"], [1, "1 byte"], [999, "999 bytes"], [1_400, "1 KB"], [999_499, "999 KB"], [999_500, "1 MB"], [1_240_000, "1.2 MB"], [25_000_000, "25 MB"], [1_500_000_000, "1.5 GB"]];
  for (const [bytes, words] of of) assert.equal(inBytes(bytes), words);
  assert.deepEqual([opens({ size: 1, kind: "text/plain", name: "a.log" }), opens({ size: 1, kind: "image/png", name: "a.png" }), opens({ size: 1, name: "a.pdf" }), opens({ size: 1, kind: "text/plain", name: "Sign.SVG" })], [true, false, false, false]);
});

test("an act shows its files before the server has it, sends their ids and names alone, and is undone", async () => {
  const server = await standIn();
  await server.close();
  const [board] = server.boards.values();
  const frame = board!.board("00000000000000c1", "app");
  const seen: Seen = { ...frame, byId: new Map(frame.items.map((item) => [item.id, item])) };
  const row = frame.items[0]!;
  const whole: ItemWhole = board!.item(row.id).item;
  const one: Added = { id: "00000000000000f1", name: "a.png", size: 10, print: "sha256:00", kind: "image/png", wide: 4, high: 3 };
  const at = "2026-12-30T10:00:00Z";
  const add: Act = { do: "files", id: row.id, add: [one] };
  assert.deepEqual(wired(add), { do: "files", id: row.id, add: [{ id: one.id, name: "a.png" }] });
  assert.deepEqual(wired({ do: "comment", id: row.id, text: "a", files: [one] }), { do: "comment", id: row.id, text: "a", files: [{ id: one.id, name: "a.png" }] });

  const has = after(whole, add, seen, "", at);
  assert.deepEqual(has.files, [{ ...one, at, is_coming: true, by: "Kim Ortiz", by_id: "00000000000000c1" }]);
  assert.equal((after(row, add, seen, "", at) as Item).files, 1);
  assert.equal(said(add, seen, { ...seen, items: frame.items }), `a.png was added to ${row.number}`);

  const back = undo(add, seen, seen, undefined);
  assert.ok("acts" in back);
  const without = after(has, back.acts[0]!, seen, "", "2026-12-30T10:01:00Z");
  assert.deepEqual([without.files, without.files_gone?.map(({ name, gone_at }) => [name, gone_at])], [[], [["a.png", "2026-12-30T10:01:00Z"]]]);
  assert.equal(without.files_gone![0]!.at, at);
  const again = { do: "files", id: row.id, back: without.files_gone! } satisfies Act;
  const here = after(without, again, seen, "", at);
  assert.deepEqual([here.files?.map(({ name, at }) => [name, at]), here.files_gone], [[["a.png", at]], []]);
});
