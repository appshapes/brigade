// Asking somebody for a decision on the page, and the answer on the Home of whoever asked (work item 716), in every browser.

import assert from "node:assert/strict";
import { test } from "node:test";
import type { Locator, Page } from "playwright-core";
import type { Decision, PersonId, Project, Requirement } from "../src/shapes.ts";
import { LANTERN, PEOPLE, requirement, withProjects } from "../standin/made.ts";
import { elsewhere } from "../standin/server.ts";
import { BROWSERS, dialog, hold, KINDS, panel, pick, saysToo, Session, tabTo, until, waiting } from "./browser.ts";
import { withEachLetters } from "./letters.ts";

const person = (name: string) => PEOPLE.find((one) => one.name.startsWith(name))!;
const [KIM, SAM, NOOR] = [person("Kim"), person("sam"), person("Noor")];
const send = process.platform === "darwin" ? "Meta+Enter" : "Control+Enter";

for (const browser of BROWSERS) {
  const each = (name: string, run: (session: Session, page: Page, id: string) => Promise<void>) =>
    test(`${browser}: ${name}`, async () => {
      const opened = await KINDS[browser].launch();
      const session = await Session.start({ browser: opened });
      try {
        const board = session.board();
        // Nothing waits but what a test writes.
        for (const { whole } of board.held.values()) whole.comments = [];
        withProjects(board);
        const { id } = session.some(({ stands, waits_on, list, assignee_id }) => stands === "lists" && list === "todo" && !waits_on && !assignee_id);
        await run(session, session.page, id);
      } catch (error) {
        await session.end().catch((faults: Error) => saysToo(error as Error, faults.message));
        await opened.close();
        throw error;
      }
      await session.end();
      await opened.close();
    });
  /** One that measures a page, which runs with narrow and with wide letters. */
  const measures = (name: string, run: (session: Session, page: Page, id: string) => Promise<void>) => withEachLetters(each, name, run);
  /** The person's own question, put in the app: no session wrote it. */
  const asks = (session: Session, place: string, question: string, of: PersonId = SAM.id): string =>
    session.board().act(`own ${question}`, { do: "add-decision", in: place, question, of: { person_id: of } }, { person: KIM }).decision!;
  const answers = (session: Session, place: string, version: string, answer: string, by = SAM.name): string =>
    elsewhere(session.board(), { do: "answer-decision", in: place, version, answer }, by).decision!;
  const there = (session: Session, id: string): Decision[] => session.there(id).comments.flatMap(({ decision }) => decision ?? []);
  const waits = (page: Page): Locator => page.getByRole("region", { name: "Comments and answers" });
  const heading = (page: Page): Locator => waits(page).locator("h2");
  const field = (page: Page, name: RegExp | string): Locator => dialog(page).getByRole("textbox", { name });
  const description = (page: Page): Locator => panel(page).getByRole("textbox", { name: "Description" });
  const holds = (one: Locator) => until(() => one.evaluate((one) => one === document.activeElement), "the focus");
  const written = (page: Page) => dialog(page).getByRole("textbox").evaluateAll((all) => all.map((one) => (one as HTMLTextAreaElement).value));

  each("a question is put by key alone, is there before the server has answered, and is undone", async (session, page, id) => {
    await session.open(`board/${id}`);
    await panel(page).getByText("Comments and history").waitFor();
    await page.keyboard.press("Shift+Q");
    await holds(field(page, "The question"));
    const ask = dialog(page).getByRole("button", { name: /^Ask/ });
    const whom = dialog(page).getByRole("button", { name: /^Whom you ask/ });
    await page.keyboard.type("Do we print the code?");
    assert.ok(await ask.isDisabled(), "it asks nobody yet");
    await tabTo(page, whom);
    await page.keyboard.press("Enter");
    // Whoever asks is not among those whom they can ask.
    assert.equal(await page.getByRole("option", { name: /Kim Ortiz/ }).count(), 0);
    await page.keyboard.type("sam");
    await page.keyboard.press("Enter");
    await whom.getByText("sam").waitFor();
    await dialog(page).getByText("It stands on sam’s Home until they answer. It is not sent to Slack or mail. The whole team can read it.").waitFor();
    for (const [nth, text, why] of [[1, "Only in the mail", "Receipts are left lying about"], [2, "In small print", ""]] as const) {
      await tabTo(page, dialog(page).getByRole("button", { name: /^Add an/ }));
      await page.keyboard.press("Enter");
      await holds(field(page, `Option ${nth}`));
      if (nth === 2) {
        // Why something is an option says nothing without what that is.
        await field(page, /^Why/).last().fill("Nobody loses it");
        assert.ok(await ask.isDisabled());
        await field(page, /^Why/).last().fill("");
        await field(page, `Option ${nth}`).focus();
      }
      await page.keyboard.type(text);
      await tabTo(page, dialog(page).getByRole("button", { name: `Recommend option ${nth}` }));
      if (nth === 1) await page.keyboard.press("Enter");
      await page.keyboard.press("Tab");
      await page.keyboard.type(why);
    }
    assert.equal(await dialog(page).getByRole("button", { name: "Recommend option 1" }).getAttribute("aria-pressed"), "true");
    const go = hold(session);
    await page.keyboard.press(send);
    // It is there at once, with whom it asks and what they can choose from, and the work waits on them.
    const card = panel(page).locator(".decision", { hasText: "Do we print the code?" });
    await card.waitFor();
    const drawn = await card.innerText();
    assert.match(drawn, /sam/);
    assert.deepEqual(await card.locator(".put").allInnerTexts().then((all) => all.map((one) => one.replace(/\s+/g, " ").trim())), ["Only in the mailrecommended Receipts are left lying about", "In small print"]);
    await panel(page).getByRole("button", { name: /^Waits on/ }).getByText("sam").first().waitFor();
    go();
    await until(() => there(session, id).length === 1, "the question on the board");
    const { version: _, ...one } = there(session, id)[0]!;
    assert.deepEqual(one, {
      kind: "question", question: "Do we print the code?", reads: "open", of: SAM.name, of_id: SAM.id,
      options: [{ text: "Only in the mail", why: "Receipts are left lying about", recommended: true }, { text: "In small print" }],
    });
    // The next one begins with nothing.
    await page.keyboard.press("Shift+Q");
    assert.deepEqual(await written(page), [""]);
    await page.keyboard.press("Escape");
    await page.locator(".told").getByRole("button", { name: "Undo" }).click();
    await until(() => there(session, id)[0]!.reads === "withdrawn", "withdrawn on the board");
    await card.getByText("Withdrawn: it need not be answered").waitFor();
  });

  each("a question that is refused is back in the form it was written in", async (session, page, id) => {
    await session.open(`board/${id}`);
    await panel(page).getByRole("button", { name: "Ask for a decision" }).click();
    await field(page, "The question").fill("Which gate do they use?");
    await dialog(page).getByRole("button", { name: /^Whom you ask/ }).click();
    await page.getByRole("option", { name: /Noor/ }).click();
    await dialog(page).getByRole("button", { name: "Add an option to choose from" }).click();
    await field(page, "Option 1").fill("The north gate");
    await field(page, /^Why/).fill("It is lit");
    await dialog(page).getByRole("button", { name: "Recommend option 1" }).click();
    // It is there as it was left.
    await page.keyboard.press("Escape");
    await dialog(page).waitFor({ state: "detached" });
    await page.keyboard.press("Shift+Q");
    session.server.switches.refuse = { code: "invalid_input", message: "That looks like a password or a key.", retryable: false, details: { reason: "secret_in_payload" } };
    await dialog(page).getByRole("button", { name: /^Ask/ }).click();
    await page.getByText("What you wrote is there when you ask again.").waitFor();
    assert.equal(there(session, id).length, 0);
    await panel(page).getByRole("button", { name: "Ask for a decision" }).click();
    assert.deepEqual(await written(page), ["Which gate do they use?", "The north gate", "It is lit"]);
    await dialog(page).getByRole("button", { name: /^Whom you ask: Noor/ }).waitFor();
    assert.equal(await dialog(page).getByRole("button", { name: "Recommend option 1" }).getAttribute("aria-pressed"), "true");
    await dialog(page).getByRole("button", { name: /^Ask/ }).click();
    await until(() => there(session, id).length === 1, "the question on the board");
    assert.equal(there(session, id)[0]!.of_id, NOOR.id);
  });

  // Whoever is sent back to a form gets there from the notice that says so, whatever that lies over.
  for (const [width, height] of [[1280, 700], [390, 664]] as const)
    measures(`what was refused is gone on with from its notice, and says why in the form, ${width} by ${height}`, async (session, page, id) => {
      const why = "That looks like a password or a key.";
      const isRefused = () => void (session.server.switches.refuse = { code: "invalid_input", message: why, retryable: false, details: { reason: "secret_in_payload" } });
      const own = asks(session, `items/${id}`, "Which gate do they use?");
      await page.setViewportSize({ width, height });
      await session.open(`board/${id}`);
      await panel(page).getByText("Comments and history").waitFor();
      const alert = page.locator(".told .refused");
      const goOn = alert.getByRole("button", { name: "Go on with it" });
      const inForm = dialog(page).locator(".refused");
      const forms: [says: string, sends: RegExp, open: () => Promise<void>, fill: () => Promise<void>][] = [
        ["This was not asked.", /^Ask/, () => page.keyboard.press("Shift+Q"), async () => {
          await field(page, "The question").fill("Do we print the code?");
          await dialog(page).getByRole("button", { name: /^Whom you ask/ }).click();
          await page.getByRole("option", { name: /Noor/ }).click();
        }],
        ["This was not written down.", /^Write it down/, () => page.keyboard.press("d"), async () => {
          await field(page, "The question").fill("Do we print the code?");
          await field(page, "Decided").fill("Only the mail has it");
        }],
        ["This was not done.", /^Withdraw it/, () => panel(page).getByRole("button", { name: /^Withdraw/ }).first().click(), () => field(page, /^Why/).fill("We asked the harbour.")],
      ];
      for (const [says, sends, open, fill] of forms) {
        await open();
        await fill();
        const had = await written(page);
        isRefused();
        await dialog(page).getByRole("button", { name: sends }).click();
        await alert.getByText(why).waitFor();
        assert.equal(await alert.getByRole("button", { name: "Open it" }).count(), 0, "one way back");
        await goOn.click();
        await inForm.getByText(`${says} ${why}`).waitFor();
        assert.deepEqual([await written(page), await alert.count()], [had, 0], "it is told of in the form alone");
        // Left as it is, it is told of on the page again, and the next key is somebody's.
        await page.keyboard.press("Escape");
        await dialog(page).waitFor({ state: "detached" });
        await holds(goOn);
        // By its own key as well, which takes the button away that had the focus.
        await open();
        await inForm.waitFor();
        await page.keyboard.press("Escape");
        await dialog(page).waitFor({ state: "detached" });
        // What was clicked to open it has the focus again, where the browser gives a click that.
        if (says === "This was not done.") await until(() => page.evaluate(() => document.activeElement !== document.body), "the focus is somewhere");
        else await holds(goOn);
        await goOn.focus();
        await page.keyboard.press("Enter");
        await inForm.waitFor();
        // Refused once more it is told of once.
        isRefused();
        await dialog(page).getByRole("button", { name: sends }).click();
        await until(async () => (await alert.count()) === 1 && (await dialog(page).count()) === 0, "refused again");
        await until(() => page.evaluate(() => document.activeElement !== document.body), "the focus is somewhere");
        await goOn.click();
        await inForm.getByRole("button", { name: "I have read this" }).click();
        await inForm.waitFor({ state: "detached" });
        assert.deepEqual(await written(page), had);
        await page.keyboard.press("Escape");
        await dialog(page).waitFor({ state: "detached" });
        assert.equal(await alert.count(), 0, "it was read");
      }
      // By the key as well, and what is sent again is told of nowhere.
      await page.keyboard.press("Shift+Q");
      isRefused();
      await dialog(page).getByRole("button", { name: /^Ask/ }).click();
      await alert.waitFor();
      await page.keyboard.press("d");
      assert.deepEqual([await inForm.count(), await alert.count()], [0, 1], "it is of another form");
      await page.keyboard.press("Escape");
      await page.keyboard.press("Shift+Q");
      await inForm.waitFor();
      await dialog(page).getByRole("button", { name: /^Ask/ }).click();
      await until(() => there(session, id).length === 2, "the question on the board");
      assert.deepEqual([await alert.count(), there(session, id).find(({ version }) => version === own)!.reads], [0, "open"]);
    });

  each("a requirement, what is said of one, a project and a work item are gone on with too", async (session, page) => {
    const why = "Not like this.";
    const alert = page.locator(".told .refused");
    const sent = async (name: RegExp) => {
      session.server.switches.refuse = { code: "invalid_input", message: why, retryable: false };
      await dialog(page).getByRole("button", { name }).click();
      await alert.getByText(why).waitFor();
      await alert.getByRole("button", { name: "Go on with it" }).click();
    };
    await session.open(`projects/${LANTERN}`);
    await page.getByRole("button", { name: "Add a requirement" }).click();
    await field(page, "Title").fill("The code is read aloud");
    await field(page, "Under the heading").fill("The mail");
    await sent(/^Add the requirement/);
    await dialog(page).getByText(why).waitFor();
    assert.deepEqual(await written(page), ["The code is read aloud", "", "The mail"]);
    // What is changed there is kept, whichever way it is opened next.
    await field(page, "Under the heading").fill("The post");
    await page.keyboard.press("Escape");
    await page.getByRole("button", { name: "Add a requirement" }).click();
    assert.deepEqual(await written(page), ["The code is read aloud", "", "The post"]);
    await dialog(page).getByRole("button", { name: "I have read this" }).click();
    await page.keyboard.press("Escape");

    await page.locator("[data-requirement]").nth(3).focus();
    await page.keyboard.press("s");
    await dialog(page).getByRole("radio", { name: /^In part/ }).check({ force: true });
    await field(page, "What it does").first().fill("One.");
    await field(page, "What it does not").fill("The other.");
    await sent(/^Say so/);
    await dialog(page).getByText(why).waitFor();
    assert.deepEqual(await written(page), ["One.", "The other."]);
    await dialog(page).getByRole("button", { name: "I have read this" }).click();
    await page.keyboard.press("Escape");

    await page.keyboard.press("ControlOrMeta+k");
    await page.keyboard.type("Add a project");
    await dialog(page).getByRole("option", { name: "Add a project" }).click();
    await field(page, "What is it called?").fill("Harbour two");
    await sent(/^Add the project/);
    await dialog(page).getByText(why).waitFor();
    await page.keyboard.type(" and three");
    assert.deepEqual(await written(page), ["Harbour two and three"]);
    await dialog(page).getByRole("button", { name: "I have read this" }).click();
    await page.keyboard.press("Escape");

    await page.keyboard.press("c");
    await field(page, "Title").fill("Print the code");
    await sent(/^Add/);
    await dialog(page).getByText("“Print the code” was not added.").waitFor();
    assert.equal(await field(page, "Title").inputValue(), "Print the code");
  });

  /** Sends what the open form has, and is refused. */
  const isRefused = async (session: Session, page: Page, name: RegExp) => {
    session.server.switches.refuse = { code: "invalid_input", message: "Not like this.", retryable: false };
    await dialog(page).getByRole("button", { name }).click();
    await page.locator(".told .refused").waitFor();
  };
  const inPart = async (page: Page, does: string, not: string) => {
    await pick(dialog(page).getByRole("radio", { name: /^In part/ }));
    await dialog(page).getByRole("textbox", { name: "What it does", exact: true }).fill(does);
    await field(page, "What it does not").fill(not);
  };

  each("why an answer for a release was refused stands in the form of that answer, and no other one takes it away", async (session, page) => {
    const one = (session.board().projects as unknown as { all: Map<string, { project: Project; requirements: Requirement[] }> }).all.get(LANTERN)!;
    one.project.releases = [{ id: "00000000000000a1", name: "1.4", published: "2026-12-18" }];
    const need = one.requirements[3]!;
    delete need.mark;
    need.reads = "not_yet";
    need.coming = [{ version: "7b1c22d9", is: "holds", since: { releases: ["00000000000000a1"] }, at: "2026-12-13T09:00:00Z", by: "dana@example.com" }];
    await session.open(`projects/${LANTERN}`);
    const row = page.locator(`[id="${requirement(4)}"]`);
    const alert = page.locator(".told .refused");
    await row.getByRole("button", { name: "No, say how it is" }).click();
    await inPart(page, "The one.", "The other.");
    await isRefused(session, page, /^Say so/);
    await row.focus();
    await page.keyboard.press("s");
    await dialog(page).waitFor();
    assert.deepEqual([await dialog(page).locator(".refused").count(), await alert.count()], [0, 1]);
    await pick(dialog(page).getByRole("radio", { name: /^It does not hold/ }));
    await dialog(page).getByRole("button", { name: "Say so" }).click();
    await until(() => need.mark?.is === "does_not_hold" || session.board().projects.page(LANTERN).requirements[3]!.mark?.is === "does_not_hold", "the other answer on the board");
    assert.equal(await alert.count(), 1, "the first is told of still");
    await alert.getByRole("button", { name: "Go on with it" }).click();
    await dialog(page).waitFor();
    assert.deepEqual(await written(page), ["The one.", "The other."]);
  });

  each("what goes with a mark and with a roadmap item for a requirement is there again too", async (session, page) => {
    await session.open(`projects/${LANTERN}`);
    const goOn = page.locator(".told .refused").getByRole("button", { name: "Go on with it" });
    const nth = session.board().projects.page(LANTERN).requirements.findIndex(({ mark }) => mark?.is === "holds") + 1;
    await page.locator(`[id="${requirement(nth)}"]`).focus();
    await page.keyboard.press("s");
    await inPart(page, "The one.", "The other.");
    await pick(dialog(page).getByRole("checkbox"));
    await isRefused(session, page, /^Say so/);
    await goOn.click();
    assert.ok(await dialog(page).getByRole("checkbox").isChecked());
    await dialog(page).getByRole("button", { name: "I have read this" }).click();
    await page.keyboard.press("Escape");

    const row = page.locator(`[id="${requirement(9)}"]`);
    await row.getByRole("button", { name: /^Plan it/ }).or(row.getByRole("button", { name: /^More/ })).first().click();
    const plan = dialog(page).getByRole("option", { name: /^Put a roadmap item to it/ });
    if (await plan.count()) await plan.click();
    await dialog(page).getByRole("option", { name: "Add a roadmap item for it" }).click();
    await field(page, "Title").fill("A goal for it");
    await isRefused(session, page, /^Add the roadmap item/);
    await goOn.click();
    await dialog(page).getByRole("button", { name: /^Add the roadmap item/ }).click();
    const goal = () => [...session.board().held.values()].find(({ whole }) => whole.title === "A goal for it")?.whole;
    await until(() => goal()?.serves?.length === 1, "what it serves");
    assert.deepEqual([goal()!.serves, goal()!.in_project], [[requirement(9)], LANTERN]);
  });

  measures("the reason leaves the way to what a form is sent with, and crops no other text", async (session, page, id) => {
    await page.setViewportSize({ width: 390, height: 664 });
    await session.open(`projects/${LANTERN}`);
    await page.locator(`[id="${requirement(5)}"]`).focus();
    await page.keyboard.press("s");
    await inPart(page, "The one.", "The other.");
    await isRefused(session, page, /^Say so/);
    await page.locator(".told .refused").getByRole("button", { name: "Go on with it" }).click();
    const says = dialog(page).getByRole("button", { name: "Say so" });
    await says.waitFor();
    const { x, y, width, height } = (await dialog(page).boundingBox())!;
    await page.mouse.move(x + width / 2, y + height / 2);
    await page.mouse.wheel(0, 600);
    await until(async () => {
      const at = (await says.boundingBox())!;
      return at.y + at.height <= y + height;
    }, "it is scrolled into sight");
    await page.keyboard.press("Escape");

    await page.setViewportSize({ width: 1280, height: 800 });
    await session.open(`board/${id}`);
    await panel(page).getByRole("button", { name: "Edit", exact: true }).click();
    await description(page).fill("Mine");
    elsewhere(session.board(), { do: "edit", id, description: { was: session.there(id).description ?? "", is: Array.from({ length: 60 }, (_, n) => `Line ${n}`).join("\n") } });
    await description(page).focus();
    await page.keyboard.press("Escape");
    const theirs = dialog(page).locator("[data-theirs]");
    await until(async () => (await theirs.innerText()).includes("Line 59"), "their text");
    assert.ok(await theirs.evaluate((one) => one.scrollHeight <= one.clientHeight), "all of it stands there");
  });

  each("nobody is sent back to a form that the page offers no more: what they wrote is shown to copy", async (session, page, id) => {
    const alert = page.locator(".told .refused");
    const goOn = alert.getByRole("button", { name: "Go on with it" });
    // What the page sends reaches the server when it is let go.
    const late = async (): Promise<() => void> => {
      let go = () => {};
      const held = new Promise<void>((over) => (go = over));
      await page.route("**/act", async (route) => (await held, await route.continue()));
      return go;
    };
    const own = asks(session, `items/${id}`, "Which gate do they use?");
    await session.open(`board/${id}`);
    await panel(page).getByText("Comments and history").waitFor();
    // Somebody answers the question before its withdrawal is there.
    await panel(page).getByRole("button", { name: /^Withdraw/ }).first().click();
    await field(page, /^Why/).fill("We asked the harbour.");
    let go = await late();
    await dialog(page).getByRole("button", { name: "Withdraw it" }).click();
    answers(session, `items/${id}`, own, "The north gate.");
    go();
    await alert.getByText("Somebody answered this while you wrote.").waitFor();
    assert.deepEqual([await alert.locator("pre").innerText(), await goOn.count()], ["We asked the harbour.", 0]);
    await alert.getByRole("button", { name: "I have read this" }).click();
    // The work ends after a question about it was refused, and is taken up again.
    const refused = async (question: string) => {
      await page.keyboard.press("Shift+Q");
      await field(page, "The question").fill(question);
      if (await dialog(page).getByRole("button", { name: "Whom you ask: Noor Haddad" }).count() === 0) {
        await dialog(page).getByRole("button", { name: /^Whom you ask/ }).click();
        await page.getByRole("option", { name: /Noor/ }).click();
      }
    };
    await refused("Do we print the code?");
    await isRefused(session, page, /^Ask/);
    await goOn.waitFor();
    elsewhere(session.board(), { do: "state", id, is: "done" });
    await alert.locator("pre").waitFor();
    assert.deepEqual([await alert.locator("pre").innerText(), await goOn.count(), await alert.getByText("when you ask again").count()], ["Do we print the code?", 0, 0]);
    elsewhere(session.board(), { do: "state", id, is: "open" });
    await goOn.click();
    assert.equal((await written(page))[0], "Do we print the code?");
    // And before the refusal comes.
    go = await late();
    session.server.switches.refuse = { code: "invalid_input", message: "Not like this.", retryable: false };
    await dialog(page).getByRole("button", { name: /^Ask/ }).click();
    elsewhere(session.board(), { do: "state", id, is: "done" });
    go();
    await alert.locator("pre").waitFor();
    assert.deepEqual([await alert.locator("pre").innerText(), await goOn.count()], ["Do we print the code?", 0]);
  });

  each("what comes back to a page that has not read the project is shown to copy, with no way to a form that would not have it", async (session, page) => {
    await session.open(`projects/${LANTERN}`);
    await page.getByRole("button", { name: "Ask for a decision" }).last().click();
    await field(page, "The question").fill("Do we print the code?");
    await dialog(page).getByRole("button", { name: /^Whom you ask/ }).click();
    await page.getByRole("option", { name: /Noor/ }).click();
    session.server.switches.down = true;
    await dialog(page).getByRole("button", { name: /^Ask/ }).click();
    await dialog(page).waitFor({ state: "detached" });
    session.server.switches.refuse = { code: "invalid_input", message: "Not like this.", retryable: false };
    session.server.switches.down = false;
    await session.open("board");
    const alert = page.locator(".told .refused");
    await alert.getByText("Not like this.").waitFor();
    assert.equal(await alert.locator("pre").innerText(), "Do we print the code?");
    assert.equal(await alert.getByRole("button", { name: "Go on with it" }).count(), 0);
  });

  each("in a team of one there is nobody to ask", async (session, page, id) => {
    session.board().people.splice(1);
    await session.open(`board/${id}`);
    await panel(page).getByRole("button", { name: "Write down a decision" }).waitFor();
    assert.equal(await page.getByRole("button", { name: "Ask for a decision" }).count(), 0);
    await page.keyboard.press("Shift+Q");
    await page.waitForTimeout(200);
    assert.equal(await dialog(page).count(), 0);
  });

  each("an answer waits on the Home of whoever asked, wherever it stands, until they have opened it", async (session, page, id) => {
    const places = [`items/${id}`, `requirements/${requirement(3)}`, `projects/${LANTERN}`];
    const versions = places.map((place, nth) => answers(session, place, asks(session, place, `Question ${nth}?`), `Answer ${nth}.`));
    // What a session asked goes to the session, and is no news for its person.
    const ofSession = elsewhere(session.board(), { do: "add-decision", in: places[0]!, question: "And that?", of: { person_id: SAM.id } }, KIM.name).decision!;
    answers(session, places[0]!, ofSession, "Told to the session.");
    // Nor is one from longer ago than a week, in a browser that they never used before.
    answers(session, places[0]!, asks(session, places[0]!, "And before?"), "Long read.");
    session.there(id).comments.at(-1)!.at = new Date(Date.now() - 8 * 86_400_000).toISOString();
    await session.open("home");
    const line = (nth: number) => waits(page).getByRole("link").filter({ hasText: `sam answered you: “Answer ${nth}.”` });
    for (const nth of [0, 1, 2]) await line(nth).waitFor();
    for (const none of ["Told to the session.", "Long read."]) assert.equal(await waits(page).getByText(none).count(), 0, none);
    assert.equal(await heading(page).innerText(), "Comments and answers 3 new");
    // Opened, it is where the answer stands, and no line of Home's when they are back. The project's page has not shown the
    // answer on a requirement of it that is closed there.
    for (const [nth, url] of [[0, `/${id}`], [2, `/projects/${LANTERN}`], [1, `/projects/${LANTERN}`]] as const) {
      await line(nth).click();
      await page.waitForURL(new RegExp(url));
      const answer = page.locator(`[data-version="${versions[nth]}"]`);
      await answer.waitFor();
      await until(() => answer.evaluate((one) => one === document.activeElement), `answer ${nth} has the focus`);
      await session.open("home");
      await until(async () => (await line(nth).count()) === 0, `no line of answer ${nth}`);
    }
  });

  each("an answer that comes while Home is open is offered, and on one's own work item it has one line", async (session, page) => {
    const mine = session.some(({ stands, assignee_id }) => stands === "lists" && assignee_id === KIM.id);
    const place = `items/${mine.id}`;
    const version = asks(session, place, "Which side?");
    await session.open("home");
    await page.getByRole("heading", { level: 1 }).waitFor();
    assert.equal(await page.getByText("answered you").count(), 0);
    answers(session, place, version, "The left one.");
    await waiting(page, "sam answered you: “The left one.”");
    assert.equal(await waits(page).getByRole("link").filter({ hasText: mine.title }).count(), 1);
    assert.equal(await page.getByText("The left one.").count(), 1);
    // What somebody writes there after that is the later of the two, and is what the line says.
    session.board().act("noor", { do: "comment", id: mine.id, text: "Stop, the gate is broken." }, { person: NOOR });
    await waits(page).getByText("Stop, the gate is broken.").waitFor();
    assert.equal(await waits(page).getByRole("link").filter({ hasText: mine.title }).count(), 1);
    // And a line that somebody reads stays where it is when an answer comes to its work item.
    answers(session, place, asks(session, place, "And how high?"), "As high as it goes.");
    await waits(page).getByText("As high as it goes.").waitFor();
    assert.equal(await waits(page).getByRole("link").filter({ hasText: mine.title }).count(), 1);
    assert.equal(await page.getByRole("button", { name: "Something new for you" }).count(), 0);
  });

  measures("on a phone an answer has a second line beside the whole name of whoever gave it, and one on a wide window", async (session, page, id) => {
    const place = `items/${id}`;
    Object.assign(session.board().people.find(({ id }) => id === SAM.id)!, { name: "Rob", named: { label: SAM.name, by_id: KIM.id, at: new Date().toISOString() } });
    answers(session, place, asks(session, place, "Which gate?"), "The north one, and the south one when it is closed for the season or the snow is high.", "Rob");
    for (const [width, lines] of [[390, 2], [1280, 1]] as const) {
      await page.setViewportSize({ width, height: 844 });
      await session.open("home");
      const says = waits(page).locator(".in-two");
      await says.waitFor();
      const [high, line] = await says.evaluate((one) => [one.getBoundingClientRect().height, parseFloat(getComputedStyle(one).lineHeight)] as const);
      assert.equal(Math.round(high / line), lines, `at ${width}: ${high} of ${line}`);
    }
  });

  each("whose answer it is stands on Home as it does where it is written, and a decision in the question's place is one", async (session, page, id) => {
    const place = `items/${id}`;
    const sam = session.board().people.find(({ id }) => id === SAM.id)!;
    Object.assign(sam, { name: "Rob", named: { label: SAM.name, by_id: KIM.id, at: new Date().toISOString() } });
    elsewhere(session.board(), { do: "answer-decision", in: place, version: asks(session, place, "Which gate?"), answer: "The north one." }, "Rob");
    // The app writes no such answer: a session does, with its command.
    there(session, id).at(-1)!.by_session = true;
    const question = asks(session, place, "Which lamp?");
    const made = elsewhere(session.board(), { do: "add-decision", in: place, question: "Which light?", answer: "None at all.", replaces: [{ in: place, version: question }] }, "Rob").decision!;
    await session.open("home");
    await waits(page).getByText(`A session of Rob (${SAM.name}) decided what you asked: “The north one.”`).waitFor();
    await waits(page).getByText(`Rob (${SAM.name}) answered you: “None at all.”`).waitFor();
    // Taken back, it is an answer no more.
    session.board().act("back", { do: "take-back-decision", in: place, version: made }, { person: sam });
    await until(async () => (await waits(page).getByText("None at all.").count()) === 0, "gone with the decision");
  });

  measures("the button that sends a decision or a question is in sight, however much is written over it", async (session, page, id) => {
    await page.setViewportSize({ width: 390, height: 664 });
    await session.open(`board/${id}`);
    for (const [opens, sends, more] of [["Ask for a decision", /^Ask/, /^Add an/], ["Write down a decision", /^Write it down/, /^Add (another|what) /]] as const) {
      await panel(page).getByRole("button", { name: opens }).click();
      await field(page, "The question").fill("Which gate do they use?");
      for (let nth = 0; nth < 2; nth++) await dialog(page).getByRole("button", { name: more }).first().click();
      const [box, foot] = await Promise.all([dialog(page), dialog(page).getByRole("button", { name: sends })].map((one) => one.boundingBox()));
      assert.ok(foot!.y >= box!.y && foot!.y + foot!.height <= box!.y + box!.height, `${opens}: ${JSON.stringify([box, foot])}`);
      assert.ok(await dialog(page).locator(".scrolls").evaluate((one) => one.scrollHeight > one.clientHeight), "there is more than the box has room for");
      await page.keyboard.press("Escape");
      await dialog(page).waitFor({ state: "detached" });
    }
  });

  each("nobody is asked where a question would reach nobody", async (session, page) => {
    const open = [...session.board().held.values()].filter(({ whole }) => whole.stands === "lists" && !whole.kind).slice(0, 3);
    for (const [nth, is] of (["done", "later", "dropped"] as const).entries()) {
      const { id } = open[nth]!.whole;
      session.board().act(`state ${is}`, { do: "state", id, is }, { person: SAM });
      await session.open(`board/${id}`);
      await panel(page).getByRole("button", { name: "Write down a decision" }).waitFor();
      assert.equal(await page.getByRole("button", { name: "Ask for a decision" }).count(), 0);
      await page.keyboard.press("Shift+Q");
      await page.waitForTimeout(100);
      assert.equal(await dialog(page).count(), 0);
    }
  });

  each("a question that is undone before it is refused is told of once", async (session, page, id) => {
    await session.open(`board/${id}`);
    await panel(page).getByRole("button", { name: "Ask for a decision" }).click();
    await field(page, "The question").fill("Which gate do they use?");
    await dialog(page).getByRole("button", { name: /^Whom you ask/ }).click();
    await page.getByRole("option", { name: /Noor/ }).click();
    const go = hold(session);
    session.server.switches.refuse = { code: "invalid_input", message: "That looks like a password or a key.", retryable: false, details: { reason: "secret_in_payload" } };
    await dialog(page).getByRole("button", { name: /^Ask/ }).click();
    await page.locator(".told").getByRole("button", { name: "Undo" }).click();
    go();
    await page.getByText("That looks like a password or a key.").waitFor();
    await page.waitForTimeout(300);
    assert.equal(await page.getByText("could not be put back").count(), 0);
  });

  each("on a board with no work an answer that comes while Home is open is offered too", async (session, page) => {
    const board = session.board();
    board.held.clear();
    const place = `projects/${LANTERN}`;
    const version = asks(session, place, "Which side?");
    await session.open("home");
    await page.getByRole("heading", { level: 1 }).waitFor();
    answers(session, place, version, "The left one.");
    await waiting(page, "sam answered you: “The left one.”");
  });
}
