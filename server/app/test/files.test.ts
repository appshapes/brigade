// The files on a work item: added, seen, read, removed and put back, and what each meets on its way (work item 783).

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { crc32 } from "node:zlib";
import { after, before, describe, test } from "node:test";
import type { Browser, Locator, Page } from "playwright-core";
import type { Act } from "../src/shapes.ts";
import { TEAMS } from "../standin/server.ts";
import { BROWSERS, dialog, edit, KINDS, nothingStored, panel, Session, stopsTheClock, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";

interface Chosen {
  name: string;
  mimeType: string;
  buffer: Buffer;
}
const text = (name: string, words: string): Chosen => ({ name, mimeType: "text/plain", buffer: Buffer.from(words) });
/** A picture as somebody's phone or screen makes it: noise, so that it is as large as one of these. */
async function drawn(page: Page, name: string, wide: number, high: number, isNoise = false): Promise<Chosen> {
  const url = await page.evaluate(([wide, high, isNoise]) => {
    const canvas = Object.assign(document.createElement("canvas"), { width: wide, height: high });
    const on = canvas.getContext("2d")!;
    on.fillStyle = "#0f766e";
    on.fillRect(0, 0, wide, high);
    if (isNoise) {
      const all = on.createImageData(wide, high);
      let seed = 7;
      for (let at = 0; at < all.data.length; at++) all.data[at] = at % 4 === 3 ? 255 : (seed = (seed * 16807) % 2147483647) % 256;
      on.putImageData(all, 0, 0);
    }
    return canvas.toDataURL();
  }, [wide, high, isNoise] as const);
  return { name, mimeType: "image/png", buffer: Buffer.from(url.slice(url.indexOf(",") + 1), "base64") };
}
/** Hands files to the page as a paste or a drop does; `words` is what the clipboard has beside them. */
const hands = (at: Locator, way: "paste" | "drop" | "dragover", files: Chosen[], words = ""): Promise<boolean> =>
  at.evaluate((at, { way, files, words }) => {
    const all = new DataTransfer();
    for (const { name, type, bytes } of files) all.items.add(new File([Uint8Array.from(atob(bytes), (one) => one.charCodeAt(0))], name, { type }));
    if (words) all.setData("text/plain", words);
    const is = { bubbles: true, cancelable: true };
    const event = way === "paste" ? new ClipboardEvent(way, { ...is, clipboardData: all }) : new DragEvent(way, { ...is, dataTransfer: all });
    // WebKit takes no clipboard of a script's.
    if (way === "paste" && (event as ClipboardEvent).clipboardData !== all) Object.defineProperty(event, "clipboardData", { value: all });
    return at.dispatchEvent(event);
  }, { way, words, files: files.map(({ name, mimeType, buffer }) => ({ name, type: mimeType, bytes: buffer.toString("base64") })) });

const adds = (page: Page): Locator => panel(page).locator("input[type=file]");
const files = (page: Page): Locator => panel(page).getByRole("region", { name: /^Files/ });

for (const name of BROWSERS) describe(`the files on a work item, in ${name}`, () => {
  let browser: Browser;
  before(async () => void (browser = await KINDS[name].launch()));
  after(() => browser.close());

  /** A server that keeps files, for a team whose owner turned them on, and one of its work items, open. */
  const start = async (isOn = true) => {
    const on = await Session.start({ browser });
    on.server.switches.fileBytes = 25_000_000;
    if (isOn) on.server.switches.trials.set(`${TEAMS.ours} files`, "everybody");
    const { id, number } = on.some(({ list, description }) => list === "todo" && !!description);
    const page = await on.open(`board/${id}`);
    await panel(page).getByRole("button", { name: "Edit", exact: true }).waitFor();
    return { on, page, id, number };
  };

  test("nobody sees any of it before the owner turns it on", async () => {
    const { on, page, id } = await start(false);
    try {
      on.board().act(crypto.randomUUID(), { do: "files", id, add: [{ ...on.board().files.put(Buffer.from("a note")), name: "note.txt" }] }, { session: "worker" });
      await panel(page).getByText("added note.txt").waitFor();
      assert.equal(await adds(page).count(), 0);
      assert.equal(await files(page).count(), 0);
      assert.equal(await page.locator(".has-files").first().isVisible(), false);
    } finally {
      await on.end();
    }
  });

  test("a picture and another file are added, seen and read, go through each other, and are removed and put back", async () => {
    const { on, page, id, number } = await start();
    try {
      await adds(page).setInputFiles([await drawn(page, "checkout.png", 390, 844), text("notes.md", "# What was said\n\n- one thing\n"), text("export.csv.zip", "\0\x01\x02")]);
      const shot = files(page).getByRole("button", { name: "checkout.png" });
      await shot.waitFor();
      await files(page).getByRole("link", { name: /notes\.md/ }).waitFor();
      await until(() => (on.there(id).files ?? []).length === 3, "all three at the server");
      await files(page).getByRole("heading", { name: "Files 3" }).waitFor();
      // From the server, and not from the page that added it.
      await until(() => shot.locator("img").evaluate((img: HTMLImageElement) => img.currentSrc.includes("/app/file/") && img.naturalWidth === 390), "the server's picture");
      assert.ok(await files(page).getByRole("link", { name: /export\.csv\.zip/ }).getAttribute("download"), "what is no picture and no text is downloaded");
      const clip = page.locator(`#main [data-id="${id}"]`).locator(".has-files");
      await clip.waitFor();

      // Large, and with the arrows to the next one.
      await shot.click();
      const over = dialog(page);
      await over.getByRole("img", { name: "checkout.png" }).waitFor();
      await over.getByText("1 of 2").waitFor();
      await page.keyboard.press("ArrowRight");
      await over.getByRole("heading", { name: "What was said" }).waitFor();
      assert.ok(await over.getByRole("button", { name: "The next one" }).isDisabled());
      await page.keyboard.press("ArrowLeft");
      await over.getByRole("img", { name: "checkout.png" }).waitFor();
      await page.keyboard.press("Escape");
      await until(async () => (await over.count()) === 0, "it is closed");
      await until(() => shot.evaluate((one) => one === document.activeElement), "the focus where it was");

      // Removed in the large view, and put back in the history.
      await shot.click();
      await over.getByRole("button", { name: "Remove" }).click();
      await until(() => on.there(id).files?.length === 2, "one is removed");
      assert.equal(await over.count(), 0);
      await until(() => page.evaluate(() => (document.activeElement as HTMLElement).dataset.file !== undefined), "the focus on the next one");
      await panel(page).getByRole("button", { name: "Put it back" }).click();
      await shot.waitFor();
      await until(() => on.there(id).files?.length === 3, "it is back");
      await until(async () => (await panel(page).getByRole("button", { name: "Put it back" }).count()) === 0, "and cannot be put back again");

      // Removed in its line, and undone at once.
      await files(page).getByRole("button", { name: "Remove notes.md" }).click();
      await until(() => on.there(id).files?.length === 2, "the note is removed");
      await page.getByRole("button", { name: "Undo" }).click();
      await until(() => on.there(id).files?.length === 3, "and here again");
      assert.ok(number > 0);
    } finally {
      await on.end();
    }
  });

  test("those that were chosen together are told of as one and taken back as one, also when the server refuses the first", async () => {
    const { on, page, id, number } = await start();
    try {
      const three = [text("a.txt", "a"), text("b.txt", "b"), text("c.txt", "c")];
      await adds(page).setInputFiles(three);
      await page.getByText(`3 files were added to ${number}`).waitFor();
      await until(() => on.there(id).files?.length === 3, "all three at the server");
      await page.getByRole("button", { name: "Undo" }).click();
      await until(() => on.there(id).files === undefined, "none is left");
      await page.getByText("3 files were removed").waitFor();

      on.server.switches.refuse = { code: "not_found", message: "The file is not on the server any more. Add it again.", retryable: false, details: { reason: "no_such_file", field: "add" } };
      await adds(page).setInputFiles(three.map((one) => ({ ...one, buffer: Buffer.concat([one.buffer, Buffer.from("again")]) })));
      await page.getByText("Add it again.").first().waitFor();
      await until(() => on.there(id).files?.length === 2, "the other two are there");
      await panel(page).focus();
      await page.keyboard.press("z");
      await until(() => on.there(id).files === undefined, "and are taken back together");
    } finally {
      await on.end();
    }
  });

  test("a large picture is shown from its small version, and is whole in the large view", async () => {
    const { on, page, id } = await start();
    try {
      await adds(page).setInputFiles(await drawn(page, "screen.png", 1600, 900, true));
      await until(() => on.there(id).files?.[0]?.small === true, "it has a small version");
      const shot = files(page).getByRole("button", { name: /^screen\.png/ });
      await until(() => shot.locator("img").evaluate((img: HTMLImageElement) => img.currentSrc.includes("small=1") && img.naturalWidth > 0 && img.naturalWidth < 1600), "the small one in the row");
      await shot.click();
      await until(() => dialog(page).getByRole("img", { name: "screen.png" }).evaluate((img: HTMLImageElement) => img.naturalWidth === 1600), "the whole one large");
    } finally {
      await on.end();
    }
  });

  test("pasted into the description a picture stands where the cursor was, and into a comment it goes with it", async () => {
    const { on, page, id } = await start();
    try {
      const box = await edit(page, "Before.\n\nAfter.");
      await box.evaluate((box: HTMLTextAreaElement) => box.setSelectionRange(7, 7));
      // Copied words with a picture of them are words.
      assert.equal(await hands(box, "paste", [await drawn(page, "words.png", 40, 40)], "the words"), true);
      await hands(box, "paste", [await drawn(page, "image.png", 300, 200)]);
      await until(async () => /^Before\.\n!\[image\.png\]\(file:[0-9a-f]{16}\)\n\nAfter\.$/.test(await box.inputValue()), "its name is in the text");
      await box.press("ControlOrMeta+Enter");
      const inText = panel(page).locator(".text.description .in-text");
      await inText.waitFor();
      // What stands in a text is not shown a second time.
      assert.equal(await files(page).count(), 0);

      const comment = panel(page).getByRole("textbox", { name: /comment/i });
      const send = panel(page).getByRole("button", { name: "Comment", exact: true });
      await hands(comment, "paste", [await drawn(page, "phone.png", 100, 200)]);
      const chips = panel(page).getByRole("list", { name: "Goes with the comment" });
      await chips.getByText("phone.png").waitFor();
      await hands(comment, "paste", [text("log.txt", "a line")]);
      await chips.getByText("log.txt").waitFor();
      await chips.getByRole("button", { name: "Leave it out: log.txt" }).click();
      // With no words at all.
      await send.click();
      await panel(page).locator(".comment .in-text, .story .in-text").first().waitFor();
      await until(() => on.there(id).files?.length === 2, "it is on the work item");
      assert.match(on.there(id).comments.at(-1)!.text, /^!\[phone\.png\]\(file:[0-9a-f]{16}\)$/);
      assert.equal(await chips.count(), 0);

      await inText.click();
      await dialog(page).getByRole("button", { name: "Remove" }).click();
      await panel(page).getByText("image.png was removed.").first().waitFor();
    } finally {
      await on.end();
    }
  });

  test("the arrows go from the description down: its pictures, those below it, those of the comments, and then the texts", async () => {
    const { on, page, id } = await start();
    try {
      const [low, high, row, note] = [await drawn(page, "in-comment.png", 50, 40), await drawn(page, "in-text.png", 60, 40), await drawn(page, "row.png", 70, 40), text("note.txt", "a line")].map(({ name, buffer }) => ({ ...on.board().files.put(buffer), name }));
      const act = (what: Act) => on.board().act(crypto.randomUUID(), what, { session: "worker" });
      // The other way round than they stand.
      act({ do: "files", id, add: [note!, low!, row!, high!] });
      act({ do: "comment", id, text: `See ![](file:${low!.id})` });
      act({ do: "edit", id, description: { was: on.there(id).description!, is: `First.\n\n![](file:${high!.id})` } });
      await files(page).getByRole("button", { name: /^row\.png/ }).waitFor();
      await panel(page).locator(".text.description .in-text").click();
      const over = dialog(page);
      const seen: string[] = [];
      for (let nth = 1; nth <= 4; nth++) {
        await over.getByText(`${nth} of 4`).waitFor();
        seen.push((await over.locator("header b").textContent())!);
        await page.keyboard.press("ArrowRight");
      }
      assert.deepEqual(seen, ["in-text.png", "row.png", "in-comment.png", "note.txt"]);
    } finally {
      await on.end();
    }
  });

  test("one that the server does not have yet is said to be missing, and is nowhere a picture that does not load", async () => {
    const { on, page, id } = await start();
    try {
      const board = on.board();
      const chosen = [await drawn(page, "in-text.png", 60, 40), await drawn(page, "row.png", 70, 40), text("note.txt", "a line"), await drawn(page, "here.png", 80, 40)];
      const bytes = chosen.map(({ buffer }) => buffer);
      const [shown, row, note, here] = chosen.map(({ name, buffer }) => ({ ...board.files.put(buffer), name }));
      const act = (what: Act) => board.act(crypto.randomUUID(), what, { session: "worker" });
      // Before the page knows of a file that is away: it looks again by a timer, which is to be one of this clock.
      await stopsTheClock(page);
      act({ do: "files", id, add: [shown!, row!, note!, here!] });
      for (const one of [shown!, row!, note!]) board.files.kept.delete(one.id);
      const asked: string[] = [];
      page.on("request", (one) => void (one.url().includes("/app/file/") && asked.push(one.url())));
      act({ do: "edit", id, description: { was: on.there(id).description!, is: `The page as it is now:\n\n![](file:${shown!.id})\n\nThe line below it goes.` } });
      await panel(page).locator(".text.description").getByText("in-text.png is not on this server yet.").waitFor();
      await files(page).getByText("row.png").waitFor();
      assert.equal(await files(page).getByText("not on this server yet").count(), 2);
      if (process.env.SHOTS) await page.screenshot({ path: `${process.env.SHOTS}/away ${name}.png` });
      // One that is here opens, and the arrows go to no other.
      await files(page).getByRole("button", { name: /^here\.png/ }).click();
      await dialog(page).getByText("here.png").first().waitFor();
      assert.equal(await dialog(page).getByText(/ of \d/).count(), 0);
      await page.keyboard.press("Escape");
      assert.deepEqual(asked.filter((url) => !url.includes(here!.id)), []);
      // It can be removed as every other can.
      const isRead = (one: { url(): string }) => one.url().endsWith("/app/api/item");
      const removed = page.waitForResponse(isRead);
      await files(page).getByRole("button", { name: "Remove row.png" }).click();
      await files(page).getByText("row.png").waitFor({ state: "detached" });
      await (await removed).finished();
      // The copy goes on: what arrives is there by itself, with the next look, and nothing else reads it.
      for (const one of [bytes[0]!, bytes[2]!]) board.files.put(one);
      let looks = 0;
      page.on("request", (one) => void (isRead(one) && looks++));
      // One is every half minute, but none while it still takes in what the removal changed.
      await until(async () => looks > 0 || (await page.clock.runFor(31_000), looks > 0), "the next look");
      await files(page).getByRole("link", { name: /note\.txt/ }).waitFor();
      await panel(page).locator(".text.description .in-text img").waitFor();
    } finally {
      await on.end();
    }
  });

  test("a picture that was pasted at Trello stands in its place, one that is not here leads there, and one that was removed says so", async () => {
    const { on, page, id } = await start();
    try {
      const [card, here, away] = ["a", "b", "c"].map((of) => of.repeat(24));
      const shows = (there: string) => `![image.webp](https://trello.com/1/cards/${card}/attachments/${there}/previews/${"d".repeat(24)}/download/image.webp)`;
      const { buffer } = await drawn(page, "image.png", 300, 200);
      const at = new Date().toISOString();
      const file = { ...on.board().files.put(buffer), name: "quay.png", there: here!, at };
      const { files_gone: _, ...whole } = on.there(id);
      on.board().took({ items: [{ ...whole, description: `Before.\n\n${shows(here!)}\n\n${shows(away!)}`, files: [file] }] });
      const text = panel(page).locator(".text.description");
      await text.getByRole("button", { name: /quay\.png/ }).waitFor();
      assert.equal(await files(page).count(), 0, "what stands in the text is not shown twice");
      assert.equal(await text.getByRole("link", { name: "image.webp" }).getAttribute("href"), shows(away!).slice("![image.webp](".length, -1));
      on.board().took({ items: [{ ...on.there(id), files: [], files_gone: [{ ...file, gone_at: at }] }] });
      await text.getByText("quay.png was removed.").waitFor();
    } finally {
      await on.end();
    }
  });

  /** Holds what the page sends to one address until it is let go. */
  const holds = async (page: Page, to: "file" | "act", fits: (body: string) => boolean = () => true) => {
    let go!: () => void;
    const gate = new Promise<void>((then) => (go = then));
    await page.route(`**/app/api/${to}`, async (route) => {
      if (fits(route.request().postData() ?? "")) await gate;
      await route.continue();
    });
    return go;
  };

  test("a picture that arrives after its writer went to another work item stands in the text all the same, with every word there", async () => {
    const { on, page, id } = await start();
    try {
      const box = await edit(page, "Before.\n\nAfter.");
      const goes = await holds(page, "file");
      await box.evaluate((box: HTMLTextAreaElement) => box.setSelectionRange(7, 7));
      await hands(box, "paste", [await drawn(page, "one.png", 40, 30), await drawn(page, "two.png", 41, 30)]);
      const other = on.some((one) => one.id !== id && one.list === "todo" && !!one.description);
      await page.locator(`#main [data-id="${other.id}"]`).click();
      await until(() => on.there(id).description === "Before.\n\nAfter.", "the text is kept");
      // The page has let go of the work item by now, and has to read it again.
      await panel(page).getByRole("heading", { name: other.title }).waitFor();
      goes();
      await until(() => on.there(id).files?.length === 2 && (on.there(id).description!.match(/\(file:/g) ?? []).length === 2, "both stand in it");
      const [one, two] = ["one.png", "two.png"].map((name) => `![${name}](file:${on.there(id).files!.find((one) => one.name === name)!.id})`);
      assert.ok([`Before.\n${one}\n${two}\n\nAfter.`, `Before.\n${two}\n${one}\n\nAfter.`].includes(on.there(id).description!), on.there(id).description);
      assert.equal(await dialog(page).count(), 0);
    } finally {
      await on.end();
    }
  });

  test("pictures stand in the order in which they were pasted, however late the first arrives, and beside what was typed between them", async () => {
    const { on, page, id } = await start();
    try {
      const [first, second, third] = [await drawn(page, "first.png", 40, 30), await drawn(page, "second.png", 41, 30), await drawn(page, "third.png", 42, 30)];
      const box = await edit(page, "Top.\n\nEnd.");
      const at = (to: number) => box.evaluate((box: HTMLTextAreaElement, to) => box.setSelectionRange(to, to), to);
      let held: string | undefined;
      const goes = await holds(page, "file", (body) => (held ??= JSON.parse(body).upload) === JSON.parse(body).upload);
      const arrived = (count: number) => until(async () => ((await box.inputValue()).match(/\(file:/g) ?? []).length === count, `${count} stand in it`);
      await at(5);
      await hands(box, "paste", [first]);
      await hands(box, "paste", [second]);
      await arrived(1);
      await page.keyboard.type("mid");
      await hands(box, "paste", [third]);
      await arrived(2);
      goes();
      await arrived(3);
      const names = (await box.inputValue()).replace(/!\[(\w+)\.png\]\(file:\w+\)/g, "$1");
      assert.equal(names, "Top.\nfirst\nsecondmid\nthird\nEnd.");
      await page.keyboard.press("Escape");
      await until(() => (on.there(id).description!.match(/\(file:/g) ?? []).length === 3, "and are kept");
    } finally {
      await on.end();
    }
  });

  test("a picture keeps its place when what stands before it is edited, and a film's warning is seen when the text was left before it came", async () => {
    const { on, page, id } = await start();
    try {
      const box = await edit(page, "Top.\n\nEnd.");
      const at = (to: number) => box.evaluate((box: HTMLTextAreaElement, to) => box.setSelectionRange(to, to), to);
      let held: string | undefined;
      const goes = await holds(page, "file", (body) => (held ??= JSON.parse(body).upload) === JSON.parse(body).upload);
      await at(5);
      await hands(box, "paste", [await drawn(page, "first.png", 40, 30)]);
      await hands(box, "paste", [await drawn(page, "second.png", 41, 30)]);
      await until(async () => (await box.inputValue()).includes("(file:"), "the second is there");
      await at(0);
      await page.keyboard.type("Hey ");
      await at((await box.inputValue()).length);
      await page.keyboard.type(" Bye.");
      goes();
      await until(async () => (await box.inputValue()).includes("first"), "the first is there");
      assert.equal((await box.inputValue()).replace(/!\[(\w+)\.png\]\(file:\w+\)/g, "$1"), "Hey Top.\nfirst\nsecond\nEnd. Bye.");

      const lands = await holds(page, "file", (body) => JSON.parse(body).bytes.startsWith("iVBOR"));
      await hands(box, "paste", [await drawn(page, "late.png", 43, 30), { name: "walk.mkv", mimeType: "video/x-matroska", buffer: Buffer.from("\x1a\x45\xdf\xa3\x12\x54\xc3\x67+48.2+16.3/", "latin1") }]);
      await page.keyboard.press("Escape");
      await box.waitFor({ state: "detached" });
      await until(() => /walk\.mkv/.test(on.there(id).description!), "the film stands in the text");
      lands();
      await until(() => /late\.png/.test(on.there(id).description!), "and so does the picture");
      await page.getByText(/^2 files were added to \d+\. One of them may show where it was taken\.$/).waitFor();
    } finally {
      await on.end();
    }
  });

  withEachLetters(test, "a wide picture, a long word and a wide table in a description are no wider than it, on a desk and on a phone", async () => {
    const { on, page, id } = await start();
    try {
      const box = await edit(page, `${"long".repeat(60)}\n\n| ${"three-four | ".repeat(14)}\n| ${"- | ".repeat(14)}\n\nEnd.`);
      for (const [wide, high] of [[2000, 900], [900, 700], [300, 200], [400, 1200]] as const) await hands(box, "paste", [await drawn(page, `${wide}.png`, wide, high)]);
      await until(async () => ((await box.inputValue()).match(/\(file:/g) ?? []).length === 4, "all stand in it");
      await page.keyboard.press("Escape");
      await box.waitFor({ state: "detached" });
      await until(async () => (await panel(page).locator(".description .in-text img").count()) === 4, "all are seen");
      await until(() => on.there(id).files?.length === 4, "all are on the board");
      for (const width of [1440, 390]) {
        await page.setViewportSize({ width, height: 844 });
        const tooWide = () => page.evaluate(() => {
          const all = document.querySelector("section.description")!.getBoundingClientRect();
          const over = [...document.querySelectorAll("section.description .marks > *, section.description .in-text")].filter((one) => one.getBoundingClientRect().right > all.right + 1).map((one) => one.outerHTML.slice(0, 80));
          return document.documentElement.scrollWidth > innerWidth ? [...over, "the page"] : over;
        });
        await until(async () => (await tooWide()).length === 0, `nothing is too wide at ${width}: ${await tooWide()}`);
      }
    } finally {
      await on.end();
    }
  });

  test("a photo that lies on its side is seen as it was added, without the place, of every kind that is cleaned", async () => {
    const { on, page, id } = await start();
    try {
      // Which side is up, and a place behind it. The WebP has them already: not every browser makes one.
      const said = Buffer.from("MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0+48.2082+016.3738/", "latin1");
      const long = (value: number) => Buffer.of(value >>> 24, (value >> 16) & 255, (value >> 8) & 255, value & 255);
      const { buffer: png } = await drawn(page, "", 40, 30);
      const part = Buffer.concat([Buffer.from("eXIf"), said]);
      const jpeg = Buffer.from(await page.evaluate(() => Object.assign(document.createElement("canvas"), { width: 40, height: 30 }).toDataURL("image/jpeg").split(",")[1]!), "base64");
      const turned: Chosen[] = [
        { name: "a.webp", mimeType: "image/webp", buffer: Buffer.from("UklGRogAAABXRUJQVlA4WAoAAAAIAAAAJwAAHQAAVlA4IDYAAADwAgCdASooAB4APpFGnkslo6KhpWgAsBIJZwAAKUNt8AD+7U3f1aTSLz//8Wh/bz/g1tKAAABFWElGLAAAAE1NACoAAAAIAAEBEgADAAAAAQAGAAAAAAAAKzQ4LjIwODIrMDE2LjM3Mzgv", "base64") },
        { name: "b.png", mimeType: "image/png", buffer: Buffer.concat([png.subarray(0, 33), long(said.length), part, long(crc32(part)), png.subarray(33)]) },
        { name: "c.jpg", mimeType: "image/jpeg", buffer: Buffer.concat([jpeg.subarray(0, 2), Buffer.of(0xff, 0xe1, 0, said.length + 8), Buffer.from("Exif\0\0"), said, jpeg.subarray(2)]) },
      ];
      // As this browser draws it: not each turns every kind.
      const blank = await on.context.newPage();
      const sizeOf = (kind: string, bytes: Buffer) => blank.evaluate(async (from) => {
        const picture = Object.assign(new Image(), { src: from });
        await picture.decode();
        return [picture.naturalWidth, picture.naturalHeight];
      }, `data:${kind};base64,${bytes.toString("base64")}`);
      await adds(page).setInputFiles(turned);
      await until(() => on.there(id).files?.length === 3, "all are there");
      for (const { name, mimeType, buffer } of turned) {
        const file = on.there(id).files!.find((one) => one.name === name)!;
        const kept = await (await page.request.get(new URL(`/app/file/${file.id}?team_ref=${TEAMS.ours}`, page.url()).href)).body();
        assert.ok(buffer.includes("+48.2082") && !kept.includes("+48.2082"), name);
        assert.deepEqual(await sizeOf(mimeType, kept), await sizeOf(mimeType, buffer), name);
      }
      assert.deepEqual(await sizeOf("image/jpeg", turned[2]!.buffer), [30, 40], "one that is turned was tried");
    } finally {
      await on.end();
    }
  });

  test("a photo that may show where it was taken says so to whoever adds it, and one that this browser draws goes up without that", async () => {
    const { on, page, id, number } = await start();
    try {
      const photo = { name: "IMG_1.heic", mimeType: "image/heic", buffer: await readFile(new URL("photo.heic", import.meta.url)) };
      await adds(page).setInputFiles([photo]);
      // Safari draws one, and so does Playwright's WebKit on a Mac. The one for Linux has nothing that reads a HEIC.
      if (name === "webkit" && process.platform === "darwin") {
        await page.getByText(`IMG_1.jpg was added to ${number}`).waitFor();
        assert.deepEqual(on.there(id).files!.map(({ kind, wide, high }) => [kind, wide, high]), [["image/jpeg", 128, 96]]);
        assert.equal(await page.getByText("where it was taken").count(), 0);
        return;
      }
      await page.getByText(`IMG_1.heic was added to ${number}. It may show where it was taken.`, { exact: true }).waitFor();
      await adds(page).setInputFiles([photo, text("a.txt", "a")].map((one, nth) => ({ ...one, buffer: Buffer.concat([one.buffer, Buffer.from([nth])]) })));
      await page.getByText(`2 files were added to ${number}. One of them may show where it was taken.`, { exact: true }).waitFor();
      // It is the only time that it is said, so it stays until it is put away.
      await page.getByRole("button", { name: "Put this away" }).click();
      const comment = panel(page).getByRole("textbox", { name: "Comment" });
      await hands(comment, "paste", [photo]);
      await panel(page).getByRole("list", { name: "Goes with the comment" }).getByText("IMG_1.heic may show where it was taken").waitFor();
    } finally {
      await on.end();
    }
  });

  test("many go up a few at a time, and one Undo takes all of them back", async () => {
    const { on, page, id, number } = await start();
    try {
      let [now, most] = [0, 0];
      await page.route("**/app/api/file", async (route) => {
        most = Math.max(most, ++now);
        await new Promise((then) => setTimeout(then, 20));
        now--;
        await route.continue();
      });
      await adds(page).setInputFiles(Array.from({ length: 25 }, (_, nth) => text(`${nth}.txt`, `file ${nth}`)));
      await page.getByText(`25 files were added to ${number}`).waitFor();
      assert.equal(most, 2);
      await page.getByRole("button", { name: "Undo" }).click();
      await page.getByText("25 files were removed").waitFor();
      await until(() => on.there(id).files === undefined, "none is left");
    } finally {
      await on.end();
    }
  });

  test("what is told of last is what Z puts back, also when something was done between two that were chosen together", async () => {
    const { on, page, id, number } = await start();
    try {
      const goes = await holds(page, "file", (body) => Buffer.from(JSON.parse(body).bytes, "base64").toString() === "second");
      await adds(page).setInputFiles([text("a.txt", "first"), text("b.txt", "second")]);
      await page.getByText(`a.txt was added to ${number}`).waitFor();
      const was = on.there(id).urgent;
      await panel(page).focus();
      await page.keyboard.press("u");
      await until(() => on.there(id).urgent !== was, "it is urgent");
      goes();
      await page.getByText(`2 files were added to ${number}`).waitFor();
      await page.keyboard.press("z");
      await until(() => on.there(id).files === undefined, "both are taken back");
      assert.notEqual(on.there(id).urgent, was);
    } finally {
      await on.end();
    }
  });

  test("a refused comment gives its files to the one that is being written by then", async () => {
    const { on, page } = await start();
    try {
      const comment = panel(page).getByRole("textbox", { name: "Comment" });
      const chips = panel(page).getByRole("list", { name: "Goes with the comment" });
      /** These go with the comment, and each has arrived: until then its chip says as well how far it is. */
      const chipsAre = async (names: string[]) => {
        await until(async () => (await chips.locator(".name").allInnerTexts()).every((name) => !name.includes("%")), "the files have arrived");
        assert.deepEqual(await chips.locator(".name").allInnerTexts(), names);
      };
      const send = panel(page).getByRole("button", { name: "Comment", exact: true });
      const refused = async (first: string, next: () => Promise<void>) => {
        const goes = await holds(page, "act");
        on.server.switches.refuse = { code: "invalid_input", message: "This is not taken.", retryable: false, details: { reason: "empty" } };
        if (first) await comment.fill(first);
        await hands(comment, "paste", [text("one.txt", "1")]);
        await chips.getByText("one.txt").waitFor();
        await send.click();
        await chips.waitFor({ state: "detached" });
        await next();
        goes();
        await page.getByText("This is not taken.").first().waitFor();
        await page.unroute("**/app/api/act");
      };
      await refused("First.", async () => {
        await hands(comment, "paste", [text("two.txt", "2")]);
        await chips.getByText("two.txt").waitFor();
      });
      await chipsAre(["one.txt", "two.txt"]);
      assert.equal(await comment.inputValue(), "First.");
      // Whoever leaves one out goes on writing.
      await chips.getByRole("button", { name: "Leave it out: two.txt" }).click();
      assert.ok(await comment.evaluate((box) => box === document.activeElement));
      await chips.getByRole("button", { name: "Leave it out: one.txt" }).click();
      await comment.fill("");
      await page.getByRole("button", { name: "I have read this" }).click();
      await refused("", () => comment.fill("The next one."));
      await chipsAre(["one.txt"]);
      assert.equal(await comment.inputValue(), "The next one.");
      await page.getByText("Its file goes with the comment that you are writing now.").waitFor();
      assert.equal(await page.locator(".refused pre").count(), 0);
      await page.getByRole("button", { name: "I have read this" }).click();
      await chips.getByRole("button", { name: "Leave it out: one.txt" }).click();
      await refused("One with words.", () => comment.fill("The next one."));
      await page.getByText("Its file goes with the comment that you are writing now.").waitFor();
      assert.deepEqual(await page.locator(".refused pre").allInnerTexts(), ["One with words."]);
    } finally {
      await on.end();
    }
  });

  test("the way back closes the large view and stays on the work item, also when it was opened by its address", async () => {
    const { on, page, id } = await start();
    try {
      await adds(page).setInputFiles([await drawn(page, "a.png", 60, 40), text("read.md", `See [the other](/app/${TEAMS.ours}/board/${on.some((one) => one.id !== id).id}).`)]);
      const shot = files(page).getByRole("button", { name: /^a\.png/ });
      const large = async () => {
        await shot.click();
        await dialog(page).waitFor();
      };
      await large();
      await page.evaluate(() => history.back());
      await dialog(page).waitFor({ state: "detached" });
      await panel(page).waitFor();
      assert.ok(page.url().includes(id));
      // A step that is left with nothing over it is stepped over: by the way forward, and when the page is loaded again.
      const isNoStep = () => until(() => page.evaluate(() => !("isOver" in history.state)), "no step is left");
      await page.evaluate(() => history.forward());
      await isNoStep();
      await large();
      await page.reload();
      await panel(page).waitFor();
      await isNoStep();
      await large();
      await page.evaluate(() => history.back());
      await dialog(page).waitFor({ state: "detached" });
      await panel(page).waitFor();
      // Closed in another way it leaves no step behind.
      await large();
      await page.keyboard.press("ArrowRight");
      await page.keyboard.press("Escape");
      await dialog(page).waitFor({ state: "detached" });
      await isNoStep();
      assert.ok(await panel(page).evaluate((panel) => panel.contains(document.activeElement)), "the focus is where it was");
      const other = on.some((one) => one.id !== id && one.list === "todo");
      await page.locator(`#main [data-id="${other.id}"]`).click();
      await panel(page).getByRole("heading", { name: other.title }).waitFor();
      await page.locator(`#main [data-id="${id}"]`).click();
      await large();
      await page.evaluate(() => history.back());
      await dialog(page).waitFor({ state: "detached" });
      await until(() => page.url().includes(id), "it is still open");
      await page.goBack();
      await until(() => page.url().includes(other.id), "and the next one goes back");
    } finally {
      await on.end();
    }
  });

  test("a comment that the server refuses gives its words and its files back", async () => {
    const { on, page, id } = await start();
    try {
      const comment = panel(page).getByRole("textbox", { name: /comment/i });
      await comment.fill("See this.");
      await hands(comment, "paste", [text("log.txt", "a line")]);
      const chips = panel(page).getByRole("list", { name: "Goes with the comment" });
      await chips.getByText("log.txt").waitFor();
      on.server.switches.refuse = { code: "invalid_input", message: "This is not taken.", retryable: false, details: { reason: "empty" } };
      await panel(page).getByRole("button", { name: "Comment", exact: true }).click();
      await page.getByText("This is not taken.").first().waitFor();
      await until(async () => (await comment.inputValue()) === "See this.", "the words, and nothing of how the file is named");
      await chips.getByText("log.txt").waitFor();
      await panel(page).getByRole("button", { name: "Comment", exact: true }).click();
      await until(() => on.there(id).comments.at(-1)?.text.startsWith("See this.\n\n![log.txt](file:") === true, "both go the second time");
    } finally {
      await on.end();
    }
  });

  test("a file is dropped on the panel, and one dropped beside it opens nowhere", async () => {
    const { on, page, id, number } = await start();
    try {
      const one = [text("log.txt", "a line")];
      await hands(panel(page), "dragover", one);
      await page.getByText(`Drop it to add it to ${number}`).waitFor();
      await hands(panel(page), "drop", one);
      await until(() => on.there(id).files?.length === 1, "it is on the work item");
      await until(async () => (await page.locator(".drop-here").count()) === 0, "nothing is held over it");
      assert.equal(await hands(page.locator("#main"), "drop", one), false, "the browser does not go to it");
      assert.equal(on.there(id).files!.length, 1);
    } finally {
      await on.end();
    }
  });

  test("one that is too large is not sent, one that breaks off goes on where it was, and one that is stopped is gone", async () => {
    const { on, page, id } = await start();
    try {
      on.server.switches.fileBytes = 2_000_000;
      await page.reload();
      await adds(page).setInputFiles({ name: "film.mov", mimeType: "video/quicktime", buffer: Buffer.alloc(3_000_000) });
      await files(page).getByText("It has 3 MB. This server takes files up to 2 MB.").first().waitFor();
      assert.equal(on.server.asked.get("file"), undefined);
      await files(page).getByRole("button", { name: "Put this away: film.mov" }).click();
      await until(async () => (await files(page).count()) === 0, "nothing of it is left");

      // The second part meets a server that is not there, five times.
      let parts = 0;
      let isBroken = true;
      await page.route("**/app/api/file", (route) => (++parts > 1 && isBroken ? route.abort() : route.continue()));
      await adds(page).setInputFiles({ name: "all.zip", mimeType: "application/zip", buffer: Buffer.alloc(1_500_000, 3) });
      const goOn = files(page).getByRole("button", { name: "Go on" });
      await goOn.waitFor({ timeout: 60_000 });
      await files(page).getByText("It broke off at 8 %.").first().waitFor();
      isBroken = false;
      const from: number[] = [];
      page.on("request", (request) => request.url().endsWith("/app/api/file") && from.push(JSON.parse(request.postData()!).at));
      await goOn.click();
      await until(() => on.there(id).files?.length === 1, "all of it is there");
      assert.equal(from[0], 128 << 10, "what was there is not sent again");
      assert.ok(from.every((at, nth) => nth === 0 || at > from[nth - 1]!), String(from));

      isBroken = true;
      await adds(page).setInputFiles({ name: "other.zip", mimeType: "application/zip", buffer: Buffer.alloc(1_500_000, 4) });
      await files(page).getByRole("button", { name: "Stop: other.zip" }).click();
      await until(async () => (await files(page).getByText("other.zip").count()) === 0, "it is stopped");
      assert.equal(on.there(id).files!.length, 1);
    } finally {
      await on.end();
    }
  });

  withEachLetters(test, "everything of it can be read without seeing it, in both schemes and on a phone", async () => {
    const { on, page, id } = await start();
    try {
      await adds(page).setInputFiles([await drawn(page, "checkout.png", 390, 844), text("notes.md", "# What was said\n\nA line.")]);
      await until(() => on.there(id).files?.length === 2, "both are there");
      const wrong = await foundIn(page);
      assert.deepEqual(wrong, []);
      await files(page).getByRole("link", { name: /notes\.md/ }).click();
      await dialog(page).getByRole("heading", { name: "What was said" }).waitFor();
      assert.deepEqual(await foundIn(page), []);
      await page.setViewportSize({ width: 390, height: 780 });
      await until(() => page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), "nothing is wider than a phone");
      assert.deepEqual(await foundIn(page), []);
      await nothingStored(page);
    } finally {
      await on.end();
    }
  });
});

/** What axe finds in the page as it stands, in the light and in the dark. */
async function foundIn(page: Page): Promise<string[]> {
  const axe = await readFile(createRequire(import.meta.url).resolve("axe-core/axe.min.js"), "utf8");
  const found: string[] = [];
  for (const colorScheme of ["light", "dark"] as const) {
    // What is halfway in has half its contrast, and WebKit begins with it after the wait below has looked: nothing fades here.
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    await until(() => page.evaluate(() => document.getAnimations().every(({ playState, effect }) => playState !== "running" || effect!.getComputedTiming().endTime === Infinity)), "nothing moves");
    await page.evaluate(`window.axe || (() => { ${axe} })()`);
    const violations = (await page.evaluate("axe.run().then(({ violations }) => violations)")) as { id: string; nodes: { html: string }[] }[];
    found.push(...violations.map(({ id, nodes }) => `${colorScheme}: ${id}: ${nodes.map(({ html }) => html.slice(0, 160)).join(" | ")}`));
  }
  return found;
}
