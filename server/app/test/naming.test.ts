// What the board shows a person as (work item 674): everybody names themselves, the team's owner names anybody, and a name says
// nothing of who somebody is where that matters: there the label stands beside it.

import assert from "node:assert/strict";
import { test } from "node:test";
import type { BrowserContextOptions, Locator, Page } from "playwright-core";
import { LANTERN, withProjects } from "../standin/made.ts";
import { elsewhere, TEAMS } from "../standin/server.ts";
import { BROWSERS, dialog, KINDS, panel, saysToo, Session, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";
import { inEachZone } from "./when.ts";

const PHONE: BrowserContextOptions = { viewport: { width: 390, height: 844 }, hasTouch: true };
const team = (page: Page): Locator => page.locator("section", { has: page.getByRole("heading", { name: "In the team" }) }).locator("li");
const field = (page: Page): Locator => dialog(page).getByRole("textbox", { name: /^(Your name|Name)$/ });
const line = (page: Page): Locator => dialog(page).getByRole("textbox", { name: /^What / });
const save = (page: Page): Promise<void> => dialog(page).getByRole("button", { name: "Save", exact: true }).click();

for (const browser of BROWSERS) {
  const each = (name: string, run: (session: Session, page: Page) => Promise<void>, context: BrowserContextOptions = {}) =>
    test(`${browser}: ${name}`, async () => {
      const opened = await KINDS[browser].launch();
      const session = await Session.start({ browser: opened, context });
      try {
        await run(session, session.page);
      } catch (error) {
        await session.end().catch((faults: Error) => saysToo(error as Error, faults.message));
        await opened.close();
        throw error;
      }
      await session.end();
      await opened.close();
    });

  each("somebody gives themselves a name, and is called so everywhere at once", async (session, page) => {
    const board = session.board();
    const you = board.people[0]!;
    const label = you.name;
    const mine = session.some(({ assignee_id, stands, kind }) => assignee_id === you.id && stands === "lists" && !kind);
    await session.open("board");
    const card = page.locator(`#main [data-id="${mine.id}"]`);
    const colour = () => card.locator(".face").evaluate((face) => (face as HTMLElement).style.getPropertyValue("--hue"));
    const before = await colour();
    await page.locator(".side .account").click();
    await dialog(page).getByRole("button", { name: `Your name in ${board.name}…` }).click();
    assert.equal(await field(page).inputValue(), "");
    await dialog(page).getByText(`Without a name the board shows ${label.split("@")[0]}.`).waitFor();
    await field(page).fill("Robin Vale");
    await dialog(page).getByText(`Everybody in ${board.name} sees this name. ${label.includes("@") ? "Your address" : `“${label}”`} stays on the page People.`).waitFor();
    await page.keyboard.press("Enter");
    await dialog(page).waitFor({ state: "detached" });
    await page.locator(".side .account").getByText("Robin Vale").waitFor();
    await card.getByText("Assigned to Robin Vale").waitFor({ state: "attached" });
    assert.equal(await colour(), before, "the face keeps its colour");
    // The menu says the address under it, and the name is there to change.
    await page.locator(".side .account").click();
    await dialog(page).locator(".who-it-is").getByText("kim@example.com").waitFor();
    await dialog(page).getByRole("button", { name: `Your name in ${board.name}…` }).click();
    assert.equal(await field(page).inputValue(), "Robin Vale");
    // An empty one gives the label back.
    await field(page).fill("");
    await save(page);
    await until(() => board.people[0]!.name === label && !board.people[0]!.named, "the label again");
    await page.locator(".side .account").getByText(label.split("@")[0]!, { exact: true }).waitFor();
  });

  for (const colorScheme of ["light", "dark"] as const) {
    each(`ten people have ten colours, and nobody's changes when somebody joins, ${colorScheme}`, async (session, page) => {
      const board = session.board();
      const names = ["Alina", "Bo Lindqvist", "Cleo", "Dov", "Edda", "Femi", "Gita", "Hugo", "Ines", "Joon"];
      const came = (day: number) => ({ came: `2026-12-${String(day).padStart(2, "0")}T08:00:00Z` });
      board.people.forEach((one, nth) => Object.assign(one, came(1 + nth)));
      for (const name of names.slice(board.people.length)) board.people.push({ id: `00000000000000b${board.people.length}`, name, ...came(1 + board.people.length) });
      const work = session.board().board(board.people[0]!.id, "").items.filter(({ kind, stands, list }) => !kind && stands === "lists" && list === "todo");
      board.people.forEach(({ id }, nth) => elsewhere(board, { do: "assign", id: work[nth]!.id, to: { person_id: id } }));
      await session.open("board");
      const colours = () => Promise.all(work.slice(0, 10).map(({ id }) => page.locator(`#main [data-id="${id}"] .face`).evaluate((face) => getComputedStyle(face).backgroundColor)));
      await page.locator(`#main [data-id="${work[0]!.id}"]`).waitFor();
      const before = await colours();
      assert.equal(new Set(before).size, 10, before.join(" "));
      // Far enough apart for the eye: 36 degrees, each.
      const hues = await page.locator("#main [data-id] .face:not(.nobody)").evaluateAll((all) => all.map((face) => Number((face as HTMLElement).style.getPropertyValue("--hue"))));
      assert.deepEqual([...new Set(hues)].sort((a, b) => a - b), Array.from({ length: 10 }, (_, place) => 15 + 36 * place));
      // By the id they are before everybody.
      board.people.push({ id: "0000000000000001", name: "Kai", ...came(20) });
      elsewhere(board, { do: "assign", id: work[10]!.id, to: { person_id: "0000000000000001" } });
      await page.locator(`#main [data-id="${work[10]!.id}"]`).getByText("Assigned to Kai").waitFor({ state: "attached" });
      assert.deepEqual(await colours(), before);
    }, { colorScheme, viewport: { width: 1280, height: 3000 } });
  }

  each("who does not own the team names nobody else, and People says who named whom", async (session, page) => {
    const board = session.board();
    const [you, sam] = board.people;
    board.call(sam!, "Samira", sam!.id);
    await session.open("people", TEAMS.ours);
    await team(page).first().waitFor();
    assert.equal(await team(page).getByRole("button", { name: /^Edit…/ }).count(), 1);
    await team(page).filter({ hasText: "Samira" }).getByText(`${sam!.named!.label}, chose this name on`).waitFor();
    await team(page).getByRole("button", { name: /^Edit…/ }).click();
    await field(page).fill("samira");
    await save(page);
    await dialog(page).getByRole("alert").getByText("Somebody else in the team has that name, or had it.").waitFor();
    assert.equal(await field(page).inputValue(), "samira");
    assert.ok(await field(page).evaluate((input) => input === document.activeElement), "the focus is in the field");
    await field(page).fill("Robin");
    await save(page);
    await dialog(page).waitFor({ state: "detached" });
    assert.equal(you!.name, "Robin");
  });

  each("the owner names somebody, who is known by the label where it is settled who they are", async (session, page) => {
    const board = session.board(TEAMS.large);
    const sam = board.people.find(({ name }) => name === "sam@example.com")!;
    await session.open("people", TEAMS.large);
    const line = team(page).filter({ hasText: "sam@example.com" });
    await line.getByRole("button", { name: /^Edit…/ }).click();
    await page.getByRole("dialog", { name: "sam@example.com", exact: true }).waitFor();
    await field(page).fill("Samira");
    await dialog(page).getByText(`Everybody in ${board.name} sees this name for sam@example.com.`).waitFor();
    await save(page);
    await line.getByText("sam@example.com, named by you on").waitFor();
    assert.equal(sam.name, "Samira");
    await page.getByText("Did Samira (sam@example.com) in the list below do it?").waitFor();
    await line.getByRole("button", { name: /^Edit…/ }).click();
    await page.getByRole("dialog", { name: "Samira", exact: true }).waitFor();
    await dialog(page).getByText("sees this name for sam@example.com.").waitFor();
    await page.keyboard.press("Escape");
    await line.getByRole("button", { name: /^Remove/ }).click();
    await dialog(page).getByText("Samira (sam@example.com) cannot open the board").waitFor();
  });

  each("somebody says what they do, and what the window did not change stays as somebody else has it by then", async (session, page) => {
    const board = session.board();
    const [you] = board.people;
    await session.open("people", TEAMS.ours);
    const mine = team(page).filter({ hasText: "(you)" });
    await mine.getByRole("button", { name: /^Edit…/ }).click();
    assert.equal(await line(page).inputValue(), "");
    await dialog(page).getByText(`Everybody in ${board.name} sees it on the page People, below the name.`).waitFor();
    // An owner gives them a name while the window is open.
    board.call(you!, "Kim Ortiz", board.people[1]!.id);
    await mine.getByText("Kim Ortiz", { exact: false }).first().waitFor();
    await line(page).fill("Runs the booking pages");
    // Enter sends it, and makes no second line. A text with two lines becomes one.
    await page.keyboard.press("Enter");
    await dialog(page).waitFor({ state: "detached" });
    await mine.locator(".they-do").getByText("Runs the booking pages", { exact: true }).waitFor();
    assert.deepEqual([you!.name, you!.says], ["Kim Ortiz", "Runs the booking pages"]);
    await mine.getByRole("button", { name: /^Edit…/ }).click();
    assert.equal(await field(page).inputValue(), "Kim Ortiz");
    await line(page).fill("Runs the booking pages,\nand decides what goes out");
    assert.equal(await line(page).inputValue(), "Runs the booking pages, and decides what goes out");
    // With nothing in it the line goes.
    await line(page).fill("");
    await save(page);
    await until(() => you!.says === undefined, "no line any more");
    await mine.locator(".they-do").waitFor({ state: "detached" });
    assert.equal(you!.name, "Kim Ortiz");
    // Nobody else's is theirs to write.
    assert.equal(await team(page).getByRole("button", { name: /^Edit…/ }).count(), 1);
  });

  each("the window counts the last characters of a description, and says at the field what is wrong with it", async (session, page) => {
    const sam = session.board(TEAMS.large).people.find(({ name }) => name === "sam@example.com")!;
    await session.open("people", TEAMS.large);
    await team(page).filter({ hasText: "sam@example.com" }).getByRole("button", { name: /^Edit…/ }).click();
    await dialog(page).getByText("What they do").waitFor();
    await line(page).fill("a".repeat(64));
    await dialog(page).getByText("below the name.").waitFor();
    await line(page).press("a");
    await dialog(page).getByText("15 characters left.").waitFor();
    await line(page).fill("a".repeat(79));
    await dialog(page).getByText("1 character left.").waitFor();
    await line(page).press("a");
    await line(page).press("a");
    assert.equal((await line(page).inputValue()).length, 80);
    // An emoji is one character for the server, and for the count.
    await line(page).fill(`${"a".repeat(64)}🚢`);
    await dialog(page).getByText("15 characters left.").waitFor();
    await line(page).fill("The key is SECRET-SHAPED");
    await save(page);
    await dialog(page).getByRole("alert").getByText("This looks like it has a password or a key in it").waitFor();
    assert.ok(await line(page).evaluate((box) => box === document.activeElement && box.getAttribute("aria-invalid") === "true"), "the focus is where it is wrong");
    assert.equal(await field(page).getAttribute("aria-invalid"), null);
    await line(page).fill("Harbour offices and timetables");
    await save(page);
    await until(() => sam.says === "Harbour offices and timetables", "the line");
  });

  each("a gateway stands after the people with a sign and one button, and is called what an owner says", async (session, page) => {
    const board = session.board(TEAMS.large);
    const [email, slack] = [board.carry("email"), board.carry("slack")];
    await session.open("people", TEAMS.large);
    const gates = team(page).filter({ hasText: "A gateway, not a person" });
    await gates.nth(1).waitFor();
    const all = await team(page).evaluateAll((rows) => rows.map((row) => row.className));
    assert.deepEqual(all.slice(-2), ["gate", "gate"]);
    assert.equal(all.filter((one) => one === "gate").length, 2);
    assert.equal(await gates.first().locator(":scope > .face").innerText(), "", "a sign, and no letters");
    assert.equal(await gates.first().locator("button").count(), 1);
    assert.equal(await gates.first().getByText("computer").count(), 0);
    assert.equal(await gates.getByText("named by").count(), 0);
    const its = team(page).filter({ hasText: "carries Slack messages" });
    await its.getByRole("button", { name: "Edit… The name and description of Slack" }).click();
    assert.deepEqual([await field(page).inputValue(), await line(page).inputValue()], ["", ""]);
    await dialog(page).getByText("Without a name the board shows Slack.").waitFor();
    await dialog(page).getByText("What it does").waitFor();
    await dialog(page).getByText("Without a description the page People shows “A gateway, not a person: carries Slack messages between people and sessions”.").waitFor();
    await field(page).fill("Harbour chat");
    await dialog(page).getByText(`Everybody in ${board.name} sees this name for Slack.`).waitFor();
    await line(page).fill("The channel of the northern harbours");
    await save(page);
    const named = team(page).filter({ hasText: "Harbour chat" });
    await named.getByText("The channel of the northern harbours", { exact: true }).waitFor();
    await named.getByText("named by you on").waitFor();
    assert.match(await named.innerText(), /Harbour chat\s*, a gateway/, "the sign alone says it no more, and who hears the page is told");
    // Empty fields give back what it is by itself.
    await named.getByRole("button", { name: /^Edit…/ }).click();
    await field(page).fill("");
    await line(page).fill("");
    await save(page);
    await its.getByRole("button", { name: "Edit… The name and description of Slack" }).waitFor();
    assert.deepEqual([slack.name, slack.named, slack.says], ["Slack", undefined, undefined]);
    assert.doesNotMatch(await its.innerText(), /, a gateway/);
    await until(() => its.getByRole("button").evaluate((is) => is === document.activeElement), "the button that was pressed has the focus again");
    // The server has the other one no more.
    board.carry("email", true);
    await until(async () => (await gates.count()) === 1, "one row fewer");
    assert.equal(email.name, "Email");
  });

  inEachZone(each, "an owner is told whom the server set apart from a gateway, and nobody else is", async (session, page) => {
    const at = "2026-12-31T12:00:00Z";
    const told = page.getByText(`Until ${new Date(at).toLocaleDateString("en-US", { dateStyle: "long" })}, the board had sam@example.com and the gateway Slack as one person. Each is on its own again.`, { exact: true });
    for (const [ref, is] of [[TEAMS.large, 1], [TEAMS.ours, 0]] as const) {
      const board = session.board(ref);
      const slack = board.carry("slack");
      const sam = board.people.find(({ name }) => name === "sam@example.com")!;
      board.apart.set(slack.id, { people: [{ person_id: sam.id, name: sam.name }], at });
      await session.open("people", ref);
      await team(page).filter({ hasText: "carries Slack messages" }).waitFor();
      assert.equal(await told.count(), is);
    }
  });

  each("an owner says of whoever may be what a gateway was that they were, or who they are", async (session, page) => {
    const board = session.board(TEAMS.large);
    const mail = board.carry("email");
    const old = { id: "00000000000000e9", name: "mail gateway", came: "2026-12-20T08:00:00Z" };
    board.people.push(old);
    board.before.set(mail.id, [{ person_id: old.id, name: old.name }]);
    await session.open("people", TEAMS.large);
    const row = page.locator("section", { has: page.getByRole("heading", { name: "These wait for your word" }) }).locator("li").filter({ hasText: "Is “mail gateway” the gateway Email?" });
    await row.waitFor();
    // Whoever is given a name is somebody: nobody asks any more, until the name is taken away again.
    const no = row.getByRole("button", { name: "No, name them… mail gateway is not the gateway Email" });
    const saves = dialog(page).getByRole("button", { name: "Save", exact: true });
    const isOnMain = () => page.evaluate(() => document.activeElement?.id === "main");
    await no.click();
    await dialog(page).getByText("With a name from you, “mail gateway” stays a person and is not the gateway Email.").waitFor();
    // Neither no name nor the label they have is an answer.
    assert.ok(await saves.isDisabled());
    await field(page).fill("mail gateway");
    assert.ok(await saves.isDisabled());
    await field(page).fill("Robin Vale");
    await save(page);
    await row.waitFor({ state: "detached" });
    await until(isOnMain, "the focus has a place");
    const robin = team(page).filter({ hasText: "Robin Vale" });
    await robin.getByRole("button", { name: /^Edit…/ }).click();
    await field(page).waitFor();
    assert.equal(await dialog(page).getByText("With a name from you").count(), 0);
    await field(page).fill("");
    await save(page);
    await row.waitFor();
    // The window before a join changes nothing by itself, and its first button is the one that closes it.
    const yes = row.getByRole("button", { name: /^Yes , mail gateway is the gateway Email/ });
    const asked = page.getByRole("dialog", { name: "Is “mail gateway” the gateway Email?" });
    await yes.click();
    await asked.getByRole("button", { name: "Cancel" }).click();
    await asked.waitFor({ state: "detached" });
    assert.ok(board.before.has(mail.id));
    await until(() => yes.evaluate((is) => is === document.activeElement), "the button that was pressed has the focus again");
    await yes.click();
    await asked.getByRole("button", { name: "Yes, it is" }).click();
    await row.waitFor({ state: "detached" });
    await until(async () => (await team(page).filter({ hasText: /^.{0,3}mail gateway/ }).count()) === 0, "one row fewer");
    await until(isOnMain, "the focus has a place");
    assert.equal(mail.name, "Email");
    assert.deepEqual(mail.former_ids, [old.id]);
  });

  inEachZone(each, "an owner who had named a gateway reads how it gets that name, also where it is the gateway's own word", async (session, page) => {
    const at = "2026-12-31T12:00:00Z";
    const day = new Date(at).toLocaleDateString("en-US", { dateStyle: "long" });
    const waits = page.locator("section", { has: page.getByRole("heading", { name: "These wait for your word" }) });
    for (const name of ["Harbour mail", "Email"]) {
      const board = session.board(TEAMS.large);
      const mail = board.people.find(({ gateway }) => gateway?.kind === "email") ?? board.carry("email");
      const noor = board.people.find(({ name }) => name === "Noor Haddad")!;
      const old = { id: name === "Email" ? "00000000000000ea" : "00000000000000e9", name, came: "2026-12-20T08:00:00Z", named: { label: "mail gateway", by: noor.name, by_id: noor.id, at: "2026-12-22T08:00:00Z" } };
      board.people.push(old);
      board.apart.set(mail.id, { people: [{ person_id: old.id, name, named: true }], at });
      board.before.set(mail.id, [{ person_id: old.id, name: "mail gateway" }]);
      await session.open("people", TEAMS.large);
      const told = page.getByText(`Until ${day}, the board had`);
      const isTold = (text: string) => until(async () => (await told.innerText()) === text, text);
      await isTold(name === "Email"
        ? `Until ${day}, the board had somebody called Email and the gateway Email as one person. Each is on its own again. Is that somebody the gateway? Then press “Edit…” beside the Email that has “mail gateway” below it, and empty its name. A question comes at the top of this page: answer “Yes” to it.`
        : `Until ${day}, the board had Harbour mail and the gateway Email as one person. Each is on its own again. Is Harbour mail the gateway? Then press “Edit…” beside it and empty its name. A question comes at the top of this page: answer “Yes” to it. After that you can give Email the name Harbour mail.`);
      // A gateway is not counted with the people: no number stands behind either.
      assert.equal(await team(page).getByText(/Email \(\d\)/).count(), 0);
      const row = team(page).filter({ hasText: "mail gateway, named by Noor Haddad" });
      const its = team(page).filter({ hasText: "carries email" });
      const reads = (one: Locator, name: string) => until(async () => (await one.locator(":scope > span:not(.face)").first().innerText()).split("\n")[0] === name, `it reads ${name}`);
      await reads(row, name);
      await reads(its, "Email");
      // The way as it is told.
      await row.getByRole("button", { name: /^Edit…/ }).click();
      await field(page).fill("");
      await save(page);
      await isTold(`Until ${day}, the board had mail gateway and the gateway Email as one person. Each is on its own again.`);
      await waits.getByRole("button", { name: /^Yes , mail gateway/ }).click();
      await dialog(page).getByRole("button", { name: "Yes, it is" }).click();
      await told.waitFor({ state: "detached" });
      if (name === "Email") continue;
      await its.getByRole("button", { name: /^Edit…/ }).click();
      await field(page).fill(name);
      await save(page);
      await reads(its, name);
      await its.getByRole("button", { name: /^Edit…/ }).click();
      await field(page).fill("");
      await save(page);
      await reads(its, "Email");
    }
  });

  each("where a gateway's past alone waits for an owner's word, no name is said to be unconfirmed", async (session, page) => {
    const board = session.board(TEAMS.large);
    const mail = board.carry("email");
    const heading = page.getByRole("heading", { name: "These wait for your word" });
    const says = page.getByText("names on the board can read “name not confirmed”");
    await session.open("people", TEAMS.large);
    await says.waitFor();
    await page.getByRole("button", { name: /^Yes , it is sam@example.com/ }).click();
    await page.getByRole("button", { name: /^No, somebody new/ }).click();
    await heading.waitFor({ state: "detached" });
    const old = { id: "00000000000000e9", name: "mail gateway", came: "2026-12-20T08:00:00Z" };
    board.people.push(old);
    board.before.set(mail.id, [{ person_id: old.id, name: old.name }]);
    await session.open("people", TEAMS.large);
    await heading.waitFor();
    await page.getByText("Is “mail gateway” the gateway Email?").waitFor();
    assert.equal(await says.count(), 0);
  });

  each("the last character of a description can be an emoji, and one that is pasted is not cut in two", async (session, page) => {
    await session.open("people", TEAMS.large);
    await team(page).filter({ hasText: "(you)" }).getByRole("button", { name: /^Edit…/ }).click();
    await line(page).fill("a".repeat(79));
    await line(page).press("End");
    await line(page).pressSequentially("🚢b");
    assert.equal(await line(page).inputValue(), `${"a".repeat(79)}🚢`);
    await line(page).fill(`${"a".repeat(78)}🚢🚢🚢`);
    assert.equal(await line(page).inputValue(), `${"a".repeat(78)}🚢🚢`);
  });

  each("a gateway is offered nowhere that a person is chosen, and is not counted with the people", async (session, page) => {
    const board = session.board(TEAMS.large);
    board.carry("email");
    board.carry("slack");
    const offered = async (what: string) => {
      const options = dialog(page).getByRole("option");
      await options.first().waitFor();
      const all = await options.allInnerTexts();
      assert.ok(all.some((one) => one.includes("sam")) && !all.some((one) => /^(Email|Slack)/.test(one)), `${what}: ${all.join(" | ")}`);
      await page.keyboard.press("Escape");
      await dialog(page).waitFor({ state: "detached" });
    };
    await session.open("people", TEAMS.large);
    await team(page).getByRole("button", { name: /^The same as/ }).first().click();
    await offered("the same as");
    await page.getByRole("button", { name: "Add an owner…" }).click();
    await offered("an owner");
    const one = session.some(({ stands, kind }) => stands === "lists" && !kind, TEAMS.large);
    await session.open(`board/${one.id}`, TEAMS.large);
    await panel(page).getByRole("heading", { name: one.title }).waitFor();
    await page.keyboard.press("a");
    await offered("whose work it is");
    // Whoever is there with gateways alone is told that they are the only one.
    board.people.splice(1, board.people.length - 3);
    await session.open("people", TEAMS.large);
    await page.getByRole("heading", { name: "You are the only one here so far. Who is next?" }).waitFor();
  });

  each("whoever does not own the team reads what a gateway is, and cannot change it", async (session, page) => {
    session.board().carry("msteams");
    await session.open("people", TEAMS.ours);
    const its = team(page).filter({ hasText: "Microsoft Teams" });
    await its.getByText("A gateway, not a person: carries Teams messages between people and sessions", { exact: true }).waitFor();
    assert.equal(await its.locator("button").count(), 0);
  });

  withEachLetters(each, "the longest description and the gateways fit at every width, and on a phone a gateway's button stands beside its words", async (session, page) => {
    const board = session.board(TEAMS.large);
    for (const kind of ["email", "slack", "msteams"] as const) board.carry(kind);
    const sam = board.people.find(({ name }) => name === "sam@example.com")!;
    board.call(sam, "Alexandrina Featherstonehaugh-Montgomery", board.people[0]!.id);
    sam.says = "Answers for the timetables of all nine lines in winter and what the harbours ask";
    for (const width of [1280, 900, 761, 390, 320]) {
      await page.setViewportSize({ width, height: 900 });
      await session.open("people", TEAMS.large);
      await team(page).getByText(sam.says).waitFor();
      assert.equal(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth), 0, `at ${width}`);
      const gate = team(page).filter({ hasText: "carries email" });
      const [words, button] = [(await gate.locator(":scope > .face + span").boundingBox())!, (await gate.getByRole("button").boundingBox())!];
      assert.ok(button.x >= words.x + words.width - 1 && button.y < words.y + words.height, `beside the words at ${width}`);
      await gate.getByRole("button").click();
      await line(page).fill(sam.says);
      const over = await dialog(page).evaluate((one) => [one, ...one.querySelectorAll<HTMLElement>("*")].filter((each) => { const { left, right } = each.getBoundingClientRect(); return right > innerWidth + 0.5 || left < -0.5; }).length);
      assert.equal(over, 0, `the window at ${width}`);
      assert.ok(await line(page).evaluate((box) => box.scrollHeight <= box.clientHeight + 1), `the whole text is seen at ${width}`);
    }
  });

  each("a decision says whose word it is with the label, and what is said in passing the name alone", async (session, page) => {
    const board = session.board();
    const [you, sam] = board.people;
    const label = sam!.name;
    const item = board.held.get(session.some(({ stands, kind }) => stands === "lists" && !kind).id)!.whole;
    item.assignee_id = sam!.id;
    item.assignee = sam!.name;
    item.comments = [
      { at: "2026-11-02T08:00:00Z", by: you!.name, by_id: you!.id, text: "", version: "a1", decision: { version: "a1", kind: "decision", question: "Which licence?", answer: "MIT", given_by: sam!.name, given_by_id: sam!.id, reads: "stands", how: "apart" } as never },
      { at: "2026-11-03T08:00:00Z", by: sam!.name, by_id: sam!.id, text: "Thank you", version: "a2" },
    ];
    board.call(sam!, "Samira", sam!.id);
    await session.open(`board/${item.id}`);
    await panel(page).locator(".story .comment").first().waitFor();
    await panel(page).getByText(`Samira (${label})`).first().waitFor();
    const said = panel(page).locator(".story .comment", { hasText: "Thank you" });
    await said.getByText("Samira", { exact: true }).waitFor();
    assert.equal(await said.getByText(label).count(), 0);
  });

  each("a project's page that is open says the new name in its marks and decisions, with the label", async (session, page) => {
    const board = session.board();
    withProjects(board);
    const [, dana] = board.people;
    const label = dana!.name;
    const { requirements } = (board.projects as unknown as { all: Map<string, { requirements: { id: string; marks: { by: string; by_id?: string }[]; mark?: object; decisions?: unknown[] }[] }> }).all.get(LANTERN)!;
    const one = requirements[0]!;
    for (const mark of one.marks) (mark.by = label), (mark.by_id = dana!.id);
    one.decisions = [{ in: `requirements/${one.id}`, version: "a1b2c3d4", kind: "decision", question: "Where do notes live?", answer: "On every machine", given_by: label, given_by_id: dana!.id, reads: "stands", how: "apart", at: "2026-11-02T08:00:00Z" }];
    await session.open(`projects/${LANTERN}`);
    const first = page.locator("#main li", { hasText: "Where do notes live?" }).last();
    await first.getByText(/Decided by dana on/).waitFor();
    await page.getByText(/said by dana$/).first().waitFor();
    board.call(dana!, "Dana Field", dana!.id);
    await page.getByText(`Decided by Dana Field (${label}) on`).waitFor();
    await page.getByText(`said by Dana Field (${label})`).first().waitFor();
  });

  withEachLetters(each, "a team with a long name fits in the menu and in the dialog of the narrowest phone", async (session, page) => {
    session.board().name = "The harbour office of the northern and the western islands, second floor";
    await page.setViewportSize({ width: 320, height: 640 });
    await session.open("board");
    await page.getByRole("button", { name: /Where to go|side bar/ }).first().click();
    await page.locator(".side .account").click();
    const fits = async (what: string) => {
      const over = await dialog(page).evaluate((one) => [one, ...one.querySelectorAll<HTMLElement>("*")].filter((each) => { const { left, right } = each.getBoundingClientRect(); return right > innerWidth + 0.5 || left < -0.5; }).map((each) => each.outerHTML.slice(0, 80)));
      assert.deepEqual(over, [], what);
    };
    await dialog(page).getByRole("button", { name: /^Your name in/ }).waitFor();
    await page.waitForTimeout(400);
    await fits("the menu");
    await dialog(page).getByRole("button", { name: /^Your name in/ }).click();
    await field(page).fill("Robin");
    await page.waitForTimeout(400);
    await fits("the dialog");
  }, PHONE);

  withEachLetters(each, "on a phone the three buttons of somebody's line stay inside it", async (session, page) => {
    for (const width of [390, 320]) {
      await page.setViewportSize({ width, height: 844 });
      await session.open("people", TEAMS.large);
      await team(page).getByRole("button", { name: /^The same as/ }).first().waitFor();
      const wide = await page.evaluate(() => [document.documentElement.scrollWidth, innerWidth]);
      assert.ok(wide[0]! <= wide[1]!, `${wide.join(" of ")} at ${width}`);
      const out = await team(page).locator("button").evaluateAll((all) => all.filter((one) => one.getBoundingClientRect().right > innerWidth).length);
      assert.equal(out, 0);
      const rows = await team(page).evaluateAll((all) => all.map((line) => new Set([...line.querySelectorAll("button")].map((one) => Math.round(one.getBoundingClientRect().top))).size));
      assert.ok(rows.every((lines) => lines === 1), `the buttons of each stand on one line: ${rows.join()} at ${width}`);
    }
  }, PHONE);

  each("the people stand in the order of the names they are shown by, and whoever was removed is last", async (session, page) => {
    const board = session.board(TEAMS.large);
    const names = () => team(page).evaluateAll((all) => all.map((line) => line.querySelector(":scope > .face + span")!.firstChild!.textContent));
    await session.open("people", TEAMS.large);
    await until(async () => (await names()).join() === "dana@example.com,Kim Ortiz,lee@example.com,Noor Haddad,pat,sam@example.com", "in the order of their names");
    // A name that somebody is given moves them, and the one who is removed goes to the end.
    board.rename(board.people.find(({ name }) => name === "pat")!, "Ada Pat");
    board.wake();
    await until(async () => (await names())[0] === "Ada Pat", "by the name that is shown");
    await page.getByRole("button", { name: "Remove Ada Pat" }).click();
    await dialog(page).getByRole("button", { name: "Remove Ada Pat" }).click();
    await until(async () => (await names()).at(-1) === "Ada Pat", "the last");
  });

  withEachLetters(each, "where the list is narrow all the buttons of a row stand on one line, and none is alone below", async (session, page) => {
    for (const width of [768, 820, 900, 1000, 1280]) {
      await page.setViewportSize({ width, height: 900 });
      await session.open("people", TEAMS.large);
      await team(page).getByRole("button", { name: /^The same as/ }).first().waitFor();
      // The rows of what waits for the owner, too.
      const rows = await page.locator(".settings > li").evaluateAll((all) => all.map((line) => new Set([...line.querySelectorAll(":scope > button")].map((one) => Math.round(one.getBoundingClientRect().top))).size));
      assert.ok(rows.length > 6 && rows.every((lines) => lines <= 1), `${rows.join()} at ${width}`);
      assert.equal(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth), 0);
    }
  });

  withEachLetters(each, "each button of the owner's list has its own place in every row, and one that stands alone is at the edge", async (session, page) => {
    const board = session.board(TEAMS.large);
    const sam = board.people.find(({ name }) => name === "sam@example.com")!;
    // One row with sessions, and the owner's own: the count beside the name moves no button.
    const pat = board.people.find(({ name }) => name === "pat")!;
    const doing = session.some(({ list, stands, kind }) => list === "doing" && stands === "lists" && !kind, TEAMS.large);
    board.say(...[pat, board.people[0]!].map((one) => ({ by: one.name, by_id: one.id, text: `${doing.number}: built.`, at: new Date().toISOString() })));
    const places = () => team(page).locator(":scope > button").evaluateAll((all) => all.map((one) => ({ word: one.firstChild!.textContent!, left: one.getBoundingClientRect().left, right: one.getBoundingClientRect().right })));
    const edge = () => team(page).first().evaluate((line) => line.getBoundingClientRect().right);
    await page.setViewportSize({ width: 1280, height: 900 });
    await session.open("people", TEAMS.large);
    // Nobody is removed yet, and somebody who was has one button of the three.
    await page.getByRole("button", { name: `Remove ${sam.name}` }).click();
    await dialog(page).getByRole("button", { name: `Remove ${sam.name}` }).click();
    await team(page).filter({ hasText: "was removed" }).waitFor();
    for (const width of [1280, 900, 390]) {
      await page.setViewportSize({ width, height: 900 });
      await session.open("people", TEAMS.large);
      await page.getByRole("button", { name: "1 session of pat" }).waitFor();
      const all = await places();
      const of = (word: string) => all.filter((one) => one.word === word);
      assert.deepEqual([of("Edit…").length, of("The same as…").length, of("Remove").length], [5, 5, 4]);
      const starts = ["Edit…", "The same as…", "Remove"].map((word) => of(word).map(({ left }) => left));
      const apart = (lefts: number[]) => Math.max(...lefts) - Math.min(...lefts);
      // Where the buttons have a line of their own they begin at the left, and a row without the first has the second there.
      if (width === 1280) assert.ok(starts.every((lefts) => apart(lefts) < 1), `${starts.map((lefts) => lefts.map(Math.round).join()).join(" | ")} at ${width}`);
      else {
        assert.ok(apart(starts[0]!) < 1, `${starts[0]!.join()} at ${width}`);
        const alone = team(page).filter({ hasText: sam.name }).locator(":scope > button");
        assert.ok(Math.abs((await alone.boundingBox())!.x - starts[0]![0]!) < 1, `the only button of a row at ${width}`);
      }
    }
    // Whoever does not own the team has one button, and so has an owner who is alone in it: at the edge, as before.
    await page.setViewportSize({ width: 1280, height: 900 });
    for (const [slug, name] of [[TEAMS.ours, "a member"], [TEAMS.large, "an owner alone"]] as const) {
      if (slug === TEAMS.large) board.people.splice(1);
      await session.open("people", slug);
      await team(page).getByRole("button", { name: /^Edit…/ }).waitFor();
      const all = await places();
      assert.equal(all.length, 1, name);
      assert.ok(Math.abs(all[0]!.right - await edge()) < 4, `${name}: ${all[0]!.right} of ${await edge()}`);
    }
  });

  withEachLetters(each, "in a narrow list a person's sessions stand between the name and the buttons, as the keys reach them", async (session, page) => {
    const pat = session.board(TEAMS.large).people.find(({ name }) => name === "pat")!;
    const doing = session.some(({ list, stands, kind }) => list === "doing" && stands === "lists" && !kind, TEAMS.large);
    session.board(TEAMS.large).say({ by: "pat", by_id: pat.id, text: `${doing.number}: built.`, at: new Date().toISOString() });
    for (const width of [390, 768]) {
      await page.setViewportSize({ width, height: 900 });
      await session.open("people", TEAMS.large);
      await page.getByRole("button", { name: "1 session of pat" }).click();
      const line = team(page).filter({ has: page.locator(".its-sessions") });
      const tops = await line.locator(":scope > .face + span, :scope > .folds-it button, .its-sessions a, :scope > button").evaluateAll((all) => all.map((one) => one.getBoundingClientRect()).map(({ top, bottom }) => (top + bottom) / 2));
      assert.equal(tops.length, 6);
      const [name, count, link, ...buttons] = tops as [number, number, number, ...number[]];
      assert.ok(count >= name - 1 && link > count && buttons.every((button) => button > link), `${tops.map(Math.round).join()} at ${width}`);
    }
  });
}
