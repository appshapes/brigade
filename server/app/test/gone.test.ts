// Nobody is asked, assigned or written to who can read the board no more (work item 728): they are offered nowhere, on a page that is
// open too, and stay named on what they have.

import assert from "node:assert/strict";
import { test } from "node:test";
import type { Locator, Page } from "playwright-core";
import { BROWSERS, dialog, KINDS, panel, saysToo, Session, until } from "./browser.ts";

const NOOR = "00000000000000c4";

for (const browser of BROWSERS) {
  const each = (name: string, run: (session: Session, page: Page, id: string) => Promise<void>) =>
    test(`${browser}: ${name}`, async () => {
      const opened = await KINDS[browser].launch();
      const session = await Session.start({ browser: opened });
      try {
        for (const { whole } of session.board().held.values()) whole.comments = [];
        const { id } = session.some(({ stands, list, waits_on, kind }) => stands === "lists" && list === "todo" && !waits_on && !kind);
        await run(session, session.page, id);
      } catch (error) {
        await session.end().catch((faults: Error) => saysToo(error as Error, faults.message));
        await opened.close();
        throw error;
      }
      await session.end();
      await opened.close();
    });
  const press = async (page: Page, key: string) => {
    await panel(page).focus();
    await page.keyboard.press(key);
  };
  const people = (page: Page): Locator => page.getByRole("option");
  const noor = (page: Page): Locator => page.getByRole("option", { name: /^Noor Haddad/ });
  const isOffered = async (page: Page): Promise<boolean> => {
    await people(page).first().waitFor();
    return (await noor(page).count()) > 0;
  };

  each("whoever goes is in no list where a person is chosen, one that is open among them, and is back when they are", async (session, page, id) => {
    await session.open(`board/${id}`);
    await panel(page).getByText("Comments and history").waitFor();
    await press(page, "a");
    await noor(page).click();
    await until(() => session.there(id).assignee_id === NOOR, "the work Noor's");
    await press(page, "a");
    assert.ok(await isOffered(page));
    session.board().go(NOOR);
    await noor(page).waitFor({ state: "detached" });
    // Whoever has it already stays named.
    await page.keyboard.press("Escape");
    await panel(page).getByRole("button", { name: /^Assigned to: Noor Haddad/ }).waitFor();
    await panel(page).getByRole("button", { name: "For…" }).click();
    assert.ok(!(await isOffered(page)), "whom a comment is for");
    await page.keyboard.press("Escape");
    await press(page, "Shift+Q");
    await dialog(page).getByRole("button", { name: /^Whom you ask/ }).click();
    assert.ok(!(await isOffered(page)), "whom a question asks");
    await page.keyboard.press("Escape");
    await page.keyboard.press("Escape");
    await press(page, "w");
    assert.ok(!(await isOffered(page)), "on whom work waits");
    session.board().go();
    await noor(page).waitFor();
  });

  each("whoever goes between the choice and the sending is chosen no more, and what was written stays", async (session, page, id) => {
    await session.open(`board/${id}`);
    await panel(page).getByRole("button", { name: "For…" }).click();
    await noor(page).click();
    const box = panel(page).getByRole("textbox", { name: "Comment" });
    await box.fill("Is this the address?");
    const says = panel(page).getByText(/^It stands on Noor Haddad’s Home/);
    await says.waitFor();
    session.board().go(NOOR);
    await says.waitFor({ state: "detached" });
    assert.equal(await box.inputValue(), "Is this the address?");
    await panel(page).getByRole("button", { name: "For…" }).waitFor();
    session.board().go();
    await says.waitFor();
    await press(page, "Shift+Q");
    const whom = dialog(page).getByRole("button", { name: /^Whom you ask/ });
    const ask = dialog(page).getByRole("button", { name: /^Ask/ });
    await dialog(page).getByRole("textbox", { name: "The question" }).fill("Do we print the code?");
    await whom.click();
    await noor(page).click();
    await until(() => ask.isEnabled(), "a question that can be put");
    session.board().go(NOOR);
    await until(() => ask.isDisabled(), "one that asks nobody");
    assert.equal(await dialog(page).getByRole("textbox", { name: "The question" }).inputValue(), "Do we print the code?");
  });

  each("Enter on somebody who went meanwhile gives the work to nobody else", async (session, page, id) => {
    const had = session.there(id).assignee_id;
    await session.open(`board/${id}`);
    await panel(page).getByText("Comments and history").waitFor();
    await press(page, "a");
    await page.keyboard.type("n");
    const all = await people(page).count();
    while (!(await noor(page).getAttribute("class"))?.includes("active")) await page.keyboard.press("ArrowDown");
    session.board().go(NOOR);
    await noor(page).waitFor({ state: "detached" });
    assert.ok(all > 1, "others have the letter too");
    assert.equal(await dialog(page).locator(".active").count(), 0);
    await page.keyboard.press("Enter");
    assert.ok(await dialog(page).isVisible(), "nobody was picked");
    assert.equal(session.there(id).assignee_id, had);
    // The arrows go on from the first.
    await page.keyboard.press("ArrowDown");
    assert.match((await people(page).first().getAttribute("class")) ?? "", /active/);
  });

  each("a list rests while nobody touches it, also on what is none of its own", async (session, page, id) => {
    session.board().held.get(id)!.whole.description = "quillwort";
    // React asks for its next turn by a message of its own.
    await page.addInitScript(() => {
      const post = MessagePort.prototype.postMessage;
      const counted = window as unknown as { turns: number };
      counted.turns = 0;
      MessagePort.prototype.postMessage = function (this: MessagePort, ...all: unknown[]) {
        counted.turns += 1;
        return (post as (...all: unknown[]) => void).apply(this, all);
      } as typeof post;
    });
    const turns = () => page.evaluate(() => (window as unknown as { turns: number }).turns);
    const rests = async (what: string) => {
      await page.waitForTimeout(500);
      const had = await turns();
      await page.waitForTimeout(500);
      const more = (await turns()) - had;
      assert.ok(more < 20, `${what}: ${more} turns in half a second`);
    };
    await session.open(`board/${id}`);
    await panel(page).getByText("Comments and history").waitFor();
    assert.ok((await turns()) > 0, "turns are counted");
    await press(page, "t");
    await page.keyboard.type("not a tag yet");
    await page.getByRole("option", { name: /^not a tag yet/ }).waitFor();
    await rests("a tag that would be new");
    // Picked, it is one of them, and there once: the arrows go by the key.
    await page.keyboard.press("Enter");
    await page.getByRole("option", { name: /^not a tag yet/, selected: true }).waitFor();
    assert.equal(await page.getByRole("option", { name: /^not a tag yet/ }).count(), 1);
    await page.keyboard.press("Escape");
    await press(page, process.platform === "darwin" ? "Meta+k" : "Control+k");
    await page.keyboard.type("quillwort");
    await people(page).first().waitFor();
    await rests("what the server found in a text");
  });

  each("whoever goes while it is said what is waited for is asked for again", async (session, page, id) => {
    await session.open(`board/${id}`);
    await panel(page).getByText("Comments and history").waitFor();
    await press(page, "w");
    await noor(page).click();
    await dialog(page).getByRole("textbox", { name: /waits for from Noor/ }).fill("a yes");
    session.board().go(NOOR);
    await people(page).first().waitFor();
    assert.equal(await noor(page).count(), 0);
    await page.keyboard.press("Escape");
    await until(async () => (await dialog(page).count()) === 0, "nothing open");
    session.board().go();
    await press(page, "d");
    await dialog(page).getByRole("button", { name: "Somebody" }).click();
    await noor(page).click();
    await page.getByRole("textbox", { name: /waited for from Noor/ }).fill("a yes");
    await page.keyboard.press("Enter");
    const waited = dialog(page).getByRole("button", { name: /Noor Haddad/ });
    await waited.waitFor();
    session.board().go(NOOR);
    await waited.waitFor({ state: "detached" });
  });

  each("new work and several at once are given to nobody who went", async (session, page) => {
    await session.open("board");
    await page.locator(".board [data-id]").first().waitFor();
    await page.keyboard.press("c");
    await dialog(page).getByRole("textbox").first().fill("Count the lamps");
    await dialog(page).getByRole("button", { name: /^Assigned to/ }).click();
    await noor(page).click();
    const whose = dialog(page).getByRole("button", { name: /^Assigned to.*Noor/ });
    await whose.waitFor();
    session.board().go(NOOR);
    await whose.waitFor({ state: "detached" });
    await page.keyboard.press(process.platform === "darwin" ? "Meta+Enter" : "Control+Enter");
    const added = () => [...session.board().held.values()].find(({ whole }) => whole.title === "Count the lamps")?.whole;
    await until(() => !!added(), "the work at the server");
    assert.equal(added()!.assignee_id, undefined);
    const card = page.locator(".board [data-id]").first();
    await card.focus();
    await page.keyboard.press("Space");
    await page.keyboard.press("Shift+ArrowDown");
    await page.keyboard.press("a");
    await dialog(page).getByRole("combobox", { name: /^Assign 2 .* to somebody$/ }).waitFor();
    assert.ok(!(await isOffered(page)));
  });

  each("with nobody left whom it reaches, no question is offered", async (session, page, id) => {
    await session.open(`board/${id}`);
    const ask = panel(page).getByRole("button", { name: "Ask for a decision" });
    await ask.waitFor();
    const [, ...others] = session.board().people;
    session.board().go(...others.map((one) => one.id));
    await ask.waitFor({ state: "detached" });
  });
}
