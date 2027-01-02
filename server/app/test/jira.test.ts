// The page Jira (work item 834): what a space is called that is here, and how it stands, is paused and is let go of.

import assert from "node:assert/strict";
import { after, before, describe, test } from "node:test";
import type { Browser, Page } from "playwright-core";
import { archivedAsked, archivedSaid, ofArchived } from "../src/core/archived.ts";
import { arrived, happened, howFar, stopsBy, toolOf } from "../src/core/followed.ts";
import { apartName, apartSaid, barSaid, cameSaid, goesSaid, isCut, numbersSaid, standsOf, stayed } from "../src/core/in-step.ts";
import { differences, tellsOf } from "../src/core/look.ts";
import type { ApartFrom, BoardFollowed, LeftThere } from "../src/shapes.ts";
import { TEAMS } from "../standin/server.ts";
import { BROWSERS, dialog, KINDS, Session } from "./browser.ts";
import { withEachLetters } from "./letters.ts";

const NOW = "2027-01-01T12:00:00Z";
const space = (is: Partial<BoardFollowed> = {}): BoardFollowed => ({ tool: "jira", id: "10041", name: "Ferry app", link: "", by: "", since: NOW, is: "here", cards: 22, space: { key: "FERRY-41", for_some: 0, hidden: 0 }, ...is });
const left = (why: LeftThere["why"], is: Partial<LeftThere> = {}): LeftThere => ({ why, board: "Ferry app", count: 2, ...is });

test("what does not come whole is named by its key in Jira, also where a copy has a number of its own here", () => {
  const said = (why: LeftThere["why"]) => differences({ tool: "Jira", boards: [], left: [left(why, { card: 212, key: "FERRY-41", count: 360 })], key: "FERRY-7" }).map(({ then }) => then).join(" ");
  for (const why of ["long_title", "long_text", "too_many_labels", "unread", "old_comments"] as const) {
    assert.match(said(why), /FERRY-41\b/, why);
    assert.doesNotMatch(said(why), /212/, why);
  }
  assert.match(differences({ tool: "Trello", boards: [], left: [left("long_title", { card: 212, count: 360 })] })[0]!.then, /^Card 212 /);
});

test("no sentence about a space of Jira speaks of Trello, of a card or of an archive", () => {
  const t = tellsOf(space());
  const at = Date.parse(NOW);
  const held = ["gone", "added_again", "lists_changed", "closed", "no_room", "too_large", "no_account", "refused", "busy", "late", "down", "hour", "of tomorrow"] as const;
  const finished = [1, 12].flatMap((n) => [
    { here: 0, there: n, can_come: n }, { here: n, there: 0, can_come: 0 }, { here: 5000, there: n, can_come: 0, stays: "most" as const }, { here: 3, there: n, can_come: 0, stays: "room" as const },
    { here: 0, there: n, can_come: n, comes: { cards: 1, of: n } }, { here: 1, there: n, can_come: n, came: { by: "", at: NOW, of: n, items: 1, unread: n } },
  ]);
  const apart = (what: ApartFrom["what"], is: Partial<ApartFrom> = {}): ApartFrom => ({ id: "", number: 41, title: "", here: "Doing", there: "To do", state: "open", what, ...is });
  const reasons = ["password", "long_text", "long_ticks", "too_many_labels", "missing_labels", "link_password", "odd_links", "old_comments", "missing_comments", "unassigned", "comments_no_person", "comments_for_some", "files"] as const;
  const ofAll = ["unassigned", "comments_no_person", "comments_for_some", "files"] as const;
  const said = [
    ...held.flatMap((why) => [Object.values(stopsBy(space({ is: "arriving", held: why })) ?? {}), standsOf(space({ held: why, read: "2027-01-01T11:00:00Z" }), { now: NOW }, at).says]),
    ...[{}, { read: NOW }, { read: NOW, back: { at: NOW, cards: 3 } }, { read: "2027-01-01T11:59:00Z", went_on: NOW }, { paused: { by: "", since: NOW } }].map((is) => standsOf(space(is), { now: NOW }, at).says),
    barSaid(space({ cut: { is: "of tomorrow", since: NOW } }), at),
    ...["taken_off", "added_again", "way_lost"].flatMap((is) => [true, false].map((isYours) => [barSaid(space({ cut: { is, since: NOW } }), at), Object.values(standsOf(space({ cut: { is, since: NOW } }), { now: NOW }, at, undefined, isYours))])),
    ...finished.flatMap((archived) => [Object.values(archivedSaid(space({ archived }), true)), Object.values(archivedSaid(space({ archived }), false)), Object.values(archivedAsked(space({ archived }), "harbour")), ofArchived(space({ archived }))]),
    ...[0, 1, 12].map((n) => arrived(space(), n)), howFar(space({ of: 30 })), ...["came", "came_again", "archived", "let_go"].map((is) => happened({ is, items: 3, tool: "jira" })),
    apartName([apart(["list"])], t), apartName([apart(["text"])], t), apartSaid(apart(["list"]), t), apartSaid(apart(["ended"], { there: "" }), t), apartSaid(apart(["release", "no_release"]), t),
    goesSaid(3, "Mira Lund", "Sam", undefined, false, false, t), goesSaid(3, "Mira Lund", "Sam", "Dana", false, false, t),
    ...["changed in Jira", "created in To do", "moved to Review", "commented", "ended: done"].map((what) => cameSaid({ what, theirs: { tool: "jira" } })),
    numbersSaid([10_001], true, t), numbersSaid([10_001], false, t), numbersSaid([10_001, 20_001], true, t),
    ...[...reasons.map((why) => left(why, { card: 41, title: "Show the departures", name: "Kim Ortiz" })), ...ofAll.map((why) => left(why, { name: "Kim Ortiz" }))].map((one) => stayed([one], undefined, space()).map(({ title, says }) => [title, says])),
    ...[...reasons, "too_many_cards", "too_many_links", "long_title", "too_many_on_card", "unread"].map((why) => differences({ tool: "Jira", boards: [], left: [left(why as LeftThere["why"], { card: 41, title: "Show the departures", name: "Kim Ortiz" })], key: "FERRY-41" }).map((one) => Object.values(one))),
  ].flat(3).filter((one) => typeof one === "string");
  assert.ok(said.length > 120, `${said.length} sentences`);
  for (const one of said) assert.doesNotMatch(one, /Trello|\bcards?\b|archive|on Jira|undefined/i);
  assert.ok(said.includes("Ferry app has more work items than there is room for here."));
  assert.ok(said.includes("on a work item that has more than 50. A work item takes up to 50, so they stay in Jira."));
});

// Why Brigade cannot open it nobody knows, and the page lays it at nobody's door. It waits for an owner, because whoever closed it may have meant it.
test("a space that Brigade cannot open any more, or can again, says so and what an owner can do", () => {
  const at = Date.parse(NOW);
  const of = (is: string, isYours: boolean) => {
    const { title, says, back } = standsOf(space({ cut: { is, since: "2027-01-01T11:10:00Z" } }), { now: NOW }, at, undefined, isYours);
    return [title.replace(/\d+:\d\d.[AP]M/, "2:10 AM"), says, back];
  };
  const asItWas = "Everything is here as it was then, and can be worked on.";
  assert.deepEqual(of("taken_off", true), ["Brigade cannot open Ferry app any more since 2:10 AM", `We see only that, and not why. ${asItWas} If the space is still there, let Brigade into it in Jira again and bring it back here. Or let go of it.`, true]);
  assert.deepEqual(of("taken_off", false), ["Brigade cannot open Ferry app any more since 2:10 AM", `We see only that, and not why. ${asItWas} An owner of your team can see to it.`, true]);
  assert.deepEqual(of("added_again", true), ["Brigade can open Ferry app again", `For a while it could not. Somebody may have meant that, so nothing more comes before you bring it back, with a new code. ${asItWas}`, true]);
  assert.equal(of("added_again", false)[1], `For a while it could not. Somebody may have meant that, so nothing more comes before an owner of your team brings it back. ${asItWas}`);
  const bar = (is: string) => barSaid(space({ cut: { is, since: "2027-01-01T11:10:00Z" } }), at).join(" ").replace(/\d+:\d\d.[AP]M/, "2:10 AM");
  assert.equal(bar("taken_off"), "Brigade cannot open Ferry app in Jira any more since 2:10 AM. Bring it back, or let go of the space here.");
  assert.equal(bar("added_again"), "Brigade can open Ferry app in Jira again. Bring it back, or let go of the space here.");
  // The server lost how it is read. No code brings that back, so there is no button for it.
  const lost = "This server went back to an older version for a while, and lost how to read this space.";
  assert.deepEqual(of("way_lost", true), ["Ferry app is not read any more", `${lost} ${asItWas} Let go of the space, then bring it again from this page. Its work is recognised, and nothing comes twice. In the look you say once more where each list goes, and what is done and what is dropped in Jira.`, undefined]);
  assert.deepEqual(of("way_lost", false), ["Ferry app is not read any more", `${lost} ${asItWas} An owner of your team can see to it.`, undefined]);
  assert.equal(bar("way_lost"), "Ferry app is not read from Jira any more. Let go of the space here, and bring it again.");
  // A space is asked for in a pause too, so the page says it then as well: it does not go on by the press that ends the pause.
  const paused = space({ cut: { is: "added_again", since: "2027-01-01T11:10:00Z" }, paused: { by: "c1", since: "2027-01-01T11:00:00Z" } });
  assert.deepEqual([standsOf(paused, { now: NOW }, at).title, isCut(paused)], ["Brigade can open Ferry app again", true]);
  const gone = standsOf(space({ held: "gone", read: "2027-01-01T11:00:00Z" }), { now: NOW }, at);
  assert.deepEqual([gone.is, gone.says], ["behind", "Brigade cannot open that space in Jira any more. We see only that, and not why."]);
});

test("what is finished there still is said without a word that it is all of it, and of one in its own words", () => {
  const came = (finished: number) => arrived({ name: "Ferry app", cards: 7, tool: "jira" }, finished);
  assert.equal(came(0), "Ferry app is here, with 7 work items.");
  assert.equal(came(1), "Ferry app is here, with 7 work items. One finished work item is in Jira still.");
  assert.equal(came(3), "Ferry app is here, with 7 work items. 3 finished work items are in Jira still.");
  const comes = (of: number) => archivedSaid(space({ archived: { here: 0, there: of, can_come: of, comes: { cards: 0, of } } }), true).title;
  assert.deepEqual([comes(1), comes(12)], ["One finished work item is on its way", "12 finished work items are on their way"]);
  assert.equal(happened({ is: "archived", items: 12, tool: "jira" }), "brought its finished work too · 12 work items");
});

test("a board with no tool is one of Trello, and so is a team that follows nothing", () => {
  assert.deepEqual([toolOf(undefined), toolOf({ boards: [] }), toolOf({ boards: [{ ...space(), tool: "of tomorrow" }] }), toolOf({ boards: [space()] })], ["trello", "trello", "trello", "jira"]);
  assert.equal(tellsOf({}).tool, "Trello");
});

test("what only some may read stands in one line, also where it is work items alone", () => {
  const of = (for_some: number, hidden: number, notes: number) => stayed(notes > 0 ? [left("comments_for_some", { count: notes })] : [], undefined, space({ space: { key: "FERRY-41", for_some, hidden } })).map(({ title, says }) => `${title}. ${says}`);
  assert.deepEqual(of(0, 0, 0), []);
  assert.deepEqual(of(1, 3, 9), ["9 comments and up to 4 work items that only some may read. Jira shows them only to some people, so none of them comes here."]);
  assert.deepEqual(of(1, 0, 0), ["1 work item that only some may read. Jira shows it only to some people, so it does not come here."]);
  assert.equal(of(0, 0, 2).length, 1);
});

for (const name of BROWSERS) describe(`the page Jira, in ${name}`, () => {
  let browser: Browser;
  before(async () => (browser = await KINDS[name].launch()));
  after(() => browser.close());

  const FERRY = { id: "10041", key: "FERRY", name: "Ferry app" };
  const side = (page: Page) => page.locator(".side").getByRole("link", { name: "Jira" });
  /** A space that was looked at, with what stands on its page once it is here. */
  async function start() {
    const on = await Session.start({ browser });
    on.server.switches.trials.set(`${TEAMS.ours} jira`, "everybody");
    Object.assign(on.server.switches, { jira: { key: "FERRY", space: FERRY }, owns: true, spaceLook: "versions" });
    return { on, page: await on.open(`jira?board=${FERRY.id}`), its: on.page.locator(".page.trello") };
  }

  test("one press brings a space, and its page says how it stands, pauses it and lets go of it", async () => {
    const { on, page, its } = await start();
    try {
      const { switches } = on.server;
      const had = on.board().held.size;
      Object.assign(switches.brings, { cards: 2, every: 60, stopsAt: 4 });
      await page.getByRole("button", { name: "Bring it here" }).click();
      await page.waitForURL(/\/board$/);
      const bar = page.locator(".state-bar").filter({ hasText: "Ferry app is on its way from Jira." });
      await bar.getByText("4 of 7 work items are here.").waitFor();
      switches.brings.stopsAt = undefined;
      await page.locator(".told").getByText("Ferry app is here, with 7 work items. 3 finished work items are in Jira still.").waitFor();
      await page.locator(".told").getByRole("button", { name: "Put this away" }).click();
      assert.equal(on.board().held.size, had + 7);

      // Whoever wrote a comment there is the one of two with that name whom the number says, in their own colour.
      const wrote = [...on.board().held.values()].map(({ whole }) => whole).find(({ elsewhere, comments }) => elsewhere?.tool === "jira" && comments.length > 0)!;
      await on.open(`board/${wrote.id}`);
      const note = page.locator(".beside").getByRole("listitem").filter({ hasText: "The comment number 1." });
      await note.getByText("Mira Lund (Jira 1)", { exact: true }).waitFor();
      await note.getByText("on Jira", { exact: true }).waitFor();
      assert.deepEqual([await note.locator(".face").count(), await note.locator(".unsure-of").count()], [1, 0]);

      // What only some may read is said to everybody in the team, with what no account can count.
      const [one, other] = ["Jira 1", "Jira 2"].map((name) => on.board().people.flatMap(({ elsewhere = [] }) => elsewhere).find((there) => there.name === name)!.id) as [string, string];
      const has = { [one]: { key: "FERRY-41", cards: 6 }, [other]: { key: "", cards: 0 } };
      switches.stands = { space: { key: "FERRY-41", for_some: 1, hidden: 3, has }, left: [{ why: "comments_for_some", board: "Ferry app", count: 9 }], archived: { here: 0, there: 12, can_come: 12 } };
      await side(page).click();
      await page.waitForURL(/\/jira$/);
      await its.getByRole("heading", { name: "Ferry app is in step" }).waitFor();
      await its.getByText(/^Read from Jira (just now|\d+ seconds ago)\. Nothing has changed there since it came\.$/).waitFor();
      await its.getByText(/^You brought it here on .+, from strait-ferries\.example\. 7 work items are from it\. Work made here is numbered from 10001 on, and what came from Jira keeps its key\.$/).waitFor();
      await its.getByText("9 comments and up to 4 work items that only some may read").waitFor();
      await its.getByText("Comments that Jira does not show to Brigade do not come here either, and we cannot count them.").waitFor();
      await its.getByText("A work item that is moved or commented on here keeps its place in Jira.").waitFor();
      // Of two people of one name each has the line that tells them apart, and nobody else has one.
      const rows = its.locator(".who-is-who").getByRole("listitem");
      await rows.filter({ hasText: "Mira Lund (Jira 1)" }).getByText("has FERRY-41 and 5 more", { exact: true }).waitFor();
      await rows.filter({ hasText: "Mira Lund (Jira 2)" }).getByText("has no work item here", { exact: true }).waitFor();
      assert.equal(await rows.getByText(/^has /).count(), 2);
      assert.equal(await its.getByText("@Jira").count(), 0);
      assert.doesNotMatch((await its.innerText()).replaceAll("Somebody on Jira", ""), /Trello|\bcards?\b|archive|on Jira/i);

      // The second press, for what was finished by then.
      await its.getByRole("button", { name: "Bring them too…" }).click();
      await dialog(page).getByText("Bring the finished work of Ferry app too?").waitFor();
      await dialog(page).getByText("12 work items come, each with its text and its comments.").waitFor();
      await dialog(page).getByRole("button", { name: "Bring 12 work items" }).click();
      await its.getByText("12 finished work items are on their way").waitFor();
      switches.stands = { ...switches.stands, archived: { here: 12, there: 0, can_come: 0, came: { by: on.board().people[0]!.id, at: new Date().toISOString(), of: 12, items: 12 } } };
      await on.open("jira");
      await its.getByText("19 work items are from it, 12 of them from finished work items.").waitFor();

      // Who somebody is can be changed here.
      await its.getByRole("button", { name: /^Who .+ is/ }).first().click();
      await dialog(page).getByRole("option", { name: "Not in the team" }).click();
      await dialog(page).getByRole("heading", { name: /^Change who .+ in Jira is\?$/ }).waitFor();
      await dialog(page).getByText(/ goes? from you to .+ in Jira, who is not in the team\.|^No work item changes now\./).waitFor();
      await dialog(page).getByRole("button", { name: "No", exact: true }).click();

      await its.getByRole("button", { name: "Pause" }).click();
      await its.getByText("What changes in Jira comes here once it goes on.").waitFor();
      await its.getByRole("button", { name: "Go on" }).click();
      await its.getByRole("heading", { name: "Ferry app is in step" }).waitFor();

      // Home says what happened to it, and leads there.
      await on.open("home");
      await page.getByRole("region", { name: "What changed" }).getByRole("link", { name: /Ferry app, from Jira/ }).click();
      await page.waitForURL(/\/jira$/);

      // A team follows one tool: the other has no page then, and the page of the lists says why it is not offered.
      switches.look = "work";
      switches.trials.set(`${TEAMS.ours} trello`, "everybody");
      await on.open("trello");
      await page.waitForURL(/\/jira$/);
      await on.open("lists");
      await page.getByText("Trello cannot come here as well. A team can follow only one tool, and yours follows Jira.").waitFor();
      assert.equal(await page.getByRole("button", { name: /^Bring it from/ }).count(), 0);

      await on.open("jira");
      await its.getByRole("button", { name: "Let go of it…" }).click();
      await dialog(page).getByText("All 19 work items stay here, with their comments and their keys, and nothing in Jira changes.").waitFor();
      await dialog(page).getByText("Brigade reads nothing more in that space. It can still open it, until somebody takes that away in Jira. If you bring Ferry app here again, Brigade finds the work items that are here already.").waitFor();
      await dialog(page).getByRole("button", { name: "Let go of it" }).click();
      await its.getByText("No space from Jira comes here.").waitFor();
      await its.getByText("7 work items here are from one that this team has let go of.").waitFor();
      await side(page).waitFor({ state: "detached" });
    } finally {
      await on.end();
    }
  });

  test("a space that Brigade could not open comes back with a new code, and what is another here is called by its key", async () => {
    const { on, page, its } = await start();
    try {
      const { switches } = on.server;
      await page.getByRole("button", { name: "Bring it here" }).click();
      await page.locator(".told").getByText("Ferry app is here").waitFor();
      const one = [...on.board().held.values()].map(({ whole }) => whole).find(({ elsewhere }) => elsewhere?.tool === "jira")!;
      const since = new Date(Date.now() - 5 * 60_000).toISOString();
      const apart = [{ id: one.id, number: one.number, title: one.title, here: "Doing", there: "Doing", state: "open" as const, what: ["release" as const] }];
      switches.stands = { cut: { is: "taken_off", since }, apart, apart_count: 1 };
      switches.jira = { code: "ferry-4M7X" };
      await on.open("home");
      const bar = page.locator(".state-bar").filter({ hasText: /^Brigade cannot open Ferry app in Jira any more since .+\. Bring it back, or let go of the space here\./ });
      await bar.getByRole("button", { name: "See to it" }).click();
      await its.getByRole("heading", { name: /^Brigade cannot open Ferry app any more since / }).waitFor();
      const row = its.getByRole("region", { name: /here and not in Jira/ }).getByRole("listitem");
      assert.match(await row.innerText(), new RegExp(`^${one.key} .+\\nIn another release here$`));

      await its.getByRole("button", { name: "Bring it back…" }).click();
      const over = page.getByRole("dialog", { name: "Bring Ferry app back" });
      await over.getByText("ferry-4M7X", { exact: true }).waitFor();
      await over.getByText(/^Put this new code into its description or at the end of its name, so that we know it is still yours:/).waitFor();
      await over.getByText("A code from before does not count.", { exact: true }).waitFor();
      await over.getByText("No code in Ferry app yet, seen 4 seconds ago.").waitFor();
      assert.deepEqual([await over.locator("ol > li").count(), await over.getByRole("textbox").count()], [2, 0]);

      // The warning stands here too, because no look comes after this.
      switches.jira = { space: { ...FERRY, in_name: true }, administers: true };
      await over.getByText("We saw your code in its name, and you can take it out now. What changed there meanwhile comes once you bring it back.").waitFor();
      await over.getByText("Brigade has the rights of an admin in this space, and on Jira’s Free plan everybody has them.").waitFor();
      await over.getByText("Bring it back only if it is yours to share with harbour.").waitFor();
      assert.equal(await over.getByRole("button", { name: "It is another space" }).count(), 0);

      // The code ended between the last look and the press.
      const { jira } = switches;
      switches.jira = { code: "ferry-7Q2K" };
      await over.getByRole("button", { name: "Bring it back" }).click();
      await over.getByRole("alert").getByText("Brigade does not see that space any more. Look for it again.").waitFor();
      switches.jira = jira;
      await over.getByRole("button", { name: "Bring it back" }).click();
      await over.waitFor({ state: "detached" });
      await its.getByRole("heading", { name: "Ferry app is in step" }).waitFor();

      // One that is paused as well stays paused, because somebody may have meant that.
      switches.stands = { cut: { is: "added_again", since }, paused: { by: on.board().people[0]!.id, since } };
      await on.open("jira");
      await its.getByRole("heading", { name: "Brigade can open Ferry app again" }).waitFor();
      await its.getByRole("button", { name: "Bring it back…" }).click();
      await over.getByText("The space is paused here as well. What changed there meanwhile comes once you bring it back and press “Go on”.").waitFor();
      await over.getByRole("button", { name: "Bring it back" }).click();
      await its.getByRole("heading", { name: "Ferry app is paused" }).waitFor();
      await its.getByRole("button", { name: "Go on" }).waitFor();
    } finally {
      await on.end();
    }
  });

  test("a space that the server cannot read any more is let go of, and the page offers to bring it again", async () => {
    const { on, page, its } = await start();
    try {
      await page.getByRole("button", { name: "Bring it here" }).click();
      await page.locator(".told").getByText("Ferry app is here").waitFor();
      on.server.switches.stands = { cut: { is: "way_lost", since: "2027-01-01T11:10:00Z" } };
      await on.open("jira");
      await its.getByRole("heading", { name: "Ferry app is not read any more" }).waitFor();
      assert.equal(await its.getByRole("button", { name: "Bring it back…" }).count(), 0);
      await its.getByRole("button", { name: "Let go of it…" }).first().click();
      await page.getByRole("dialog").getByRole("button", { name: /^Let go of/ }).click();
      await page.getByRole("button", { name: "Bring it from Jira" }).waitFor();
    } finally {
      await on.end();
    }
  });

  withEachLetters(test, "what only some may read is whole on a phone", async () => {
    const { on, page, its } = await start();
    try {
      await page.getByRole("button", { name: "Bring it here" }).click();
      await page.locator(".told").getByText("Ferry app is here").waitFor();
      on.server.switches.stands = { space: { key: "FERRY-41", for_some: 1, hidden: 3 }, left: [{ why: "comments_for_some", board: "Ferry app", count: 9 }] };
      await page.setViewportSize({ width: 390, height: 844 });
      await on.open("jira");
      const some = its.getByText("9 comments and up to 4 work items that only some may read");
      await some.waitFor();
      assert.ok(await some.evaluate((one) => one.scrollWidth <= one.clientWidth));
    } finally {
      await on.end();
    }
  });

  test("a look at a space says of files that are too large that they stay, and that later ones come, though none comes now", async () => {
    const { on, page } = await start();
    try {
      const { switches } = on.server;
      switches.trials.set(`${TEAMS.ours} files`, "everybody");
      switches.fileBytes = 25_000_000;
      switches.hangs = { files: 0, bytes: 0, cards: 0, room: 4_800_000_000, most: 25_000_000, comes: true, stay: [{ why: "too_large", count: 1, size: 31_000_000 }] };
      await on.open(`jira?board=${FERRY.id}`);
      await page.getByRole("listitem").filter({ hasText: "1 file is too large. It has 31 MB, and this server takes files up to 25 MB. It stays in Jira." }).waitFor();
      await page.getByText("one that is deleted there, or whose comment only some may read later, goes from here too and cannot be put back. On finished work that has left your lists, it stays here.").waitFor();
      assert.equal(await page.getByRole("switch", { name: /^Files come too/ }).count(), 0);
    } finally {
      await on.end();
    }
  });

  test("files come from a space as from a board: the look, the page, Home and a work item say so in Jira’s words", async () => {
    const { on, page, its } = await start();
    const shot = async (what: string) => {
      if (!process.env.SHOTS) return;
      await page.setViewportSize({ width: 1440, height: 1700 });
      await page.screenshot({ path: `${process.env.SHOTS}/${what} ${name}.png` });
      await page.setViewportSize({ width: 1440, height: 900 });
    };
    try {
      const { switches } = on.server;
      switches.trials.set(`${TEAMS.ours} files`, "everybody");
      switches.fileBytes = 25_000_000;
      const look = page.getByRole("region", { name: "Files come too" });
      assert.ok(await look.getByRole("switch", { name: /^Files come too/ }).isChecked());
      for (const line of [
        "3 comments and 2 files by programs and closed accounts stay in Jira. A comment or a file comes here when it is by a person with an active account.",
        "4 comments, 2 files and up to 5 work items that only some may read stay in Jira. There can also be comments and files that Jira does not show to Brigade, and we cannot count those.",
        "Pictures in a text stand there by their names, and are among the files of the work item.",
      ]) await page.getByRole("listitem").filter({ hasText: line }).waitFor();
      await page.getByText("one that is deleted there, or whose comment only some may read later, goes from here too and cannot be put back. On finished work that has left your lists, it stays here.").waitFor();
      await shot("look");
      // With the switch off the files stay, and no line counts one.
      await look.getByRole("switch").click();
      await page.getByText("Pictures in a text stand there by their names, and stay in Jira.").waitFor();
      await page.getByText("3 comments by programs and closed accounts stay in Jira.").waitFor();
      await look.getByRole("switch").click();
      await page.getByText("3 comments and 2 files by programs").waitFor();
      await page.getByRole("button", { name: "Bring it here" }).click();
      await page.locator(".told").getByText("Ferry app is here").waitFor();

      const item = [...on.board().held.values()].map(({ whole }) => whole).find(({ elsewhere, comments }) => elsewhere?.tool === "jira" && comments.length > 0)!;
      const FILES = { is: "unsaid", files: 7, cards: 5, bytes: 465_000, here: 0, here_bytes: 0, room: 4_800_000_000, most: 25_000_000 } as const;
      const space = { key: "FERRY-41", for_some: 1, hidden: 3 };
      const left = [{ why: "comments_for_some", board: "Ferry app", count: 3 }, { why: "comments_no_person", board: "Ferry app", count: 3 }] as const;
      const items = [{ number: item.number, stay: [{ why: "no_person", count: 2 }, { why: "for_some", count: 2 }] }];
      switches.stands = { space, left: [...left], files: { ...FILES } };
      await on.open("home");
      await page.locator(".files-wait").getByText("On 5 open work items in Jira, 465 KB together.").waitFor();
      await page.locator(".files-wait").getByRole("button", { name: "Leave them in Jira" }).waitFor();
      await shot("home");
      await page.locator(".files-wait").getByRole("link").first().click();
      await page.waitForURL(/\/jira$/);

      switches.stands = { space, left: [...left], files: { ...FILES, is: "yes", items } };
      await on.open("jira");
      for (const line of [
        "3 comments, 2 files and up to 4 work items that only some may read",
        "3 comments and 2 files by programs and closed accounts",
        "Comments and files that Jira does not show to Brigade do not come here either, and we cannot count them.",
        "If a file is deleted in Jira, or only some may read its comment later, it goes from here too and cannot be put back. Until then your team can open it, and its name stays on your team’s machines. On finished work that has left your lists, such a file stays here.",
      ]) await its.getByText(line).waitFor();
      await shot("page");
      assert.doesNotMatch((await its.innerText()).replaceAll("Somebody on Jira", ""), /Trello|\bcards?\b|archive|on Jira/i);

      // One that is gone for good is not put back, and its name is nowhere.
      const at = new Date().toISOString();
      const file = { id: "0a000000000000a1", name: "timetable.pdf", size: 184_000, at, by: "Mira Lund (Jira 1)", there: "1", theirs: { tool: "jira" } };
      on.board().files.kept.set(file.id, { facts: file, bytes: Buffer.from("%PDF-") } as never);
      const gone = { ...file, id: "0a000000000000a2", name: "", gone_at: at, for_good: true as const };
      const was = on.there(item.id);
      on.board().took({ items: [{ ...was, files: [file], files_gone: [gone], history: [...was.history, { at, by: "", what: "deleted a file, or let only some read it", files: [gone.id], theirs: { tool: "jira" } }] }] } as never);
      await on.open(`board/${item.id}`);
      const beside = page.locator(".beside");
      await beside.getByText("timetable.pdf").waitFor();
      const stays = beside.getByRole("list", { name: "Files that are not here" });
      assert.deepEqual((await stays.getByRole("listitem").allInnerTexts()).map((line) => line.trim()), ["2 files by programs and closed accounts stay in Jira.", "2 files that only some may read stay in Jira."]);
      await beside.getByRole("listitem").filter({ hasText: /^In Jira: deleted a file, or let only some read it/ }).waitFor();
      assert.equal(await beside.getByRole("button", { name: /^Put (it|them) back$/ }).count(), 0);
      await shot("item");
    } finally {
      await on.end();
    }
  });

  test("a space that Brigade cannot open any more says so without a reason, and what its owner can do", async () => {
    const { on, page, its } = await start();
    try {
      Object.assign(on.server.switches.brings, { cards: 0, every: 60, held: "gone" });
      await page.getByRole("button", { name: "Bring it here" }).click();
      const bar = page.locator(".state-bar").filter({ hasText: "Ferry app stopped on its way from Jira." });
      await bar.getByRole("button", { name: "See what to do" }).click();
      await its.getByText("Brigade cannot open that space in Jira any more.").waitFor();
      await its.getByText("We see only that, and not why. If it is still there, let Brigade into it again, then let go of it here and bring it again: the rest comes then.").waitFor();
      await its.getByRole("button", { name: "Let go of it…" }).click();
      const words = await dialog(page).innerText();
      assert.match(words, /Brigade reads nothing more in that space\. If you bring Ferry app here again/);
      assert.doesNotMatch(words, /Trello|\bcards?\b/);
    } finally {
      await on.end();
    }
  });
});
