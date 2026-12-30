// A board of another tool as it would look here (work item 758): the words for what does not come, who is who, where a list goes, and
// that nothing on the page can be opened, moved or brought.

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { after, before, describe, test } from "node:test";
import type { Browser, Page } from "playwright-core";
import { arriving, differences, goals, hueOf, isMatched, listsOf, shownOf, whoIsWho } from "../src/core/look.ts";
import type { LeftThere, LookAnswer, PersonThere } from "../src/shapes.ts";
import type { LookName } from "../standin/look.ts";
import { TEAMS } from "../standin/server.ts";
import { BROWSERS, dialog, KINDS, Session, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";

const examples = JSON.parse(await readFile(join(import.meta.dirname, "../examples/look.json"), "utf8")) as { answers: { result: LookAnswer } }[];
const [empty, work, , open] = examples.map(({ answers }) => answers.result) as [LookAnswer, LookAnswer, LookAnswer, LookAnswer];
const said = (beside: LookAnswer["beside"]) => differences(beside).map(({ what, then }) => `${what} ${then}`);
const left = (...left: Partial<LeftThere>[]): LookAnswer["beside"] => ({ ...empty.beside, left: left.map((one) => ({ why: "files", board: "Ferry app", count: 1, ...one })) });

test("what does not come is said with its card and its reason, and by how many there are", () => {
  assert.deepEqual(said(empty.beside), [
    "One password. “Test shop login” has one in its text. The card comes, and the password does not.",
    "Files stay on Trello. A card that has some says so, with a link.",
    "Due dates become a line under the text.",
    "2 comments by Per Holm, who is not on the Trello board. They stay on Trello.",
    "27 archived cards. They stay on Trello, and you can bring them later.",
  ]);
  assert.equal(said(open.beside)[0], "One long title. Card 604 has one of 365 characters. It is cut here, and stands whole under the text.");
  const card = (card: number, title: string, count = 1): Partial<LeftThere> => ({ why: "password", card, title, count });
  assert.deepEqual(said(left(card(1, "A", 2))), ["2 passwords. “A” has them in its text. The card comes, and the passwords do not."]);
  assert.deepEqual(said(left(card(1, "A"), card(2, "B"), card(3, "C"), card(4, "D"))), ["4 passwords. “A”, “B” and 2 other cards have them in their text. The cards come, and the passwords do not."]);
  assert.deepEqual(said(left({ why: "strangers", name: "Per" }, { why: "strangers", name: "Ana", count: 1200 })), ["1,201 comments by Per and Ana, who are not on the Trello board. They stay on Trello."]);
  assert.deepEqual(said(left({ why: "missing_comments", card: 4, count: 2 })), ["2 comments did not come. Trello counts them on card 4 and does not hand them out."]);
  assert.deepEqual(said(left({ why: "archived_cards" }, { why: "lines" })), ["One archived card. It stays on Trello, and you can bring it later.", "One separator between cards. It stays on Trello."]);
  assert.deepEqual(said({ ...left(), boards: [{ ...empty.beside.boards[0]!, uses: ["votes", "stickers"] }] }), ["With no place here: votes and stickers. They stay on Trello."]);
  // Every reason of the server has words, or a part of its own.
  const WHYS: Record<LeftThere["why"], true> = {
    closed_board: true, other_workspace: true, too_many_cards: true, empty_lists: true, joined_lists: true, cut_list: true, too_many_people: true, long_title: true, password: true, long_text: true,
    long_ticks: true, too_many_labels: true, changed_label: true, files: true, due_dates: true, strangers: true, old_comments: true, missing_comments: true, own_comments: true, archived_cards: true,
    lines: true, mirrors: true, links: true, templates: true,
  };
  for (const why of Object.keys(WHYS) as LeftThere["why"][]) for (const many of [1, 2]) {
    const of = left(...Array.from({ length: many }, (_, at) => ({ why, name: `N${at}`, title: `T${at}`, card: at + 1, count: many, of: ["O"] })));
    const words = [...said(of), ...(listsOf(of, 24)?.said ?? []).map(({ what, then }) => `${what} ${then}`)];
    assert.ok(words.length > 0, why);
    for (const one of words) assert.doesNotMatch(one, /undefined|NaN/, why);
  }
});

test("the lists that are one here, and those that do not come, are named", () => {
  assert.equal(listsOf(empty.beside, 24), undefined);
  assert.deepEqual(listsOf(open.beside, 24), {
    title: "30 lists there, 24 here", isOver: true, isJoined: true,
    said: [{ what: "4 empty lists", then: "do not come." }, { what: "Done 2024, Done 2025 and Done 2026", then: "become one list, Done." }],
  });
  // Every card stands in a list that is drawn, and a list of the team's own that nothing goes to is not.
  for (const { board, beside } of [empty, work, open]) assert.equal(arriving(shownOf(board), beside).reduce((sum, { items }) => sum + items.length, 0), board.items.length);
  assert.deepEqual(arriving(shownOf(work.board), work.beside).map(({ list }) => list.name), ["Ideas", "Todo", "Doing", "Review", "Done"]);
});

test("a list goes to one of the team's, or with another one that comes", () => {
  assert.deepEqual([isMatched(empty.beside, {}), isMatched(work.beside, {})], [false, true]);
  const [ideas, next] = work.beside.lists;
  assert.deepEqual(goals(work.board, work.beside, ideas!, {}).map(({ goes }) => goes), [{ to: "todo" }, { to: "doing" }, { to: "review" }, { to: "done" }]);
  assert.deepEqual(goals(work.board, work.beside, next!, {})[0], { list: { key: "ideas", name: "Ideas" }, goes: { with: ideas!.id } });
  // On a board that is empty every list is made for one there, also "Done", which the board has now under the same key.
  assert.ok(goals(empty.board, empty.beside, empty.beside.lists[0]!, {}).every(({ goes }) => "with" in goes));
});

test("people are called by their first names, and by the whole where two would be alike", () => {
  const you = "00000000000000c1";
  assert.deepEqual(whoIsWho(empty.beside, you, true), {
    same: "Dana and Sam have the same names here and there. Change it if it is somebody else.",
    others: "Jonas and Mira come along as people of the board. They cannot open it until you invite them.",
  });
  const person = (name: string, here: boolean): PersonThere => ({ id: name, name, username: "", person_id: name, here, ...(here && { guessed: true as const }) });
  const who = (...people: PersonThere[]) => whoIsWho({ ...empty.beside, people }, you, false);
  assert.deepEqual(who(person("Dana Reed", true), person("Dana Holt", false)), {
    same: "Dana Reed has the same name here and there. Change it if it is somebody else.",
    others: "Dana Holt comes along as a person of the board. They cannot open it until they are invited.",
  });
  assert.match(who(...["A", "B", "C", "D"].map((name) => person(name, true))).same!, /^4 people have the same names/);
  assert.deepEqual([hueOf("green"), hueOf("green_dark"), hueOf("black")], [150, 150, undefined]);
});

const its = (page: Page) => page.locator(".look");
const head = (page: Page, key: string) => page.locator(`[data-list="${key}"] h2`);
const choose = async (page: Page, of: string, to: string) => {
  await its(page).getByRole("button", { name: of }).click();
  await dialog(page).getByRole("option", { name: to }).click();
};

for (const name of BROWSERS) describe(`the look at a Trello board, in ${name}`, () => {
  let browser: Browser;
  before(async () => void (browser = await KINDS[name].launch()));
  after(() => browser.close());

  async function start(look: LookName = "empty") {
    const on = await Session.start({ browser });
    on.server.switches.trials.set(`${TEAMS.ours} trello`, "everybody");
    on.server.switches.look = look;
    const page = await on.open("trello");
    await its(page).getByRole("heading", { level: 1 }).waitFor();
    return { on, page };
  }

  test("it is drawn as the board is, and nothing on it can be pressed, moved or brought", async () => {
    const { on, page } = await start();
    try {
      await page.getByText("22 cards. None of them is on the board yet.").waitFor();
      assert.deepEqual(await page.locator(".column h2").allTextContents(), ["Ideas 6", "Next up 6", "In progress 3", "Waiting for review 2", "Done 5"]);
      const cards = page.locator(".board[data-look] .card");
      assert.match(await cards.first().innerText(), /12[\s\S]+Show the café's menu on the crossing page/);
      assert.equal(await page.locator(".board[data-look] :is(a, button, input)").count(), 0);
      assert.equal(await cards.first().evaluate((card) => getComputedStyle(card).cursor), "auto");
      assert.ok(!(await page.getByRole("button", { name: "New work item" }).isVisible()));
      // Its button says that it cannot, to whoever only hears the page too, and does nothing.
      const bring = its(page).getByRole("button", { name: "Bring it here" });
      assert.notEqual(await page.evaluate(() => document.activeElement?.textContent), "Bring it here");
      assert.equal(await bring.getAttribute("aria-disabled"), "true");
      assert.equal(await bring.evaluate((button) => document.getElementById(button.getAttribute("aria-describedby")!)!.textContent), "So far you can only look. Nothing can be brought here yet.");
      await bring.focus();
      await page.keyboard.press("Enter");
      assert.equal(on.server.asked.get("act") ?? 0, 0);
      await its(page).getByRole("button", { name: "Not now" }).click();
      await page.waitForURL(/\/board$/);
    } finally {
      await on.end();
    }
  });

  test("where a list goes and who somebody is are chosen, and the board is drawn with it", async () => {
    const { on, page } = await start("work");
    try {
      await head(page, "ideas").waitFor();
      await choose(page, "Where Ideas goes", "Todo");
      await until(async () => (await head(page, "todo").textContent()) === "Todo 12", "the cards of both in one list");
      assert.equal(await head(page, "ideas").count(), 0);
      await its(page).getByText("Jonas and Mira come along").waitFor();
      await choose(page, "Who Jonas Beck is", "pat");
      await its(page).getByText("Mira comes along").waitFor();
      // The first choice is still there.
      assert.equal(await head(page, "todo").textContent(), "Todo 12");
      await choose(page, "Who Jonas Beck is", "Not in the team");
      await its(page).getByText("Jonas and Mira come along").waitFor();

      // One that is refused changes nothing, and is said.
      on.server.switches.failing.set("look", { code: "unavailable", message: "The server is busy.", retryable: true });
      await choose(page, "Where Next up goes", "Doing");
      await its(page).getByRole("alert").getByText("The server is busy. Nothing was changed.").waitFor();
      assert.equal(await head(page, "todo").textContent(), "Todo 12");
      on.server.switches.failing.clear();
      await choose(page, "Where Next up goes", "Doing");
      await until(async () => (await head(page, "doing").textContent()) === "Doing 9", "the choice made again");
      assert.equal(await its(page).getByRole("alert").count(), 0);
    } finally {
      await on.end();
    }
  });

  withEachLetters(test, "a public board with thirty lists says who can read it, and lets the lists that are one be others", async () => {
    const { on, page } = await start("public");
    try {
      await its(page).getByText("Ferry app is public on Trello.").waitFor();
      await its(page).getByRole("heading", { name: "30 lists there, 24 here" }).waitFor();
      assert.equal(await page.locator(".column").count(), 24);
      assert.equal(await its(page).getByRole("heading", { name: "Where each list goes" }).count(), 0);
      await its(page).getByRole("button", { name: "Choose others" }).click();
      assert.equal(await its(page).getByRole("button", { name: /^Where .* goes: / }).count(), 30);
      // A name over two lines has every head as high as its own, and is whole for whoever rests there.
      const heads = await page.locator(".column > header").evaluateAll((all) => all.map((head) => Math.round(head.getBoundingClientRect().height)));
      assert.equal(new Set(heads).size, 1);
      assert.ok(await page.locator(".lists[data-long]").count());
      assert.equal(await page.getByTitle("Old ideas from the harbour office").first().count(), 1);
    } finally {
      await on.end();
    }
  });

  withEachLetters(test, "on a phone all of it is one page, whose last line is above the two buttons at its end", async () => {
    const { on, page } = await start("public");
    try {
      await page.setViewportSize({ width: 390, height: 844 });
      await until(() => page.locator(".stage").evaluate((stage) => (stage.scrollTo(0, 1e6), stage.scrollTop > 0)), "a page that scrolls");
      const [last, buttons] = [await its(page).locator(".body p").last().boundingBox(), await its(page).locator("footer").boundingBox()];
      assert.ok(last!.y > 0 && last!.y + last!.height <= buttons!.y && buttons!.y + buttons!.height <= 844, JSON.stringify([last, buttons]));
      assert.ok(await its(page).evaluate((look) => [look, ...look.querySelectorAll("*")].every((one) => !["auto", "scroll"].includes(getComputedStyle(one).overflowY) || one.scrollHeight <= one.clientHeight)), "nothing in it scrolls by itself");
    } finally {
      await on.end();
    }
  });

  withEachLetters(test, "what is told stands clear above its two buttons", async () => {
    const { on, page } = await start();
    try {
      await page.locator(".side").getByRole("link", { name: "Board", exact: true }).click();
      await page.locator(".board .card").first().hover();
      await page.keyboard.press("x");
      await dialog(page).getByRole("combobox").fill("Done");
      await page.keyboard.press("Enter");
      const told = page.locator(".told [role=status] > div");
      await told.waitFor();
      await told.hover();
      await page.keyboard.press("ControlOrMeta+k");
      await page.keyboard.type("A Trello board");
      await page.keyboard.press("Enter");
      await its(page).getByRole("button", { name: "Not now" }).waitFor();
      for (const width of [1280, 390, 320]) {
        await page.setViewportSize({ width, height: 720 });
        const [above, below] = [await told.boundingBox(), await its(page).locator("footer").boundingBox()];
        assert.ok(above!.y + above!.height <= below!.y, `at ${width}: ${JSON.stringify([above, below])}`);
      }
    } finally {
      await on.end();
    }
  });

  test("it is there for whom it is on for, and goes when it is turned off", async () => {
    const on = await Session.start({ browser });
    try {
      const page = await on.open("trello");
      await page.waitForURL(/\/board$/);
      assert.equal(await page.locator(".side").getByRole("link", { name: "Trello" }).count(), 0);
      assert.equal(on.server.asked.get("look") ?? 0, 0);
      const of = `${TEAMS.ours} trello`;
      on.server.switches.look = "empty";
      on.server.switches.trials.set(of, "everybody");
      await on.open("board");
      await page.locator(".side").getByRole("link", { name: "Trello" }).click();
      await its(page).getByRole("heading", { level: 1 }).waitFor();
      on.server.switches.trials.delete(of);
      await choose(page, "Who Jonas Beck is", "pat");
      await page.getByText("This page is no longer on for you.").waitFor();
      assert.equal(await page.locator(".side").getByRole("link", { name: "Trello" }).count(), 0);
    } finally {
      await on.end();
    }
  });
});
