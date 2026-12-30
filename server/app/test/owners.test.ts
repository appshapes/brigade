// A team with several owners (work item 773): who they are, who becomes one and stops being one, and who is told of it.

import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Locator, Page } from "playwright-core";
import { heardOfOwners, heardOwner, isOwner, onOwners, readOwners, toldOfOwners } from "../src/core/owners.ts";
import type { OwnerTold } from "../src/shapes.ts";
import type { Board } from "../standin/board.ts";
import { TEAMS } from "../standin/server.ts";
import { atRest, BROWSERS, dayWords, dialog, HANG, KINDS, Session, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";
import { inEachZone } from "./when.ts";

const owners = (page: Page): Locator => page.locator("section", { has: page.getByRole("heading", { name: "Owners", exact: true }) });
const team = (page: Page): Locator => page.locator("section", { has: page.getByRole("heading", { name: "In the team" }) }).locator("ul > li");
/** Answers a question, each of which begins at "No": Enter alone never hands the team over, nor takes it from anybody. */
async function yes(page: Page, name: string): Promise<void> {
  await until(() => page.evaluate(() => document.activeElement?.textContent === "No" && !!document.activeElement.closest("dialog")), "the focus is on No");
  await dialog(page).getByRole("button", { name, exact: true }).click();
}
const waits = (page: Page): Locator => page.getByRole("region", { name: "Waiting on you" });
const at = "2026-12-29T09:00:00Z";
/** The board's people by what they are called there. */
const byName = (board: Board, name: string) => board.people.find((one) => one.name === name)!;

test("a page knows whether whoever looks owns each team, and what they were told and have not opened", () => {
  let times = 0;
  const off = onOwners(() => times++);
  const told: OwnerTold[] = [{ nth: 1, is: true, at, name: "Kim" }];
  readOwners([{ team_ref: "one", owner: true, owners_told: told }, { team_ref: "two", owner: false }]);
  assert.deepEqual([isOwner("one"), isOwner("two"), isOwner("three"), toldOfOwners("one"), toldOfOwners("two")], [true, false, false, told, []]);
  // The same again is the same list, so that nothing is drawn anew for it.
  const had = toldOfOwners("one");
  readOwners([{ team_ref: "one", owner: true, owners_told: structuredClone(told) }]);
  assert.equal(toldOfOwners("one"), had);
  heardOwner("one", false);
  assert.deepEqual([isOwner("one"), toldOfOwners("one")], [false, told]);
  heardOfOwners("one", []);
  assert.deepEqual([isOwner("one"), toldOfOwners("one")], [false, []]);
  assert.equal(times, 4);
  heardOwner("one", false);
  assert.equal(times, 4, "what is so already is no news");
  off();
});

for (const name of BROWSERS) describe(`the owners of a team, in ${name}`, () => {
  let browser: Browser;
  before(async () => void (browser = await KINDS[name].launch()));
  after(() => browser.close());
  const each = (what: string, run: (on: Session, page: Page) => Promise<void>, viewport = { width: 1280, height: 900 }) => test(what, async () => {
    const on = await Session.start({ browser, context: { viewport } });
    try {
      await run(on, on.page);
    } finally {
      await on.end();
    }
  });

  inEachZone(each, "somebody alone makes another an owner, who is known by what they sign in with, and stops being one", async (on, page) => {
    const board = on.board(TEAMS.large);
    await on.open("people", TEAMS.large);
    await owners(page).getByText("You are the only owner. With a second one, what waits for an owner does not have to wait until you are back.").waitFor();
    assert.equal(await owners(page).getByRole("button", { name: /^No longer an owner/ }).count(), 0, "nobody takes it away from the last one");
    await owners(page).getByRole("button", { name: "Add an owner…" }).click();
    const rows = dialog(page).getByRole("option");
    assert.equal(await rows.count(), board.people.length - 1, "whoever owns it already is not in the list");
    await rows.filter({ hasText: "Noor Haddad" }).getByText("somebody@example.com").waitFor();
    await rows.filter({ hasText: "Noor Haddad" }).click();
    const asked = dialog(page);
    await asked.getByRole("heading", { name: "Make Noor Haddad an owner of the team?" }).waitFor();
    assert.equal(
      await asked.locator("p").innerText(),
      "Noor signs in as somebody@example.com, and can then do everything that you can here: say who somebody is, remove people, change the team’s join secret and make other owners. Noor can also take the ownership away from you. Every owner can take it away from Noor again.",
    );
    // Whoever presses Enter without reading it changes nothing.
    await page.keyboard.press("Enter");
    await asked.waitFor({ state: "detached" });
    assert.equal(on.server.asked.get("owner") ?? 0, 0);
    await owners(page).getByRole("button", { name: "Add an owner…" }).click();
    await rows.filter({ hasText: "Noor Haddad" }).click();
    await yes(page, "Yes, an owner");
    await owners(page).getByText("Every owner can do the same here. To remove an owner from the team, take the ownership away first.").waitFor();
    await owners(page).locator("li", { hasText: "Noor Haddad" }).getByText(`since ${dayWords(new Date().toISOString())}, by you`).waitFor();
    await owners(page).locator("li", { hasText: "Kim Ortiz (you)" }).getByText(`made the team on ${dayWords("2026-03-01")}`).waitFor();
    // Everybody reads it in the list, and an owner's row there has one button.
    const row = team(page).filter({ hasText: "Noor Haddad" });
    await row.getByText("owns the team").waitFor();
    assert.deepEqual(await row.getByRole("button").allInnerTexts().then((all) => all.map((one) => one.split("…")[0]!.trim())), ["Name"]);

    await owners(page).getByRole("button", { name: "No longer an owner… You" }).click();
    await dialog(page).getByText("You stay in the team, and all of your work stays as it is. You cannot take this back yourself: only Noor Haddad can make you an owner again.").waitFor();
    await yes(page, "Yes, I stop");
    // What only owners have goes, and whoever pressed it is not nowhere.
    await owners(page).waitFor({ state: "detached" });
    assert.equal(await page.getByRole("heading", { name: "The team’s picture" }).count(), 0);
    await until(() => page.evaluate(() => document.activeElement?.id === "main"), "the focus is on the page");
    await team(page).filter({ hasText: "Noor Haddad" }).getByText("owns the team").waitFor();
  });

  inEachZone(each, "an owner takes it away from another, and goes on at the others", async (on, page) => {
    const board = on.board(TEAMS.large);
    const [dana, noor] = [byName(board, "dana@example.com"), byName(board, "Noor Haddad")];
    for (const { id } of [dana, noor]) on.server.switches.owners.set(`${TEAMS.large} ${id}`, { at, by: { person_id: dana.id, name: dana.name } });
    await on.open("people", TEAMS.large);
    await owners(page).locator("li", { hasText: "Noor Haddad" }).getByText(`since ${dayWords(at)}, by dana`, { exact: true }).waitFor();
    await owners(page).getByRole("button", { name: "No longer an owner… Noor Haddad" }).click();
    await dialog(page).getByRole("heading", { name: "Take the ownership away from Noor Haddad?" }).waitFor();
    await dialog(page).getByText("Noor signs in as somebody@example.com. Noor is not asked first. Noor stays in the team, and all of their work stays as it is. An owner can make Noor an owner again.").waitFor();
    await yes(page, "Yes, take it away");
    await owners(page).locator("li", { hasText: "Noor Haddad" }).waitFor({ state: "detached" });
    await until(() => page.evaluate(() => document.activeElement?.id === "owners"), "the focus is on what is left");
    // Of whoever has no account, the computer says who it is.
    await owners(page).getByRole("button", { name: "Add an owner…" }).click();
    await dialog(page).getByRole("option").filter({ hasText: "sam@example.com" }).click();
    await dialog(page).getByText("sam@example.com’s computer is called sam@example.com. sam@example.com can then do everything that you can here").waitFor();
  });

  each("whoever nobody has confirmed is not offered, and the page says when they are", async (on, page) => {
    const board = on.board(TEAMS.large);
    byName(board, "Noor Haddad").waits = true;
    await on.open("people", TEAMS.large);
    await owners(page).getByText("Somebody who has not signed in yet, or whose name is not confirmed, can become an owner after that.").waitFor();
    await owners(page).getByRole("button", { name: "Add an owner…" }).click();
    assert.equal(await dialog(page).getByRole("option").filter({ hasText: "Noor Haddad" }).count(), 0);
  });

  inEachZone(each, "a computer that owns the team is nobody's until an owner says whose it is, and they are an owner then", async (on, page) => {
    on.server.switches.ownerWaits = { principal_ref: "e2c9a6a4-1f0b-4a53-9f6e-0d3b8c7a5e22", human_label: "pat", since: { at, by: { name: "Dana Whitfield" } } };
    await on.open("people", TEAMS.large);
    const row = owners(page).locator("li", { hasText: "a computer in the team" });
    await row.getByText("(name not confirmed)", { exact: true }).waitFor();
    await row.getByText(`a computer in the team, since ${dayWords(at)}, by Dana Whitfield (name not confirmed)`, { exact: true }).waitFor();
    await row.getByRole("button").click();
    await dialog(page).getByRole("heading", { name: "Take the ownership away from pat?" }).waitFor();
    await dialog(page).getByText("This is a computer, and nobody has said yet whose it is. It stays in the team. It can be an owner again once an owner has said whose it is.").waitFor();
    await yes(page, "No");
    const line = page.locator("li", { hasText: "calls its user pat" });
    await line.getByRole("button", { name: /^Yes/ }).click();
    await dialog(page).getByRole("heading", { name: "Is this computer pat’s?" }).waitFor();
    await dialog(page).getByText("This computer owns the team, so pat is an owner then too.").waitFor();
    await yes(page, "Yes, it is pat’s");
    await row.waitFor({ state: "detached" });
    await owners(page).locator("li", { hasText: "pat" }).waitFor();
  });

  inEachZone(each, "a yes that gives an owner's place is asked about once more", async (on, page) => {
    const board = on.board(TEAMS.large);
    const pat = byName(board, "pat");
    on.server.switches.owners.set(`${TEAMS.large} ${pat.id}`, { at });
    await on.open("people", TEAMS.large);
    await owners(page).locator("li", { hasText: "pat" }).getByText(`since ${dayWords(at)}`, { exact: true }).waitFor();
    await page.locator("li", { hasText: "calls its user pat" }).getByRole("button", { name: /^Yes/ }).click();
    await dialog(page).getByText("pat owns the team, so the sessions on it can then do what an owner can.").waitFor();
    await yes(page, "No");
    assert.equal(on.server.asked.get("confirm-list") ?? 0, 0);
    // The same of two persons who are one.
    await team(page).filter({ hasText: "Noor Haddad" }).getByRole("button", { name: /^The same as/ }).click();
    await dialog(page).getByRole("option").filter({ hasText: "pat" }).first().click();
    assert.match(await dialog(page).locator("p").innerText(), /This cannot be undone\. pat owns the team, so whoever signs in as Noor Haddad is an owner then too\.$/);
    assert.equal(await dialog(page).locator("p b").innerText(), "pat owns the team, so whoever signs in as Noor Haddad is an owner then too.");
    await yes(page, "No");
    await team(page).filter({ hasText: "Noor Haddad" }).getByRole("button", { name: /^The same as/ }).click();
    await dialog(page).getByRole("option").filter({ hasText: "sam@example.com" }).click();
    assert.doesNotMatch(await dialog(page).locator("p").innerText(), /owns the team/);
  });

  each("whoever lost it while the page was open is told so at their next press, and finds what only owners have gone", async (on, page) => {
    const board = on.board(TEAMS.large);
    on.server.switches.owners.set(`${TEAMS.large} ${byName(board, "Noor Haddad").id}`, { at });
    await on.open("people", TEAMS.large);
    await owners(page).getByRole("button", { name: "No longer an owner… Noor Haddad" }).click();
    on.server.switches.ownersPast.add(`${TEAMS.large} ${board.people[0]!.id}`);
    await yes(page, "Yes, take it away");
    await page.getByRole("alert").getByText("Only an owner of the team can do that.").waitFor();
    await owners(page).waitFor({ state: "detached" });
    assert.equal(await page.getByRole("button", { name: /^The same as/ }).count(), 0);
    assert.equal(on.server.switches.owners.size, 1, "nothing was changed");
  });

  each("a switch and the team's picture say the same to whoever lost it meanwhile, over the page", async (on, page) => {
    const board = on.board(TEAMS.large);
    const past = `${TEAMS.large} ${board.people[0]!.id}`;
    on.server.switches.owners.set(`${TEAMS.large} ${byName(board, "Noor Haddad").id}`, { at });
    const isTold = async () => {
      await page.locator(".told").getByText("Only an owner of the team can do that.").waitFor();
      await owners(page).waitFor({ state: "detached" });
      await page.getByRole("heading", { name: "In trial" }).waitFor({ state: "detached" });
    };
    await on.open("people", TEAMS.large);
    const everybody = page.getByRole("group", { name: "Timeline is on for" }).getByRole("button", { name: "Everybody" });
    await everybody.waitFor();
    on.server.switches.ownersPast.add(past);
    await everybody.click();
    await isTold();
    on.server.switches.ownersPast.delete(past);
    await on.open("people", TEAMS.large);
    const picture = await page.evaluate(() => {
      const canvas = Object.assign(document.createElement("canvas"), { width: 200, height: 200 });
      canvas.getContext("2d")!.fillRect(0, 0, 200, 200);
      return canvas.toDataURL("image/png").split(",")[1]!;
    });
    await page.locator('input[type="file"]').setInputFiles({ name: "logo.png", mimeType: "image/png", buffer: Buffer.from(picture, "base64") });
    const uses = page.getByRole("button", { name: "Use this picture" });
    await uses.waitFor();
    on.server.switches.ownersPast.add(past);
    await uses.click();
    await isTold();
    assert.equal(on.server.switches.trials.size + on.server.switches.pictures.size, 0, "nothing was changed");
  });

  withEachLetters(each, "whoever it was taken from is told on Home, whole on a phone, and is led to the people", async (on, page) => {
    const board = on.board(TEAMS.large);
    const [you, dana] = [board.people[0]!, byName(board, "dana@example.com")];
    board.call(dana, "Dana Whitfield-Montgomery", you.id);
    on.server.switches.owners.set(`${TEAMS.large} ${dana.id}`, { at });
    on.server.switches.ownersPast.add(`${TEAMS.large} ${you.id}`);
    on.server.switches.ownersTold.set(TEAMS.large, [{ nth: 1, is: false, at, person_id: you.id, name: you.name, by: { person_id: dana.id, name: "Dana Whitfield-Montgomery" } }]);
    await on.open("home", TEAMS.large);
    const line = waits(page).getByRole("link", { name: /^Dana Whitfield-Montgomery took the ownership away from you/ });
    const title = line.locator(".title");
    assert.deepEqual(await title.evaluate((one) => ({ isWhole: one.scrollWidth <= one.clientWidth, isInTwo: one.clientHeight > 1.5 * Number.parseFloat(getComputedStyle(one).lineHeight) })), { isWhole: true, isInTwo: true });
    await line.click();
    await team(page).filter({ hasText: "Dana Whitfield-Montgomery owns the team" }).waitFor();
    assert.equal(new URL(page.url()).hash, "", "the owners' own part is not there for them");
    assert.equal(await owners(page).count(), 0);
    await until(() => on.server.switches.ownersTold.get(TEAMS.large)!.length === 0, "it is seen");
    await on.open("home", TEAMS.large);
    await page.getByRole("region", { name: "Your work" }).waitFor();
    assert.equal(await line.count(), 0);
  }, { width: 390, height: 844 });

  each("an open page has an owner's part as soon as somebody is one, and what they are asked goes with it", async (on, page) => {
    const board = on.board(TEAMS.large);
    const [you, dana] = [board.people[0]!, byName(board, "dana@example.com")];
    const past = `${TEAMS.large} ${you.id}`;
    on.server.switches.owners.set(`${TEAMS.large} ${dana.id}`, { at });
    on.server.switches.ownersPast.add(past);
    const comesBack = () => page.evaluate(() => void document.dispatchEvent(new Event("visibilitychange")));
    await on.open("people", TEAMS.large);
    await team(page).first().waitFor();
    assert.equal(await owners(page).count(), 0);
    on.server.switches.ownersPast.delete(past);
    await comesBack();
    // The list is an owner's from the first: with whoever looks, and with what others sign in with.
    await owners(page).locator("li", { hasText: "(you)" }).waitFor();
    assert.equal(await owners(page).locator("li").count(), 2);
    await team(page).filter({ hasText: "Noor Haddad" }).getByRole("button", { name: /^Remove/ }).click();
    await dialog(page).waitFor();
    on.server.switches.ownersPast.add(past);
    on.server.switches.ownersTold.set(TEAMS.large, [{ nth: 1, is: false, at, person_id: you.id, name: you.name, by: { person_id: dana.id, name: dana.name } }]);
    await comesBack();
    await dialog(page).waitFor({ state: "detached" });
    await owners(page).waitFor({ state: "detached" });
    await page.getByRole("heading", { name: "These wait for your word" }).waitFor({ state: "detached" });
    await until(() => page.evaluate(() => document.activeElement?.id === "main"), "the focus is on the page");
  });

  each("whoever loses it with Home open is told there", async (on, page) => {
    const board = on.board(TEAMS.large);
    const [you, dana] = [board.people[0]!, byName(board, "dana@example.com")];
    await on.open("home", TEAMS.large);
    await waits(page).getByRole("link", { name: /questions? about who is who/ }).waitFor();
    on.server.switches.owners.set(`${TEAMS.large} ${dana.id}`, { at });
    on.server.switches.ownersPast.add(`${TEAMS.large} ${you.id}`);
    on.server.switches.ownersTold.set(TEAMS.large, [{ nth: 1, is: false, at, person_id: you.id, name: you.name, by: { person_id: dana.id, name: dana.name } }]);
    await page.evaluate(() => void document.dispatchEvent(new Event("visibilitychange")));
    await page.getByRole("button", { name: "Something new for you" }).click();
    await waits(page).getByText("took the ownership away from you").waitFor();
    assert.equal(await waits(page).getByRole("link", { name: /questions? about who is who/ }).count(), 0);
  });

  each("whoever is alone in the team is told how somebody else can be one, and is offered nothing", async (on, page) => {
    on.board(TEAMS.large).people.splice(1);
    await on.open("people", TEAMS.large);
    await owners(page).getByText("You are the only owner. Once somebody else is in the team, you can make them an owner too.").waitFor();
    assert.equal(await owners(page).getByRole("button").count(), 0);
  });

  each("Home tells an owner what others did, until they open it, and it leads to who the owners are", async (on, page) => {
    const board = on.board(TEAMS.large);
    const [you, dana, noor] = [board.people[0]!, byName(board, "dana@example.com"), byName(board, "Noor Haddad")];
    board.call(dana, "Dana Whitfield", you.id);
    const by = { person_id: dana.id, name: "Dana Whitfield" };
    on.server.switches.owners.set(`${TEAMS.large} ${dana.id}`, { at });
    on.server.switches.ownersTold.set(TEAMS.large, [
      { nth: 1, is: true, at, person_id: noor.id, name: "Noor Haddad", by },
      { nth: 2, is: true, at, person_id: you.id, name: you.name, by },
      { nth: 3, is: false, at, person_id: noor.id, name: "Noor Haddad", by },
      { nth: 4, is: false, at, person_id: dana.id, name: "Dana Whitfield", by },
      { nth: 5, is: true, at, waits: true, name: "the build machine" },
      { nth: 6, is: true, at, name: "Noor from the harbour", by },
    ]);
    await on.open("home", TEAMS.large);
    const lines = waits(page).locator('a[href$="/people#owners"]');
    assert.deepEqual(await lines.locator(".title").allInnerTexts(), [
      "Dana Whitfield made Noor from the harbour an owner of the team",
      "Whoever runs the server made the build machine (name not confirmed) an owner of the team",
      "Dana Whitfield is no longer an owner of the team",
      "Dana Whitfield took the ownership away from Noor Haddad",
      "Dana Whitfield made you an owner of the team",
      "Dana Whitfield made Noor Haddad an owner of the team",
    ]);
    // What comes while they look moves nothing: it is announced.
    on.server.switches.ownersTold.get(TEAMS.large)!.push({ nth: 7, is: false, at, person_id: you.id, name: you.name, by });
    await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange")));
    await page.getByRole("button", { name: "Something new for you" }).waitFor();
    assert.equal(await lines.count(), 6);
    await page.getByRole("button", { name: "Something new for you" }).click();
    await lines.first().getByText("Dana Whitfield took the ownership away from you").waitFor();
    await lines.first().getByText("You stay in the team, and your work stays as it is.").waitFor();
    assert.equal(await lines.nth(1).locator(".small").innerText(), "See who the owners are.");
    await lines.first().click();
    await owners(page).waitFor();
    await until(() => page.evaluate(() => document.activeElement?.closest("section")?.querySelector("h2")?.id === "owners" || document.activeElement?.id === "owners"), "it leads to the owners");
    await until(() => on.server.switches.ownersTold.get(TEAMS.large)!.length === 0, "they are seen");
    await page.getByRole("link", { name: "Home" }).first().click();
    await page.getByRole("region", { name: "Your work" }).waitFor();
    assert.equal(await lines.count(), 0);
  });

  each("somebody who became one is told of it on an empty board too", async (on, page) => {
    const board = on.board(TEAMS.large);
    board.order.splice(0);
    board.held.clear();
    on.server.switches.ownersTold.set(TEAMS.large, [{ nth: 1, is: true, at, person_id: board.people[0]!.id, name: board.people[0]!.name }]);
    await on.open("home", TEAMS.large);
    await waits(page).getByText("Whoever runs the server made you an owner of the team").waitFor({ timeout: HANG });
    await page.getByRole("heading", { name: /^Welcome/ }).waitFor();
  });

  for (const width of [1280, 390, 320]) withEachLetters(each, `the owners have their room, at ${width} wide`, async (on, page) => {
    const board = on.board(TEAMS.large);
    for (const who of ["dana@example.com", "Noor Haddad"]) on.server.switches.owners.set(`${TEAMS.large} ${byName(board, who).id}`, { at, by: { person_id: byName(board, "dana@example.com").id, name: "dana@example.com" } });
    on.server.switches.ownerWaits = { principal_ref: "e2c9a6a4-1f0b-4a53-9f6e-0d3b8c7a5e22", human_label: "sam@the-build-machine.example.com", since: { at, by: { name: "dana@example.com" } } };
    await on.open("people", TEAMS.large);
    await owners(page).locator("li").nth(3).waitFor();
    await atRest(page);
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), true);
    const rows = await owners(page).locator("li").evaluateAll((all) => all.map((row) => {
      const [words, button] = [row.querySelector(".face + span")!, row.querySelector("button")!].map((one) => one.getBoundingClientRect());
      const its = row.getBoundingClientRect();
      return { isApart: words!.right <= button!.left + 1 || words!.bottom <= button!.top + 1, isIn: button!.right <= its.right + 1 && words!.right <= its.right + 1 };
    }));
    assert.deepEqual(rows, rows.map(() => ({ isApart: true, isIn: true })));
  }, { width, height: 900 });
});
