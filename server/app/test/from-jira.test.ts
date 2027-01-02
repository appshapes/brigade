// The way in for a space from Jira (work item 834): who is offered it, what the page asks for, that it says no reason why no code is there, and the space
// once it has the code.

import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Locator, Page } from "playwright-core";
import { isKey, noCodeYet } from "../src/core/from-jira.ts";
import { troubleSaid } from "../src/core/from-trello.ts";
import type { BringAsk, LookAnswer, LookAnswers } from "../src/shapes.ts";
import { TEAMS, THERE } from "../standin/server.ts";
import { BROWSERS, dialog, KINDS, Session, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";

test("that there is no code yet is said without a reason, and after some minutes with what it can be", () => {
  assert.deepEqual(noCodeYet("FERRY", 4, 0), ["No code in FERRY yet, seen 4 seconds ago.", "The space shows up here by itself, mostly within a minute. The code is good for one hour."]);
  assert.equal(noCodeYet("FERRY", undefined, 0)[0], "No code in FERRY yet.");
  // Nobody typed a key for one that comes back.
  assert.match(noCodeYet("Ferry app", 4, 6.5 * 60_000, true)[1], /^We see only that, and not why\. Is Brigade in the space, and is the change saved in Jira\? /);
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
      assert.ok(await key.evaluate((field) => field === document.activeElement), "the first thing to do has the cursor");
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
      // What is seen of FERRY may be from before: this one has been asked for when its answer is there.
      const answered = page.waitForResponse((answer) => answer.url().endsWith("/app/api/from-jira") && answer.request().postDataJSON().key === "FERRY-41");
      await key.fill("FERRY-41");
      await (await answered).finished();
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
      await dialog(page).locator(".its-change", { hasText: "If the one from before is in Jira already, put this one in its place." }).waitFor();
      await dialog(page).getByRole("status").filter({ hasText: "The code has changed. It is ferry-5T8N now." }).waitFor({ state: "attached" });

      switches.jira = { key: "FERRY", space: FERRY };
      await dialog(page).getByText("Ferry app, FERRY").waitFor();
      await dialog(page).getByText("We saw your code in its description, and you can take it out now.").waitFor();
      assert.equal(await dialog(page).locator("code").count(), 0);
      assert.equal(await dialog(page).getByText("the rights of an admin").count(), 0);
      switches.jira.space = { ...FERRY, in_name: true };
      await dialog(page).getByText("We saw your code in its name, and you can take it out now. Nothing comes here before you bring it.").waitFor();
      switches.jira.administers = true;
      const warns = dialog(page).getByRole("paragraph").filter({ hasText: "the rights of an admin" });
      await warns.waitFor();
      assert.deepEqual(await textOf(warns), ["Brigade has the rights of an admin in this space, and on Jira’s Free plan everybody has them. On that plan the code shows only that somebody who uses this Jira put it there, and not that they look after the space. Bring it only if it is yours to share with harbour."]);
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

  /** The look at a space that has the code. */
  async function looked(space: "versions" | "epics", is: { administers?: true } = {}) {
    const on = await owned();
    Object.assign(on.server.switches, { jira: { key: "FERRY", space: FERRY, ...is }, spaceLook: space });
    const page = await on.open(`jira?board=${FERRY.id}`);
    return { on, page, its: page.locator(".look"), asks: on.server.switches.spaceAsks };
  }
  const textOf = async (of: Locator) => (await of.allInnerTexts()).map((text) => text.replace(/\s+/g, " ").trim());

  test("whoever found their space sees how it would look here, and says who is who and what ends its work", async () => {
    const on = await owned();
    try {
      const { switches } = on.server;
      Object.assign(switches, { jira: { key: "FERRY", space: FERRY }, spaceLook: "versions", reading: 1 });
      on.board().people.find(({ name }) => name.startsWith("dana"))!.name = "Dana Whitfield";
      const page = await on.open("lists");
      await bring(page);
      await dialog(page).getByRole("button", { name: "See how it looks here: Ferry app" }).click();
      await page.waitForURL(/\/jira\?board=10041$/);
      assert.equal(await page.title(), "Jira · harbour");
      const its = page.locator(".look");
      await its.getByRole("heading", { name: "Bring Quay app here?" }).waitFor();
      await page.getByText("7 work items and 10 versions. None of them is here yet.").waitFor();
      await its.getByText("Only this space of strait-ferries.example comes here. It follows Jira after that: what changes there changes here. Nothing goes back to Jira unless you allow it later.").waitFor();
      await its.getByText("You can change this later on the page Jira.").waitFor();
      const different = await textOf(its.locator("section", { has: page.getByRole("heading", { name: "What is different here" }) }).getByRole("listitem"));
      assert.ok(different.includes("What is finished stands in Shipped until its version is out, and for 14 days where there is no version to wait for. Then it ends here. What is dropped here ends at once. 3 work items would have ended here by now, and stay in Jira. Once the space is here, you can bring them too."), different.join("\n"));
      assert.ok(different.includes("2 labels too many. QUAY-6 has more than a work item can. They stay in Jira."), different.join("\n"));
      assert.equal(different.at(-1), "Brigade may only read there. That is enough for all of this.");
      assert.doesNotMatch((await its.innerText()).replaceAll("Somebody on Jira", ""), /Trello|\bcards?\b|on Jira/i);

      // Another word on what ends work brings other work, so the space is read anew, and what was said before stays said.
      const { spaceAsks } = switches;
      const ends = its.locator("section", { has: page.getByRole("heading", { name: "What ends in Jira" }) }).getByRole("listitem");
      // By their names: the text of parts that stand apart comes with blanks between them in one browser and without in another.
      await ends.first().getByRole("button", { name: "What Shipped is here: is done here", exact: true }).waitFor();
      await ends.last().getByRole("button", { name: "What Not going to happen is here: is dropped here", exact: true }).waitFor();
      assert.equal(await ends.count(), 2);
      await its.getByRole("button", { name: /^Who Mira Lund \(Jira 1\) is/ }).click();
      await dialog(page).getByRole("option", { name: "Dana Whitfield" }).click();
      await its.getByRole("button", { name: "Who Mira Lund (Jira 1) is: is Dana Whitfield" }).waitFor();
      assert.deepEqual(Object.keys(spaceAsks.at(-1)!).sort(), ["answers", "readings", "team_ref", "tool"]);
      switches.reading = 1;
      let go = () => {};
      const held = new Promise<void>((then) => (go = then));
      await page.route(/\/look$/, (route) => held.then(() => route.continue()));
      await ends.last().getByRole("button").click();
      await dialog(page).getByRole("option", { name: "Dropped here is off the lists at once now", exact: true }).waitFor();
      assert.equal(await dialog(page).getByRole("option").count(), 2);
      await dialog(page).getByRole("option", { name: "Done here stands in Shipped first", exact: true }).click();
      await its.getByText("Reading the space in Jira again. What comes here can change.").waitFor();
      go();
      await ends.last().getByText("is done here").waitFor();
      const { boards, dropped, answers } = spaceAsks.at(-1) as { boards?: string[]; dropped?: string[]; answers?: LookAnswers };
      assert.deepEqual([boards, dropped, Object.keys(answers!.people!)], [[FERRY.id], [], ["account-mira"]]);
      assert.equal(await its.getByText("Reading the space in Jira again.").count(), 0);
      await ends.first().getByRole("button").click();
      await dialog(page).getByRole("option", { name: "Dropped here" }).click();
      await ends.first().getByText("is dropped here").waitFor();
      assert.deepEqual((spaceAsks.at(-1) as { dropped?: string[] }).dropped, ["10104"]);

      // What comes is what was read, and what ends work is in it.
      await its.getByRole("button", { name: "Bring it here" }).click();
      await page.waitForURL(/\/board$/);
      const { tool, readings, answers: last } = spaceAsks.at(-1) as BringAsk;
      assert.deepEqual([tool, readings, Object.keys(last!)], ["jira", ["reading 2"], ["people", "files"]]);
    } finally {
      await on.end();
    }
  });

  test("two people of one name are told apart by the work they have", async () => {
    const { on, page, its } = await looked("versions");
    try {
      const first = its.getByRole("listitem").filter({ has: page.getByRole("button", { name: /^Who Mira Lund \(Jira 1\) is/ }) });
      const second = its.getByRole("listitem").filter({ has: page.getByRole("button", { name: /^Who Mira Lund \(Jira 2\) is/ }) });
      let hasNone = false;
      await page.route(/\/look$/, async (route) => {
        const response = await route.fetch();
        const said = await response.json() as { result: LookAnswer };
        const { people, there } = said.result.beside;
        if (!hasNone) there!.has[people.find(({ username }) => username === "Jira 1")!.id] = { key: "QUAY-7", cards: 6 };
        await route.fulfill({ response, json: said });
      });
      await page.reload();
      await first.getByText("has QUAY-7 and 5 more", { exact: true }).waitFor();
      await second.getByText("has QUAY-4", { exact: true }).waitFor();
      assert.equal(await its.getByText(/^has /).count(), 2, "only where a name is shared");
      hasNone = true;
      await page.reload();
      await first.getByText("has no work item here", { exact: true }).waitFor();
      // Nobody can say who a program is, or somebody without a name.
      assert.equal(await its.getByText(/Tide bot|Somebody on Jira/).count(), 0);
    } finally {
      await on.end();
    }
  });

  test("where Brigade has the rights of an admin the look says so first, and where Brigade can write it does not say that it only reads", async () => {
    const { on, page, its } = await looked("epics", { administers: true });
    try {
      await page.getByText("7 work items and 2 epics. None of them is here yet.").waitFor();
      const readers = await textOf(its.locator("section", { has: page.getByRole("heading", { name: "Who can read it then" }) }).getByRole("paragraph"));
      assert.match(readers[0]!, /^Brigade has the rights of an admin in this space, and on Jira’s Free plan everybody has them\. So we cannot tell whether you look after this one\. Bring it only if it is yours to share with harbour\.$/);
      assert.match(readers[1]!, /^All \d+ people in harbour and their coding sessions, and a copy lies on their computers\. What is deleted in Jira later stays here\.$/);
      assert.equal(await its.getByText("Brigade may only read there.").count(), 0);
    } finally {
      await on.end();
    }
  });

  test("a space that is not theirs any more is looked for again, and nobody has the page whose team it is not on for", async () => {
    const { on, page, its } = await looked("epics");
    try {
      await its.waitFor();
      const { switches } = on.server;
      switches.jira = { key: "FERRY" };
      await page.reload();
      await page.getByText("The space did not come.").waitFor();
      await page.getByText("Brigade does not see that space any more. Look for it again.").waitFor();
      await page.getByRole("button", { name: "Look for it" }).click();
      await dialog(page).getByRole("heading", { name: "Bring a Jira space here" }).waitFor();
      await dialog(page).getByRole("button", { name: "Close" }).click();
      // With no space to look at, the page says what is here from Jira.
      await on.open("jira");
      await page.getByText("No space from Jira comes here.").waitFor();
      await page.getByRole("button", { name: "Bring it from Jira" }).waitFor();
      switches.jira = { key: "FERRY", space: FERRY };
      await on.open(`jira?board=${FERRY.id}`);
      await its.waitFor();
      switches.trials.delete(`${TEAMS.ours} jira`);
      await its.getByRole("button", { name: /^What Done is here/ }).click();
      await dialog(page).getByRole("option", { name: "Dropped here" }).click();
      await page.getByText("This page is no longer on for you.").waitFor();
      await page.getByText("While it is off, nothing comes from Jira.").waitFor();
      await page.reload();
      await page.waitForURL(/\/board$/);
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
        for (const is of [{ key: long.toUpperCase(), account: { name: long, address: `${long}@serviceaccount.example` }, site: `${long}.example` }, { space: { ...FERRY, name: long, key: long.toUpperCase() }, administers: true as const }]) {
          on.server.switches.jira = is;
          await bring(page);
          await dialog(page).getByText(is.space ? "Nothing comes here before you bring it." : "No code in").waitFor();
          const right = await dialog(page).evaluate((all) => Math.max(...[...all.querySelectorAll("*:not(.said, .said *)")].map((one) => one.getBoundingClientRect().right)) - all.getBoundingClientRect().right);
          assert.ok(right <= 0.5, `at ${width}: ${right}`);
          await dialog(page).getByRole("button", { name: "Close" }).click();
        }
      }
      // An address as long as a real one goes on in the next line after its "@", and a phone's keyboard does not stand over the steps.
      await page.setViewportSize({ width: 390, height: 800 });
      on.server.switches.jira = { account: { name: "Brigade", address: "brigade-4k2m9x7qpd@serviceaccount.ferry.example" } };
      await bring(page);
      await dialog(page).locator("code span", { hasText: "serviceaccount.ferry.example" }).waitFor();
      const parts = await dialog(page).locator("code span").evaluateAll((all) => all.map((one) => [one.textContent, Math.round(one.getBoundingClientRect().height)] as const));
      assert.deepEqual(parts.map(([text]) => text), ["brigade-4k2m9x7qpd@", "serviceaccount.ferry.example", "ferry-7Q2K"]);
      assert.equal(new Set(parts.map(([, height]) => height)).size, 1, `each is on one line: ${parts.join()}`);
      assert.ok(await dialog(page).getByLabel("Say which space it is.").evaluate((field) => field !== document.activeElement));
    } finally {
      await on.end();
    }
  });
});
