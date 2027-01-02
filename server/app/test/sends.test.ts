// Where changes go that are made here, at the switch of Trello, and an owner who ends it while Trello is off (work item 911).

import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Page } from "playwright-core";
import { endsSaid, ofSwitch, sendsSaid } from "../src/core/sends.ts";
import type { BoardFollowed, SendsTo } from "../src/shapes.ts";
import { TEAMS, THERE } from "../standin/server.ts";
import { WholeThere } from "../standin/whole.ts";
import { BROWSERS, dialog, KINDS, Session, until } from "./browser.ts";

const [FERRY, QUAY, CREW, TIDES] = ["Ferry app", "Quay app", "Crew rota", "Tides"].map((name, nth) => ({ id: `b${nth}`, name })) as [SendsTo, SendsTo, SendsTo, SendsTo];
const STOP = "Stop sending changes…";
const trello = ofSwitch("trello");
const jira = ofSwitch("jira");

test("the switch says where changes go, and that they wait while it is off", () => {
  assert.equal(sendsSaid([], true, trello, STOP), undefined);
  assert.equal(sendsSaid([], false, trello, STOP), undefined);
  assert.equal(sendsSaid([FERRY], true, trello, STOP), "Changes made here go to Ferry app. Turned off, they wait, and go there once Trello is on again. To end that, first press “Stop sending changes…” on the page Trello.");
  assert.equal(sendsSaid([FERRY], false, trello, STOP), "What is changed here waits, and goes to Ferry app once Trello is on again.");
  assert.equal(sendsSaid([FERRY, QUAY], false, trello, STOP), "What is changed here waits, and goes to Ferry app and Quay app once Trello is on again.");
  assert.match(sendsSaid([FERRY, QUAY, CREW], false, trello, STOP)!, /goes to Ferry app, Quay app and Crew rota once/);
  assert.match(sendsSaid([FERRY, QUAY, CREW, TIDES], false, trello, STOP)!, /goes to 4 boards once/);
  // Jira has the same by its name alone.
  assert.equal(sendsSaid([FERRY], false, jira, STOP), "What is changed here waits, and goes to Ferry app once Jira is on again.");
  assert.match(sendsSaid([FERRY, QUAY, CREW, TIDES], true, jira, STOP)!, /^Changes made here go to 4 spaces\. .* on the page Jira\.$/);
});

test("the window says what ends, for one board and for those that are ticked", () => {
  assert.deepEqual(endsSaid([FERRY], [FERRY], trello), {
    label: "Stop sending changes to Ferry app?",
    says: "What changes here stays here from now on. What went to Trello stays there.",
    stays: undefined,
    waits: "What waits here does not go there any more.",
    does: "Stop sending them",
  });
  const all = [{ ...FERRY, went: 2 }, { ...QUAY, went: 1 }, CREW];
  const of = (...ticked: SendsTo[]) => endsSaid(all, ticked, trello);
  assert.equal(of(...all).label, "Stop sending changes to which boards?");
  assert.equal(of(...all).says, "What changes here stays here from now on, for each board that you tick. What went to Trello stays there. What waits here does not go to them any more.");
  assert.deepEqual([of(...all), of(all[0]!), of(all[0]!, CREW), of()].map(({ does }) => does), ["Stop sending them", "Stop sending them to Ferry app", "Stop sending them to 2 boards", "Stop sending them"]);
  assert.match(of(...all).stays!, /^3 files that were put on cards from here stay there/);
  assert.match(of(all[1]!).stays!, /^1 file that was put on a card from here stays there/);
  assert.equal(of(CREW).stays, undefined);
  const spaces = endsSaid(all, [FERRY, QUAY], jira);
  assert.deepEqual([spaces.label, spaces.does], ["Stop sending changes to which spaces?", "Stop sending them to 2 spaces"]);
});

for (const name of BROWSERS) describe(`changes that wait while Trello is off, in ${name}`, () => {
  let browser: Browser;
  before(async () => void (browser = await KINDS[name].launch()));
  after(() => browser.close());

  /** A board is here that changes go to, and its owner is at the switches. */
  async function start(more: Partial<BoardFollowed> = {}, sends?: SendsTo[]) {
    const on = await Session.start({ browser });
    const { switches } = on.server;
    switches.trials.set(`${TEAMS.ours} trello`, "everybody");
    Object.assign(switches, { look: "empty", owns: true });
    switches.brings.cards = 22;
    const page = await on.open(`trello?board=${THERE.id}`);
    await page.locator(".look").getByRole("button", { name: "Bring it here" }).click();
    await page.locator(".told").getByText("Ferry app is here").waitFor();
    switches.stands = { writes: { by: "", since: new Date(Date.now() - 60 * 60_000).toISOString() }, ...more };
    if (sends) switches.sends = sends;
    await on.open("people");
    return { on, page, switches };
  }
  const row = (page: Page) => page.locator('[data-trial="trello"]');
  const stop = (page: Page) => row(page).getByRole("button", { name: STOP });
  const press = (page: Page, name: string) => row(page).getByRole("group").getByRole("button", { name });
  const hasFocus = (page: Page, name: string) => page.evaluate((name) => document.activeElement?.textContent === name, name);

  test("an owner ends it with Trello off, and it does not begin again with Trello on", async () => {
    const { on, page, switches } = await start({ went: 3 });
    try {
      await row(page).getByText("Changes made here go to Ferry app. Turned off, they wait").waitFor();
      assert.equal(await stop(page).count(), 0);
      const asked = page.waitForRequest((one) => one.url().endsWith("/trial"));
      await press(page, "Off").click();
      assert.equal((await asked).postDataJSON().goes_to, undefined, "no word for files goes along");
      await row(page).getByText("What is changed here waits, and goes to Ferry app once Trello is on again.").waitFor();

      // Left as it is nothing changes, and the focus is where it was.
      await stop(page).click();
      const asks = dialog(page);
      await asks.getByRole("heading", { name: "Stop sending changes to Ferry app?" }).waitFor();
      await asks.getByText("What waits here does not go there any more.").waitFor();
      await asks.getByText("3 files that were put on cards from here stay there").waitFor();
      assert.equal(await asks.getByText("goes on coming here").count(), 0);
      await asks.getByRole("button", { name: "Leave it as it is" }).click();
      await until(() => hasFocus(page, STOP), "the focus is on the button");
      assert.ok(switches.stands.writes);

      await stop(page).click();
      const sent = page.waitForRequest((one) => one.url().endsWith("/write-back"));
      await asks.getByRole("button", { name: "Stop sending them" }).click();
      const { board, is_on } = (await sent).postDataJSON();
      assert.deepEqual([board, is_on], [THERE.id, false]);
      await row(page).getByText("What is changed here waits").waitFor({ state: "detached" });
      await until(() => hasFocus(page, "Off"), "the focus is on the part that is pressed");
      assert.equal(await stop(page).count(), 0);
      assert.equal(switches.stands.writes, undefined);

      await press(page, "Everybody").click();
      await until(async () => (await press(page, "Everybody").getAttribute("aria-pressed")) === "true", "it is on");
      assert.equal(await row(page).getByText("Changes made here go to").count(), 0);
    } finally {
      await on.end();
    }
  });

  test("of several boards each has a box, and one that is refused stays in the window", async () => {
    const { on, page, switches } = await start({}, [FERRY, QUAY, CREW]);
    try {
      await press(page, "Off").click();
      await row(page).getByText("goes to Ferry app, Quay app and Crew rota once Trello is on again.").waitFor();
      // By keyboard: Safari gives a button that is clicked no focus.
      await stop(page).focus();
      await page.keyboard.press("Enter");
      const asks = dialog(page);
      await asks.getByRole("heading", { name: "Stop sending changes to which boards?" }).waitFor();
      const box = (name: string) => asks.getByRole("checkbox", { name });
      const does = (name: string) => asks.getByRole("button", { name, exact: true });
      for (const { name } of [FERRY, QUAY, CREW]) assert.equal(await box(name).isChecked(), true, name);
      await does("Stop sending them").waitFor();
      for (const { name } of [FERRY, QUAY, CREW]) {
        await box(name).focus();
        await page.keyboard.press("Space");
      }
      assert.equal(await does("Stop sending them").getAttribute("aria-disabled"), "true");
      for (const { name } of [FERRY, QUAY]) {
        await box(name).focus();
        await page.keyboard.press("Space");
      }
      switches.sendsOn = new Set([QUAY.id]);
      await does("Stop sending them to 2 boards").click();
      // Each window has an empty alert of its own beside it.
      await asks.getByRole("alert").filter({ hasText: "This team does not follow that board any more." }).waitFor();
      assert.deepEqual(switches.sends, [QUAY, CREW]);
      switches.sendsOn.clear();
      await does("Stop sending them to 2 boards").click();
      await asks.waitFor({ state: "detached" });
      await row(page).getByText("goes to Crew rota once Trello is on again.").waitFor();
      await until(() => hasFocus(page, STOP), "the focus is on the button, for the one that is left");
    } finally {
      await on.end();
    }
  });

  test("what the server did is said, though its answer was lost", async () => {
    const { on, page, switches } = await start();
    try {
      await press(page, "Off").click();
      await stop(page).click();
      await page.route("**/write-back", async (route) => {
        await route.fetch();
        await route.abort();
      });
      await dialog(page).getByRole("button", { name: "Stop sending them" }).click();
      await dialog(page).getByRole("alert").filter({ hasText: /./ }).waitFor();
      assert.equal(switches.stands.writes, undefined);
      await row(page).getByText("What is changed here waits").waitFor({ state: "detached" });
      await dialog(page).getByRole("button", { name: "Leave it as it is" }).click();
      await until(() => hasFocus(page, "Off"), "the focus is on the part that is pressed");
    } finally {
      await on.end();
    }
  });

  test("the line names the button that the page of several boards has", async () => {
    const { on, page, switches } = await start();
    try {
      await row(page).getByText("first press “Stop sending changes…” on the page Trello.").waitFor();
      const whole = new WholeThere(3);
      switches.trials.set(`${TEAMS.large} trello`, "everybody");
      Object.assign(switches, { whole, sends: [FERRY] });
      on.server.boards.get(TEAMS.large)!.held.clear();
      await on.open("trello?workspace=6b3444be92b17fd207000001", TEAMS.large);
      await page.locator(".look").getByRole("button", { name: /^Bring / }).last().click();
      await until(() => whole.followed.length > 0 && whole.followed.every(({ is }) => is === "here"), "the boards are here");
      await on.open("trello", TEAMS.large);
      await page.getByRole("button", { name: /^(Choose the boards|Let them go to Trello)…$/ }).waitFor();
      await on.open("people", TEAMS.large);
      // One of them alone has a yes, and the button is that of the page all the same.
      await row(page).getByText("Changes made here go to Ferry app.").waitFor();
      await row(page).getByText("first press “Choose the boards…” on the page Trello.").waitFor();
    } finally {
      await on.end();
    }
  });
});
