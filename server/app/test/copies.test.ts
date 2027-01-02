// The work items that somebody copied from a space of Jira by a script before the space came (work item 836): the designer's words for what
// becomes of them, and the page with them.

import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser } from "playwright-core";
import { allHave, clearSaid, copiesRow, copiesSaid, differSaid, followNow, sameThen, severalSaid, wereCopies } from "../src/core/copies.ts";
import { arrived } from "../src/core/followed.ts";
import type { CopiesHere, UnclearCopy } from "../src/shapes.ts";
import { TEAMS } from "../standin/server.ts";
import { BROWSERS, dialog, KINDS, Session } from "./browser.ts";

const none: CopiesHere = { tied: 0, open: 0, first: "", tagged: false, notes: 0, done: 0, dropped: 0, opened: 0, roadmap: 0, others: 0, differ: [], several: [] };
const said = (is: Partial<CopiesHere>, releases?: "epics" | "versions") => copiesSaid({ ...none, ...is }, releases).map(({ what, then }) => `${what} ${then}`);
const unclear = (nth: number, numbers: number[] = [200 + nth]): UnclearCopy => ({ id: `1${nth}`, key: `KEY-${nth}`, title: `Made-up work ${nth}`, same: false, here: numbers.map((number) => ({ id: `c0c0${number}`, number, title: `Other work ${nth}` })) });

test("what becomes of copies is said in the designer's words, and nothing is said of none", () => {
  assert.deepEqual(said({}), []);
  assert.deepEqual(said({ tied: 12, open: 9, first: "KEY-41 Ferry times are wrong on Sundays", tagged: true, notes: 9, done: 2, dropped: 1, opened: 2, roadmap: 5, others: 2 }, "epics"), [
    "12 work items here are copies from this space. Each has its key at the front of its title, as in “KEY-41 Ferry times are wrong on Sundays”. Once you bring the space they follow Jira, and none comes twice. A copy without the key there is not recognised, and its work item comes as a new one.",
    "Jira’s words take the place of yours: title, text, list and person are then as they are in Jira. Where a copy was made without its text, the text comes too. The title and the text from before stay in the history of each.",
    "What stays: the comments, the tags, the place under a roadmap item, and the number. Jira’s tags are added to yours, and only the tag “jira” goes. Each is called by its key then, and its number goes on finding it.",
    "9 comments from Jira are on them already, and do not come again.",
    "3 of them were finished in Jira, and end here at once: 2 as done and one as dropped. Only their titles become Jira’s, and their texts stay as they are here.",
    "2 of them have ended here, but go on in Jira. They are open again then.",
    "5 roadmap items were made from epics. They stay as they are, and your team can end them. The epics themselves come as releases.",
    "2 more copies have no work item that can come. They stay as they are here, and do not follow Jira.",
  ]);
  assert.deepEqual(said({ tied: 1, open: 1, first: "KEY-41 Ferry times", notes: 1, done: 1, opened: 1, roadmap: 1, others: 1 }, "versions"), [
    "One work item here is a copy from this space. It has its key at the front of its title: “KEY-41 Ferry times”. Once you bring the space it follows Jira, and does not come twice. A copy without the key there is not recognised, and its work item comes as a new one.",
    "Jira’s words take the place of yours: title, text, list and person are then as they are in Jira. If it was made without its text, the text comes too. The title and the text from before stay in its history.",
    "What stays: the comments, the tags, the place under a roadmap item, and the number. Jira’s tags are added to yours. It is called by its key then, and its number goes on finding it.",
    "One comment from Jira is on them already, and does not come again.",
    "One of them was finished in Jira, and ends here at once, as done. Only its title becomes Jira’s, and its text stays as it is here.",
    "One of them has ended here, but goes on in Jira. It is open again then.",
    "One roadmap item was made from an epic. It stays as it is, and your team can end it.",
    "One more copy has no work item that can come. It stays as it is here, and does not follow Jira.",
  ]);
  assert.deepEqual(said({ dropped: 3, tied: 3, first: "KEY-1 A" }).at(-1), "3 of them were finished in Jira, and end here at once, as dropped. Only their titles become Jira’s, and their texts stay as they are here.");
});

test("those that are not clear, and those that are since, each read as one and as more", () => {
  const as = ({ what, then }: { what: string; then: string }) => `${what} ${then}`;
  assert.equal(as(differSaid(12, false)), "12 copies have another title than in Jira. Tick those that are the same work: they follow Jira too, and the titles there take the place of yours. For the others nothing changes here, and their work items stay in Jira.");
  assert.ok(as(differSaid(12, true)).endsWith("For the others nothing changes."));
  assert.equal(as(differSaid(1, false)), "One copy has another title than in Jira. Tick it if it is the same work: it follows Jira too, and the title there takes the place of yours. If not, nothing changes here, and its work item stays in Jira.");
  assert.equal(as(severalSaid(3)), "3 work items have more than one copy here, and we cannot tell which one is theirs. They stay in Jira, because as new ones they would be here twice.");
  assert.equal(as(severalSaid(1)), "One work item has more than one copy here, and we cannot tell which one is its own. It stays in Jira, because as a new one it would be here twice.");
  assert.deepEqual([allHave(2), allHave(3)], ["here both have this key.", "here all have this key."]);
  assert.deepEqual([clearSaid(2, true), clearSaid(1, true), clearSaid(2, false), clearSaid(1, false)].map(as), [
    "2 work items are clear now. Look again, and they follow Jira.", "One work item is clear now. Look again, and it follows Jira.",
    "2 work items are clear now. They follow Jira once an owner looks again.", "One work item is clear now. It follows Jira once an owner looks again.",
  ]);
  assert.deepEqual([0, 1, 2].map(followNow), ["Nothing is clear yet, so nothing has changed.", "One more follows Jira now.", "2 more follow Jira now."]);
});

test("the row on the page counts those that are not clear, and only without one those that are", () => {
  assert.equal(copiesRow(), undefined);
  assert.equal(copiesRow({ clear: 0 }), undefined);
  assert.deepEqual(copiesRow({ differ: [unclear(1)], several: [unclear(2), unclear(3)], clear: 4 }), { title: "3 work items whose copy here is not clear", says: "They stay in Jira, because as new ones they would be here twice." });
  assert.deepEqual(copiesRow({ clear: 2 }), { title: "2 work items whose copy here is clear now", says: "They follow Jira once an owner looks again." });
});

test("how many were copies is said once the space came and on its page", () => {
  const space = (copied?: number) => ({ key: "KEY-1", for_some: 0, hidden: 0, ...(copied !== undefined && { copied }) });
  assert.equal(arrived({ name: "Ferry app", cards: 42, tool: "jira", space: space(12) }, 0), "Ferry app is here, with 42 work items. 12 of them were copies here before, and follow Jira now.");
  assert.equal(arrived({ name: "Ferry app", cards: 42, tool: "jira", space: space(1) }, 0), "Ferry app is here, with 42 work items. One of them was a copy here before, and follows Jira now.");
  assert.deepEqual([wereCopies({ space: space() }), wereCopies({ space: space(0) }), wereCopies({ space: space(12) })], ["", "", " 12 of them were copies here before."]);
});

test("a tick is added and taken off, and all of them at once", () => {
  const [all, one, two] = [[unclear(1), unclear(2)], { 11: "Other work 1" }, { 12: "Other work 2" }];
  assert.deepEqual(sameThen({}, all, "11"), { same: one });
  assert.deepEqual(sameThen({ same: { ...one, ...two }, files: true }, all, "11"), { same: two, files: true });
  assert.deepEqual([sameThen({}, all, "all"), sameThen({ same: one }, all, "none")], [{ same: { ...one, ...two } }, { same: {} }]);
  // A word about a copy that has another title by now is none: the box is empty, and one press ticks it.
  assert.deepEqual(sameThen({ same: { 11: "What it was called" } }, all, "11"), { same: one });
});

for (const name of BROWSERS) describe(`copies from before a space came, in ${name}`, () => {
  let browser: Browser;
  before(async () => (browser = await KINDS[name].launch()));
  after(() => browser.close());

  const FERRY = { id: "10041", key: "FERRY", name: "Ferry app" };
  const copies: CopiesHere = { ...none, tied: 4, open: 3, first: "FERRY-41 Ferry times are wrong", notes: 2, done: 1, differ: [1, 2, 3, 4, 5, 6, 7].map((nth) => unclear(nth)), several: [unclear(8, [214, 230]), unclear(9, [215, 231, 232])] };
  async function start(is: Partial<CopiesHere> | undefined) {
    const on = await Session.start({ browser });
    on.server.switches.trials.set(`${TEAMS.ours} jira`, "everybody");
    Object.assign(on.server.switches, { jira: { key: "FERRY", space: FERRY }, owns: true, spaceLook: "versions", ...(is && { copies: { ...copies, ...is } }) });
    return { on, page: await on.open(`jira?board=${FERRY.id}`), switches: on.server.switches };
  }

  test("the owner ticks those that are the same work before the space comes", async () => {
    const { on, page, switches } = await start({});
    try {
      const its = page.locator(".look section", { has: page.getByRole("heading", { name: "Copies that are here already" }) });
      await its.getByText("4 work items here are copies from this space.").waitFor();
      // The line over the board counts them, and none of them stays as it is.
      await page.getByText("7 work items and 10 versions. 3 of the work items are here already.").waitFor();
      assert.equal(await page.getByText(/here already, and stays? as/).count(), 0);
      const boxes = its.getByRole("checkbox");
      assert.equal(await boxes.count(), 5);
      assert.equal(await its.getByRole("checkbox", { checked: true }).count(), 0);
      await its.getByText("Here 201 is called “Other work 1”.").waitFor();
      await its.getByText("214 and 230 here both have this key.").waitFor();
      await its.getByText("215, 231 and 232 here all have this key.").waitFor();
      const opens = its.getByRole("link", { name: "201" });
      assert.match((await opens.getAttribute("href"))!, /\/board\/c0c0201$/);
      assert.equal(await opens.getAttribute("target"), "_blank");
      await its.getByText("KEY-2 Made-up work 2").click();
      await its.getByRole("checkbox", { checked: true }).waitFor();
      await its.getByRole("button", { name: "Tick all 7" }).click();
      await its.getByRole("button", { name: "Tick none" }).waitFor();
      assert.equal(await its.getByRole("checkbox", { checked: true }).count(), 7);
      await its.getByText("KEY-7 Made-up work 7").click();
      await its.getByRole("button", { name: "Tick all 7" }).waitFor();

      // It is read anew, and what was ticked stays.
      const had = switches.spaceAsks.length;
      await its.getByRole("button", { name: "Look again" }).click();
      await page.waitForFunction(() => document.querySelector(".look [aria-busy=true]") === null);
      await its.getByRole("button", { name: "Look again", disabled: false }).waitFor();
      assert.ok(switches.spaceAsks.slice(had).some((asks) => "boards" in asks));
      assert.equal(await its.getByRole("checkbox", { checked: true }).count(), 6);
      await page.getByRole("button", { name: "Bring it here" }).click();
      await page.waitForURL(/\/board$/);
      assert.deepEqual(switches.spaceAsks.at(-1)!.answers?.same, Object.fromEntries([1, 2, 3, 4, 5, 6].map((nth) => [`1${nth}`, `Other work ${nth}`])));
    } finally {
      await on.end();
    }
  });

  test("a space that nobody copied shows nothing of it", async () => {
    const { on, page } = await start(undefined);
    try {
      await page.getByRole("heading", { name: "What is different here" }).waitFor();
      assert.equal(await page.getByRole("heading", { name: "Copies that are here already" }).count(), 0);
    } finally {
      await on.end();
    }
  });

  test("on the page those that did not come are shown, and an owner lets them follow", async () => {
    const { on, page, switches } = await start({});
    try {
      await page.getByRole("button", { name: "Bring it here" }).click();
      await page.locator(".told").getByText("Ferry app is here").waitFor();
      const space = { key: "FERRY-41", for_some: 0, hidden: 0, copied: 4 };
      switches.stands = { space: { ...space, copies: { differ: copies.differ.slice(0, 2), several: copies.several } } };
      await on.open("jira");
      const its = page.locator(".page.trello");
      await its.getByText("4 of them were copies here before.").waitFor();
      await its.getByText("4 work items whose copy here is not clear").waitFor();
      await its.getByRole("button", { name: "See which…" }).click();
      const lets = dialog(page).getByRole("button", { name: /^Let \d+ follow Jira$/ });
      assert.equal(await lets.getAttribute("aria-disabled"), "true");
      await dialog(page).getByText("KEY-1 Made-up work 1").click();
      switches.reading = 1;
      await dialog(page).getByRole("button", { name: "Let 1 follow Jira" }).click();
      await dialog(page).getByText("One more follows Jira now.").waitFor();
      await dialog(page).getByText("One copy has another title than in Jira.").waitFor();
      assert.deepEqual(switches.copiesAsked, [["11"]]);
      await dialog(page).getByRole("button", { name: "Look again" }).click();
      await dialog(page).getByText("Nothing is clear yet, so nothing has changed.").waitFor();

      // Paused, or not to be opened: an owner reads why there is nothing to press.
      const stands = switches.stands;
      for (const [is, says] of [[{ paused: { by: on.board().people[0]!.id, since: new Date().toISOString() } }, "The space is paused. Once it goes on, you can settle this here."], [{ held: "gone" }, "Brigade cannot open the space now. Once you have brought it back, you can settle this here."]] as const) {
        switches.stands = { ...stands, ...is };
        await on.open("jira");
        await its.getByRole("button", { name: "See which…" }).click();
        await dialog(page).getByText(says).waitFor();
        await dialog(page).getByText("KEY-2 Made-up work 2").waitFor();
        assert.deepEqual([await dialog(page).getByRole("checkbox").count(), await dialog(page).getByRole("button").allInnerTexts()], [0, ["Close"]]);
      }

      // Clear by now: the button stands once, and the last press leaves the window with what it did.
      switches.stands = { space: { ...space, copies: { clear: 2 } } };
      await on.open("jira");
      await its.getByText("2 work items whose copy here is clear now").waitFor();
      await its.getByRole("button", { name: "See which…" }).click();
      assert.equal(await dialog(page).getByRole("button", { name: "Look again" }).count(), 1);
      await dialog(page).getByRole("button", { name: "Look again" }).click();
      await dialog(page).getByText("2 more follow Jira now.").waitFor();
      await dialog(page).getByRole("button", { name: "Close" }).click();
      await its.getByText("whose copy here is").waitFor({ state: "detached" });
    } finally {
      await on.end();
    }
  });
});
