// The way in for a space from Jira (work item 834): who is offered it, what the page asks for, that it says no reason why no code is there, and the space
// once it has the code.

import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Page } from "playwright-core";
import { isKey, noCodeYet } from "../src/core/from-jira.ts";
import { troubleSaid } from "../src/core/from-trello.ts";
import { TEAMS, THERE } from "../standin/server.ts";
import { BROWSERS, dialog, KINDS, Session, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";

test("that there is no code yet is said without a reason, and after some minutes with what it can be", () => {
  assert.deepEqual(noCodeYet("FERRY", 4, 0), ["No code in FERRY yet, seen 4 seconds ago.", "The space shows up here by itself, mostly within a minute. The code is good for one hour."]);
  assert.equal(noCodeYet("FERRY", undefined, 0)[0], "No code in FERRY yet.");
  const [is, then] = noCodeYet("FERRY", 4, 6.5 * 60_000);
  assert.equal(is, "No code in FERRY for 6 minutes now, seen 4 seconds ago.");
  assert.match(then, /^We see only that, and not why\. .+ This page goes on looking\.$/);
  assert.deepEqual(troubleSaid("down", 42, "Jira"), ["Jira does not answer at the moment. It last did 42 seconds ago.", "This page goes on looking."]);
  assert.equal(troubleSaid("refused", 4, "Jira")[0], "Jira does not let Brigade in at the moment.");
  assert.deepEqual(troubleSaid("busy", 4, "Jira"), ["Jira asks Brigade to wait a moment.", "This page goes on looking."]);
});

test("a key is told by its form, as the server does it", () => {
  for (const typed of ["FERRY", " ferry ", "FERRY-41", "Q4_TEAM"]) assert.ok(isKey(typed), typed);
  for (const typed of ["", "F", "Ferry app", "4Q", "_Q", "-41", "FÄHRE", "FERRY/QUAY"]) assert.ok(!isKey(typed), typed);
});

for (const name of BROWSERS) describe(`the way in for a space of Jira, in ${name}`, () => {
  let browser: Browser;
  before(async () => (browser = await KINDS[name].launch()));
  after(() => browser.close());

  async function owned() {
    const on = await Session.start({ browser });
    on.server.switches.trials.set(`${TEAMS.ours} jira`, "everybody");
    Object.assign(on.server.switches, { jira: {}, owns: true });
    return on;
  }
  const bring = (page: Page) => page.getByRole("button", { name: "Bring it from Jira" }).click();
  const FERRY = { id: "10041", key: "FERRY", name: "Ferry app" };

  test("an owner whose board is empty says which space it is, and finds it once it has the code", async () => {
    const on = await owned();
    try {
      on.board().held.clear();
      const { switches } = on.server;
      const page = await on.open("home");
      await page.getByText("Is the work in Jira already?").waitFor();
      await bring(page);
      await dialog(page).getByText("This server works with the Jira at strait-ferries.example.").waitFor();
      for (const given of ["brigade-4k2m9x7qpd@serviceaccount.example", "ferry-7Q2K"]) await dialog(page).locator("code", { hasText: given }).waitFor();
      assert.equal(await dialog(page).locator(".looks-for").count(), 0, "nothing is looked for yet");
      const key = dialog(page).getByLabel("Say which space it is.");
      // Many type the name.
      const none = dialog(page).getByText("That cannot be a key. In FERRY-41, the key is FERRY.");
      await key.fill("Ferry app");
      assert.equal(await none.count(), 0, "somebody is typing");
      await none.waitFor();
      await key.fill("ferry");
      await none.waitFor({ state: "detached" });
      await dialog(page).getByText("No code in FERRY yet, seen 4 seconds ago.").waitFor();
      await key.fill("F");
      await key.blur();
      assert.equal(await none.count(), 1, "whoever leaves the field is told at once");
      await key.fill("");
      await none.waitFor({ state: "detached" });
      await key.fill("FERRY-41");
      await dialog(page).getByText("No code in FERRY yet, seen 4 seconds ago.").waitFor();
      // Whoever closes it and comes back finds it as it was.
      await dialog(page).getByRole("button", { name: "Close" }).click();
      await bring(page);
      await until(async () => (await key.inputValue()) === "FERRY", "the key is there again");
      switches.jira!.for_seconds = 360;
      await dialog(page).getByText("No code in FERRY for 6 minutes now").waitFor();
      switches.jira!.trouble = "refused";
      await dialog(page).getByText("Jira does not let Brigade in at the moment.").waitFor();
      // The server was started again: the code that stands in Jira is nobody's any more.
      switches.jira = { key: "FERRY", code: "ferry-5T8N" };
      await dialog(page).locator(".its-change", { hasText: "If the one from before is in the description, put this one in its place." }).waitFor();
      await dialog(page).getByRole("status").filter({ hasText: "The code has changed. It is ferry-5T8N now." }).waitFor({ state: "attached" });

      switches.jira = { key: "FERRY", space: FERRY };
      await dialog(page).getByText("Ferry app, FERRY").waitFor();
      await dialog(page).getByText("We see your code in its description, and you can take it out now.").waitFor();
      assert.equal(await dialog(page).locator("code").count(), 0);
      assert.equal(await dialog(page).getByText("everybody can change every space").count(), 0);
      switches.jira.is_everybodys = true;
      await dialog(page).getByText("Bring it only if it is yours to share with harbour.").waitFor();
      await dialog(page).getByRole("button", { name: "It is another space" }).click();
      await dialog(page).locator("code", { hasText: "ferry-4M7X" }).waitFor();
      assert.equal(await key.inputValue(), "");
      assert.equal(await dialog(page).locator(".its-change").count(), 0);

      switches.trials.delete(`${TEAMS.ours} jira`);
      await dialog(page).waitFor({ state: "detached" });
      await page.getByText("Is the work in Jira already?").waitFor({ state: "detached" });
    } finally {
      await on.end();
    }
  });

  test("the question names the tools that the server works with, and nobody but an owner is asked", async () => {
    const on = await owned();
    try {
      const { switches } = on.server;
      const page = await on.open("lists");
      await page.getByRole("heading", { name: "Is some of the work in Jira?" }).waitFor();
      assert.equal(await page.getByRole("button", { name: "Bring it from Trello" }).count(), 0);
      switches.look = "empty";
      switches.trials.set(`${TEAMS.ours} trello`, "everybody");
      await page.reload();
      await page.getByRole("heading", { name: "Is some of the work in Trello or Jira?" }).waitFor();
      await page.getByRole("button", { name: "Bring it from Trello" }).waitFor();
      await bring(page);
      await dialog(page).getByRole("heading", { name: "Bring a Jira space here" }).waitFor();
      await dialog(page).getByRole("button", { name: "Close" }).click();

      // The team follows a board of Trello's now, and that is its one tool.
      const why = page.getByText("Jira cannot come here as well. A team can follow only one tool, and yours follows Trello.");
      assert.equal(await why.count(), 0);
      await on.open(`trello?board=${THERE.id}`);
      await page.locator(".look").getByRole("button", { name: "Bring it here" }).click();
      await page.locator(".look").waitFor({ state: "detached" });
      await on.open("lists");
      await why.waitFor();
      await page.getByRole("heading", { name: "Is some of the work on Trello?" }).waitFor();
      assert.equal(await page.getByRole("button", { name: "Bring it from Jira" }).count(), 0);
      switches.owns = false;
      await page.reload();
      await page.getByRole("heading", { level: 1 }).first().waitFor({ state: "attached" });
      assert.equal(await page.getByRole("button", { name: "Bring it from Trello" }).count(), 0);
      assert.equal(await why.count(), 0);
    } finally {
      await on.end();
    }
  });

  withEachLetters(test, "it fits every width, whatever is in it", async () => {
    const on = await owned();
    try {
      on.board().held.clear();
      const long = "Ferry".repeat(22);
      const page = await on.open("home");
      for (const width of [1280, 390, 320]) {
        await page.setViewportSize({ width, height: 800 });
        for (const is of [{ key: long.toUpperCase(), account: { name: long, address: `${long}@serviceaccount.example` }, site: `${long}.example` }, { space: { ...FERRY, name: long, key: long.toUpperCase() }, is_everybodys: true as const }]) {
          on.server.switches.jira = is;
          await bring(page);
          await dialog(page).getByText(is.space ? "No work item in it has been read yet." : "No code in").waitFor();
          const right = await dialog(page).evaluate((all) => Math.max(...[...all.querySelectorAll("*:not(.said, .said *)")].map((one) => one.getBoundingClientRect().right)) - all.getBoundingClientRect().right);
          assert.ok(right <= 0.5, `at ${width}: ${right}`);
          await dialog(page).getByRole("button", { name: "Close" }).click();
        }
      }
    } finally {
      await on.end();
    }
  });
});
