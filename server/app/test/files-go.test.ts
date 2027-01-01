// The files that are added here and go onto their cards on Trello (work item 788): what is said of them, and by whose press they go.

import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Page } from "playwright-core";
import { filesSaid } from "../src/core/files-come.ts";
import { goesAt, goingOf, isOnCard, largeAt, removes, trialGoes, wentStays } from "../src/core/files-go.ts";
import { shownIn } from "../src/core/files.ts";
import type { BoardFile, BoardFollowed, FileGoesAt, FilesCome } from "../src/shapes.ts";
import { TEAMS, THERE } from "../standin/server.ts";
import { BROWSERS, dialog, KINDS, panel, Session, until } from "./browser.ts";

const NOW = Date.parse("2026-12-30T14:30:00Z");
const at = (minutes: number): string => new Date(NOW + minutes * 60_000).toISOString();
const act = { by: "c1", since: at(-600) };
const files = (more: Partial<FilesCome> = {}): FilesCome => ({ is: "yes", files: 7, cards: 5, bytes: 465_000, here: 7, here_bytes: 465_000, room: 4_800_000_000, most: 25_000_000, goes: act, ...more });
const file = (more: Partial<BoardFile> = {}): BoardFile => ({ id: "1", name: "note.txt", size: 340_000, print: "", at: at(-60), ...more }) as BoardFile;
const there = { there: "6b34", theirs: { tool: "trello" } };

test("the switch of files names every board that they go to", () => {
  assert.equal(trialGoes([]), undefined);
  assert.equal(trialGoes(["Ferry app"]), "What is added to a work item from Ferry app goes onto its card on Trello too, where everybody who can read that board can open it. A work item that gets a card there takes all its files along.");
  assert.match(trialGoes(["Ferry app", "Harbour site", "Crew rota"])!, /^What is added to a work item from Ferry app, Harbour site or Crew rota goes onto its card/);
});

test("they go where changes go, once an owner said so of files too", () => {
  const board = (more: Partial<BoardFollowed>) => goingOf({ writes: act, files: files(), ...more } as BoardFollowed);
  assert.deepEqual([board({}), board({ files: files({ is: "no" }) }), board({ files: files({ goes: {} }) })], ["goes", "off", "asks"]);
  assert.deepEqual([goingOf({ files: files() }), goingOf({ writes: act }), board({ cut: { is: "taken_off", since: at(-5) } }), board({ cut: { is: "closed", since: at(-5) } })], [undefined, undefined, undefined, "goes"]);
});

test("the page Trello says both ways in one sentence", () => {
  const says = (more: Partial<FilesCome> = {}, board: Partial<BoardFollowed> = {}) => filesSaid(files(more), { writes: act, ...board } as BoardFollowed, NOW).says;
  assert.equal(says(), "7 files are here, 465 KB together. What is attached there comes here, and what is added here goes there.");
  assert.equal(says({ files: 0, cards: 0, bytes: 0, here: 0, here_bytes: 0 }), "No open card has a file now. What is attached there comes here, and what is added here goes there.");
  assert.equal(says({ here: 3, here_bytes: 180_000 }), "3 of 7 files are here, 180 of 465 KB. The others come one after the other. What is added here goes there.");
  assert.equal(says({ is: "seen", begins: at(24 * 60), here: 0 }).endsWith(" What is added here goes there."), true);
  assert.equal(says({ here: 3 }, { paused: act }), "3 of 7 files are here. The others come once it goes on. What is added here goes there then too.");
  assert.equal(says({ goes: {} }), "7 files are here, 465 KB together. What is attached there later comes too. What is added here stays here.");
  assert.equal(says({ files: 0, cards: 0, bytes: 0, here: 0, here_bytes: 0 }, { went: 1 }), "What is attached there comes here, and what is added here goes there.");
  // More wait to come than there is room for, and those that are added here go all the same.
  const over = { is: "seen" as const, here: 0, here_bytes: 0, room: 100_000 };
  assert.equal(says(over), "7 files on 5 open cards, 465 KB together. There is room here for 100 KB of them. None comes until an owner says so. What is added here goes there.");
  assert.equal(says(over, { paused: act }).slice(-46), "What is added here goes there once it goes on.");
  assert.match(says({ ...over, goes: {} }), /Turn this on, .* What is added here stays here\.$/);
  assert.equal(says({ is: "no" }), "7 files are here and stay. Nothing new goes either way.");
  assert.equal(says({ is: "no" }, { went: 2 }), "7 files are here and stay, and what went to Trello stays there until somebody removes it here. Nothing new goes either way.");
  assert.equal(says({ is: "no", here: 3 }), "3 files are here and stay, and 4 more stay on Trello. Nothing new goes either way.");
  assert.equal(says({ is: "no", here: 3 }, { went: 1 }), "3 files are here and stay, and 4 more stay on Trello. What went there from here stays until somebody removes it here. Nothing new goes either way.");
  assert.equal(says({ is: "no", here: 0 }), "7 files on 5 open cards stay on Trello. Nothing goes either way.");
  assert.equal(says({}, { writes: undefined } as never), "7 files are here, 465 KB together. What is attached there later comes too.");
  const full = filesSaid(files({ here: 3, full: "team" }), { writes: act } as BoardFollowed, NOW);
  assert.deepEqual([full.says, full.then?.startsWith("The others wait")], ["3 of 7 files are here. What is added here goes there.", true]);
});

test("a work item says of its files which are on the card, on their way, or only here", () => {
  const says = (all: BoardFile[], its: Partial<FileGoesAt> = {}, more: Partial<Parameters<typeof goesAt>[2]> = {}) => goesAt(all, its, { going: "goes", since: act.since, now: NOW, ...more }).map(({ before, card = "", after = "" }) => before + card + after);
  // Its card was made for it: all go, also those from long before, until each hangs there or is known as too large.
  const aged = { id: "0a", name: "old.png", size: 9, at: "2026-01-01T00:00:00Z" } as BoardFile;
  assert.deepEqual(says([aged]), ["1 file is only here."]);
  assert.deepEqual(says([aged], {}, { isAlong: true }), ["1 file is on its way to the card on Trello."]);
  assert.deepEqual(says([aged], { going: 1 }, { isAlong: true, judged: act.since }), ["1 file is on its way to the card on Trello."]);
  assert.deepEqual(says([aged], { large: [{ name: "old.png", size: 9 }] }, { isAlong: true }), ["old.png is only here: it is too large for Trello."]);
  assert.deepEqual(says([aged], {}, { isAlong: true, held: "Ferry app goes on" }), ["1 file goes to the card on Trello once Ferry app goes on."]);
  assert.deepEqual(says([aged], {}, { isAlong: true, going: "off" }), ["1 file is only here."]);
  const [ours, theirs, old, fresh] = [file({ went: "6b35" }), file(there), file({ at: at(-900) }), file({ at: at(-0.5) })];
  assert.deepEqual([ours, theirs, old].map((one) => isOnCard(one)), [true, true, false]);
  assert.deepEqual(says([ours]), ["The file is on its card on Trello too."]);
  assert.deepEqual(says([ours, theirs]), ["All files of this work item are on its card on Trello too."]);
  assert.deepEqual(says([ours, file()], { going: 1 }), ["1 file is on its way to the card on Trello."]);
  assert.deepEqual(says([file(), file(), old, old], { going: 2 }), ["2 files are on their way to the card on Trello.", "2 files are only here."]);
  // One that was added a moment ago is on its way before the server says so, and one that waits for long is not.
  assert.deepEqual(says([fresh]), ["1 file is on its way to the card on Trello."]);
  assert.deepEqual(says([file()]), ["1 file is only here."]);
  const film = { name: "drone.mov", size: 18_000_000 };
  assert.deepEqual(says([ours, file(film)], { large: [film] }, { limit: 10_000_000 }), ["drone.mov is only here: it has 18 MB, and Trello takes files up to 10 MB on that card."]);
  assert.deepEqual(says([file({ ...film, at: at(-0.2) })], { large: [film] }), ["drone.mov is only here: it is too large for Trello."]);
  assert.deepEqual(says([file(film), file(film), file(film), file(film)], { large: [film, film, film, film] }), ["4 files are only here: they are too large for Trello."]);
  assert.equal(largeAt({ large: [film] }, undefined), "drone.mov is only here: it is too large for Trello.");
  assert.deepEqual(says([ours, theirs], { still: 1 }), ["All files of this work item are on its card on Trello too.", "1 file that was removed here is still on the card on Trello."]);
  assert.deepEqual(says([], { still: 2 }), ["2 files that were removed here are still on the card on Trello."]);
  assert.deepEqual(says([ours, file()], {}, { going: "off" }), ["1 file is only here."]);
  // The server went through them after it was added: it stays, for its name or because the card is archived.
  assert.deepEqual(says([file({ at: at(-0.5) })], {}, { judged: at(-0.4) }), ["1 file is only here."]);
  assert.deepEqual(says([file(), file({ at: at(-20) })], { going: 1 }, { judged: at(-30) }), ["2 files are on their way to the card on Trello."]);
  assert.deepEqual(says([file(), old], { going: 1 }, { judged: at(-30), held: "Ferry app goes on" }), ["1 file goes to the card on Trello once Ferry app goes on.", "1 file is only here."]);
  assert.deepEqual(says([file(), file()], {}, { held: "Ferry app is open again" }), ["2 files go to the card on Trello once Ferry app is open again."]);
  // One from a clock that is ahead is on its way where the server says so, and counts once.
  const ahead = file({ at: at(120) });
  assert.deepEqual(says([ahead], {}, { judged: at(-1) }), ["1 file is only here."]);
  assert.deepEqual(says([ahead, old], { going: 1 }, { judged: at(-1) }), ["1 file is on its way to the card on Trello.", "1 file is only here."]);
  // Somebody there took one off, and it is here all the same.
  assert.deepEqual(says([ours, file({ ...there, id: "2" })], { off: ["2"] }), ["1 file is only here."]);
  // Where nothing goes there, only what was removed here and hangs there still is said.
  assert.deepEqual(says([ours, file()], { still: 1 }, { going: undefined }), ["1 file that was removed here is still on the card on Trello."]);
});

test("the button says where a file is removed", () => {
  const [ours, board] = [file({ went: "6b35" }), { writes: act }];
  assert.deepEqual([removes(ours, board), removes(file(there), board), removes(file(), board), removes(ours, board, ["1"])], ["Remove it here and on Trello", "Remove it here", "Remove it", "Remove it"]);
  // Nothing goes there any more, or never did.
  assert.deepEqual([removes(ours, {}), removes(ours, undefined), removes(file(there), {})], ["Remove it here", "Remove it here", "Remove it here"]);
  assert.deepEqual([wentStays(), wentStays(1), wentStays(1230)], [undefined, "1 file that was put on a card from here stays there, also when somebody removes it here later.", "1,230 files that were put on cards from here stay there, also when somebody removes one here later."]);
});

test("a text that shows one by its address there shows the file that went", () => {
  const text = "![plan](https://trello.com/1/cards/6b34aa92b17fd20739d7ca01/attachments/6b34aa92b17fd20739d7ca02/download/plan.png)";
  assert.deepEqual([...shownIn([text], [{ id: "f1", went: "6b34aa92b17fd20739d7ca02" }, { id: "f2" }])], ["f1"]);
});

for (const name of BROWSERS) describe(`files that go to Trello, in ${name}`, () => {
  let browser: Browser;
  before(async () => void (browser = await KINDS[name].launch()));
  after(() => browser.close());

  const FILES: FilesCome = { is: "yes", files: 7, cards: 5, bytes: 465_000, here: 7, here_bytes: 465_000, room: 4_800_000_000, most: 25_000_000 };
  /** The board has come and what changes here goes there. */
  async function start(stands: Partial<BoardFollowed>, filesAreOn = true) {
    const on = await Session.start({ browser });
    const { switches } = on.server;
    for (const name of filesAreOn ? ["trello", "files"] : ["trello"]) switches.trials.set(`${TEAMS.ours} ${name}`, "everybody");
    switches.fileBytes = 25_000_000;
    Object.assign(switches, { look: "empty", owns: true });
    switches.brings.cards = 22;
    const page = await on.open(`trello?board=${THERE.id}`);
    await page.locator(".look").getByRole("button", { name: "Bring it here" }).click();
    await page.locator(".told").getByText("Ferry app is here").waitFor();
    switches.stands = stands;
    return { on, page };
  }
  const since = () => ({ by: "", since: new Date(Date.now() - 60 * 60_000).toISOString() });
  const its = (page: Page) => page.locator(".page.trello");
  const part = (page: Page) => its(page).locator(".files-come");

  test("an owner lets changes go there with the files, and stops the files alone", async () => {
    const { on, page } = await start({ files: { ...FILES } });
    try {
      const { switches } = on.server;
      await on.open("trello");
      await part(page).getByRole("switch", { name: /^Files come too/ }).waitFor();
      await its(page).getByRole("button", { name: "Let them go to Trello…" }).click();
      await dialog(page).getByText("What is moved, written, assigned or ended here from now on changes its card there too, and a file that is added here goes onto it. Everybody who can read Ferry app on Trello reads it", { exact: false }).waitFor();
      await dialog(page).getByText("and new work stays here. A work item that gets a card there takes all its files along. You can stop it at any time.", { exact: false }).waitFor();
      await dialog(page).getByRole("button", { name: "Let them go there" }).click();
      await part(page).getByRole("switch", { name: /^Files go both ways/ }).waitFor();
      assert.ok(switches.stands.files?.goes?.since, "the server was told that files go too");
      // Whoever puts a work item there reads that its files go along, and an owner who has all new work go there does too.
      await its(page).getByRole("switch", { name: /^New work goes there too/ }).click();
      await dialog(page).getByText("Everybody who can read Ferry app reads it, with its files, and what is written on it later.", { exact: false }).waitFor();
      await dialog(page).getByRole("button", { name: "Not now" }).click();
      const { whole } = [...on.board().held.values()].find(({ whole }) => !whole.kind && !whole.elsewhere && whole.state === "open")!;
      const { print } = on.board().files.put(Buffer.from("a note"));
      on.board().took({ items: [{ ...whole, files: ["a", "b"].map((id) => file({ id: id.repeat(16), name: `${id}.csv`, print })) }] });
      await on.open(`board/${whole.id}`);
      await panel(page).locator('[data-fact="Trello"]').getByRole("button").click();
      await page.getByRole("dialog", { name: `Where ${whole.number} goes` }).getByText("Its 2 files go onto the card too.", { exact: false }).waitFor();
      await on.open("trello");
      await its(page).getByText("changes its card there too, and a file that is added here goes onto it. Everybody who can read that board there reads it. You allowed it on", { exact: false }).waitFor();
      await part(page).getByRole("switch").click();
      await part(page).getByText("7 files are here and stay. Nothing new goes either way.").waitFor();
      await part(page).getByText("When files go both ways again, a work item that gets a card there takes all its files along, and everybody who can read Ferry app on Trello can open them.").waitFor();
      await its(page).getByText("changes its card there too, and everybody who can read that board there reads it.", { exact: false }).waitFor();
      await part(page).getByRole("switch").click();
      await part(page).getByText("What is attached there comes here, and what is added here goes there.", { exact: false }).waitFor();
      assert.ok(switches.stands.files?.goes?.since);
      // How many stay there is said before an owner ends the changes, and before they let go of the board.
      const says = "3 files that were put on cards from here stay there, also when somebody removes one here later.";
      switches.stands.went = 3;
      await on.open("trello");
      await its(page).getByRole("button", { name: "Stop sending changes…" }).click();
      await dialog(page).getByText(says).waitFor();
      await dialog(page).getByRole("button", { name: "Go on sending them" }).click();
      await its(page).getByRole("button", { name: /^Let go of/ }).click();
      await dialog(page).getByText(says).waitFor();
    } finally {
      await on.end();
    }
  });

  test("a yes from before files could go asks an owner once more, and nothing goes meanwhile", async () => {
    const { on, page } = await start({ writes: since(), files: { ...FILES, goes: {} } });
    try {
      await on.open("trello");
      await part(page).getByText("What is attached there later comes too. What is added here stays here.", { exact: false }).waitFor();
      await part(page).getByText("Files that are added here from now on can go there too, and a work item that gets a card there takes all its files along. Everybody who can read Ferry app on Trello can open them then.").waitFor();
      await part(page).getByRole("button", { name: "Let files go there too" }).click();
      await part(page).getByRole("switch", { name: /^Files go both ways/ }).waitFor();
      assert.equal(await part(page).getByRole("button").count(), 0);
      // Files have a yes of their own, which can be another owner's.
      const other = on.board().people.find(({ id, name }) => id !== on.server.switches.stands.files!.goes!.by && name)!;
      Object.assign(on.server.switches.stands.files!.goes!, { by: other.id });
      await on.open("trello");
      await its(page).getByText(/ allowed it on .*, and .+ allowed it for files on [A-Z][a-z]+ \d+(, \d+)?\.$/).waitFor();
      // With too many that wait to come, the switch is on for those that go, and the rest has a press of its own.
      Object.assign(on.server.switches.stands.files!, { is: "seen", here: 0, here_bytes: 0, room: 100_000 });
      await on.open("trello");
      assert.equal(await part(page).getByRole("switch", { name: /^Files go both ways/ }).isChecked(), true);
      await part(page).getByRole("button", { name: "Bring what fits" }).click();
      await until(() => on.server.switches.stands.files?.is === "yes", "they come");
      assert.ok(on.server.switches.stands.files?.goes?.since);
    } finally {
      await on.end();
    }
  });

  test("the switch of files names the board before it is pressed, and sends what it named", async () => {
    const { on, page } = await start({ writes: since(), files: { ...FILES, goes: {} } }, false);
    try {
      await on.open("people");
      const row = page.locator('[data-trial="files"]');
      await row.getByText("What is added to a work item from Ferry app goes onto its card on Trello too, where everybody who can read that board can open it. A work item that gets a card there takes all its files along.").waitFor();
      const sent = page.waitForRequest((one) => one.url().endsWith("/trial"));
      await row.getByRole("button", { name: "Everybody" }).click();
      assert.deepEqual((await sent).postDataJSON().goes_to, [THERE.id]);
      await until(() => on.server.switches.stands.files?.goes?.since !== undefined, "files go there");
    } finally {
      await on.end();
    }
  });

  test("a work item says what of its files is on the card, and its buttons where one is removed", async () => {
    const { on, page } = await start({ writes: since(), files: { ...FILES, goes: { ...since(), limit: 10_000_000 } } });
    try {
      const { whole } = [...on.board().held.values()].find(({ whole: { elsewhere, kind } }) => elsewhere && !kind)!;
      const print = on.board().files.put(Buffer.from("a note")).print;
      const one = (id: string, name: string, more: Partial<BoardFile> = {}) => file({ id: id.repeat(16), name, print, at: new Date(Date.now() - 30 * 60_000).toISOString(), ...more });
      const [went, came, film] = [one("a", "crossing.csv", { went: "6b35" }), one("b", "berths.csv", there), one("c", "drone.mov", { size: 18_000_000 })];
      on.board().took({ items: [{ ...whole, files: [went, came] }] });
      await on.open(`board/${whole.id}`);
      const all = panel(page).getByRole("region", { name: /^Files/ });
      await all.getByText("All files of this work item are on its card on Trello too.").waitFor();
      assert.equal(await all.getByRole("link", { name: "its card on Trello" }).getAttribute("href"), whole.elsewhere!.link);
      assert.equal(await all.getByRole("button", { name: "Remove crossing.csv here and on Trello" }).getAttribute("title"), "Remove it here and on Trello");
      assert.equal(await all.getByRole("button", { name: "Remove berths.csv here" }).getAttribute("title"), "Remove it here");
      Object.assign(on.server.switches.stands.files!.goes!, { items: [{ number: whole.number, large: [{ name: film.name, size: film.size }], still: 1 }] });
      on.board().took({ items: [{ ...whole, files: [went, film] }] });
      await all.getByText("drone.mov is only here: it has 18 MB, and Trello takes files up to 10 MB on that card.").waitFor();
      await all.getByText("1 file that was removed here is still on the card on Trello.").waitFor();
      assert.equal(await all.getByText(/^All files/).count(), 0);
      await on.open("trello");
      await its(page).getByRole("region", { name: "Does not go to Trello" }).getByText("drone.mov is only here", { exact: false }).waitFor();
    } finally {
      await on.end();
    }
  });
});
