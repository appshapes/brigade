// What somebody else gave the person (work item 640): a work item that is theirs now, or that waits on them, is marked as new on their
// Home until they open it.

import assert from "node:assert/strict";
import { test } from "node:test";
import type { Locator, Page } from "playwright-core";
import { gaveAt } from "../standin/board.ts";
import { elsewhere } from "../standin/server.ts";
import { BROWSERS, KINDS, panel, saysToo, Session, until } from "./browser.ts";

const part = (page: Page, name: string): Locator => page.getByRole("region", { name });
const heading = (page: Page, name: string): Promise<string> => part(page, name).locator("h2").innerText();
const [YOURS, WAITS] = ["Your work", "Work that waits on you"];
const dots = (page: Page, name: string): Locator => part(page, name).locator(".fresh-dot");
const ids = (page: Page, name: string): Promise<(string | null)[]> => part(page, name).locator("a[data-id]").evaluateAll((all) => all.map((one) => one.getAttribute("data-id")));

for (const browser of BROWSERS) {
  const each = (name: string, run: (session: Session, page: Page, you: string) => Promise<void>) =>
    test(`${browser}: ${name}`, async () => {
      const opened = await KINDS[browser].launch();
      const session = await Session.start({ browser: opened });
      const board = session.board();
      const you = board.people[0]!.id;
      // Two work items are theirs, and nothing waits on them.
      let left = 2;
      for (const { whole } of board.held.values()) {
        whole.comments = [];
        delete whole.waits_on;
        if (whole.assignee_id === you && !whole.kind && whole.state === "open" && left-- <= 0) {
          delete whole.assignee;
          delete whole.assignee_id;
        }
      }
      try {
        await run(session, session.page, you);
      } catch (error) {
        await session.end().catch((faults: Error) => saysToo(error as Error, faults.message));
        await opened.close();
        throw error;
      }
      await session.end();
      await opened.close();
    });

  each("more new ones than their Home shows are counted in its last line", async (session, page, you) => {
    // Ten that stand on the lists: neither finished nor put off, and under no roadmap item that may be.
    const next = () => session.some(({ assignee_id, list, roadmap }) => assignee_id !== you && ["todo", "doing", "review"].includes(list) && !roadmap);
    for (let n = 0; n < 10; n++) elsewhere(session.board(), { do: "assign", id: next().id, to: { person_id: you } });
    await session.open("home");
    await until(async () => (await heading(page, YOURS)) === "Your work 12, 10 new", "all to be counted");
    assert.equal(await dots(page, YOURS).count(), 8);
    assert.equal(await part(page, YOURS).locator(".more").innerText(), "4 more on the board, 2 new");
  });

  each("what is urgent stands before what is new, and neither hides that the other is there", async (session, page, you) => {
    const [first, given] = [session.some(({ assignee_id }) => assignee_id === you), session.some(({ assignee_id }) => !assignee_id)];
    await session.open("home");
    await until(async () => (await heading(page, YOURS)).trim() === "Your work 2", "what was there");
    elsewhere(session.board(), { do: "assign", id: given.id, to: { person_id: you } });
    elsewhere(session.board(), { do: "urgent", id: first.id, is: true });
    await until(async () => (await ids(page, YOURS)).slice(0, 2).join() === [first.id, given.id].join(), "the urgent one, then the new one");
    assert.equal(await heading(page, YOURS), "Your work 3, 1 new");
    elsewhere(session.board(), { do: "urgent", id: given.id, is: true });
    await until(async () => (await ids(page, YOURS)).slice(0, 2).join() === [given.id, first.id].join(), "of two urgent ones, the new one first");
    const line = part(page, YOURS).locator(`a[data-id="${given.id}"]`);
    assert.equal(await line.locator(".urgent").count(), 1);
    assert.equal(await part(page, YOURS).locator(`li:has(a[data-id="${given.id}"]) .fresh-dot`).count(), 1);
  });

  each("a work item that somebody assigned to them stands first and is new until they open it", async (session, page, you) => {
    const item = session.some(({ assignee_id }) => !assignee_id);
    await session.open("home");
    await until(async () => (await heading(page, YOURS)).trim() === "Your work 2", "what was there, and none of it new");
    elsewhere(session.board(), { do: "assign", id: item.id, to: { person_id: you } });
    await until(async () => (await heading(page, YOURS)) === "Your work 3, 1 new", "it to be new");
    assert.equal((await ids(page, YOURS))[0], item.id);
    assert.equal(await dots(page, YOURS).count(), 1);
    assert.equal(await part(page, YOURS).locator("a.fresh .said", { hasText: "new" }).count(), 1, "a screen reader hears it");
    // Another load of the page has it so still.
    await page.reload();
    await until(async () => (await heading(page, YOURS)) === "Your work 3, 1 new", "it to be new still");
    // A change of it that is no gift leaves it as it is, and opening it takes the mark.
    await part(page, YOURS).locator(`a[data-id="${item.id}"]`).click();
    await panel(page).getByRole("textbox", { name: "Comment" }).waitFor();
    await until(async () => (await heading(page, YOURS)) === "Your work 3", "the mark gone");
    assert.equal((await ids(page, YOURS))[0], item.id, "nothing goes from under the pointer");
    await page.keyboard.press("Escape");
    elsewhere(session.board(), { do: "tag", id: item.id, add: ["later"], remove: [] });
    await page.reload();
    await until(async () => (await heading(page, YOURS)) === "Your work 3", "no mark after a load");
    assert.equal(await dots(page, YOURS).count(), 0);
  });

  each("what waits on them, and a question that asks them, are new until they are opened, each by itself", async (session, page, you) => {
    const [item, other] = [session.some(({ assignee_id }) => !assignee_id), session.some(({ assignee_id }) => assignee_id === you)];
    await session.open("home");
    await until(async () => (await heading(page, YOURS)) === "Your work 2", "the page");
    elsewhere(session.board(), { do: "waits", id: item.id, on: [{ member: "", member_id: you, for: "a yes to the design" }] });
    elsewhere(session.board(), { do: "add-decision", in: `items/${other.id}`, question: "One page or two?", options: [], of: { person_id: you } });
    await page.reload();
    await until(async () => (await heading(page, WAITS)) === "Work that waits on you 2 new", "both to be new");
    await part(page, WAITS).locator(`a[data-id="${item.id}"]`).click();
    await until(async () => (await heading(page, WAITS)) === "Work that waits on you 2, 1 new", "one of them opened");
    await page.keyboard.press("Escape");
    // Whoever opens the answer has seen the question.
    await part(page, WAITS).getByRole("button", { name: /^Answer: / }).click();
    await until(async () => (await heading(page, WAITS)) === "Work that waits on you 2", "both seen");
    await page.keyboard.press("Escape");
    // The same words again are no news, and others are.
    const wait = (words: string) => ({ member: "", member_id: you, for: words });
    elsewhere(session.board(), { do: "waits", id: item.id, on: [wait("a yes to the design"), wait("a day")] });
    await page.reload();
    await until(async () => (await heading(page, WAITS)) === "Work that waits on you 3, 1 new", "the other words alone to be new");
    assert.equal(await dots(page, WAITS).count(), 1);
    assert.match(await part(page, WAITS).locator("li", { has: page.locator(".fresh-dot") }).innerText(), /a day/);
  });

  each("what they take themselves is not new, and what a teammate gives in the app is", async (session, page, you) => {
    const item = session.some(({ assignee_id }) => !assignee_id);
    const [kim, dana] = session.board().people as [{ id: string; name: string }, { id: string; name: string }];
    await session.open("home");
    await until(async () => (await heading(page, YOURS)) === "Your work 2", "the page");
    session.board().act("own", { do: "assign", id: item.id, to: { person_id: you } }, { person: kim });
    await until(async () => (await heading(page, YOURS)) === "Your work 3", "their own");
    assert.equal(await dots(page, YOURS).count(), 0);
    const by = { person: dana };
    session.board().act("off", { do: "assign", id: item.id, to: null }, by);
    session.board().act("on", { do: "assign", id: item.id, to: { person_id: you } }, by);
    await until(async () => (await heading(page, YOURS)) === "Your work 3, 1 new", "the teammate's");
    // Put off, it is on no list and is no news. Taken up again it still is.
    session.board().act("later", { do: "state", id: item.id, is: "later" }, by);
    await until(async () => (await heading(page, YOURS)) === "Your work 2", "it put off");
    session.board().act("back", { do: "state", id: item.id, is: "open" }, by);
    await until(async () => (await heading(page, YOURS)) === "Your work 3, 1 new", "it taken up again");
  });

  each("in a browser that is new to them, what was given long ago is not new and what came this week is", async (session, page, you) => {
    const [item, old] = [session.some(({ assignee_id }) => !assignee_id), session.some(({ assignee_id }) => assignee_id === you)];
    const give = (id: string) => elsewhere(session.board(), { do: "assign", id, to: { person_id: you } });
    const day = (days: number) => new Date(Date.now() - days * 24 * 3600 * 1000).toISOString();
    elsewhere(session.board(), { do: "assign", id: old.id, to: null });
    give(old.id);
    give(item.id);
    gaveAt(session.there(old.id), day(8));
    gaveAt(session.there(item.id), day(6));
    await session.open("home");
    await until(async () => (await heading(page, YOURS)) === "Your work 3, 1 new", "this week's alone");
    assert.equal((await ids(page, YOURS))[0], item.id);
    // From the last look on, where the browser knew Home before it marked this.
    const other = await session.another();
    await session.open("board", undefined, other);
    await other.evaluate((whose) => {
      for (const name of Object.keys(localStorage)) if (name.startsWith("brigade-given ") || name.startsWith("brigade-looked ")) localStorage.removeItem(name);
      localStorage.setItem(`brigade-looked ${whose}`, new Date(Date.now() + 60_000).toISOString());
    }, `${session.board().ref} ${you}`);
    await session.open("home", undefined, other);
    await until(async () => (await heading(other, YOURS)) === "Your work 3", "nothing new since the last look");
  });
}
