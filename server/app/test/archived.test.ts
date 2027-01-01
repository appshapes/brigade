// The archived cards of a Trello board (work item 768): what is said of them before, while and after they come, and that an owner has them brought.

import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Page } from "playwright-core";
import { archivedAsked, archivedSaid, isArchived, ofArchived } from "../src/core/archived.ts";
import { heardFollowed, isBringingArchived, isNotBringingArchived, LATER, nextIn, SOON } from "../src/core/followed.ts";
import { Failed } from "../src/core/ask.ts";
import type { ArchivedCards, BoardFollowed, FollowedAnswer } from "../src/shapes.ts";
import { TEAMS, THERE } from "../standin/server.ts";
import { BROWSERS, dialog, KINDS, looksAgain, Session, stopsTheClock } from "./browser.ts";

const board = (archived?: ArchivedCards, more: Partial<BoardFollowed> = {}): BoardFollowed =>
  ({ id: "b", name: "Ferry app", link: "", by: "p", since: "2026-12-30T10:00:00Z", is: "here", cards: 22, ...(archived && { archived }), ...more });
const said = (archived: ArchivedCards, isYours = true, more: Partial<BoardFollowed> = {}) => {
  const { title, says } = archivedSaid(board(archived, more), isYours);
  return `${title}. ${says}`;
};

test("what is said of the archived cards is true of one and of many", () => {
  assert.equal(isArchived(board()), false);
  assert.equal(isArchived(board({ here: 27, there: 0, can_come: 0 })), false);
  assert.equal(said({ here: 0, there: 27, can_come: 27 }), "27 archived cards. They were archived before they could come here, and stay on Trello.");
  assert.equal(said({ here: 0, there: 27, can_come: 27 }, false), "27 archived cards. They were archived before they could come here, and stay on Trello. An owner of the team can bring them.");
  assert.equal(said({ here: 0, there: 1, can_come: 1 }, false), "1 archived card. It was archived before it could come here, and stays on Trello. An owner of the team can bring it.");
  assert.equal(said({ here: 27, there: 1, can_come: 1 }), "1 archived card. It was archived before it could come here, and stays on Trello.");
  assert.equal(said({ here: 5000, there: 2412, can_come: 0, stays: "most" }), "2,412 archived cards. The 5,000 that changed last are here. These stay on Trello.");
  assert.equal(said({ here: 0, there: 1, can_come: 0, stays: "room" }), "1 archived card. It stays on Trello. The room that is left on the board here is kept for new work.");
  // Some could not be read. One that was archived there since is not one of them.
  const came = { by: "p", at: "2026-12-30T12:00:00Z", of: 27, items: 25, unread: 2 };
  assert.equal(said({ here: 25, there: 2, can_come: 2, came }), "2 archived cards. They could not be read, and stay on Trello.");
  assert.equal(said({ here: 26, there: 1, can_come: 1, came }), "1 archived card. It could not be read, and stays on Trello.");
  assert.match(said({ here: 25, there: 3, can_come: 3, came }), /^3 archived cards\. They were archived before/);
  assert.equal(archivedSaid(board({ here: 0, there: 27, can_come: 27 }), true, false).title, "27 archived cards of Ferry app");
});

test("while they come it is said how many are here, and why no more come", () => {
  const comes = (held?: string, more?: Partial<BoardFollowed>, isYours = true) => said({ here: 12, there: 15, can_come: 15, comes: { cards: 12, of: 27, ...(held && { held: held as "hour" }) } }, isYours, more);
  const far = "27 archived cards are on their way. 12 of 27 are here.";
  assert.equal(comes(), `${far} The rest comes by itself, also when you close this page.`);
  assert.equal(comes(undefined, {}, false), `${far} The rest comes by itself.`);
  assert.equal(comes("hour"), `${far} A great deal has come in the last hour. The rest comes by itself within the next one.`);
  assert.equal(comes("down"), `${far} Trello does not answer at the moment. It is tried again by itself.`);
  // To let go of the whole board is no way out for these.
  assert.equal(comes("too_large"), `${far} There is more on that board than Brigade can read.`);
  assert.equal(comes(undefined, { paused: { by: "p", since: "2026-12-30T10:00:00Z" } }), `${far} The rest comes once Ferry app goes on.`);
  assert.equal(said({ here: 0, there: 1, can_come: 1, comes: { cards: 0, of: 1 } }), "1 archived card is on its way. 0 of 1 is here. The rest comes by itself, also when you close this page.");
});

test("the owner is asked with how many come, how many stay and why", () => {
  const all = archivedAsked(board({ here: 0, there: 27, can_come: 27 }), "harbour");
  assert.equal(all.comes, "27 cards come, each with its text and its comments. They are work that has ended, so the lists of open work stay as they are. Everybody in harbour can read them then, by search and on the board under Ended.");
  assert.deepEqual([all.stays, all.yes, all.not], [undefined, "Bring 27 cards", "Leave them there"]);
  assert.deepEqual(archivedAsked(board({ here: 0, there: 7412, can_come: 5000, stays: "most" }), "harbour").stays, ["The 2,412 that changed longest ago stay on Trello.", "At most 5,000 archived cards of a board can come."]);
  assert.deepEqual(archivedAsked(board({ here: 0, there: 28, can_come: 27, stays: "room" }), "harbour").stays, ["The one that changed longest ago stays on Trello.", "The room that is left on the board here is kept for new work."]);
  const one = archivedAsked(board({ here: 0, there: 1, can_come: 1 }), "harbour");
  assert.deepEqual([one.asks, one.yes, one.not], ["Bring the archived card of Ferry app too?", "Bring one card", "Leave it there"]);
  assert.match(one.after, /Once here, it stays, also if you let go of Ferry app\./);
  const of = (here: number, cards: number) => ofArchived(board({ here, there: 0, can_come: 0 }, { cards }));
  assert.deepEqual([of(0, 22), of(1, 23), of(5000, 5022), of(1, 1)], ["", ", one of them from an archived card", ", 5,000 of them from archived cards", ", an archived card"]);
});

test("whoever pressed is told once they are here, and nobody else", () => {
  const answer = (archived: ArchivedCards): FollowedAnswer => ({ workspace: "", now: new Date().toISOString(), boards: [board(archived)], let_go: 0 });
  const came = (items: number, at = "2026-12-30T12:00:00Z"): ArchivedCards => ({ here: items, there: 0, can_come: 0, came: { by: "p", at, of: items || 2, items } });
  assert.deepEqual(heardFollowed("a", answer(came(27))), []);
  // One more, later: what came before is not told again.
  isBringingArchived("a", board({ ...came(27), there: 1, can_come: 1 }));
  assert.deepEqual(heardFollowed("a", answer({ ...came(27), comes: { cards: 0, of: 1 } })), []);
  assert.deepEqual(heardFollowed("a", answer(came(1, "2026-12-30T13:00:00Z"))), ["1 archived card of Ferry app is here. It is on the board under Ended."]);
  assert.deepEqual(heardFollowed("a", answer(came(1, "2026-12-30T13:00:00Z"))), []);
  isBringingArchived("a", board({ here: 1, there: 1, can_come: 1 }));
  assert.deepEqual(heardFollowed("a", answer(came(0))), ["None of the archived cards of Ferry app came. They were deleted on Trello, or could not be read."]);
  isBringingArchived("a", board({ here: 1, there: 1, can_come: 1 }));
  assert.deepEqual(heardFollowed("a", answer({ here: 1, there: 1, can_come: 1, came: { by: "p", at: "2026-12-30T14:00:00Z", of: 1, items: 0, unread: 1 } })), ["The archived card of Ferry app did not come. It was deleted on Trello, or could not be read."]);
  isBringingArchived("b", board({ here: 0, there: 27, can_come: 27 }));
  isNotBringingArchived("b", "b", new Failed({ code: "conflict", message: "", retryable: false, details: { reason: "other_number" } }));
  assert.deepEqual(heardFollowed("b", answer(came(27))), []);
  // It is asked for often while they come, and no more than of any board while they wait.
  const comes = (held?: "hour", more = {}) => ({ ...answer({ here: 0, there: 2, can_come: 2, comes: { cards: 0, of: 2, ...(held && { held }) } }), ...more });
  assert.equal(nextIn(comes(), true, 0), SOON);
  assert.ok(nextIn(comes("hour"), true, 0) > SOON);
  assert.equal(nextIn(answer({ here: 0, there: 2, can_come: 2 }), true, 0), LATER);
});

for (const name of BROWSERS) describe(`the archived cards of a Trello board, in ${name}`, () => {
  let browser: Browser;
  before(async () => void (browser = await KINDS[name].launch()));
  after(() => browser.close());

  async function start(archived: ArchivedCards, owns = true) {
    const on = await Session.start({ browser });
    on.server.switches.trials.set(`${TEAMS.ours} trello`, "everybody");
    Object.assign(on.server.switches, { look: "empty", owns: true });
    on.server.switches.brings.cards = 22;
    on.server.switches.stands = { archived };
    const page = await on.open(`trello?board=${THERE.id}`);
    await page.locator(".look").getByRole("button", { name: "Bring it here" }).click();
    await page.locator(".told").getByText("Ferry app is here").waitFor();
    on.server.switches.owns = owns;
    await on.open("trello");
    return { on, page };
  }
  const line = (page: Page) => page.locator(".page.trello .archived");
  const asks = (page: Page) => line(page).getByRole("button", { name: "Bring them too…" });

  test("an owner has them come, is asked first, and is told when they are here", async () => {
    const { on, page } = await start({ here: 0, there: 27, can_come: 27 });
    try {
      const { switches, asked } = on.server;
      const times = () => asked.get("bring-archived") ?? 0;
      await page.getByRole("region", { name: "What did not come" }).getByText("27 archived cards").waitFor();
      // By the key: a press gives a button no focus in Safari.
      await asks(page).press("Enter");
      // Whoever only presses Enter leaves them there, and goes on where they were.
      await dialog(page).getByText("27 cards come, each with its text and its comments.").waitFor();
      await page.keyboard.press("Enter");
      await dialog(page).waitFor({ state: "detached" });
      assert.equal(times(), 0);
      assert.equal(await page.evaluate(() => document.activeElement?.textContent), "Bring them too…");

      // Another number by now: nothing comes, and the window has the new one.
      await asks(page).press("Enter");
      await dialog(page).getByRole("button", { name: "Bring 27 cards" }).waitFor();
      switches.stands = { archived: { here: 0, there: 28, can_come: 28 } };
      await dialog(page).getByRole("button", { name: "Bring 27 cards" }).click();
      await dialog(page).getByRole("alert").getByText("Nothing has come yet.").waitFor();
      await dialog(page).getByRole("button", { name: "Bring 28 cards" }).click();
      await dialog(page).waitFor({ state: "detached" });
      await line(page).getByText("28 archived cards are on their way").waitFor();
      assert.equal(await line(page).getByRole("button").count(), 0);
      assert.equal(times(), 2);
      // The button went with the press: whoever uses keys goes on at the line, not at the top of the page.
      await page.waitForFunction(() => document.activeElement?.closest(".archived"));
      await page.getByRole("heading", { name: "Ferry app is in step" }).waitFor();

      switches.stands = { archived: { here: 28, there: 0, can_come: 0, came: { by: on.board().people[0]!.id, at: new Date().toISOString(), of: 28, items: 28 } } };
      await page.locator(".told").getByText("28 archived cards of Ferry app are here. They are on the board under Ended.").waitFor();
      await line(page).waitFor({ state: "detached" });
      // The line that had the focus is gone.
      assert.equal(await page.evaluate(() => document.activeElement?.tagName), "H1");
      await page.getByText(/ 50 work items are from it, 28 of them from archived cards\.( |$)/).waitFor();
    } finally {
      await on.end();
    }
  });

  test("a member reads of them, and nobody has them come while the board is paused", async () => {
    const { on, page } = await start({ here: 0, there: 27, can_come: 27 }, false);
    try {
      await line(page).getByText("An owner of the team can bring them.").waitFor();
      assert.equal(await line(page).getByRole("button").count(), 0);
      on.server.switches.owns = true;
      await stopsTheClock(page);
      await on.open("trello");
      await asks(page).click();
      await dialog(page).waitFor();
      // Somebody pauses it in another tab, which this page hears at its next look: the question goes with the button.
      on.server.switches.stands = { ...on.server.switches.stands, paused: { by: on.board().people[0]!.id, since: new Date().toISOString() } };
      await looksAgain(page);
      await dialog(page).waitFor({ state: "detached" });
      assert.equal(await line(page).getByRole("button").count(), 0);
    } finally {
      await on.end();
    }
  });
});
