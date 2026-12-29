// The owner's switches of the features in trial: who sees them, for whom one is on, and how the lists follow the team.

import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Page } from "playwright-core";
import { readTrials, trialOf } from "../src/core/trials.ts";
import { TEAMS } from "../standin/server.ts";
import { BROWSERS, dialog, KINDS, Session, until } from "./browser.ts";
import { withEachLetters } from "./letters.ts";

const its = (page: Page) => page.locator("section", { has: page.getByRole("heading", { name: "In trial" }) });
const press = (page: Page, name: string) => its(page).getByRole("group", { name: "Timeline is on for" }).getByRole("button", { name });
const isSet = async (page: Page, name: string) => (await press(page, name).getAttribute("aria-pressed")) === "true";

test("a page knows what is on in each team, and nothing of what is off", () => {
  readTrials([{ team_ref: "one", trials: { timeline: "some" } }, { team_ref: "two" }]);
  assert.deepEqual([trialOf("one", "timeline"), trialOf("two", "timeline"), trialOf("three", "timeline")], ["some", undefined, undefined]);
  readTrials([{ team_ref: "one" }, { team_ref: "two", trials: { timeline: "everybody" } }]);
  assert.deepEqual([trialOf("one", "timeline"), trialOf("two", "timeline")], [undefined, "everybody"]);
});

for (const name of BROWSERS) describe(`the features in trial, in ${name}`, () => {
  let browser: Browser;
  before(async () => void (browser = await KINDS[name].launch()));
  after(() => browser.close());
  const start = () => Session.start({ browser });
  const of = `${TEAMS.large} timeline`;

  test("the owner turns one on for chosen people, for everybody, and off", async () => {
    const on = await start();
    try {
      const page = await on.open("people", TEAMS.large);
      const { trials } = on.server.switches;
      await its(page).getByText("A page with the board’s work along the hours of a day.").waitFor();
      assert.ok(await isSet(page, "Off"));
      const you = (await on.server.boards.get(TEAMS.large)!).people[0]!.id;

      // The first time the owner is ticked, and stands first. Leaving it changes nothing.
      await press(page, "Chosen people").click();
      const rows = dialog(page).getByRole("option");
      assert.match(await rows.first().innerText(), /you/);
      assert.equal(await dialog(page).locator('[role="option"][aria-checked="true"], [role="option"][aria-selected="true"]').count() > 0, true);
      await page.keyboard.press("Escape");
      await dialog(page).waitFor({ state: "detached" });
      assert.ok(await isSet(page, "Off"));
      assert.equal(trials.size, 0);

      await press(page, "Chosen people").click();
      await dialog(page).getByRole("button", { name: "Done" }).click();
      await its(page).getByText("You", { exact: true }).waitFor();
      assert.deepEqual(trials.get(of), [you]);
      assert.ok(await isSet(page, "Chosen people"));

      // Somebody else as well, by keyboard alone.
      await its(page).getByRole("button", { name: "Change who has Timeline" }).focus();
      await page.keyboard.press("Enter");
      await rows.nth(1).waitFor();
      await page.keyboard.press("ArrowDown");
      await page.keyboard.press("Enter");
      await page.keyboard.press("ControlOrMeta+Enter");
      await until(() => (trials.get(of) as string[]).length === 2, "two are chosen");
      await its(page).getByText(/^You and /).waitFor();

      await press(page, "Everybody").click();
      await until(() => trials.get(of) === "everybody", "everybody");
      await until(() => isSet(page, "Everybody"), "the switch says so");
      assert.equal(await its(page).locator(".its-chosen").count(), 0);
      await page.reload();
      await its(page).waitFor();
      assert.ok(await isSet(page, "Everybody"));
      await press(page, "Off").click();
      await until(() => !trials.has(of), "off");
      await until(() => isSet(page, "Off"), "the switch says so");
    } finally {
      await on.end();
    }
  });

  test("nobody chosen is off, and so is a list whose last one leaves the team", async () => {
    const on = await start();
    try {
      const other = on.server.boards.get(TEAMS.large)!.people[1]!;
      on.server.switches.trials.set(of, [other.id]);
      const page = await on.open("people", TEAMS.large);
      await its(page).locator(".its-chosen").waitFor();
      assert.ok(await isSet(page, "Chosen people"));
      // By keyboard: Safari gives a button that is clicked no focus.
      await its(page).getByRole("button", { name: "Change who has Timeline" }).focus();
      await page.keyboard.press("Enter");
      await dialog(page).getByRole("option").nth(1).click();
      await page.keyboard.press("ControlOrMeta+Enter");
      await until(() => !on.server.switches.trials.has(of), "off");
      await until(() => isSet(page, "Off"), "the switch says so");
      // The button that opened the list went with it, and the next key goes on at the switch.
      await until(() => press(page, "Off").evaluate((off) => off === document.activeElement), "the focus is on Off");

      on.server.switches.trials.set(of, [other.id]);
      await page.reload();
      await its(page).locator(".its-chosen").waitFor();
      const row = page.locator(".folks li", { hasText: other.name.split("@")[0]! }).first();
      await row.getByRole("button", { name: /^Remove/ }).click();
      await dialog(page).getByRole("button", { name: /^Remove/ }).click();
      await until(() => isSet(page, "Off"), "nobody is left on the list");
    } finally {
      await on.end();
    }
  });

  test("the switch says what the server has, when a read overtakes it and when its answer is lost", async () => {
    const on = await start();
    try {
      const page = await on.open("people", TEAMS.large);
      await its(page).waitFor();
      const { trials } = on.server.switches;
      const other = on.server.boards.get(TEAMS.large)!.people[1]!;
      // The people are read again while the switch is on its way, and the server answers that with what was so before.
      let goes = () => {};
      await page.route("**/trial", async (route) => {
        await new Promise<void>((go) => (goes = go));
        await route.continue();
      });
      const asked = () => on.server.asked.get("trials") ?? 0;
      const before = asked();
      await press(page, "Everybody").click();
      const row = page.locator(".folks li", { hasText: other.name.split("@")[0]! }).first();
      await row.getByRole("button", { name: /^Remove/ }).click();
      await dialog(page).getByRole("button", { name: /^Remove/ }).click();
      await until(() => asked() > before, "the switches are read again");
      goes();
      await until(() => isSet(page, "Everybody"), "the switch says so");
      assert.equal(trials.get(of), "everybody");

      // The server does it, and the connection breaks before its answer.
      await page.unroute("**/trial");
      await page.route("**/trial", async (route) => {
        await route.fetch();
        await route.abort();
      });
      await press(page, "Off").click();
      await until(() => isSet(page, "Off"), "the switch says so");
      assert.ok(!trials.has(of));
      await until(async () => (await its(page).getByRole("alert").count()) === 0, "nothing went wrong");

      // The switches are asked for twice then, for the switch and for the people, and only the first of them is answered.
      let nth = 0;
      let isRefused = () => {};
      const refused = new Promise<void>((go) => (isRefused = go));
      await page.route("**/trials", async (route) => {
        if (++nth === 1) return refused.then(() => route.continue());
        if (nth > 2) return route.continue();
        await route.abort();
        isRefused();
      });
      await press(page, "Everybody").click();
      await until(() => isSet(page, "Everybody"), "the switch says so");
      assert.equal(trials.get(of), "everybody");
      await until(async () => (await its(page).getByRole("alert").count()) === 0, "nothing went wrong");

      // The server did it, and has too much to do to say so at once.
      on.server.switches.failing.set("trials", { code: "rate_limited", message: "Too many requests.", retryable: true });
      const had = asked();
      await press(page, "Off").click();
      await until(() => asked() >= had + 2, "both are refused");
      on.server.switches.failing.delete("trials");
      await until(() => isSet(page, "Off"), "the switch says so");
      await until(async () => (await its(page).getByRole("alert").count()) === 0, "nothing went wrong");
    } finally {
      await on.end();
    }
  });

  test("a choice with somebody who has left is refused, and they are offered no more", async () => {
    const on = await start();
    try {
      const page = await on.open("people", TEAMS.large);
      await its(page).waitFor();
      const people = on.server.asked.get("people")!;
      on.server.switches.failing.set("trial", { code: "conflict", message: "Somebody you chose is not in the team any more.", retryable: false });
      await press(page, "Everybody").click();
      await its(page).getByRole("alert").getByText("Somebody you chose is not in the team any more").waitFor();
      await until(() => on.server.asked.get("people")! > people, "the people are read again");
      assert.ok(await isSet(page, "Off"));
    } finally {
      await on.end();
    }
  });

  test("whoever presses another in between finds the people they had chosen, without who left", async () => {
    const on = await start();
    try {
      const [, one, two] = on.server.boards.get(TEAMS.large)!.people as [unknown, { id: string }, { id: string; name: string }];
      on.server.switches.trials.set(of, [one.id, two.id]);
      const page = await on.open("people", TEAMS.large);
      const ticked = () => dialog(page).locator('[role="option"][aria-selected="true"], [role="option"][aria-checked="true"]').count();
      for (const between of ["Off", "Everybody"]) {
        await its(page).locator(".its-chosen").waitFor();
        await press(page, between).click();
        await until(() => isSet(page, between), between);
        await press(page, "Chosen people").click();
        await dialog(page).getByRole("option").first().waitFor();
        assert.equal(await ticked(), 2);
        await dialog(page).getByRole("button", { name: "Done" }).click();
        await until(() => isSet(page, "Chosen people"), "chosen again");
        assert.deepEqual([...(on.server.switches.trials.get(of) as string[])].sort(), [one.id, two.id].sort());
      }
      await press(page, "Off").click();
      await until(() => isSet(page, "Off"), "off");
      const row = page.locator(".folks li", { hasText: two.name.split("@")[0]! }).first();
      await row.getByRole("button", { name: /^Remove/ }).click();
      await dialog(page).getByRole("button", { name: /^Remove/ }).click();
      await dialog(page).waitFor({ state: "detached" });
      await row.getByRole("button", { name: /^Remove/ }).waitFor({ state: "detached" });
      await press(page, "Chosen people").click();
      await dialog(page).getByRole("option").first().waitFor();
      assert.equal(await ticked(), 1);
    } finally {
      await on.end();
    }
  });

  test("switches that cannot be read say so under their own heading", async () => {
    const on = await start();
    try {
      on.server.switches.failing.set("trials", { code: "internal", message: "It did not work.", retryable: false });
      const page = await on.open("people", TEAMS.large);
      await its(page).getByRole("alert").waitFor();
      assert.equal(await its(page).getByRole("group").count(), 0);
    } finally {
      await on.end();
    }
  });

  test("a refusal is said, and the switch stays as it was", async () => {
    const on = await start();
    try {
      const page = await on.open("people", TEAMS.large);
      await its(page).waitFor();
      on.server.switches.failing.set("trial", { code: "internal", message: "It did not work.", retryable: false });
      await press(page, "Everybody").click();
      await its(page).getByRole("alert").waitFor();
      assert.ok(await isSet(page, "Off"));
      on.server.switches.failing.clear();
      await press(page, "Everybody").click();
      await until(() => isSet(page, "Everybody"), "on");
      assert.equal(await its(page).getByRole("alert").count(), 0);
    } finally {
      await on.end();
    }
  });

  test("nobody but the owner sees them, or hears who is chosen", async () => {
    const on = await start();
    try {
      const { people } = on.server.boards.get(TEAMS.ours)!;
      on.server.switches.trials.set(`${TEAMS.ours} timeline`, [people[1]!.id]);
      const answers: string[] = [];
      on.page.on("response", (response) => void (response.url().endsWith("/api/me") && response.text().then((text) => answers.push(text), () => {})));
      const page = await on.open("people");
      await page.getByRole("heading", { name: "In the team" }).waitFor();
      assert.equal(await its(page).count(), 0);
      assert.equal(on.server.asked.get("trials") ?? 0, 0);
      await until(() => answers.length > 0, "who is signed in");
      assert.ok(answers.every((text) => !text.includes("trials")), "they do not hear of it");
    } finally {
      await on.end();
    }
  });

  for (const width of [1440, 390, 320])
    withEachLetters(test, `the switches have their room, at ${width} wide`, async () => {
      const on = await Session.start({ browser, context: { viewport: { width, height: 800 }, hasTouch: width < 500 } });
      try {
        on.server.switches.trials.set(of, on.server.boards.get(TEAMS.large)!.people.map(({ id }) => id));
        const page = await on.open("people", TEAMS.large);
        await its(page).locator(".its-chosen").waitFor();
        await its(page).scrollIntoViewIfNeeded();
        assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), true, "nothing leaves the page");
        const [either, whole] = [(await its(page).locator(".either").boundingBox())!, (await its(page).locator("ul").boundingBox())!];
        if (width < 500) assert.ok(either.width >= whole.width - 8, "the three buttons take the whole width");
        const cut = await its(page).locator(".either button").evaluateAll((all) => all.some((one) => one.scrollWidth > one.clientWidth));
        assert.equal(cut, false, "no word is cut");
      } finally {
        await on.end();
      }
    });
});
