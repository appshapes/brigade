// Two texts that two people wrote at the same time, and every text that there was.

import assert from "node:assert/strict";
import { describe, test } from "node:test";
import type { Locator, Page } from "playwright-core";
import { ofProject, ofRequirement } from "../src/core/named.ts";
import { against, fieldIn } from "../src/core/texts.ts";
import { LANTERN, requirement, withProjects } from "../standin/made.ts";
import { elsewhere } from "../standin/server.ts";
import { dialog, panel, until } from "./browser.ts";
import { on, send, told } from "./chromium.ts";
import { withEachLetters } from "./letters.ts";

const shows = (text: string, other: string) => against(text, other).map(({ text, isOwn }) => (isOwn ? `[${text}]` : text)).join("");

test("two texts are held against each other word by word, and none of either is lost", () => {
  assert.equal(shows("The form says which field is wrong", "The page says which field is empty"), "The [form] says which field is [wrong]");
  assert.equal(shows("one two three", "one two three"), "one two three");
  assert.equal(shows("all of it", ""), "[all of it]");
  assert.equal(shows("", "all of it"), "");
  assert.equal(shows("a new long word here", "a word here"), "a [new long ]word here");
  assert.equal(shows("- one\n- two\n", "- one\n"), "- one\n[- two\n]");
  assert.equal(shows("café 😀 नमस्ते", "cafe 😀"), "[café] 😀[ नमस्ते]");
  // Long ones too, whatever is far apart in them: what differs is a few words, and not all that is between them.
  const many = (word: string, count: number) => Array.from({ length: count }, (_, nth) => `${word}${nth}`);
  const own = (text: string, other: string) => against(text, other).flatMap(({ text, isOwn }) => (isOwn ? text : []));
  const long = many("a", 9000);
  assert.deepEqual(own(["first", ...long, "last"].join(" "), ["other", ...long, "end"].join(" ")), ["first", "last"], "in one line");
  const [some, more] = [many("a", 3000).join(" "), many("b", 3000).join(" ")];
  assert.deepEqual(own(`one\n${some}\n\nand two\n`, `1\n${some}\n${more}\n\nand three\n`), ["one", "two"], "with a long part that only the other has");
  assert.deepEqual(own(`one\n${some}\n${more}\n\nand two\n`, `1\n${some}\n\nand three\n`), ["one", `${more}\n`, "two"], "with a long part of its own");
  // Two that have nothing in common are told in no time, and nothing of either is lost.
  const [here, there] = [many("a", 9000).join(" "), many("b", 9000).join(" ")];
  assert.deepEqual(against(here, there), [{ text: here, isOwn: true }]);
  // Whatever two texts are, one is there in whole, and what is not its own is in the other one, in its order.
  let seed = 7;
  const next = (below: number) => (seed = (seed * 48271) % 2147483647) % below;
  for (let round = 0; round < 500; round++) {
    const [text, other] = [0, 1].map(() => Array.from({ length: next(30) }, () => ["a", "b", "c", " ", "\n", "- "][next(6)]).join(""));
    const pieces = against(text!, other!);
    assert.equal(pieces.map(({ text }) => text).join(""), text);
    const shared = pieces.flatMap(({ text, isOwn }) => (isOwn ? [] : text.match(/\s+|[a-z]+|./g)!));
    let at = 0;
    for (const word of other!.match(/\s+|[a-z]+|./g) ?? []) if (word === shared[at]) at++;
    assert.equal(at, shared.length, JSON.stringify([text, other, pieces]));
  }
});

test("a line of the history names the text that it wrote", () => {
  const [item, project, one] = ["209", ofProject("d1"), ofRequirement("d1", "e1")];
  const said = (id: string, ...words: string[]) => words.map((words) => fieldIn(id, words));
  assert.deepEqual(said(item, "retitled", "title settled", "description changed", "description settled", "moved to Doing", "text changed"), ["title", "title", "description", "description", undefined, undefined]);
  assert.deepEqual(said(one, "demand changed", "demand settled", "text changed", "text settled", "label changed", "placed"), ["title", "title", "description", "description", undefined, undefined]);
  assert.deepEqual(said(project, "text changed", "what is out of scope settled", "renamed", "demand changed"), ["description", "out_of_scope", undefined, undefined]);
});

describe("two texts of one thing", () => {
  const sam = () => ({ person: on.board().people.find(({ name }) => name === "sam@example.com")!, session: "worker" });
  const noor = () => ({ person: on.board().people.find(({ name }) => name === "noor@example.com") ?? on.board().people[2]!, session: "lead" });
  const described = () => on.some(({ description }) => !!description?.includes("- a second try works"));
  const sign = (page: Page, all = "both") => page.getByRole("button", { name: new RegExp(`^See ${all} `) });
  const text = (within: Locator, nth: number) => within.locator(".the-text").nth(nth);
  const foot = (within: Locator) => within.locator("footer .small").innerText();

  test("one is kept, the other can be read in the history, and z takes nothing else back", async () => {
    const item = described();
    const page = await on.open(`board/${item.id}`);
    // What was done before the settling, which z must not reach.
    elsewhere(on.board(), { do: "tag", id: item.id, add: ["before"], remove: [] });
    const second = { was: item.description!, is: item.description!.replace("a second try works", "a second try works too") };
    elsewhere(on.board(), { do: "edit", id: item.id, description: second });
    const [author] = on.there(item.id).history!.slice(-1);
    on.board().besides(`items/${item.id}`, "description", item.description!.replace("a second try works", "a third try works"), noor());
    await sign(page).click();
    const over = dialog(page);
    assert.equal(await over.getByRole("heading", { level: 2 }).innerText(), "Two descriptions, written at the same time");
    assert.deepEqual([await over.locator("ins").allInnerTexts()], [["third", "second", " too"]], "what differs, and no more");
    assert.equal(await foot(over), "The other one leaves the board. It can still be read in the history.");
    assert.equal(await page.evaluate(() => document.activeElement?.className), "scrolls", "no button waits under the next key");
    await over.getByRole("button", { name: /^Keep the description of / }).nth(1).click();
    await until(() => on.there(item.id).description === second.is && !on.there(item.id).description_beside, "the one that was kept");
    await told().getByText(`The description of ${item.number} is settled`).waitFor();
    assert.equal(await sign(page).count(), 0);
    assert.equal(await told().getByRole("button", { name: /Undo/ }).count(), 0);
    await until(() => page.evaluate(() => !!document.activeElement?.closest(".beside")), "the focus on the panel");

    await told().getByRole("button", { name: "See the earlier ones" }).click();
    assert.equal(await over.getByRole("heading", { level: 2 }).innerText(), "Every description it has had");
    await until(async () => (await over.locator(".the-text").count()) === 3, "all three");
    const lines = await over.locator(".change > .small").allInnerTexts();
    assert.deepEqual(lines.map((line) => /, (?!20).*$/.exec(line.replace(/, 20\d\d/, ""))?.[0] ?? ""), [", kept by Kim Ortiz, on the board", ", not kept", ""], "a text that was kept is its writer's, and there once");
    assert.equal(await over.locator(".change > span:first-child").first().innerText(), `${author!.by!.split("@")[0]} in the coding session ${author!.session}`);
    assert.deepEqual(await over.locator("section").evaluateAll((all) => all.map((one) => [...one.querySelectorAll("ins")].map(({ textContent }) => textContent))), [[" too"], ["third"], []], "what each one brought to the text that its writer had");
    await page.keyboard.press("Escape");
    await over.waitFor({ state: "detached" });
    const last = panel(page).locator(".story .event").filter({ hasText: "settled" });
    assert.match(await last.innerText(), /description changed; description settled/);
    assert.deepEqual(await last.getByRole("button").allInnerTexts(), ["description settled"], "one way to the one window");

    await page.keyboard.press("z");
    await told().getByText("A text that was settled stays so. The other one can still be read in the history.").waitFor();
    assert.ok(on.there(item.id).tags.includes("before") && on.there(item.id).description === second.is);
  });

  withEachLetters(test, "a line of the history opens the window at its text, however far back that is", async () => {
    const item = described();
    on.board().versions.most = 3;
    for (let nth = 1; nth <= 7; nth++) {
      elsewhere(on.board(), { do: "edit", id: item.id, description: { was: on.there(item.id).description!, is: `Text ${nth}\n${"line\n".repeat(20)}end` } });
      await new Promise((over) => setTimeout(over, 5));
    }
    const page = await on.open(`board/${item.id}`);
    await panel(page).getByRole("button", { name: /changes before this one/ }).click();
    const lines = panel(page).locator(".story .event").getByRole("button", { name: "description changed" });
    await until(async () => (await lines.count()) === 7, "a line for each");
    await lines.nth(1).press("Enter");
    const over = dialog(page);
    await until(async () => (await over.locator(".the-text").count()) >= 6, "as many as it takes");
    const second = text(over, 5);
    assert.match(await second.innerText(), /^Text 2\n/);
    const [box, scrolls] = [(await over.locator("section").nth(5).boundingBox())!, (await over.locator(".scrolls").boundingBox())!];
    assert.ok(Math.abs(box.y - scrolls.y) < 24, `it stands at the top: ${box.y} in ${scrolls.y}`);
    await over.getByRole("button", { name: "Close" }).click();
    assert.equal(await page.evaluate(() => document.activeElement?.textContent), "description changed", "and back at that line");
    assert.equal(await panel(page).locator(".story .event").getByRole("button", { name: /created|moved/ }).count(), 0);
  });

  test("one is written from three, and what came meanwhile leaves all that was written", async () => {
    const item = described();
    const page = await on.open(`board/${item.id}`);
    on.board().besides(`items/${item.id}`, "title", "What Sam calls it", sam());
    on.board().besides(`items/${item.id}`, "title", "What the third calls it", noor());
    await sign(page, "all three").click();
    const over = dialog(page);
    assert.equal(await foot(over), "The others leave the board. They can still be read in the history.");
    await over.getByRole("button", { name: "Write one from all of them" }).click();
    const box = over.getByRole("textbox");
    await box.fill("What all of them call it");
    assert.equal(await foot(over), "These leave the board. They can still be read in the history.");
    // A fourth is written in the moment before the press, and the page has not heard of it.
    await page.route("**/app/api/changes", () => {});
    on.board().versions.write(`items/${item.id}`, "title", "The fourth", { at: new Date().toISOString() }, { was: "", first: { at: "" }, over: "none" });
    await box.press(send);
    await page.getByRole("alert").getByText("Somebody wrote another one meanwhile, or settled them first. Look at them again.").waitFor();
    await page.getByRole("alert").getByText("What you wrote is there when you open the texts again.").waitFor();
    assert.equal(on.there(item.id).title_beside!.length, 2);
    await sign(page, "all").first().click();
    assert.equal(await over.getByRole("textbox").inputValue(), "What all of them call it");
  });

  /** Somebody else settles it, for the text that was shown second. */
  const settles = (id: string, field: "title" | "description", is: string) => {
    const there = on.there(id);
    elsewhere(on.board(), { do: "edit", id, [field]: { was: "", is, settles: [there[`${field}_version`]!, ...there[`${field}_beside`]!.map(({ version }) => version)] } });
  };

  test("two settle at once, and the second one finds what they wrote", async () => {
    const item = described();
    const page = await on.open(`board/${item.id}`);
    on.board().besides(`items/${item.id}`, "title", "What Sam calls it", sam());
    await sign(page).click();
    const over = dialog(page);
    await over.getByRole("button", { name: "Write one from both" }).click();
    assert.equal(await over.getByRole("button", { name: /^Keep the/ }).count(), 0, "no other button takes what is written with it");
    await over.getByRole("textbox").fill("Mine, from both");
    // The page hears of nothing from here on: what it had asked for before is answered with the tag, and it reads the whole work item once more for that.
    await page.route("**/app/api/changes", () => {});
    const isRead = page.waitForResponse("**/app/api/item");
    elsewhere(on.board(), { do: "tag", id: item.id, add: ["heard"], remove: [] });
    await page.getByText("heard", { exact: true }).first().waitFor({ state: "attached" });
    await (await isRead).finished();
    settles(item.id, "title", "What Sam calls it");
    await over.getByRole("textbox").press(send);
    await page.getByRole("alert").getByText("Somebody wrote another one meanwhile, or settled them first.").waitFor();
    await page.unroute("**/app/api/changes");
    await panel(page).getByText("What you wrote from several titles is not on the board.").waitFor();
    await panel(page).getByRole("button", { name: "See what you wrote" }).click();
    assert.equal(await over.getByRole("region", { name: "What you wrote" }).locator(".the-text").innerText(), "Mine, from both");
    await over.getByRole("button", { name: "Let go of what I wrote" }).click();
    await over.waitFor({ state: "detached" });
    assert.equal(await page.getByRole("button", { name: "See what you wrote" }).count(), 0);
    assert.equal(await page.getByRole("alert").getByText("when you open the texts again").count(), 0, "and nothing says that it is there");
    assert.equal(on.there(item.id).title, "What Sam calls it");
  });

  test("what was sent and is refused after the page was loaded anew is there again", async () => {
    const item = described();
    const page = await on.open(`board/${item.id}`);
    on.board().besides(`items/${item.id}`, "description", "Sam's text", sam());
    await sign(page).click();
    await dialog(page).getByRole("button", { name: "Write one from both" }).click();
    await dialog(page).getByRole("textbox").fill("Half an hour of words");
    await page.route("**/app/api/act", (route) => route.abort());
    await dialog(page).getByRole("textbox").press(send);
    await dialog(page).waitFor({ state: "detached" });
    on.board().besides(`items/${item.id}`, "description", "A third", noor());
    await page.unroute("**/app/api/act");
    await page.reload();
    await page.getByRole("alert").getByText("What you wrote is there when you open the texts again.").waitFor();
    await sign(page, "all three").click();
    assert.equal(await dialog(page).getByRole("textbox").inputValue(), "Half an hour of words");
    await dialog(page).getByText("One more came while you had this open.").waitFor();
    // It is sent again once that one was seen, and what told of the first time goes.
    await dialog(page).getByRole("button", { name: "Show it" }).click();
    await dialog(page).getByRole("textbox").press(send);
    await until(() => on.there(item.id).description === "Half an hour of words", "it is settled");
    await until(async () => (await page.getByRole("alert").getByText("when you open the texts again").count()) === 0, "nothing says that it was not done");
  });

  withEachLetters(test, "one that comes while somebody writes is not settled before it was shown", async () => {
    const item = described();
    const page = await on.open(`board/${item.id}`);
    on.board().besides(`items/${item.id}`, "description", `Sam's text\n${"line\n".repeat(60)}`, sam());
    await sign(page).click();
    const over = dialog(page);
    await over.getByRole("button", { name: "Write one from both" }).click();
    const box = over.getByRole("textbox");
    await box.fill("From the two");
    on.board().besides(`items/${item.id}`, "description", "The third one", noor());
    await over.getByText("One more came while you had this open.").waitFor();
    await box.press(send);
    const one = over.locator("section").filter({ hasText: "The third one" });
    await until(() => one.evaluate((one) => one === document.activeElement), "the one that came, before its reader");
    assert.equal(on.there(item.id).description_beside!.length, 2, "nothing is settled yet");
    assert.equal(await box.inputValue(), "From the two");
    await box.press(send);
    await until(() => on.there(item.id).description === "From the two" && !on.there(item.id).description_beside, "all of them settled");
  });

  test("whoever writes one can let go of it, and then keep another", async () => {
    const item = described();
    const page = await on.open(`board/${item.id}`);
    on.board().besides(`items/${item.id}`, "title", "What Sam calls it", sam());
    await sign(page).click();
    const over = dialog(page);
    await over.getByRole("button", { name: "Write one from both" }).click();
    await over.getByRole("button", { name: "Do not write one" }).click();
    await over.getByRole("button", { name: "Write one from both" }).click();
    await over.getByRole("textbox").fill("No, not this");
    await over.getByRole("button", { name: "Let go of what I wrote" }).click();
    assert.equal(await page.evaluate(() => document.activeElement?.className), "scrolls");
    await over.getByRole("button", { name: /^Keep the title of / }).first().click();
    await until(() => !on.there(item.id).title_beside, "settled");
    assert.equal(await page.getByRole("button", { name: "See what you wrote" }).count(), 0);
  });

  test("the earlier ones are asked for again when that failed, and when what stands is another", async () => {
    const item = described();
    on.board().versions.most = 3;
    for (let nth = 1; nth <= 7; nth++) {
      elsewhere(on.board(), { do: "edit", id: item.id, description: { was: on.there(item.id).description!, is: `Text ${nth}` } });
      await new Promise((over) => setTimeout(over, 5));
    }
    const page = await on.open(`board/${item.id}`);
    await panel(page).locator(".story").getByRole("button", { name: "description changed" }).last().click();
    const over = dialog(page);
    const more = over.getByRole("button", { name: /^Show the/ });
    await more.waitFor();
    const had = await over.locator(".the-text").count();
    await page.route("**/app/api/texts", (route) => route.abort());
    await more.click();
    const failed = over.locator(".scrolls").getByRole("alert");
    await failed.waitFor();
    await page.unroute("**/app/api/texts");
    await more.click();
    await until(async () => (await over.locator(".the-text").count()) > had, "more of them");
    assert.equal(await failed.count(), 0);
    const now = await over.locator(".the-text").count();
    elsewhere(on.board(), { do: "edit", id: item.id, description: { was: "Text 7", is: "Text 8" } });
    await until(async () => (await text(over, 0).innerText()) === "Text 8", "the one that stands now");
    assert.ok((await over.locator(".the-text").count()) >= now, "and as many as were there");
  });

  /** Holds the answers for the earlier texts back until it is called. */
  const holds = async (page: Page) => {
    let lets = () => {};
    const until = new Promise<void>((over) => (lets = over));
    await page.route("**/app/api/texts", async (route) => {
      await until;
      await route.continue();
    });
    return lets;
  };
  const sevenTexts = async (id: string) => {
    on.board().versions.most = 3;
    for (let nth = 1; nth <= 7; nth++) {
      elsewhere(on.board(), { do: "edit", id, description: { was: on.there(id).description!, is: `Text ${nth}` } });
      await new Promise((over) => setTimeout(over, 5));
    }
  };

  test("a settling that comes while the earlier ones are read is shown, whatever is pressed meanwhile", async () => {
    const item = described();
    await sevenTexts(item.id);
    const page = await on.open(`board/${item.id}`);
    on.board().besides(`items/${item.id}`, "description", "Sam's text", sam());
    await sign(page).waitFor();
    await panel(page).locator(".story").getByRole("button", { name: "description changed" }).last().click();
    const over = dialog(page);
    await over.getByText("not settled yet").waitFor();
    const lets = await holds(page);
    const asked = page.waitForRequest("**/app/api/texts");
    settles(item.id, "description", "Text 7");
    await asked;
    // It says that it cannot be pressed now, and somebody was faster.
    await over.getByRole("button", { name: /^Show the/ }).evaluate((one: HTMLElement) => one.click());
    lets();
    await over.getByText(/, kept by .*, on the board/).waitFor();
    assert.equal(await over.getByText("not settled yet").count(), 0);
    const all = await over.locator(".the-text").allInnerTexts();
    assert.equal(new Set(all).size, all.length, "each is there once");
  });

  test("a line far back is reached, also when somebody settles on the way there", async () => {
    const item = described();
    await sevenTexts(item.id);
    const page = await on.open(`board/${item.id}`);
    on.board().besides(`items/${item.id}`, "description", "Sam's text", sam());
    await sign(page).waitFor();
    await panel(page).getByRole("button", { name: /changes before this one/ }).click();
    const first = panel(page).locator(".story .event").getByRole("button", { name: "description changed" }).first();
    let nth = 0;
    let lets = () => {};
    const second = new Promise<void>((over) => (lets = over));
    await page.route("**/app/api/texts", async (route) => {
      if (++nth === 2) await second;
      await route.continue().catch(() => {});
    });
    await first.click();
    await until(() => nth === 2, "the second part asked for");
    settles(item.id, "description", "Text 7");
    await until(() => nth > 2, "it is read anew");
    lets();
    await dialog(page).getByText("Text 1", { exact: true }).waitFor();
  });

  test("a box that was emptied leaves nothing to see", async () => {
    const item = described();
    const page = await on.open(`board/${item.id}`);
    on.board().besides(`items/${item.id}`, "title", "What Sam calls it", sam());
    await sign(page).click();
    await dialog(page).getByRole("button", { name: "Write one from both" }).click();
    await dialog(page).getByRole("textbox").fill("");
    await page.keyboard.press("Escape");
    await dialog(page).waitFor({ state: "detached" });
    settles(item.id, "title", "What Sam calls it");
    await until(async () => (await sign(page).count()) === 0, "settled");
    assert.equal(await page.getByRole("button", { name: "See what you wrote" }).count(), 0);
  });

  test("the earlier ones say what is so once the settling is answered", async () => {
    const item = described();
    const page = await on.open(`board/${item.id}`);
    on.board().besides(`items/${item.id}`, "description", "Sam's text", sam());
    await sign(page).click();
    await page.route("**/app/api/act", async (route) => {
      await new Promise((over) => setTimeout(over, 1000));
      await route.continue();
    });
    await dialog(page).getByRole("button", { name: /^Keep the/ }).nth(1).click();
    await told().getByRole("button", { name: "See the earlier ones" }).click();
    await dialog(page).getByText(/, kept by Kim Ortiz, on the board/).waitFor();
    assert.equal(await dialog(page).getByText("not settled yet").count(), 0);
  });

  test("a requirement that holds keeps its mark, and what a project is not to do opens by itself", async () => {
    withProjects(on.board());
    const held = requirement(1);
    const page = await on.open(`projects/${LANTERN}`);
    const row = page.locator(`[id="${held}"]`);
    const was = await row.locator(".how-true").innerText();
    on.board().besides(`requirements/${held}`, "text", "It asks for the same, in Sam's words.", sam());
    await sign(row as never as Page).waitFor();
    assert.match(await row.innerText(), /at the same time[^]*It asks for the same, in Sam's words\./, "the sign stands above the text");
    await sign(row as never as Page).click();
    const over = dialog(page);
    await over.getByText(/is said to hold.*and that stays/).waitFor();
    await over.getByRole("button", { name: /^Keep the text of / }).first().click();
    await told().getByText(/^The text of R\d+ is settled/).waitFor();
    await until(async () => (await sign(row as never as Page).count()) === 0, "the sign gone");
    assert.equal(await row.locator(".how-true").innerText(), was);
    assert.equal(await page.evaluate(() => document.activeElement?.id), held);

    on.board().besides(`projects/${LANTERN}`, "out_of_scope", "What Sam leaves out.", sam());
    await page.locator(".scope").getByText("dana wrote another text at the same time.").waitFor();
    await page.locator(".scope").getByRole("button", { name: /^See both / }).click();
    await over.getByRole("button", { name: /^Keep the text on what it is not to do of / }).nth(1).click();
    await told().getByText(/^What .+ is not to do is settled/).waitFor();
  });

  test("somebody else settles it while the window is open", async () => {
    const item = described();
    const page = await on.open(`board/${item.id}`);
    on.board().besides(`items/${item.id}`, "description", "Sam's own", sam());
    await sign(page).click();
    await dialog(page).getByRole("button", { name: "Write one from both" }).click();
    await dialog(page).getByRole("textbox").fill("Sam's half");
    settles(item.id, "description", "Sam's own");
    await dialog(page).getByText("It is settled meanwhile, and what you wrote is not on the board. What differs is underlined.").waitFor();
    await until(() => page.evaluate(() => document.activeElement?.className === "scrolls" && document.activeElement.scrollTop === 0), "the top, which says so");
    assert.deepEqual(await dialog(page).getByRole("region").evaluateAll((all) => all.map((one) => one.getAttribute("aria-label"))), ["The description on the board", "What you wrote"]);
    assert.deepEqual(await dialog(page).locator("ins").allInnerTexts(), ["own", "half"]);
    await dialog(page).getByRole("button", { name: "Let go of what I wrote" }).click();
    await dialog(page).waitFor({ state: "detached" });
  });

  withEachLetters(test, "both windows stand on a phone, and nothing leaves them", async () => {
    const item = described();
    const page = await on.open(`board/${item.id}`);
    await page.setViewportSize({ width: 390, height: 844 });
    on.board().besides(`items/${item.id}`, "description", `${item.description} ${"w".repeat(120)}`, sam());
    const fits = () => dialog(page).evaluate((one) => [...one.querySelectorAll("*")].filter((at) => at.getBoundingClientRect().right > one.getBoundingClientRect().right + 0.5).map((at) => at.outerHTML.slice(0, 80)));
    const isInSight = async (name: RegExp) => {
      const box = (await dialog(page).getByRole("button", { name }).last().boundingBox())!;
      assert.ok(box.y + box.height <= 844, `${name} at ${box.y}`);
    };
    await sign(page).click();
    assert.deepEqual(await fits(), []);
    await isInSight(/^Write one/);
    await dialog(page).getByRole("button", { name: "Write one from both" }).click();
    assert.deepEqual(await fits(), []);
    await isInSight(/^Use this one/);
    const [name, scrolls] = [(await dialog(page).getByText("One from both").boundingBox())!, (await dialog(page).locator(".scrolls").boundingBox())!];
    assert.ok(name.y >= scrolls.y - 1 && name.y < scrolls.y + scrolls.height, `its name is in sight: ${name.y} in ${scrolls.y}`);
    await page.keyboard.press("Escape");
    await panel(page).locator(".story").getByRole("button", { name: "description changed" }).last().click();
    await dialog(page).getByText("What each one brought is underlined.").waitFor();
    await until(async () => (await dialog(page).locator("section").count()) === 2, "both of them");
    assert.deepEqual((await dialog(page).locator(".change > .small").allInnerTexts()).map((line) => line.split(", ").at(-1)), ["on the board", "not settled yet"]);
    assert.deepEqual(await fits(), []);
    await isInSight(/^Close/);
  });
});
