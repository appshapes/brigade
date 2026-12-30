// The files on a work item: added, seen, read, removed and put back, and what each meets on its way (work item 783).

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { after, before, describe, test } from "node:test";
import type { Browser, Locator, Page } from "playwright-core";
import type { Act } from "../src/shapes.ts";
import { TEAMS } from "../standin/server.ts";
import { BROWSERS, dialog, edit, KINDS, nothingStored, panel, Session, until } from "./browser.ts";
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

      // The second part of three meets a server that is not there, five times.
      let parts = 0;
      let isBroken = true;
      await page.route("**/app/api/file", (route) => (++parts > 1 && isBroken ? route.abort() : route.continue()));
      await adds(page).setInputFiles({ name: "all.zip", mimeType: "application/zip", buffer: Buffer.alloc(1_500_000, 3) });
      const goOn = files(page).getByRole("button", { name: "Go on" });
      await goOn.waitFor({ timeout: 60_000 });
      await files(page).getByText("It broke off at 34 %.").first().waitFor();
      isBroken = false;
      const before = parts;
      await goOn.click();
      await until(() => on.there(id).files?.length === 1, "all of it is there");
      assert.equal(parts - before, 2, "what was there was not sent again");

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
    await page.emulateMedia({ colorScheme });
    // What is halfway in has half its contrast.
    await until(() => page.evaluate(() => document.getAnimations().every(({ playState, effect }) => playState !== "running" || effect!.getComputedTiming().endTime === Infinity)), "nothing moves");
    await page.evaluate(`window.axe || (() => { ${axe} })()`);
    const violations = (await page.evaluate("axe.run().then(({ violations }) => violations)")) as { id: string; nodes: { html: string }[] }[];
    found.push(...violations.map(({ id, nodes }) => `${colorScheme}: ${id}: ${nodes.map(({ html }) => html.slice(0, 160)).join(" | ")}`));
  }
  return found;
}
