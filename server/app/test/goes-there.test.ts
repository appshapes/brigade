// Whether work that is made here goes on a board of Trello too, in trial (work item 762): what is said of it, and who says it where.

import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Page } from "playwright-core";
import { becomes, goingTo, otherList, readBy, takesNew, usualOf } from "../src/core/goes-there.ts";
import type { BoardFollowed } from "../src/shapes.ts";
import { TEAMS, THERE } from "../standin/server.ts";
import { BROWSERS, dialog, KINDS, looksAgain, panel, Session, stopsTheClock, until } from "./browser.ts";

const since = (hour: number) => `2026-12-30T${String(hour).padStart(2, "0")}:00:00Z`;
const by = "c1";
const board = (more: Partial<BoardFollowed> = {}): BoardFollowed => ({ id: "b", name: "Ferry app", link: "", by, since: since(1), is: "here", cards: 22, writes: { by, since: since(2) }, ...more });

test("what becomes of a work item that is here already is said before it goes", () => {
  const to = { first: "Ideas", lists: { todo: "Next up" } };
  const one = board({ writes: { by, since: since(2), to } });
  const reads = "On Ferry app, everybody who can read that board reads it too.";
  assert.equal(becomes({ list: "todo", number: 214, comments: 0 }, [one]), `${reads} It gets the number of its card then. 214 goes on finding it.`);
  assert.equal(becomes({ list: "someday", number: 214, comments: 2 }, [{ ...one, anew: true }]), `${reads} It goes to Ideas there. Its comments so far stay here.`);
  // Its files go along where an owner lets files go there, and are said to stay where none does.
  const files = (goes: boolean): BoardFollowed => ({ ...one, name: goes ? "Crew rota" : "Ferry app", files: { files: 0, here: 0, is: "yes", ...(goes && { goes: { since: since(3), by } }) } as unknown as NonNullable<BoardFollowed["files"]> });
  const says = (count: number, boards: BoardFollowed[], comments = 0) => becomes({ list: "todo", number: 214, comments, files: count }, boards).split("finding it.")[1];
  assert.equal(says(2, [files(true)]), " Its 2 files go onto the card too.");
  assert.equal(says(1, [files(true)]), " Its file goes onto the card too.");
  assert.equal(says(2, [files(false)]), " Its 2 files stay here.");
  assert.equal(says(1, [files(false)]), " Its file stays here.");
  assert.equal(becomes({ list: "todo", number: 214, comments: 0, files: 2 }, [one], false).endsWith(" Its 2 files stay here."), true, "the team has files off");
  assert.equal(says(2, [files(true)], 1), " Its 2 files go onto the card too. Its comments so far stay here.");
  assert.equal(says(1, [files(false)], 1), " Its file stays here, and its comments so far.");
  assert.equal(says(2, [files(false), files(true)], 1), " On Crew rota its 2 files go onto the card too. Ferry app gets none of them. Its comments so far stay here.");
  assert.equal(says(1, [files(false), files(true), files(false)]), " On Crew rota its file goes onto the card too. The others do not get it.");
  assert.equal(says(2, [one]), " Its 2 files go onto the card too if an owner of the team lets files go there.", "the server has not read that board since it started");
});

test("new work goes only to a board that changes go to", () => {
  const takes = (more: Partial<BoardFollowed>) => takesNew({ ...board(), ...more });
  assert.equal(takes({}), true);
  assert.equal(takes({ paused: { by, since: since(3) } }), true, "it waits, as a change does");
  assert.equal(takes({ cut: { is: "closed", since: since(3) } }), true);
  assert.equal(takes({ cut: { is: "taken_off", since: since(3) } }), false);
  assert.equal(takes({ is: "leaving" }), false);
  const { writes: _, ...reads } = board({ new_work: { by, since: since(3) } });
  assert.equal(usualOf([reads]), undefined, "the switch says nothing without the owner's yes");
  assert.equal(usualOf([board()]), undefined);
  assert.equal(usualOf([board(), board({ id: "c", new_work: { by, since: since(3) } })])?.id, "c");
});

test("one goes by what was said of it, and else by the switch when it was made after that", () => {
  const all = [board({ new_work: { by, since: since(5) } })];
  const made = (hour: number) => ({ created_at: since(hour) });
  const to = { goes_to: { board_id: "b", board: "Its old name" } };
  const said = (hour: number) => ({ ...to, goes_to_at: since(hour) });
  assert.equal(goingTo(made(4), {}, all), undefined);
  assert.deepEqual(goingTo(made(6), {}, all), { board: all[0], waits: false });
  assert.equal(goingTo(made(6), { goes_to: {}, goes_to_at: since(6) }, all), undefined, "somebody keeps it here");
  assert.equal(goingTo(made(1), said(3), all)?.board, all[0]);
  assert.equal(goingTo(made(1), said(1), all), undefined, "from before the owner's yes");
  assert.equal(goingTo(made(1), to, all)?.board, all[0], "in this tab a moment ago");
  const { writes: _, ...reads } = board();
  assert.equal(goingTo(made(4), said(3), [reads]), undefined);
  assert.equal(goingTo(made(4), { ...said(3), goes_to: { board_id: "x", board: "Quays" } }, all), undefined);
  for (const more of [{ paused: { by, since: since(5) } }, { cut: { is: "closed" as const, since: since(5) } }, { writes: { by, since: since(2), bar: "board_only_reads" as const } }]) {
    assert.equal(goingTo(made(6), said(5), [board(more)])?.waits, true);
  }
});

test("where no list there stands for its own, the first is named", () => {
  const to = { first: "Ideas", lists: { doing: "In progress" } };
  const one = board({ writes: { by, since: since(2), to } });
  assert.deepEqual([otherList(one, "doing"), otherList(one, "later"), otherList(board(), "later")], [undefined, "Ideas", undefined]);
  assert.equal(readBy(one, "doing"), "Everybody who can read Ferry app on Trello reads it too.");
  assert.equal(readBy(one, "later"), "Everybody who can read Ferry app on Trello reads it too. It goes to Ideas there.");
});

for (const name of BROWSERS) describe(`work that goes on a board of Trello too, in ${name}`, () => {
  let browser: Browser;
  before(async () => void (browser = await KINDS[name].launch()));
  after(() => browser.close());

  async function start(owns = true) {
    const on = await Session.start({ browser });
    on.server.switches.trials.set(`${TEAMS.ours} trello`, "everybody");
    Object.assign(on.server.switches, { look: "empty", owns: true });
    on.server.switches.brings.cards = 22;
    const page = await on.open(`trello?board=${THERE.id}`);
    await page.locator(".look").getByRole("button", { name: "Bring it here" }).click();
    await page.locator(".told").getByText("Ferry app is here").waitFor();
    on.server.switches.owns = owns;
    return { on, page };
  }
  const long = new Date(Date.now() - 3 * 3600_000).toISOString();
  const writes = { by: "somebody", since: long };
  const its = (page: Page) => page.locator(".page.trello");
  const chip = (page: Page) => dialog(page).locator(".chip", { hasText: "Trello:" });
  const fact = (page: Page) => panel(page).locator('[data-fact="Trello"]');
  /** What the stand-in has of the one that was added last. */
  const last = (on: Session) => [...on.server.boards.get(TEAMS.ours)!.held.values()].at(-1)!.whole;
  const adds = async (page: Page, title: string) => {
    await dialog(page).getByRole("textbox", { name: "Title" }).fill(title);
    await dialog(page).getByRole("button", { name: /^Add the work item/ }).click();
    await dialog(page).waitFor({ state: "detached" });
  };

  test("its owner has new work go there after reading who reads it, and stops it with one press", async () => {
    const { on, page } = await start();
    try {
      await stopsTheClock(page);
      await on.open("trello");
      const part = its(page).getByRole("region", { name: "Changes made here" });
      const goes = part.getByRole("switch", { name: /^New work goes there too/ });
      await part.getByRole("heading", { name: "Changes made here stay here" }).waitFor();
      assert.equal(await goes.count(), 0, "nothing goes there before the owner's yes");
      on.server.switches.stands = { writes };
      await looksAgain(page);
      await goes.waitFor();
      assert.equal(await goes.isChecked(), false);
      await goes.click();
      const asks = dialog(page);
      await asks.getByRole("heading", { name: "Let new work go to Ferry app too?" }).waitFor();
      assert.equal(await page.evaluate(() => document.activeElement?.textContent), "Not now");
      const words = (await asks.innerText()).replace(/\s+/g, " ");
      assert.ok(words.includes("Whatever somebody in harbour or their coding session adds from now on gets a card there, unless they keep it here. Everybody who can read Ferry app reads it, and what is written on it later."), words);
      await page.keyboard.press("Enter");
      await asks.waitFor({ state: "detached" });
      assert.equal(on.server.asked.get("new-work") ?? 0, 0, "nothing was asked for");
      assert.equal(await goes.isChecked(), false);
      // The focus comes back with the next picture, which a clock that stands does not draw.
      await page.clock.runFor(100);
      await until(() => goes.evaluate((of) => of === document.activeElement), "whoever changed their mind is where they were");
      await page.keyboard.press("Space");
      await asks.getByRole("button", { name: "Let it go there" }).click();
      await part.getByText("Whoever adds something can still keep it here.").waitFor();
      assert.equal(await goes.isChecked(), true);
      await asks.waitFor({ state: "detached" });
      await goes.click();
      await part.getByText("Whoever adds something can still put it there.").waitFor();
      assert.equal(await goes.isChecked(), false);
      assert.equal(await dialog(page).count(), 0, "to stop needs no question");
    } finally {
      await on.end();
    }
  });

  test("with two boards new work goes to one of them, and the question says which gives it up", async () => {
    const { on, page } = await start();
    try {
      const quays = { ...board({ id: "6b3444be92b17fd20739d7cb", name: "Quays" }), new_work: { by: "somebody", since: long } };
      on.server.switches.stands = { writes };
      on.server.switches.others = [quays];
      await on.open("trello");
      const goes = its(page).getByRole("region", { name: "Changes made here" }).getByRole("button", { name: /^Where new work goes/ });
      await goes.getByText("goes to Quays").waitFor();
      await goes.click();
      await page.getByRole("option", { name: "Goes to Ferry app" }).click();
      await dialog(page).getByRole("heading", { name: "Let new work go to Ferry app too?" }).waitFor();
      await dialog(page).getByText("and what is written on it later. It no longer goes to Quays.").waitFor();
    } finally {
      await on.end();
    }
  });

  test("whoever does not own the team reads how it is, and has nothing to press", async () => {
    const { on, page } = await start(false);
    try {
      on.server.switches.stands = { writes, new_work: { by: "somebody", since: long } };
      await stopsTheClock(page);
      await on.open("trello");
      await its(page).getByText("New work goes there too. Whoever adds something can still keep it here.").waitFor();
      assert.equal(await its(page).getByRole("switch").count(), 0);
      on.server.switches.stands = { writes };
      await looksAgain(page);
      await its(page).getByText("New work stays here. Whoever adds something can still put it there.").waitFor();
    } finally {
      await on.end();
    }
  });

  test("whoever adds something says whether it goes there, and reads who reads it", async () => {
    const { on, page } = await start();
    try {
      const { switches } = on.server;
      await on.open("board");
      await page.keyboard.press("c");
      await dialog(page).getByRole("textbox", { name: "Title" }).waitFor();
      assert.equal(await chip(page).count(), 0, "no board there takes new work");
      await adds(page, "Before the yes");
      assert.equal(last(on).goes_to, undefined);

      switches.stands = { writes: { ...writes, to: { first: "Ideas", lists: {} } } };
      await on.open("trello");
      await its(page).getByRole("heading", { name: "Changes made here go to Ferry app" }).waitFor();
      await on.open("board");
      await page.keyboard.press("c");
      await chip(page).getByText("Only here").waitFor();
      assert.equal(await dialog(page).getByText("Everybody who can read").count(), 0);
      await chip(page).click();
      await page.getByRole("option", { name: "On Ferry app too" }).click();
      await chip(page).getByText("On Ferry app too").waitFor();
      await dialog(page).getByText("Everybody who can read Ferry app on Trello reads it too. It goes to Ideas there.").waitFor();
      // A roadmap item has no card.
      await dialog(page).getByRole("button", { name: "Roadmap item", exact: true }).click();
      assert.equal(await chip(page).count(), 0);
      await dialog(page).getByRole("button", { name: "Work item", exact: true }).click();
      await adds(page, "Goes there");
      assert.deepEqual(last(on).goes_to, { board: THERE.name, board_id: THERE.id });

      switches.stands = { ...switches.stands, new_work: { by: "somebody", since: long } };
      await on.open("trello");
      await its(page).getByText("Whoever adds something can still keep it here.").waitFor();
      await on.open("board");
      await page.keyboard.press("c");
      await chip(page).getByText("On Ferry app too").waitFor();
      await adds(page, "By the switch");
      assert.equal(last(on).goes_to, undefined, "the team's switch says it");
      await page.keyboard.press("c");
      await chip(page).click();
      await page.getByRole("option", { name: "Only here" }).click();
      await chip(page).getByText("Only here").waitFor();
      await adds(page, "Kept here");
      assert.deepEqual(last(on).goes_to, {});
      await page.keyboard.press("c");
      await chip(page).getByText("On Ferry app too").waitFor();
    } finally {
      await on.end();
    }
  });

  test("an open work item without a card says where it goes, and can be put there or kept here", async () => {
    const { on, page } = await start();
    try {
      const { switches } = on.server;
      switches.stands = { writes };
      const held = on.server.boards.get(TEAMS.ours)!.held;
      const { whole: item } = [...held.values()].find(({ whole }) => !whole.kind && !whole.elsewhere && whole.state === "open")!;
      const { whole: card } = [...held.values()].find(({ whole }) => whole.elsewhere)!;
      await on.open(`board/${item.id}`);
      await fact(page).getByText("Only here").waitFor();
      await fact(page).getByRole("button").click();
      const picks = page.getByRole("dialog", { name: `Where ${item.number} goes` });
      await picks.getByText(`On Ferry app, everybody who can read that board reads it too. It gets the number of its card then. ${item.number} goes on finding it.`).waitFor();
      await picks.getByRole("option", { name: "On Ferry app too" }).click();
      await fact(page).getByText("On its way to Ferry app").waitFor();
      await until(() => item.goes_to?.board_id === THERE.id, "the board has it");
      // What stops it stands under it, and the line does not say that it comes.
      switches.stands = { writes, stays: [{ number: item.number, why: "password", field: "text" }] };
      await on.open("trello");
      await its(page).getByRole("region", { name: "Does not go to Trello" }).waitFor();
      await on.open(`board/${item.id}`);
      await fact(page).getByText("Not on Ferry app yet").waitFor();
      await panel(page).getByText("Its description has what looks like a password, which stays here.").waitFor();
      await fact(page).getByRole("button").click();
      await picks.getByRole("option", { name: "Only here" }).click();
      await fact(page).getByText("Only here").waitFor();
      await until(() => item.goes_to?.board_id === undefined, "nobody means it for there any more");
      // One that has its card is there already.
      await on.open(`board/${card.id}`);
      await fact(page).getByRole("link").waitFor();
      assert.equal(await fact(page).count(), 1);
      assert.equal(await fact(page).getByRole("button").count(), 0);
    } finally {
      await on.end();
    }
  });

  test("where an answer was lost it says so, and one press makes a card or keeps it here", async () => {
    const { on, page } = await start();
    try {
      const { switches } = on.server;
      const held = on.server.boards.get(TEAMS.ours)!.held;
      const free = [...held.values()].map(({ whole }) => whole).filter((one) => !one.kind && !one.elsewhere && one.state === "open");
      const [item, other, third] = free as [(typeof free)[0], (typeof free)[0], (typeof free)[0]];
      const goes = { goes_to: { board_id: THERE.id, board: THERE.name }, goes_to_at: new Date(Date.now() - 60_000).toISOString() };
      for (const one of [item, other, third]) Object.assign(one, goes);
      const unclear = { number: item.number, why: "unclear", on: THERE.name, asked_at: "2026-12-30T09:59:00Z", goes_to_at: goes.goes_to_at };
      switches.stands = { writes, stays: [unclear, { number: other.number, why: "waits" }] };
      const part = its(page).getByRole("region", { name: "Does not go to Trello" });
      await stopsTheClock(page);
      await on.open("trello");
      const lost = "Trello’s answer was lost, so it is not known whether this has a card";
      await part.getByText(`${lost}. Open it to look, and to make one.`).waitFor();
      await part.getByText("Trello has not answered yet. Its card comes after that, mostly within a few minutes.").waitFor();
      switches.stands = { writes, stays: [unclear, { number: other.number, why: "waits" }, { number: third.number, why: "waits" }] };
      await looksAgain(page);
      await its(page).getByText("2 work items wait for their cards. Trello has not answered yet. They come after that, mostly within a few minutes.").waitFor();
      assert.equal(await part.getByRole("link").count(), 1, "those that wait have one line for all");
      await part.getByRole("link").click();
      await fact(page).getByText("Not on Ferry app yet").waitFor();
      const note = panel(page).getByRole("note").filter({ hasText: lost });
      await note.getByText("Look there first: a card that is there comes here as a work item of its own. If there is none, make one.").waitFor();
      assert.equal(await note.getByRole("link", { name: "Look on Ferry app" }).getAttribute("href"), "https://trello.com/b/MadeUp");
      // Where it goes cannot be said over that question, but that it goes nowhere.
      await fact(page).getByRole("button").click();
      const window = page.getByRole("dialog");
      await window.getByText("First say whether it has a card on Ferry app already.").waitFor();
      const off = window.getByRole("option", { name: "On Ferry app too" });
      assert.equal(await off.getAttribute("aria-disabled"), "true");
      await off.dispatchEvent("click");
      assert.equal(await window.locator('[aria-selected="true"]').count(), 0, "Enter is no answer to it");
      await page.keyboard.press("Enter");
      for (const key of ["ArrowDown", "ArrowDown", "ArrowUp"]) {
        await page.keyboard.press(key);
        assert.equal(await window.locator('[aria-selected="true"]').innerText().then((text) => text.startsWith("Only here")), true);
      }
      assert.equal(await window.getByRole("option", { name: "Only here" }).getAttribute("aria-disabled"), null);
      assert.equal(await window.getByRole("link", { name: "Look on Ferry app" }).count(), 1);
      await window.getByRole("button", { name: "Make a card" }).waitFor();
      await page.keyboard.press("Escape");
      const sent = page.waitForRequest((one) => one.url().endsWith("/act") && !!one.postData()?.includes('"onto"'));
      await note.getByRole("button", { name: "Make a card" }).click();
      assert.equal(((await sent).postDataJSON() as { act: { unclear?: string } }).act.unclear, unclear.asked_at, "it says which question that answers");
      await fact(page).getByText("On its way to Ferry app").waitFor();
      assert.equal(await note.count(), 0, "at once, before the server says more");
      await page.clock.runFor(100);
      await until(() => fact(page).evaluate((of) => of.contains(document.activeElement)), "whoever pressed is at what it says now");
      await until(() => item.goes_to_at !== goes.goes_to_at, "the board has it");
      assert.equal(await note.count(), 0);

      // Whoever found the card there says that this one stays here.
      switches.stands = { writes, stays: [{ ...unclear, number: other.number }, { number: third.number, why: "waits" }] };
      await on.open(`board/${other.id}`);
      await note.waitFor();
      await fact(page).getByRole("button").click();
      await page.getByRole("option", { name: "Only here" }).click();
      await fact(page).getByText("Only here").waitFor();
      assert.equal(await note.count(), 0);
      await until(() => other.goes_to?.board_id === undefined, "the board has it");
      await on.open(`board/${third.id}`);
      await panel(page).getByText("Trello has not answered yet. Its card comes after that, mostly within a few minutes.").waitFor();
      assert.equal(await panel(page).getByText("Does not go to Trello:").count(), 0);

      const tells = "Brigade’s server cannot read its own list of the cards it asked for. Please tell whoever runs the server. The reason is in its log. Once that is put right, this goes on by itself.";
      switches.stands = { writes, stays: [{ number: third.number, why: "unread" }] };
      await on.open("trello");
      await its(page).getByText(`1 work item waits for its card: ${tells}`).waitFor();
      assert.equal(await part.count(), 0);
      await on.open(`board/${third.id}`);
      await panel(page).getByText(`It cannot get a card now: ${tells}`).waitFor();

      // Whatever kept its card from it, it says so after minutes, with the same two ways.
      const silent = { ...unclear, number: third.number, why: "not_made", asked_at: "2026-12-30T10:20:00Z" };
      switches.stands = { writes, stays: [silent] };
      await on.open("trello");
      const none = "It has no card yet, and Brigade does not know why.";
      await part.getByText(`${none} Open it to look, and to make one.`).waitFor();
      await part.getByRole("link").click();
      const why = panel(page).getByRole("note").filter({ hasText: none });
      await why.getByText("Look on Ferry app first: a card that is there comes here as a work item of its own. If there is none, make one.").waitFor();
      assert.equal(await why.getByRole("link", { name: "Look on Ferry app" }).count(), 1);
      const again = page.waitForRequest((one) => one.url().endsWith("/act") && !!one.postData()?.includes('"onto"'));
      await why.getByRole("button", { name: "Make a card" }).click();
      assert.equal(((await again).postDataJSON() as { act: { unclear?: string } }).act.unclear, silent.asked_at);
      await fact(page).getByText("On its way to Ferry app").waitFor();
      assert.equal(await why.count(), 0);
    } finally {
      await on.end();
    }
  });
});
