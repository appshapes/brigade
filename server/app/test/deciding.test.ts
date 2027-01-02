// Questions and decisions on the page: who is asked, who asked, and anybody else, in every browser.

import assert from "node:assert/strict";
import { test } from "node:test";
import type { Locator, Page } from "playwright-core";
import type { Comment, Decision, DecisionAct } from "../src/shapes.ts";
import { LANTERN, PEOPLE, requirement, withProjects } from "../standin/made.ts";
import { elsewhere } from "../standin/server.ts";
import { BROWSERS, closes, dayWords, dialog, hold, KINDS, panel, pick, saysToo, Session, tabTo, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";
import { inEachZone } from "./when.ts";

const person = (name: string) => PEOPLE.find((one) => one.name.startsWith(name))!;
const [KIM, SAM, NOOR] = [person("Kim"), person("sam"), person("Noor")];
const QUESTION = "When does the code of a boat end that stays until the evening?";
const OPTIONS = [{ text: "At noon", why: "One rule for everybody." }, { text: "At the hour they give", why: "The page asks for it.", recommended: true as const }, { text: "At midnight" }];
const send = process.platform === "darwin" ? "Meta+Enter" : "Control+Enter";

for (const browser of BROWSERS) {
  const each = (name: string, run: (session: Session, page: Page, id: string) => Promise<void>) =>
    test(`${browser}: ${name}`, async () => {
      const opened = await KINDS[browser].launch();
      const session = await Session.start({ browser: opened });
      try {
        const board = session.board();
        withProjects(board);
        const { id } = session.some(({ stands, comments, waits_on, list }) => stands === "lists" && list === "todo" && comments.length === 0 && !waits_on);
        await run(session, session.page, id);
      } catch (error) {
        await session.end().catch((faults: Error) => saysToo(error as Error, faults.message));
        await opened.close();
        throw error;
      }
      await session.end();
      await opened.close();
    });
  const asks = (session: Session, place: string, more: Partial<Extract<DecisionAct, { do: "add-decision" }>> = {}, by = SAM.name): string =>
    elsewhere(session.board(), { do: "add-decision", in: place, question: QUESTION, options: OPTIONS, of: { person_id: KIM.id }, ...more }, by).decision!;
  const answers = (session: Session, id: string, version: string, option: string, by: string, over?: string[]): string =>
    elsewhere(session.board(), { do: "answer-decision", in: `items/${id}`, version, options: [{ text: option, chosen: true }], ...(over && { over }), next: [] }, by).decision!;
  const decided = (comments: Comment[]): Decision[] => comments.flatMap(({ decision }) => decision ?? []);
  const there = (session: Session, id: string): Decision[] => decided(session.there(id).comments);
  const asked = (page: Page): Locator => page.getByRole("region", { name: "A question for you" });
  const focus = (page: Page) => page.evaluate(() => document.activeElement?.className);

  withEachLetters(each, "a box for text is as high as its text on a phone that is turned, both ways", async (session, page, id) => {
    await page.setViewportSize({ width: 740, height: 390 });
    await session.open(`board/${id}`);
    const box = panel(page).getByPlaceholder("Comment");
    await box.fill("The pump runs again since noon, and whoever is there tonight looks at it once more before the harbour closes. ".repeat(3).trim());
    const height = () => box.evaluate((box) => box.clientHeight);
    const isWhole = () => box.evaluate((box) => box.scrollHeight <= box.clientHeight);
    const wide = await height();
    assert.ok(await isWhole(), "whole when it is written");
    await page.setViewportSize({ width: 390, height: 740 });
    await until(async () => (await isWhole()) && (await height()) > wide, "whole when it is narrower");
    await page.setViewportSize({ width: 740, height: 390 });
    await until(async () => (await height()) === wide, "no higher than its text when it is wider again");
  });

  withEachLetters(each, "whoever is asked answers by key alone, with why and what it waits on now", async (session, page, id) => {
    const version = asks(session, `items/${id}`);
    await session.open(`board/${id}`);
    const card = asked(page);
    await card.getByRole("heading", { name: QUESTION }).waitFor();
    // It is above the description, nothing is chosen beforehand, and nothing can be sent.
    assert.equal(await card.getByRole("radio", { checked: true }).count(), 0);
    assert.ok(await card.getByRole("button", { name: /^Answer/ }).isDisabled());
    const [at, text] = [(await card.boundingBox())!, (await panel(page).getByRole("button", { name: "Edit", exact: true }).or(panel(page).getByText("Add a description")).first().boundingBox())!];
    assert.ok(at.y < text.y, "above the description");
    await page.keyboard.press("q");
    await until(() => card.getByRole("radio").first().evaluate((radio) => radio === document.activeElement), "the first option has the focus");
    await page.keyboard.press("2");
    assert.ok(await card.getByRole("radio", { name: /At the hour they give/ }).isChecked());
    await page.keyboard.press("Tab");
    await page.keyboard.type("They leave at 6");
    await tabTo(page, card.getByRole("button", { name: "Somebody", exact: true }));
    await page.keyboard.press("Enter");
    await dialog(page).getByRole("option", { name: /^sam/ }).waitFor();
    await page.keyboard.type("sam");
    await page.keyboard.press("Enter");
    await dialog(page).getByRole("textbox").waitFor();
    await page.keyboard.type("the hour on the page");
    await page.keyboard.press("Enter");
    await card.getByRole("button", { name: /sam.*for: the hour on the page/ }).waitFor();
    const go = hold(session);
    await page.keyboard.press(send);
    // It is there before the server has answered, and nobody is asked any more.
    await card.waitFor({ state: "detached" });
    await panel(page).getByText("Answered below").waitFor();
    // The first in the story that a session wrote says what a session is.
    const story = await panel(page).locator(".story").innerText();
    assert.equal(story.split("in the coding session").length, 2, story);
    await until(async () => /beside/.test((await focus(page)) ?? ""), "the focus with the work item");
    go();
    await until(() => there(session, id).length === 2, "the answer on the board");
    const [question, answer] = there(session, id);
    assert.equal(question!.reads, "answered");
    assert.deepEqual([answer!.to, answer!.given_by_id, answer!.options!.find(({ chosen }) => chosen)], [version, KIM.id, { text: "At the hour they give", recommended: true, chosen: true, why: "They leave at 6" }]);
    assert.deepEqual(answer!.next, [{ member: SAM.name, member_id: SAM.id, for: "the hour on the page" }]);
    // What was decided, what was turned down and what comes next.
    const last = panel(page).locator(".decision").last();
    await last.getByText("Turned down: At midnight").waitFor({ state: "attached" });
    assert.match(await last.innerText(), /At the hour they give\s+They leave at 6[^]*Next\s+sam for: the hour on the page/);
    // And it is taken back by the one who gave it.
    await last.getByRole("button", { name: "Take it back" }).click();
    await card.waitFor();
    await until(() => there(session, id)[0]!.reads === "open", "the question open again");
    await panel(page).getByText("Taken back").waitFor();
  });

  inEachZone(each, "an answer in words of one's own from Home, whose line says that it is over", async (session, page, id) => {
    // Always a day that is still to come: one that has come is told in other words.
    const by = new Date(Date.now() + 30 * 86_400_000).toLocaleDateString("sv");
    const version = asks(session, `items/${id}`, { by });
    await session.open("home");
    const waits = page.getByRole("region", { name: "Waiting on you" });
    await waits.getByText(`sam asks, by ${dayWords(by, "short")}: ${QUESTION}`).waitFor();
    await waits.getByRole("button", { name: `Answer: ${QUESTION}` }).click();
    await dialog(page).getByText(`An answer is needed by ${dayWords(by)}`).waitFor();
    await pick(dialog(page).getByRole("radio", { name: "Something else" }));
    assert.ok(await dialog(page).getByRole("button", { name: /^Answer/ }).isDisabled(), "it has no words yet");
    await dialog(page).getByRole("textbox", { name: "Your answer in your own words" }).fill("At eight, for all of them.");
    await page.keyboard.press("Escape");
    await dialog(page).waitFor({ state: "detached" });
    // What was written is there when it is opened again.
    await waits.getByRole("button", { name: `Answer: ${QUESTION}` }).click();
    assert.equal(await dialog(page).getByRole("textbox").inputValue(), "At eight, for all of them.");
    await dialog(page).getByRole("textbox").focus();
    await page.keyboard.press(send);
    // What one does oneself is no news: the line goes.
    await waits.getByText(QUESTION).waitFor({ state: "detached" });
    await until(() => page.evaluate(() => document.activeElement?.id === "main"), "the focus on the page");
    await until(() => there(session, id).length === 2, "the answer on the board");
    assert.deepEqual([there(session, id)[1]!.answer, there(session, id)[1]!.to, "next" in there(session, id)[1]!], ["At eight, for all of them.", version, false]);
    await session.open(`board/${id}`);
    await panel(page).getByText("Nobody said what is waited on").waitFor();
    // What somebody else answers says so in its line.
    const other = asks(session, `items/${id}`, { question: "And in winter?" });
    await session.open("home");
    await waits.getByText("And in winter?").waitFor();
    answers(session, id, other, "At noon", NOOR.name);
    await waits.getByText("asks you no longer").waitFor();
    assert.equal(await waits.getByRole("button", { name: /^Answer/ }).count(), 0);
  });

  each("an answer that comes second is refused, is back where it was written, and can take the place of the first", async (session, page, id) => {
    const version = asks(session, `items/${id}`);
    await session.open(`board/${id}`);
    const card = asked(page);
    await card.getByText("At midnight").click();
    await card.getByRole("textbox", { name: /^Why/ }).fill("The gate is closed then");
    // The page has not heard of the first one when the second is sent.
    let go = () => {};
    const heard = new Promise<void>((over) => (go = over));
    await page.route("**/app/api/changes", (route) => heard.then(() => route.continue()).catch(() => {}));
    elsewhere(session.board(), { do: "comment", id, text: "Soon." });
    await panel(page).getByText("Soon.").waitFor();
    const first = answers(session, id, version, "At noon", NOOR.name);
    await card.getByRole("button", { name: /^Answer/ }).click();
    await page.getByText("Your answer is there still.").waitFor();
    go();
    await card.getByText("answered it meanwhile").waitFor();
    assert.match(await card.innerText(), /Noor Haddad answered it meanwhile[^]*At noon, and nothing is waited on\.[^]*What you wrote is still here\. Send it again if yours takes its place\./);
    assert.ok(await card.getByRole("radio", { name: /At midnight/ }).isChecked());
    assert.equal(await card.getByRole("textbox", { name: /^Why/ }).inputValue(), "The gate is closed then");
    assert.equal(there(session, id).length, 2, "nothing was written of it");
    // They were told of that one, and of none that comes after it.
    const second = answers(session, id, version, "At the hour they give", SAM.name, [first]);
    await card.getByText("sam answered it meanwhile").waitFor();
    await card.getByRole("button", { name: /^Answer/ }).click();
    await until(async () => (await focus(page)) === "meanwhile", "the next one is shown first");
    assert.equal(there(session, id).length, 3, "nothing was written over it");
    await page.waitForTimeout(700);
    await card.getByRole("button", { name: /^Answer/ }).click();
    await until(() => there(session, id).length === 4, "the answer over it");
    assert.deepEqual(there(session, id).map(({ reads }) => reads), ["answered", "settled", "settled", "stands"]);
    assert.equal(there(session, id)[2]!.version, second);
    await panel(page).getByText("Another answer took its place").first().waitFor();
    await card.waitFor({ state: "detached" });
  });

  each("who is asked reads what became of the question while they wrote, and can let go of what they wrote", async (session, page, id) => {
    const version = asks(session, `items/${id}`);
    await session.open(`board/${id}`);
    const card = asked(page);
    await card.getByText("At midnight").click();
    elsewhere(session.board(), { do: "withdraw-decision", in: `items/${id}`, version, why: "We asked the harbour." });
    await card.getByText("withdrew it meanwhile").waitFor();
    await card.getByText("We asked the harbour.").waitFor();
    await card.getByRole("button", { name: "Let go of what I wrote" }).click();
    await card.waitFor({ state: "detached" });
    await until(async () => /beside/.test((await focus(page)) ?? ""), "the focus with the work item");
    await panel(page).getByText("Withdrawn: it need not be answered").waitFor();
    // Who has begun nothing sees no card of it.
    const other = asks(session, `items/${id}`, { question: "And in winter?" });
    await card.getByRole("heading", { name: "And in winter?" }).waitFor();
    answers(session, id, other, "At noon", NOOR.name);
    await card.waitFor({ state: "detached" });
  });

  each("two answers that are not alike are asked again, and the next one takes the place of both", async (session, page, id) => {
    const version = asks(session, `items/${id}`);
    const board = session.board();
    answers(session, id, version, "At noon", NOOR.name);
    // The second was given on a machine that had not heard of the first.
    const comments = session.there(id).comments;
    const first = comments.at(-1)!;
    comments.push({ ...structuredClone(first), at: new Date().toISOString(), by: SAM.name, by_id: SAM.id, decision: { ...structuredClone(first.decision!), version: "0a0b0c0d", given_by: SAM.name, given_by_id: SAM.id, options: OPTIONS.map(({ text }, nth) => ({ text, ...(nth === 2 && { chosen: true as const }) })) } });
    board.decisions.read();
    elsewhere(board, { do: "comment", id, text: "Both of us?" });
    await session.open(`board/${id}`);
    const card = asked(page);
    await card.getByText("It has two answers that are not alike. Yours takes the place of both.").waitFor();
    assert.equal(await panel(page).getByText("Another answer is not like this one").count(), 2);
    await panel(page).getByText("Two answers that are not alike: it is asked again").waitFor();
    await card.getByText("At the hour they give").click();
    await card.getByRole("button", { name: /^Answer/ }).click();
    await until(() => there(session, id).length === 4, "the answer over both");
    assert.deepEqual(there(session, id).map(({ reads }) => reads), ["answered", "settled", "settled", "stands"]);
  });

  each("answers that sessions wrote in one person's name say who wrote each, before the answer to them and when one comes meanwhile", async (session, page, id) => {
    const to = asks(session, `items/${id}`);
    const inKimsName = (by: typeof KIM, version: string, option: string) => {
      session.there(id).comments.push({ at: new Date().toISOString(), by: by.name, by_id: by.id, session: "ledger", text: "", decision: { version, kind: "answer", to, given_by: KIM.name, given_by_id: KIM.id, options: [{ text: option, chosen: true }], next: [], reads: "stands" } });
      session.board().decisions.read();
      elsewhere(session.board(), { do: "comment", id, text: "It is written down." });
    };
    await session.open(`board/${id}`);
    const card = asked(page);
    await card.getByText("At midnight").click();
    inKimsName(SAM, "0a0b0c01", "At noon");
    // She said nothing of the kind, and who did stands where she reads it.
    await until(async () => /Kim Ortiz answered it, written by sam in the coding session ledger, meanwhile/.test(await card.locator(".meanwhile").innerText()), "who wrote the one that came meanwhile");
    inKimsName(NOOR, "0a0b0c02", "At the hour they give");
    await card.getByText("It has two answers that are not alike.").waitFor();
    const lines = async () => (await card.locator(".meanwhile .by").allInnerTexts()).map((line) => line.replace(/\s+/g, " "));
    assert.match((await lines())[0]!, /Kim Ortiz answered: At noon, written by sam in the coding session ledger /);
    assert.match((await lines())[1]!, /Kim Ortiz answered: At the hour they give, written by Noor Haddad in ledger /);
    // What her own session wrote is not told as somebody else's.
    inKimsName(KIM, "0a0b0c03", "At six");
    await until(async () => (await lines()).length === 3, "all three");
    assert.match((await lines())[2]!, /Kim Ortiz answered: At six [^,]*$/);
  });

  each("who asked withdraws it with why, and a third answers it from among the comments", async (session, page, id) => {
    const place = `items/${id}`;
    await session.open(`board/${id}`);
    const own = session.board().act("own", { do: "add-decision", in: place, question: "Do the harbours in the north want this?", of: { person_id: NOOR.id } }, { person: KIM }).decision!;
    const mine = panel(page).locator(".decision", { hasText: "Do the harbours" });
    await mine.getByRole("button", { name: "Withdraw the question" }).click();
    assert.equal(await asked(page).count(), 0, "it asks somebody else");
    await dialog(page).getByRole("textbox").fill("They wrote to us.");
    await page.keyboard.press(send);
    await mine.getByText("Withdrawn: it need not be answered").waitFor();
    await until(() => there(session, id).find((one) => one.version === own)?.reads === "withdrawn", "withdrawn on the board");
    await panel(page).getByText("They wrote to us.").waitFor();
    // Somebody else's question to somebody else.
    asks(session, place, { of: { person_id: NOOR.id } });
    const theirs = panel(page).locator(".decision", { hasText: QUESTION }).first();
    assert.equal(await theirs.getByRole("button", { name: "Withdraw the question" }).count(), 0);
    await theirs.getByRole("button", { name: "Answer it" }).click();
    await dialog(page).getByText("At noon").click();
    await dialog(page).getByRole("button", { name: "Nothing", exact: true }).click();
    await dialog(page).getByRole("button", { name: /^Answer/ }).click();
    await dialog(page).waitFor({ state: "detached" });
    await theirs.getByText("Answered below").waitFor();
    await until(() => there(session, id).at(-1)!.given_by_id === KIM.id, "the answer is the reader's");
    assert.deepEqual(there(session, id).at(-1)!.next, []);
  });

  each("a decision is written down by key, a refusal leaves all of it, and it stands as one's own word", async (session, page, id) => {
    await session.open(`board/${id}`);
    await panel(page).getByText("Comments and history").waitFor();
    await page.keyboard.press("d");
    const box = (name: RegExp | string) => dialog(page).getByRole("textbox", { name }).last();
    await until(() => box("The question").evaluate((one) => one === document.activeElement), "the question has the focus");
    await page.keyboard.type("Do we print the code?");
    await page.keyboard.press("Tab");
    await page.keyboard.type("Only the mail has it");
    await page.keyboard.press("Tab");
    await page.keyboard.type("Receipts are left lying about");
    await tabTo(page, dialog(page).getByRole("button", { name: "Add what you turned down" }));
    await page.keyboard.press("Enter");
    await until(() => box("Turned down").evaluate((one) => one === document.activeElement), "what was turned down has the focus");
    await page.keyboard.press("Tab");
    await page.keyboard.type("Whoever finds it gets in");
    // Why not, and nobody says what.
    assert.ok(await dialog(page).getByRole("button", { name: /^Write it down/ }).isDisabled());
    await page.keyboard.press("Shift+Tab");
    await page.keyboard.type("In small print");
    session.server.switches.refuse = { code: "invalid_input", message: "That looks like a password or a key.", retryable: false, details: { reason: "secret_in_payload" } };
    await page.keyboard.press(send);
    await page.getByText("What you wrote is there when you write it down again.").waitFor();
    assert.equal(there(session, id).length, 0);
    await page.keyboard.press("d");
    assert.deepEqual(await dialog(page).getByRole("textbox").evaluateAll((all) => all.map((one) => (one as HTMLTextAreaElement).value)),
      ["Do we print the code?", "Only the mail has it", "Receipts are left lying about", "In small print", "Whoever finds it gets in"]);
    await dialog(page).getByRole("button", { name: "Nothing", exact: true }).click();
    await dialog(page).getByRole("button", { name: /^Write it down/ }).click();
    await until(() => there(session, id).length === 1, "the decision on the board");
    const { version: _, ...one } = there(session, id)[0]!;
    assert.deepEqual(one, {
      kind: "decision", question: "Do we print the code?", next: [], given_by: KIM.name, given_by_id: KIM.id, reads: "stands",
      options: [{ text: "Only the mail has it", why: "Receipts are left lying about", chosen: true }, { text: "In small print", why: "Whoever finds it gets in" }],
    });
    await panel(page).locator(".decision").getByText("Nothing is waited on").waitFor();
    // The next one begins with nothing.
    await page.keyboard.press("d");
    assert.equal(await dialog(page).getByRole("textbox").count(), 3);
    assert.equal(await box("The question").inputValue(), "");
  });

  each("a question on a requirement waits at Home, is answered there, and stands on its page", async (session, page) => {
    const nth = 3;
    const place = `requirements/${requirement(nth)}`;
    asks(session, place);
    await session.open("home");
    const waits = page.getByRole("region", { name: "Waiting on you" });
    await waits.getByRole("button", { name: `Answer: ${QUESTION}` }).click();
    await dialog(page).getByText("At noon").click();
    await page.keyboard.press(send);
    await waits.getByText(QUESTION).waitFor({ state: "detached" });
    const comments = () => decided(session.board().projects.requirement(requirement(nth)).comments);
    await until(() => comments().length === 2, "the answer on the board");
    assert.equal(comments()[0]!.reads, "answered");
    asks(session, place, { question: "And at the weekend?" });
    await session.open("home");
    await waits.getByRole("link").filter({ hasText: "And at the weekend?" }).click();
    await page.waitForURL(new RegExp(`projects/${LANTERN}#${requirement(nth)}$`));
    // On its page, where the comments of a requirement are open, it is answered as any other.
    const row = page.locator(`[id="${requirement(nth)}"]`);
    if (!(await row.getByRole("button", { name: "Answer it" }).count())) await row.getByRole("button", { name: /comment/i }).first().click();
    await row.getByRole("button", { name: "Answer it" }).click();
    await dialog(page).getByRole("heading", { name: "And at the weekend?" }).waitFor();
    await dialog(page).getByText("At midnight").click();
    await page.keyboard.press(send);
    await until(() => comments().length === 4, "the second answer");
    await row.getByRole("button", { name: "Take it back" }).last().waitFor();
  });

  each("an answer that comes while somebody writes is shown before theirs goes, and is not settled unseen", async (session, page, id) => {
    const version = asks(session, `items/${id}`);
    await session.open(`board/${id}`);
    const card = asked(page);
    await card.getByText("At midnight").click();
    await card.getByRole("textbox", { name: /^Why/ }).fill("The gate is closed then");
    answers(session, id, version, "At noon", NOOR.name);
    await card.getByText("answered it meanwhile").waitFor();
    // Neither the second click of two nor a key that is held goes on over it.
    await card.getByRole("button", { name: /^Answer/ }).dblclick();
    await until(async () => (await focus(page)) === "meanwhile", "what came meanwhile has the focus");
    assert.equal(there(session, id).length, 2, "nothing was written");
    assert.equal(await card.getByRole("textbox", { name: /^Why/ }).inputValue(), "The gate is closed then");
    // One more, apart from that one, and they are not alike: it is shown first too.
    const comments = session.there(id).comments;
    const first = comments.at(-1)!;
    comments.push({ ...structuredClone(first), by: SAM.name, by_id: SAM.id, decision: { ...structuredClone(first.decision!), version: "0a0b0c0d", given_by: SAM.name, given_by_id: SAM.id, options: [{ text: "At six", chosen: true }] } });
    session.board().decisions.read();
    elsewhere(session.board(), { do: "comment", id, text: "Both of us?" });
    await card.getByText("It has two answers that are not alike.").waitFor();
    await page.waitForTimeout(700);
    await card.getByRole("button", { name: /^Answer/ }).click();
    await until(async () => (await focus(page)) === "meanwhile", "both have the focus");
    await card.getByText("Send it again if yours takes their place.").waitFor();
    assert.equal(there(session, id).length, 3, "nothing was written");
    // From there, by key, once there was time to look.
    await page.waitForTimeout(700);
    await page.keyboard.press(send);
    await until(() => there(session, id).length === 4, "the answer over both");
    assert.deepEqual(there(session, id).map(({ reads }) => reads), ["answered", "settled", "settled", "stands"]);
  });

  each("a question that decisions settle which are not alike takes no answer, and says what helps", async (session, page, id) => {
    const place = `items/${id}`;
    const version = asks(session, place);
    const answer = answers(session, id, version, "At noon", NOOR.name);
    const decision = elsewhere(session.board(), { do: "add-decision", in: place, question: "Once more?", options: [{ text: "At one", chosen: true }], replaces: [{ in: place, version: answer }] }, SAM.name).decision!;
    const comments = session.there(id).comments;
    const last = comments.at(-1)!;
    comments.push({ ...structuredClone(last), by: NOOR.name, by_id: NOOR.id, decision: { ...structuredClone(last.decision!), version: "0a0b0c0d", given_by: NOOR.name, given_by_id: NOOR.id, options: [{ text: "At two", chosen: true }] } });
    session.board().decisions.read();
    elsewhere(session.board(), { do: "comment", id, text: "Both of us?" });
    await session.open(`board/${id}`);
    const card = asked(page);
    await card.getByText("no answer takes the place of a decision").waitFor();
    for (const words of ["decided: At one", "decided: At two"]) await card.getByText(words).waitFor();
    assert.equal(await card.getByRole("radio").count(), 0);
    assert.equal(await card.getByRole("button", { name: /^Answer/ }).count(), 0);
    // What helps, helps: with one of them taken back the question is settled.
    elsewhere(session.board(), { do: "take-back-decision", in: place, version: decision }, SAM.name);
    await card.waitFor({ state: "detached" });
  });

  each("what is decided on a work item that is only being added goes with it, and is shown when that is refused", async (session, page) => {
    const add = async (title: string) => {
      await page.keyboard.press("c");
      await dialog(page).getByRole("textbox").first().fill(title);
      const go = hold(session);
      await page.keyboard.press(send);
      await dialog(page).waitFor({ state: "detached" });
      await page.locator("#main [data-id]", { hasText: title }).first().click();
      await panel(page).getByText("Comments and history").waitFor();
      await page.keyboard.press("d");
      await dialog(page).getByRole("textbox").nth(0).fill("Do we print the code?");
      await dialog(page).getByRole("textbox").nth(1).fill("Only the mail has it");
      return go;
    };
    await session.open("board");
    let go = await add("Print what the mail says");
    await dialog(page).getByRole("button", { name: "Add what you turned down" }).click();
    await dialog(page).getByRole("textbox").nth(3).fill("In small print");
    await dialog(page).getByRole("button", { name: "Nothing", exact: true }).click();
    go();
    // It has its number by now, and the form has everything still.
    await dialog(page).getByText(/^\d+\s+Print what the mail says/).waitFor();
    assert.equal(await dialog(page).getByRole("textbox").nth(3).inputValue(), "In small print");
    assert.equal(await dialog(page).getByRole("button", { name: "Nothing", exact: true }).getAttribute("aria-pressed"), "true");
    await dialog(page).getByRole("button", { name: /^Write it down/ }).click();
    const its = () => [...session.board().held.values()].find(({ whole }) => whole.title === "Print what the mail says")!.whole.comments;
    await until(() => decided(its()).length === 1, "the decision on the board");
    assert.deepEqual([decided(its())[0]!.options!.length, decided(its())[0]!.next], [2, []]);
    await session.open("board");
    session.server.switches.refuse = { code: "invalid_input", message: "That looks like a password or a key.", retryable: false, details: { reason: "secret_in_payload" } };
    go = await add("One that is refused");
    await page.keyboard.press(send);
    await dialog(page).waitFor({ state: "detached" });
    go();
    await page.getByText("Its work item was not added.").waitFor();
    await page.getByText("Only the mail has it").waitFor();
  });

  each("an answer from Home that is undone or refused leaves its question where it was", async (session, page, id) => {
    const version = asks(session, `items/${id}`);
    await session.open("home");
    const waits = page.getByRole("region", { name: "Waiting on you" });
    const line = waits.getByText(QUESTION);
    const open = waits.getByRole("button", { name: `Answer: ${QUESTION}` });
    const answer = async () => {
      await open.click();
      await dialog(page).getByText("At noon").click();
      await page.keyboard.press(send);
    };
    await answer();
    await line.waitFor({ state: "detached" });
    await until(() => there(session, id).length === 2, "the answer on the board");
    await page.keyboard.press("z");
    await line.waitFor();
    assert.equal(await page.getByText("Something new for you").count(), 0);
    session.server.switches.refuse = { code: "invalid_input", message: "That looks like a password or a key.", retryable: false, details: { reason: "secret_in_payload" } };
    await answer();
    await page.getByText("Your answer is there still.").waitFor();
    await line.waitFor();
    assert.equal(await page.getByText("Something new for you").count(), 0);
    // Somebody else answers while the focus is on the button: it stays with the line.
    await open.focus();
    answers(session, id, version, "At midnight", NOOR.name);
    await waits.getByText("asks you no longer").waitFor();
    await until(() => page.evaluate(() => document.activeElement?.tagName === "A" && !!document.activeElement.closest("li")), "the focus with the line");
  });

  /** Each frame comes 400 milliseconds later than it would. */
  const drawsLate = (page: Page) =>
    page.evaluate(() => {
      const [asks, ends] = [window.requestAnimationFrame.bind(window), window.cancelAnimationFrame.bind(window)];
      const late = new Map<number, number>();
      // A number of a wait is not one of a frame, and either can be ended.
      window.requestAnimationFrame = (then) => {
        const wait = window.setTimeout(() => late.set(wait, asks(then)), 400);
        return wait;
      };
      window.cancelAnimationFrame = (wait) => (clearTimeout(wait), ends(late.get(wait) ?? 0));
    });

  each("the focus goes to the line of the last answer, also when the page is drawn late", async (session, page, id) => {
    const version = asks(session, `items/${id}`);
    await session.open("home");
    const waits = page.getByRole("region", { name: "Waiting on you" });
    const open = waits.getByRole("button", { name: `Answer: ${QUESTION}` });
    await open.waitFor();
    await drawsLate(page);
    session.server.switches.refuse = { code: "invalid_input", message: "That looks like a password or a key.", retryable: false, details: { reason: "secret_in_payload" } };
    await open.click();
    await dialog(page).getByText("At noon").click();
    await page.keyboard.press(send);
    await page.getByText("Your answer is there still.").waitFor();
    await open.focus();
    answers(session, id, version, "At midnight", NOOR.name);
    await waits.getByText("asks you no longer").waitFor();
    await until(() => page.evaluate(() => document.activeElement !== document.body), "the focus somewhere");
    assert.equal(await page.evaluate(() => document.activeElement?.tagName === "A" && !!document.activeElement.closest("li")), true, "with the line");
  });

  each("whoever clicks on the empty page right after an answer keeps the focus there, also when the page is drawn late", async (session, page, id) => {
    for (const question of [QUESTION, "And in winter?"]) asks(session, `items/${id}`, { question });
    await session.open("home");
    const waits = page.getByRole("region", { name: "Waiting on you" });
    await waits.getByRole("button", { name: `Answer: ${QUESTION}` }).click();
    await dialog(page).getByText("At noon").click();
    await drawsLate(page);
    await dialog(page).getByRole("button", { name: /^Answer/ }).click();
    await dialog(page).waitFor({ state: "detached" });
    await page.locator(".page.home").click({ position: { x: 2, y: 2 } });
    assert.equal(await page.evaluate(() => document.activeElement?.id), "main");
    await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
    assert.equal(await page.evaluate(() => document.activeElement?.id), "main");
  });

  /** What has the focus: its tag and the beginning of what it says. */
  const has = (page: Page) => page.evaluate(() => {
    const at = document.activeElement!;
    return at === document.body ? "nothing" : at.id === "main" ? "the page" : `${at.tagName.toLowerCase()}: ${(at.textContent ?? "").replace(/\s+/g, " ").trim()}`;
  });
  const heard = (page: Page) => page.locator("p.said[role=status]").allTextContents().then((all) => all.join(""));
  const WINTER = "And in winter?";
  const SPRING = "And in spring?";

  each("whoever answers on Home goes on with the line that is nearest, and a key that is pressed twice does nothing to it", async (session, page, id) => {
    for (const question of [QUESTION, WINTER, SPRING]) asks(session, `items/${id}`, { question });
    await session.open("home");
    const waits = page.getByRole("region", { name: "Waiting on you" });
    const answer = async (question: string) => {
      await waits.getByRole("button", { name: `Answer: ${question}` }).focus();
      await page.keyboard.press("Enter");
      await dialog(page).getByText("At noon").click();
      await dialog(page).getByRole("button", { name: /^Answer/ }).focus();
      await page.keyboard.press("Enter");
      await waits.getByText(question).waitFor({ state: "detached" });
    };
    const order = (await waits.locator("li .the-asked").allInnerTexts()).map((line) => [QUESTION, WINTER, SPRING].find((question) => line.includes(question))!);
    assert.equal(order.filter(Boolean).length, 3);
    // The next one, and not its button.
    // The clock stands still from the press on, so that the second one is within its time on a slow machine too.
    await page.evaluate(() => {
      const [now, at] = [performance.now.bind(performance), performance.now()];
      let more = 0;
      performance.now = () => at + more;
      Object.assign(window, { later: () => (more = 1000), goesOn: () => (performance.now = now) });
    });
    await answer(order[1]!);
    await until(async () => (await has(page)).startsWith("a: ") && (await has(page)).includes(order[2]!), "the line after it");
    await page.keyboard.press("Enter");
    assert.ok(page.url().endsWith("/home"), "the second press opens nothing");
    assert.equal(await page.evaluate(() => getComputedStyle(document.activeElement!).outlineStyle), "solid", "it is seen which one letters act on");
    await page.evaluate("later()");
    await page.keyboard.press("Enter");
    await panel(page).waitFor();
    await page.evaluate("goesOn()");
    await page.keyboard.press("Escape");
    await panel(page).waitFor({ state: "detached" });
    // The one before, where none is after it.
    await answer(order[2]!);
    await until(async () => (await has(page)).startsWith("a: ") && (await has(page)).includes(order[0]!), "the line before it");
    // None at all: its list goes with it.
    await answer(order[0]!);
    await until(async () => !(await has(page)).includes(order[0]!) && (await has(page)) !== "nothing", "what is there still");
    assert.equal(await heard(page), "", "nothing is said of what they did themselves");
  });

  each("whoever hears the page is told who answered what had their focus", async (session, page, id) => {
    const version = asks(session, `items/${id}`);
    await session.open("home");
    const waits = page.getByRole("region", { name: "Waiting on you" });
    await waits.getByRole("button", { name: `Answer: ${QUESTION}` }).focus();
    answers(session, id, version, "At midnight", NOOR.name);
    await until(async () => (await has(page)).startsWith("a: "), "the focus on the line's title");
    await until(async () => (await heard(page)) === `A session of ${NOOR.name} answered this question.`, "who it was");
    // Nobody is told when the focus was somewhere else.
    const other = asks(session, `items/${id}`, { question: WINTER });
    await page.getByRole("button", { name: "Something new for you" }).click();
    await until(async () => (await has(page)).startsWith("a: ") && (await has(page)).includes(WINTER), "the first line that came");
    answers(session, id, other, "At midnight", NOOR.name);
    await waits.getByText("asks you no longer").waitFor();
    assert.ok((await has(page)).startsWith("a: "));
    assert.equal(await heard(page), "");
  });

  each("whoever presses with the mouse sees which line has the focus then, also where a button takes none", async (session, page, id) => {
    for (const question of [QUESTION, WINTER]) asks(session, `items/${id}`, { question });
    await session.open("home");
    const waits = page.getByRole("region", { name: "Waiting on you" });
    await waits.getByRole("button", { name: `Answer: ${QUESTION}` }).click();
    await dialog(page).getByText("At noon").click();
    await dialog(page).getByRole("button", { name: /^Answer/ }).click();
    await until(async () => (await has(page)).startsWith("a: ") && (await has(page)).includes(WINTER), "the other line");
    const isSeen = () => page.evaluate(() => getComputedStyle(document.activeElement!).outlineStyle === "solid");
    assert.ok(await isSeen());
    // Safari gives the page the focus and not the button: neither when it opens the window, nor when that closes.
    const byMouse = (at: Locator) => at.evaluate((button) => (document.getElementById("main")!.focus(), (button as HTMLElement).click()));
    asks(session, `items/${id}`, { question: SPRING });
    const late = page.getByRole("button", { name: "Something new for you" });
    await late.waitFor();
    await byMouse(late);
    await until(async () => (await has(page)).startsWith("a: ") && (await has(page)).includes(SPRING), "the line that came");
    assert.ok(await isSeen());
    await byMouse(waits.getByRole("button", { name: `Answer: ${SPRING}` }));
    await dialog(page).getByText("At noon").click();
    await dialog(page).getByRole("button", { name: /^Answer/ }).click();
    await until(async () => (await has(page)).startsWith("a: ") && (await has(page)).includes(WINTER), "the other line again");
  });

  each("whoever hears the page is told when what they were on goes with its work item, and not when they leave the page", async (session, page, id) => {
    asks(session, `items/${id}`);
    await session.open(`board/${id}`);
    await asked(page).getByRole("radio").first().focus();
    elsewhere(session.board(), { do: "state", id, is: "done" });
    await asked(page).waitFor({ state: "detached" });
    await until(async () => (await heard(page)) === "What you were on is gone.", "that it is gone");
    // The same one a second time, and then once more when they leave.
    const again = async () => {
      elsewhere(session.board(), { do: "state", id, is: "open" });
      await asked(page).getByRole("radio").first().focus();
    };
    await again();
    elsewhere(session.board(), { do: "state", id, is: "done" });
    await asked(page).waitFor({ state: "detached" });
    await until(() => page.evaluate(() => document.activeElement?.className === "beside"), "the focus with the work item");
    await until(async () => (await heard(page)) === "What you were on is gone.", "that it is gone again");
    await again();
    await page.evaluate(() => {
      // The first sentence stands there still: what counts is what comes after it.
      const now = () => [...document.querySelectorAll("p.said[role=status]")].map(({ textContent }) => textContent).join("");
      const all = [now()];
      new MutationObserver(() => void (now() !== all.at(-1) && all.push(now()))).observe(document.body, { childList: true, characterData: true, subtree: true });
      Object.assign(window, { allSaid: all });
    });
    await page.evaluate((path) => (history.pushState({}, "", path), dispatchEvent(new PopStateEvent("popstate"))), page.url().replace(/board.*/, "timeline"));
    await asked(page).waitFor({ state: "detached" });
    elsewhere(session.board(), { do: "state", id, is: "done" });
    // The page has heard of it by the time that it has what came after it.
    elsewhere(session.board(), { do: "comment", id, text: "Done since noon." });
    await page.goBack();
    await panel(page).getByText("Done since noon.").waitFor();
    assert.deepEqual(await page.evaluate("allSaid.slice(1).filter((said) => said.includes('gone'))"), []);
  });

  each("whoever went on to another work item in the panel hears nothing of the one before", async (session, page, id) => {
    const other = session.some(({ id: its, stands, kind }) => its !== id && stands === "lists" && !kind).id;
    const version = asks(session, `items/${id}`);
    await session.open(`board/${other}`);
    const goes = (to: string) => page.evaluate((path) => (history.pushState({}, "", path), dispatchEvent(new PopStateEvent("popstate"))), page.url().replace(/board.*/, `board/${to}`));
    await goes(id);
    // The panel takes the focus when it opens, and that can come a moment after the question is there.
    await until(async () => /beside/.test((await focus(page)) ?? ""), "the focus with the panel");
    await asked(page).getByRole("radio").first().focus();
    assert.ok((await has(page)).startsWith("input"));
    await panel(page).evaluate((panel) => (panel.dataset.same = ""));
    await page.goBack();
    await asked(page).waitFor({ state: "detached" });
    assert.ok(await panel(page).evaluate((panel) => "same" in panel.dataset), "the panel is the same one");
    answers(session, id, version, "At midnight", NOOR.name);
    elsewhere(session.board(), { do: "comment", id: other, text: "Later than that." });
    await panel(page).getByText("Later than that.").waitFor();
    assert.equal(await heard(page), "");
  });

  each("a question on a work item that somebody else answers gives the focus to the next one, and then to the work item", async (session, page, id) => {
    const first = asks(session, `items/${id}`);
    const second = asks(session, `items/${id}`, { question: WINTER });
    await session.open(`board/${id}`);
    await asked(page).nth(1).waitFor();
    await asked(page).first().getByRole("radio").first().focus();
    answers(session, id, first, "At midnight", NOOR.name);
    await until(async () => (await has(page)) === `h2: ${WINTER}`, "the next question");
    assert.equal(await page.evaluate(() => getComputedStyle(document.activeElement!).outlineStyle), "solid");
    await until(async () => (await heard(page)) === `A session of ${NOOR.name} answered this question.`, "who it was");
    await asked(page).getByRole("radio").first().focus();
    await page.keyboard.press("1");
    await page.keyboard.press(send);
    await asked(page).waitFor({ state: "detached" });
    await until(async () => /beside/.test((await focus(page)) ?? ""), "the focus with the work item");
    assert.ok(there(session, id).some(({ version }) => version === second));
  });

  each("whoever hears the page is told of the second question too, when the focus had only just come to that", async (session, page, id) => {
    const [first, second] = [asks(session, `items/${id}`), asks(session, `items/${id}`, { question: WINTER })];
    await session.open(`board/${id}`);
    await asked(page).nth(1).waitFor();
    await asked(page).first().getByRole("radio").first().focus();
    answers(session, id, first, "At midnight", NOOR.name);
    await until(async () => (await has(page)) === `h2: ${WINTER}` && (await heard(page)).includes(NOOR.name), "the next question, and who it was");
    answers(session, id, second, "At midnight", SAM.name);
    await until(async () => /beside/.test((await focus(page)) ?? ""), "the focus with the work item");
    await until(async () => (await heard(page)).endsWith("answered this question.") && !(await heard(page)).includes(NOOR.name), "who it was this time");
  });

  each("a key goes to the first of two questions, and to one's own words where those were begun", async (session, page, id) => {
    asks(session, `items/${id}`);
    asks(session, `items/${id}`, { question: "And in winter?" });
    await session.open(`board/${id}`);
    await asked(page).nth(1).waitFor();
    await page.keyboard.press("q");
    const first = asked(page).first();
    await until(() => first.getByRole("radio").first().evaluate((radio) => radio === document.activeElement), "the first question has the focus");
    await first.getByText("Something else").click();
    await first.getByRole("textbox").fill("At eight");
    await page.keyboard.press("Escape");
    await page.keyboard.press("q");
    await until(() => first.getByRole("radio", { name: "Something else" }).evaluate((radio) => radio === document.activeElement), "their own words have it");
  });

  each("an answer that nobody answered is sent by the next page, once, and one in writing is there still", async (session, page, id) => {
    const version = asks(session, `items/${id}`);
    const other = asks(session, `items/${id}`, { question: "And in winter?" });
    await session.open(`board/${id}`);
    const card = (question: string) => asked(page).filter({ hasText: question });
    await card("And in winter?").getByText("At midnight").click();
    await card("And in winter?").getByRole("textbox", { name: /^Why/ }).fill("The gate is closed then");
    // It arrives, and the page never hears of it.
    const ids: string[] = [];
    await page.context().route("**/app/api/act", async (route) => {
      ids.push(JSON.parse(route.request().postData()!).act_id);
      if (ids.length === 1) return void (await route.fetch());
      await route.continue();
    });
    await card(QUESTION).getByText("At noon").click();
    await card(QUESTION).getByRole("textbox", { name: /^Why/ }).fill("One rule");
    await page.keyboard.press(send);
    const its = () => there(session, id).filter(({ to }) => to === version);
    await until(() => its().length === 1, "the answer at the server");
    const second = await session.open(`board/${id}`, undefined, await closes(page));
    await until(() => ids.length === 2, "it is sent again");
    assert.equal(ids[0], ids[1], "under the id it had");
    const left = asked(second).filter({ hasText: "And in winter?" });
    await left.waitFor();
    assert.ok(await left.getByRole("radio", { name: /At midnight/ }).isChecked());
    assert.equal(await left.getByRole("textbox", { name: /^Why/ }).inputValue(), "The gate is closed then");
    assert.equal(its().length, 1);
    await second.keyboard.press("q");
    await second.keyboard.press(send);
    await until(() => there(session, id).some(({ to }) => to === other), "the other answer");
    await second.context().unroute("**/app/api/act");
  });
}
